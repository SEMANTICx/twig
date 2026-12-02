//! Web Cockpit workspace operations: isolated Git worktree provisioning with
//! `worktree_symlinks` & `worktree_setup.sh`, stateful per-worktree terminal
//! (`cwd` persistence + `@terminal` context block), local listening port discovery,
//! and multi-scope Git diff (`uncommitted`, `branch`, `turn:<n>`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::{broadcast_sse, dispatch_background_turn, hub, url_decode_simple, WebState};
use crate::config::paths;
use crate::exec::{run_process, shell_command};
use crate::runtime::bot::is_bot_home;
use crate::runtime::git_ops::{
    capture_worktree_snapshot, detect_default_base_branch, primary_worktree_path,
    setup_new_worktree,
};
use crate::runtime::policy::{is_sensitive_secret_path, Policy, Tier};
use crate::runtime::session::{locate_session_jsonl, scan_sessions, session_worktree};

pub(crate) struct TermSession {
    pub(super) cwd: PathBuf,
    pub(super) history: Vec<Value>,
    pub(super) tail_text: String,
}

fn worktree_key(wt: &Path) -> String {
    wt.canonicalize()
        .unwrap_or_else(|_| wt.to_path_buf())
        .display()
        .to_string()
}

pub(super) fn sanitize_branch_prefix(raw: Option<&str>) -> String {
    let cleaned: String = raw
        .unwrap_or("twig/")
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/'))
        .collect::<String>()
        .trim_matches('/')
        .chars()
        .take(24)
        .collect();
    if cleaned.is_empty() {
        "twig/".to_owned()
    } else {
        format!("{cleaned}/")
    }
}

pub(super) fn provision_isolated_worktree(
    base_repo: &Path,
    raw_slug: &str,
    branch_prefix: Option<&str>,
) -> Result<PathBuf, String> {
    let slug: String = raw_slug
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect();
    if slug.is_empty() {
        return Err("invalid worktree slug".into());
    }
    let primary = primary_worktree_path(base_repo).unwrap_or_else(|| base_repo.to_path_buf());
    let repo_name = primary
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repo".into());
    let wt_root = primary
        .parent()
        .map(|p| p.join(".twig-worktrees"))
        .unwrap_or_else(|| paths::state_dir().join("worktrees"));
    std::fs::create_dir_all(&wt_root).map_err(|e| format!("create worktree dir: {e}"))?;
    let dst = wt_root.join(format!("{repo_name}-{slug}"));
    if !dst.exists() {
        let prefix = sanitize_branch_prefix(branch_prefix);
        let branch = format!("{prefix}{slug}");
        let add = Command::new("git")
            .arg("-C")
            .arg(&primary)
            .args(["worktree", "add", "-b", &branch])
            .arg(&dst)
            .output()
            .map_err(|e| format!("git worktree add: {e}"))?;
        if !add.status.success() {
            let fallback = Command::new("git")
                .arg("-C")
                .arg(&primary)
                .args(["worktree", "add"])
                .arg(&dst)
                .arg(&branch)
                .output()
                .map_err(|e| format!("git worktree add existing: {e}"))?;
            if !fallback.status.success() {
                return Err(format!(
                    "git worktree add failed: {}",
                    String::from_utf8_lossy(&fallback.stderr).trim()
                ));
            }
        }
        setup_new_worktree(&primary, &dst, true);
    }
    Ok(dst.canonicalize().unwrap_or(dst))
}

pub(super) fn discard_worktree_file(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let rel = req["file"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("file path required")?;
    if rel.starts_with('/')
        || Path::new(rel).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("invalid relative file path".into());
    }
    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), default_repo)?;
    let _ = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["reset", "-q", "HEAD", "--", rel])
        .output();
    let co = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["checkout", "--", rel])
        .output()
        .map_err(|e| format!("git checkout: {e}"))?;
    if !co.status.success() {
        let cl = Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args(["clean", "-f", "--", rel])
            .output()
            .map_err(|e| format!("git clean: {e}"))?;
        if !cl.status.success() {
            return Err(format!(
                "discard failed: {}",
                String::from_utf8_lossy(&co.stderr).trim()
            ));
        }
    }
    Ok(json!({"discarded": rel}))
}

/// Discover active local TCP listening ports (`>= 1024`) from `/proc/net/tcp*` on Linux
/// without spawning external tools, excluding `twig web` itself and the gateway default `3425`.
pub(super) fn scan_local_listening_ports(exclude_port: u16) -> Vec<u16> {
    let mut ports = Vec::new();
    for proc_file in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Ok(raw) = std::fs::read_to_string(proc_file) else {
            continue;
        };
        for line in raw.lines().skip(1) {
            let cols: Vec<&str> = line.split_whitespace().collect();
            if cols.len() < 4 || cols[3] != "0A" {
                continue;
            }
            let Some((_, port_hex)) = cols[1].rsplit_once(':') else {
                continue;
            };
            let Ok(port) = u16::from_str_radix(port_hex, 16) else {
                continue;
            };
            if port >= 1024 && port != exclude_port && port != 3425 && !ports.contains(&port) {
                ports.push(port);
            }
        }
    }
    ports.sort_unstable();
    ports.truncate(16);
    ports
}

pub(super) fn collect_terminal_state(query: &str, state: &Arc<WebState>) -> Value {
    let wt = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("wt="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.default_repo.clone());
    let key = worktree_key(&wt);
    let (cwd, history) = state
        .terminals
        .lock()
        .ok()
        .and_then(|g| {
            g.get(&key)
                .map(|t| (t.cwd.display().to_string(), t.history.clone()))
        })
        .unwrap_or_else(|| (key, Vec::new()));
    json!({
        "cwd": cwd,
        "history": history,
        "ports": scan_local_listening_ports(state.listen_port),
    })
}

