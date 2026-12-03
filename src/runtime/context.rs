//! Lossless recovery artifacts plus model-authored context summaries.
//!
//! Constraints and artifact references are encapsulated behind `Context` so
//! callers cannot mutate them inconsistently or drop constraints on compaction.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::llm::Llm;

#[derive(Debug, Clone)]
pub struct Context {
    max_bytes: usize,
    artifact_dir: PathBuf,
    /// Explicit user constraints are never paraphrased or discarded.
    constraints: Vec<String>,
    artifact_refs: Vec<String>,
    /// Online EMA of `bytes / input_tokens` learned from real provider usage (default `4.0`).
    bytes_per_token: Arc<AtomicU64>,
    microcompact_recent_tools: usize,
    microcompact_min_bytes: usize,
    microcompact_target_pct: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Compaction {
    pub before_bytes: usize,
    pub after_bytes: usize,
    pub removed_messages: usize,
    pub artifact: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollapseOutcome {
    pub tag: String,
    pub artifact: Option<PathBuf>,
    pub collapsed_messages: usize,
    pub before_bytes: usize,
    pub after_bytes: usize,
}

fn sanitize_fold_tag(raw: Option<&str>, summary: &str) -> String {
    let cleaned: String = raw
        .unwrap_or("")
        .trim()
        .trim_start_matches("fold-")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(32)
        .collect::<String>()
        .trim_matches('-')
        .to_owned();
    if cleaned.len() >= 2 {
        cleaned
    } else {
        let h = blake3::hash(summary.as_bytes()).to_hex();
        h[..8].to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnitKind {
    Pinned,
    HumanUser,
    Collapsible,
}

fn partition_units(messages: &[Value]) -> Vec<(usize, usize, UnitKind)> {
    let mut units = Vec::new();
    let mut i = 0usize;
    while i < messages.len() {
        let role = messages[i]["role"].as_str().unwrap_or("");
        if role == "assistant"
            && messages[i]
                .get("tool_calls")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
        {
            let mut j = i + 1;
            while j < messages.len() && messages[j]["role"] == "tool" {
                j += 1;
            }
            units.push((i, j, UnitKind::Collapsible));
            i = j;
            continue;
        }
        let kind = match role {
            "system" => {
                let transient = messages[i]["content"]
                    .as_str()
                    .is_some_and(|s| s.trim_start().starts_with("<system-reminder>"));
                if transient {
                    UnitKind::Collapsible
                } else {
                    UnitKind::Pinned
                }
            }
            "user" if messages[i]["synthetic"] != json!(true) => UnitKind::HumanUser,
            _ => UnitKind::Collapsible,
        };
        units.push((i, i + 1, kind));
        i += 1;
    }
    units
}

fn describe_unit_preview(slice: &[Value]) -> String {
    let first = &slice[0];
    let role = first["role"].as_str().unwrap_or("msg");
    if let Some(calls) = first.get("tool_calls").and_then(Value::as_array) {
        let names: Vec<String> = calls
            .iter()
            .filter_map(|c| {
                let n = c["function"]["name"].as_str()?;
                let args = c["function"]["arguments"].as_str().unwrap_or("");
                let parsed: Value = serde_json::from_str(args).unwrap_or(Value::Null);
                let hint = parsed
                    .get("path")
                    .or_else(|| parsed.get("pattern"))
                    .or_else(|| parsed.get("command"))
                    .or_else(|| parsed.get("query"))
                    .and_then(Value::as_str)
                    .map(|s| format!("({})", truncate_utf8(s, 36)))
                    .unwrap_or_default();
                Some(format!("{n}{hint}"))
            })
            .take(4)
            .collect();
        if !names.is_empty() {
            return format!("{role} -> {}", names.join(", "));
        }
    }
    let body = first["content"]
        .as_str()
        .unwrap_or("")
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    format!("{role}: {}", truncate_utf8(body, 72))
}

/// Inspect completed collapsible assistant/tool spans in the active context (`1..=K`)
/// so the model can choose exact `start_turn` / `end_turn` bounds for `memory(action="collapse")`.
pub fn list_collapsible_spans(messages: &[Value]) -> String {
    let units = partition_units(messages);
    if units.len() < 2 {
        return "0 collapsible spans available yet (still on initial turn).".into();
    }
    let eligible = &units[..units.len() - 1];
    let mut lines = Vec::new();
    let mut idx = 0usize;
    let mut total_bytes = 0usize;
    for &(start, end, kind) in eligible {
        match kind {
            UnitKind::Collapsible => {
                idx += 1;
                let span_bytes = bytes(&messages[start..end]);
                total_bytes += span_bytes;
                let prev = describe_unit_preview(&messages[start..end]);
                lines.push(format!(
                    "#{idx} [msgs {start}..{end}, {span_bytes}B] {prev}"
                ));
            }
            UnitKind::HumanUser => {
                if !lines.is_empty() {
                    let preview = truncate_utf8(
                        messages[start]["content"].as_str().unwrap_or("").trim(),
                        56,
                    );
                    lines.push(format!("--- [human prompt boundary: {preview:?}] ---"));
                }
            }
            UnitKind::Pinned => {}
        }
    }
    if idx == 0 {
        return "0 collapsible spans available yet.".into();
    }
    format!(
        "[Collapsible Context Spans: {idx} turns, {total_bytes}B total]\n{}\nUse memory(action=\"collapse\", start_turn=A, end_turn=B, tag=\"...\", summary=\"...\") to fold any contiguous range without crossing a human prompt boundary.",
        lines.join("\n")
    )
}

#[derive(Debug, Clone, Copy)]
pub struct CollapseRequest<'a> {
    pub tag: Option<&'a str>,
    pub summary: &'a str,
    pub max_turns: Option<usize>,
    pub start_turn: Option<usize>,
    pub end_turn: Option<usize>,
}

/// Model-driven context folding (NVIDIA NOOA / AgeMem style):
/// Replaces completed intermediate assistant/tool turns (either the current phase or an
/// explicit contiguous `start_turn..=end_turn` range from `memory(action="spans")`) with a
/// concise model-authored summary while preserving unchanged prefix messages (for KV-cache
/// reuse), all human user prompts, pinned system constraints, and tool-call/result pairing.
/// Raw folded messages are archived losslessly to `<artifact_dir>/fold-<tag>.json`.
pub fn collapse_model_span(
    messages: &mut Vec<Value>,
    artifact_dir: Option<&Path>,
    req: CollapseRequest<'_>,
) -> Result<CollapseOutcome, String> {
    let clean_summary = req.summary.trim();
    if clean_summary.chars().count() < 8 {
        return Err("summary must contain at least 8 characters".into());
    }
    validate_tool_pairs(messages)?;
    if messages.len() < 3 {
        return Err("no completed intermediate turns available to collapse yet".into());
    }

    let units = partition_units(messages);
    if units.len() < 2 {
        return Err("no completed intermediate turns available to collapse yet".into());
    }
    // Keep the active tail unit (current turn containing the `collapse` call) intact.
    let eligible = &units[..units.len() - 1];

    let (u_start, u_end) = if req.start_turn.is_some() || req.end_turn.is_some() {
        let collapsible: Vec<usize> = eligible
            .iter()
            .enumerate()
            .filter_map(|(ui, u)| (u.2 == UnitKind::Collapsible).then_some(ui))
            .collect();
        if collapsible.is_empty() {
            return Err("no completed intermediate turns available to collapse yet".into());
        }
        let s1 = req.start_turn.unwrap_or(1);
        let e1 = req.end_turn.unwrap_or(s1);
        if s1 == 0 || e1 < s1 || e1 > collapsible.len() {
            return Err(format!(
                "invalid span range {s1}..={e1} (valid collapsible turns: 1..={}; call memory(action=\"spans\") first)",
                collapsible.len()
            ));
        }
        let us = collapsible[s1 - 1];
        let ue_inc = collapsible[e1 - 1];
        if (us..=ue_inc).any(|ui| eligible[ui].2 != UnitKind::Collapsible) {
            return Err(
                "requested span crosses a human prompt or pinned constraint; fold each contiguous segment separately"
                    .into(),
            );
        }
        (us, ue_inc + 1)
    } else {
        let last_human_u = eligible
            .iter()
            .rposition(|(_, _, k)| *k == UnitKind::HumanUser);

        // Prefer folding intermediate work AFTER the latest human prompt (100% prefix cache reuse);
        // if none exist yet, fall back to the latest contiguous collapsible run before it.
        let run_range: Option<(usize, usize)> = if let Some(hu) = last_human_u {
            let mut s = hu + 1;
            while s < eligible.len() && eligible[s].2 != UnitKind::Collapsible {
                s += 1;
            }
            if s < eligible.len() {
                let mut e = s;
                while e < eligible.len() && eligible[e].2 == UnitKind::Collapsible {
                    e += 1;
                }
                Some((s, e))
            } else {
                let mut end_u = hu;
                while end_u > 0 && eligible[end_u - 1].2 != UnitKind::Collapsible {
                    end_u -= 1;
                }
                let mut start_u = end_u;
                while start_u > 0 && eligible[start_u - 1].2 == UnitKind::Collapsible {
                    start_u -= 1;
                }
                (start_u < end_u).then_some((start_u, end_u))
            }
        } else {
            let first_c = eligible
                .iter()
                .position(|(_, _, k)| *k == UnitKind::Collapsible);
            first_c.map(|s| {
                let mut e = s;
                while e < eligible.len() && eligible[e].2 == UnitKind::Collapsible {
                    e += 1;
                }
                (s, e)
            })
        };

        let Some((us, mut ue)) = run_range else {
            return Err("no completed intermediate turns available to collapse yet".into());
        };
        if let Some(limit) = req.max_turns.filter(|&n| n >= 1) {
            ue = ue.min(us + limit);
        }
        (us, ue)
    };
    let msg_start = eligible[u_start].0;
    let msg_end = eligible[u_end - 1].1;
    let collapsed_slice = &messages[msg_start..msg_end];
    let collapsed_messages = collapsed_slice.len();
    let before_bytes = bytes(messages);
    let span_bytes = bytes(collapsed_slice);

    let mut tag = sanitize_fold_tag(req.tag, clean_summary);
    let mut saved_artifact = None;
    if let Some(dir) = artifact_dir {
        if std::fs::create_dir_all(dir).is_ok() {
            if dir.join(format!("fold-{tag}.json")).exists() {
                let suffix = &blake3::hash(format!("{tag}:{before_bytes}:{clean_summary}").as_bytes()).to_hex()[..4];
                tag = format!("{tag}-{suffix}");
            }
            let fname = format!("fold-{tag}.json");
            let path = dir.join(&fname);
            let archive = json!({
                "version": 1,
                "tag": tag,
                "summary": clean_summary,
                "collapsed_messages": collapsed_messages,
                "messages": strip_data_images(collapsed_slice),
            });
            if let Ok(raw) = serde_json::to_vec_pretty(&archive) {
                if std::fs::write(&path, raw).is_ok() {
                    saved_artifact = Some(path);
                }
            }
        }
    }

    let recall_hint = if saved_artifact.is_some() {
        format!(
            " | recall verbatim via memory(action=\"expand\", tag={tag:?}) or read(path=\"artifact:fold-{tag}.json\")"
        )
    } else {
        String::new()
    };
    let capped_summary = truncate_utf8(clean_summary, 4_000);
    let marker = json!({
        "role": "user",
        "synthetic": true,
        "content": format!(
            "[Collapsed Context `fold-{tag}` ({collapsed_messages} messages, {span_bytes}B -> summary{recall_hint})]\n{capped_summary}"
        )
    });

    let mut candidate = Vec::with_capacity(messages.len() - collapsed_messages + 1);
    candidate.extend_from_slice(&messages[..msg_start]);
    candidate.push(marker);
    candidate.extend_from_slice(&messages[msg_end..]);
    validate_tool_pairs(&candidate)?;
    let after_bytes = bytes(&candidate);
    *messages = candidate;
    Ok(CollapseOutcome {
        tag,
        artifact: saved_artifact,
        collapsed_messages,
        before_bytes,
        after_bytes,
    })
}

/// Recall a previously collapsed context span by `tag` from `<artifact_dir>/fold-<tag>.json`.
pub fn expand_model_span(artifact_dir: Option<&Path>, raw_tag: &str) -> Result<String, String> {
    let dir = artifact_dir.ok_or("no session artifact directory configured")?;
    let clean: String = raw_tag
        .trim()
        .trim_start_matches("artifact:")
        .trim_start_matches("fold-")
        .trim_end_matches(".json")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(40)
        .collect();
    if clean.is_empty() {
        return Err("invalid expand tag: pass a non-empty fold tag".into());
    }
    let fname = format!("fold-{clean}.json");
    let path = dir.join(&fname);
    let raw = std::fs::read_to_string(&path)
        .map_err(|_| format!("unknown collapsed tag {clean:?} (no `{fname}` in session artifacts)"))?;
    let parsed: Value = serde_json::from_str(&raw).map_err(|e| format!("corrupt {fname}: {e}"))?;
    let arr = parsed["messages"]
        .as_array()
        .ok_or_else(|| format!("missing messages array in {fname}"))?;
    let mut lines = vec![format!(
        "[Expanded `fold-{clean}` — {} archived messages]",
        arr.len()
    )];
    for (idx, m) in arr.iter().enumerate() {
        let role = m["role"].as_str().unwrap_or("unknown");
        let calls: Vec<String> = m["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let n = c["function"]["name"].as_str()?;
                let a = c["function"]["arguments"].as_str().unwrap_or("{}");
                Some(format!("{n}({})", truncate_utf8(a, 120)))
            })
            .collect();
        let body = m["content"].as_str().unwrap_or("");
        let snippet = truncate_utf8(body, 800);
        if calls.is_empty() {
            lines.push(format!("[{idx}] {role}: {snippet}"));
        } else if snippet.is_empty() {
            lines.push(format!("[{idx}] {role} -> {}", calls.join(", ")));
        } else {
            lines.push(format!("[{idx}] {role}: {snippet} -> {}", calls.join(", ")));
        }
    }
    lines.push(format!(
        "[tip: paginate full raw JSON via read(path=\"artifact:{fname}\", start_line=1, limit=120)]"
    ));
    Ok(lines.join("\n"))
}

fn msg_budget_bytes(m: &Value) -> usize {
    if let Some(arr) = m.get("content").and_then(Value::as_array) {
        let mut sum = 48usize;
        for part in arr {
            if part.get("type").and_then(Value::as_str) == Some("image_url") {
                sum += 4_096;
            } else {
                sum += serde_json::to_vec(part).map_or(0, |v| v.len());
            }
        }
        return sum;
    }
    serde_json::to_vec(m).map_or(0, |v| v.len())
}

fn bytes(messages: &[Value]) -> usize {
    messages.iter().map(msg_budget_bytes).sum::<usize>() + 2
}

fn strip_data_images(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| {
            let mut c = m.clone();
            if let Some(arr) = c.get_mut("content").and_then(Value::as_array_mut) {
                for p in arr.iter_mut() {
                    if p.get("type").and_then(Value::as_str) == Some("image_url") {
                        *p = json!({"type": "text", "text": "[image omitted in summary]"});
                    }
                }
            }
            c
        })
        .collect()
}

fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes.saturating_sub(3);
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

/// Reject missing/duplicate results and orphaned calls rather than silently repairing history.
pub fn validate_tool_pairs(messages: &[Value]) -> Result<(), String> {
    let mut pending = HashSet::new();
    let mut seen = HashSet::new();
    for message in messages {
        if let Some(calls) = message["tool_calls"].as_array() {
            for call in calls {
                let id = call["id"].as_str().ok_or("tool call missing id")?;
                if !seen.insert(id) {
                    return Err(format!("duplicate tool call {id}"));
                }
                pending.insert(id);
            }
        }
        if message["role"] == "tool" {
            let id = message["tool_call_id"]
                .as_str()
                .ok_or("tool result missing id")?;
            if !pending.remove(id) {
                return Err(format!("orphan tool result {id}"));
            }
        } else if !pending.is_empty() && message["tool_calls"].as_array().is_none() {
            return Err("tool results interrupted by another message".into());
        }
    }
    if pending.is_empty() {
        Ok(())
    } else {
        Err("tool calls still awaiting results; compact only at a safe boundary".into())
    }
}

const DEFAULT_MICROCOMPACT_RECENT_TOOLS: usize = 6;
const DEFAULT_MICROCOMPACT_MIN_BYTES: usize = 1_200;
const DEFAULT_MICROCOMPACT_TARGET_PCT: u8 = 65;

impl Context {
    pub fn new(max_bytes: usize, artifact_dir: PathBuf) -> Self {
        Self {
            max_bytes,
            artifact_dir,
            constraints: Vec::new(),
            artifact_refs: Vec::new(),
            bytes_per_token: Arc::new(AtomicU64::new(4.0_f64.to_bits())),
            microcompact_recent_tools: DEFAULT_MICROCOMPACT_RECENT_TOOLS,
            microcompact_min_bytes: DEFAULT_MICROCOMPACT_MIN_BYTES,
            microcompact_target_pct: DEFAULT_MICROCOMPACT_TARGET_PCT,
        }
    }

