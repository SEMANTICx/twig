//! Callable role-specific `twig serve` subprocesses with Git worktrees, resumable
//! session IDs, structured diff receipts, `Role::Advisor`, and two-tier `/review`.

mod agents;
mod patch;
mod trajectory;

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(target_os = "linux")]
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use self::agents::{
    discover_custom_agents, format_custom_agents_prompt, path_within_bounds, resolve_custom_agent,
    CustomAgentDef,
};
use self::patch::{apply_upstream_patches, audit_patch_allowed_paths, collect_worktree_diff};
pub use self::patch::{inspect_or_apply_subagent_patch, peek_subagent_patch_stat};
use self::trajectory::{
    build_trajectory_report, finalize_cli_turn, format_full_subagent_fallback,
    resolve_cli_subagent_handoff, summarize_child_progress_event,
};
use crate::config::paths;
use crate::control::Control;
use crate::exec::run_process_cancellable;
#[cfg(test)]
use crate::llm::cli::build_command as build_cli_command;
use crate::llm::cli::{build_stream_command, is_cli_model, CliStreamState};
use crate::llm::Llm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Code,
    Test,
    Scout,
    Advisor,
    Reviewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Test => "test",
            Self::Scout => "scout",
            Self::Advisor => "advisor",
            Self::Reviewer => "reviewer",
        }
    }

    pub fn read_only(self) -> bool {
        matches!(self, Self::Scout | Self::Advisor | Self::Reviewer)
    }

    pub fn from_str_or_scout(s: &str) -> Self {
        s.parse().unwrap_or(Self::Scout)
    }
}

