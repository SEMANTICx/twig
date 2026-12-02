//! Lightweight zero-dependency JSON Schema validator, auto-repair prompt builder,
//! Git `tree_oid` causal execution cache (`twig exec --cache`), and recursive descendant
//! session tree waiter (`twig session wait`) inspired by `bb`, `paseo`, and `herdr-core`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader};
#[cfg(unix)]
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::config::paths;

pub const MAX_REPAIR_ATTEMPTS: usize = 2;
const CAUSAL_CACHE_CAP: usize = 128;

/// Load a JSON Schema either from a file path or directly from an inline JSON string.
pub fn load_schema(raw_or_path: &str) -> Result<Value, String> {
    let trimmed = raw_or_path.trim();
    if trimmed.is_empty() {
        return Err("empty output schema".into());
    }
    if trimmed.starts_with('{') {
        return serde_json::from_str::<Value>(trimmed)
            .map_err(|e| format!("invalid inline --output-schema JSON: {e}"));
    }
    let path = Path::new(trimmed);
    let body = std::fs::read_to_string(path)
        .map_err(|e| format!("read --output-schema {}: {e}", path.display()))?;
    serde_json::from_str::<Value>(&body)
        .map_err(|e| format!("invalid JSON schema in {}: {e}", path.display()))
}

/// Extract a JSON value from either raw JSON text or a fenced ```` ```json ... ``` ```` block.
pub fn extract_json_value(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    let mut rest = trimmed;
    while let Some(idx) = rest.find("```") {
        let after = &rest[idx + 3..];
        let nl = after.find('\n').unwrap_or(0);
        let body_start = &after[nl..];
        if let Some(end) = body_start.find("```") {
            let candidate = body_start[..end].trim();
            if let Ok(v) = serde_json::from_str::<Value>(candidate) {
                return Ok(v);
            }
            rest = &body_start[end + 3..];
        } else {
            break;
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[s..=e]) {
                return Ok(v);
            }
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('['), trimmed.rfind(']')) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[s..=e]) {
                return Ok(v);
            }
        }
    }
    Err("response does not contain valid JSON".into())
}

/// Validate `instance` against a JSON Schema subset (`type`, `required`, `properties`,
/// `additionalProperties`, `items`, `enum`, `const`, `minLength`, `maxLength`,
/// `minimum`, `maximum`, `minItems`, `maxItems`, `anyOf`, `oneOf`).
pub fn validate(schema: &Value, instance: &Value) -> Vec<String> {
    let mut errs = Vec::new();
    validate_at(schema, instance, "$", &mut errs);
    errs
}

fn matches_type(ty: &str, v: &Value) -> bool {
    match ty {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        _ => true,
    }
}

fn validate_at(schema: &Value, val: &Value, path: &str, errs: &mut Vec<String>) {
    let Some(obj) = schema.as_object() else {
        return;
    };
    if let Some(expected) = obj.get("const") {
        if val != expected {
            errs.push(format!("{path}: expected constant {expected}"));
        }
    }
    if let Some(enum_arr) = obj.get("enum").and_then(Value::as_array) {
        if !enum_arr.iter().any(|cand| cand == val) {
            errs.push(format!("{path}: value must be one of {enum_arr:?}"));
        }
    }
    if let Some(ty) = obj.get("type") {
        let ok = match ty {
            Value::String(s) => matches_type(s, val),
            Value::Array(arr) => arr
                .iter()
                .filter_map(Value::as_str)
                .any(|s| matches_type(s, val)),
            _ => true,
        };
        if !ok {
            errs.push(format!("{path}: expected type {ty}"));
            return;
        }
    }
    if let Some(any_of) = obj.get("anyOf").and_then(Value::as_array) {
        if !any_of.iter().any(|sub| validate(sub, val).is_empty()) {
            errs.push(format!("{path}: did not match anyOf branches"));
        }
    }
    if let Some(one_of) = obj.get("oneOf").and_then(Value::as_array) {
        let hits = one_of.iter().filter(|sub| validate(sub, val).is_empty()).count();
        if hits != 1 {
            errs.push(format!("{path}: expected exactly 1 oneOf match, got {hits}"));
        }
    }
    if let Some(s) = val.as_str() {
        let len = s.chars().count();
        if let Some(min) = obj.get("minLength").and_then(Value::as_u64) {
            if (len as u64) < min {
                errs.push(format!("{path}: string length {len} < minLength {min}"));
            }
        }
        if let Some(max) = obj.get("maxLength").and_then(Value::as_u64) {
            if (len as u64) > max {
                errs.push(format!("{path}: string length {len} > maxLength {max}"));
            }
        }
    }
    if let Some(n) = val.as_f64() {
        if let Some(min) = obj.get("minimum").and_then(Value::as_f64) {
            if n < min {
                errs.push(format!("{path}: {n} < minimum {min}"));
            }
        }
        if let Some(max) = obj.get("maximum").and_then(Value::as_f64) {
            if n > max {
                errs.push(format!("{path}: {n} > maximum {max}"));
            }
        }
    }
    if let Some(map) = val.as_object() {
        if let Some(req) = obj.get("required").and_then(Value::as_array) {
            for key in req.iter().filter_map(Value::as_str) {
                if !map.contains_key(key) {
                    errs.push(format!("{path}: missing required property `{key}`"));
                }
            }
        }
        let props = obj.get("properties").and_then(Value::as_object);
        if let Some(props_map) = props {
            for (k, sub_schema) in props_map {
                if let Some(sub_val) = map.get(k) {
                    validate_at(sub_schema, sub_val, &format!("{path}.{k}"), errs);
                }
            }
        }
        if obj.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
            for k in map.keys() {
                if !props.is_some_and(|p| p.contains_key(k)) {
                    errs.push(format!("{path}: unexpected additional property `{k}`"));
                }
            }
        }
    }
    if let Some(arr) = val.as_array() {
        if let Some(min) = obj.get("minItems").and_then(Value::as_u64) {
            if (arr.len() as u64) < min {
                errs.push(format!("{path}: array length {} < minItems {min}", arr.len()));
            }
        }
        if let Some(max) = obj.get("maxItems").and_then(Value::as_u64) {
            if (arr.len() as u64) > max {
                errs.push(format!("{path}: array length {} > maxItems {max}", arr.len()));
            }
        }
        if let Some(item_schema) = obj.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                validate_at(item_schema, item, &format!("{path}[{idx}]"), errs);
            }
        }
    }
}

