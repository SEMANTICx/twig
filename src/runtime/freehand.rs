//! FreeHand-inspired minimal harness primitives:
//! - Self-managed `$TWIG_TRANSCRIPT_PATH` (`transcript.json`) with BLAKE3 dirty detection,
//!   current-turn tail preservation, local image auto-base64 encoding, and HTTP 400/422
//!   automatic rollback (`transcript.last_good.json`).
//! - Per-turn `[harness]` token/cache/cost/elapsed status meter.
//! - Public-transcript next-prompt prediction (`suggestions.py` style, zero tool/reasoning leak).
//! - Pre-rewind worktree diff preview & cross-session active-lock safety (`session.rewind`).

use std::path::Path;

use serde_json::{json, Value};

use crate::llm::Llm;
use crate::record::Record;

use super::context::Context;
use super::git_ops::{
    concurrent_worktree_sessions, preview_worktree_snapshot, restore_worktree_snapshot,
};
use super::guard::Guard;
use super::session::is_synthetic_user_msg;
use super::tools::Tools;

const MAX_INLINE_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Debug, Clone)]
pub struct TranscriptEditReport {
    pub note: String,
    pub summary: String,
    pub before_items: usize,
    pub after_items: usize,
    pub before_tokens: usize,
    pub after_tokens: usize,
    pub images_encoded: usize,
}

fn encode_b64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_ALPHABET[(n & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

fn try_encode_local_image_uri(raw_url: &str, workdir: Option<&Path>) -> Option<String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let clean = trimmed.strip_prefix("file://").unwrap_or(trimmed);
    let candidate = Path::new(clean);
    let resolved = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        workdir?.join(candidate)
    };
    let meta = std::fs::metadata(&resolved).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_INLINE_IMAGE_BYTES {
        return None;
    }
    let bytes = std::fs::read(&resolved).ok()?;
    let mime = detect_image_mime(&bytes)?;
    Some(format!("data:{mime};base64,{}", encode_b64(&bytes)))
}

fn resolve_local_images_in_messages(messages: &mut [Value], workdir: Option<&Path>) -> usize {
    let mut encoded = 0usize;
    for msg in messages.iter_mut() {
        let Some(parts) = msg.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for part in parts.iter_mut() {
            let ptype = part.get("type").and_then(Value::as_str).unwrap_or("");
            let raw_candidate = match ptype {
                "image_url" => part["image_url"]["url"]
                    .as_str()
                    .or_else(|| part["image_url"].as_str())
                    .map(str::to_owned),
                "input_image" | "image" => part["image_url"]
                    .as_str()
                    .or_else(|| part["path"].as_str())
                    .or_else(|| part["url"].as_str())
                    .map(str::to_owned),
                _ => None,
            };
            if let Some(raw_path) = raw_candidate {
                if let Some(data_uri) = try_encode_local_image_uri(&raw_path, workdir) {
                    *part = json!({"type": "image_url", "image_url": {"url": data_uri}});
                    encoded += 1;
                }
            }
        }
    }
    encoded
}

fn approx_msg_tokens(messages: &[Value]) -> usize {
    messages
        .iter()
        .map(|m| {
            // Count data:image base64 payloads as ~850 vision tokens instead of raw base64 bytes.
            if let Some(parts) = m.get("content").and_then(Value::as_array) {
                parts
                    .iter()
                    .map(|p| {
                        if p["image_url"]["url"]
                            .as_str()
                            .is_some_and(|u| u.starts_with("data:image/"))
                        {
                            3_400
                        } else {
                            p.to_string().len()
                        }
                    })
                    .sum::<usize>()
            } else {
                m.to_string().len()
            }
        })
        .sum::<usize>()
        / 4
}

