//! Actor-isolated hunk-level `/undo` (`reverse_merge_agent_hunks`).
//!
//! When an agent edits a file (`before -> after`) and the human subsequently edits
//! unrelated lines on disk (`after -> disk`), reverting via a naive whole-file snapshot
//! would clobber the human's edits. This pure-stdlib 3-way line-hunk merger computes
//! exact LCS hunks from `after -> before` (reverse of agent edit) and `after -> disk`
//! (concurrent human edits), applies only the agent's reverse hunks when disjoint, and
//! fails closed on overlapping conflicts without touching the file.

/// One contiguous replacement over base lines `base[start..end] -> replacement`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    start: usize,
    end: usize,
    replacement: Vec<String>,
}

/// Outcome of attempting to revert an agent edit against current disk bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum UndoMerge {
    /// Disk still matches `after`; caller can restore `before` verbatim.
    ExactFastPath,
    /// Human made disjoint edits; returns merged bytes preserving human hunks.
    Merged {
        bytes: Vec<u8>,
        agent_hunks_reverted: usize,
    },
    /// Overlapping edit or concurrent binary modification; fail closed.
    Conflict(String),
}

fn split_lines_lossless(text: &str) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split_inclusive('\n').map(str::to_owned).collect()
}

/// Compute minimal replacement hunks transforming `base` into `target` via bounded LCS.
fn diff_hunks(base: &[String], target: &[String]) -> Option<Vec<Hunk>> {
    // Strip common prefix and suffix so LCS only runs on the changed middle window.
    let mut pre = 0usize;
    let min_len = base.len().min(target.len());
    while pre < min_len && base[pre] == target[pre] {
        pre += 1;
    }
    let mut suf = 0usize;
    while suf < (base.len() - pre).min(target.len() - pre)
        && base[base.len() - 1 - suf] == target[target.len() - 1 - suf]
    {
        suf += 1;
    }
    let b_mid = &base[pre..base.len() - suf];
    let t_mid = &target[pre..target.len() - suf];
    if b_mid.is_empty() && t_mid.is_empty() {
        return Some(Vec::new());
    }
    // Bound DP table at 4M cells so huge generated files never stall `/undo`.
    if b_mid.len().saturating_mul(t_mid.len()) > 4_000_000 {
        return None;
    }

    let n = b_mid.len();
    let m = t_mid.len();
    let cols = m + 1;
    let mut dp = vec![0u32; (n + 1) * cols];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * cols + j] = if b_mid[i] == t_mid[j] {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }

    let mut matches: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if b_mid[i] == t_mid[j] {
            matches.push((i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    matches.push((n, m));

    let mut hunks = Vec::new();
    let (mut bi, mut ti) = (0usize, 0usize);
    for (mb, mt) in matches {
        if bi < mb || ti < mt {
            hunks.push(Hunk {
                start: pre + bi,
                end: pre + mb,
                replacement: t_mid[ti..mt].to_vec(),
            });
        }
        bi = mb.saturating_add(1);
        ti = mt.saturating_add(1);
    }
    Some(hunks)
}

fn hunks_overlap(a: &Hunk, b: &Hunk) -> bool {
    if a.start == a.end && b.start == b.end {
        return a.start == b.start;
    }
    if a.start == a.end {
        return a.start >= b.start && a.start <= b.end;
    }
    if b.start == b.end {
        return b.start >= a.start && b.start <= a.end;
    }
    a.start < b.end && b.start < a.end
}

/// Safely revert an agent edit (`before -> after`) against current `disk` contents.
pub(super) fn reverse_merge_agent_hunks(
    before: &[u8],
    after: Option<&[u8]>,
    disk: Option<&[u8]>,
    rel: &str,
) -> UndoMerge {
    let Some(after_bytes) = after else {
        // File was deleted by agent; if absent on disk, safe to restore verbatim.
        return match disk {
            None => UndoMerge::ExactFastPath,
            Some(_) => UndoMerge::Conflict(format!(
                "refused: `{rel}` was recreated manually after agent deletion; resolve manually"
            )),
        };
    };
    let Some(disk_bytes) = disk else {
        // Nothing on disk to clobber; restoring `before` is safe (e.g. retry after removing obstacle).
        return UndoMerge::ExactFastPath;
    };
    if disk_bytes == after_bytes {
        return UndoMerge::ExactFastPath;
    }
    let (Ok(before_s), Ok(after_s), Ok(disk_s)) = (
        std::str::from_utf8(before),
        std::str::from_utf8(after_bytes),
        std::str::from_utf8(disk_bytes),
    ) else {
        return UndoMerge::Conflict(format!(
            "refused: binary file `{rel}` changed on disk after agent edit; refusing to clobber"
        ));
    };

    let base_lines = split_lines_lossless(after_s);
    let before_lines = split_lines_lossless(before_s);
    let disk_lines = split_lines_lossless(disk_s);

    let (Some(agent_rev), Some(human_hunks)) = (
        diff_hunks(&base_lines, &before_lines),
        diff_hunks(&base_lines, &disk_lines),
    ) else {
        return UndoMerge::Conflict(format!(
            "refused: `{rel}` changed concurrently and diff window exceeds safe hunk merge bound"
        ));
    };

    for ah in &agent_rev {
        for hh in &human_hunks {
            if hunks_overlap(ah, hh) {
                let ln = ah.start.min(hh.start) + 1;
                return UndoMerge::Conflict(format!(
                    "refused: `{rel}` was modified manually on overlapping lines (conflict near L{ln}); resolve manually instead of clobbering"
                ));
            }
        }
    }

    let mut all: Vec<Hunk> = Vec::with_capacity(agent_rev.len() + human_hunks.len());
    all.extend(agent_rev.iter().cloned());
    all.extend(human_hunks);
    all.sort_by_key(|h| (h.start, h.end));

    let mut merged = String::with_capacity(disk_s.len().max(before_s.len()));
    let mut cursor = 0usize;
    for h in all {
        for line in &base_lines[cursor..h.start] {
            merged.push_str(line);
        }
        for line in &h.replacement {
            merged.push_str(line);
        }
        cursor = h.end;
    }
    for line in &base_lines[cursor..] {
        merged.push_str(line);
    }

    UndoMerge::Merged {
        bytes: merged.into_bytes(),
        agent_hunks_reverted: agent_rev.len(),
    }
}

/// Apply one undo snapshot to disk, returning `(summary, restored_file_exists)`.
pub(super) fn apply_undo_snapshot(
    target: &std::path::Path,
    rel: &str,
    previous: Option<&[u8]>,
    after: Option<&[u8]>,
) -> Result<(String, bool), String> {
    match previous {
        Some(prev) => {
            let disk = match std::fs::read(target) {
                Ok(b) => Some(b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(format!("restore {rel}: {e}")),
            };
            let (to_write, note) = match reverse_merge_agent_hunks(prev, after, disk.as_deref(), rel) {
                UndoMerge::ExactFastPath => {
                    (prev.to_vec(), format!("restored {rel} ({} bytes)", prev.len()))
                }
                UndoMerge::Merged {
                    bytes,
                    agent_hunks_reverted,
                } => (
                    bytes,
                    format!(
                        "reverted {agent_hunks_reverted} agent hunk(s) in {rel} while preserving concurrent manual edits"
                    ),
                ),
                UndoMerge::Conflict(msg) => return Err(msg),
            };
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create parent dirs for {rel}: {e}"))?;
            }
            std::fs::write(target, &to_write).map_err(|e| format!("restore {rel}: {e}"))?;
            Ok((note, true))
        }
        None => {
            if let Some(after_bytes) = after {
                if let Ok(disk) = std::fs::read(target) {
                    if disk != after_bytes {
                        return Err(format!(
                            "refused: newly created `{rel}` was modified manually after agent write; refusing to delete"
                        ));
                    }
                }
            }
            if target.exists() {
                std::fs::remove_file(target).map_err(|e| format!("remove {rel}: {e}"))?;
            }
            Ok((format!("removed newly created {rel}"), false))
        }
    }
}

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Fast deterministic 2-hex-char line hash (`00`..`ff`) for hash-anchored `read()`/`edit()`.
pub(super) fn line_hash2(line: &str) -> String {
    let clean = line.trim_end_matches('\r');
    let mut h: u32 = 0x811c_9dc5;
    for &b in clean.as_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let folded = ((h >> 24) ^ (h >> 16) ^ (h >> 8) ^ h) & 0xff;
    format!("{folded:02x}")
}

/// Format one 1-based line as `  42:a3| <line>` for hash-anchored reads.
pub(super) fn format_hashed_line(line_no: usize, line: &str) -> String {
    format!("{line_no:>4}:{}| {line}", line_hash2(line))
}

fn parse_line_anchor(raw: &str, label: &str) -> Result<(usize, String), String> {
    let trimmed = raw.trim().trim_start_matches(['L', 'l']);
    let core = trimmed.split('|').next().unwrap_or(trimmed).trim();
    let Some((ln_s, hash_s)) = core.split_once(':') else {
        return Err(format!(
            "edit failed: invalid {label} {raw:?}; expected `line:hash` from read() (e.g. \"42:a3\")"
        ));
    };
    let ln = ln_s
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|&n| n >= 1)
        .ok_or_else(|| format!("edit failed: invalid line number in {label} {raw:?}"))?;
    let hash = hash_s.trim().to_ascii_lowercase();
    if hash.len() != 2 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "edit failed: invalid 2-hex hash in {label} {raw:?}; expected `line:hh` from read()"
        ));
    }
    Ok((ln, hash))
}