pub fn build_repair_prompt(schema: &Value, errors: &[String]) -> String {
    let bullet_list = errors
        .iter()
        .take(10)
        .map(|e| format!("- {e}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Your previous final response failed JSON Schema validation:\n{bullet_list}\n\n\
         Required JSON Schema:\n```json\n{}\n```\n\
         Reply ONLY with a single valid JSON document matching this schema (no extra commentary).",
        serde_json::to_string_pretty(schema).unwrap_or_else(|_| schema.to_string())
    )
}

/// Capture the current Git worktree `tree_oid` (including untracked non-ignored files)
/// without mutating `.git/index` or user refs.
pub fn capture_causal_tree_oid(worktree: &Path) -> Option<String> {
    super::git_ops::capture_worktree_snapshot(worktree)
}

pub struct CausalSpec<'a> {
    pub tree_oid: &'a str,
    pub role: &'a str,
    pub model: &'a str,
    pub effort: &'a str,
    pub read_only: bool,
    pub no_tools: bool,
    pub schema_json: &'a str,
    pub prompt: &'a str,
}

/// Compute a collision-resistant BLAKE3 causal cache key over worktree `tree_oid` and turn parameters.
pub fn compute_causal_key(spec: &CausalSpec<'_>) -> String {
    let mut h = blake3::Hasher::new();
    let mut push = |tag: &[u8], val: &[u8]| {
        h.update(tag);
        h.update(&(val.len() as u64).to_le_bytes());
        h.update(val);
    };
    push(b"tree", spec.tree_oid.as_bytes());
    push(b"role", spec.role.as_bytes());
    push(b"model", spec.model.as_bytes());
    push(b"effort", spec.effort.as_bytes());
    push(b"ro", &[u8::from(spec.read_only)]);
    push(b"notools", &[u8::from(spec.no_tools)]);
    push(b"schema", spec.schema_json.as_bytes());
    push(b"prompt", spec.prompt.as_bytes());
    h.finalize().to_hex().to_string()
}

fn causal_cache_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn lookup_causal_cache(key: &str) -> Option<Value> {
    lookup_causal_cache_in(&paths::state_dir().join("exec-causal-cache.json"), key)
}

pub fn store_causal_cache(key: &str, entry: &Value) {
    store_causal_cache_in(&paths::state_dir().join("exec-causal-cache.json"), key, entry);
}

fn lookup_causal_cache_in(cache_file: &Path, key: &str) -> Option<Value> {
    let _g = causal_cache_lock().lock().ok()?;
    let raw = std::fs::read_to_string(cache_file).ok()?;
    let arr = serde_json::from_str::<Vec<Value>>(&raw).ok()?;
    arr.into_iter()
        .find(|row| row["key"].as_str() == Some(key))
        .and_then(|row| row.get("entry").cloned())
}