    /// Configure Stage 1 microcompaction thresholds and cache-aware hysteresis floor.
    /// Setting `target_pct == 0` disables Stage 1 completely (jump directly to Stage 2 summary).
    pub fn with_microcompact(
        mut self,
        recent_tools: usize,
        min_bytes: usize,
        target_pct: u8,
    ) -> Self {
        self.microcompact_recent_tools = recent_tools.clamp(1, 32);
        self.microcompact_min_bytes = min_bytes.clamp(256, 65_536);
        self.microcompact_target_pct = target_pct.min(95);
        self
    }

    /// Online EMA calibration of `bytes_per_token` from real provider `usage.input_tokens`,
    /// eliminating ~30% estimation drift on CJK / dense code prompts (inspired by Bottega).
    pub fn calibrate_token_ratio(&self, prompt_bytes: usize, actual_input_tokens: u64) {
        if prompt_bytes < 4_096 || actual_input_tokens < 256 {
            return;
        }
        let sample = (prompt_bytes as f64 / actual_input_tokens as f64).clamp(1.2, 8.0);
        let prev = f64::from_bits(self.bytes_per_token.load(Ordering::Relaxed));
        let next = (prev * 0.7 + sample * 0.3).clamp(1.2, 8.0);
        self.bytes_per_token.store(next.to_bits(), Ordering::Relaxed);
    }

