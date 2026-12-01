//! Subagent worktree diff extraction (including newly created untracked files),
//! patch security validation (`120000` symlink, control-plane & secret denylist),
//! post-run `allowed_paths` enforcement, DAG upstream patch hydration, and atomic
//! 3-way patch inspection/landing.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

use crate::config::paths;
use crate::runtime::git_ops::resolve_writable_under;
use crate::runtime::policy::{is_control_plane_path, is_sensitive_secret_path};

/// Collect `(diff_stat, full_patch)` against `HEAD` inside `worktree`, safely
/// including newly created non-ignored untracked regular files (excluding symlinks
/// and secret paths) via a temporary `GIT_INDEX_FILE` so the real index is untouched.
pub(super) fn collect_worktree_diff(worktree: &Path) -> (Option<String>, String) {
    let tmp_idx = std::env::temp_dir().join(format!(
        "twig-sub-idx-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut use_tmp_idx = false;
    let init = Command::new("git")
        .arg("-C")
        .arg(worktree)
        .env("GIT_INDEX_FILE", &tmp_idx)
        .args(["read-tree", "HEAD"])
        .output();
    if init.is_ok_and(|o| o.status.success()) {
        use_tmp_idx = true;
        if let Ok(untracked) = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(["ls-files", "-z", "--others", "--exclude-standard"])
            .output()
        {
            if untracked.status.success() {
                let mut safe_files: Vec<String> = Vec::new();
                for rel in String::from_utf8_lossy(&untracked.stdout)
                    .split('\0')
                    .filter(|s| !s.is_empty())
                {
                    if is_sensitive_secret_path(rel) {
                        continue;
                    }
                    let full = worktree.join(rel);
                    if let Ok(meta) = std::fs::symlink_metadata(&full) {
                        if !meta.file_type().is_symlink()
                            && meta.is_file()
                            && meta.len() <= 2 * 1024 * 1024
                        {
                            safe_files.push(rel.to_owned());
                        }
                    }
                }
                if !safe_files.is_empty() {
                    let mut add = Command::new("git");
                    add.arg("-C")
                        .arg(worktree)
                        .env("GIT_INDEX_FILE", &tmp_idx)
                        .args(["add", "-N", "--"]);
                    for f in &safe_files {
                        add.arg(f);
                    }
                    let _ = add.output();
                }
            }
        }
    }
    let run_diff = |extra: &[&str]| -> Option<String> {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(worktree);
        if use_tmp_idx {
            cmd.env("GIT_INDEX_FILE", &tmp_idx);
        }
        cmd.args(extra);
        cmd.output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let stat = run_diff(&["diff", "HEAD", "--stat"])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let patch = run_diff(&["diff", "HEAD"]).unwrap_or_default();
    let _ = std::fs::remove_file(&tmp_idx);
    (stat, patch)
}

/// Extract all relative paths touched by a unified git diff.
pub(super) fn extract_patch_paths(patch: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in patch.lines() {
        let candidate = line
            .strip_prefix("+++ b/")
            .or_else(|| line.strip_prefix("--- a/"))
            .or_else(|| line.strip_prefix("rename to "))
            .or_else(|| line.strip_prefix("rename from "));
        if let Some(raw) = candidate {
            let clean = raw.trim().trim_matches('"');
            if clean.is_empty() || clean == "/dev/null" {
                continue;
            }
            if !out.iter().any(|x| x == clean) {
                out.push(clean.to_owned());
            }
        }
    }
    out
}

/// Fail-closed security check on a unified git patch before checking or applying
/// against `repo`: blocks mode `120000` symlinks, worktree escapes, control-plane
/// hooks/configs (`.twig/*`, `.git/hooks/*`), and secret files.
pub(super) fn validate_patch_safety(repo: &Path, patch: &str) -> Result<Vec<String>, String> {
    if patch.lines().any(|l| {
        l.starts_with("new file mode 120000")
            || l.starts_with("deleted file mode 120000")
            || l.starts_with("old mode 120000")
            || l.starts_with("new mode 120000")
    }) {
        return Err("refused: subagent patch modifies a symlink (mode 120000)".into());
    }
    let paths = extract_patch_paths(patch);
    for rel in &paths {
        resolve_writable_under(repo, rel)?;
        if is_control_plane_path(rel) {
            return Err(format!(
                "refused: subagent patch touches control-plane path `{rel}`"
            ));
        }
        if is_sensitive_secret_path(rel) {
            return Err(format!(
                "refused: subagent patch touches sensitive secret path `{rel}`"
            ));
        }
    }
    Ok(paths)
}

/// Post-run hard enforcement of `allowed_paths` on the actual worktree diff
/// (catches out-of-scope edits made via `bash`, `task`, or `cli:*` workers).
pub(super) fn audit_patch_allowed_paths(
    patch: &str,
    allowed: &[String],
) -> Result<(), String> {
    if allowed.is_empty() || allowed.iter().any(|p| p == ".") {
        return Ok(());
    }
    let normalized: Vec<String> = allowed
        .iter()
        .map(|s| {
            s.trim()
                .replace('\\', "/")
                .trim_start_matches("./")
                .trim_start_matches('/')
                .trim_end_matches('/')
                .to_owned()
        })
        .filter(|s| !s.is_empty())
        .collect();
    if normalized.is_empty() {
        return Err("refused: allowed_paths resolved to empty set".into());
    }
    let mut violations = Vec::new();
    for rel in extract_patch_paths(patch) {
        let r = rel.replace('\\', "/");
        let r = r.trim_start_matches("./");
        let ok = normalized
            .iter()
            .any(|p| r == p || r.starts_with(&format!("{p}/")));
        if !ok {
            violations.push(rel);
        }
    }
    if violations.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "subagent violated allowed_paths ({}) by modifying out-of-scope file(s): {}",
            normalized.join(", "),
            violations.join(", ")
        ))
    }
}

