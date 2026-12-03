//! T3-style Git workflow primitives: live mid-session worktree handoff (`/worktree`),
//! non-intrusive `GIT_INDEX_FILE` turn snapshots, confined patch application,
//! zero-trailer one-click Pull Request shipping (`/pr`), AI trailer hygiene, and
//! host keep-awake inhibition during long-running agent turns.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::policy::is_sensitive_secret_path;
use crate::exec::run_process;
use crate::llm::Llm;

/// Strip AI-generated `Co-Authored-By` / promotional trailers while preserving human co-authors.
pub(super) fn strip_ai_coauthor_trailers(msg: &str) -> String {
    const AI_MARKERS: &[&str] = &[
        "claude",
        "anthropic",
        "noreply@anthropic.com",
        "codex",
        "openai",
        "chatgpt",
        "gemini",
        "cursor",
        "copilot",
        "twig",
        "generated with [",
        "🤖 generated",
    ];
    let mut kept: Vec<&str> = Vec::new();
    for line in msg.lines() {
        let low = line.trim().to_ascii_lowercase();
        let is_ai_coauthor = low.starts_with("co-authored-by:")
            && AI_MARKERS.iter().any(|m| low.contains(m));
        let is_ai_badge = low.starts_with("generated with [") || low.starts_with("🤖 generated");
        if !is_ai_coauthor && !is_ai_badge {
            kept.push(line);
        }
    }
    kept.join("\n").trim().to_owned()
}

/// Prevent host idle/suspend while an active agent turn is running (`systemd-inhibit` on Linux).
pub(super) struct KeepAwakeGuard {
    child: Option<Child>,
}

impl KeepAwakeGuard {
    pub fn acquire() -> Self {
        if cfg!(test) || !cfg!(target_os = "linux") {
            return Self { child: None };
        }
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=twig",
                "--why=Twig agent turn active",
                "--mode=block",
                "sleep",
                "3600",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        Self { child }
    }
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn sanitize_slug(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/') {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches(['-', '/'])
        .to_owned()
}

/// Copy tracked uncommitted diffs and non-ignored untracked files (`<= 4 MiB`, non-symlink,
/// non-secret) from `src_wt` into `dst_wt`, returning `true` if `dst_wt` received any changes.
pub(super) fn carry_uncommitted_state(src_wt: &Path, dst_wt: &Path) -> bool {
    let mut dirty = false;
    if let Ok(diff_out) = Command::new("git")
        .arg("-C")
        .arg(src_wt)
        .args(["diff", "HEAD", "--binary"])
        .output()
    {
        if diff_out.status.success() && !diff_out.stdout.is_empty() {
            if let Ok(mut child) = Command::new("git")
                .arg("-C")
                .arg(dst_wt)
                .args(["apply", "--whitespace=nowarn", "-"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(&diff_out.stdout);
                }
                if child.wait().is_ok_and(|s| s.success()) {
                    dirty = true;
                }
            }
        }
    }
    if let Ok(untracked) = Command::new("git")
        .arg("-C")
        .arg(src_wt)
        .args(["ls-files", "-z", "--others", "--exclude-standard"])
        .output()
    {
        if untracked.status.success() {
            for rel in String::from_utf8_lossy(&untracked.stdout)
                .split('\0')
                .filter(|s| !s.is_empty())
            {
                if is_sensitive_secret_path(rel) {
                    continue;
                }
                let src = src_wt.join(rel);
                if let Ok(meta) = std::fs::symlink_metadata(&src) {
                    if !meta.file_type().is_symlink()
                        && meta.is_file()
                        && meta.len() <= 4 * 1024 * 1024
                    {
                        let dst = dst_wt.join(rel);
                        if let Some(p) = dst.parent() {
                            let _ = std::fs::create_dir_all(p);
                        }
                        if copy_file_cow(&src, &dst, meta.len()) {
                            dirty = true;
                        }
                    }
                }
            }
        }
    }
    dirty
}

/// Prefer XFS/Btrfs copy-on-write reflinks for larger files (`> 64 KiB`), falling back to `fs::copy`.
fn copy_file_cow(src: &Path, dst: &Path, len: u64) -> bool {
    #[cfg(target_os = "linux")]
    if len > 65_536
        && Command::new("cp")
            .args(["--reflink=auto", "--"])
            .arg(src)
            .arg(dst)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    {
        return true;
    }
    let _ = len;
    std::fs::copy(src, dst).is_ok()
}

/// Resolve a relative writable path strictly inside `worktree` (rejecting absolute paths,
/// `..` traversal, and ancestor symlinks escaping the canonical worktree root).
pub(crate) fn resolve_writable_under(
    worktree: &Path,
    path: &str,
) -> Result<(PathBuf, PathBuf), String> {
    if path.trim().is_empty() {
        return Err("refused: empty path".into());
    }
    let rel = Path::new(path);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("refused: {path} must stay inside the worktree"));
    }
    let root = worktree
        .canonicalize()
        .map_err(|e| format!("worktree: {e}"))?;
    let candidate = root.join(rel);
    let mut ancestor = candidate.as_path();
    while std::fs::symlink_metadata(ancestor).is_err() {
        ancestor = ancestor
            .parent()
            .ok_or_else(|| format!("refused: invalid path {path}"))?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(ancestor) {
        if meta.file_type().is_symlink() && ancestor.canonicalize().is_err() {
            return Err(format!("refused: {path} traverses a dangling symlink"));
        }
    }
    let canon_ancestor = ancestor
        .canonicalize()
        .map_err(|e| format!("{path}: {e}"))?;
    if !canon_ancestor.starts_with(&root) {
        return Err(format!("refused: {path} resolves outside the worktree"));
    }
    let tail = candidate
        .strip_prefix(ancestor)
        .map_err(|_| format!("refused: {path} resolves outside the worktree"))?;
    let resolved = if tail.as_os_str().is_empty() {
        canon_ancestor
    } else {
        canon_ancestor.join(tail)
    };
    Ok((root, resolved))
}