pub(super) fn run_quick_shell(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), &state.default_repo)?;
    let key = worktree_key(&wt);

    if req["action"].as_str() == Some("clear") {
        let mut cur_cwd = wt.canonicalize().unwrap_or(wt);
        if let Ok(mut map) = state.terminals.lock() {
            if let Some(sess) = map.get_mut(&key) {
                sess.history.clear();
                sess.tail_text.clear();
                cur_cwd = sess.cwd.clone();
            }
        }
        return Ok(json!({
            "cleared": true,
            "cwd": cur_cwd.display().to_string(),
            "ports": scan_local_listening_ports(state.listen_port),
        }));
    }

    let command = req["command"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("command required")?;
    let tier = Policy::new().classify(command);
    if tier == Tier::Deny {
        return Err(
            "refused by policy: destructive, secret-reading, or control-plane command requires interactive TUI approval"
                .into(),
        );
    }

    let start_cwd = state
        .terminals
        .lock()
        .ok()
        .and_then(|g| g.get(&key).map(|t| t.cwd.clone()))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| wt.canonicalize().unwrap_or_else(|_| wt.clone()));

    const PWD_MARKER: &str = "__TWIG_PWD__:";
    #[cfg(unix)]
    let wrapped = format!(
        "{command}\n__twig_ec=$?\nprintf '\\n{PWD_MARKER}%s\\n' \"$PWD\"\nexit $__twig_ec"
    );
    #[cfg(not(unix))]
    let wrapped = command.to_owned();

    let mut cmd = shell_command(&wrapped);
    cmd.current_dir(&start_cwd);
    let out = run_process(&mut cmd, &[], Duration::from_secs(20), 65_536)
        .map_err(|e| format!("shell exec: {e}"))?;

    let raw_stdout = String::from_utf8_lossy(&out.stdout);
    let mut new_cwd = start_cwd.clone();
    let mut clean_lines: Vec<&str> = Vec::new();
    for line in raw_stdout.lines() {
        if let Some(p) = line.strip_prefix(PWD_MARKER) {
            let pb = PathBuf::from(p.trim());
            if pb.is_dir() {
                new_cwd = pb;
            }
        } else {
            clean_lines.push(line);
        }
    }
    let mut stdout_str = clean_lines.join("\n");
    if raw_stdout.ends_with('\n') && !stdout_str.is_empty() {
        stdout_str.push('\n');
    }
    let stderr_str = String::from_utf8_lossy(&out.stderr).into_owned();
    let exit_code = out.exit_code.unwrap_or(-1);

    if let Ok(mut map) = state.terminals.lock() {
        let entry = map.entry(key).or_insert_with(|| TermSession {
            cwd: start_cwd.clone(),
            history: Vec::new(),
            tail_text: String::new(),
        });
        entry.cwd = new_cwd.clone();
        entry.history.push(json!({
            "cmd": command,
            "cwd": start_cwd.display().to_string(),
            "exit_code": exit_code,
            "timed_out": out.timed_out,
            "stdout": stdout_str,
            "stderr": stderr_str,
        }));
        if entry.history.len() > 24 {
            let drop_n = entry.history.len() - 24;
            entry.history.drain(0..drop_n);
        }
        let mut block = format!("$ {command} (exit {exit_code})\n");
        if !stdout_str.trim().is_empty() {
            block.push_str(stdout_str.trim_end());
            block.push('\n');
        }
        if !stderr_str.trim().is_empty() {
            block.push_str(stderr_str.trim_end());
            block.push('\n');
        }
        entry.tail_text.push_str(&block);
        if entry.tail_text.len() > 16_384 {
            let keep: String = entry
                .tail_text
                .chars()
                .rev()
                .take(12_000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            entry.tail_text = keep;
        }
    }

    Ok(json!({
        "exit_code": exit_code,
        "timed_out": out.timed_out,
        "tier": tier.as_str(),
        "cwd": new_cwd.display().to_string(),
        "stdout": stdout_str,
        "stderr": stderr_str,
        "ports": scan_local_listening_ports(state.listen_port),
    }))
}

pub(super) fn expand_terminal_mention(prompt: &str, repo: &Path, state: &Arc<WebState>) -> String {
    if !prompt.contains("@terminal") || prompt.contains("<terminal_context ") {
        return prompt.to_owned();
    }
    let key = worktree_key(repo);
    let snap = state
        .terminals
        .lock()
        .ok()
        .and_then(|g| g.get(&key).map(|t| (t.cwd.display().to_string(), t.tail_text.clone())));
    match snap {
        Some((cwd, tail)) if !tail.trim().is_empty() => format!(
            "{prompt}\n\n<terminal_context cwd=\"{cwd}\">\n{}\n</terminal_context>",
            tail.trim_end()
        ),
        _ => prompt.to_owned(),
    }
}

/// Expand `@terminal`, `@diff`, `@staged`, and `@path/to/file#L10-50` mentions in Web prompts,
/// matching TUI's `build_turn_params` behavior so autocomplete tokens always attach real context.
pub(super) fn expand_web_mentions(prompt: &str, repo: &Path, state: &Arc<WebState>) -> String {
    let mut out = expand_terminal_mention(prompt, repo, state);
    let mut blocks: Vec<String> = Vec::new();
    let has_tok = |tok: &str| {
        prompt
            .split_whitespace()
            .any(|w| w.trim_matches(|c: char| ",.;:()[]\"'".contains(c)) == tok)
    };
    if has_tok("@diff") {
        if let Ok(o) = Command::new("git").arg("-C").arg(repo).args(["diff", "HEAD"]).output() {
            let body: String = String::from_utf8_lossy(&o.stdout).chars().take(32_000).collect();
            if !body.trim().is_empty() {
                blocks.push(format!("<context source=\"@diff\">\n{}\n</context>", body.trim_end()));
            }
        }
    }
    if has_tok("@staged") {
        if let Ok(o) = Command::new("git").arg("-C").arg(repo).args(["diff", "--cached"]).output() {
            let body: String = String::from_utf8_lossy(&o.stdout).chars().take(32_000).collect();
            if !body.trim().is_empty() {
                blocks.push(format!("<context source=\"@staged\">\n{}\n</context>", body.trim_end()));
            }
        }
    }
    if let Ok(canon_repo) = repo.canonicalize() {
        for raw_tok in prompt.split_whitespace() {
            let tok = raw_tok.trim_matches(|c: char| ",.;:()[]\"'".contains(c));
            let Some(rest) = tok.strip_prefix('@') else { continue };
            let split = rest
                .split_once("#L")
                .or_else(|| rest.split_once("#l"))
                .or_else(|| rest.split_once(':'));
            let Some((rel, range_str)) = split else { continue };
            if rel.is_empty() || is_sensitive_secret_path(rel) {
                continue;
            }
            let (s_raw, e_raw) = match range_str.split_once('-') {
                Some((a, b)) => (a, b.trim_start_matches(['L', 'l'])),
                None => (range_str, range_str),
            };
            let (Ok(lo), Ok(hi)) = (s_raw.parse::<usize>(), e_raw.parse::<usize>()) else {
                continue;
            };
            if lo == 0 || hi < lo {
                continue;
            }
            let Ok(cf) = canon_repo.join(rel).canonicalize() else { continue };
            if !cf.starts_with(&canon_repo) || !cf.is_file() || is_sensitive_secret_path(&cf.to_string_lossy()) {
                continue;
            }
            if let Ok(content) = std::fs::read_to_string(&cf) {
                let lines: Vec<&str> = content.lines().collect();
                let end = hi.min(lines.len()).min(lo + 250);
                if lo <= end {
                    let mut excerpt = String::new();
                    for idx in lo..=end {
                        if let Some(l) = lines.get(idx - 1) {
                            excerpt.push_str(&format!("{idx:>4} | {l}\n"));
                        }
                    }
                    blocks.push(format!(
                        "<context source=\"@{rel}#L{lo}-{end}\">\n{}\n</context>",
                        excerpt.trim_end()
                    ));
                }
            }
        }
    }
    if !blocks.is_empty() {
        out.push_str("\n\n");
        out.push_str(&blocks.join("\n\n"));
    }
    out
}