fn store_causal_cache_in(cache_file: &Path, key: &str, entry: &Value) {
    let Ok(_g) = causal_cache_lock().lock() else {
        return;
    };
    let mut rows: Vec<Value> = std::fs::read_to_string(cache_file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    rows.retain(|r| r["key"].as_str() != Some(key));
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    rows.insert(0, json!({"key": key, "ts": ts, "entry": entry}));
    rows.truncate(CAUSAL_CACHE_CAP);
    let Some(parent) = cache_file.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);
    let tmp = parent.join(format!(
        ".exec-causal-cache-{}-{}.tmp",
        std::process::id(),
        ts
    ));
    let payload = serde_json::to_vec(&rows).unwrap_or_default();
    #[cfg(unix)]
    let write_ok = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| f.write_all(&payload).and_then(|()| f.flush()))
            .is_ok()
    };
    #[cfg(not(unix))]
    let write_ok = std::fs::write(&tmp, &payload).is_ok();
    if write_ok {
        let _ = std::fs::rename(&tmp, cache_file);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Wait until `<root_sid>` (and optionally all transitive descendant `parent_sid` subagent sessions)
/// settles, or return immediately if any node enters a human/parent-blocked state (`approval` / `awaiting_parent`).
pub fn wait_session_tree(root_sid: &str, recursive: bool, timeout: Duration) -> Result<Value, String> {
    wait_session_tree_in(&paths::state_dir(), root_sid, recursive, timeout)
}

fn scan_state_tree_nodes(state_root: &Path) -> HashMap<String, Value> {
    let mut dirs = vec![state_root.join("sessions")];
    for sub in ["subagents", "automation-sessions"] {
        if let Ok(entries) = std::fs::read_dir(state_root.join(sub)) {
            for e in entries.flatten() {
                if e.path().is_dir() {
                    dirs.push(e.path());
                }
            }
        }
    }
    let now = SystemTime::now();
    let mut map = HashMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                continue;
            }
            let Some(sid) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            if map.contains_key(&sid) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 {
                continue;
            }
            let Ok(file) = std::fs::File::open(&path) else {
                continue;
            };
            let rows: Vec<Value> = BufReader::new(file)
                .lines()
                .map_while(Result::ok)
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
                .collect();
            let snap = super::session::recover_session(&rows, None);
            let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
            let secs = now.duration_since(mtime).unwrap_or_default().as_secs();
            let is_locked = crate::record::Lease::is_locked(&path.with_extension("lock"));
            let mut unsettled = false;
            for r in rows.iter().rev() {
                match r["kind"].as_str().unwrap_or("") {
                    "turn.completed" => break,
                    "turn.snapshot" => {
                        unsettled = true;
                        break;
                    }
                    "message"
                        if r["message"]["role"] == "user"
                            && !super::session::is_synthetic_user_msg(&r["message"]) =>
                    {
                        unsettled = true;
                        break;
                    }
                    _ => {}
                }
            }
            let awaiting_parent = rows
                .iter()
                .rev()
                .find(|r| r["kind"] == "turn.completed")
                .is_some_and(|r| r["reason"] == "awaiting_parent");
            let status = if !snap.pending.is_empty() {
                "approval"
            } else if is_locked && unsettled && secs < 300 {
                "running"
            } else if awaiting_parent {
                "awaiting_parent"
            } else {
                "settled"
            };
            map.insert(
                sid.clone(),
                json!({
                    "sid": sid,
                    "parent_sid": snap.parent_sid,
                    "role": snap.role.unwrap_or_else(|| "code".into()),
                    "status": status,
                    "pending": snap.pending.len(),
                }),
            );
        }
    }
    map
}