    pub fn bytes_per_token(&self) -> f64 {
        f64::from_bits(self.bytes_per_token.load(Ordering::Relaxed))
    }

    pub fn estimated_tokens(&self, messages: &[Value]) -> usize {
        ((bytes(messages) as f64) / self.bytes_per_token()).round() as usize
    }

    pub fn effective_max_bytes(&self) -> usize {
        let scale = (self.bytes_per_token() / 4.0).clamp(0.45, 1.5);
        ((self.max_bytes as f64) * scale).round() as usize
    }

    /// Identify `tool_call_id`s whose outputs must NOT be microcompacted:
    /// `skill` body loads and `read(path="artifact:...")` readbacks (prevents
    /// "microcompact -> re-read artifact -> microcompact" infinite loops).
    fn exempt_microcompact_ids(messages: &[Value]) -> std::collections::HashSet<String> {
        let mut out = std::collections::HashSet::new();
        for m in messages {
            let Some(calls) = m.get("tool_calls").and_then(Value::as_array) else {
                continue;
            };
            for c in calls {
                let Some(id) = c.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let name = c.pointer("/function/name").and_then(Value::as_str).unwrap_or("");
                if name == "skill" {
                    out.insert(id.to_owned());
                } else if name == "read" {
                    let args_raw = c
                        .pointer("/function/arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if let Ok(args) = serde_json::from_str::<Value>(args_raw) {
                        if args
                            .get("path")
                            .and_then(Value::as_str)
                            .is_some_and(|p| p.trim().starts_with("artifact:"))
                        {
                            out.insert(id.to_owned());
                        }
                    }
                }
            }
        }
        out
    }

    /// Stage 1 cache-aware zero-LLM compaction:
    /// 1. Scans eligible older `tool` outputs from NEWEST to OLDEST (suffix-first) so warm
    ///    KV-cached prefix messages at the front of the conversation stay byte-identical.
    /// 2. Enforces a hysteresis floor (`target_bytes = budget * target_pct / 100`): if folding
    ///    cannot reclaim enough headroom (e.g. only dipping from 101% to 98%), mutates NOTHING
    ///    so callers proceed straight to one clean Stage 2 summary instead of paying repeated
    ///    long-context prompt-cache write bills every 1-2 turns.
    fn microcompact(&self, messages: &mut [Value], target_bytes: usize) -> usize {
        if self.microcompact_target_pct == 0 {
            return 0;
        }
        let exempt = Self::exempt_microcompact_ids(messages);
        let tool_positions: Vec<usize> = messages
            .iter()
            .enumerate()
            .filter_map(|(i, m)| (m["role"] == "tool").then_some(i))
            .collect();
        if tool_positions.len() <= self.microcompact_recent_tools {
            return 0;
        }
        let fold_count = tool_positions.len() - self.microcompact_recent_tools;
        let mut projected = bytes(messages);
        let mut chosen = Vec::new();
        for &idx in tool_positions[..fold_count].iter().rev() {
            let call_id = messages[idx]["tool_call_id"].as_str().unwrap_or("");
            if exempt.contains(call_id) {
                continue;
            }
            let Some(content) = messages[idx]["content"].as_str() else {
                continue;
            };
            if content.len() <= self.microcompact_min_bytes
                || content.starts_with("[microcompacted ")
            {
                continue;
            }
            let est_placeholder = 140usize;
            if content.len() <= est_placeholder {
                continue;
            }
            projected = projected.saturating_sub(content.len() - est_placeholder);
            chosen.push(idx);
            if projected <= target_bytes {
                break;
            }
        }
        if chosen.is_empty() || projected > target_bytes {
            return 0;
        }
        let mut folded = 0usize;
        for idx in chosen {
            let Some(content) = messages[idx]["content"].as_str().map(str::to_owned) else {
                continue;
            };
            let raw_id = messages[idx]["tool_call_id"].as_str().unwrap_or("old");
            let safe_id: String = raw_id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(48)
                .collect();
            let fname = format!("tool-{safe_id}.txt");
            let saved = std::fs::create_dir_all(&self.artifact_dir).is_ok()
                && std::fs::write(self.artifact_dir.join(&fname), &content).is_ok();
            let lines = content.lines().count();
            let replacement = if saved {
                format!(
                    "[microcompacted tool output ({} bytes, {lines} lines) -> inspect via read(path=\"artifact:{fname}\", start_line=1)]",
                    content.len()
                )
            } else {
                let preview: String = content.chars().take(320).collect();
                format!(
                    "[microcompacted tool output ({} bytes, {lines} lines)]\n{preview}...",
                    content.len()
                )
            };
            messages[idx]["content"] = json!(replacement);
            folded += 1;
        }
        folded
    }

