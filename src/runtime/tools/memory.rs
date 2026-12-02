//! Two-tier L0/L1 agent memory with pure-Rust BM25 + exponential time-decay recall,
//! secret scrubbing, `supersedes` versioning, instant `tombstone` forgetting, and
//! anti-feedback-loop `dream` consolidation.
//!
//! Preserves 100% prompt-cache prefix stability (Hermes Frozen Snapshot): `save` and
//! `forget` append only to `.twig/memories.jsonl` or `<state_dir>/memories.jsonl` and
//! never mutate `system[0]` mid-session; `search` wraps facts in
//! `<memory_fact trust="reference_only">` to prevent memory prompt-injection.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;

const MAX_CONTENT_CHARS: usize = 1_200;
const MAX_DISTILLED_PREFS_CHARS: usize = 2_400;
const DISTILLED_HEADER: &str = "## Distilled Memory";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MemoryRow {
    #[serde(default)]
    op: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    target_id: Option<String>,
    #[serde(default)]
    scope: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    supersedes: Option<String>,
    #[serde(default)]
    provenance_sid: Option<String>,
    #[serde(default)]
    sids: Vec<String>,
    #[serde(default)]
    ts_ms: u64,
    #[serde(default)]
    status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    confidence: Option<String>,
}

/// Model-facing `memory` tool entrypoint (`save` | `search` | `list` | `forget` | `dream`).
pub fn invoke_tool(args: &Value, worktree: &Path, sid: Option<&str>) -> (String, i32) {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("search");
    match action {
        "save" => match save_entry(worktree, args, sid) {
            Ok(v) => (
                format!(
                    "memory saved: {} [scope={}, kind={}] — {}",
                    v["id"].as_str().unwrap_or(""),
                    v["scope"].as_str().unwrap_or("project"),
                    v["kind"].as_str().unwrap_or("observed"),
                    v["content"].as_str().unwrap_or("")
                ),
                0,
            ),
            Err(e) => (format!("memory save error: {e}"), 1),
        },
        "search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let scope = args.get("scope").and_then(Value::as_str).unwrap_or("all");
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| (n as usize).clamp(1, 20))
                .unwrap_or(6);
            match search_entries(worktree, query, scope, limit) {
                Ok(hits) if hits.is_empty() => {
                    (format!("no active memories matched {query:?}"), 0)
                }
                Ok(hits) => {
                    let blocks: Vec<String> = hits
                        .into_iter()
                        .map(|m| format_safe_fact(worktree, &m))
                        .collect();
                    (blocks.join("\n"), 0)
                }
                Err(e) => (format!("memory search error: {e}"), 1),
            }
        }
        "list" | "read" => {
            let scope = args.get("scope").and_then(Value::as_str).unwrap_or("all");
            let active = load_active_all(worktree, scope);
            let health = inspect_l0_health(worktree);
            if active.is_empty() {
                (
                    format!(
                        "0 active L1 memories (L0 rules: {} lines, healthy={})",
                        health["total_lines"], health["healthy"]
                    ),
                    0,
                )
            } else {
                let rows: Vec<String> = active
                    .iter()
                    .take(30)
                    .map(|m| format_safe_fact(worktree, m))
                    .collect();
                (
                    format!(
                        "[L1 active={} | L0 lines={} healthy={}]\n{}",
                        active.len(),
                        health["total_lines"],
                        health["healthy"],
                        rows.join("\n")
                    ),
                    0,
                )
            }
        }
        "forget" => {
            let Some(id) = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return ("invalid memory forget: `id` is required".into(), 1);
            };
            match forget_entry(worktree, id) {
                Ok(n) => (format!("tombstoned memory {id} ({n} ledger(s) updated)"), 0),
                Err(e) => (format!("memory forget error: {e}"), 1),
            }
        }
        "dream" => match dream_consolidate(worktree) {
            Ok(rep) => (
                serde_json::to_string_pretty(&rep).unwrap_or_else(|_| "dream completed".into()),
                0,
            ),
            Err(e) => (format!("memory dream error: {e}"), 1),
        },
        other => (
            format!("invalid memory action {other:?}; expected save, search, list, forget, or dream"),
            1,
        ),
    }
}