fn fmt_grouped_u64(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn sync_editable_transcript(
    artifacts_dir: Option<&Path>,
    messages: &[Value],
    mark_last_good: bool,
) {
    let Some(dir) = artifacts_dir else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    let Ok(body) = serde_json::to_string_pretty(&json!({"items": messages})) else {
        return;
    };
    let hash = blake3::hash(body.as_bytes()).to_hex().to_string();
    let _ = std::fs::write(dir.join("transcript.json"), &body);
    let _ = std::fs::write(
        dir.join(".transcript_meta.json"),
        json!({"blake3": hash, "saved_len": messages.len()}).to_string(),
    );
    if mark_last_good {
        let _ = std::fs::write(dir.join("transcript.last_good.json"), body);
    }
}

pub fn seed_transcript_from_record(rec_path: &Path, tr_dir: &Path) {
    let rows: Vec<Value> = std::fs::read_to_string(rec_path)
        .ok()
        .map(|s| s.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect())
        .unwrap_or_default();
    let snap = super::session::recover_session(&rows, None);
    sync_editable_transcript(Some(tr_dir), &snap.messages, true);
}

fn revert_broken_transcript_on_disk(
    dir: &Path,
    messages: &[Value],
    reason: &str,
) -> TranscriptEditReport {
    let tok = approx_msg_tokens(messages);
    if let Ok(good) = std::fs::read_to_string(dir.join("transcript.last_good.json")) {
        let hash = blake3::hash(good.as_bytes()).to_hex().to_string();
        let _ = std::fs::write(dir.join("transcript.json"), &good);
        let _ = std::fs::write(
            dir.join(".transcript_meta.json"),
            json!({"blake3": hash, "saved_len": messages.len()}).to_string(),
        );
    } else {
        sync_editable_transcript(Some(dir), messages, false);
    }
    let clean: String = reason.chars().take(240).collect();
    TranscriptEditReport {
        note: format!(
            "[harness] your edit to transcript.json failed validation ({clean}) and was reverted to the last valid transcript."
        ),
        summary: format!("transcript.json edit reverted ({clean})"),
        before_items: messages.len(),
        after_items: messages.len(),
        before_tokens: tok,
        after_tokens: tok,
        images_encoded: 0,
    }
}

pub fn reload_edited_transcript_with_workdir(
    artifacts_dir: Option<&Path>,
    workdir: Option<&Path>,
    messages: &mut Vec<Value>,
) -> Option<TranscriptEditReport> {
    let dir = artifacts_dir?;
    let raw = std::fs::read_to_string(dir.join("transcript.json")).ok()?;
    let meta: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join(".transcript_meta.json")).ok()?)
            .ok()?;
    if meta["blake3"].as_str() == Some(blake3::hash(raw.as_bytes()).to_hex().as_str()) {
        return None;
    }
    let saved_len = meta["saved_len"].as_u64().unwrap_or(0) as usize;
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => {
            return Some(revert_broken_transcript_on_disk(
                dir,
                messages,
                &format!("JSON syntax error: {e}"),
            ));
        }
    };
    let Some(arr) = parsed
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| parsed.as_array())
    else {
        return Some(revert_broken_transcript_on_disk(
            dir,
            messages,
            "expected top-level `{\"items\": [...]}` array",
        ));
    };
    if arr.is_empty()
        || !arr
            .iter()
            .all(|m| matches!(m["role"].as_str(), Some("user" | "assistant" | "tool" | "system")))
    {
        return Some(revert_broken_transcript_on_disk(
            dir,
            messages,
            "items must be non-empty with role in user|assistant|tool|system",
        ));
    }
    let before_items = messages.len();
    let edited_len = arr.len();
    let before_tokens = approx_msg_tokens(messages);
    let mut next = arr.clone();
    let images_encoded = resolve_local_images_in_messages(&mut next, workdir);
    if saved_len < messages.len() {
        next.extend_from_slice(&messages[saved_len..]);
    }
    let after_tokens = approx_msg_tokens(&next);
    *messages = next;
    sync_editable_transcript(Some(dir), messages, false);
    let delta_pct = if before_tokens > 0 {
        ((after_tokens as isize - before_tokens as isize) * 100) / before_tokens as isize
    } else {
        0
    };
    let img_note = if images_encoded > 0 {
        format!(", {images_encoded} local image(s) attached")
    } else {
        String::new()
    };
    let summary = format!(
        "Context edited by model: ~{} -> ~{} tok ({:+}%{img_note})",
        fmt_grouped_u64(before_tokens as u64),
        fmt_grouped_u64(after_tokens as u64),
        delta_pct
    );
    let note = format!(
        "[harness] loaded your edited transcript.json ({before_items} -> {edited_len} items | ~{} -> ~{} tok{img_note}).",
        fmt_grouped_u64(before_tokens as u64),
        fmt_grouped_u64(after_tokens as u64),
    );
    Some(TranscriptEditReport {
        note,
        summary,
        before_items,
        after_items: messages.len(),
        before_tokens,
        after_tokens,
        images_encoded,
    })
}