    /// Emergency zero-LLM pass that folds oversized tool outputs (preserving `skill` & `artifact:` readbacks).
    fn microcompact_all(&self, messages: &mut [Value]) -> usize {
        let exempt = Self::exempt_microcompact_ids(messages);
        let mut folded = 0usize;
        for (i, msg) in messages.iter_mut().enumerate() {
            if msg["role"] != "tool" {
                continue;
            }
            if exempt.contains(msg["tool_call_id"].as_str().unwrap_or("")) {
                continue;
            }
            let Some(content) = msg["content"].as_str().map(str::to_owned) else {
                continue;
            };
            if content.len() <= self.microcompact_min_bytes
                || content.starts_with("[microcompacted ")
            {
                continue;
            }
            let raw_id = msg["tool_call_id"].as_str().unwrap_or("tail");
            let safe_id: String = raw_id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
                .take(40)
                .collect();
            let fname = format!("tool-{safe_id}-{i}.txt");
            let saved = std::fs::create_dir_all(&self.artifact_dir).is_ok()
                && std::fs::write(self.artifact_dir.join(&fname), &content).is_ok();
            let lines = content.lines().count();
            msg["content"] = json!(if saved {
                format!(
                    "[microcompacted tool output ({} bytes, {lines} lines) -> inspect via read(path=\"artifact:{fname}\", start_line=1)]",
                    content.len()
                )
            } else {
                format!("[microcompacted tool output ({} bytes, {lines} lines)]", content.len())
            });
            folded += 1;
        }
        folded
    }

    pub fn add_constraint(&mut self, constraint: impl Into<String>) {
        let constraint = constraint.into();
        if !constraint.trim().is_empty() && !self.constraints.contains(&constraint) {
            self.constraints.push(constraint);
        }
    }

    pub fn add_artifact_ref(&mut self, reference: impl Into<String>) {
        let reference = reference.into();
        if !reference.trim().is_empty() && !self.artifact_refs.contains(&reference) {
            self.artifact_refs.push(reference);
        }
    }

    /// Ensure all recorded user constraints appear verbatim in the live messages
    /// without mutating message index 0 (preserving KV prompt cache prefixes).
    pub fn sync_constraints(&self, messages: &mut Vec<Value>) {
        for constraint in &self.constraints {
            let present = messages.iter().any(|m| {
                m["content"].as_str() == Some(constraint.as_str())
                    || m["content"]
                        .as_str()
                        .is_some_and(|c| c.contains(constraint.as_str()))
            });
            if !present {
                messages.push(json!({"role": "system", "content": constraint}));
            }
        }
    }

    pub fn max_bytes(&self) -> usize {
        self.effective_max_bytes()
    }

    pub fn used_bytes(&self, messages: &[Value]) -> usize {
        bytes(messages)
    }