/// Apply a unified git diff inside `worktree` after blocking mode `120000` symlinks and
/// verifying every touched path stays strictly confined inside `worktree`.
/// Returns `(rel, target_abs, previous_content)` for undo/stamp bookkeeping.
pub(crate) type PatchedTarget = (String, PathBuf, Option<Vec<u8>>);

pub(crate) fn apply_confined_git_patch(
    worktree: &Path,
    patch_text: &str,
    label: &str,
) -> Result<Vec<PatchedTarget>, String> {
    if patch_text.trim().is_empty() {
        return Err(format!("no diff changes found for {label}"));
    }
    if patch_text.lines().any(|l| {
        l.starts_with("new file mode 120000")
            || l.starts_with("old mode 120000")
            || l.starts_with("new mode 120000")
    }) {
        return Err("refused: symlink git patches (mode 120000) are not permitted".into());
    }
    let mut touched_rels: Vec<String> = Vec::new();
    for line in patch_text.lines() {
        if let Some(p) = line
            .strip_prefix("+++ b/")
            .or_else(|| line.strip_prefix("--- a/"))
        {
            let trimmed = p.trim();
            if trimmed != "/dev/null"
                && !trimmed.is_empty()
                && !touched_rels.iter().any(|x| x == trimmed)
            {
                touched_rels.push(trimmed.to_owned());
            }
        }
    }
    let mut targets = Vec::with_capacity(touched_rels.len());
    for rel in &touched_rels {
        let (_, target) = resolve_writable_under(worktree, rel)?;
        let prev = match std::fs::symlink_metadata(&target) {
            Ok(_) => Some(std::fs::read(&target).map_err(|e| format!("read {rel}: {e}"))?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("stat {rel}: {e}")),
        };
        targets.push((rel.clone(), target, prev));
    }

    let tmp = std::env::temp_dir().join(format!(
        "twig-apply-{}-{}.patch",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::write(&tmp, patch_text).map_err(|e| e.to_string())?;
    let check_out = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["apply", "--check"])
        .arg(&tmp)
        .output()
        .map_err(|e| format!("git apply --check: {e}"))?;
    if !check_out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "patch {label} does not apply cleanly:\n{}",
            String::from_utf8_lossy(&check_out.stderr).trim()
        ));
    }
    let apply_out = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .arg("apply")
        .arg(&tmp)
        .output()
        .map_err(|e| format!("git apply: {e}"))?;
    let _ = std::fs::remove_file(&tmp);
    if !apply_out.status.success() {
        return Err(format!(
            "git apply failed:\n{}",
            String::from_utf8_lossy(&apply_out.stderr).trim()
        ));
    }
    Ok(targets)
}

/// Capture a non-intrusive Git tree snapshot of the worktree (tracked + untracked
/// non-ignored files) using a cached `mtime`-preserving temp index under
/// `<git_dir>/twig-checkpoint-indexes/` (O(changed files) stat-cache reuse, 5s hard timeout)
/// and pin the resulting tree under hidden ref `refs/twig/checkpoints/<scope>/latest`
/// without ever touching the user's branch, reflog, or `.git/index`.
pub(crate) fn capture_worktree_snapshot(worktree: &Path) -> Option<String> {
    // ponytail: global snapshot lock; per-scope locks if parallel worktree snapshot throughput matters
    static SNAP_LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    let _guard = SNAP_LOCK
        .get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .ok()?;
    let git_dir_out = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["rev-parse", "--git-dir"])
        .output()
        .ok()?;
    if !git_dir_out.status.success() {
        return None;
    }
    let raw_git_dir = String::from_utf8_lossy(&git_dir_out.stdout).trim().to_owned();
    if raw_git_dir.is_empty() {
        return None;
    }
    let head_oid = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["rev-parse", "--verify", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "UNBORN".to_owned());
    let git_dir = {
        let p = Path::new(&raw_git_dir);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            worktree.join(p)
        }
    };
    let canon_wt = worktree.canonicalize().unwrap_or_else(|_| worktree.to_path_buf());
    let scope = &blake3::hash(canon_wt.to_string_lossy().as_bytes()).to_hex()[..16];
    let cache_dir = git_dir.join("twig-checkpoint-indexes");
    let _ = std::fs::create_dir_all(&cache_dir);
    let idx_path = cache_dir.join(format!("{scope}.index"));
    let lock_path = cache_dir.join(format!("{scope}.index.lock"));
    let head_stamp = cache_dir.join(format!("{scope}.head"));

    let mut sig_hasher = blake3::Hasher::new();
    sig_hasher.update(head_oid.as_bytes());
    sig_hasher.update(&[0]);
    if let Ok(ig) = std::fs::read(worktree.join(".gitignore")) {
        sig_hasher.update(&ig);
    }
    sig_hasher.update(&[0]);
    if let Ok(ex) = std::fs::read(git_dir.join("info/exclude")) {
        sig_hasher.update(&ex);
    }
    let stamp_sig = format!("{head_oid}:{}", &sig_hasher.finalize().to_hex()[..16]);

    // Re-seed index on first capture, HEAD switch, or ignore-rule change.
    let prev_stamp = std::fs::read_to_string(&head_stamp).unwrap_or_default();
    let _ = std::fs::remove_file(&lock_path);
    if !idx_path.is_file() || prev_stamp.trim() != stamp_sig {
        let prev_head = prev_stamp.trim().split(':').next().unwrap_or("");
        let main_idx = git_dir.join("index");
        if head_oid == "UNBORN" {
            let _ = std::fs::remove_file(&idx_path);
        } else if prev_head.is_empty() && main_idx.is_file() && std::fs::copy(&main_idx, &idx_path).is_ok() {
            // Seeded stat-cache from main index on cold start.
        } else {
            let _ = std::fs::remove_file(&idx_path);
            let _ = Command::new("git")
                .arg("-C")
                .arg(worktree)
                .args(["read-tree", "HEAD"])
                .env("GIT_INDEX_FILE", &idx_path)
                .output();
        }
        let _ = std::fs::write(&head_stamp, &stamp_sig);
    }

    let snap_timeout = Duration::from_secs(5);
    let mut add_cmd = Command::new("git");
    add_cmd
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .arg("-C")
        .arg(worktree)
        .args(["add", "-A"])
        .env("GIT_INDEX_FILE", &idx_path);
    let add_ok = run_process(&mut add_cmd, &[], snap_timeout, 65_536)
        .ok()
        .is_some_and(|c| !c.timed_out && c.exit_code == Some(0));
    if !add_ok {
        let _ = std::fs::remove_file(&idx_path);
        let _ = std::fs::remove_file(&lock_path);
        let _ = std::fs::remove_file(&head_stamp);
        return None;
    }

    let mut tree_cmd = Command::new("git");
    tree_cmd
        .arg("-C")
        .arg(worktree)
        .arg("write-tree")
        .env("GIT_INDEX_FILE", &idx_path);
    let cap = run_process(&mut tree_cmd, &[], snap_timeout, 4_096).ok()?;
    if cap.timed_out || cap.exit_code != Some(0) {
        return None;
    }
    let oid = String::from_utf8_lossy(&cap.stdout).trim().to_owned();
    if oid.is_empty() {
        return None;
    }
    // Pin both `latest` and per-tree `snap-<oid12>` under hidden namespace so `/rewind` survives `git gc`.
    let short_oid = &oid[..oid.len().min(12)];
    for hidden_ref in [
        format!("refs/twig/checkpoints/{scope}/latest"),
        format!("refs/twig/checkpoints/{scope}/snap-{short_oid}"),
    ] {
        let _ = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(["update-ref", "--no-deref", &hidden_ref, &oid])
            .output();
    }
    Some(oid)
}