/// Apply validated upstream DAG `.patch` files onto a freshly hydrated downstream
/// worktree and commit them into its detached baseline so downstream steps run on
/// top of upstream code edits while keeping their own `git diff HEAD` clean.
pub(super) fn apply_upstream_patches(
    worktree: &Path,
    patch_files: &[PathBuf],
) -> Result<usize, String> {
    let mut applied = 0usize;
    for pf in patch_files {
        let Ok(patch) = std::fs::read_to_string(pf) else {
            continue;
        };
        if patch.trim().is_empty() {
            continue;
        }
        validate_patch_safety(worktree, &patch)?;
        let mut child = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(["apply", "--3way", "--whitespace=nowarn", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn upstream git apply: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(patch.as_bytes())
                .map_err(|e| format!("pipe upstream patch: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("wait upstream git apply: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "failed to apply upstream DAG patch {}: {}",
                pf.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        applied += 1;
    }
    if applied > 0 {
        let add = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(["add", "-A"])
            .output()
            .map_err(|e| format!("stage upstream DAG baseline: {e}"))?;
        if !add.status.success() {
            return Err(format!(
                "failed to stage upstream DAG baseline: {}",
                String::from_utf8_lossy(&add.stderr).trim()
            ));
        }
        let staged = Command::new("git")
            .arg("-C")
            .arg(worktree)
            .args(["diff", "--cached", "--quiet"])
            .status()
            .map_err(|e| format!("check staged upstream DAG baseline: {e}"))?;
        if !staged.success() {
            let commit = Command::new("git")
                .arg("-C")
                .arg(worktree)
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
                    "twig-upstream-dag-baseline",
                ])
                .output()
                .map_err(|e| format!("commit upstream DAG baseline: {e}"))?;
            if !commit.status.success() {
                return Err(format!(
                    "failed to commit upstream DAG baseline: {}",
                    String::from_utf8_lossy(&commit.stderr).trim()
                ));
            }
        }
    }
    Ok(applied)
}

/// Fast O(1) patch check for Web Cockpit `Lineage` rows: returns `(added, deleted, files)`
/// when a subagent persisted a non-empty `.patch` artifact under `runs_root`.
pub fn peek_subagent_patch_stat(runs_root: &Path, sid: &str) -> Option<(usize, usize, usize)> {
    if !paths::valid_session(sid) {
        return None;
    }
    let patch_path = runs_root
        .join(format!("{sid}-runs"))
        .join(format!("subagent-{sid}.patch"));
    let text = std::fs::read_to_string(patch_path).ok()?;
    if text.trim().is_empty() {
        return None;
    }
    let (mut add, mut del, mut files) = (0usize, 0usize, 0usize);
    for line in text.lines() {
        if line.starts_with("diff --git ") {
            files += 1;
        } else if line.starts_with('+') && !line.starts_with("+++") {
            add += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            del += 1;
        }
    }
    (files > 0 || add > 0 || del > 0).then_some((add, del, files.max(1)))
}

/// Check or atomically 3-way apply an isolated subagent's worktree patch into `repo`
/// after fail-closed symlink, confinement, control-plane, and secret validation.
pub fn inspect_or_apply_subagent_patch(
    repo: &Path,
    runs_root: &Path,
    sid: &str,
    apply: bool,
) -> Result<Value, String> {
    let sid = sid.trim();
    if !paths::valid_session(sid) {
        return Err(format!("invalid subagent sid {sid:?}"));
    }
    let run_dir = runs_root.join(format!("{sid}-runs"));
    let patch_path = run_dir.join(format!("subagent-{sid}.patch"));
    let wt_dir = runs_root.join(format!("{sid}-wt"));
    let patch = std::fs::read_to_string(&patch_path)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            wt_dir
                .is_dir()
                .then(|| collect_worktree_diff(&wt_dir).1)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_default();
    if patch.trim().is_empty() {
        return Ok(json!({
            "sid": sid,
            "has_patch": false,
            "clean": true,
            "applied": false,
            "diff_stat": "",
            "patch": "",
        }));
    }
    validate_patch_safety(repo, &patch)?;
    let run_git_patch = |args: &[&str]| -> Result<std::process::Output, String> {
        let mut child = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn git apply: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(patch.as_bytes())
                .map_err(|e| format!("pipe patch: {e}"))?;
        }
        child
            .wait_with_output()
            .map_err(|e| format!("wait git apply: {e}"))
    };
    let stat_out = run_git_patch(&["apply", "--stat", "-"]).ok();
    let diff_stat = stat_out
        .as_ref()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let check = run_git_patch(&["apply", "--check", "--3way", "-"])?;
    let clean = check.status.success();
    let check_err = String::from_utf8_lossy(&check.stderr).trim().to_owned();
    let preview: String = patch.chars().take(16_000).collect();
    if !apply {
        return Ok(json!({
            "sid": sid,
            "has_patch": true,
            "clean": clean,
            "applied": false,
            "diff_stat": diff_stat,
            "patch": preview,
            "truncated": patch.chars().count() > 16_000,
            "error": (!clean).then_some(check_err),
        }));
    }
    if !clean {
        return Err(format!(
            "patch from {sid} has conflicts against current workspace (refused to apply):\n{check_err}\nHint: Inspect the diff via `subagent(action=\"check\", resume_sid={sid:?})` or resolve conflicting edits first."
        ));
    }
    let applied = run_git_patch(&["apply", "--3way", "-"])?;
    if !applied.status.success() {
        let err = String::from_utf8_lossy(&applied.stderr).trim().to_owned();
        return Err(format!("git apply --3way failed for {sid}: {err}"));
    }
    Ok(json!({
        "sid": sid,
        "has_patch": true,
        "clean": true,
        "applied": true,
        "diff_stat": diff_stat,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("spawn git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn collect_diff_includes_untracked_validates_safety_and_propagates_dag_patches() {
        let base = std::env::temp_dir().join(format!(
            "twig-patch-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        let wave2 = base.join("wave2");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("lib.rs"), "pub fn v() -> i32 { 1 }\n").unwrap();
        git(&repo, &["add", "."]);
        git(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "init",
            ],
        );
        git(&repo, &["worktree", "add", "--detach", "-q", wave2.to_str().unwrap(), "HEAD"]);

        // Wave 1 creates a brand-new untracked file and modifies lib.rs
        std::fs::write(repo.join("lib.rs"), "pub fn v() -> i32 { 2 }\n").unwrap();
        std::fs::write(repo.join("helper.rs"), "pub const H: i32 = 42;\n").unwrap();
        let (stat, patch) = collect_worktree_diff(&repo);
        let stat_str = stat.unwrap_or_default();
        assert!(stat_str.contains("helper.rs"), "untracked file missing from stat: {stat_str}");
        assert!(patch.contains("pub const H: i32 = 42;"), "untracked content missing");
        assert!(validate_patch_safety(&wave2, &patch).is_ok());

        // Symlink creation and control-plane edits must be rejected fail-closed
        let symlink_patch = "diff --git a/link b/link\nnew file mode 120000\n--- /dev/null\n+++ b/link\n@@ -0,0 +1 @@\n+/etc/passwd\n";
        assert!(validate_patch_safety(&wave2, symlink_patch).is_err());
        let ctrl_patch = "diff --git a/.twig/project.json b/.twig/project.json\n--- /dev/null\n+++ b/.twig/project.json\n@@ -0,0 +1 @@\n+{}\n";
        assert!(validate_patch_safety(&wave2, ctrl_patch).is_err());

        // Apply Wave 1 patch into Wave 2 worktree and verify downstream sees the edits
        let pf = base.join("wave1.patch");
        std::fs::write(&pf, &patch).unwrap();
        let applied = apply_upstream_patches(&wave2, &[pf]).expect("apply upstream");
        assert_eq!(applied, 1);
        assert_eq!(std::fs::read_to_string(wave2.join("lib.rs")).unwrap(), "pub fn v() -> i32 { 2 }\n");
        assert_eq!(std::fs::read_to_string(wave2.join("helper.rs")).unwrap(), "pub const H: i32 = 42;\n");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn transitive_three_hop_patches_preserve_ancestor_and_isolate_allowed_paths() {
        let base = std::env::temp_dir().join(format!(
            "twig-patch-3hop-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        let wt_b = base.join("wt_b");
        let wt_c = base.join("wt_c");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::create_dir_all(repo.join("tests")).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("src/core.rs"), "pub fn val() -> i32 { 1 }\n").unwrap();
        std::fs::write(repo.join("tests/keep.rs"), "// base\n").unwrap();
        git(&repo, &["add", "."]);
        git(
            &repo,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "init",
            ],
        );

        // Step A edits src/core.rs
        std::fs::write(repo.join("src/core.rs"), "pub fn val() -> i32 { 99 }\n").unwrap();
        let (_, patch_a) = collect_worktree_diff(&repo);
        let pf_a = base.join("a.patch");
        std::fs::write(&pf_a, &patch_a).unwrap();
        git(&repo, &["checkout", "--", "src/core.rs"]);

        // Step B depends on A with allowed_paths=["tests"]; A's edit must not trip B's audit
        git(&repo, &["worktree", "add", "--detach", "-q", wt_b.to_str().unwrap(), "HEAD"]);
        assert_eq!(apply_upstream_patches(&wt_b, std::slice::from_ref(&pf_a)).unwrap(), 1);
        std::fs::write(wt_b.join("tests/core_test.rs"), "assert_eq!(val(), 99);\n").unwrap();
        let (_, patch_b) = collect_worktree_diff(&wt_b);
        assert!(
            audit_patch_allowed_paths(&patch_b, &["tests".to_owned()]).is_ok(),
            "upstream patch A leaked into B's delta diff: {patch_b}"
        );
        let pf_b = base.join("b.patch");
        std::fs::write(&pf_b, &patch_b).unwrap();

        // Step C depends transitively on [A, B] in topological order
        git(&repo, &["worktree", "add", "--detach", "-q", wt_c.to_str().unwrap(), "HEAD"]);
        assert_eq!(
            apply_upstream_patches(&wt_c, &[pf_a, pf_b]).unwrap(),
            2
        );
        assert_eq!(
            std::fs::read_to_string(wt_c.join("src/core.rs")).unwrap(),
            "pub fn val() -> i32 { 99 }\n"
        );
        assert_eq!(
            std::fs::read_to_string(wt_c.join("tests/core_test.rs")).unwrap(),
            "assert_eq!(val(), 99);\n"
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