fn load_session_snapshots(sid: &str) -> Vec<String> {
    let Some(p) = locate_session_jsonl(sid) else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(p) else {
        return Vec::new();
    };
    let mut snaps = Vec::new();
    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v["kind"] == "turn.snapshot" {
            if let Some(t) = v["data"]["tree"]
                .as_str()
                .or_else(|| v["tree"].as_str())
                .filter(|s| !s.is_empty())
            {
                snaps.push(t.to_owned());
            }
        } else if v["kind"] == "session.rewound" {
            let n = v["data"]["turns"]
                .as_u64()
                .or_else(|| v["turns"].as_u64())
                .unwrap_or(1) as usize;
            snaps.truncate(snaps.len().saturating_sub(n));
        }
    }
    snaps
}

pub(super) fn collect_scoped_diff(query: &str, default_repo: &Path) -> Result<Value, String> {
    let sid = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("sid="))
        .map(url_decode_simple)
        .unwrap_or_default();
    let scope = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("scope="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "uncommitted".into());
    let ignore_ws = query
        .split('&')
        .any(|kv| kv == "ignore_ws=1" || kv == "w=1");
    let wt_q = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("wt="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty());
    let wt = if let Some(ref raw_w) = wt_q {
        hub::resolve_allowed_web_workspace(Some(raw_w), default_repo)?
    } else {
        (!sid.is_empty())
            .then(|| session_worktree(&sid))
            .flatten()
            .and_then(|s| hub::resolve_allowed_web_workspace(Some(&s), default_repo).ok())
            .unwrap_or_else(|| default_repo.to_path_buf())
    };

    let snaps = if sid.is_empty() {
        Vec::new()
    } else {
        load_session_snapshots(&sid)
    };

    let run_git_diff = |extra_args: &[&str]| -> String {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&wt).arg("diff");
        if ignore_ws {
            cmd.arg("-w");
        }
        cmd.args(extra_args);
        cmd.output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .chars()
                    .take(128_000)
                    .collect()
            })
            .unwrap_or_default()
    };

    let diff = if scope == "branch" {
        let base = detect_default_base_branch(&wt);
        let mb = Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args(["merge-base", "HEAD", &base])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty());
        match mb {
            Some(ref oid) => run_git_diff(&[oid.as_str()]),
            None => run_git_diff(&["HEAD"]),
        }
    } else if let Some(turn_str) = scope.strip_prefix("turn:") {
        let idx = turn_str
            .parse::<usize>()
            .ok()
            .filter(|&n| n >= 1)
            .map(|n| n - 1)
            .ok_or("invalid turn index")?;
        let Some(before) = snaps.get(idx).filter(|s| !s.is_empty()) else {
            return Ok(json!({
                "scope": scope,
                "ignore_ws": ignore_ws,
                "turn_count": snaps.len(),
                "diff": "",
            }));
        };
        let after = snaps
            .get(idx + 1)
            .filter(|s| !s.is_empty())
            .cloned()
            .or_else(|| capture_worktree_snapshot(&wt));
        match after {
            Some(ref aft) => run_git_diff(&[before.as_str(), aft.as_str()]),
            None => String::new(),
        }
    } else {
        run_git_diff(&["HEAD"])
    };

    Ok(json!({
        "scope": scope,
        "ignore_ws": ignore_ws,
        "turn_count": snaps.len(),
        "diff": diff,
    }))
}

#[derive(Clone)]
struct WorktreeEntry {
    path: PathBuf,
    branch: String,
    head: String,
    dirty: bool,
    merged: bool,
    unchanged: bool,
    age_days: u64,
    is_primary: bool,
}

fn scan_repo_worktrees(repo: &Path) -> Result<(String, Vec<WorktreeEntry>), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .map_err(|e| format!("git worktree list: {e}"))?;
    if !out.status.success() {
        return Ok((String::new(), Vec::new()));
    }
    let base = detect_default_base_branch(repo);
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut entries = Vec::new();
    let mut cur_path: Option<PathBuf> = None;
    let mut cur_head = String::new();
    let mut cur_branch = String::new();
    let mut idx = 0usize;

    let mut flush = |path: PathBuf, head: String, branch: String, is_primary: bool| {
        let dirty = path.is_dir()
            && Command::new("git")
                .arg("-C")
                .arg(&path)
                .args(["status", "--porcelain"])
                .output()
                .ok()
                .is_some_and(|o| !o.stdout.is_empty());
        let merged = !is_primary
            && !base.is_empty()
            && !head.is_empty()
            && Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["merge-base", "--is-ancestor", &head, &base])
                .status()
                .ok()
                .is_some_and(|s| s.success());
        let unchanged = !is_primary
            && !base.is_empty()
            && !head.is_empty()
            && Command::new("git")
                .arg("-C")
                .arg(repo)
                .args(["rev-list", "--count", &format!("{base}..{head}")])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
                == Some(0);
        let age_days = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| now_secs.saturating_sub(d.as_secs()) / 86_400)
            .unwrap_or(0);
        entries.push(WorktreeEntry {
            path,
            branch,
            head: head.chars().take(8).collect(),
            dirty,
            merged,
            unchanged,
            age_days,
            is_primary,
        });
    };

    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            if let Some(prev) = cur_path.take() {
                flush(prev, std::mem::take(&mut cur_head), std::mem::take(&mut cur_branch), idx == 0);
                idx += 1;
            }
            cur_path = Some(PathBuf::from(p.trim()));
        } else if let Some(h) = line.strip_prefix("HEAD ") {
            cur_head = h.trim().to_owned();
        } else if let Some(b) = line.strip_prefix("branch ") {
            cur_branch = b.trim().strip_prefix("refs/heads/").unwrap_or(b.trim()).to_owned();
        }
    }
    if let Some(prev) = cur_path.take() {
        flush(prev, cur_head, cur_branch, idx == 0);
    }
    Ok((base, entries))
}