fn wait_session_tree_in(
    state_root: &Path,
    root_sid: &str,
    recursive: bool,
    timeout: Duration,
) -> Result<Value, String> {
    let trimmed = root_sid.trim();
    if !paths::valid_session(trimmed) {
        return Err(format!("invalid session id {trimmed:?}"));
    }
    let deadline = Instant::now() + timeout;
    loop {
        let all = scan_state_tree_nodes(state_root);
        if !all.contains_key(trimmed) {
            return Err(format!("session {trimmed:?} not found"));
        }
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        let mut nodes = Vec::new();
        visited.insert(trimmed.to_owned());
        queue.push_back(trimmed.to_owned());
        while let Some(cur) = queue.pop_front() {
            if let Some(node) = all.get(&cur) {
                nodes.push(node.clone());
            }
            if recursive {
                let mut kids: Vec<String> = all
                    .values()
                    .filter(|n| n["parent_sid"].as_str() == Some(cur.as_str()))
                    .filter_map(|n| n["sid"].as_str().map(str::to_owned))
                    .collect();
                kids.sort();
                for k in kids {
                    if visited.insert(k.clone()) {
                        queue.push_back(k);
                    }
                }
            }
        }
        let any_blocked = nodes
            .iter()
            .any(|n| matches!(n["status"].as_str(), Some("approval" | "awaiting_parent")));
        if any_blocked {
            return Ok(json!({
                "sid": trimmed,
                "settled": false,
                "blocked": true,
                "reason": "blocked",
                "nodes": nodes,
            }));
        }
        let any_running = nodes.iter().any(|n| n["status"].as_str() == Some("running"));
        if !any_running {
            return Ok(json!({
                "sid": trimmed,
                "settled": true,
                "blocked": false,
                "reason": "completed",
                "nodes": nodes,
            }));
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(json!({
                "sid": trimmed,
                "settled": false,
                "blocked": false,
                "reason": "timeout",
                "nodes": nodes,
            }));
        }
        let sleep_dur = deadline
            .saturating_duration_since(now)
            .min(Duration::from_millis(120));
        std::thread::sleep(sleep_dur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_types_required_additional_props_and_extracts_fenced_json() {
        let schema = json!({
            "type": "object",
            "required": ["ok", "score", "tags"],
            "additionalProperties": false,
            "properties": {
                "ok": {"type": "boolean"},
                "score": {"type": "integer", "minimum": 0, "maximum": 100},
                "tags": {"type": "array", "minItems": 1, "items": {"type": "string", "minLength": 2}}
            }
        });
        let raw = "Here is the result:\n```json\n{\"ok\": true, \"score\": 95, \"tags\": [\"rust\"]}\n```";
        let val = extract_json_value(raw).unwrap();
        assert!(validate(&schema, &val).is_empty());

        let bad = json!({"ok": "yes", "score": 150, "tags": [], "extra": 1});
        let errs = validate(&schema, &bad);
        assert!(errs.len() >= 4, "{errs:?}");
        let prompt = build_repair_prompt(&schema, &errs);
        assert!(prompt.contains("unexpected additional property `extra`"));
    }

    #[test]
    fn causal_cache_hits_on_matching_tree_and_invalidates_on_tree_change() {
        let dir = std::env::temp_dir().join(format!("twig-causal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cache.json");
        let k1 = compute_causal_key(&CausalSpec {
            tree_oid: "aaaa1111",
            role: "scout",
            model: "gpt-test",
            effort: "medium",
            read_only: true,
            no_tools: false,
            schema_json: "",
            prompt: "count files",
        });
        let k2 = compute_causal_key(&CausalSpec {
            tree_oid: "bbbb2222",
            role: "scout",
            model: "gpt-test",
            effort: "medium",
            read_only: true,
            no_tools: false,
            schema_json: "",
            prompt: "count files",
        });
        assert_ne!(k1, k2);
        store_causal_cache_in(&file, &k1, &json!({"text": "42 files"}));
        assert_eq!(lookup_causal_cache_in(&file, &k1).unwrap()["text"], "42 files");
        assert!(lookup_causal_cache_in(&file, &k2).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wait_session_tree_discovers_descendants_and_short_circuits_on_blocked() {
        let dir = std::env::temp_dir().join(format!("twig-wait-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        std::fs::create_dir_all(dir.join("subagents/pool1")).unwrap();
        std::fs::write(
            dir.join("sessions/root1.jsonl"),
            concat!(
                "{\"kind\":\"session.meta\",\"worktree\":\"/tmp\"}\n",
                "{\"kind\":\"turn.completed\",\"reason\":\"final\"}\n"
            ),
        )
        .unwrap();
        std::fs::write(
            dir.join("subagents/pool1/child1.jsonl"),
            concat!(
                "{\"kind\":\"session.meta\",\"parent_sid\":\"root1\",\"role\":\"scout\"}\n",
                "{\"kind\":\"turn.completed\",\"reason\":\"awaiting_parent\"}\n"
            ),
        )
        .unwrap();
        let blocked = wait_session_tree_in(&dir, "root1", true, Duration::from_millis(50)).unwrap();
        assert_eq!(blocked["blocked"], true);
        assert_eq!(blocked["reason"], "blocked");
        assert_eq!(blocked["nodes"].as_array().unwrap().len(), 2);

        let non_rec = wait_session_tree_in(&dir, "root1", false, Duration::from_millis(50)).unwrap();
        assert_eq!(non_rec["settled"], true);
        assert_eq!(non_rec["reason"], "completed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