/// Replace 1-based inclusive line range `[start_anchor..=end_anchor]` after verifying
/// line content hashes against current file text (fail-closed on stale anchors).
pub(super) fn apply_anchor_edit(
    before: &str,
    start_anchor: &str,
    end_anchor: Option<&str>,
    new_string: &str,
    path: &str,
) -> Result<String, String> {
    let (start_ln, start_hash) = parse_line_anchor(start_anchor, "start_anchor")?;
    let (end_ln, end_hash) = match end_anchor.map(str::trim).filter(|s| !s.is_empty()) {
        Some(ea) => parse_line_anchor(ea, "end_anchor")?,
        None => (start_ln, start_hash.clone()),
    };
    if end_ln < start_ln {
        return Err(format!(
            "edit failed: end_anchor line {end_ln} precedes start_anchor line {start_ln} in {path}"
        ));
    }
    let crlf = before.contains("\r\n");
    let lines = split_lines_lossless(before);
    if lines.is_empty() || end_ln > lines.len() {
        return Err(format!(
            "edit failed: anchor range {start_ln}..={end_ln} out of bounds for {path} ({} lines)",
            lines.len()
        ));
    }
    let verify = |ln: usize, want: &str, label: &str| -> Result<(), String> {
        let actual_line = lines[ln - 1].trim_end_matches(['\r', '\n']);
        let actual_hash = line_hash2(actual_line);
        if actual_hash != want {
            let lo = ln.saturating_sub(3).max(1);
            let hi = (ln + 2).min(lines.len());
            let ctx = (lo..=hi)
                .map(|i| format_hashed_line(i, lines[i - 1].trim_end_matches(['\r', '\n'])))
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!(
                "edit failed: {label} hash mismatch at {path}:{ln} (expected {ln}:{want}, actual {ln}:{actual_hash}). Current lines:\n{ctx}"
            ));
        }
        Ok(())
    };
    verify(start_ln, &start_hash, "start_anchor")?;
    if end_ln != start_ln || end_hash != start_hash {
        verify(end_ln, &end_hash, "end_anchor")?;
    }

    let range_had_nl = lines[end_ln - 1].ends_with('\n');
    let sep = if crlf { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(before.len() + new_string.len());
    for line in &lines[..start_ln - 1] {
        out.push_str(line);
    }
    if !new_string.is_empty() {
        let normalized = if crlf {
            new_string.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            new_string.replace("\r\n", "\n")
        };
        out.push_str(&normalized);
        if range_had_nl && !normalized.ends_with('\n') {
            out.push_str(sep);
        }
    }
    for line in &lines[end_ln..] {
        out.push_str(line);
    }
    if out == before {
        return Err(format!("refused: anchor edit produced no changes in {path}"));
    }
    Ok(out)
}