pub(super) fn list_managed_worktrees(query: &str, default_repo: &Path) -> Result<Value, String> {
    let wt_raw = query.split('&').find_map(|kv| kv.strip_prefix("wt=")).map(url_decode_simple);
    let repo = hub::resolve_allowed_web_workspace(wt_raw.as_deref(), default_repo)?;
    let (base, entries) = scan_repo_worktrees(&repo)?;
    let items: Vec<Value> = entries
        .into_iter()
        .filter(|e| !e.is_primary)
        .map(|e| {
            json!({
                "path": e.path.display().to_string(),
                "name": e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "branch": e.branch,
                "head": e.head,
                "dirty": e.dirty,
                "merged": e.merged,
                "unchanged": e.unchanged,
                "age_days": e.age_days,
            })
        })
        .collect();
    Ok(json!({ "base": base, "items": items }))
}

pub(super) fn cleanup_managed_worktrees(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let repo = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), default_repo)?;
    let action = req["action"].as_str().unwrap_or("prune");
    let (_, entries) = scan_repo_worktrees(&repo)?;
    let secondary: Vec<WorktreeEntry> = entries.into_iter().filter(|e| !e.is_primary).collect();

    let mut removed = Vec::new();
    let mut kept = Vec::new();
    let mut failed = Vec::new();

    let remove_one = |e: &WorktreeEntry, force: bool, removed: &mut Vec<String>, failed: &mut Vec<String>| {
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        let res = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(&args)
            .arg(&e.path)
            .output();
        match res {
            Ok(o) if o.status.success() => removed.push(e.path.display().to_string()),
            Ok(o) => failed.push(format!(
                "{}: {}",
                e.path.display(),
                String::from_utf8_lossy(&o.stderr).trim()
            )),
            Err(err) => failed.push(format!("{}: {err}", e.path.display())),
        }
    };

    if action == "remove" {
        let target = req["path"].as_str().ok_or("path required")?;
        let force = req["force"].as_bool().unwrap_or(false);
        let canon = Path::new(target)
            .canonicalize()
            .unwrap_or_else(|_| PathBuf::from(target));
        let Some(entry) = secondary
            .iter()
            .find(|e| e.path.canonicalize().unwrap_or_else(|_| e.path.clone()) == canon)
        else {
            return Err("worktree not found or is primary checkout".into());
        };
        if entry.dirty && !force {
            return Err("refused: worktree has uncommitted changes (pass force=true)".into());
        }
        // Clean worktrees may still contain gitignored symlinks/build artifacts (e.g. node_modules)
        // which git refuses to remove without --force even when `git status --porcelain` is empty.
        remove_one(entry, force || !entry.dirty, &mut removed, &mut failed);
    } else {
        let rm_merged = req["merged"].as_bool().unwrap_or(true);
        let rm_unchanged = req["unchanged"].as_bool().unwrap_or(true);
        let inactive_days = req["inactive_days"].as_u64();
        for e in &secondary {
            if e.dirty {
                kept.push(e.path.display().to_string());
                continue;
            }
            let eligible = (rm_merged && e.merged)
                || (rm_unchanged && e.unchanged)
                || inactive_days.is_some_and(|d| e.age_days >= d);
            if eligible {
                remove_one(e, true, &mut removed, &mut failed);
            } else {
                kept.push(e.path.display().to_string());
            }
        }
        let _ = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(["worktree", "prune"])
            .output();
    }

    Ok(json!({ "removed": removed, "kept": kept, "failed": failed }))
}

fn parse_skill_visual_meta(raw: &str) -> (Vec<String>, Option<String>, Option<String>) {
    let mut swatches = Vec::new();
    let mut mood = None;
    let mut sample_font = None;
    let Some(rest) = raw.strip_prefix("---\n").or_else(|| raw.strip_prefix("---\r\n")) else {
        return (swatches, mood, sample_font);
    };
    let Some((fm, _)) = rest.split_once("\n---") else {
        return (swatches, mood, sample_font);
    };
    for line in fm.lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("swatches:") {
            for part in v.trim().trim_matches(|c| c == '[' || c == ']').split(',') {
                let hex = part.trim().trim_matches(|c| c == '"' || c == '\'');
                if hex.starts_with('#')
                    && matches!(hex.len(), 4 | 7)
                    && hex[1..].chars().all(|c| c.is_ascii_hexdigit())
                {
                    swatches.push(hex.to_owned());
                }
            }
        } else if let Some(v) = trimmed.strip_prefix("mood:") {
            let s = v.trim().trim_matches(|c| c == '"' || c == '\'');
            if !s.is_empty() {
                mood = Some(s.to_owned());
            }
        } else if let Some(v) = trimmed.strip_prefix("sample_font:") {
            let s = v.trim().trim_matches(|c| c == '"' || c == '\'');
            if !s.is_empty() {
                sample_font = Some(s.to_owned());
            }
        }
    }
    (swatches, mood, sample_font)
}

fn scan_skill_references(skill_dir: &Path) -> Vec<Value> {
    let ref_dir = skill_dir.join("references");
    let Ok(rd) = std::fs::read_dir(&ref_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md") && p.is_file())
        .collect();
    paths.sort();
    let mut out = Vec::new();
    for p in paths.into_iter().take(16) {
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let raw = std::fs::read_to_string(&p).unwrap_or_default();
        let mut swatches: Vec<String> = Vec::new();
        let mut mood = String::new();
        let mut font = String::new();
        let mut title = fname.trim_end_matches(".md").replace('-', " ");
        for line in raw.lines().take(6) {
            let t = line.trim();
            if let Some(inner) = t.strip_prefix("<!--").and_then(|s| s.strip_suffix("-->")) {
                for seg in inner.split('|') {
                    let s = seg.trim();
                    if let Some(v) = s.strip_prefix("swatches:") {
                        swatches = v
                            .split(',')
                            .map(str::trim)
                            .filter(|h| h.starts_with('#') && matches!(h.len(), 4 | 7))
                            .map(str::to_owned)
                            .collect();
                    } else if let Some(v) = s.strip_prefix("mood:") {
                        mood = v.trim().to_owned();
                    } else if let Some(v) = s.strip_prefix("font:") {
                        font = v.trim().to_owned();
                    }
                }
            } else if let Some(h) = t.strip_prefix("# ") {
                title = h.trim().to_owned();
                break;
            }
        }
        out.push(json!({
            "file": format!("references/{fname}"),
            "title": title,
            "swatches": swatches,
            "mood": mood,
            "sample_font": font,
        }));
    }
    out
}

pub(super) fn enrich_skill_items(wt: &Path, items: &mut [Value]) {
    let vault_dir = std::env::var("TWIG_SKILLS_VAULT")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::data_dir().join("twig-skills-vault"));
    let global_dir = std::env::var("TWIG_SKILLS_DIR")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::config_dir().join("skills"));
    let proj_dir = wt.join(".twig/skills");

    for it in items.iter_mut() {
        let Some(name) = it["name"].as_str().map(str::to_owned) else {
            continue;
        };
        let scope = it["scope"].as_str().unwrap_or("");
        let base = match scope {
            "project" => &proj_dir,
            "global" => &global_dir,
            "vault" => &vault_dir,
            _ => continue,
        };
        let skill_dir = base.join(&name);
        let Ok(raw) = std::fs::read_to_string(skill_dir.join("SKILL.md")) else {
            continue;
        };
        let (swatches, mood, sample_font) = parse_skill_visual_meta(&raw);
        let refs = scan_skill_references(&skill_dir);
        if let Some(obj) = it.as_object_mut() {
            if !swatches.is_empty() {
                obj.insert("swatches".into(), json!(swatches));
            }
            if let Some(m) = mood {
                obj.insert("mood".into(), json!(m));
            }
            if let Some(f) = sample_font {
                obj.insert("sample_font".into(), json!(f));
            }
            if !refs.is_empty() {
                obj.insert("references".into(), json!(refs));
            }
        }
    }
}