/// Web Cockpit `/api/memory` JSON dispatcher for inspecting L0 `<200`-line health,
/// searching/managing L1 entries, and triggering `dream` consolidation.
pub fn web_dispatch(worktree: &Path, body: &Value) -> Result<Value, String> {
    let action = body.get("action").and_then(Value::as_str).unwrap_or("list");
    match action {
        "save" => {
            let saved = save_entry(worktree, body, body.get("sid").and_then(Value::as_str))?;
            Ok(json!({
                "saved": saved,
                "entries": entries_to_json(worktree, &load_active_all(worktree, "all")),
                "l0_health": inspect_l0_health(worktree),
            }))
        }
        "forget" => {
            let id = body
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("id is required")?;
            let updated = forget_entry(worktree, id)?;
            Ok(json!({
                "tombstoned": id,
                "updated": updated,
                "entries": entries_to_json(worktree, &load_active_all(worktree, "all")),
                "l0_health": inspect_l0_health(worktree),
            }))
        }
        "dream" => {
            let report = dream_consolidate(worktree)?;
            Ok(json!({
                "dream": report,
                "entries": entries_to_json(worktree, &load_active_all(worktree, "all")),
                "l0_health": inspect_l0_health(worktree),
            }))
        }
        "search" => {
            let q = body.get("query").and_then(Value::as_str).unwrap_or("");
            let scope = body.get("scope").and_then(Value::as_str).unwrap_or("all");
            let hits = search_entries(worktree, q, scope, 20)?;
            Ok(json!({
                "entries": entries_to_json(worktree, &hits),
                "l0_health": inspect_l0_health(worktree),
            }))
        }
        _ => {
            let scope = body.get("scope").and_then(Value::as_str).unwrap_or("all");
            Ok(json!({
                "entries": entries_to_json(worktree, &load_active_all(worktree, scope)),
                "l0_health": inspect_l0_health(worktree),
            }))
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn writable_ledger_path(worktree: &Path, scope: &str) -> Result<PathBuf, String> {
    if scope == "global" {
        Ok(paths::state_dir().join("memories.jsonl"))
    } else {
        let (_, target) =
            crate::runtime::git_ops::resolve_writable_under(worktree, ".twig/memories.jsonl")?;
        Ok(target)
    }
}

fn ledger_path(worktree: &Path, scope: &str) -> PathBuf {
    if scope == "global" {
        paths::state_dir().join("memories.jsonl")
    } else {
        worktree.join(".twig").join("memories.jsonl")
    }
}

pub(crate) fn scrub_secrets(raw: &str) -> Result<String, String> {
    if raw.contains("-----BEGIN ") && raw.contains("PRIVATE KEY-----") {
        return Err("refused to store private key material in memory".into());
    }
    let mut tokens_out = Vec::new();
    for line in raw.lines() {
        let mut words = Vec::new();
        for w in line.split_whitespace() {
            let clean = w.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | '(' | ')' | '[' | ']'));
            let low = clean.to_ascii_lowercase();
            let looks_secret = ((clean.starts_with("sk-")
                || clean.starts_with("ghp_")
                || clean.starts_with("gho_")
                || clean.starts_with("github_pat_")
                || clean.starts_with("AKIA")
                || clean.starts_with("AIza")
                || clean.starts_with("xoxb-")
                || clean.starts_with("xoxp-"))
                && clean.len() >= 16)
                || low.starts_with("api_key=")
                || low.starts_with("apikey=")
                || low.starts_with("secret=")
                || low.starts_with("password=")
                || low.starts_with("token=");
            if looks_secret {
                if let Some((k, _)) = w.split_once('=') {
                    words.push(format!("{k}=[REDACTED_SECRET]"));
                } else {
                    words.push("[REDACTED_SECRET]".to_owned());
                }
            } else {
                words.push(w.to_owned());
            }
        }
        // Redact `Bearer <tok>` pairs
        let mut i = 0;
        while i + 1 < words.len() {
            if words[i].eq_ignore_ascii_case("bearer") && words[i + 1].len() >= 12 {
                words[i + 1] = "[REDACTED_SECRET]".into();
            }
            i += 1;
        }
        tokens_out.push(words.join(" "));
    }
    Ok(tokens_out.join(" ").trim().to_owned())
}

fn save_entry(worktree: &Path, args: &Value, sid: Option<&str>) -> Result<Value, String> {
    let raw_content = args
        .get("content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| s.chars().count() >= 4)
        .ok_or("content must contain at least 4 characters")?;
    let scrubbed = scrub_secrets(raw_content)?;
    let content: String = scrubbed.chars().take(MAX_CONTENT_CHARS).collect();
    let scope = match args.get("scope").and_then(Value::as_str).unwrap_or("project") {
        "global" => "global",
        _ => "project",
    };
    let kind = match args.get("kind").and_then(Value::as_str).unwrap_or("observed") {
        "explicit" => "explicit",
        "candidate" => "candidate",
        "papercut" => "papercut",
        _ => "observed",
    };
    let tags: Vec<String> = args
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .take(8)
        .collect();
    let supersedes = args
        .get("supersedes")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let source_file = args
        .get("source_file")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches("./").to_owned())
        .filter(|s| !s.is_empty() && !s.contains(".."));
    let source_hash = source_file
        .as_deref()
        .and_then(|sf| hash_source_file(worktree, sf));
    let confidence = args
        .get("confidence")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "verified" | "hypothesis"));
    let ts_ms = now_ms();
    let hash_hex = blake3::hash(format!("{ts_ms}:{scope}:{content}").as_bytes()).to_hex();
    let id = format!("m-{}", &hash_hex[..10]);
    let prov = sid.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let sids = prov.clone().into_iter().collect::<Vec<_>>();
    let row = MemoryRow {
        op: "save".into(),
        id: id.clone(),
        target_id: None,
        scope: scope.into(),
        kind: kind.into(),
        content: content.clone(),
        tags: tags.clone(),
        supersedes: supersedes.clone(),
        provenance_sid: prov,
        sids,
        ts_ms,
        status: Some("active".into()),
        source_file: source_file.clone(),
        source_hash: source_hash.clone(),
        confidence: confidence.clone(),
    };
    append_row(&writable_ledger_path(worktree, scope)?, &row)?;
    Ok(json!({
        "id": id,
        "scope": scope,
        "kind": kind,
        "content": content,
        "tags": tags,
        "supersedes": supersedes,
        "source_file": source_file,
        "source_hash": source_hash,
        "confidence": confidence,
        "ts_ms": ts_ms,
    }))
}