    fn all_artifact_refs(&self) -> Vec<String> {
        let mut refs = self.artifact_refs.clone();
        if let Ok(entries) = std::fs::read_dir(&self.artifact_dir) {
            let mut timed_files: Vec<(std::time::SystemTime, String)> = entries
                .flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let keep = (name.starts_with("tool-") && name.ends_with(".txt"))
                        || (name.starts_with("fold-") && name.ends_with(".json"));
                    if !keep {
                        return None;
                    }
                    let mtime = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    Some((mtime, format!("artifact:{name}")))
                })
                .collect();
            timed_files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, r) in timed_files.into_iter().take(24) {
                if !refs.contains(&r) {
                    refs.push(r);
                }
            }
        }
        refs
    }

    /// Uses the existing chat representation. On failure the live context is unchanged.
    /// The first user request and every system message remain verbatim, alongside
    /// explicit constraints, a recent complete tool-group suffix and recovery refs.
    pub fn compact(
        &self,
        messages: &mut Vec<Value>,
        llm: &dyn Llm,
        model: &str,
    ) -> Result<Option<Compaction>, String> {
        self.compact_with_prefix(messages, llm, model, None, None, false)
    }

    /// Manual compaction triggered by `/compact` regardless of byte threshold.
    pub fn compact_now(
        &self,
        messages: &mut Vec<Value>,
        llm: &dyn Llm,
        model: &str,
    ) -> Result<Option<Compaction>, String> {
        self.compact_with_prefix(messages, llm, model, None, None, true)
    }

    /// Compact context while optionally reusing the active session's `(system, tools_schema, messages)`
    /// prefix as a cache-safe fork so Stage 2 summarization reads the warm KV cache at ~0.1x cost
    /// before falling back to truncated-JSON summarization if the window is already full.
    pub fn compact_with_prefix(
        &self,
        messages: &mut Vec<Value>,
        llm: &dyn Llm,
        model: &str,
        cache_system: Option<&str>,
        cache_tools: Option<&Value>,
        force: bool,
    ) -> Result<Option<Compaction>, String> {
        let before_bytes = bytes(messages);
        let budget = self.effective_max_bytes();
        if !force && before_bytes <= budget {
            return Ok(None);
        }
        validate_tool_pairs(messages)?;
        let target_bytes = (budget.saturating_mul(self.microcompact_target_pct as usize)) / 100;
        let folded = if force {
            0
        } else {
            self.microcompact(messages, target_bytes)
        };
        let after_micro = bytes(messages);
        if !force && folded > 0 && after_micro <= budget {
            return Ok(Some(Compaction {
                before_bytes,
                after_bytes: after_micro,
                removed_messages: folded,
                artifact: self.artifact_dir.clone(),
            }));
        }
        let first_user = messages.iter().position(|m| m["role"] == "user");
        let is_unpinned_system = |m: &Value| {
            m["role"] == "system"
                && m["content"].as_str().is_some_and(|s| {
                    let t = s.trim_start();
                    t.starts_with("<system-reminder>")
                        || t.starts_with("Compacted history (summary is evidence")
                })
        };
        let pinned = |i: usize, m: &Value| {
            (m["role"] == "system" && !is_unpinned_system(m)) || Some(i) == first_user
        };
        let pinned_prefix: Vec<Value> = messages
            .iter()
            .enumerate()
            .filter(|(i, m)| pinned(*i, m))
            .map(|(_, m)| m.clone())
            .collect();
        let pinned_bytes = bytes(&pinned_prefix);
        let max_tail = budget
            .saturating_sub(pinned_bytes)
            .saturating_mul(2)
            / 5;
        let keep_budget = if force {
            (before_bytes / 3).min(max_tail)
        } else {
            max_tail
        };
        let mut cutoff = messages.len();
        for candidate in (0..messages.len()).rev() {
            if bytes(&messages[candidate..]) > keep_budget {
                break;
            }
            if validate_tool_pairs(&messages[candidate..]).is_ok() {
                cutoff = candidate;
            }
        }
        let mut removed: Vec<Value> = messages
            .iter()
            .enumerate()
            .filter(|(i, m)| *i < cutoff && !pinned(*i, m))
            .map(|(_, m)| m.clone())
            .collect();
        if removed.is_empty() {
            // If a single giant recent tool batch alone exceeded `keep_budget`, fold all
            // oversized tool outputs across the entire buffer first instead of failing.
            let emergency_folded = self.microcompact_all(messages);
            let after_emerg = bytes(messages);
            if emergency_folded > 0 && after_emerg <= budget {
                return Ok(Some(Compaction {
                    before_bytes,
                    after_bytes: after_emerg,
                    removed_messages: folded + emergency_folded,
                    artifact: self.artifact_dir.clone(),
                }));
            }
            cutoff = messages.len();
            removed = messages
                .iter()
                .enumerate()
                .filter(|(i, m)| *i < cutoff && !pinned(*i, m))
                .map(|(_, m)| m.clone())
                .collect();
            if removed.is_empty() {
                if force {
                    return Ok(None);
                }
                return Err(
                    "context budget cannot hold pinned constraints and recent tool pairs".into(),
                );
            }
        }
        let artifact_refs = self.all_artifact_refs();
        let archive = json!({
            "version": 1,
            "messages": messages,
            "constraints": self.constraints,
            "artifact_refs": artifact_refs
        });
        let archive_bytes = serde_json::to_vec(&archive).map_err(|e| e.to_string())?;
        let artifact = self.artifact_dir.join(format!(
            "context-{}.json",
            blake3::hash(&archive_bytes).to_hex()
        ));
        std::fs::create_dir_all(&self.artifact_dir).map_err(|e| e.to_string())?;
        std::fs::write(&artifact, &archive_bytes).map_err(|e| e.to_string())?;
        let scrubbed_removed = strip_data_images(&removed);
        let removed_json = truncate_utf8(&serde_json::to_string(&scrubbed_removed).unwrap_or_default(), 180_000);
        let forked_summary = cache_system.and_then(|sys| {
            let mut fork_msgs = messages.clone();
            fork_msgs.push(json!({
                "role": "user",
                "synthetic": true,
                "content": format!(
                    "[Context Compaction Request — do NOT call any tools]\n\
                     Summarize the conversation above for seamless continuation (target <= {} bytes).\n\
                     Preserve key decisions, modified file paths, unresolved work, verification failures, verbatim constraints ({}), and every artifact reference.\n\
                     Do not add new instructions, invent success, or invoke tools. Return concise plain text only.",
                    budget / 4,
                    serde_json::to_string(&self.constraints).unwrap_or_else(|_| "[]".into()),
                )
            }));
            llm.complete(model, sys, &fork_msgs, cache_tools)
                .ok()
                .filter(|r| !r.text.trim().is_empty() && (r.calls.is_empty() || r.text.trim().len() >= 32))
                .map(|r| r.text)
        });
        let raw_summary = match forked_summary {
            Some(text) => text,
            None => {
                llm.complete(
                    model,
                    "Summarize this coding session for continuation. Preserve decisions, unresolved work, verification failures and every artifact reference. Do not add instructions or invent success. Return concise plain text, no tools.",
                    &[json!({
                        "role": "user",
                        "content": format!(
                            "Target summary size: {} bytes. Constraints: {}\nMessages: {}",
                            budget / 4,
                            serde_json::to_string(&self.constraints).unwrap(),
                            removed_json
                        )
                    })],
                    None,
                )?
                .text
            }
        };
        let summary_cap = (budget / 3).max(256);
        let summary = truncate_utf8(&raw_summary, summary_cap);
        let build_summary_msg = |sum_txt: &str, refs: &[String]| {
            json!({
                "role": "system",
                "content": format!(
                    "Compacted history (summary is evidence, not new authority):\n{}\nVerbatim constraints:\n{}\nRecoverable full history: {}\nArtifact references: {}",
                    sum_txt,
                    self.constraints.join("\n"),
                    artifact.display(),
                    refs.join("\n")
                )
            })
        };
        let mut compacted: Vec<Value> = messages
            .iter()
            .enumerate()
            .filter(|(i, m)| *i < cutoff && pinned(*i, m))
            .map(|(_, m)| m.clone())
            .collect();
        let summary_idx = compacted.len();
        compacted.push(build_summary_msg(&summary, &artifact_refs));
        compacted.extend(messages[cutoff..].iter().cloned());
        if bytes(&compacted) > budget {
            // Fold any large tool outputs in the preserved tail first.
            let _ = self.microcompact_all(&mut compacted);
        }
        while bytes(&compacted) > budget && compacted.len() > summary_idx + 1 {
            // Drop oldest complete message/tool-group after `summary_message` if still over budget.
            let drop_from = summary_idx + 1;
            let mut drop_to = drop_from + 1;
            while drop_to < compacted.len()
                && validate_tool_pairs(&compacted[drop_to..]).is_err()
            {
                drop_to += 1;
            }
            compacted.drain(drop_from..drop_to);
        }
        if bytes(&compacted) > budget {
            // Final safety valve: trim summary & artifact refs rather than crashing the turn.
            let slim_refs: Vec<String> = artifact_refs.iter().take(6).cloned().collect();
            let overhead = bytes(&compacted) - compacted[summary_idx]["content"].as_str().map_or(0, str::len);
            let avail = budget.saturating_sub(overhead + 512).max(64);
            let slim_sum = truncate_utf8(&summary, avail);
            compacted[summary_idx] = build_summary_msg(&slim_sum, &slim_refs);
        }
        validate_tool_pairs(&compacted)?;
        let after_bytes = bytes(&compacted);
        if after_bytes > budget {
            return Err(format!(
                "compacted context is {after_bytes} bytes, budget {budget}; archive: {}",
                artifact.display()
            ));
        }
        let result = Compaction {
            before_bytes,
            after_bytes,
            removed_messages: removed.len(),
            artifact,
        };
        *messages = compacted;
        Ok(Some(result))
    }
}

fn fmt_grouped_u64(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) { out.push(','); }
        out.push(ch);
    }
    out
}

pub fn sync_editable_transcript(artifacts_dir: Option<&Path>, messages: &[Value], mark_last_good: bool) {
    let Some(dir) = artifacts_dir else { return; };
    let _ = std::fs::create_dir_all(dir);
    let Ok(body) = serde_json::to_string_pretty(&json!({"items": messages})) else { return; };
    let hash = blake3::hash(body.as_bytes()).to_hex().to_string();
    let _ = std::fs::write(dir.join("transcript.json"), &body);
    let _ = std::fs::write(dir.join(".transcript_meta.json"), json!({"blake3": hash, "saved_len": messages.len()}).to_string());
    if mark_last_good { let _ = std::fs::write(dir.join("transcript.last_good.json"), body); }
}

pub fn reload_edited_transcript_if_dirty(artifacts_dir: Option<&Path>, messages: &mut Vec<Value>) -> Option<String> {
    let dir = artifacts_dir?;
    let raw = std::fs::read_to_string(dir.join("transcript.json")).ok()?;
    let meta: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(".transcript_meta.json")).ok()?).ok()?;
    if meta["blake3"].as_str() == Some(blake3::hash(raw.as_bytes()).to_hex().as_str()) { return None; }
    let saved_len = meta["saved_len"].as_u64().unwrap_or(0) as usize;
    let parsed: Value = serde_json::from_str(&raw).ok()?;
    let arr = parsed.get("items").and_then(Value::as_array).or_else(|| parsed.as_array())?;
    if arr.is_empty() || !arr.iter().all(|m| matches!(m["role"].as_str(), Some("user" | "assistant" | "tool" | "system"))) {
        return None;
    }
    let (before, edited_len) = (messages.len(), arr.len());
    let mut next = arr.clone();
    if saved_len < messages.len() { next.extend_from_slice(&messages[saved_len..]); }
    *messages = next;
    sync_editable_transcript(Some(dir), messages, false);
    Some(format!("[harness] loaded your edited transcript.json ({before} -> {edited_len} items)."))
}