pub(super) fn summarize_quota_windows(
    events: &[(u64, String, u64, f64)],
    now_ms: u64,
) -> Value {
    const FIVE_H_MS: u64 = 5 * 3_600 * 1_000;
    const SEVEN_D_MS: u64 = 7 * 86_400 * 1_000;
    #[derive(Default, Clone)]
    struct WinAcc {
        reqs_5h: u64,
        tokens_5h: u64,
        usd_5h: f64,
        oldest_5h_ms: u64,
        reqs_7d: u64,
        tokens_7d: u64,
        usd_7d: f64,
        oldest_7d_ms: u64,
    }
    impl WinAcc {
        fn add(&mut self, ts: u64, tok: u64, usd: f64, cut_5h: u64, cut_7d: u64) {
            if ts > cut_7d {
                self.reqs_7d += 1;
                self.tokens_7d += tok;
                self.usd_7d += usd;
                if self.oldest_7d_ms == 0 || ts < self.oldest_7d_ms {
                    self.oldest_7d_ms = ts;
                }
            }
            if ts > cut_5h {
                self.reqs_5h += 1;
                self.tokens_5h += tok;
                self.usd_5h += usd;
                if self.oldest_5h_ms == 0 || ts < self.oldest_5h_ms {
                    self.oldest_5h_ms = ts;
                }
            }
        }
        fn to_json(&self, key: &str, label: &str) -> Value {
            json!({
                "key": key,
                "label": label,
                "reqs_5h": self.reqs_5h,
                "tokens_5h": self.tokens_5h,
                "usd_5h": (self.usd_5h * 10_000.0).round() / 10_000.0,
                "reset_5h_ms": (self.oldest_5h_ms > 0).then(|| self.oldest_5h_ms + FIVE_H_MS),
                "reqs_7d": self.reqs_7d,
                "tokens_7d": self.tokens_7d,
                "usd_7d": (self.usd_7d * 10_000.0).round() / 10_000.0,
                "reset_7d_ms": (self.oldest_7d_ms > 0).then(|| self.oldest_7d_ms + SEVEN_D_MS),
            })
        }
    }
    let cut_5h = now_ms.saturating_sub(FIVE_H_MS);
    let cut_7d = now_ms.saturating_sub(SEVEN_D_MS);
    let mut overall = WinAcc::default();
    let mut gemini = WinAcc::default();
    let mut claude_gpt = WinAcc::default();
    let mut codex_cli = WinAcc::default();
    for (ts, mdl, tok, usd) in events {
        if *ts == 0 || *ts > now_ms.saturating_add(60_000) {
            continue;
        }
        overall.add(*ts, *tok, *usd, cut_5h, cut_7d);
        let m = mdl.to_ascii_lowercase();
        if m.contains("gemini") || m.contains("hydrogen") || m.contains("argon") {
            gemini.add(*ts, *tok, *usd, cut_5h, cut_7d);
        } else if m.starts_with("cli:") || m.contains("codex") {
            codex_cli.add(*ts, *tok, *usd, cut_5h, cut_7d);
        } else {
            claude_gpt.add(*ts, *tok, *usd, cut_5h, cut_7d);
        }
    }
    let mut pools = vec![
        gemini.to_json("gemini", "Gemini"),
        claude_gpt.to_json("claude", "Claude/GPT"),
    ];
    if codex_cli.reqs_7d > 0 {
        pools.push(codex_cli.to_json("codex", "Codex / CLI"));
    }
    json!({
        "now_ms": now_ms,
        "overall": overall.to_json("overall", "All Providers"),
        "pools": pools,
    })
}

pub(super) fn compute_context_breakdown(wt: &Path) -> Value {
    let tools = crate::runtime::tools::Tools::new(wt);
    let schema = tools.schema();
    let system_tools_bytes = schema.to_string().len();
    let mut tool_items: Vec<(String, usize)> = schema
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|t| {
                    let nm = t["function"]["name"]
                        .as_str()
                        .or_else(|| t["name"].as_str())
                        .unwrap_or("tool")
                        .to_owned();
                    (nm, t.to_string().len())
                })
                .collect()
        })
        .unwrap_or_default();
    tool_items.sort_by_key(|a| std::cmp::Reverse(a.1));

    let skills_bytes = tools.skill_metadata().len();
    let store = super::SkillStore::default_for(Some(wt));
    let mut skill_seen = std::collections::BTreeMap::new();
    for (name, _scope, desc) in store.catalog_for_autocomplete() {
        let key = name.trim().to_ascii_lowercase();
        if !key.is_empty() {
            skill_seen
                .entry(key)
                .or_insert_with(|| (name.clone(), name.len() + desc.len() + 28));
        }
    }
    let skill_items: Vec<Value> = skill_seen
        .into_values()
        .map(|(n, b)| json!({"label": n, "bytes": b}))
        .collect();

    let mcp_active: Vec<Value> = hub::read_mcp_entries(wt)
        .into_iter()
        .filter(|m| m["disabled"] != true)
        .map(|m| json!({"label": m["name"].as_str().unwrap_or("mcp"), "bytes": 680}))
        .collect();
    let mcp_bytes = mcp_active.len() * 680;

    let mut rules_bytes = 0usize;
    let mut rule_items: Vec<Value> = Vec::new();
    for (p, lbl) in [
        (wt.join("AGENTS.md"), "AGENTS.md"),
        (wt.join("CLAUDE.md"), "CLAUDE.md"),
        (wt.join(".twig/preferences.md"), ".twig/preferences.md"),
        (paths::config_dir().join("preferences.md"), "global preferences.md"),
    ] {
        if let Ok(m) = std::fs::metadata(&p) {
            let b = m.len() as usize;
            if b > 0 {
                rules_bytes += b;
                rule_items.push(json!({"label": lbl, "bytes": b}));
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(wt.join(".twig/rules")) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata() {
                let b = m.len() as usize;
                if b > 0 {
                    rules_bytes += b;
                    let nm = e.file_name().to_string_lossy().into_owned();
                    rule_items.push(json!({"label": format!(".twig/rules/{nm}"), "bytes": b}));
                }
            }
        }
    }
    let l1_mem_bytes = std::fs::metadata(wt.join(".twig/memories.jsonl"))
        .map(|m| (m.len() as usize).min(6_000))
        .unwrap_or(0);
    let mut plugin_items = Vec::new();
    if l1_mem_bytes > 0 {
        plugin_items.push(json!({"label": "L1 BM25 memory ledger", "bytes": l1_mem_bytes}));
    }
    if is_bot_home(wt).is_some() {
        let soul_b = std::fs::metadata(wt.join("SOUL.md")).map(|m| m.len() as usize).unwrap_or(0);
        let mem_b = std::fs::metadata(wt.join("MEMORY.md")).map(|m| m.len() as usize).unwrap_or(0);
        if soul_b + mem_b > 0 {
            plugin_items.push(json!({"label": "Specialist Bot SOUL & MEMORY", "bytes": soul_b + mem_b}));
        }
    }
    let plugins_bytes: usize = plugin_items
        .iter()
        .filter_map(|x| x["bytes"].as_u64())
        .sum::<u64>() as usize;
    let sys_prompt_items = vec![
        json!({"label": "Core harness prompt", "bytes": crate::config::DEFAULT_SYSTEM.len()}),
        json!({"label": "Workspace & Git context", "bytes": 720}),
    ];
    let sys_tool_children: Vec<Value> = tool_items
        .into_iter()
        .map(|(n, b)| json!({"label": n, "bytes": b}))
        .collect();
    json!({
        "system_prompt_bytes": crate::config::DEFAULT_SYSTEM.len() + 720,
        "system_tools_bytes": system_tools_bytes,
        "skills_bytes": skills_bytes,
        "mcp_bytes": mcp_bytes,
        "rules_bytes": rules_bytes,
        "plugins_bytes": plugins_bytes,
        "system_prompt_items": sys_prompt_items,
        "system_tools_items": sys_tool_children,
        "skill_items": skill_items,
        "mcp_items": mcp_active,
        "rule_items": rule_items,
        "plugin_items": plugin_items,
    })
}

