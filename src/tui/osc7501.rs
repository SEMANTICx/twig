//! Native OSC 7501 (Program Status Protocol) emitter for `twig`.
//!
//! Wire format (per Mitchell Hashimoto / Superlogical / Herdr-core spec):
//!   `\x1b]7501;state=<S>[:id=<ID>][:kind=<K>][:progress=<0..100>][:app=<APP>][:title=<b64>][:msg=<b64>]\x1b\\`
//!
//! Hard safety limits enforced before emission:
//! - `app`: <= 32 printable ASCII bytes
//! - `id`: <= 128 bytes, <= 8 `/`-separated segments (`[A-Za-z0-9_.+-]`)
//! - `title`: <= 192 UTF-8 bytes (base64-encoded on wire)
//! - `msg`: <= 2,048 UTF-8 bytes (base64-encoded on wire)
//! - total sequence: <= 4,096 bytes

use std::collections::BTreeMap;
use std::io::{self, Write};

const MAX_SEQ_BYTES: usize = 4_096;
const MAX_TITLE_BYTES: usize = 192;
const MAX_MSG_BYTES: usize = 2_048;
const MAX_ID_BYTES: usize = 128;
const MAX_ID_DEPTH: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramState {
    Idle,
    Working,
    Blocked,
    Done,
    Error,
    Clear,
}

impl ProgramState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Error => "error",
            Self::Clear => "clear",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockedKind {
    Permission,
    Question,
}

impl BlockedKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Question => "question",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusPayload {
    pub state: ProgramState,
    pub id: Option<String>,
    pub kind: Option<BlockedKind>,
    pub progress: Option<u8>,
    pub title: Option<String>,
    pub msg: Option<String>,
}

/// Sanitize a hierarchical record id into valid OSC 7501 path syntax (`<= 128B`, `<= 8` levels).
pub fn sanitize_id(raw: &str) -> Option<String> {
    let mut segs = Vec::new();
    for seg in raw.split('/').filter(|s| !s.is_empty()).take(MAX_ID_DEPTH) {
        let clean: String = seg
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '+' | '-') {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        if !clean.is_empty() && !matches!(clean.as_str(), "." | "..") {
            segs.push(clean);
        }
    }
    if segs.is_empty() {
        return None;
    }
    let mut joined = segs.join("/");
    if joined.len() > MAX_ID_BYTES {
        joined.truncate(MAX_ID_BYTES);
    }
    loop {
        while joined.ends_with('/') {
            joined.pop();
        }
        let tail = joined.rsplit('/').next().unwrap_or(joined.as_str());
        if matches!(tail, "." | "..") {
            let cut = joined.len().saturating_sub(tail.len());
            joined.truncate(cut);
        } else {
            break;
        }
    }
    (!joined.is_empty()).then_some(joined)
}

fn truncate_utf8(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn b64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Format a spec-compliant OSC 7501 escape sequence, respecting all byte-length limits.
pub fn encode_sequence(p: &StatusPayload) -> String {
    let mut body = format!("state={}", p.state.as_str());
    if let Some(id) = p.id.as_deref().and_then(sanitize_id) {
        body.push_str(":id=");
        body.push_str(&id);
    }
    if p.state != ProgramState::Clear {
        if let Some(kind) = p.kind {
            if p.state == ProgramState::Blocked {
                body.push_str(":kind=");
                body.push_str(kind.as_str());
            }
        }
        if let Some(pct) = p.progress {
            if matches!(p.state, ProgramState::Working | ProgramState::Blocked) {
                body.push_str(":progress=");
                body.push_str(&pct.min(100).to_string());
            }
        }
        body.push_str(":app=twig");
        if let Some(title) = p.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let trimmed = truncate_utf8(title, MAX_TITLE_BYTES);
            body.push_str(":title=");
            body.push_str(&b64_encode(trimmed.as_bytes()));
        }
        if let Some(msg) = p.msg.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let trimmed = truncate_utf8(msg, MAX_MSG_BYTES);
            let encoded = b64_encode(trimmed.as_bytes());
            // Overhead: `\x1b]7501;` (7) + `:msg=` (5) + `\x1b\\` (2) = 14 bytes.
            if body.len() + encoded.len() + 14 <= MAX_SEQ_BYTES {
                body.push_str(":msg=");
                body.push_str(&encoded);
            }
        }
    }
    let mut seq = format!("\x1b]7501;{body}\x1b\\");
    if seq.len() > MAX_SEQ_BYTES {
        let id_part = p
            .id
            .as_deref()
            .and_then(sanitize_id)
            .map(|id| format!(":id={id}"))
            .unwrap_or_default();
        let app_part = if p.state == ProgramState::Clear { "" } else { ":app=twig" };
        seq = format!("\x1b]7501;state={}{id_part}{app_part}\x1b\\", p.state.as_str());
    }
    seq
}

/// Deduplicating tracker that emits OSC 7501 only when root or hierarchical subagent state changes.
#[derive(Default)]
pub struct Osc7501Tracker {
    last_root: Option<StatusPayload>,
    children: BTreeMap<String, StatusPayload>,
    was_working: bool,
    latched_done: Option<ProgramState>,
    last_turn_errored: bool,
}

impl Osc7501Tracker {
    pub fn ack_idle(&mut self) {
        self.latched_done = None;
    }

    pub fn note_turn_error(&mut self) {
        self.last_turn_errored = true;
    }