pub fn reload_edited_transcript_if_dirty(
    artifacts_dir: Option<&Path>,
    messages: &mut Vec<Value>,
) -> Option<String> {
    reload_edited_transcript_with_workdir(artifacts_dir, None, messages).map(|r| r.note)
}

pub fn rollback_to_last_good_transcript(
    artifacts_dir: Option<&Path>,
    messages: &mut Vec<Value>,
    api_err: &str,
) -> Option<String> {
    let dir = artifacts_dir?;
    let parsed: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("transcript.last_good.json")).ok()?)
            .ok()?;
    let arr = parsed.get("items").and_then(Value::as_array)?.clone();
    if arr.is_empty() {
        return None;
    }
    *messages = arr;
    let snippet: String = api_err.chars().take(600).collect();
    let note = format!(
        "[harness] edited transcript.json was rejected by API and rolled back to transcript.last_good.json: {snippet}"
    );
    messages.push(json!({"role": "user", "synthetic": true, "content": note}));
    sync_editable_transcript(Some(dir), messages, true);
    Some(note)
}

pub fn format_freehand_status_line(
    record_path: &Path,
    model: &str,
    latest: &crate::llm::Usage,
) -> String {
    let (mut turns, mut tot_in, mut tot_cac, mut tot_out) = (0u64, 0u64, 0u64, 0u64);
    let mut tot_usd = 0.0f64;
    let (mut t0_ms, mut t_last_ms): (Option<u64>, Option<u64>) = (None, None);
    if let Ok(raw) = std::fs::read_to_string(record_path) {
        for line in raw.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if let Some(ts) = v["ts"].as_u64().filter(|&t| t > 0) {
                if t0_ms.is_none() {
                    t0_ms = Some(ts);
                }
                t_last_ms = Some(ts);
            }
            if v["kind"].as_str() == Some("model.reply") {
                turns += 1;
                let u = crate::llm::Usage::parse(&v["usage"]);
                tot_in += u.input_tokens.unwrap_or(0);
                tot_cac += u.cached_input_tokens.unwrap_or(0);
                tot_out += u.output_tokens.unwrap_or(0);
                tot_usd +=
                    crate::llm::estimate_call_usd(v["model"].as_str().unwrap_or(model), &u);
            }
        }
    }
    let ctx_now = latest
        .input_tokens
        .unwrap_or(0)
        .saturating_add(latest.output_tokens.unwrap_or(0));
    let elapsed_min = match (t0_ms, t_last_ms) {
        (Some(a), Some(b)) if b >= a => (b - a) as f64 / 60_000.0,
        _ => 0.0,
    };
    format!(
        "[harness] turn {} | context {} / 200,000 tokens | total in {} (cached {}) out {} | ${tot_usd:.2} | {elapsed_min:.1} min elapsed",
        turns.max(1),
        fmt_grouped_u64(ctx_now),
        fmt_grouped_u64(tot_in),
        fmt_grouped_u64(tot_cac),
        fmt_grouped_u64(tot_out),
    )
}