/// Restore the working tree to a previously captured Git tree OID without altering `HEAD`
/// or the user's staged `.git/index` beyond matching the target snapshot.
pub(super) fn restore_worktree_snapshot(worktree: &Path, tree_oid: &str) -> Result<String, String> {
    if tree_oid.trim().is_empty() {
        return Err("empty snapshot tree id".into());
    }
    let tmp_idx = std::env::temp_dir().join(format!(
        "twig-restore-idx-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let cleanup = |p: &Path| {
        let _ = std::fs::remove_file(p);
    };
    let rt = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .arg("-C")
        .arg(worktree)
        .args(["read-tree", tree_oid])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .map_err(|e| format!("git read-tree: {e}"))?;
    if !rt.status.success() {
        cleanup(&tmp_idx);
        return Err(format!(
            "git read-tree failed: {}",
            String::from_utf8_lossy(&rt.stderr).trim()
        ));
    }
    let snap_files_out = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["ls-files", "-z"])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !snap_files_out.status.success() {
        cleanup(&tmp_idx);
        return Err(format!(
            "git ls-files snapshot failed: {}",
            String::from_utf8_lossy(&snap_files_out.stderr).trim()
        ));
    }
    let snap_set: HashSet<String> = String::from_utf8_lossy(&snap_files_out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();

    let cur_files_out = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .output()
        .map_err(|e| format!("git ls-files current: {e}"))?;
    if !cur_files_out.status.success() {
        cleanup(&tmp_idx);
        return Err(format!(
            "git ls-files current failed: {}",
            String::from_utf8_lossy(&cur_files_out.stderr).trim()
        ));
    }
    let mut removed = 0usize;
    for rel in String::from_utf8_lossy(&cur_files_out.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
    {
        if !snap_set.contains(rel) {
            let p = worktree.join(rel);
            if p.is_file() && std::fs::remove_file(&p).is_ok() {
                removed += 1;
            }
        }
    }

    let co = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["checkout-index", "-a", "-f"])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .map_err(|e| format!("git checkout-index: {e}"))?;
    cleanup(&tmp_idx);
    if !co.status.success() {
        return Err(format!(
            "git checkout-index failed: {}",
            String::from_utf8_lossy(&co.stderr).trim()
        ));
    }
    Ok(format!(
        "restored worktree to snapshot {} ({} files, {} extra removed)",
        &tree_oid[..tree_oid.len().min(10)],
        snap_set.len(),
        removed
    ))
}

pub fn primary_worktree_path(repo: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "list", "--porcelain"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("worktree "))
        .map(|s| PathBuf::from(s.trim()))
}