fn is_test_like_rel(rel_low: &str) -> bool {
    let fname = rel_low.rsplit('/').next().unwrap_or(rel_low);
    rel_low.starts_with("tests/")
        || rel_low.starts_with("test/")
        || rel_low.starts_with("spec/")
        || rel_low.starts_with("__tests__/")
        || rel_low.contains("/tests/")
        || rel_low.contains("/test/")
        || rel_low.contains("/spec/")
        || rel_low.contains("/__tests__/")
        || fname.starts_with("test_")
        || fname.contains("_test.")
        || fname.contains("_spec.")
        || fname.contains(".test.")
        || fname.contains(".spec.")
}

/// Zero-prompt-cost related-test discovery appended after code edits/writes.
pub(super) fn find_related_tests(root: &Path, rel: &str) -> Option<String> {
    let rel_norm = rel.replace('\\', "/");
    let rel_low = rel_norm.to_ascii_lowercase();
    if is_test_like_rel(&rel_low) {
        return None;
    }
    let ext = Path::new(&rel_norm).extension().and_then(|s| s.to_str())?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "py" | "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "go" | "java" | "kt" | "c" | "cc" | "cpp" | "h" | "hpp" | "rb"
    ) {
        return None;
    }
    let stem = Path::new(&rel_norm)
        .file_stem()
        .and_then(|s| s.to_str())?
        .to_ascii_lowercase();
    if stem.len() < 2 || matches!(stem.as_str(), "mod" | "lib" | "main" | "index" | "__init__") {
        // Fall back to parent directory name for index/mod/__init__ files.
        let parent = Path::new(&rel_norm)
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)?;
        if parent.len() < 2 {
            return None;
        }
        return find_related_tests_for_key(root, &rel_norm, &parent, None);
    }
    let parent = Path::new(&rel_norm)
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    find_related_tests_for_key(root, &rel_norm, &stem, parent.as_deref())
}