impl std::str::FromStr for Role {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim() {
            "code" => Ok(Self::Code),
            "test" => Ok(Self::Test),
            "scout" => Ok(Self::Scout),
            "advisor" => Ok(Self::Advisor),
            "reviewer" => Ok(Self::Reviewer),
            _ => Err("invalid subagent role".into()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SubagentConfig {
    pub twig: PathBuf,
    pub repository: PathBuf,
    pub runs_root: PathBuf,
    pub bwrap: PathBuf,
    pub concurrency: usize,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub network: bool,
}

impl SubagentConfig {
    pub fn for_repo(repository: impl Into<PathBuf>) -> io::Result<Self> {
        Ok(Self {
            twig: std::env::current_exe()?,
            repository: repository.into(),
            runs_root: paths::state_dir().join("subagents"),
            bwrap: PathBuf::from("/usr/bin/bwrap"),
            concurrency: 3,
            timeout: Duration::from_secs(300),
            max_output_bytes: 128_000,
            network: true,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentResult {
    pub sid: String,
    pub role: String,
    pub worktree: PathBuf,
    pub run_dir: PathBuf,
    pub output: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
    pub events: Vec<Value>,
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch_artifact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trajectory_artifact: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_question: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_thread_id: Option<String>,
    pub approved: Option<bool>,
    pub review_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_grounding: Option<Value>,
}

#[derive(Clone)]
pub struct SubagentPool {
    config: Arc<SubagentConfig>,
    parent_sid: Option<String>,
    read_slots: Arc<(Mutex<usize>, Condvar)>,
    write_slots: Arc<(Mutex<usize>, Condvar)>,
    seq: Arc<AtomicU64>,
}

#[derive(Debug)]
struct Slot(Arc<(Mutex<usize>, Condvar)>);

impl Drop for Slot {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.0;
        if let Ok(mut avail) = lock.lock() {
            *avail += 1;
            cvar.notify_one();
        }
    }
}

/// Detect whether a proposed diff touches security/sandbox/integrity-critical paths,
/// automatically escalating `/review` reasoning effort to `xhigh`.
pub fn diff_touches_sensitive_paths(diff: &str) -> bool {
    const SENSITIVE_MARKERS: &[&str] = &[
        "policy.rs",
        "isolation.rs",
        "exec/",
        "record.rs",
        "auth",
        "secret",
        "token",
        "credential",
        ".github/workflows",
        "Cargo.toml",
        "Cargo.lock",
    ];
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("+++ b/").or_else(|| line.strip_prefix("--- a/")) {
            let low = header.to_ascii_lowercase();
            if SENSITIVE_MARKERS.iter().any(|m| low.contains(&m.to_ascii_lowercase())) {
                return true;
            }
        }
    }
    false
}

fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    (end >= start)
        .then(|| serde_json::from_str::<Value>(&trimmed[start..=end]).ok())
        .flatten()
}

fn git_toplevel(dir: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Path::new(&s).canonicalize().ok()
}

/// Resolve the Git repository to isolate for this subagent:
/// 1. Use `base_repo` directly if it is inside a Git worktree.
/// 2. If `twig` was launched from a parent folder like `$HOME` or `~/Dev` (not a Git repo)
///    and `task` names a child Git repo path (e.g. `/home/user/Dev/twig` or `~/Dev/twig`),
///    resolve to that child Git repository so worktree isolation works and `$HOME` is never mounted.
fn resolve_effective_repo(base_repo: &Path, task: &str) -> io::Result<(PathBuf, bool)> {
    if let Some(top) = git_toplevel(base_repo) {
        return Ok((top, true));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    for raw_tok in task.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '(' | ')' | ',' | ';')) {
        let tok = raw_tok.trim_end_matches(['.', ':', '/']);
        if !(tok.starts_with('/') || tok.starts_with("~/")) {
            continue;
        }
        let candidate = if let Some(rel) = tok.strip_prefix("~/") {
            home.join(rel)
        } else {
            PathBuf::from(tok)
        };
        let check_dir = if candidate.is_dir() {
            Some(candidate)
        } else {
            candidate.parent().filter(|p| p.is_dir()).map(Path::to_path_buf)
        };
        if let Some(dir) = check_dir {
            if let Ok(canon) = dir.canonicalize() {
                if canon.starts_with(base_repo) {
                    if let Some(top) = git_toplevel(&canon) {
                        if top.starts_with(base_repo) {
                            return Ok((top, true));
                        }
                    }
                }
            }
        }
    }
    Ok((base_repo.to_path_buf(), false))
}

/// Hydrate a freshly detached subagent worktree with the parent's uncommitted tracked diff
/// and untracked non-ignored files, then record a local detached baseline commit so
/// `git diff HEAD` inside the subagent reflects ONLY the subagent's own delta!
fn hydrate_from_parent_worktree(repo: &Path, sub_wt: &Path) {
    if super::git_ops::carry_uncommitted_state(repo, sub_wt) {
        let _ = Command::new("git")
            .arg("-C")
            .arg(sub_wt)
            .args(["add", "-A"])
            .output();
        let _ = Command::new("git")
            .arg("-C")
            .arg(sub_wt)
            .args([
                "-c",
                "user.name=twig",
                "-c",
                "user.email=twig@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--no-verify",
                "-qm",
                "twig-parent-baseline",
            ])
            .output();
    }
}

#[cfg(target_os = "linux")]
fn bwrap_usable(bwrap: &Path) -> bool {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let map = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = map.lock() {
        if let Some(&cached) = guard.get(bwrap) {
            return cached;
        }
    }
    let ok = bwrap.is_file()
        && Command::new(bwrap)
            .args([
                "--die-with-parent",
                "--new-session",
                "--unshare-pid",
                "--ro-bind",
                "/",
                "/",
                "--",
                "/bin/true",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    if let Ok(mut guard) = map.lock() {
        guard.insert(bwrap.to_path_buf(), ok);
    }
    ok
}

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn build_linux_bwrap_command(
    bwrap: &Path,
    twig: &Path,
    role: Role,
    orig_repo: &Path,
    host_worktree: &Path,
    host_runs: &Path,
    sid: &str,
    network: bool,
    allowed_paths_env: Option<&str>,
    blackboard: Option<(&Path, &str, u64)>,
    fork_cache_safe: bool,
) -> Command {
    let mut command = Command::new(bwrap);
    command.args([
        "--die-with-parent",
        "--new-session",
        "--unshare-pid",
        "--ro-bind",
        "/usr",
        "/usr",
        "--ro-bind",
        "/bin",
        "/bin",
        "--ro-bind",
        "/lib",
        "/lib",
    ]);
    for sys_dir in ["/lib64", "/usr/lib", "/usr/local", "/opt"] {
        if Path::new(sys_dir).exists() {
            command.args(["--ro-bind", sys_dir, sys_dir]);
        }
    }
    command.args([
        "--dir",
        "/etc",
        "--dir",
        "/tool",
        "--dir",
        "/workspace",
        "--dir",
        "/runs",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/tmp/cargo-home",
    ]);
    command.args(["--ro-bind"]).arg(twig).arg("/tool/twig");
    for path in ["/etc/ssl", "/etc/resolv.conf", "/etc/alternatives", "/etc/ld.so.cache"] {
        if Path::new(path).exists() {
            command.args(["--ro-bind", path, path]);
        }
    }

    let mut path_entries = Vec::new();
    let mut rustup_env: Option<PathBuf> = None;
    let mut has_cargo_cache = false;
    if let Ok(home) = std::env::var("HOME") {
        let home_pb = PathBuf::from(&home);
        // Safe read-only developer toolchains & skill vault only (never ~/.ssh, ~/.aws,
        // ~/.gnupg, ~/.config, or full ~/.local/share which holds keyrings & session logs).
        for rel in [
            ".rustup",
            ".local/bin",
            ".local/share/twig-skills-vault",
            ".local/share/mise",
            ".nvm",
            ".fnm",
            ".volta",
            ".bun",
            ".pyenv",
        ] {
            let p = home_pb.join(rel);
            if p.exists() {
                command.arg("--ro-bind").arg(&p).arg(&p);
            }
        }
        if home_pb.join(".rustup").is_dir() {
            rustup_env = Some(home_pb.join(".rustup"));
        }
        // Writable `/tmp/cargo-home` avoids EROFS on `.package-cache` while sharing cached crates/bins read-only.
        for sub in ["bin", "registry", "git", "config.toml"] {
            let src = home_pb.join(".cargo").join(sub);
            if src.exists() {
                has_cargo_cache = true;
                command
                    .arg("--ro-bind")
                    .arg(&src)
                    .arg(format!("/tmp/cargo-home/{sub}"));
            }
        }
        if home_pb.join(".cargo/bin").is_dir() {
            path_entries.push("/tmp/cargo-home/bin".to_owned());
        }
        for bin_rel in [".local/bin", ".volta/bin", ".bun/bin"] {
            let bp = home_pb.join(bin_rel);
            if bp.is_dir() {
                path_entries.push(bp.display().to_string());
            }
        }
    }
    for sys_bin in ["/usr/local/bin", "/usr/bin", "/bin"] {
        if Path::new(sys_bin).is_dir() {
            path_entries.push(sys_bin.to_owned());
        }
    }

    let mount_flag = if role.read_only() {
        "--ro-bind"
    } else {
        "--bind"
    };
    command
        .args([mount_flag])
        .arg(host_worktree)
        .arg("/workspace");
    // Also mount the isolated worktree at `orig_repo`'s host path inside the mount namespace
    // so prompts referencing absolute project paths (e.g. `/home/user/Dev/repo/...`) resolve
    // seamlessly to the hydrated isolated worktree without exposing `$HOME`.
    let home_dir = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|p| p.canonicalize().ok());
    let mirror_orig = orig_repo.is_absolute()
        && orig_repo != Path::new("/")
        && orig_repo != Path::new("/workspace")
        && home_dir.as_deref() != Some(orig_repo);
    if mirror_orig {
        command
            .args([mount_flag])
            .arg(host_worktree)
            .arg(orig_repo);
    }
    if !role.read_only() {
        for sub in [".twig", ".git/hooks", ".git/config"] {
            let p = host_worktree.join(sub);
            if p.exists() {
                command.arg("--ro-bind").arg(&p).arg(format!("/workspace/{sub}"));
                if mirror_orig {
                    command.arg("--ro-bind").arg(&p).arg(orig_repo.join(sub));
                }
            }
        }
        let dot_git = host_worktree.join(".git");
        if dot_git.is_file() {
            command.arg("--ro-bind").arg(&dot_git).arg("/workspace/.git");
            if mirror_orig {
                command.arg("--ro-bind").arg(&dot_git).arg(orig_repo.join(".git"));
            }
        }
    }
    command.args(["--bind"]).arg(host_runs).arg("/runs");
    if role.read_only() && host_runs.join("review.diff").exists() {
        command
            .arg("--ro-bind")
            .arg(host_runs.join("review.diff"))
            .arg("/runs/review.diff");
    }
    let mounted_bb = blackboard.filter(|(p, _, _)| p.is_file());
    if let Some((bb_file, _, _)) = mounted_bb {
        command
            .arg("--ro-bind")
            .arg(bb_file)
            .arg("/runs/blackboard.jsonl");
    }
    if !network {
        command.arg("--unshare-net");
    }
    command
        .args([
            "--chdir",
            "/workspace",
            "--",
            "/tool/twig",
            "serve",
            "/workspace",
            "/runs",
            sid,
        ])
        .env_clear()
        .env("PATH", path_entries.join(":"))
        .env("HOME", "/tmp")
        .env("TWIG_SUBAGENT", "1");
    if has_cargo_cache {
        command.env("CARGO_HOME", "/tmp/cargo-home");
        if !network {
            command.env("CARGO_NET_OFFLINE", "true");
        }
    }
    if let Some(rh) = rustup_env {
        command.env("RUSTUP_HOME", rh);
    }
    if let Some(ap) = allowed_paths_env.filter(|s| !s.is_empty()) {
        command.env("TWIG_ALLOWED_PATHS", ap);
    }
    if let Some((_, peer, seq)) = mounted_bb {
        command
            .env(super::blackboard::BLACKBOARD_FILE_ENV, "/runs/blackboard.jsonl")
            .env(super::blackboard::BLACKBOARD_PEER_ENV, peer)
            .env(super::blackboard::BLACKBOARD_SEQ_ENV, seq.to_string());
    }
    if fork_cache_safe {
        command.env("TWIG_FORK_CACHE_SAFE", "1");
    }
    command
}

#[derive(Default)]
pub struct SubagentRunOpts<'a> {
    pub allowed_paths: Option<&'a [String]>,
    pub upstream_patches: &'a [PathBuf],
    pub control: Option<&'a Control>,
    pub blackboard_file: Option<&'a Path>,
    pub blackboard_peer: Option<&'a str>,
    pub blackboard_seq: u64,
    pub fork_cache_safe: bool,
    pub target_repo: Option<&'a Path>,
}

impl SubagentPool {
    pub fn new(config: SubagentConfig) -> io::Result<Self> {
        Self::new_for_parent(config, None)
    }

    pub fn new_for_parent(
        config: SubagentConfig,
        parent_sid: Option<String>,
    ) -> io::Result<Self> {
        if config.concurrency == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "subagent concurrency must be positive",
            ));
        }
        #[cfg(target_os = "linux")]
        if !config.bwrap.is_absolute() || !config.twig.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "twig and bwrap paths must be absolute",
            ));
        }
        #[cfg(not(target_os = "linux"))]
        if !config.twig.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "twig path must be absolute",
            ));
        }
        let (read_cap, write_cap) = if config.concurrency == 3 {
            (6, 2)
        } else {
            (config.concurrency, config.concurrency)
        };
        Ok(Self {
            read_slots: Arc::new((Mutex::new(read_cap), Condvar::new())),
            write_slots: Arc::new((Mutex::new(write_cap), Condvar::new())),
            config: Arc::new(config),
            parent_sid: parent_sid.filter(|s| !s.trim().is_empty()),
            seq: Arc::new(AtomicU64::new(0)),
        })
    }

    #[cfg(test)]
    fn acquire(&self) -> io::Result<Slot> {
        let (lock, _) = &*self.write_slots;
        let mut available = lock
            .lock()
            .map_err(|_| io::Error::other("subagent pool poisoned"))?;
        if *available == 0 {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "subagent concurrency limit reached",
            ));
        }
        *available -= 1;
        Ok(Slot(self.write_slots.clone()))
    }

    #[cfg(test)]
    fn acquire_blocking(&self) -> io::Result<Slot> {
        self.acquire_blocking_for(Role::Code)
    }

    fn acquire_blocking_for(&self, role: Role) -> io::Result<Slot> {
        let pool = if role.read_only() {
            &self.read_slots
        } else {
            &self.write_slots
        };
        let (lock, cvar) = &**pool;
        let wait_budget = self
            .config
            .timeout
            .saturating_mul(4)
            .max(Duration::from_secs(600));
        let deadline = std::time::Instant::now() + wait_budget;
        let mut available = lock
            .lock()
            .map_err(|_| io::Error::other("subagent pool poisoned"))?;
        while *available == 0 {
            let now = std::time::Instant::now();
            if now >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for free subagent slot",
                ));
            }
            let (guard, _) = cvar
                .wait_timeout(available, deadline.saturating_duration_since(now))
                .map_err(|_| io::Error::other("subagent pool poisoned"))?;
            available = guard;
        }
        *available -= 1;
        Ok(Slot(pool.clone()))
    }

    pub fn runs_root(&self) -> &Path {
        &self.config.runs_root
    }

    pub fn run(&self, role: Role, task: &str) -> io::Result<SubagentResult> {
        self.prepare_and_run(role, "sub", task, None, None, None, None, None, None, &SubagentRunOpts::default(), None)
    }

    pub fn run_with_options(
        &self,
        role: Role,
        task: &str,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> io::Result<SubagentResult> {
        self.prepare_and_run(role, "sub", task, None, model, effort, None, None, None, &SubagentRunOpts::default(), None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_resumable(
        &self,
        role: Role,
        task: &str,
        model: Option<&str>,
        effort: Option<&str>,
        resume_sid: Option<&str>,
        parent_artifacts: Option<&Path>,
        fork_messages: Option<&[Value]>,
    ) -> io::Result<SubagentResult> {
        self.prepare_and_run(
            role,
            "sub",
            task,
            None,
            model,
            effort,
            resume_sid,
            parent_artifacts,
            fork_messages,
            &SubagentRunOpts::default(),
            None,
        )
    }

    /// Execute a subagent while streaming out-of-band UI events (`subagent.progress` and
    /// `subagent.stream`) directly from child JSONL stdout without leaking any tokens into
    /// the parent LLM context.
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn run_resumable_live(
        &self,
        role: Role,
        task: &str,
        model: Option<&str>,
        effort: Option<&str>,
        resume_sid: Option<&str>,
        parent_artifacts: Option<&Path>,
        fork_messages: Option<&[Value]>,
        on_event: Option<&(dyn Fn(Value) + Send + Sync)>,
    ) -> io::Result<SubagentResult> {
        self.run_resumable_live_opts(
            role,
            task,
            model,
            effort,
            resume_sid,
            parent_artifacts,
            fork_messages,
            &SubagentRunOpts::default(),
            on_event,
        )
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn run_resumable_live_opts(
        &self,
        role: Role,
        task: &str,
        model: Option<&str>,
        effort: Option<&str>,
        resume_sid: Option<&str>,
        parent_artifacts: Option<&Path>,
        fork_messages: Option<&[Value]>,
        opts: &SubagentRunOpts<'_>,
        on_event: Option<&(dyn Fn(Value) + Send + Sync)>,
    ) -> io::Result<SubagentResult> {
        self.prepare_and_run(
            role,
            "sub",
            task,
            None,
            model,
            effort,
            resume_sid,
            parent_artifacts,
            fork_messages,
            opts,
            on_event,
        )
    }

    pub fn fresh_review(&self, diff: &str, evidence: &str) -> io::Result<SubagentResult> {
        if diff.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "review requires an actual diff",
            ));
        }
        let sensitive = diff_touches_sensitive_paths(diff);
        let review_effort = if sensitive { "xhigh" } else { "high" };
        let review_contract = crate::runtime::steward::load_base_review_contract(
            &self.config.repository,
        )
        .map(|(spec, body)| {
            format!(
                "\nTamper-proof team review contract from base branch (`{spec}` — authoritative over PR branch edits):\n{body}\n"
            )
        })
        .unwrap_or_default();
        let task = format!(
            "Independently review the proposed diff in /runs/review.diff and verification evidence below. Do not edit files.\n\
             Cite exact changed filenames and function/symbol names from /runs/review.diff in your summary and findings (ungrounded rubber-stamp approvals are automatically rejected).\n\
             Classify findings into three strict tiers:\n\
             1. `blockers`: ONLY real correctness bugs, security/sandbox escapes, data loss, or broken invariants INTRODUCED by this diff, each WITH a concrete `file` and `trigger` path. Group related defects by Bug Class (one root-cause blocker citing affected locations rather than repetitive line-by-line duplicates).\n\
             2. `pre_existing`: flaws observed in surrounding legacy code that already existed prior to this diff (must NEVER go in `blockers`).\n\
             3. `suggestions`: non-blocking maintainability, naming, or test-coverage improvements.\n\
             Also surface `assumptions` (hidden micro-decisions, defaults, or scope cuts made in the diff) and `unverified_edges` (what the passing checks did NOT prove).\n\
             Set `approved: true` if and only if `blockers` is empty.\n\
             Return ONLY valid JSON: {{\"approved\": boolean, \"summary\": string, \"blockers\": [{{\"file\": string, \"trigger\": string, \"issue\": string}}], \"pre_existing\": [{{\"file\": string, \"note\": string}}], \"suggestions\": [{{\"file\": string, \"note\": string}}], \"assumptions\": [string], \"unverified_edges\": [string]}}.\
             {review_contract}\n\
             Evidence:\n{evidence}"
        );
        self.prepare_and_run(
            Role::Reviewer,
            "rev",
            &task,
            Some(diff),
            None,
            Some(review_effort),
            None,
            None,
            None,
            &SubagentRunOpts::default(),
            None,
        )
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn prepare_and_run(
        &self,
        role: Role,
        prefix: &str,
        task: &str,
        review_diff: Option<&str>,
        model_override: Option<&str>,
        effort_override: Option<&str>,
        resume_sid: Option<&str>,
        parent_artifacts: Option<&Path>,
        fork_messages: Option<&[Value]>,
        opts: &SubagentRunOpts<'_>,
        on_event: Option<&(dyn Fn(Value) + Send + Sync)>,
    ) -> io::Result<SubagentResult> {
        if task.trim().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "subagent task is empty",
            ));
        }
        let _slot = self.acquire_blocking_for(role)?;
        let base_repo = self.config.repository.canonicalize()?;
        let (repo, has_git) = if let Some(explicit) = opts.target_repo {
            let canon = explicit.canonicalize()?;
            match git_toplevel(&canon) {
                Some(top) => (top, true),
                None => (canon, false),
            }
        } else {
            resolve_effective_repo(&base_repo, task)?
        };
        if !has_git && !role.read_only() {
            return Err(io::Error::other(
                "writable subagents require a Git repository; cd into a repo or use scout/reviewer/advisor",
            ));
        }
        let home_canon = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .and_then(|p| p.canonicalize().ok());
        if !has_git && home_canon.as_deref() == Some(repo.as_path()) {
            return Err(io::Error::other(
                "current directory is $HOME (not a Git repo); include target project path in subagent task or cd into the repo",
            ));
        }
        std::fs::create_dir_all(&self.config.runs_root)?;
        let root = self.config.runs_root.canonicalize()?;

        let sid = match resume_sid.map(str::trim).filter(|s| !s.is_empty()) {
            Some(existing) => {
                if !paths::valid_session(existing) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("invalid resume_sid {existing:?}"),
                    ));
                }
                existing.to_owned()
            }
            None => {
                let seq = self.seq.fetch_add(1, Ordering::Relaxed);
                format!(
                    "{prefix}-{}-{:x}-{seq}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                )
            }
        };

        if let Some(cb) = on_event {
            cb(json!({
                "ev": "subagent.progress",
                "sid": sid,
                "activity": "starting…",
                "turns": 0,
                "tool_count": 0,
            }));
        }

        let worktree = if has_git {
            root.join(format!("{sid}-wt"))
        } else {
            repo.clone()
        };
        let run_dir = root.join(format!("{sid}-runs"));
        std::fs::create_dir_all(&run_dir)?;
        if let Some(diff) = review_diff {
            std::fs::write(run_dir.join("review.diff"), diff)?;
        }
        if resume_sid.is_none() {
            if let Some(msgs) = fork_messages.filter(|m| !m.is_empty()) {
                let mut seeded =
                    crate::record::Record::open(run_dir.join(format!("{sid}.jsonl")), sid.clone())?;
                seeded.append(
                    "session.meta",
                    json!({
                        "worktree": worktree.display().to_string(),
                        "parent_sid": self.parent_sid,
                        "role": role.as_str(),
                        "forked_context": true,
                    }),
                )?;
                seeded.append("messages.checkpoint", json!({"messages": msgs}))?;
            }
        }

        let created_worktree = has_git && !worktree.exists();
        if created_worktree {
            let add = Command::new("git")
                .args(["worktree", "add", "--detach", "--force"])
                .arg(&worktree)
                .arg("HEAD")
                .current_dir(&repo)
                .output()?;
            if !add.status.success() {
                if resume_sid.is_none() {
                    let _ = std::fs::remove_dir_all(&run_dir);
                }
                return Err(io::Error::other(
                    String::from_utf8_lossy(&add.stderr).into_owned(),
                ));
            }
            hydrate_from_parent_worktree(&repo, &worktree);
            if !opts.upstream_patches.is_empty() {
                if let Err(e) = apply_upstream_patches(&worktree, opts.upstream_patches) {
                    let _ = Command::new("git")
                        .args(["worktree", "remove", "--force"])
                        .arg(&worktree)
                        .current_dir(&repo)
                        .output();
                    let _ = std::fs::remove_dir_all(&worktree);
                    if resume_sid.is_none() {
                        let _ = std::fs::remove_dir_all(&run_dir);
                    }
                    return Err(io::Error::other(e));
                }
            }
            crate::runtime::git_ops::setup_new_worktree(&repo, &worktree, false);
        }

        let allowed_env = opts
            .allowed_paths
            .map(|list| {
                list.iter()
                    .map(|s| s.trim().trim_start_matches("./").trim_end_matches('/'))
                    .filter(|s| !s.is_empty() && !s.contains(".."))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|s| !s.is_empty());

        let blackboard_env = opts.blackboard_file.map(|p| {
            (
                p,
                opts.blackboard_peer.unwrap_or(sid.as_str()),
                opts.blackboard_seq,
            )
        });
        let mut result = self.run_in_worktree(
            &sid,
            role,
            task,
            &repo,
            &worktree,
            &run_dir,
            model_override,
            effort_override,
            allowed_env.as_deref(),
            blackboard_env,
            opts.fork_cache_safe,
            opts.control,
            on_event,
        );

        if let Ok(ref mut ok_res) = result {
            let model_label = ok_res
                .result
                .as_ref()
                .and_then(|r| r["runner"].as_str())
                .or(model_override)
                .unwrap_or("default")
                .to_owned();
            let final_reply = ok_res
                .result
                .as_ref()
                .and_then(|r| r["text"].as_str())
                .unwrap_or("");
            let (traj_digest, traj_md) = build_trajectory_report(
                &ok_res.sid,
                &ok_res.role,
                &model_label,
                &ok_res.events,
                final_reply,
                ok_res.pending_question.as_ref(),
            );
            let _ = std::fs::write(run_dir.join("trajectory.md"), &traj_md);
            let traj_fname = format!("subagent-{sid}-trajectory.md");
            if let Some(art_dir) = parent_artifacts {
                if std::fs::create_dir_all(art_dir).is_ok()
                    && std::fs::write(art_dir.join(&traj_fname), &traj_md).is_ok()
                {
                    ok_res.trajectory_artifact = Some(format!("artifact:{traj_fname}"));
                }
            }
            ok_res.trajectory = Some(traj_digest);

            if has_git && !role.read_only() {
                let (stat, patch) = collect_worktree_diff(&worktree);
                if let Some(allowed) = opts.allowed_paths.filter(|a| !a.is_empty()) {
                    if !patch.trim().is_empty() {
                        if let Err(msg) = audit_patch_allowed_paths(&patch, allowed) {
                            result = Err(io::Error::new(io::ErrorKind::PermissionDenied, msg));
                        }
                    }
                }
                if let Ok(ref mut ok_res) = result {
                    ok_res.diff_stat = stat;
                    if !patch.trim().is_empty() {
                        let fname = format!("subagent-{sid}.patch");
                        let _ = std::fs::write(run_dir.join(&fname), &patch);
                        if let Some(art_dir) = parent_artifacts {
                            if std::fs::create_dir_all(art_dir).is_ok()
                                && std::fs::write(art_dir.join(&fname), &patch).is_ok()
                            {
                                ok_res.patch_artifact = Some(format!("artifact:{fname}"));
                            }
                        }
                    }
                }
            }
        }

        let awaiting_parent = result
            .as_ref()
            .is_ok_and(|ok_res| ok_res.pending_question.is_some());
        if has_git && !awaiting_parent {
            let should_clean_worktree = (result.is_err() && created_worktree)
                || role.read_only()
                || Command::new("git")
                    .args(["status", "--porcelain"])
                    .current_dir(&worktree)
                    .output()
                    .is_ok_and(|o| o.status.success() && o.stdout.is_empty());
            if should_clean_worktree {
                let _ = Command::new("git")
                    .args(["worktree", "remove", "--force"])
                    .arg(&worktree)
                    .current_dir(&repo)
                    .output();
                let _ = std::fs::remove_dir_all(&worktree);
            }
        }
        if result.is_err() && resume_sid.is_none() {
            let _ = std::fs::remove_dir_all(&run_dir);
        }
        result
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn run_in_worktree(
        &self,
        sid: &str,
        role: Role,
        task: &str,
        orig_repo: &Path,
        worktree: &Path,
        run_dir: &Path,
        model_override: Option<&str>,
        effort_override: Option<&str>,
        allowed_paths_env: Option<&str>,
        blackboard_env: Option<(&Path, &str, u64)>,
        fork_cache_safe: bool,
        control: Option<&Control>,
        on_event: Option<&(dyn Fn(Value) + Send + Sync)>,
    ) -> io::Result<SubagentResult> {
        let host_worktree = worktree.canonicalize()?;
        let host_runs = run_dir.canonicalize()?;
        #[cfg(target_os = "linux")]
        let use_bwrap = bwrap_usable(&self.config.bwrap);
        #[cfg(not(target_os = "linux"))]
        let use_bwrap = false;

        let mut command = {
            #[cfg(target_os = "linux")]
            if use_bwrap {
                build_linux_bwrap_command(
                    &self.config.bwrap,
                    &self.config.twig,
                    role,
                    orig_repo,
                    &host_worktree,
                    &host_runs,
                    sid,
                    self.config.network,
                    allowed_paths_env,
                    blackboard_env,
                    fork_cache_safe,
                )
            } else {
                let mut command = Command::new(&self.config.twig);
                command
                    .arg("serve")
                    .arg(&host_worktree)
                    .arg(&host_runs)
                    .arg(sid)
                    .current_dir(&host_worktree)
                    .env("TWIG_SUBAGENT", "1");
                if let Some(ap) = allowed_paths_env.filter(|s| !s.is_empty()) {
                    command.env("TWIG_ALLOWED_PATHS", ap);
                }
                if let Some((bb_file, peer, seq)) = blackboard_env {
                    command
                        .env(super::blackboard::BLACKBOARD_FILE_ENV, bb_file)
                        .env(super::blackboard::BLACKBOARD_PEER_ENV, peer)
                        .env(super::blackboard::BLACKBOARD_SEQ_ENV, seq.to_string());
                }
                if fork_cache_safe {
                    command.env("TWIG_FORK_CACHE_SAFE", "1");
                }
                command
            }
            #[cfg(not(target_os = "linux"))]
            {
                let mut command = Command::new(&self.config.twig);
                command
                    .arg("serve")
                    .arg(&host_worktree)
                    .arg(&host_runs)
                    .arg(sid)
                    .current_dir(&host_worktree)
                    .env("TWIG_SUBAGENT", "1");
                if let Some(ap) = allowed_paths_env.filter(|s| !s.is_empty()) {
                    command.env("TWIG_ALLOWED_PATHS", ap);
                }
                if let Some((bb_file, peer, seq)) = blackboard_env {
                    command
                        .env(super::blackboard::BLACKBOARD_FILE_ENV, bb_file)
                        .env(super::blackboard::BLACKBOARD_PEER_ENV, peer)
                        .env(super::blackboard::BLACKBOARD_SEQ_ENV, seq.to_string());
                }
                if fork_cache_safe {
                    command.env("TWIG_FORK_CACHE_SAFE", "1");
                }
                command
            }
        };

        let provider = crate::llm::Provider::new();
        let resolved_model = model_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| provider.roles().get(role.as_str()).to_owned());

        // External CLI worker bridge (`cli:codex`, `cli:claude`, `cli:agy`, `cli:gemini`) running
        // inside the isolated Git worktree with native JSONL trajectory capture, `.jsonl` ledger
        // persistence, stateful `codex exec resume` / `claude --resume`, and `ask_parent` support.
        if is_cli_model(&resolved_model) {
            let record_path = host_runs.join(format!("{sid}.jsonl"));
            let clean_task = task.replace(
                "/runs/review.diff",
                &host_runs.join("review.diff").display().to_string(),
            );
            let (prev_thread, mut effective_task, has_prior) =
                resolve_cli_subagent_handoff(&record_path, &resolved_model, &clean_task);
            if let Some(cb) = on_event {
                cb(json!({
                    "ev": "subagent.progress",
                    "activity": format!("running {resolved_model}"),
                    "turns": 1,
                    "tool_count": 0
                }));
            }
            if !has_prior && role != Role::Reviewer {
                effective_task.push_str(
                    "\n\n[Subagent Protocol: If blocked on a genuine requirement ambiguity that only the parent coordinator agent can decide, end with a JSON object {\"ask_parent\": {\"question\": \"...\", \"context\": \"...\", \"options\": [...]}} and stop; the parent agent will reply and resume your thread.]",
                );
            }
            let mut ext_cmd = build_stream_command(
                &resolved_model,
                &effective_task,
                role.read_only(),
                Some(&host_worktree),
                effort_override,
                prev_thread.as_deref(),
            )
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            let mut cli_state = CliStreamState::for_spec(&resolved_model)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            let mut cli_events: Vec<Value> = Vec::new();
            let mut live_turns: u32 = 1;
            let mut live_tools: u32 = 0;
            let mut capture = run_process_cancellable(
                &mut ext_cmd,
                &[],
                self.config.timeout,
                self.config.max_output_bytes,
                control,
                &mut |line| {
                    let mut sink_fn = |mut ev: Value| {
                        let kind = ev["ev"].as_str().unwrap_or("");
                        if kind == "tool.started" {
                            live_tools = live_tools.saturating_add(1);
                        }
                        if let Some(cb) = on_event {
                            if let Some((activity, next_turns)) =
                                summarize_child_progress_event(&ev, live_turns)
                            {
                                live_turns = next_turns;
                                cb(json!({
                                    "ev": "subagent.progress",
                                    "activity": activity,
                                    "turns": live_turns,
                                    "tool_count": live_tools
                                }));
                            }
                            if kind == "tool.output" {
                                if let Some(t) = ev["text"].as_str() {
                                    if t.len() > 4096 {
                                        let clipped: String = t.chars().take(2048).collect();
                                        ev["text"] = Value::String(clipped);
                                    }
                                }
                            }
                            cb(json!({
                                "ev": "subagent.stream",
                                "child": ev.clone()
                            }));
                        }
                        cli_events.push(ev);
                    };
                    let mut opt_sink: Option<&mut dyn FnMut(Value)> = Some(&mut sink_fn);
                    cli_state.feed_line(line, &mut opt_sink);
                },
            )?;
            let mut active_prev_thread = prev_thread;
            if active_prev_thread.is_some() && !capture.timed_out && capture.exit_code != Some(0) {
                active_prev_thread = None;
                let fb_prompt = format_full_subagent_fallback(&record_path, &clean_task);
                let mut fb_cmd = build_stream_command(
                    &resolved_model,
                    &fb_prompt,
                    role.read_only(),
                    Some(&host_worktree),
                    effort_override,
                    None,
                )
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                cli_state = CliStreamState::for_spec(&resolved_model)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
                cli_events.clear();
                capture = run_process_cancellable(
                    &mut fb_cmd,
                    &[],
                    self.config.timeout,
                    self.config.max_output_bytes,
                    control,
                    &mut |line| {
                        let mut no_sink: Option<&mut dyn FnMut(Value)> = None;
                        cli_state.feed_line(line, &mut no_sink);
                    },
                )?;
            }
            let (full_text, cli_usage, thread_id) =
                cli_state.finish_subagent(&capture.stdout, &capture.stderr, active_prev_thread);
            let ok = capture.exit_code == Some(0) && !capture.timed_out;
            let pending_question = finalize_cli_turn(
                &record_path,
                sid,
                &host_worktree,
                self.parent_sid.as_deref(),
                role.as_str(),
                &resolved_model,
                thread_id.as_deref(),
                task,
                &full_text,
                ok,
                &cli_usage,
                &mut cli_events,
            );
            let (approved, review_summary, blockers, suggestions, review_grounding) =
                if role == Role::Reviewer && ok && pending_question.is_none() {
                    let review_diff = std::fs::read_to_string(host_runs.join("review.diff")).ok();
                    parse_reviewer_verdict(&full_text, review_diff.as_deref())
                } else {
                    (None, None, Vec::new(), Vec::new(), None)
                };
            let reason = if pending_question.is_some() {
                "awaiting_parent"
            } else if ok {
                "final"
            } else {
                "cli_error"
            };
            return Ok(SubagentResult {
                sid: sid.to_owned(),
                role: role.as_str().into(),
                worktree: host_worktree,
                run_dir: host_runs,
                output: full_text.clone(),
                exit_code: capture.exit_code,
                timed_out: capture.timed_out,
                truncated: capture.truncated,
                events: cli_events,
                result: Some(json!({
                    "done": ok && pending_question.is_none(),
                    "reason": reason,
                    "text": full_text,
                    "runner": resolved_model,
                    "question": pending_question,
                })),
                diff_stat: None,
                patch_artifact: None,
                trajectory: None,
                trajectory_artifact: None,
                pending_question,
                cli_thread_id: thread_id,
                approved,
                review_summary,
                blockers,
                suggestions,
                review_grounding,
            });
        }

        for key in ["TWIG_BASE_URL", "TWIG_API_KEY"] {
            if let Ok(value) = std::env::var(key) {
                command.env(key, value);
            }
        }
        if let Some(ref p) = self.parent_sid {
            command.env("TWIG_PARENT_SID", p);
        } else if let Ok(value) = std::env::var("TWIG_PARENT_SID") {
            command.env("TWIG_PARENT_SID", value);
        }
        command.env("TWIG_MODEL", &resolved_model);

        let resolved_effort = effort_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| provider.role_effort(role.as_str()))
            .or_else(|| provider.effort());
        if let Some(eff) = resolved_effort {
            command.env("TWIG_EFFORT", eff);
        }

        let mut request = String::new();
        if role.read_only() {
            request.push_str(&format!(
                "{}\n",
                json!({"id":0,"method":"mode.set","params":{"read_only":true}})
            ));
        }
        let host_home_prefix = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .map(|h| format!("{}/", h.trim_end_matches('/')));
        let mut normalized_task = if let Some(ref hp) = host_home_prefix {
            task.replace("~/", hp)
        } else {
            task.to_owned()
        };
        if !use_bwrap {
            normalized_task = normalized_task.replace(
                "/runs/review.diff",
                &host_runs.join("review.diff").display().to_string(),
            );
        }
        let mut effective_task = format!(
            "[Workspace root (cwd): `.` — inspect target files directly via relative paths like `src/...`]\n{normalized_task}"
        );
        if fork_cache_safe {
            effective_task = format!(
                "[Delegated Cache-Safe Fork: you inherited the parent session's full warm KV-cache prefix verbatim. Do NOT call `subagent` or `ask_user`; complete your delegated task concisely and return verified findings to the parent.]\n{effective_task}"
            );
        }
        if let Some(role_card) = super::blackboard::load_role_note(orig_repo, role.as_str()) {
            effective_task = format!(
                "[Role Protocol Card (.twig/notes/{}.md)]\n{role_card}\n\n{effective_task}",
                role.as_str()
            );
        }
        request.push_str(&format!(
            "{}\n",
            json!({"id":1,"method":"turn","params":{"input":effective_task,"role":role.as_str()}})
        ));
        let mut live_turns: u32 = 0;
        let mut live_tools: u32 = 0;
        let capture = run_process_cancellable(
            &mut command,
            request.as_bytes(),
            self.config.timeout,
            self.config.max_output_bytes,
            control,
            &mut |line| {
                let Some(cb) = on_event else {
                    return;
                };
                if !line.starts_with('{') || !line.contains("\"ev\"") {
                    return;
                }
                let Ok(mut ev) = serde_json::from_str::<Value>(line) else {
                    return;
                };
                let kind = ev["ev"].as_str().unwrap_or("");
                if kind == "tool.started" {
                    live_tools = live_tools.saturating_add(1);
                }
                if let Some((activity, next_turns)) =
                    summarize_child_progress_event(&ev, live_turns)
                {
                    live_turns = next_turns;
                    cb(json!({
                        "ev": "subagent.progress",
                        "activity": activity,
                        "turns": live_turns,
                        "tool_count": live_tools
                    }));
                }
                if matches!(
                    kind,
                    "turn.started"
                        | "model.reasoning"
                        | "model.delta"
                        | "tool.started"
                        | "tool.output"
                        | "tool.completed"
                        | "subagent.ask"
                        | "model.retry"
                ) {
                    if kind == "tool.output" {
                        if let Some(t) = ev["text"].as_str() {
                            if t.len() > 4096 {
                                let clipped: String = t.chars().take(2048).collect();
                                ev["text"] = Value::String(clipped);
                            }
                        }
                    }
                    cb(json!({
                        "ev": "subagent.stream",
                        "child": ev
                    }));
                }
            },
        )?;
        let mut raw = String::from_utf8_lossy(&capture.stdout).into_owned();
        raw.push_str(&String::from_utf8_lossy(&capture.stderr));
        let mut events = Vec::new();
        let mut result_value = None;
        for line in raw.lines() {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                if value.get("ev").is_some() {
                    events.push(value);
                } else if value["id"] == 1 {
                    result_value = value
                        .get("result")
                        .cloned()
                        .or_else(|| value.get("error").cloned());
                }
            }
        }
        let (approved, review_summary, blockers, suggestions, review_grounding) =
            if role == Role::Reviewer
                && capture.exit_code == Some(0)
                && !capture.timed_out
                && !capture.truncated
            {
                let review_diff = std::fs::read_to_string(host_runs.join("review.diff")).ok();
                result_value
                    .as_ref()
                    .filter(|r| r["done"] == true && r["reason"] == "final")
                    .and_then(|r| r.get("text"))
                    .and_then(Value::as_str)
                    .map(|txt| parse_reviewer_verdict(txt, review_diff.as_deref()))
                    .unwrap_or((None, None, Vec::new(), Vec::new(), None))
            } else {
                (None, None, Vec::new(), Vec::new(), None)
            };
        let pending_question = result_value
            .as_ref()
            .filter(|r| r["reason"] == "awaiting_parent")
            .and_then(|r| r.get("question"))
            .cloned();
        Ok(SubagentResult {
            sid: sid.to_owned(),
            role: role.as_str().into(),
            worktree: host_worktree,
            run_dir: host_runs,
            output: raw,
            exit_code: capture.exit_code,
            timed_out: capture.timed_out,
            truncated: capture.truncated,
            events,
            result: result_value,
            diff_stat: None,
            patch_artifact: None,
            trajectory: None,
            trajectory_artifact: None,
            pending_question,
            cli_thread_id: None,
            approved,
            review_summary,
            blockers,
            suggestions,
            review_grounding,
        })
    }
}