/// Attach active `/pin` focus files, per-request latency/retry telemetry, and child subagent speed.
pub(super) fn enrich_session_detail(sid: &str, default_repo: &Path, val: &mut Value) {
    let Some(path) = locate_session_jsonl(sid) else {
        return;
    };
    let wt_str = val["worktree"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| default_repo.display().to_string());
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let mut pins: Vec<String> = Vec::new();
    let mut verifications: Vec<Value> = Vec::new();
    let mut requests: Vec<Value> = Vec::new();
    let mut retry_samples: Vec<String> = Vec::new();
    let mut retry_count: u64 = 0;
    let mut stream_stalls: u64 = 0;
    let mut error_count: u64 = 0;
    let mut u_idx: i64 = -1;
    let mut last_call_in: u64 = 0;
    let mut last_call_out: u64 = 0;
    let mut pre_compact_in: u64 = 0;
    let mut compacted_after_reply = false;
    let mut prev_ev_ts: u64 = 0;
    let mut after_compact_flag = false;

    for line in raw.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let ts = row["ts"].as_u64().unwrap_or(0);
        match row["kind"].as_str().unwrap_or("") {
            "model.reply" => {
                let inp = row["usage"]["input_tokens"].as_u64().unwrap_or(0);
                let cac = row["usage"]["cached_input_tokens"].as_u64().unwrap_or(0);
                let outp = row["usage"]["output_tokens"].as_u64().unwrap_or(0);
                let rtok = row["usage"]["reasoning_tokens"].as_u64().unwrap_or(0);
                if inp > 0 || outp > 0 {
                    last_call_in = inp;
                    last_call_out = outp;
                    compacted_after_reply = false;
                }
                let dur_ms = row["duration_ms"].as_u64().or_else(|| {
                    (ts > prev_ev_ts && prev_ev_ts > 0 && ts - prev_ev_ts < 300_000)
                        .then_some(ts - prev_ev_ts)
                });
                let ttft_ms = row["ttft_ms"].as_u64();
                let streamed = row["streamed"].as_bool();
                let r_cnt = row["retries"].as_u64().unwrap_or(0);
                retry_count += r_cnt;
                if let Some(arr) = row["retry_reasons"].as_array() {
                    for rr in arr.iter().filter_map(Value::as_str) {
                        let low = rr.to_ascii_lowercase();
                        if low.contains("stalled") || low.contains("idle timeout") || low.contains("empty sse") || low.contains("unexpected eof") {
                            stream_stalls += 1;
                        }
                        if retry_samples.len() < 6 && !retry_samples.iter().any(|x| x == rr) {
                            retry_samples.push(rr.to_owned());
                        }
                    }
                }
                requests.push(json!({
                    "ts": ts,
                    "model": row["model"].as_str().unwrap_or(""),
                    "input_tokens": inp,
                    "cached_input_tokens": cac,
                    "output_tokens": outp,
                    "reasoning_tokens": rtok,
                    "duration_ms": dur_ms,
                    "ttft_ms": ttft_ms,
                    "streamed": streamed,
                    "retries": r_cnt,
                    "after_compaction": after_compact_flag,
                }));
                after_compact_flag = false;
            }
            "context.compacted" => {
                if last_call_in > 0 {
                    pre_compact_in = last_call_in;
                }
                last_call_in = 0;
                last_call_out = 0;
                compacted_after_reply = true;
                after_compact_flag = true;
            }
            "tool.result" => {
                if row["exit_code"].as_i64().unwrap_or(0) != 0 {
                    error_count += 1;
                }
            }
            "guard.tripped" => {
                if row["level"].as_str() == Some("abort") {
                    error_count += 1;
                }
            }
            "message" => {
                let m = &row["message"];
                if m["role"] == "user" && m["synthetic"].as_bool() != Some(true) {
                    u_idx += 1;
                }
            }
            "context.pins" => {
                if let Some(arr) = row["files"].as_array() {
                    pins = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                }
            }
            "verify.completed" => {
                let v = &row["verdict"];
                let passed = v["passed"].as_bool().or_else(|| v["ok"].as_bool()).unwrap_or(false);
                let cmd = v["command"].as_str().unwrap_or("verify");
                let exit_code = v["exit_code"].as_i64();
                let out_tail: String = v["output"]
                    .as_str()
                    .or_else(|| v["why"].as_str())
                    .unwrap_or("")
                    .chars()
                    .take(1_200)
                    .collect();
                verifications.push(json!({
                    "u_idx": u_idx.max(0),
                    "passed": passed,
                    "command": cmd,
                    "exit_code": exit_code,
                    "output": out_tail,
                    "worktree": wt_str,
                }));
            }
            _ => {}
        }
        if ts > 0 && row["kind"] != "cache.keepalive" {
            prev_ev_ts = ts;
        }
    }

    let mut pin_items: Vec<Value> = Vec::new();
    let wt_path = Path::new(&wt_str);
    for p in &pins {
        let b = std::fs::metadata(wt_path.join(p))
            .map(|m| (m.len() as usize).min(24_000))
            .unwrap_or(512);
        pin_items.push(json!({"label": format!("@pin {p}"), "bytes": b}));
    }

    if let Some(kids) = val.get_mut("children").and_then(Value::as_array_mut) {
        for kid in kids {
            let Some(ksid) = kid["sid"].as_str().map(str::to_owned) else {
                continue;
            };
            let mut k_comp = 0u32;
            let mut k_out = 0u64;
            let mut k_dur = 0u64;
            let mut k_prev_ts = 0u64;
            let mut k_err = false;
            let mut k_running = false;
            if let Some(kp) = locate_session_jsonl(&ksid) {
                k_running = crate::record::Lease::is_locked(&kp.with_extension("lock"));
                if let Ok(kraw) = std::fs::read_to_string(&kp) {
                    for kline in kraw.lines() {
                        let Ok(kr) = serde_json::from_str::<Value>(kline) else {
                            continue;
                        };
                        let kts = kr["ts"].as_u64().unwrap_or(0);
                        match kr["kind"].as_str().unwrap_or("") {
                            "context.compacted" => k_comp += 1,
                            "model.reply" => {
                                let outp = kr["usage"]["output_tokens"].as_u64().unwrap_or(0);
                                let dm = kr["duration_ms"].as_u64().or_else(|| {
                                    (kts > k_prev_ts && k_prev_ts > 0 && kts - k_prev_ts < 300_000)
                                        .then_some(kts - k_prev_ts)
                                });
                                if outp > 0 {
                                    if let Some(d) = dm.filter(|&d| d > 40) {
                                        k_out += outp;
                                        k_dur += d;
                                    }
                                }
                            }
                            "guard.tripped" if kr["level"] == "abort" => k_err = true,
                            _ => {}
                        }
                        if kts > 0 {
                            k_prev_ts = kts;
                        }
                    }
                }
            }
            if let Some(kobj) = kid.as_object_mut() {
                kobj.insert(
                    "status".into(),
                    json!(if k_running {
                        "running"
                    } else if k_err {
                        "error"
                    } else {
                        "completed"
                    }),
                );
                kobj.insert("compactions".into(), json!(k_comp));
                if k_dur > 0 && k_out > 0 {
                    let tps = ((k_out as f64 * 10_000.0) / (k_dur as f64)).round() / 10.0;
                    kobj.insert("tps".into(), json!(tps));
                }
            }
        }
    }

    if let Some(obj) = val.as_object_mut() {
        obj.insert("pinned_files".into(), json!(pins));
        obj.insert("verifications".into(), json!(verifications));
        if let Some(bot_n) = is_bot_home(Path::new(&wt_str)) {
            obj.insert("bot_name".into(), json!(bot_n));
        }
        if let Some(tel) = obj.get_mut("telemetry").and_then(Value::as_object_mut) {
            tel.insert("last_call_input_tokens".into(), json!(last_call_in));
            tel.insert("last_call_output_tokens".into(), json!(last_call_out));
            tel.insert("compacted_after_reply".into(), json!(compacted_after_reply));
            tel.insert("pre_compact_input_tokens".into(), json!(pre_compact_in));
            tel.insert("requests".into(), json!(requests));
            tel.insert("retry_count".into(), json!(retry_count));
            tel.insert("retry_samples".into(), json!(retry_samples));
            tel.insert("stream_stalls".into(), json!(stream_stalls));
            tel.insert("error_count".into(), json!(error_count));
            if let Some(bd) = tel.get_mut("breakdown").and_then(Value::as_object_mut) {
                bd.insert("pin_items".into(), json!(pin_items));
            }
        }
    }
}