fn find_related_tests_for_key(
    root: &Path,
    rel_norm: &str,
    stem: &str,
    parent: Option<&str>,
) -> Option<String> {
    let mut queue: std::collections::VecDeque<(std::path::PathBuf, bool)> =
        std::collections::VecDeque::new();
    for dir in ["tests", "test", "spec", "__tests__"] {
        let p = root.join(dir);
        if p.is_dir() && !p.is_symlink() {
            queue.push_back((p, true));
        }
    }
    if let Some(p) = Path::new(rel_norm)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
    {
        let abs_p = root.join(p);
        if abs_p.is_dir() && !abs_p.is_symlink() {
            queue.push_back((abs_p, false));
        }
    }
    if queue.is_empty() {
        return None;
    }
    let mut visited = 0usize;
    let mut scored: Vec<(usize, String)> = Vec::new();
    while let Some((dir, recursive)) = queue.pop_front() {
        if visited >= 450 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if visited >= 450 {
                break;
            }
            visited += 1;
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = entry.path();
            let fname = entry.file_name().to_string_lossy().into_owned();
            if fname.starts_with('.')
                || matches!(
                    fname.as_str(),
                    "target" | "node_modules" | "__pycache__" | "build" | "dist" | ".venv" | "venv"
                )
            {
                continue;
            }
            if ft.is_dir() {
                if recursive {
                    queue.push_back((p, true));
                }
                continue;
            }
            let Ok(cand_rel_p) = p.strip_prefix(root) else {
                continue;
            };
            let cand_rel = cand_rel_p.to_string_lossy().replace('\\', "/");
            if cand_rel == rel_norm {
                continue;
            }
            let cand_low = cand_rel.to_ascii_lowercase();
            if !is_test_like_rel(&cand_low) {
                continue;
            }
            let cand_stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut score = 0usize;
            if cand_stem == format!("test_{stem}")
                || cand_stem == format!("{stem}_test")
                || cand_stem == format!("{stem}_spec")
                || cand_stem == format!("{stem}.test")
                || cand_stem == format!("{stem}.spec")
                || cand_stem == format!("test_{stem}s")
            {
                score += 100;
            } else if cand_stem.contains(stem) {
                score += 50;
            }
            if let Some(par) = parent.filter(|s| s.len() >= 3) {
                if cand_low.contains(par) {
                    score += 25;
                }
            }
            if score >= 50 {
                scored.push((score, cand_rel));
            }
        }
    }
    if scored.is_empty() {
        return None;
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.dedup_by(|a, b| a.1 == b.1);
    let picks: Vec<&str> = scored.iter().take(4).map(|(_, p)| p.as_str()).collect();
    Some(format!("\nRelated tests: {}", picks.join(", ")))
}