#[allow(clippy::type_complexity)]
fn parse_reviewer_verdict(
    raw_text: &str,
    review_diff: Option<&str>,
) -> (
    Option<bool>,
    Option<String>,
    Vec<Value>,
    Vec<Value>,
    Option<Value>,
) {
    let Some(review) = extract_json_object(raw_text) else {
        return (None, None, Vec::new(), Vec::new(), None);
    };
    let mut blks = review
        .get("blockers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let sugs = review
        .get("suggestions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut app = review
        .get("approved")
        .and_then(Value::as_bool)
        .unwrap_or(blks.is_empty())
        && blks.is_empty();
    let mut summary = review
        .get("summary")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();

    let extract_notes = |key: &str| -> Vec<String> {
        review
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .take(4)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    let assumptions = extract_notes("assumptions");
    let unverified = extract_notes("unverified_edges");
    if !assumptions.is_empty() {
        if !summary.is_empty() {
            summary.push('\n');
        }
        summary.push_str("Assumptions: ");
        summary.push_str(&assumptions.join("; "));
    }
    if !unverified.is_empty() {
        if !summary.is_empty() {
            summary.push('\n');
        }
        summary.push_str("Unverified edges: ");
        summary.push_str(&unverified.join("; "));
    }

    let grounding_val = review_diff.map(|diff| {
        let g = crate::runtime::steward::score_review_grounding(diff, &review.to_string(), "");
        if app && !g.grounded {
            app = false;
            blks.push(json!({
                "file": "<diff>",
                "trigger": "diff-grounding",
                "issue": format!(
                    "Approval rejected by zero-token diff-grounding check (score {}/{}; {} files, {} symbols cited). Re-review citing exact changed files and symbols.",
                    g.score, g.required, g.file_hits, g.symbol_hits
                )
            }));
            if !summary.is_empty() {
                summary.push('\n');
            }
            summary.push_str(&format!(
                "[diff-grounding failed: score {}/{} — hollow approval blocked]",
                g.score, g.required
            ));
        } else if g.required > 0 {
            if !summary.is_empty() {
                summary.push('\n');
            }
            summary.push_str(&format!(
                "[diff-grounded: score {}/{} ({} file(s), {} symbol(s))]",
                g.score, g.required, g.file_hits, g.symbol_hits
            ));
        }
        serde_json::to_value(&g).unwrap_or(Value::Null)
    });

    let sum_opt = (!summary.is_empty()).then_some(summary);
    (Some(app), sum_opt, blks, sugs, grounding_val)
}

#[cfg(test)]
mod tests;