/// Symlink configured shared dependency folders (`worktree_symlinks` in `.twig/project.json`,
/// e.g. `["node_modules", ".venv"]`) from `base_repo` into `dst_wt`, and optionally run
/// `<dst_wt>/.twig/worktree_setup.sh` with a 60s timeout.
pub(crate) fn setup_new_worktree(base_repo: &Path, dst_wt: &Path, run_hook: bool) {
    let raw_cfg = std::fs::read_to_string(base_repo.join(".twig/project.json"))
        .or_else(|_| std::fs::read_to_string(dst_wt.join(".twig/project.json")));
    if let Ok(raw) = raw_cfg {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            let items: Vec<String> = match val.get("worktree_symlinks") {
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|s| s.trim().trim_matches('/').to_owned())
                    .filter(|s| !s.is_empty())
                    .collect(),
                Some(Value::String(s)) => s
                    .split(',')
                    .map(|x| x.trim().trim_matches('/').to_owned())
                    .filter(|x| !x.is_empty())
                    .collect(),
                _ => Vec::new(),
            };
            #[cfg(not(unix))]
            let _ = items;
            #[cfg(unix)]
            {
                let mut linked = Vec::new();
                for rel in items {
                    let p = Path::new(&rel);
                    if p.is_absolute()
                        || rel == ".git"
                        || rel == ".twig"
                        || is_sensitive_secret_path(&rel)
                        || p.components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                    {
                        continue;
                    }
                    let src = base_repo.join(p);
                    let dst = dst_wt.join(p);
                    if src.exists() && dst.symlink_metadata().is_err() {
                        if let Some(parent) = dst.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if std::os::unix::fs::symlink(&src, &dst).is_ok() {
                            linked.push(rel);
                        }
                    }
                }
                if !linked.is_empty() {
                    if let Ok(out) = Command::new("git")
                        .arg("-C")
                        .arg(dst_wt)
                        .args(["rev-parse", "--git-path", "info/exclude"])
                        .output()
                    {
                        if out.status.success() {
                            let raw_path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                            if !raw_path.is_empty() {
                                let p = Path::new(&raw_path);
                                let exclude_path = if p.is_absolute() {
                                    p.to_path_buf()
                                } else {
                                    dst_wt.join(p)
                                };
                                let existing =
                                    std::fs::read_to_string(&exclude_path).unwrap_or_default();
                                let mut to_add = String::new();
                                for rel in &linked {
                                    let rule = format!("/{rel}");
                                    if !existing.lines().any(|l| l.trim() == rule) {
                                        to_add.push_str(&rule);
                                        to_add.push('\n');
                                    }
                                }
                                if !to_add.is_empty() {
                                    if let Some(parent) = exclude_path.parent() {
                                        let _ = std::fs::create_dir_all(parent);
                                    }
                                    let mut next = existing;
                                    if !next.is_empty() && !next.ends_with('\n') {
                                        next.push('\n');
                                    }
                                    next.push_str(&to_add);
                                    let _ = std::fs::write(&exclude_path, next);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if run_hook {
        let setup_hook = dst_wt.join(".twig/worktree_setup.sh");
        if setup_hook.is_file() {
            let mut cmd = Command::new("sh");
            cmd.arg(&setup_hook).current_dir(dst_wt);
            let _ = run_process(&mut cmd, &[], Duration::from_secs(60), 65_536);
        }
    }
}

/// Live mid-session worktree handoff (`/worktree [slug|list|back]`):
/// creates an isolated sibling Git worktree, carries uncommitted edits across,
/// runs optional `.twig/worktree_setup.sh`, and returns the new path + branch.
pub(super) fn handoff_worktree(current_wt: &Path, raw_arg: Option<&str>) -> Result<Value, String> {
    let arg = raw_arg.unwrap_or("").trim();
    if arg.is_empty() || arg == "list" {
        let out = Command::new("git")
            .arg("-C")
            .arg(current_wt)
            .args(["worktree", "list"])
            .output()
            .map_err(|e| format!("git worktree list: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
        }
        return Ok(json!({
            "action": "list",
            "report": String::from_utf8_lossy(&out.stdout).trim_end(),
        }));
    }

    if matches!(arg, "back" | "main" | "primary") {
        let primary = primary_worktree_path(current_wt)
            .ok_or("could not determine primary git worktree")?;
        let canon_cur = current_wt
            .canonicalize()
            .unwrap_or_else(|_| current_wt.to_path_buf());
        let canon_pri = primary
            .canonicalize()
            .unwrap_or_else(|_| primary.clone());
        if canon_cur == canon_pri {
            return Err("already in the primary checkout".into());
        }
        carry_uncommitted_state(&canon_cur, &canon_pri);
        let branch = Command::new("git")
            .arg("-C")
            .arg(&canon_pri)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .unwrap_or_else(|| "main".into());
        return Ok(json!({
            "action": "switched",
            "worktree": canon_pri.display().to_string(),
            "branch": branch,
            "summary": format!("handed session back to primary checkout {} ({branch})", canon_pri.display()),
        }));
    }

    let slug = sanitize_slug(arg);
    if slug.is_empty() {
        return Err("invalid worktree branch slug".into());
    }
    let branch = if slug.contains('/') {
        slug.clone()
    } else {
        format!("twig/{slug}")
    };
    let primary = primary_worktree_path(current_wt)
        .unwrap_or_else(|| current_wt.to_path_buf());
    let repo_name = primary
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repo".into());
    let wt_parent = primary
        .parent()
        .map(|p| p.join(".twig-worktrees"))
        .unwrap_or_else(|| crate::config::paths::state_dir().join("worktrees"));
    std::fs::create_dir_all(&wt_parent).map_err(|e| format!("create worktree root: {e}"))?;
    let folder_slug = slug.replace('/', "-");
    let dst_wt = wt_parent.join(format!("{repo_name}-{folder_slug}"));

    if !dst_wt.exists() {
        let add_new = Command::new("git")
            .arg("-C")
            .arg(current_wt)
            .args(["worktree", "add", "-b", &branch])
            .arg(&dst_wt)
            .output()
            .map_err(|e| format!("git worktree add: {e}"))?;
        if !add_new.status.success() {
            let add_existing = Command::new("git")
                .arg("-C")
                .arg(current_wt)
                .args(["worktree", "add"])
                .arg(&dst_wt)
                .arg(&branch)
                .output()
                .map_err(|e| format!("git worktree add existing: {e}"))?;
            if !add_existing.status.success() {
                return Err(format!(
                    "git worktree add failed: {}",
                    String::from_utf8_lossy(&add_existing.stderr).trim()
                ));
            }
        }
        carry_uncommitted_state(current_wt, &dst_wt);
        setup_new_worktree(&primary, &dst_wt, true);
    }

    let canon_dst = dst_wt.canonicalize().unwrap_or(dst_wt);
    Ok(json!({
        "action": "switched",
        "worktree": canon_dst.display().to_string(),
        "branch": branch,
        "summary": format!("live handoff → worktree {} (branch `{branch}`)", canon_dst.display()),
    }))
}

pub(crate) fn detect_default_base_branch(repo: &Path) -> String {
    if let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["symbolic-ref", "refs/remotes/origin/HEAD"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if let Some(b) = s.strip_prefix("refs/remotes/origin/") {
                if !b.is_empty() {
                    return b.to_owned();
                }
            }
        }
    }
    for candidate in ["main", "master", "develop"] {
        let ok = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["rev-parse", "--verify", candidate])
            .output()
            .is_ok_and(|o| o.status.success());
        if ok {
            return candidate.to_owned();
        }
    }
    "main".to_owned()
}

/// Synthesize a conventional commit message matching recent repo history and create a git commit (`/commit`).
pub(super) fn run_smart_commit(
    repo: &Path,
    llm: &dyn Llm,
    hint: Option<&str>,
) -> Result<Value, String> {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|e| format!("git status: {e}"))?;
    if !status.status.success() {
        return Err(String::from_utf8_lossy(&status.stderr).trim().to_owned());
    }
    let porcelain = String::from_utf8_lossy(&status.stdout).into_owned();
    if porcelain.trim().is_empty() {
        return Err("working tree is clean — nothing to commit".into());
    }

    let pre_staged = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "--cached", "--name-only"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && !o.stdout.is_empty());
    let mut excluded: Vec<String> = Vec::new();
    if !pre_staged {
        let add = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["add", "-A"])
            .output()
            .map_err(|e| format!("git add -A: {e}"))?;
        if !add.status.success() {
            return Err(format!(
                "git add -A failed: {}",
                String::from_utf8_lossy(&add.stderr).trim()
            ));
        }
        // P0 safety guard (Claude Ship discipline): never silently auto-stage secrets,
        // agent rule files (.twig/, .claude/, REVIEW.md, CLAUDE.md, AGENTS.md), or CI workflows.
        if let Ok(staged) = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["diff", "--cached", "--name-only"])
            .output()
        {
            if staged.status.success() {
                for rel in String::from_utf8_lossy(&staged.stdout)
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    if crate::runtime::steward::is_auto_stage_excluded_path(rel) {
                        let _ = Command::new("git")
                            .arg("-C")
                            .arg(repo)
                            .args(["reset", "-q", "HEAD", "--", rel])
                            .output();
                        excluded.push(rel.to_owned());
                    }
                }
            }
        }
    }

    let diff_out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "--cached"])
        .output()
        .map_err(|e| format!("git diff --cached: {e}"))?;
    let staged_diff = String::from_utf8_lossy(&diff_out.stdout).into_owned();
    if staged_diff.trim().is_empty() {
        if !excluded.is_empty() {
            return Err(format!(
                "all changed files were excluded by auto-stage safety guard ({}); stage them explicitly with `git add` if intended",
                excluded.join(", ")
            ));
        }
        return Err("no staged changes to commit".into());
    }
    let stat_out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", "--cached", "--shortstat"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let recent_log = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["log", "-n", "5", "--oneline"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();

    let clipped_diff: String = staged_diff.chars().take(24_000).collect();
    let user_hint = hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|h| format!("\nAuthor guidance: {h}\n"))
        .unwrap_or_default();
    let model = llm.roles().get("scout").to_owned();
    let reply = llm.complete(
        &model,
        "Write a concise, accurate Git commit message matching the repository's recent commit style. Output ONLY the raw commit message text (no markdown fences, no commentary): a <=72-char imperative subject line, optionally followed by a blank line and 1-4 short bullet points if multi-part.",
        &[json!({
            "role": "user",
            "content": format!(
                "Recent commits:\n{recent_log}\n{user_hint}\nStaged diff ({stat_out}):\n{clipped_diff}"
            )
        })],
        None,
    )?;

    let cleaned_msg = strip_ai_coauthor_trailers(
        reply
            .text
            .trim()
            .trim_start_matches("```text")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim(),
    );
    let message = if cleaned_msg.is_empty() {
        "chore: update working tree changes"
    } else {
        cleaned_msg.as_str()
    };

    let commit = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["commit", "-m", message])
        .output()
        .map_err(|e| format!("git commit: {e}"))?;
    if !commit.status.success() {
        return Err(format!(
            "git commit failed: {}",
            String::from_utf8_lossy(&commit.stderr).trim()
        ));
    }
    let sha = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "HEAD".into());
    let subject = message.lines().next().unwrap_or(message);
    let excl_note = if excluded.is_empty() {
        String::new()
    } else {
        format!(" [excluded {} rule/secret file(s)]", excluded.len())
    };
    Ok(json!({
        "sha": sha,
        "subject": subject,
        "message": message,
        "stat": stat_out,
        "excluded": excluded,
        "summary": format!("committed {sha} - {subject} ({stat_out}){excl_note}"),
    }))
}