fn hunk_coord_key(header_line: &str) -> Option<&str> {
    let rest = header_line.trim().strip_prefix("@@ ")?;
    let end = rest.find(" @@")?;
    Some(&rest[..end])
}

/// Revert a single uncommitted diff hunk in `file` via `git apply --reverse`.
/// When `hunk_header` (`@@ -a,b +c,d @@ ...`) is supplied, matches by exact hunk coordinates
/// and fails closed if the hunk is staged or shifted rather than reverting the wrong hunk.
pub(crate) fn revert_worktree_hunk(
    worktree: &Path,
    file: &str,
    hunk_index: usize,
    hunk_header: Option<&str>,
) -> Result<String, String> {
    let clean = file.trim().trim_start_matches("./").replace('\\', "/");
    if clean.is_empty()
        || clean == "."
        || clean.starts_with('/')
        || clean.split('/').any(|seg| seg == "..")
    {
        return Err("invalid file path for hunk revert".into());
    }
    if crate::runtime::policy::is_sensitive_secret_path(&clean) {
        return Err(format!("refused: hunk revert on secret path `{clean}` is blocked"));
    }
    let root = worktree
        .canonicalize()
        .map_err(|e| format!("worktree: {e}"))?;
    let joined = root.join(&clean);
    if joined.exists() {
        let canon = joined.canonicalize().map_err(|e| format!("{clean}: {e}"))?;
        if !canon.starts_with(&root) {
            return Err(format!("refused: `{clean}` escapes worktree"));
        }
        if canon.is_dir() {
            return Err(format!("refused: `{clean}` is a directory"));
        }
    }
    let diff_out = Command::new("git")
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(&root)
        .args(["-c", "diff.noprefix=false", "diff", "--no-color", "--no-ext-diff", "-U3", "--", &clean])
        .output()
        .map_err(|e| format!("git diff failed: {e}"))?;
    if !diff_out.status.success() {
        return Err(format!(
            "git diff failed: {}",
            String::from_utf8_lossy(&diff_out.stderr).trim()
        ));
    }
    let diff_txt = String::from_utf8_lossy(&diff_out.stdout);
    let patch = extract_single_hunk_patch(&diff_txt, hunk_index, hunk_header)?;
    let mut child = Command::new("git")
        .arg("--literal-pathspecs")
        .arg("-C")
        .arg(&root)
        .args(["apply", "--reverse", "--whitespace=nowarn", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn git apply: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(patch.as_bytes())
            .map_err(|e| format!("write hunk patch: {e}"))?;
    }
    let res = child
        .wait_with_output()
        .map_err(|e| format!("wait git apply: {e}"))?;
    if !res.status.success() {
        let err = String::from_utf8_lossy(&res.stderr).trim().to_owned();
        return Err(if err.is_empty() {
            "git apply --reverse failed".into()
        } else {
            format!("git apply --reverse failed: {err}")
        });
    }
    Ok(format!("reverted hunk #{} in {clean}", hunk_index + 1))
}

fn extract_single_hunk_patch(
    diff_txt: &str,
    hunk_index: usize,
    hunk_header: Option<&str>,
) -> Result<String, String> {
    if diff_txt.lines().filter(|l| l.starts_with("diff --git ")).count() > 1 {
        return Err("refused: path matched multiple files".into());
    }
    let mut header = String::new();
    let mut hunks: Vec<String> = Vec::new();
    let mut cur: Option<String> = None;
    for line in diff_txt.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            if let Some(prev) = cur.take() {
                hunks.push(prev);
            }
            cur = Some(line.to_owned());
        } else if let Some(ref mut buf) = cur {
            buf.push_str(line);
        } else {
            header.push_str(line);
        }
    }
    if let Some(last) = cur {
        hunks.push(last);
    }
    if header.is_empty() || hunks.is_empty() {
        return Err(
            "no unstaged diff hunks found for file (if changes are staged, unstage them first)"
                .into(),
        );
    }
    let hunk = if let Some(want_hdr) = hunk_header.map(str::trim).filter(|s| !s.is_empty()) {
        let want_coord = hunk_coord_key(want_hdr);
        hunks
            .iter()
            .find(|h| {
                let first = h.lines().next().unwrap_or("");
                want_coord.is_some() && hunk_coord_key(first) == want_coord
            })
            .ok_or_else(|| {
                "hunk coordinates did not match unstaged diff (hunk may be staged or stale; refresh or unstage first)".to_owned()
            })?
    } else {
        hunks.get(hunk_index).ok_or_else(|| {
            format!(
                "hunk index {hunk_index} out of range (file has {} hunk(s))",
                hunks.len()
            )
        })?
    };
    Ok(format!("{header}{hunk}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_path_when_disk_matches_agent_after_bytes() {
        let res = reverse_merge_agent_hunks(b"a\nb\n", Some(b"a\nB\n"), Some(b"a\nB\n"), "f.rs");
        assert_eq!(res, UndoMerge::ExactFastPath);
    }

    #[test]
    fn reverts_agent_hunk_while_preserving_disjoint_human_edits() {
        let before = b"line1\nold_agent\nline3\nline4\nhuman_orig\n";
        let after = b"line1\nnew_agent\nline3\nline4\nhuman_orig\n";
        let disk = b"line1\nnew_agent\nline3\nline4\nhuman_edited\nextra_human\n";

        match reverse_merge_agent_hunks(before, Some(after), Some(disk), "src/lib.rs") {
            UndoMerge::Merged {
                bytes,
                agent_hunks_reverted,
            } => {
                assert_eq!(agent_hunks_reverted, 1);
                assert_eq!(
                    String::from_utf8(bytes).unwrap(),
                    "line1\nold_agent\nline3\nline4\nhuman_edited\nextra_human\n"
                );
            }
            other => panic!("expected Merged, got {other:?}"),
        }
    }

    #[test]
    fn fails_closed_when_human_modified_same_lines_as_agent() {
        let before = b"line1\nold_agent\nline3\n";
        let after = b"line1\nnew_agent\nline3\n";
        let disk = b"line1\nhuman_override\nline3\n";

        match reverse_merge_agent_hunks(before, Some(after), Some(disk), "src/lib.rs") {
            UndoMerge::Conflict(msg) => {
                assert!(msg.contains("overlapping lines") && msg.contains("L2"), "{msg}");
            }
            other => panic!("expected Conflict, got {other:?}"),
        }
    }

    #[test]
    fn fails_closed_on_concurrent_binary_modification() {
        let before = &[0u8, 159, 146, 150];
        let after = &[0u8, 159, 1, 2];
        let disk = &[0u8, 159, 9, 9];
        assert!(matches!(
            reverse_merge_agent_hunks(before, Some(after), Some(disk), "blob.bin"),
            UndoMerge::Conflict(_)
        ));
    }

    #[test]
    fn anchor_edit_replaces_verified_range_and_rejects_stale_hash() {
        let doc = "alpha\nbeta\ngamma\ndelta\n";
        let a2 = format!("2:{}", line_hash2("beta"));
        let a3 = format!("3:{}", line_hash2("gamma"));
        let updated = apply_anchor_edit(doc, &a2, Some(&a3), "BETA_NEW\nGAMMA_NEW", "demo.txt").unwrap();
        assert_eq!(updated, "alpha\nBETA_NEW\nGAMMA_NEW\ndelta\n");

        let stale = apply_anchor_edit(doc, "2:ff", None, "X", "demo.txt");
        if line_hash2("beta") != "ff" {
            let err = stale.unwrap_err();
            assert!(err.contains("hash mismatch") && err.contains(&a2), "{err}");
        }
    }

    #[test]
    fn find_related_tests_discovers_matching_python_and_rust_tests() {
        let dir = std::env::temp_dir().join(format!("twig-rel-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sphinx/writers")).unwrap();
        std::fs::create_dir_all(dir.join("tests")).unwrap();
        std::fs::write(dir.join("sphinx/writers/latex.py"), "class LaTeXTranslator: pass\n").unwrap();
        std::fs::write(dir.join("tests/test_build_latex.py"), "def test_x(): pass\n").unwrap();
        std::fs::write(dir.join("tests/test_unrelated.py"), "def test_u(): pass\n").unwrap();

        let hint = find_related_tests(&dir, "sphinx/writers/latex.py").unwrap();
        assert!(hint.contains("tests/test_build_latex.py"), "{hint}");
        assert!(!hint.contains("test_unrelated.py"), "{hint}");
        assert!(find_related_tests(&dir, "tests/test_build_latex.py").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn revert_worktree_hunk_reverts_only_selected_hunk() {
        let dir = std::env::temp_dir().join(format!("twig-hunk-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            let st = Command::new("git").arg("-C").arg(&dir).args(args).status().unwrap();
            assert!(st.success(), "git {args:?} failed");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@twig.local"]);
        run(&["config", "user.name", "twig"]);
        let orig = (1..=20).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n") + "\n";
        std::fs::write(dir.join("sample.txt"), &orig).unwrap();
        run(&["add", "sample.txt"]);
        run(&["commit", "-q", "-m", "init"]);

        let edited = orig
            .replace("line 2\n", "LINE_TWO_CHANGED\n")
            .replace("line 18\n", "LINE_EIGHTEEN_CHANGED\n");
        std::fs::write(dir.join("sample.txt"), &edited).unwrap();

        let msg = revert_worktree_hunk(&dir, "sample.txt", 1, Some("@@ -15,6 +15,6 @@")).unwrap();
        assert!(msg.contains("reverted hunk #2"), "{msg}");
        let after = std::fs::read_to_string(dir.join("sample.txt")).unwrap();
        assert!(after.contains("LINE_TWO_CHANGED\n"), "hunk 0 must stay intact");
        assert!(after.contains("line 18\n") && !after.contains("LINE_EIGHTEEN_CHANGED"), "hunk 1 must revert");
        // Mismatched coordinates fail closed instead of reverting the wrong hunk.
        assert!(revert_worktree_hunk(&dir, "sample.txt", 0, Some("@@ -99,3 +99,3 @@")).is_err());
        // Glob pathspec cannot bypass secret-path or match other files.
        assert!(revert_worktree_hunk(&dir, "sampl?", 0, None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