fn hash_source_file(worktree: &Path, rel: &str) -> Option<String> {
    let clean = rel.trim().trim_start_matches("./");
    if clean.is_empty() || clean.contains("..") {
        return None;
    }
    let bytes = fs::read(worktree.join(clean)).ok()?;
    Some(blake3::hash(&bytes).to_hex()[..16].to_owned())
}

fn is_entry_stale(worktree: &Path, m: &MemoryRow) -> bool {
    let (Some(sf), Some(sh)) = (&m.source_file, &m.source_hash) else {
        return false;
    };
    hash_source_file(worktree, sf).as_deref() != Some(sh.as_str())
}

/// Persist a structured `papercut` friction event into `.twig/memories.jsonl` (`kind = "papercut"`)
/// so `/evolve` and future sessions can retrieve and eliminate recurring repo friction.
pub fn record_papercut(worktree: &Path, args: &Value, sid: Option<&str>) -> Result<String, String> {
    let fields = ["component", "attempted", "expected", "actual", "recovery"];
    if !fields.iter().all(|f| {
        args[*f]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 4000)
    }) {
        return Err("invalid papercut: each required field must contain 1..4000 bytes".into());
    }
    let comp = args["component"].as_str().unwrap_or("").trim();
    let attempted = args["attempted"].as_str().unwrap_or("").trim();
    let actual = args["actual"].as_str().unwrap_or("").trim();
    let recovery = args["recovery"].as_str().unwrap_or("").trim();
    let summary = format!("[{comp}] attempted `{attempted}` -> `{actual}` | recovery: {recovery}");
    let mut save_args = json!({
        "kind": "papercut",
        "scope": "project",
        "content": summary,
        "tags": ["papercut", comp],
    });
    if let Some(sf) = args.get("source_file").and_then(Value::as_str) {
        save_args["source_file"] = json!(sf);
    }
    let _ = save_entry(worktree, &save_args, sid);
    Ok("papercut recorded".into())
}