/// One-click T3-style PR flow (`/pr [--draft] [--base BRANCH] [hint]`):
/// commits dirty changes (stripping AI trailers), pushes branch, generates PR title/body, and opens PR via `gh`.
pub(super) fn ship_pull_request(
    repo: &Path,
    llm: &dyn Llm,
    raw_arg: Option<&str>,
) -> Result<Value, String> {
    let mut draft = false;
    let mut base: Option<String> = None;
    let mut hint_words = Vec::new();
    let tokens: Vec<&str> = raw_arg.unwrap_or("").split_whitespace().collect();
    let mut i = 0usize;
    while i < tokens.len() {
        match tokens[i] {
            "--draft" | "-d" => draft = true,
            "--base" | "-B" => {
                i += 1;
                if let Some(b) = tokens.get(i) {
                    base = Some((*b).to_owned());
                }
            }
            w => hint_words.push(w),
        }
        i += 1;
    }
    let hint = (!hint_words.is_empty()).then(|| hint_words.join(" "));

    let dirty = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["status", "--porcelain"])
        .output()
        .map_err(|e| format!("git status: {e}"))?;
    let mut auto_committed: Option<String> = None;
    if !String::from_utf8_lossy(&dirty.stdout).trim().is_empty() {
        let c = run_smart_commit(repo, llm, hint.as_deref())?;
        auto_committed = c["summary"].as_str().map(str::to_owned);
    }

    let branch_out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .map_err(|e| format!("git branch: {e}"))?;
    let branch = String::from_utf8_lossy(&branch_out.stdout).trim().to_owned();
    let base_branch = base.unwrap_or_else(|| detect_default_base_branch(repo));
    if branch == base_branch || branch == "HEAD" {
        return Err(format!(
            "current branch is `{branch}` — switch to a feature worktree (`/worktree <name>`) before `/pr`"
        ));
    }

    let push = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["push", "-u", "origin", "HEAD"])
        .output()
        .map_err(|e| format!("git push: {e}"))?;
    if !push.status.success() {
        return Err(format!(
            "git push failed: {}",
            String::from_utf8_lossy(&push.stderr).trim()
        ));
    }

    if let Ok(existing) = Command::new("gh")
        .args(["pr", "view", "--json", "url"])
        .current_dir(repo)
        .output()
    {
        if existing.status.success() {
            if let Ok(v) = serde_json::from_slice::<Value>(&existing.stdout) {
                if let Some(url) = v["url"].as_str().filter(|s| !s.is_empty()) {
                    return Ok(json!({
                        "url": url,
                        "branch": branch,
                        "existed": true,
                        "committed": auto_committed,
                        "summary": format!("pushed `{branch}` → existing PR {url}"),
                    }));
                }
            }
        }
    }

    let log_out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["log", "--oneline", &format!("{base_branch}..HEAD")])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let diff_out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["diff", &format!("{base_branch}...HEAD")])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let clipped_diff: String = diff_out.chars().take(24_000).collect();
    let model = llm.roles().get("scout").to_owned();
    let reply = llm.complete(
        &model,
        "Write a clean GitHub Pull Request title and Markdown body that prevents comprehension debt. First line MUST be a concise <=72-char imperative title (no `#` prefix, no quotes). Follow with a blank line, `## Summary` (2-4 bullets), `## Decisions & Trade-offs` (1-3 bullets surfacing non-obvious assumptions, defaults chosen, or scope cuts so reviewers don't miss hidden micro-decisions), and `## Verification & Unverified Edges` (1-3 bullets listing concrete checks AND explicitly noting what those checks did NOT prove). Never include AI co-author trailers or badges.",
        &[json!({
            "role": "user",
            "content": format!(
                "Branch: {branch} -> {base_branch}\nHint: {}\nCommits:\n{log_out}\n\nDiff:\n{clipped_diff}",
                hint.as_deref().unwrap_or("(none)")
            )
        })],
        None,
    )?;

    let cleaned = strip_ai_coauthor_trailers(reply.text.trim());
    let mut lines = cleaned.lines();
    let title = lines
        .next()
        .map(|t| t.trim().trim_start_matches('#').trim())
        .filter(|t| !t.is_empty())
        .unwrap_or(&branch)
        .to_owned();
    let mut body = lines.collect::<Vec<_>>().join("\n").trim().to_owned();
    if body.is_empty() {
        body = log_out.clone();
    }
    let risk = crate::runtime::steward::classify_diff_risk(&diff_out);
    let head_sha = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "HEAD".into());
    let checks = collect_verified_session_checks(repo);
    let checks_md = if checks.is_empty() {
        "- _No passing test/lint command observed in latest session trajectory_".to_owned()
    } else {
        checks
            .iter()
            .map(|c| format!("- `{c}` (exit 0)"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    body.push_str(&format!(
        "\n\n## Automated Risk & Rollback Receipt\n- **Risk Tier**: `{}` ({} human approval{} recommended)\n- **Rollback**: `git revert {head_sha}`\n- **Observed Passing Checks**:\n{checks_md}",
        risk.tier.to_ascii_uppercase(),
        risk.required_approvals,
        if risk.required_approvals == 1 { "" } else { "s" }
    ));

    let mut gh_args = vec![
        "pr".to_owned(),
        "create".to_owned(),
        "--base".to_owned(),
        base_branch,
        "--head".to_owned(),
        branch.clone(),
        "--title".to_owned(),
        title.clone(),
        "--body".to_owned(),
        body,
    ];
    if draft {
        gh_args.push("--draft".to_owned());
    }
    let pr_out = Command::new("gh")
        .args(&gh_args)
        .current_dir(repo)
        .output()
        .map_err(|e| format!("gh pr create: {e}"))?;
    if !pr_out.status.success() {
        return Err(format!(
            "gh pr create failed: {}",
            String::from_utf8_lossy(&pr_out.stderr).trim()
        ));
    }
    let url = String::from_utf8_lossy(&pr_out.stdout).trim().to_owned();
    Ok(json!({
        "url": url,
        "title": title,
        "branch": branch,
        "draft": draft,
        "committed": auto_committed,
        "summary": format!("opened {}PR {url} - {title}", if draft { "draft " } else { "" }),
    }))
}

pub(crate) fn concurrent_worktree_sessions(
    worktree: &Path,
    runs_dir: &Path,
    current_sid: &str,
) -> Vec<String> {
    let want = worktree.canonicalize().unwrap_or_else(|_| worktree.to_path_buf());
    let Ok(rd) = std::fs::read_dir(runs_dir) else {
        return Vec::new();
    };
    let mut active = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("lock") {
            continue;
        }
        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if stem == current_sid || !crate::record::Lease::is_locked(&p) {
            continue;
        }
        let jsonl = runs_dir.join(format!("{stem}.jsonl"));
        let Ok(raw) = std::fs::read_to_string(&jsonl) else {
            continue;
        };
        let mut last_wt: Option<PathBuf> = None;
        for line in raw.lines().take(24) {
            if let Ok(v) = serde_json::from_str::<Value>(line) {
                if let Some(w) = v["worktree"]
                    .as_str()
                    .or_else(|| v["payload"]["worktree"].as_str())
                {
                    last_wt = Some(PathBuf::from(w));
                }
            }
        }
        if let Some(wt) = last_wt {
            let canon = wt.canonicalize().unwrap_or(wt);
            if canon == want {
                active.push(stem.to_owned());
            }
        }
    }
    active.sort();
    active
}

pub(crate) fn preview_worktree_snapshot(
    worktree: &Path,
    tree_oid: &str,
    runs_dir: &Path,
    current_sid: &str,
) -> Result<Value, String> {
    if tree_oid.trim().is_empty() {
        return Err("empty snapshot tree id".into());
    }
    let tmp_idx = std::env::temp_dir().join(format!(
        "twig-prev-idx-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let cleanup = |p: &Path| {
        let _ = std::fs::remove_file(p);
    };
    let rt = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .arg("-C")
        .arg(worktree)
        .args(["read-tree", tree_oid])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .map_err(|e| format!("git read-tree: {e}"))?;
    if !rt.status.success() {
        cleanup(&tmp_idx);
        return Err(format!(
            "git read-tree failed: {}",
            String::from_utf8_lossy(&rt.stderr).trim()
        ));
    }
    let snap_ls = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["ls-files", "-z"])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    let snap_set: HashSet<String> = String::from_utf8_lossy(&snap_ls.stdout)
        .split('\0')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let cur_ls = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        .output()
        .map_err(|e| format!("git ls-files current: {e}"))?;
    let mut untracked_to_remove: Vec<String> = String::from_utf8_lossy(&cur_ls.stdout)
        .split('\0')
        .filter(|s| !s.is_empty() && !snap_set.contains(*s) && worktree.join(s).is_file())
        .map(str::to_owned)
        .collect();
    untracked_to_remove.sort();

    let name_status = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "-c", "core.quotepath=false"])
        .arg("-C")
        .arg(worktree)
        .args(["diff", "--name-status", "-R"])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let modified_files: Vec<String> = name_status
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let diff_out = Command::new("git")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotepath=false",
            "-c",
            "diff.noprefix=false",
        ])
        .arg("-C")
        .arg(worktree)
        .args(["diff", "--no-ext-diff", "-U2", "-R"])
        .env("GIT_INDEX_FILE", &tmp_idx)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    cleanup(&tmp_idx);
    let clipped_diff: String = diff_out.chars().take(12_000).collect();
    Ok(json!({
        "has_snapshot": true,
        "tree_oid": &tree_oid[..tree_oid.len().min(12)],
        "modified_files": modified_files,
        "untracked_to_remove": untracked_to_remove,
        "diff": clipped_diff,
        "concurrent_sessions": concurrent_worktree_sessions(worktree, runs_dir, current_sid),
    }))
}