/// FreeHand `suggestions.py`-style next-prompt predictor:
/// Feeds ONLY the last 8 public `user`/`assistant` plain-text entries (`<= 10,000` chars;
/// zero tool outputs, reasoning, or images) with atomic crash-safe state persistence.
pub fn predict_next_prompt(
    messages: &[Value],
    artifacts_dir: Option<&Path>,
    llm: &dyn Llm,
) -> Value {
    let mut public_turns: Vec<String> = Vec::new();
    for m in messages.iter().rev() {
        let role = m["role"].as_str().unwrap_or("");
        if role == "user" && is_synthetic_user_msg(m) {
            continue;
        }
        if !matches!(role, "user" | "assistant") {
            continue;
        }
        let text = if let Some(s) = m["content"].as_str() {
            s.trim().to_owned()
        } else if let Some(arr) = m["content"].as_array() {
            arr.iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
                .trim()
                .to_owned()
        } else {
            String::new()
        };
        if text.is_empty() {
            continue;
        }
        let clipped: String = text.chars().take(1_600).collect();
        public_turns.push(format!("{role}: {clipped}"));
        if public_turns.len() >= 8 {
            break;
        }
    }
    if public_turns.len() < 2 {
        return json!({"suggestion": ""});
    }
    public_turns.reverse();
    let mut joined = public_turns.join("\n\n");
    if joined.len() > 10_000 {
        let mut start = joined.len() - 10_000;
        while start < joined.len() && !joined.is_char_boundary(start) {
            start += 1;
        }
        joined = joined[start..].to_owned();
    }

    let state_file = artifacts_dir.map(|d| d.join(".suggest_state.json"));
    if let Some(ref sf) = state_file {
        if let Ok(raw) = std::fs::read_to_string(sf) {
            if let Ok(st) = serde_json::from_str::<Value>(&raw) {
                if st["msg_len"].as_u64() == Some(messages.len() as u64) {
                    if st["status"].as_str() == Some("done") {
                        return json!({
                            "suggestion": st["suggestion"].as_str().unwrap_or(""),
                            "cached": true
                        });
                    }
                    if st["status"].as_str() == Some("pending") {
                        let _ = std::fs::write(
                            sf,
                            json!({"msg_len": messages.len(), "status": "cancelled", "suggestion": ""})
                                .to_string(),
                        );
                        return json!({"suggestion": "", "cancelled_stale": true});
                    }
                }
            }
        }
        if let Some(parent) = sf.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(
            sf,
            json!({"msg_len": messages.len(), "status": "pending", "suggestion": ""}).to_string(),
        );
    }

    let model = llm.roles().get("scout").to_owned();
    if model.trim().starts_with("cli:") {
        if let Some(ref sf) = state_file {
            let _ = std::fs::write(
                sf,
                json!({"msg_len": messages.len(), "status": "done", "suggestion": ""}).to_string(),
            );
        }
        return json!({"suggestion": ""});
    }

    let prompt = "Predict the single most useful next prompt the human developer might send next (2 to 12 words, max 120 chars, plain imperative text, no quotes, no markdown fences, no trailing period unless natural). Output ONLY the prompt text, or NONE if unclear.";
    let suggestion = match llm.complete(
        &model,
        prompt,
        &[json!({"role": "user", "content": joined})],
        None,
    ) {
        Ok(reply) => {
            let s = reply
                .text
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches(|c| c == '"' || c == '\'' || c == '`')
                .trim();
            let wc = s.split_whitespace().count();
            if s.eq_ignore_ascii_case("none") || s.len() < 4 || s.len() > 160 || !(2..=15).contains(&wc) {
                String::new()
            } else {
                s.to_owned()
            }
        }
        Err(_) => String::new(),
    };

    if let Some(ref sf) = state_file {
        let _ = std::fs::write(
            sf,
            json!({"msg_len": messages.len(), "status": "done", "suggestion": suggestion})
                .to_string(),
        );
    }
    json!({"suggestion": suggestion, "cached": false})
}

pub(super) struct RewindState<'a> {
    pub worktree: &'a Path,
    pub runs_dir: &'a Path,
    pub sid: &'a str,
    pub messages: &'a mut Vec<Value>,
    pub snapshots: &'a mut Vec<String>,
    pub pending: &'a mut Vec<Value>,
    pub deferred_calls: &'a mut Vec<(crate::llm::ToolCall, super::policy::Tier)>,
    pub guard: &'a mut Guard,
    pub todos: &'a mut Vec<Value>,
    pub had_checkpoint: &'a mut bool,
    pub record: &'a mut Record,
    pub context: &'a Context,
    pub tools: &'a Tools,
}