/// Return active `kind == "papercut"` entries `(id, content)` for `/evolve` guard synthesis.
pub fn list_papercuts_for_evolve(worktree: &Path, focus_id: Option<&str>) -> Vec<(String, String)> {
    let focus = focus_id.map(str::trim).filter(|s| !s.is_empty());
    load_active_all(worktree, "project")
        .into_iter()
        .filter(|m| m.kind == "papercut" && focus.is_none_or(|fid| m.id == fid))
        .take(10)
        .map(|m| (m.id, m.content))
        .collect()
}

fn append_row(path: &Path, row: &MemoryRow) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create memory dir: {e}"))?;
    }
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("open {}: {e}", path.display()))?;
    let line = serde_json::to_string(row).map_err(|e| e.to_string())?;
    writeln!(f, "{line}").map_err(|e| format!("append {}: {e}", path.display()))
}

fn forget_entry(worktree: &Path, id: &str) -> Result<usize, String> {
    let mut touched = 0usize;
    let ts_ms = now_ms();
    for scope in ["project", "global"] {
        let p = ledger_path(worktree, scope);
        if p.is_file() {
            let raw = fs::read_to_string(&p).unwrap_or_default();
            if raw.contains(id) {
                let wp = writable_ledger_path(worktree, scope)?;
                let tomb = MemoryRow {
                    op: "tombstone".into(),
                    id: String::new(),
                    target_id: Some(id.to_owned()),
                    scope: scope.into(),
                    kind: String::new(),
                    content: String::new(),
                    tags: Vec::new(),
                    supersedes: None,
                    provenance_sid: None,
                    sids: Vec::new(),
                    ts_ms,
                    status: Some("tombstone".into()),
                    source_file: None,
                    source_hash: None,
                    confidence: None,
                };
                append_row(&wp, &tomb)?;
                touched += 1;
            }
        }
    }
    if touched == 0 {
        // Still record tombstone in project ledger so any pre-planned reference is blocked
        let tomb = MemoryRow {
            op: "tombstone".into(),
            id: String::new(),
            target_id: Some(id.to_owned()),
            scope: "project".into(),
            kind: String::new(),
            content: String::new(),
            tags: Vec::new(),
            supersedes: None,
            provenance_sid: None,
            sids: Vec::new(),
            ts_ms,
            status: Some("tombstone".into()),
            source_file: None,
            source_hash: None,
            confidence: None,
        };
        append_row(&writable_ledger_path(worktree, "project")?, &tomb)?;
        touched = 1;
    }
    Ok(touched)
}

fn load_active_scope(path: &Path, default_scope: &str) -> Vec<MemoryRow> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut tombstoned = HashSet::new();
    let mut superseded = HashSet::new();
    let mut entries: Vec<MemoryRow> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(mut r) = serde_json::from_str::<MemoryRow>(trimmed) else {
            continue;
        };
        if r.scope.is_empty() {
            r.scope = default_scope.to_owned();
        }
        if r.op == "tombstone" || r.status.as_deref() == Some("tombstone") {
            if let Some(tid) = r.target_id.take() {
                tombstoned.insert(tid);
            } else if !r.id.is_empty() {
                tombstoned.insert(r.id);
            }
            continue;
        }
        if r.status.as_deref() == Some("demoted") {
            continue;
        }
        if let Some(old_id) = &r.supersedes {
            superseded.insert(old_id.clone());
        }
        if r.sids.is_empty() {
            if let Some(s) = &r.provenance_sid {
                r.sids.push(s.clone());
            }
        }
        if !r.id.is_empty() && !r.content.is_empty() {
            entries.push(r);
        }
    }
    entries
        .into_iter()
        .filter(|r| !tombstoned.contains(&r.id) && !superseded.contains(&r.id))
        .collect()
}

fn load_active_all(worktree: &Path, scope: &str) -> Vec<MemoryRow> {
    let mut out = Vec::new();
    if scope != "global" {
        out.extend(load_active_scope(&ledger_path(worktree, "project"), "project"));
    }
    if scope != "project" {
        out.extend(load_active_scope(&ledger_path(worktree, "global"), "global"));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.ts_ms));
    out
}