/// List Web sessions while keeping secondary `.twig-worktrees/<repo>-*` threads visible
/// under their parent repository and separating Bot Home threads cleanly.
pub(super) fn list_web_sessions(query: &str, state: &Arc<WebState>) -> Value {
    let all = query.split('&').any(|kv| kv == "all=1");
    let include_tmp = query.split('&').any(|kv| kv == "include_tmp=1");
    let limit = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("limit="))
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(60)
        .clamp(10, 600);
    let repo_q = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("repo="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from);
    let active_repo = repo_q.unwrap_or_else(|| state.default_repo.clone());
    let primary = primary_worktree_path(&active_repo).unwrap_or_else(|| active_repo.clone());
    let primary_canon = primary.canonicalize().unwrap_or_else(|_| primary.clone());
    let wt_prefix = primary_canon
        .parent()
        .zip(primary_canon.file_name())
        .map(|(par, nm)| par.join(".twig-worktrees").join(format!("{}-", nm.to_string_lossy())));

    let running: std::collections::HashSet<String> = state
        .runs
        .lock()
        .map(|g| g.keys().cloned().collect())
        .unwrap_or_default();

    let raw_items = scan_sessions(None, 600);
    let mut matched_all = Vec::new();
    let mut hidden_ephemeral = 0usize;
    for mut s in raw_items {
        let wt_path = s.worktree.as_deref().map(Path::new);
        let bot_name = wt_path.and_then(is_bot_home);
        if !include_tmp {
            if let Some(wp) = wt_path {
                let s_wt = wp.to_string_lossy();
                if (s_wt.starts_with("/tmp/") || s_wt.starts_with("/var/tmp/")) && !wp.exists() {
                    hidden_ephemeral += 1;
                    continue;
                }
            }
        }
        if !all {
            if bot_name.is_some() {
                continue;
            }
            let matched = wt_path
                .and_then(|p| p.canonicalize().ok())
                .is_some_and(|w| {
                    w == primary_canon
                        || wt_prefix.as_ref().is_some_and(|pfx| {
                            w.to_string_lossy().starts_with(pfx.to_string_lossy().as_ref())
                        })
                });
            if !matched {
                continue;
            }
        }
        if running.contains(&s.sid) && s.status != "approval" {
            s.status = "running".to_owned();
        }
        let mut v = serde_json::to_value(&s).unwrap_or_else(|_| json!({}));
        if let Some(obj) = v.as_object_mut() {
            if let Some(ref bn) = bot_name {
                obj.insert("bot_name".into(), json!(bn));
                obj.insert("project_name".into(), json!(format!("@{bn}")));
            } else if let Some(wp) = wt_path {
                let root = primary_worktree_path(wp).unwrap_or_else(|| wp.to_path_buf());
                let pname = root
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                obj.insert("project_name".into(), json!(pname));
                obj.insert("is_worktree".into(), json!(wp != root));
            }
        }
        matched_all.push(v);
    }
    let total = matched_all.len();
    let has_more = total > limit;
    matched_all.truncate(limit);
    json!({
        "default_repo": primary_canon.display().to_string(),
        "sessions": matched_all,
        "total": total,
        "has_more": has_more,
        "limit": limit,
        "hidden_ephemeral": hidden_ephemeral,
    })
}