pub(super) fn handle_session_rewind(
    st: RewindState<'_>,
    params: &Value,
) -> Result<Value, String> {
    let requested = params.get("turns").and_then(Value::as_u64).unwrap_or(1) as usize;
    let restore_code = params
        .get("restore_code")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let preview = params
        .get("preview")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let force = params
        .get("force")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let n = requested.max(1);
    let user_indices: Vec<usize> = st
        .messages
        .iter()
        .enumerate()
        .filter_map(|(i, m)| (m["role"] == "user" && !is_synthetic_user_msg(m)).then_some(i))
        .collect();
    if user_indices.is_empty() {
        return Err("no user turns to rewind".into());
    }
    let cut_pos = user_indices.len().saturating_sub(n);
    let keep_len = user_indices[cut_pos];
    let rewound_turns = user_indices.len() - cut_pos;
    let target_tree = st.snapshots.get(cut_pos).cloned().filter(|s| !s.is_empty());

    if preview {
        let snap_preview = if let Some(ref oid) = target_tree {
            preview_worktree_snapshot(st.worktree, oid, st.runs_dir, st.sid)?
        } else {
            json!({
                "has_snapshot": false,
                "modified_files": [],
                "untracked_to_remove": [],
                "diff": "",
                "concurrent_sessions": concurrent_worktree_sessions(st.worktree, st.runs_dir, st.sid),
            })
        };
        return Ok(json!({
            "preview": true,
            "rewound_turns": rewound_turns,
            "keep_messages": keep_len,
            "snapshot": snap_preview,
        }));
    }

    let mut code_restored: Option<String> = None;
    if restore_code {
        let concurrent = concurrent_worktree_sessions(st.worktree, st.runs_dir, st.sid);
        if !concurrent.is_empty() && !force {
            return Err(format!(
                "refused: another active session ({}) is currently running in this worktree; stop it first or confirm force restore",
                concurrent.join(", ")
            ));
        }
        if let Some(tree_oid) = target_tree {
            code_restored = Some(restore_worktree_snapshot(st.worktree, &tree_oid)?);
        } else {
            code_restored = Some("no git snapshot available for that turn".into());
        }
    }
    if cut_pos < st.snapshots.len() {
        st.snapshots.truncate(cut_pos);
    }
    st.messages.truncate(keep_len);
    st.pending.clear();
    st.deferred_calls.clear();
    st.guard.reset_transient();
    if st.messages.is_empty() {
        st.todos.clear();
    }
    *st.had_checkpoint = true;
    st.record
        .append(
            "session.rewound",
            json!({"turns": rewound_turns, "restore_code": restore_code}),
        )
        .map_err(|e| e.to_string())?;
    st.record
        .append("messages.checkpoint", json!({"messages": st.messages}))
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "rewound_turns": rewound_turns,
        "code_restored": code_restored,
        "messages": st.messages,
        "todos": st.todos,
        "context_bytes": st.context.used_bytes(st.messages),
        "context_max": st.context.max_bytes(),
        "running_tasks": st.tools.running_tasks_count(),
        "env_summary": st.tools.env_summary(),
    }))
}

/// Capability-tier classifier (`arXiv:2612.02442` Section 5.2 DiD reversal):
/// Frontier models win in minimal single-`bash` mode (+5.1pp score, -49% cost), while mid/small
/// models benefit from structured surgical tools (+5.1 to +6.7pp).
pub fn is_frontier_minimal_eligible(model: &str) -> bool {
    let low = model.trim().to_ascii_lowercase();
    if low.is_empty() || low.starts_with("cli:") {
        return false;
    }
    for sub_tier in ["sol", "mini", "nano", "flash", "lite", "haiku", "sonnet"] {
        if low.contains(sub_tier) {
            return false;
        }
    }
    low.contains("opus")
        || low.contains("gpt-6")
        || low.contains("gpt-5.4")
        || low.contains("gemini-4")
        || low.contains("gemini-3.1-pro")
        || low.contains("gemini-2.5-pro")
        || low.starts_with("o3")
        || low.contains("/o3")
        || low.contains("deepseek-r1")
        || low.contains("deepseek-v4")
}