fn tokenize_bm25(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut ascii_cur = String::new();
    let mut cjk_prev: Option<char> = None;
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            ascii_cur.push(ch.to_ascii_lowercase());
            cjk_prev = None;
        } else {
            if ascii_cur.len() >= 2 {
                out.push(std::mem::take(&mut ascii_cur));
            } else {
                ascii_cur.clear();
            }
            let code = ch as u32;
            let is_cjk = (0x4E00..=0x9FFF).contains(&code)
                || (0x3400..=0x4DBF).contains(&code)
                || (0x3040..=0x30FF).contains(&code)
                || (0xAC00..=0xD7AF).contains(&code);
            if is_cjk {
                out.push(ch.to_string());
                if let Some(prev) = cjk_prev {
                    out.push(format!("{prev}{ch}"));
                }
                cjk_prev = Some(ch);
            } else {
                cjk_prev = None;
            }
        }
    }
    if ascii_cur.len() >= 2 {
        out.push(ascii_cur);
    }
    out
}

fn search_entries(
    worktree: &Path,
    query: &str,
    scope: &str,
    limit: usize,
) -> Result<Vec<MemoryRow>, String> {
    let docs = load_active_all(worktree, scope);
    if query.trim().is_empty() || docs.is_empty() {
        return Ok(docs.into_iter().take(limit).collect());
    }
    let q_terms = tokenize_bm25(query);
    if q_terms.is_empty() {
        return Ok(docs.into_iter().take(limit).collect());
    }
    let n_docs = docs.len() as f64;
    let doc_tokens: Vec<Vec<String>> = docs
        .iter()
        .map(|m| tokenize_bm25(&format!("{} {}", m.content, m.tags.join(" "))))
        .collect();
    let avg_dl = (doc_tokens.iter().map(Vec::len).sum::<usize>() as f64 / n_docs).max(1.0);

    let mut df: HashMap<&str, usize> = HashMap::new();
    for q in &q_terms {
        let count = doc_tokens
            .iter()
            .filter(|toks| toks.iter().any(|t| t == q))
            .count();
        df.insert(q.as_str(), count);
    }

    let now = now_ms();
    let k1 = 1.5_f64;
    let b = 0.75_f64;
    let mut scored: Vec<(f64, MemoryRow)> = Vec::new();
    for (m, toks) in docs.into_iter().zip(doc_tokens) {
        let dl = toks.len() as f64;
        let mut score = 0.0_f64;
        for q in &q_terms {
            let tf = toks.iter().filter(|t| *t == q).count() as f64;
            if tf == 0.0 {
                continue;
            }
            let doc_freq = *df.get(q.as_str()).unwrap_or(&0) as f64;
            let idf = ((n_docs - doc_freq + 0.5) / (doc_freq + 0.5) + 1.0).ln();
            let denom = tf + k1 * (1.0 - b + b * (dl / avg_dl));
            score += idf * (tf * (k1 + 1.0)) / denom;
        }
        if score <= 0.0 {
            continue;
        }
        let age_days = (now.saturating_sub(m.ts_ms) as f64) / 86_400_000.0;
        let decay = 0.5_f64.powf(age_days / 90.0);
        let kind_boost = match m.kind.as_str() {
            "explicit" => 1.25,
            "candidate" => 0.82,
            _ => 1.0,
        };
        let conf_boost = match m.confidence.as_deref() {
            Some("verified") => 1.18,
            Some("hypothesis") => 0.85,
            _ => 1.0,
        };
        scored.push((score * decay * kind_boost * conf_boost, m));
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(scored.into_iter().take(limit).map(|(_, m)| m).collect())
}

fn dream_consolidate(worktree: &Path) -> Result<Value, String> {
    let proj_path = ledger_path(worktree, "project");
    let active = load_active_scope(&proj_path, "project");
    let now = now_ms();
    let mut by_norm: HashMap<String, MemoryRow> = HashMap::new();
    let mut deduped = 0usize;
    let mut demoted = 0usize;

    for mut m in active {
        let age_days = (now.saturating_sub(m.ts_ms) as f64) / 86_400_000.0;
        if m.kind == "candidate" && m.sids.len() <= 1 && age_days > 30.0 {
            m.status = Some("demoted".into());
            demoted += 1;
            continue;
        }
        let norm_key = m
            .content
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        if let Some(existing) = by_norm.get_mut(&norm_key) {
            deduped += 1;
            for s in m.sids {
                if !existing.sids.contains(&s) {
                    existing.sids.push(s);
                }
            }
            for t in m.tags {
                if !existing.tags.contains(&t) {
                    existing.tags.push(t);
                }
            }
            if m.kind == "explicit" {
                existing.kind = "explicit".into();
            }
            existing.ts_ms = existing.ts_ms.max(m.ts_ms);
        } else {
            by_norm.insert(norm_key, m);
        }
    }

    let mut consolidated: Vec<MemoryRow> = by_norm.into_values().collect();
    consolidated.sort_by_key(|a| std::cmp::Reverse(a.ts_ms));
    if !consolidated.is_empty() || proj_path.is_file() {
        let safe_proj = writable_ledger_path(worktree, "project")?;
        if let Some(parent) = safe_proj.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let tmp = safe_proj.with_extension("jsonl.tmp");
        let mut buf = String::new();
        for r in &consolidated {
            if let Ok(line) = serde_json::to_string(r) {
                buf.push_str(&line);
                buf.push('\n');
            }
        }
        fs::write(&tmp, buf).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &safe_proj).map_err(|e| e.to_string())?;
    }

    // Anti-feedback-loop promotion: only `explicit` OR entries independently observed across
    // >= 2 distinct `provenance_sid` sessions graduate into `.twig/preferences.md`.
    let promoted: Vec<&MemoryRow> = consolidated
        .iter()
        .filter(|m| m.kind == "explicit" || m.sids.len() >= 2)
        .take(16)
        .collect();
    let promoted_count = promoted.len();
    if promoted_count > 0 {
        sync_distilled_preferences(worktree, &promoted)?;
    }

    Ok(json!({
        "active_entries": consolidated.len(),
        "deduplicated": deduped,
        "demoted_candidates": demoted,
        "promoted_to_preferences": promoted_count,
        "l0_health": inspect_l0_health(worktree),
    }))
}