    pub fn sync_root(
        &mut self,
        running: bool,
        blocked: Option<(BlockedKind, String)>,
        title: &str,
        working_msg: &str,
    ) -> Option<String> {
        let next = if let Some((kind, msg)) = blocked {
            self.was_working = true;
            self.latched_done = None;
            StatusPayload {
                state: ProgramState::Blocked,
                id: None,
                kind: Some(kind),
                progress: None,
                title: Some(title.to_owned()),
                msg: Some(msg),
            }
        } else if running {
            self.was_working = true;
            self.latched_done = None;
            self.last_turn_errored = false;
            StatusPayload {
                state: ProgramState::Working,
                id: None,
                kind: None,
                progress: None,
                title: Some(title.to_owned()),
                msg: Some(working_msg.to_owned()),
            }
        } else if self.was_working {
            self.was_working = false;
            let st = if std::mem::take(&mut self.last_turn_errored) {
                ProgramState::Error
            } else {
                ProgramState::Done
            };
            self.latched_done = Some(st);
            StatusPayload {
                state: st,
                id: None,
                kind: None,
                progress: None,
                title: Some(title.to_owned()),
                msg: None,
            }
        } else if let Some(st) = self.latched_done {
            StatusPayload {
                state: st,
                id: None,
                kind: None,
                progress: None,
                title: Some(title.to_owned()),
                msg: None,
            }
        } else {
            StatusPayload {
                state: ProgramState::Idle,
                id: None,
                kind: None,
                progress: None,
                title: Some(title.to_owned()),
                msg: None,
            }
        };
        if self.last_root.as_ref() == Some(&next) {
            return None;
        }
        let wire = encode_sequence(&next);
        self.last_root = Some(next);
        Some(wire)
    }

    pub fn sync_subagents(&mut self, entries: &[(String, ProgramState, String)]) -> Vec<String> {
        let mut seqs = Vec::new();
        let mut live = BTreeMap::new();
        for (raw_id, state, label) in entries {
            let Some(id) = sanitize_id(&format!("subagent/{raw_id}")) else {
                continue;
            };
            let payload = StatusPayload {
                state: *state,
                id: Some(id.clone()),
                kind: None,
                progress: None,
                title: Some(label.clone()),
                msg: None,
            };
            if self.children.get(&id) != Some(&payload) {
                seqs.push(encode_sequence(&payload));
            }
            live.insert(id, payload);
        }
        for old_id in self.children.keys() {
            if !live.contains_key(old_id) {
                seqs.push(encode_sequence(&StatusPayload {
                    state: ProgramState::Clear,
                    id: Some(old_id.clone()),
                    kind: None,
                    progress: None,
                    title: None,
                    msg: None,
                }));
            }
        }
        self.children = live;
        seqs
    }

    pub fn clear_all(&mut self) -> String {
        self.last_root = None;
        self.children.clear();
        self.was_working = false;
        self.latched_done = None;
        self.last_turn_errored = false;
        encode_sequence(&StatusPayload {
            state: ProgramState::Clear,
            id: None,
            kind: None,
            progress: None,
            title: None,
            msg: None,
        })
    }
}

pub fn clear_stdout() {
    write_raw("\x1b]7501;state=clear\x1b\\");
}

pub fn write_raw(seq: &str) {
    if seq.is_empty() {
        return;
    }
    let mut stdout = io::stdout();
    let _ = stdout.write_all(seq.as_bytes());
    let _ = stdout.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc7501_encodes_blocked_permission_and_enforces_limits() {
        let seq = encode_sequence(&StatusPayload {
            state: ProgramState::Blocked,
            id: None,
            kind: Some(BlockedKind::Permission),
            progress: Some(42),
            title: Some("twig".into()),
            msg: Some("Approve bash: cargo test".into()),
        });
        assert!(seq.starts_with("\x1b]7501;state=blocked:kind=permission:progress=42:app=twig:title="));
        assert!(seq.ends_with("\x1b\\"));
        assert!(seq.len() <= MAX_SEQ_BYTES);
        assert!(seq.contains("dHdpZw==")); // base64("twig")
    }

    #[test]
    fn osc7501_tracker_dedups_and_manages_subagent_hierarchy() {
        let mut tr = Osc7501Tracker::default();
        let w1 = tr.sync_root(true, None, "repo", "Running Bash");
        assert!(w1.as_deref().unwrap().contains("state=working"));
        assert!(tr.sync_root(true, None, "repo", "Running Bash").is_none());

        let d1 = tr.sync_root(false, None, "repo", "");
        assert!(d1.as_deref().unwrap().contains("state=done"));
        // Next frame must NOT immediately clobber `Done` back to `Idle` before user ack.
        assert!(tr.sync_root(false, None, "repo", "").is_none());
        tr.ack_idle();
        let i1 = tr.sync_root(false, None, "repo", "");
        assert!(i1.as_deref().unwrap().contains("state=idle"));
        assert_eq!(sanitize_id(".././sub/.."), Some("sub".into()));
        assert_eq!(sanitize_id("../.."), None);

        let s1 = tr.sync_subagents(&[("sub 1".into(), ProgramState::Working, "code".into())]);
        assert_eq!(s1.len(), 1);
        assert!(s1[0].contains("id=subagent/sub-1"));

        let s2 = tr.sync_subagents(&[]);
        assert_eq!(s2, vec!["\x1b]7501;state=clear:id=subagent/sub-1\x1b\\"]);
        assert_eq!(tr.clear_all(), "\x1b]7501;state=clear\x1b\\");
    }
}