fn git_out(repo: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("git").arg("-C").arg(repo).args(args).output().map_err(|e| format!("git {}: {e}", args.first().copied().unwrap_or("")))
}

fn cached_pr_info(repo: &Path) -> Option<Value> {
    type PrCacheMap = HashMap<PathBuf, (Instant, Option<Value>)>;
    static PR_CACHE: OnceLock<Mutex<PrCacheMap>> = OnceLock::new();
    let cache = PR_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    if let Ok(g) = cache.lock() {
        if let Some((ts, val)) = g.get(&key) {
            if ts.elapsed() < Duration::from_secs(60) { return val.clone(); }
        }
    }
    let has_remote = git_out(repo, &["remote", "get-url", "origin"]).is_ok_and(|o| o.status.success());
    let val = if has_remote {
        let mut gh = Command::new("gh");
        gh.args(["pr", "view", "--json", "number,url,state"]).current_dir(repo);
        run_process(&mut gh, &[], Duration::from_millis(1800), 8_192)
            .ok()
            .filter(|c| !c.timed_out && c.exit_code == Some(0))
            .and_then(|c| serde_json::from_slice::<Value>(&c.stdout).ok())
            .filter(|v| v["url"].as_str().is_some_and(|u| !u.is_empty()))
    } else {
        None
    };
    if let Ok(mut g) = cache.lock() { g.insert(key, (Instant::now(), val.clone())); }
    val
}