pub(super) fn handle_artifact_get(query: &str) -> Result<Value, String> {
    let id = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("id="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty());
    let sid = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("sid="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty());
    let ver = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("v="))
        .and_then(|v| v.parse::<u32>().ok());
    if let Some(id) = id {
        crate::runtime::tools::artifact::web_dispatch("get", &json!({"id": id, "version": ver}), None)
    } else {
        crate::runtime::tools::artifact::web_dispatch("list", &json!({"sid": sid}), None)
    }
}

pub(super) fn handle_artifact_post(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let action = req.get("action").and_then(Value::as_str).unwrap_or("get");
    let mut out = crate::runtime::tools::artifact::web_dispatch(action, req, None)?;
    if matches!(action, "approve" | "comment" | "delete" | "save" | "create" | "update") {
        broadcast_sse(
            state,
            &json!({
                "ev": "artifact.updated",
                "sid": out.get("sid").cloned().unwrap_or(Value::Null),
                "artifact": out.get("artifact").cloned().unwrap_or(Value::Null),
            }),
        );
    }
    if matches!(action, "approve" | "comment")
        && req.get("dispatch").and_then(Value::as_bool) == Some(true)
    {
        if let Some(sid) = out.get("sid").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            let prompt = out.get("prompt").and_then(Value::as_str).unwrap_or("");
            let wt = out.get("worktree").and_then(Value::as_str).unwrap_or("");
            let mut turn_req = json!({"sid": sid, "worktree": wt, "prompt": prompt});
            if action == "approve" {
                turn_req["role"] = json!("code");
            }
            if dispatch_background_turn(&turn_req, state).is_ok() {
                out["dispatched"] = json!(true);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stateful_terminal_persists_cwd_and_expands_terminal_mention() {
        let dir = std::env::temp_dir().join(format!("twig-term-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub/nested")).unwrap();
        let state = Arc::new(WebState::new(dir.clone(), None, "csrf".into()));

        let r1 = run_quick_shell(
            &json!({"worktree": dir.display().to_string(), "command": "cd sub/nested && pwd"}),
            &state,
        )
        .unwrap();
        assert_eq!(r1["exit_code"], 0);
        assert!(r1["cwd"].as_str().unwrap().ends_with("sub/nested"));

        let r2 = run_quick_shell(
            &json!({"worktree": dir.display().to_string(), "command": "pwd"}),
            &state,
        )
        .unwrap();
        assert!(r2["stdout"].as_str().unwrap().trim().ends_with("sub/nested"));

        let expanded = expand_terminal_mention("Fix @terminal failure", &dir, &state);
        assert!(expanded.contains("<terminal_context"));
        assert!(expanded.contains("cd sub/nested && pwd"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn worktree_symlinks_and_setup_hook_run_on_provision() {
        let uniq = format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let base = std::env::temp_dir().join(format!("twig-wt-sym-{uniq}"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join(".twig")).unwrap();
        std::fs::create_dir_all(base.join("node_modules/pkg")).unwrap();
        std::fs::write(base.join("node_modules/pkg/index.js"), "module.exports = 1;\n").unwrap();
        std::fs::write(
            base.join(".twig/project.json"),
            r#"{"worktree_symlinks":["node_modules"]}"#,
        )
        .unwrap();
        std::fs::write(
            base.join(".twig/worktree_setup.sh"),
            "#!/bin/sh\necho ready > .setup_ran\n",
        )
        .unwrap();
        Command::new("git").arg("init").current_dir(&base).output().unwrap();
        Command::new("git")
            .args(["config", "user.email", "t@example.com"])
            .current_dir(&base)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "t"])
            .current_dir(&base)
            .output()
            .unwrap();
        std::fs::write(base.join(".gitignore"), "node_modules/\n.setup_ran\n").unwrap();
        Command::new("git")
            .args(["add", "."])
            .current_dir(&base)
            .output()
            .unwrap();
        Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(&base)
            .output()
            .unwrap();

        let slug = format!("feat-{uniq}");
        let wt = provision_isolated_worktree(&base, &slug, Some("feat/")).unwrap();
        assert!(wt.join("node_modules/pkg/index.js").is_file());
        assert_eq!(
            std::fs::read_to_string(wt.join(".setup_ran")).unwrap().trim(),
            "ready"
        );
        let listed = list_managed_worktrees(&format!("wt={}", base.display()), &base).unwrap();
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);
        assert_eq!(listed["items"][0]["branch"], format!("feat/{slug}"));
        let pruned = cleanup_managed_worktrees(
            &json!({"worktree": base.display().to_string(), "action": "prune", "merged": true, "unchanged": true}),
            &base,
        )
        .unwrap();
        assert_eq!(
            pruned["removed"].as_array().unwrap().len(),
            1,
            "prune output: {pruned}"
        );
        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn quota_windows_and_context_breakdown_items_aggregate_cleanly() {
        let now = 1_780_000_000_000u64;
        let events = vec![
            (now - 3_600_000, "gemini-2.5-pro".to_owned(), 12_000, 0.45),
            (now - 86_400_000 * 2, "claude-sonnet-4-6".to_owned(), 40_000, 1.25),
            (now - 86_400_000 * 9, "claude-sonnet-4-6".to_owned(), 90_000, 9.00),
        ];
        let win = summarize_quota_windows(&events, now);
        assert_eq!(win["overall"]["reqs_5h"], 1);
        assert_eq!(win["overall"]["reqs_7d"], 2);
        let pools = win["pools"].as_array().unwrap();
        let gem = pools.iter().find(|p| p["key"] == "gemini").unwrap();
        let cld = pools.iter().find(|p| p["key"] == "claude").unwrap();
        assert_eq!(gem["reqs_5h"], 1);
        assert!(gem["reset_5h_ms"].as_u64().unwrap() > now);
        assert_eq!(cld["reqs_5h"], 0);
        assert_eq!(cld["reqs_7d"], 1);

        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let bd = compute_context_breakdown(&repo);
        assert!(!bd["system_tools_items"].as_array().unwrap().is_empty());
        assert!(!bd["rule_items"].as_array().unwrap().is_empty());
    }
}