/// Pure ~200-word descriptive FreeHand system prompt (`arXiv:2612.02442` Section 3 A1-A3),
/// omitting prescriptive tool/workflow rules while preserving trusted repo `AGENTS.md`.
pub fn build_pure_freehand_system_prompt(
    worktree: &Path,
    model: &str,
    artifacts_dir: Option<&Path>,
    mcp_names: Option<&str>,
) -> String {
    let tr_path = artifacts_dir
        .map(|d| d.join("transcript.json").display().to_string())
        .unwrap_or_else(|| "$TWIG_TRANSCRIPT_PATH".into());
    let mut prompt = format!(
        "You are a coding agent. You run inside a minimal framework: one loop that sends this conversation to you, executes the tools you call, and appends their results. Nothing else is decided for you. How you approach the task, how you use your context, and how you verify your work are all yours to manage. Complete the task as accurately and efficiently as possible.\n\n\
         Tool: `bash(command, timeout_secs?, description?)` (working directory `{}`; `timeout_secs` supports `1..=86400`).\n\n\
         Your editable context is stored in `{tr_path}` (`{{\"items\": [...]}}`), written after every turn. You can edit it via bash to remove, shorten, or reorganize stale outputs; if the file changes, your edited version is sent next (automatically reverting if malformed). To inspect an image, add `{{\"type\": \"image_url\", \"image_url\": {{\"url\": \"path/to/image.png\"}}}}` to `{tr_path}`.\n\n\
         After each turn the framework appends one `[harness]` line with turn count, context tokens, cumulative tokens/cost, and elapsed time. When finished, reply without calling a tool.",
        worktree.display()
    );
    if let Some(names) = mcp_names.filter(|s| !s.trim().is_empty()) {
        prompt.push_str(&format!(
            "\n\nConfigured MCP servers ({names}) are reachable from bash via `twig mcp tools <server> [tool]` and `twig mcp call <server> <tool> '<json>'`."
        ));
    }
    super::session::append_repo_instructions(worktree, model, &mut prompt);
    prompt
}

pub fn is_image_rejection_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    (low.contains("http 400") || low.contains("http 422") || low.contains("invalid_request"))
        && (low.contains("image")
            || low.contains("vision")
            || low.contains("multimodal")
            || low.contains("media_type"))
}

pub fn strip_images_from_messages(messages: &mut [Value]) -> usize {
    let mut stripped = 0usize;
    for m in messages.iter_mut() {
        let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for p in parts.iter_mut() {
            if matches!(p["type"].as_str(), Some("image_url" | "input_image" | "image")) {
                *p = json!({"type": "text", "text": "[image omitted: rejected by model]"});
                stripped += 1;
            }
        }
    }
    stripped
}

pub fn handle_context_transcript_rpc(
    artifacts_dir: Option<&Path>,
    runs_dir: &Path,
    sid: &str,
    messages: &mut Vec<Value>,
    record: &mut Record,
    params: &Value,
) -> Result<Value, String> {
    let fallback_dir = runs_dir.join("artifacts").join(sid);
    let dir = artifacts_dir.unwrap_or(&fallback_dir);
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("transcript.json");
    let action = params.get("action").and_then(Value::as_str).unwrap_or("get");
    match action {
        "get" => {
            sync_editable_transcript(Some(dir), messages, true);
            let raw = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                serde_json::to_string_pretty(&json!({"items": messages})).unwrap_or_default()
            });
            Ok(json!({
                "path": path.display().to_string(),
                "json": raw,
                "items": messages.len(),
                "approx_tokens": approx_msg_tokens(messages),
            }))
        }
        "set" => {
            let raw = if params["from_disk"].as_bool() == Some(true) {
                std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?
            } else {
                params["json"]
                    .as_str()
                    .ok_or("json string or from_disk=true required")?
                    .to_owned()
            };
            let parsed: Value =
                serde_json::from_str(&raw).map_err(|e| format!("invalid transcript JSON: {e}"))?;
            let arr = parsed
                .get("items")
                .and_then(Value::as_array)
                .or_else(|| parsed.as_array())
                .ok_or("transcript JSON must contain an `items` array")?;
            if !arr.iter().all(|m| {
                matches!(m["role"].as_str(), Some("user" | "assistant" | "tool" | "system"))
            }) {
                return Err("every message item must have role in user|assistant|tool|system".into());
            }
            let before_tok = approx_msg_tokens(messages);
            *messages = arr.clone();
            let after_tok = approx_msg_tokens(messages);
            sync_editable_transcript(Some(dir), messages, true);
            record
                .append("messages.checkpoint", json!({"messages": messages}))
                .map_err(|e| e.to_string())?;
            Ok(json!({
                "ok": true,
                "path": path.display().to_string(),
                "items": messages.len(),
                "before_tokens": before_tok,
                "approx_tokens": after_tok,
            }))
        }
        other => Err(format!("unknown context.transcript action {other:?}")),
    }
}