fn sync_distilled_preferences(worktree: &Path, promoted: &[&MemoryRow]) -> Result<(), String> {
    let (_, prefs_path) =
        crate::runtime::git_ops::resolve_writable_under(worktree, ".twig/preferences.md")?;
    if let Some(parent) = prefs_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let existing = fs::read_to_string(&prefs_path).unwrap_or_default();
    let base = match existing.find(DISTILLED_HEADER) {
        Some(idx) => existing[..idx].trim_end().to_owned(),
        None => existing.trim_end().to_owned(),
    };
    let mut section = format!("{DISTILLED_HEADER}\n");
    for m in promoted {
        let line = format!("- {}\n", m.content.replace('\n', " ").trim());
        if section.len() + line.len() > MAX_DISTILLED_PREFS_CHARS {
            break;
        }
        section.push_str(&line);
    }
    let next = if base.is_empty() {
        section
    } else {
        format!("{base}\n\n{section}")
    };
    fs::write(&prefs_path, next).map_err(|e| format!("write .twig/preferences.md: {e}"))
}

fn inspect_l0_health(worktree: &Path) -> Value {
    let mut files = Vec::new();
    let mut total_lines = 0usize;
    for rel in ["AGENTS.md", "CLAUDE.md", ".twig/preferences.md"] {
        let p = worktree.join(rel);
        if let Ok(text) = fs::read_to_string(&p) {
            let lines = text.lines().count();
            total_lines += lines;
            files.push(json!({
                "path": rel,
                "lines": lines,
                "over_200": lines > 200
            }));
        }
    }
    json!({
        "total_lines": total_lines,
        "healthy": total_lines <= 200,
        "target_max_lines": 200,
        "files": files,
    })
}

fn format_safe_fact(worktree: &Path, m: &MemoryRow) -> String {
    let escaped = m
        .content
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let tags = if m.tags.is_empty() {
        String::new()
    } else {
        format!(" tags={:?}", m.tags.join(","))
    };
    let stale = is_entry_stale(worktree, m);
    let src_attr = m
        .source_file
        .as_deref()
        .map(|sf| format!(" source_file={sf:?}"))
        .unwrap_or_default();
    let conf_attr = m
        .confidence
        .as_deref()
        .map(|c| format!(" confidence={c:?}"))
        .unwrap_or_default();
    let stale_attr = if stale { " stale=\"true\"" } else { "" };
    let stale_prefix = if stale {
        "[STALE: source_file modified since recorded - re-read file to verify] "
    } else {
        ""
    };
    format!(
        "<memory_fact trust=\"reference_only\" id={:?} scope={:?} kind={:?}{tags}{conf_attr}{src_attr}{stale_attr}>{stale_prefix}{escaped}</memory_fact>",
        m.id, m.scope, m.kind
    )
}

