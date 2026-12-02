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
            let disk = std::fs::read(target).ok();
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
}