fn user_command_dirs(worktree: &Path) -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
        dirs.push(home.join(".twig").join("commands"));
        dirs.push(home.join(".config").join("twig").join("commands"));
    }
    dirs.push(worktree.join(".twig").join("commands"));
    dirs
}

fn parse_cmd_markdown(raw: &str) -> (String, String) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if let Some(rest) = trimmed.strip_prefix("---\n") {
        if let Some((fm, body)) = rest.split_once("\n---\n") {
            let mut desc = String::new();
            for line in fm.lines() {
                if let Some(d) = line.trim().strip_prefix("description:") {
                    desc = d.trim().trim_matches('"').trim_matches('\'').to_owned();
                }
            }
            return (desc, body.trim().to_owned());
        }
    }
    let first = trimmed
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Custom command")
        .trim_start_matches('#')
        .trim();
    let desc: String = first.chars().take(72).collect();
    (desc, trimmed.trim().to_owned())
}

pub fn discover_user_commands(worktree: &Path) -> Vec<Value> {
    let mut map = std::collections::BTreeMap::<String, (String, std::path::PathBuf)>::new();
    for dir in user_command_dirs(worktree) {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()) != Some("md") || !p.is_file() {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = stem.trim().to_ascii_lowercase();
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                continue;
            }
            if let Ok(raw) = std::fs::read_to_string(&p) {
                let (desc, _) = parse_cmd_markdown(&raw);
                map.insert(name, (desc, p));
            }
        }
    }
    map.into_iter()
        .map(|(name, (desc, path))| {
            json!({
                "k": format!("/{name}"),
                "name": name,
                "d": if desc.is_empty() { "Custom Markdown command".into() } else { desc },
                "path": path.display().to_string(),
            })
        })
        .collect()
}