fn entries_to_json(worktree: &Path, rows: &[MemoryRow]) -> Vec<Value> {
    rows.iter()
        .map(|m| {
            json!({
                "id": m.id,
                "scope": m.scope,
                "kind": m.kind,
                "content": m.content,
                "tags": m.tags,
                "supersedes": m.supersedes,
                "confidence": m.confidence,
                "source_file": m.source_file,
                "stale": is_entry_stale(worktree, m),
                "sessions": m.sids.len(),
                "ts_ms": m.ts_ms,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn papercut_persists_and_source_file_hash_detects_stale_memories() {
        let dir = tmp_dir("stale");
        fs::write(dir.join("config.toml"), "port = 8080\n").unwrap();

        let pc = record_papercut(
            &dir,
            &json!({
                "component": "web",
                "attempted": "bind 8080",
                "expected": "listen ok",
                "actual": "address in use",
                "recovery": "pass --port 0",
                "source_file": "config.toml"
            }),
            Some("sid-p1"),
        )
        .unwrap();
        assert!(pc.starts_with("papercut recorded"));

        let (fresh_out, _) = invoke_tool(
            &json!({"action": "search", "query": "bind 8080", "scope": "project"}),
            &dir,
            None,
        );
        assert!(fresh_out.contains("kind=\"papercut\""));
        assert!(!fresh_out.contains("[STALE:"));

        // Modify referenced source file -> recall must flag [STALE]
        fs::write(dir.join("config.toml"), "port = 9090\n").unwrap();
        let (stale_out, _) = invoke_tool(
            &json!({"action": "search", "query": "bind 8080", "scope": "project"}),
            &dir,
            None,
        );
        assert!(stale_out.contains("stale=\"true\""));
        assert!(stale_out.contains("[STALE:"));
        let _ = fs::remove_dir_all(&dir);
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "twig-mem-{tag}-{}-{}",
            std::process::id(),
            now_ms()
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn memory_scrubs_secrets_ranks_bm25_supersedes_tombstones_and_dreams_safely() {
        let dir = tmp_dir("all");
        let (out1, code1) = invoke_tool(
            &json!({
                "action": "save",
                "kind": "observed",
                "content": "Use cargo nextest with token sk-1234567890abcdefghijklm in CI",
                "tags": ["ci", "rust"]
            }),
            &dir,
            Some("sid-1"),
        );
        assert_eq!(code1, 0);
        assert!(out1.contains("[REDACTED_SECRET]"));
        assert!(!out1.contains("sk-1234567890"));

        // Save an old entry, then supersede it
        let old = save_entry(
            &dir,
            &json!({"kind": "observed", "content": "Default web port is 3000"}),
            Some("sid-1"),
        )
        .unwrap();
        let old_id = old["id"].as_str().unwrap().to_owned();
        let new = save_entry(
            &dir,
            &json!({
                "kind": "explicit",
                "content": "Default web port is 4317 and uses Helix Mono",
                "supersedes": old_id
            }),
            Some("sid-2"),
        )
        .unwrap();
        let new_id = new["id"].as_str().unwrap().to_owned();

        let (search_out, sc) = invoke_tool(
            &json!({"action": "search", "query": "default web port", "scope": "project"}),
            &dir,
            None,
        );
        assert_eq!(sc, 0);
        assert!(search_out.contains("trust=\"reference_only\""));
        assert!(search_out.contains("4317"));
        assert!(!search_out.contains("3000"), "superseded fact must not surface");

        // Dream promotes explicit entry into .twig/preferences.md, NOT single-session observed
        let rep = dream_consolidate(&dir).unwrap();
        assert_eq!(rep["promoted_to_preferences"], 1);
        let prefs = fs::read_to_string(dir.join(".twig/preferences.md")).unwrap();
        assert!(prefs.contains("4317"));
        assert!(!prefs.contains("cargo nextest"), "single-session observed fact waits for 2nd session");

        // Tombstone immediately hides entry
        forget_entry(&dir, &new_id).unwrap();
        let after = search_entries(&dir, "4317", "project", 5).unwrap();
        assert!(after.is_empty());
    }
}