pub fn gitflow_summary(repo: &Path) -> Result<Value, String> {
    let branch_out = git_out(repo, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if !branch_out.status.success() { return Ok(json!({"in_git": false})); }
    let branch = String::from_utf8_lossy(&branch_out.stdout).trim().to_owned();
    let status_out = Command::new("git").args(["-c", "core.fsmonitor=false"]).arg("-C").arg(repo).args(["status", "--porcelain"]).output().map_err(|e| format!("git status: {e}"))?;
    let dirty_count = String::from_utf8_lossy(&status_out.stdout).lines().filter(|l| !l.trim().is_empty()).count();
    let (mut ahead, mut behind) = (0u64, 0u64);
    if let Ok(ab) = git_out(repo, &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"]) {
        if ab.status.success() {
            let parts: Vec<u64> = String::from_utf8_lossy(&ab.stdout).split_whitespace().filter_map(|x| x.parse::<u64>().ok()).collect();
            if parts.len() == 2 { behind = parts[1]; ahead = parts[0]; }
        }
    }
    let default_branch = detect_default_base_branch(repo);
    let main_wt = primary_worktree_path(repo);
    let canon_repo = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let is_linked_wt = main_wt.as_ref().and_then(|p| p.canonicalize().ok()).is_some_and(|p| p != canon_repo);
    let has_origin = git_out(repo, &["remote", "get-url", "origin"]).is_ok_and(|o| o.status.success());
    let pr = (branch != default_branch && branch != "HEAD").then(|| cached_pr_info(repo)).flatten();

    let quick = if dirty_count > 0 {
        json!({"id": "commit", "label": format!("Commit ({dirty_count})"), "kind": "primary"})
    } else if behind > 0 && ahead == 0 {
        json!({"id": "pull", "label": format!("Pull ↓{behind}"), "kind": "secondary"})
    } else if ahead > 0 && (pr.is_some() || branch == default_branch || !has_origin) {
        if has_origin { json!({"id": "push", "label": format!("Push ↑{ahead}"), "kind": "primary"}) }
        else if is_linked_wt { json!({"id": "merge_back", "label": format!("Merge -> {default_branch}"), "kind": "primary"}) }
        else { json!({"id": "clean", "label": "Clean", "kind": "muted"}) }
    } else if let Some(ref p) = pr {
        json!({"id": "view_pr", "label": format!("PR #{}", p["number"].as_u64().unwrap_or(0)), "url": p["url"], "kind": "secondary"})
    } else if is_linked_wt && branch != default_branch && branch != "HEAD" {
        if has_origin { json!({"id": "create_pr", "label": "Push & PR", "kind": "primary"}) }
        else { json!({"id": "merge_back", "label": format!("Merge -> {default_branch}"), "kind": "primary"}) }
    } else if ahead > 0 && has_origin {
        json!({"id": "push", "label": format!("Push ↑{ahead}"), "kind": "primary"})
    } else {
        json!({"id": "clean", "label": "Clean", "kind": "muted"})
    };

    Ok(json!({
        "in_git": true, "branch": branch, "default_branch": default_branch,
        "dirty_count": dirty_count, "ahead": ahead, "behind": behind,
        "is_linked_worktree": is_linked_wt, "main_worktree": main_wt.map(|p| p.display().to_string()),
        "has_origin": has_origin, "pr": pr, "quick_action": quick,
    }))
}

pub fn merge_worktree_back(worktree: &Path) -> Result<Value, String> {
    let main_wt = primary_worktree_path(worktree).ok_or("main worktree not found")?;
    let canon_wt = worktree.canonicalize().unwrap_or_else(|_| worktree.to_path_buf());
    let canon_main = main_wt.canonicalize().unwrap_or_else(|_| main_wt.clone());
    if canon_wt == canon_main { return Err("already on primary worktree; nothing to merge back".into()); }
    for (lbl, dir) in [("feature worktree", worktree), ("main worktree", main_wt.as_path())] {
        let st = git_out(dir, &["status", "--porcelain"])?;
        if !String::from_utf8_lossy(&st.stdout).trim().is_empty() {
            return Err(format!("{lbl} has uncommitted changes; commit or stash first"));
        }
    }
    let br_out = git_out(worktree, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let branch = String::from_utf8_lossy(&br_out.stdout).trim().to_owned();
    if branch.is_empty() || branch == "HEAD" { return Err("detached HEAD cannot be merged by branch name".into()); }
    let merge = git_out(&main_wt, &["merge", "--no-ff", "--no-edit", &branch])?;
    if !merge.status.success() {
        let _ = git_out(&main_wt, &["merge", "--abort"]);
        return Err(format!(
            "CONFLICT: merge of `{branch}` had conflicts and was automatically aborted so main worktree stays clean ({})",
            String::from_utf8_lossy(&merge.stderr).trim()
        ));
    }
    Ok(json!({"merged": true, "branch": branch, "main_worktree": main_wt.display().to_string(), "summary": format!("merged `{branch}` into {}", main_wt.display())}))
}

pub fn handle_gitflow_rpc(repo: &Path, llm: &dyn Llm, params: &Value) -> Result<Value, String> {
    let action = params.get("action").and_then(Value::as_str).unwrap_or("summary");
    let hint = params.get("hint").and_then(Value::as_str);
    match action {
        "summary" => gitflow_summary(repo),
        "commit" => run_smart_commit(repo, llm, hint),
        "push" => {
            let p = git_out(repo, &["push", "-u", "origin", "HEAD"])?;
            if !p.status.success() { return Err(format!("git push failed: {}", String::from_utf8_lossy(&p.stderr).trim())); }
            Ok(json!({"pushed": true, "summary": "pushed current branch to origin"}))
        }
        "pull" => {
            let p = git_out(repo, &["pull", "--ff-only"])?;
            if !p.status.success() { return Err(format!("git pull --ff-only failed: {}", String::from_utf8_lossy(&p.stderr).trim())); }
            Ok(json!({"pulled": true, "summary": "fast-forwarded from upstream"}))
        }
        "create_pr" => ship_pull_request(repo, llm, hint),
        "merge_back" => merge_worktree_back(repo),
        other => Err(format!("unknown git.flow action {other:?}")),
    }
}

fn collect_verified_session_checks(repo: &Path) -> Vec<String> {
    let want = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    let dir = crate::paths::state_dir().join("sessions");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(SystemTime, PathBuf)> = rd
        .flatten()
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("jsonl"))
        .filter_map(|e| e.metadata().ok()?.modified().ok().map(|m| (m, e.path())))
        .collect();
    files.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, p) in files.into_iter().take(12) {
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        let mut matches_repo = false;
        let mut cmds = Vec::new();
        for ln in raw.lines() {
            let Ok(v) = serde_json::from_str::<Value>(ln) else {
                continue;
            };
            if let Some(wt) = v["worktree"].as_str().or_else(|| v["payload"]["worktree"].as_str()) {
                if Path::new(wt).canonicalize().ok().as_deref() == Some(want.as_path()) {
                    matches_repo = true;
                }
            }
            let payload = if v.get("payload").is_some() { &v["payload"] } else { &v };
            if v["kind"] == "tool.result"
                && payload["tool"] == "bash"
                && payload["exit_code"] == 0
            {
                if let Some(cmd) = payload["args"]["command"].as_str().map(str::trim) {
                    let low = cmd.to_ascii_lowercase();
                    let is_check = ["test", "clippy", "check", "lint", "tsc", "vitest", "pytest", "jest"]
                        .iter()
                        .any(|k| low.contains(k));
                    if is_check && cmd.len() <= 140 && !cmds.iter().any(|x| x == cmd) && cmds.len() < 6 {
                        cmds.push(cmd.to_owned());
                    }
                }
            }
        }
        if matches_repo && !cmds.is_empty() {
            return cmds;
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_ai_coauthors_while_preserving_human_coauthors_and_hands_off_worktree() {
        let msg = "feat: add cache\n\n- speed up lookup\n\nCo-Authored-By: Alice <alice@example.com>\nCo-Authored-By: Claude <noreply@anthropic.com>\n🤖 Generated with [Claude Code]";
        let cleaned = strip_ai_coauthor_trailers(msg);
        assert!(cleaned.contains("Alice <alice@example.com>"));
        assert!(!cleaned.contains("Claude"));
        assert!(!cleaned.contains("Generated with"));

        let base = std::env::temp_dir().join(format!("twig-wt-handoff-{}", std::process::id()));
        let repo = base.join("demo");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&repo).unwrap();
        Command::new("git").arg("init").current_dir(&repo).output().unwrap();
        Command::new("git")
            .args(["config", "user.email", "t@t.io"])
            .current_dir(&repo)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "t"])
            .current_dir(&repo)
            .output()
            .unwrap();
        std::fs::write(repo.join("a.txt"), "v1\n").unwrap();
        Command::new("git").args(["add", "."]).current_dir(&repo).output().unwrap();
        Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(&repo)
            .output()
            .unwrap();
        // Dirty uncommitted edit should carry over into the new worktree!
        std::fs::write(repo.join("a.txt"), "v2-dirty\n").unwrap();

        let res = handoff_worktree(&repo, Some("feat-fast")).unwrap();
        assert_eq!(res["action"], "switched");
        assert_eq!(res["branch"], "twig/feat-fast");
        let new_wt = PathBuf::from(res["worktree"].as_str().unwrap());
        assert_eq!(std::fs::read_to_string(new_wt.join("a.txt")).unwrap(), "v2-dirty\n");

        let back = handoff_worktree(&new_wt, Some("back")).unwrap();
        assert_eq!(back["action"], "switched");
        let _ = std::fs::remove_dir_all(&base);
    }
}