pub fn expand_user_command(worktree: &Path, raw_input: &str) -> Result<Option<String>, String> {
    let trimmed = raw_input.trim();
    if !trimmed.starts_with('/') || trimmed.starts_with("//") {
        return Ok(None);
    }
    let (cmd_tok, arg_str) = match trimmed[1..].split_once(char::is_whitespace) {
        Some((c, a)) => (c.to_ascii_lowercase(), a.trim()),
        None => (trimmed[1..].to_ascii_lowercase(), ""),
    };
    if cmd_tok.is_empty() {
        return Ok(None);
    }
    let mut target_path: Option<std::path::PathBuf> = None;
    for dir in user_command_dirs(worktree) {
        let candidate = dir.join(format!("{cmd_tok}.md"));
        if candidate.is_file() {
            target_path = Some(candidate);
        }
    }
    let Some(cmd_file) = target_path else {
        return Ok(None);
    };
    let raw = std::fs::read_to_string(&cmd_file).map_err(|e| format!("read command {cmd_tok}: {e}"))?;
    let (_, mut body) = parse_cmd_markdown(&raw);
    let pos_args: Vec<&str> = arg_str.split_whitespace().collect();
    for i in (1..=9).rev() {
        let rep = pos_args.get(i - 1).copied().unwrap_or("");
        body = body.replace(&format!("${i}"), rep);
    }
    if body.contains("$ARGUMENTS") {
        body = body.replace("$ARGUMENTS", arg_str);
    } else if !arg_str.is_empty() {
        body.push_str("\n\n");
        body.push_str(arg_str);
    }
    // Expand inline !`shell command` snippets when permitted by Policy
    let mut expanded = String::with_capacity(body.len());
    let mut rest = body.as_str();
    while let Some(pos) = rest.find("!`") {
        expanded.push_str(&rest[..pos]);
        let after = &rest[pos + 2..];
        if let Some(end) = after.find('`') {
            let sh_cmd = after[..end].trim();
            if !sh_cmd.is_empty()
                && super::policy::Policy::new().classify(sh_cmd) != super::policy::Tier::Deny
            {
                let mut c = crate::exec::shell_command(sh_cmd);
                c.current_dir(worktree);
                if let Ok(cap) =
                    crate::exec::run_process(&mut c, &[], std::time::Duration::from_secs(10), 16_384)
                {
                    expanded.push_str(String::from_utf8_lossy(&cap.stdout).trim());
                }
            } else {
                expanded.push_str("[blocked inline command]");
            }
            rest = &after[end + 1..];
        } else {
            expanded.push_str(&rest[pos..]);
            rest = "";
            break;
        }
    }
    expanded.push_str(rest);
    // Expand @rel/file tokens confined to worktree
    if let Ok(canon_wt) = worktree.canonicalize() {
        let mut final_txt = String::with_capacity(expanded.len());
        for line in expanded.lines() {
            final_txt.push_str(line);
            final_txt.push('\n');
            for word in line.split_whitespace() {
                if let Some(rel) = word.strip_prefix('@') {
                    let clean = rel.trim_matches(|c: char| ",.;:()[]\"'".contains(c));
                    if !clean.is_empty() && !super::policy::is_sensitive_secret_path(clean) {
                        if let Ok(cf) = canon_wt.join(clean).canonicalize() {
                            if cf.starts_with(&canon_wt)
                                && cf.is_file()
                                && !super::policy::is_sensitive_secret_path(&cf.to_string_lossy())
                            {
                                if let Ok(fc) = std::fs::read_to_string(&cf) {
                                    let clip: String = fc.chars().take(12_000).collect();
                                    final_txt.push_str(&format!(
                                        "\n<file path=\"{clean}\">\n{clip}\n</file>\n"
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        return Ok(Some(final_txt.trim().to_owned()));
    }
    Ok(Some(expanded))
}

pub fn parse_delimited_table(raw: &str, sep: char, max_rows: usize, max_cols: usize) -> Value {
    let clean = raw.trim_start_matches('\u{feff}');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_quotes = false;
    let mut chars = clean.chars().peekable();
    let mut total_rows = 0usize;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    let _ = chars.next();
                    cur_cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur_cell.push(ch);
            }
        } else if ch == '"' && cur_cell.is_empty() {
            in_quotes = true;
        } else if ch == sep {
            if cur_row.len() < max_cols {
                cur_row.push(std::mem::take(&mut cur_cell));
            } else {
                cur_cell.clear();
            }
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            if !cur_cell.is_empty() || !cur_row.is_empty() {
                if cur_row.len() < max_cols {
                    cur_row.push(std::mem::take(&mut cur_cell));
                } else {
                    cur_cell.clear();
                }
                total_rows += 1;
                if rows.len() <= max_rows {
                    rows.push(std::mem::take(&mut cur_row));
                } else {
                    cur_row.clear();
                }
            }
        } else {
            cur_cell.push(ch);
        }
    }
    if !cur_cell.is_empty() || !cur_row.is_empty() {
        if cur_row.len() < max_cols {
            cur_row.push(cur_cell);
        }
        total_rows += 1;
        if rows.len() <= max_rows {
            rows.push(cur_row);
        }
    }
    let headers = if !rows.is_empty() { rows.remove(0) } else { Vec::new() };
    let truncated = total_rows.saturating_sub(1) > rows.len();
    json!({
        "headers": headers,
        "rows": rows,
        "total_rows": total_rows.saturating_sub(1),
        "truncated": truncated,
    })
}