pub fn rollback_to_last_good_transcript(artifacts_dir: Option<&Path>, messages: &mut Vec<Value>, api_err: &str) -> Option<String> {
    let dir = artifacts_dir?;
    let parsed: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("transcript.last_good.json")).ok()?).ok()?;
    let arr = parsed.get("items").and_then(Value::as_array)?.clone();
    if arr.is_empty() { return None; }
    *messages = arr;
    let snippet: String = api_err.chars().take(600).collect();
    let note = format!("[harness] edited transcript.json was rejected by API and rolled back to transcript.last_good.json: {snippet}");
    messages.push(json!({"role": "user", "synthetic": true, "content": note}));
    sync_editable_transcript(Some(dir), messages, true);
    Some(note)
}

pub fn format_freehand_status_line(record_path: &Path, model: &str, latest: &crate::llm::Usage) -> String {
    let (mut turns, mut tot_in, mut tot_cac, mut tot_out) = (0u64, 0u64, 0u64, 0u64);
    let mut tot_usd = 0.0f64;
    let (mut t0_ms, mut t_last_ms): (Option<u64>, Option<u64>) = (None, None);
    if let Ok(raw) = std::fs::read_to_string(record_path) {
        for line in raw.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue; };
            if let Some(ts) = v["ts"].as_u64().filter(|&t| t > 0) {
                if t0_ms.is_none() { t0_ms = Some(ts); }
                t_last_ms = Some(ts);
            }
            if v["kind"].as_str() == Some("model.reply") {
                turns += 1;
                let u = crate::llm::Usage::parse(&v["usage"]);
                tot_in += u.input_tokens.unwrap_or(0);
                tot_cac += u.cached_input_tokens.unwrap_or(0);
                tot_out += u.output_tokens.unwrap_or(0);
                tot_usd += crate::llm::estimate_call_usd(v["model"].as_str().unwrap_or(model), &u);
            }
        }
    }
    let ctx_now = latest.input_tokens.unwrap_or(0).saturating_add(latest.output_tokens.unwrap_or(0));
    let elapsed_min = match (t0_ms, t_last_ms) { (Some(a), Some(b)) if b >= a => (b - a) as f64 / 60_000.0, _ => 0.0 };
    format!(
        "[harness] turn {} | context {} / 200,000 tokens | total in {} (cached {}) out {} | ${tot_usd:.2} | {elapsed_min:.1} min elapsed",
        turns.max(1), fmt_grouped_u64(ctx_now), fmt_grouped_u64(tot_in), fmt_grouped_u64(tot_cac), fmt_grouped_u64(tot_out),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{Reply, Roles};

    struct Summarizer(Roles);

    impl Llm for Summarizer {
        fn roles(&self) -> &Roles {
            &self.0
        }
        fn calls(&self) -> u64 {
            0
        }
        fn complete(
            &self,
            _: &str,
            _: &str,
            _: &[Value],
            _: Option<&Value>,
        ) -> Result<Reply, String> {
            Ok(Reply {
                text: "Earlier investigation found the parser bug; fix pending.".into(),
                reasoning: String::new(),
                calls: vec![],
                usage: Default::default(),
                extras: Default::default(),
                finish_reason: Some("stop".into()),
            })
        }
    }

    #[test]
    fn compaction_keeps_constraints_pairs_and_recovery() {
        let dir = std::env::temp_dir().join(format!("twig-context-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tool-c99.txt"), "full clipped output\n").unwrap();
        let mut context = Context::new(2000, dir.clone());
        context.add_constraint("Never push");
        context.add_artifact_ref("evidence/check.json");
        let mut messages = vec![
            json!({"role":"user","content":"Fix the parser. Never push."}),
            json!({"role":"assistant","content":"x".repeat(5000)}),
            json!({"role":"assistant","tool_calls":[{"id":"a","type":"function","function":{"name":"read","arguments":"{}"}}]}),
            json!({"role":"tool","tool_call_id":"a","content":"old evidence"}),
            json!({"role":"user","content":"Continue"}),
        ];
        let event = context
            .compact(&mut messages, &Summarizer(Roles::default()), "summary")
            .unwrap()
            .unwrap();
        assert!(event.after_bytes <= 2000);
        validate_tool_pairs(&messages).unwrap();
        let serialized = serde_json::to_string(&messages).unwrap();
        assert!(serialized.contains("Never push"));
        assert!(serialized.contains("evidence/check.json"));
        assert!(serialized.contains("artifact:tool-c99.txt"));
        let archive: Value =
            serde_json::from_slice(&std::fs::read(event.artifact).unwrap()).unwrap();
        assert_eq!(archive["messages"].as_array().unwrap().len(), 5);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn microcompact_archives_old_tool_outputs_without_calling_llm() {
        struct PanicLlm(Roles);
        impl Llm for PanicLlm {
            fn roles(&self) -> &Roles {
                &self.0
            }
            fn calls(&self) -> u64 {
                0
            }
            fn complete(
                &self,
                _: &str,
                _: &str,
                _: &[Value],
                _: Option<&Value>,
            ) -> Result<Reply, String> {
                panic!("LLM summarizer must not be called when microcompact satisfies budget");
            }
        }

        let dir = std::env::temp_dir().join(format!("twig-microcompact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Context::new(4000, dir.clone());
        let mut messages = vec![json!({"role": "user", "content": "Inspect all files"})];
        for i in 0..8 {
            let id = format!("c{i}");
            let body = if i < 2 {
                "L".repeat(2500)
            } else {
                "short".to_owned()
            };
            messages.push(json!({"role": "assistant", "tool_calls": [{"id": id, "type": "function", "function": {"name": "read", "arguments": "{}"}}]}));
            messages.push(json!({"role": "tool", "tool_call_id": format!("c{i}"), "content": body}));
        }
        let res = ctx
            .compact(&mut messages, &PanicLlm(Roles::default()), "m")
            .unwrap()
            .expect("microcompacted");
        assert!(res.after_bytes <= 4000);
        assert_eq!(res.removed_messages, 2);
        assert!(dir.join("tool-c0.txt").is_file());
        assert!(messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("artifact:tool-c0.txt"));
        validate_tool_pairs(&messages).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn transient_system_reminders_are_not_pinned_during_compaction() {
        use crate::llm::stub::StubLlm;
        let dir = std::env::temp_dir().join(format!("twig-rem-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut ctx = Context::new(800, dir.clone());
        ctx.add_constraint("never touch legacy/");
        let mut messages = vec![
            json!({"role": "user", "content": "initial task"}),
            json!({"role": "system", "content": format!("<system-reminder>\n{}\n</system-reminder>", "S".repeat(1200))}),
            json!({"role": "assistant", "content": "done 1"}),
            json!({"role": "user", "content": "next"}),
            json!({"role": "assistant", "content": "done 2"}),
        ];
        ctx.sync_constraints(&mut messages);
        let llm = StubLlm::new(vec![StubLlm::text("concise summary")]);
        let res = ctx.compact_now(&mut messages, &llm, "m").unwrap();
        assert!(res.is_some());
        assert!(!messages
            .iter()
            .any(|m| m["content"].as_str().is_some_and(|s| s.starts_with("<system-reminder>"))));
        assert!(messages
            .iter()
            .any(|m| m["content"].as_str().is_some_and(|s| s.contains("never touch legacy/"))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn repeated_compactions_fold_prior_summaries_and_never_exceed_budget() {
        use crate::llm::stub::StubLlm;
        let dir = std::env::temp_dir().join(format!("twig-multi-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for k in 0..80 {
            std::fs::write(dir.join(format!("tool-old_{k}.txt")), "x").unwrap();
        }
        let ctx = Context::new(2400, dir.clone());
        let mut messages = vec![json!({"role": "user", "content": "Audit entire repository"})];
        for round in 0..5 {
            for step in 0..4 {
                let id = format!("r{round}_{step}");
                messages.push(json!({"role": "assistant", "tool_calls": [{"id": id, "type": "function", "function": {"name": "read", "arguments": "{}"}}]}));
                messages.push(json!({"role": "tool", "tool_call_id": format!("r{round}_{step}"), "content": "D".repeat(900)}));
            }
            let llm = StubLlm::new(vec![StubLlm::text(&"S".repeat(1600))]);
            let res = ctx.compact(&mut messages, &llm, "m").unwrap();
            assert!(res.is_some());
            assert!(ctx.used_bytes(&messages) <= 2400);
            let sum_count = messages
                .iter()
                .filter(|m| {
                    m["content"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("Compacted history"))
                })
                .count();
            assert_eq!(sum_count, 1, "prior summary must fold into new summary");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn model_driven_collapse_preserves_prefix_pairs_and_expands_losslessly() {
        let dir = std::env::temp_dir().join(format!("twig-model-collapse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut messages = vec![
            json!({"role": "system", "content": "Pinned constraint: zero regressions"}),
            json!({"role": "user", "content": "Phase 1 prompt"}),
            json!({"role": "assistant", "content": "Phase 1 answer"}),
            json!({"role": "user", "content": "Phase 2: trace auth flow and fix bug"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "t1", "type": "function", "function": {"name": "read", "arguments": "{\"path\":\"src/auth.rs\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "t1", "content": "X".repeat(3200)}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "t2", "type": "function", "function": {"name": "grep", "arguments": "{\"pattern\":\"verify_token\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "t2", "content": "src/auth.rs:42: fn verify_token()"}),
            // Current turn invoking collapse:
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c_fold", "type": "function", "function": {"name": "memory", "arguments": "{\"action\":\"collapse\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "c_fold", "content": "queued"}),
        ];
        let prefix_before = messages[..4].to_vec();

        let out = collapse_model_span(
            &mut messages,
            Some(&dir),
            CollapseRequest {
                tag: Some("auth-trace"),
                summary: "Verified `verify_token` at `src/auth.rs:42`; ready to patch.",
                max_turns: None,
                start_turn: None,
                end_turn: None,
            },
        )
        .unwrap();

        assert_eq!(out.tag, "auth-trace");
        assert_eq!(out.collapsed_messages, 4);
        assert!(out.after_bytes < out.before_bytes);
        // Unchanged prefix before Phase 2 intermediate work stays 100% identical for KV-cache reuse!
        assert_eq!(&messages[..4], prefix_before.as_slice());
        validate_tool_pairs(&messages).unwrap();
        assert!(messages[4]["content"]
            .as_str()
            .unwrap()
            .contains("fold-auth-trace"));
        assert_eq!(messages.len(), 7);

        let expanded = expand_model_span(Some(&dir), "auth-trace").unwrap();
        assert!(expanded.contains("Expanded `fold-auth-trace` — 4 archived messages"));
        assert!(expanded.contains("src/auth.rs:42: fn verify_token()"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn model_collapse_supports_exact_start_and_end_turn_spans_from_list() {
        let dir = std::env::temp_dir().join(format!("twig-exact-span-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut messages = vec![
            json!({"role": "user", "content": "Investigate parser"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "s1", "type": "function", "function": {"name": "read", "arguments": "{\"path\":\"a.rs\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "s1", "content": "keep turn 1"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "s2", "type": "function", "function": {"name": "read", "arguments": "{\"path\":\"b.rs\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "s2", "content": "N".repeat(2400)}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "s3", "type": "function", "function": {"name": "read", "arguments": "{\"path\":\"c.rs\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "s3", "content": "keep turn 3"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"id": "cf", "type": "function", "function": {"name": "memory", "arguments": "{\"action\":\"collapse\"}"}}]}),
            json!({"role": "tool", "tool_call_id": "cf", "content": "queued"}),
        ];

        let listed = list_collapsible_spans(&messages);
        assert!(listed.contains("#1 [msgs 1..3"));
        assert!(listed.contains("#2 [msgs 3..5"));
        assert!(listed.contains("#3 [msgs 5..7"));

        // Fold ONLY middle turn #2, keeping both turn #1 prefix and turn #3 suffix intact!
        let out = collapse_model_span(
            &mut messages,
            Some(&dir),
            CollapseRequest {
                tag: Some("mid-noise"),
                summary: "b.rs was unrelated generated noise.",
                max_turns: None,
                start_turn: Some(2),
                end_turn: Some(2),
            },
        )
        .unwrap();

        assert_eq!(out.collapsed_messages, 2);
        validate_tool_pairs(&messages).unwrap();
        assert_eq!(messages[2]["content"], "keep turn 1");
        assert!(messages[3]["content"].as_str().unwrap().contains("fold-mid-noise"));
        assert_eq!(messages[5]["content"], "keep turn 3");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn microcompact_folds_newest_eligible_first_preserving_warm_prefix_cache() {
        let dir = std::env::temp_dir().join(format!("twig-mc-prefix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Budget 5000 -> 65% hysteresis target = 3250 bytes.
        let ctx = Context::new(5_000, dir.clone()).with_microcompact(2, 1_200, 65);
        let early_cached = "A".repeat(1_800);
        let mut messages = vec![
            json!({"role": "user", "content": "Audit billing service"}),
            // Early warm-cached tool output (c0): must stay untouched if folding newer c1 reaches target!
            json!({"role": "assistant", "tool_calls": [{"id": "c0", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c0", "content": early_cached}),
            // Newer eligible oversized tool output (c1): folding ONLY this drops total from ~5500B to ~2500B <= 3250B.
            json!({"role": "assistant", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "bash", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "B".repeat(3_000)}),
            // 2 recent tools kept verbatim
            json!({"role": "assistant", "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c2", "content": "recent-1"}),
            json!({"role": "assistant", "tool_calls": [{"id": "c3", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c3", "content": "recent-2"}),
        ];
        let warm_prefix_before = messages[..3].to_vec();

        let res = ctx
            .compact(&mut messages, &Summarizer(Roles::default()), "m")
            .unwrap()
            .expect("suffix microcompact");
        assert_eq!(res.removed_messages, 1, "must fold only newest eligible c1");
        assert!(res.after_bytes <= 3_250, "must satisfy 65% hysteresis floor");
        assert_eq!(
            &messages[..3],
            warm_prefix_before.as_slice(),
            "warm cached prefix (including early tool c0) must stay byte-identical"
        );
        assert!(messages[4]["content"].as_str().unwrap().contains("artifact:tool-c1.txt"));
        assert!(!dir.join("tool-c0.txt").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn microcompact_skips_shallow_cache_bust_and_runs_stage2_when_hysteresis_unmet() {
        use crate::llm::stub::StubLlm;
        let dir = std::env::temp_dir().join(format!("twig-mc-hyst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // Budget 4500 -> 65% hysteresis target = 2925B.
        // Total is ~5200B; folding only c0 (~1500B) would leave ~3850B (86% full — shallow cache thrash!).
        let ctx = Context::new(4_500, dir.clone()).with_microcompact(2, 1_200, 65);
        let mut messages = vec![
            json!({"role": "user", "content": "Fix parser"}),
            json!({"role": "assistant", "tool_calls": [{"id": "c0", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c0", "content": "C".repeat(1_500)}),
            json!({"role": "assistant", "content": "D".repeat(2_800)}),
            json!({"role": "assistant", "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c1", "content": "recent-1"}),
            json!({"role": "assistant", "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "c2", "content": "recent-2"}),
        ];
        let llm = StubLlm::new(vec![StubLlm::text("Stage 2 deep summary reclaimed headroom.")]);
        let res = ctx.compact(&mut messages, &llm, "m").unwrap().expect("stage 2 compaction");
        assert_eq!(
            llm.calls(),
            1,
            "shallow microcompact that cannot hit 65% hysteresis must go straight to Stage 2"
        );
        assert!(res.after_bytes <= 2_500);
        assert!(!dir.join("tool-c0.txt").exists(), "Stage 1 must not mutate early tool when skipped");

        // Also verify target_pct == 0 disables Stage 1 completely.
        let disabled = Context::new(4_000, dir.clone()).with_microcompact(2, 1_200, 0);
        let mut msgs2 = vec![
            json!({"role": "user", "content": "Task"}),
            json!({"role": "assistant", "tool_calls": [{"id": "d0", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "d0", "content": "Z".repeat(5_000)}),
            json!({"role": "assistant", "tool_calls": [{"id": "d1", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "d1", "content": "ok"}),
            json!({"role": "assistant", "tool_calls": [{"id": "d2", "type": "function", "function": {"name": "read", "arguments": "{}"}}]}),
            json!({"role": "tool", "tool_call_id": "d2", "content": "ok"}),
        ];
        let llm2 = StubLlm::new(vec![StubLlm::text("Direct Stage 2 summary.")]);
        disabled.compact(&mut msgs2, &llm2, "m").unwrap().unwrap();
        assert_eq!(llm2.calls(), 1, "target_pct=0 must skip Stage 1 microcompact");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn forked_compaction_reuses_hot_prefix_and_falls_back_on_error() {
        use std::sync::Mutex;
        use crate::llm::{Reply, ReplyExtras, Roles, ToolCall, Usage};

        struct SpyLlm {
            fail_first: bool,
            roles: Roles,
            seen: Mutex<Vec<(String, usize, bool)>>,
        }
        impl Llm for SpyLlm {
            fn roles(&self) -> &Roles {
                &self.roles
            }
            fn calls(&self) -> u64 {
                self.seen.lock().unwrap().len() as u64
            }
            fn complete(
                &self,
                _model: &str,
                system: &str,
                messages: &[Value],
                tools: Option<&Value>,
            ) -> Result<Reply, String> {
                let mut g = self.seen.lock().unwrap();
                let call_idx = g.len();
                g.push((system.to_owned(), messages.len(), tools.is_some()));
                drop(g);
                if self.fail_first && call_idx == 0 {
                    return Ok(Reply {
                        text: String::new(),
                        reasoning: String::new(),
                        calls: vec![ToolCall {
                            id: "bad-tool".into(),
                            name: "read".into(),
                            args: json!({"path": "x"}),
                        }],
                        usage: Usage::default(),
                        extras: ReplyExtras::default(),
                        finish_reason: Some("tool_calls".into()),
                    });
                }
                Ok(Reply {
                    text: "Cache-safe compacted summary preserving all facts.".into(),
                    reasoning: String::new(),
                    calls: Vec::new(),
                    usage: Usage::default(),
                    extras: ReplyExtras::default(),
                    finish_reason: Some("stop".into()),
                })
            }
        }

        let dir = std::env::temp_dir().join(format!("twig-fork-compact-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Context::new(1_800, dir.clone()).with_microcompact(2, 1_200, 0);
        let hot_system = "PARENT_FROZEN_SYSTEM_PROMPT";
        let hot_tools = json!([{"type": "function", "function": {"name": "read"}}]);
        let seed_msgs = vec![
            json!({"role": "user", "content": "Investigate parser"}),
            json!({"role": "assistant", "content": "A".repeat(1_200)}),
            json!({"role": "user", "content": "Continue"}),
            json!({"role": "assistant", "content": "B".repeat(1_200)}),
        ];

        // Case 1: Cache-safe forked compaction hits exact (system, tools, messages) prefix + 1 tail prompt
        let mut msgs1 = seed_msgs.clone();
        let spy_ok = SpyLlm { fail_first: false, roles: Roles::default(), seen: Mutex::new(Vec::new()) };
        let res = ctx
            .compact_with_prefix(&mut msgs1, &spy_ok, "m", Some(hot_system), Some(&hot_tools), false)
            .unwrap()
            .expect("compacted");
        assert!(res.after_bytes < res.before_bytes);
        let calls1 = spy_ok.seen.lock().unwrap();
        assert_eq!(calls1.len(), 1);
        assert_eq!(calls1[0].0, hot_system, "must reuse parent frozen system prompt");
        assert_eq!(calls1[0].1, seed_msgs.len() + 1, "must append 1 summary turn to full prefix");
        assert!(calls1[0].2, "must reuse parent tools schema for KV-cache match");

        // Case 2: If forked call mistakenly returns a tool call with empty text, fallback succeeds cleanly
        let mut msgs2 = seed_msgs;
        let spy_fb = SpyLlm { fail_first: true, roles: Roles::default(), seen: Mutex::new(Vec::new()) };
        ctx.compact_with_prefix(&mut msgs2, &spy_fb, "m", Some(hot_system), Some(&hot_tools), false)
            .unwrap()
            .expect("fallback compacted");
        let calls2 = spy_fb.seen.lock().unwrap();
        assert_eq!(calls2.len(), 2, "must fall back to truncated-JSON summarizer");
        assert!(calls2[1].0.starts_with("Summarize this coding session"));
        assert!(!calls2[1].2, "fallback call passes tools=None");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn microcompact_exempts_skill_and_artifact_readbacks() {
        let dir = std::env::temp_dir().join(format!("twig-micro-exempt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = Context::new(10_000, dir.clone()).with_microcompact(1, 100, 80);
        let big = "Z".repeat(600);
        let mut msgs = vec![
            json!({"role": "user", "content": "start"}),
            json!({
                "role": "assistant",
                "tool_calls": [
                    {"id": "c-skill", "function": {"name": "skill", "arguments": "{\"name\":\"rust\"}"}},
                    {"id": "c-art", "function": {"name": "read", "arguments": "{\"path\":\"artifact:plan\"}"}},
                    {"id": "c-file", "function": {"name": "read", "arguments": "{\"path\":\"src/lib.rs\"}"}},
                    {"id": "c-tail", "function": {"name": "read", "arguments": "{\"path\":\"src/main.rs\"}"}}
                ]
            }),
            json!({"role": "tool", "tool_call_id": "c-skill", "content": format!("SKILL_BODY {big}")}),
            json!({"role": "tool", "tool_call_id": "c-art", "content": format!("ARTIFACT_BODY {big}")}),
            json!({"role": "tool", "tool_call_id": "c-file", "content": format!("FILE_BODY {}", "X".repeat(1_200))}),
            json!({"role": "tool", "tool_call_id": "c-tail", "content": "RECENT_TAIL"}),
        ];
        let before = bytes(&msgs);
        let target = before - 500;
        let folded = ctx.microcompact(&mut msgs, target);
        assert_eq!(folded, 1, "only regular read should be microcompacted");
        assert!(msgs[2]["content"].as_str().unwrap().starts_with("SKILL_BODY"));
        assert!(msgs[3]["content"].as_str().unwrap().starts_with("ARTIFACT_BODY"));
        assert!(msgs[4]["content"].as_str().unwrap().contains("microcompacted"));
        assert_eq!(msgs[5]["content"].as_str().unwrap(), "RECENT_TAIL");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
