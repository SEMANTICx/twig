//! OpenAI-compatible client pointed at magpie, role-routing configuration,
//! and local CLI runner bridges (`cli`).
//!
//! Strict DAG: `mod` (Provider) -> `{cli, stream}` -> `types`; `stub` -> `types`.

pub(crate) mod cli;
pub mod stream;
pub mod stub;
pub mod types;

use cli::is_cli_model;
pub use types::{
    estimate_call_usd, parse_reply, summarize_usage, Llm, Reply, ReplyExtras, Roles, ToolCall,
    Usage,
};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;
use crate::control::Control;

pub enum ConfigOp<'a> {
    RolesReport,
    ResetRoles,
    SetRole {
        role: &'a str,
        model: Option<&'a str>,
        effort: Option<&'a str>,
    },
    ResolveRole(&'a str),
    SaveModel(Option<&'a str>),
    SaveEffort(Option<&'a str>),
}
const DEFAULT_BASE: &str = "http://127.0.0.1:3425/v1";
const CANONICAL_ROLES: &[&str] = &["plan", "advisor", "code", "scout", "reviewer"];
const MAX_RETRIES: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RoleSpec {
    model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    effort: Option<String>,
}

pub(crate) fn is_retryable_status(code: u16) -> bool {
    matches!(code, 408 | 429 | 500 | 502 | 503 | 504)
}

pub struct Provider {
    base: String,
    key: String,
    roles: Roles,
    role_efforts: HashMap<String, String>,
    effort: Mutex<Option<String>>,
    workdir: Mutex<Option<std::path::PathBuf>>,
    fallbacks: Mutex<Vec<String>>,
    calls: AtomicU64,
    zero_token_unsupported: AtomicBool,
    max_tokens: AtomicU32,
    completion_tokens_models: Mutex<HashSet<String>>,
    no_cache_key_models: Mutex<HashSet<String>>,
    timeout: Duration,
}

fn parse_fallback_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if !out.iter().any(|x: &String| x == item) {
            out.push(item.to_owned());
        }
    }
    out
}

fn is_failover_error(err: &str) -> bool {
    if err.contains("cancelled") {
        return false;
    }
    err.contains("magpie unreachable")
        || err.contains("ended before finish_reason")
        || err.contains("HTTP 408")
        || err.contains("HTTP 429")
        || err.contains("HTTP 500")
        || err.contains("HTTP 502")
        || err.contains("HTTP 503")
        || err.contains("HTTP 504")
        || err.contains("timed out")
        || err.contains("overloaded")
        || err.contains("rate limit")
}

/// Returns `true` when `model` is a Claude API model whose 5-minute ephemeral KV prompt
/// cache benefits from OMP-style idle keep-alive pings (excludes `cli:*` subprocesses).
pub fn is_claude_cacheable_model(model: &str) -> bool {
    let trimmed = model.trim();
    if is_cli_model(trimmed) {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    low.contains("claude") || low.contains("opus") || low.contains("sonnet") || low.contains("haiku")
}

pub fn normalize_effort(raw: &str) -> Result<Option<String>, String> {
    match raw.trim().to_lowercase().as_str() {
        "" | "off" | "none" | "default" | "reset" => Ok(None),
        "ultrathink" => Ok(Some("max".to_owned())),
        level @ ("low" | "medium" | "high" | "xhigh" | "max" | "ultra") => {
            Ok(Some(level.to_owned()))
        }
        other => Err(format!(
            "invalid effort {other:?}; expected off, low, medium, high, xhigh, max, or ultra"
        )),
    }
}

fn canonicalize_role_name(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        "plan" | "planner" | "operator" => Some("plan"),
        "advisor" | "oracle" | "council" => Some("advisor"),
        "code" | "coder" | "worker" | "test" => Some("code"),
        "scout" | "filter" | "explore" => Some("scout"),
        "reviewer" | "review" | "judge" => Some("reviewer"),
        "vision" | "gui" | "computer" => Some("vision"),
        _ => None,
    }
}

/// Apply an optional precision floor on OpenRouter (strict host match) including `"unknown"`
/// so proprietary closed-weight endpoints are never rejected, unless `TWIG_OPENROUTER_ANY_QUANT=1`.
fn apply_openrouter_precision_floor(base: &str, payload: &mut Value) {
    let host = base
        .trim()
        .strip_prefix("https://")
        .or_else(|| base.trim().strip_prefix("http://"))
        .unwrap_or("")
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_or = host == "openrouter.ai" || host.ends_with(".openrouter.ai");
    if is_or
        && std::env::var("TWIG_OPENROUTER_ANY_QUANT").ok().as_deref() != Some("1")
        && payload.get("provider").is_none()
    {
        payload["provider"] =
            json!({"quantizations": ["fp8", "fp16", "bf16", "fp32", "unknown"]});
    }
}

fn apply_max_tokens(payload: &mut Value, max_tokens: u32, use_completion_key: bool) {
    if max_tokens > 0 {
        let key = if use_completion_key {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        payload[key] = json!(max_tokens);
    }
}

fn is_completion_tokens_param_rejection(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    low.contains("max_completion_tokens")
        && (low.contains("unsupported")
            || low.contains("unknown")
            || low.contains("unrecognized")
            || low.contains("instead")
            || low.contains("not supported"))
}

fn is_max_tokens_param_rejection(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    (low.contains("max_tokens") || low.contains("max_completion_tokens"))
        && (low.contains("unsupported")
            || low.contains("unknown")
            || low.contains("unrecognized")
            || low.contains("not supported")
            || low.contains("invalid"))
}

fn resolve_default_max_tokens() -> u32 {
    if let Ok(raw) = std::env::var("TWIG_MAX_TOKENS") {
        if let Ok(v) = raw.trim().parse::<u32>() {
            if v == 0 || (256..=262_144).contains(&v) {
                return v;
            }
        }
    }
    crate::config::HarnessConfig::resolve()
        .map(|(c, _)| c.max_tokens)
        .unwrap_or(crate::config::DEFAULT_MAX_TOKENS)
}

fn roles_path() -> std::path::PathBuf {
    paths::config_dir().join("roles.json")
}

fn parse_role_entry(v: &Value) -> Option<RoleSpec> {
    if let Some(m) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(RoleSpec {
            model: m.to_owned(),
            effort: None,
        });
    }
    let m = v
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let effort = v
        .get("effort")
        .and_then(Value::as_str)
        .and_then(|e| normalize_effort(e).ok().flatten());
    Some(RoleSpec {
        model: m.to_owned(),
        effort,
    })
}

fn write_optional_file(path: &std::path::Path, value: Option<&str>) -> Result<(), String> {
    match value.map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(path, format!("{v}\n")).map_err(|e| e.to_string())
        }
        None => {
            if path.exists() {
                std::fs::remove_file(path).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }
}

fn read_saved_effort() -> Option<String> {
    let text = std::fs::read_to_string(paths::state_dir().join("effort.txt")).ok()?;
    normalize_effort(&text).ok().flatten()
}

fn load_role_specs() -> BTreeMap<String, RoleSpec> {
    let Ok(text) = std::fs::read_to_string(roles_path()) else {
        return BTreeMap::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        if let (Some(canon), Some(spec)) = (canonicalize_role_name(&k), parse_role_entry(&v)) {
            out.insert(canon.to_owned(), spec);
        }
    }
    out
}

fn update_role_spec(
    role: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<BTreeMap<String, RoleSpec>, String> {
    let canon = canonicalize_role_name(role).ok_or_else(|| {
        format!(
            "unknown role {role:?}; expected one of: {}",
            CANONICAL_ROLES.join(", ")
        )
    })?;
    let mut specs = load_role_specs();
    match model.map(str::trim) {
        None | Some("") | Some("reset") | Some("default") => {
            specs.remove(canon);
        }
        Some(m) => {
            let eff = match effort {
                Some(raw) => normalize_effort(raw)?,
                None => specs.get(canon).and_then(|s| s.effort.clone()),
            };
            specs.insert(
                canon.to_owned(),
                RoleSpec {
                    model: m.to_owned(),
                    effort: eff,
                },
            );
        }
    }
    let path = roles_path();
    if specs.is_empty() {
        write_optional_file(&path, None)?;
    } else {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(&specs).map_err(|e| e.to_string())?;
        std::fs::write(&path, format!("{body}\n")).map_err(|e| e.to_string())?;
    }
    Ok(specs)
}

fn build_roles_report() -> Value {
    let fresh = Provider::new();
    let saved = load_role_specs();
    let fallback_eff = fresh.effort();
    let mut rows_json = Vec::new();
    let mut lines = Vec::new();
    lines.push(
        "Role routing (`~/.config/twig/roles.json` · `/roles <role> <model> [effort]`):".to_owned(),
    );
    for &role in CANONICAL_ROLES {
        let model = fresh.roles().get(role).to_owned();
        let effort = fresh
            .role_effort(role)
            .or_else(|| fallback_eff.clone())
            .unwrap_or_else(|| "off".into());
        let source = if std::env::var_os("TWIG_MODEL").is_some() {
            "env TWIG_MODEL"
        } else if std::env::var_os("TWIG_ROLES").is_some() {
            "env TWIG_ROLES"
        } else if saved.contains_key(role) {
            "roles.json"
        } else if Provider::saved_model().is_some() {
            "model.txt"
        } else {
            "default"
        };
        rows_json.push(json!({
            "role": role,
            "model": model,
            "effort": effort,
            "source": source,
        }));
        lines.push(format!(
            "  {role:<10} {model:<32} effort:{effort:<6} ({source})"
        ));
    }
    json!({
        "roles": rows_json,
        "report": lines.join("\n"),
    })
}

impl Provider {
    pub fn new() -> Self {
        let base = std::env::var("TWIG_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE.to_string());
        let key = std::env::var("TWIG_API_KEY").unwrap_or_else(|_| "magpie".to_string());
        let env_model = std::env::var("TWIG_MODEL").ok().filter(|s| !s.trim().is_empty());
        let env_roles = std::env::var("TWIG_ROLES").ok().filter(|s| !s.trim().is_empty());

        let mut roles = Roles::default();
        let mut role_efforts = HashMap::new();

        if env_model.is_none() {
            if let Some(saved) = Self::saved_model() {
                for role in ["filter", "plan", "advisor", "code", "scout", "reviewer", "judge"] {
                    roles.0.insert(role.into(), saved.clone());
                }
            }
            for (role, spec) in load_role_specs() {
                roles.0.insert(role.clone(), spec.model.clone());
                if role == "scout" {
                    roles.0.insert("filter".into(), spec.model.clone());
                } else if role == "reviewer" {
                    roles.0.insert("judge".into(), spec.model.clone());
                }
                if let Some(eff) = spec.effort {
                    role_efforts.insert(role, eff);
                }
            }
        }

        if let Some(raw) = env_roles {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                for (k, v) in map {
                    if let Some(s) = v.as_str() {
                        roles.0.insert(k, s.to_owned());
                    } else if let Some(m) = v.get("model").and_then(Value::as_str) {
                        roles.0.insert(k.clone(), m.to_owned());
                        if let Some(e) = v
                            .get("effort")
                            .and_then(Value::as_str)
                            .and_then(|x| normalize_effort(x).ok().flatten())
                        {
                            role_efforts.insert(k, e);
                        }
                    }
                }
            }
        }

        let effort = std::env::var("TWIG_EFFORT")
            .ok()
            .and_then(|v| normalize_effort(&v).ok().flatten())
            .or_else(read_saved_effort);
        let fallbacks = std::env::var("TWIG_FALLBACK_MODELS")
            .ok()
            .map(|v| parse_fallback_list(&v))
            .unwrap_or_default();
        Self {
            base: base.trim_end_matches('/').to_string(),
            key,
            roles,
            role_efforts,
            effort: Mutex::new(effort),
            workdir: Mutex::new(None),
            fallbacks: Mutex::new(fallbacks),
            calls: AtomicU64::new(0),
            zero_token_unsupported: AtomicBool::new(false),
            max_tokens: AtomicU32::new(resolve_default_max_tokens()),
            completion_tokens_models: Mutex::new(HashSet::new()),
            no_cache_key_models: Mutex::new(HashSet::new()),
            timeout: Duration::from_secs(600),
        }
    }

    pub fn saved_model() -> Option<String> {
        let text = std::fs::read_to_string(paths::state_dir().join("model.txt")).ok()?;
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// Typed configuration façade for persisted default model, reasoning effort, and role routing.
    pub fn apply_config(op: ConfigOp<'_>) -> Result<Value, String> {
        match op {
            ConfigOp::RolesReport => Ok(build_roles_report()),
            ConfigOp::ResetRoles => {
                write_optional_file(&roles_path(), None)?;
                Ok(build_roles_report())
            }
            ConfigOp::SetRole {
                role,
                model,
                effort,
            } => {
                update_role_spec(role, model, effort)?;
                Ok(build_roles_report())
            }
            ConfigOp::ResolveRole(role) => {
                let specs = load_role_specs();
                let canon = canonicalize_role_name(role).unwrap_or(role);
                let pinned = specs.get(canon);
                Ok(json!({
                    "model": pinned.map(|s| s.model.clone()),
                    "effort": pinned.and_then(|s| s.effort.clone()),
                }))
            }
            ConfigOp::SaveModel(model) => {
                write_optional_file(&paths::state_dir().join("model.txt"), model)?;
                Ok(json!({"ok": true}))
            }
            ConfigOp::SaveEffort(effort) => {
                write_optional_file(&paths::state_dir().join("effort.txt"), effort)?;
                Ok(json!({"ok": true}))
            }
        }
    }

    /// Query `{base}/models` for full model & provider metadata (`provider`, `display_name`,
    /// `context_window`, `reasoning_levels`, `pricing`).
    pub fn list_model_catalog(&self) -> Result<Vec<Value>, String> {
        let response = ureq::get(&format!("{}/models", self.base))
            .set("Authorization", &format!("Bearer {}", self.key))
            .timeout(Duration::from_secs(3))
            .call();
        let text = match response {
            Ok(r) => r.into_string().map_err(|e| format!("read models: {e}"))?,
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                let snippet: String = body.chars().take(200).collect();
                return Err(format!("magpie HTTP {code}: {snippet}"));
            }
            Err(e) => return Err(format!("magpie unreachable at {}: {e}", self.base)),
        };
        let body: Value =
            serde_json::from_str(&text).map_err(|e| format!("models JSON: {e}"))?;
        let mut out = Vec::new();
        for m in body["data"].as_array().into_iter().flatten() {
            let Some(id) = m["id"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let provider = m["owned_by"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| id.split_once('/').map(|(p, _)| p))
                .unwrap_or("gateway");
            let display_name = m["display_name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| id.rsplit('/').next().unwrap_or(id));
            let ctx_win = m["context_window"]
                .as_u64()
                .or_else(|| m["context_length"].as_u64())
                .or_else(|| m["max_input_tokens"].as_u64())
                .unwrap_or(200_000);
            let max_out = m["max_output_tokens"].as_u64().unwrap_or(32_000);
            let mut levels: Vec<String> = m["reasoning_levels"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|s| *s != "none")
                .map(str::to_owned)
                .collect();
            if levels.is_empty() {
                levels = m["supported_reasoning_levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x["effort"].as_str())
                    .filter(|s| *s != "none")
                    .map(str::to_owned)
                    .collect();
            }
            out.push(json!({
                "id": id,
                "provider": provider,
                "display_name": display_name,
                "context_window": ctx_win,
                "max_output_tokens": max_out,
                "reasoning_levels": levels,
                "pricing": m.get("pricing").cloned().unwrap_or(Value::Null),
            }));
        }
        out.sort_by(|a, b| {
            a["id"]
                .as_str()
                .unwrap_or("")
                .cmp(b["id"].as_str().unwrap_or(""))
        });
        out.dedup_by(|a, b| a["id"] == b["id"]);
        Ok(out)
    }

    /// Query `{base}/models` on magpie (or any OpenAI-compatible gateway) for `/model` picker.
    pub fn list_models(&self) -> Result<Vec<String>, String> {
        Ok(self
            .list_model_catalog()?
            .into_iter()
            .filter_map(|m| m["id"].as_str().map(str::to_owned))
            .collect())
    }

    pub fn with_base(base: impl Into<String>) -> Self {
        let mut p = Self::new();
        p.base = base.into().trim_end_matches('/').to_string();
        p
    }

    pub fn base(&self) -> &str {
        &self.base
    }
}

fn is_openai_cache_key_model(model: &str) -> bool {
    let trimmed = model.trim();
    if is_cli_model(trimmed) || std::env::var("TWIG_NO_CACHE_KEY").ok().as_deref() == Some("1") {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    low.contains("gpt-")
        || low.starts_with("o1")
        || low.starts_with("o3")
        || low.starts_with("o4")
        || low.contains("/o1")
        || low.contains("/o3")
        || low.contains("/o4")
}

fn derive_prompt_cache_key(cand: &str, system: &str, msgs: &[Value]) -> Option<String> {
    if !is_openai_cache_key_model(cand) {
        return None;
    }
    let mut h = blake3::Hasher::new();
    h.update(b"twig-cache-key-v1:");
    if let Ok(sid) = std::env::var("TWIG_SESSION_ID") {
        if !sid.trim().is_empty() {
            h.update(sid.trim().as_bytes());
            return Some(format!("twig-{}", &h.finalize().to_hex()[..24]));
        }
    }
    h.update(system.as_bytes());
    if let Some(first_user) = msgs.iter().find(|m| m["role"].as_str() == Some("user")) {
        h.update(first_user.to_string().as_bytes());
    }
    Some(format!("twig-{}", &h.finalize().to_hex()[..24]))
}

/// Cross-vendor & mid-session wire hygiene (`FreeHand` `providers.py::sendable` style):
/// 1. Strips internal `"synthetic"` markers and foreign/unsigned reasoning fields when switching
///    between Claude, OpenAI, and Gemini mid-session.
/// 2. Repairs tool-call / tool-result pairing: drops orphan `"tool"` results and synthesizes
///    `"[interrupted or omitted]"` outputs for dangling `assistant.tool_calls` IDs.
fn mistral_tool_id(raw: &str) -> String {
    if raw.len() == 9 && raw.chars().all(|c| c.is_ascii_alphanumeric()) {
        return raw.to_owned();
    }
    const ALNUM: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let h = blake3::hash(raw.as_bytes());
    h.as_bytes()[..9].iter().map(|b| ALNUM[(*b as usize) % 62] as char).collect()
}

pub(crate) fn clean_api_messages_for_model(
    cand: &str,
    system: &str,
    messages: &[Value],
) -> Vec<Value> {
    let low = cand.trim().to_ascii_lowercase();
    let is_claude = is_claude_cacheable_model(cand);
    let is_gemini = low.contains("gemini");
    let is_mistral = low.contains("mistral") || low.contains("codestral") || low.contains("ministral") || low.contains("pixtral");
    let map_cid = |id: &str| if is_mistral { mistral_tool_id(id) } else { id.to_owned() };
    let mut msgs = Vec::with_capacity(messages.len() + 2);
    msgs.push(json!({"role": "system", "content": system}));

    let mut open_calls: Vec<String> = Vec::new();
    let mut fulfilled: HashSet<String> = HashSet::new();
    let flush_unfulfilled = |out: &mut Vec<Value>, open: &mut Vec<String>, done: &mut HashSet<String>| {
        for cid in open.drain(..) {
            if !done.contains(&cid) {
                out.push(json!({
                    "role": "tool",
                    "tool_call_id": cid,
                    "content": "[interrupted or omitted]"
                }));
            }
        }
        done.clear();
    };

    for raw_m in messages {
        let role = raw_m["role"].as_str().unwrap_or("");
        if role == "tool" {
            let raw_cid = raw_m["tool_call_id"].as_str().unwrap_or("");
            let cid = map_cid(raw_cid);
            if raw_cid.is_empty() || !open_calls.iter().any(|x| x == &cid) || !fulfilled.insert(cid.clone()) {
                continue;
            }
            let mut c = raw_m.clone();
            if let Some(obj) = c.as_object_mut() {
                obj.remove("synthetic");
                if is_mistral {
                    obj.insert("tool_call_id".into(), json!(cid));
                }
            }
            msgs.push(c);
            continue;
        }
        if !open_calls.is_empty() {
            flush_unfulfilled(&mut msgs, &mut open_calls, &mut fulfilled);
        }
        let mut c = raw_m.clone();
        if let Some(obj) = c.as_object_mut() {
            obj.remove("synthetic");
            if role == "assistant" {
                if !is_claude {
                    obj.remove("thinking_blocks");
                    obj.remove("redacted_thinking");
                } else if let Some(arr) = obj.get_mut("thinking_blocks").and_then(Value::as_array_mut) {
                    arr.retain(|b| b["signature"].as_str().is_some_and(|s| !s.is_empty()));
                    if arr.is_empty() {
                        obj.remove("thinking_blocks");
                    }
                }
                if !is_gemini {
                    obj.remove("thought_signature");
                    if let Some(tcs) = obj.get_mut("tool_calls").and_then(Value::as_array_mut) {
                        for tc in tcs.iter_mut() {
                            if let Some(tobj) = tc.as_object_mut() {
                                tobj.remove("thought_signature");
                            }
                        }
                    }
                }
                if is_mistral {
                    if let Some(tcs) = obj.get_mut("tool_calls").and_then(Value::as_array_mut) {
                        for tc in tcs.iter_mut() {
                            if let Some(id) = tc["id"].as_str().map(str::to_owned) {
                                tc["id"] = json!(map_cid(&id));
                            }
                        }
                    }
                }
                if let Some(tcs) = obj.get("tool_calls").and_then(Value::as_array) {
                    for tc in tcs {
                        if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
                            if !open_calls.iter().any(|x| x == id) {
                                open_calls.push(id.to_owned());
                            }
                        }
                    }
                }
            }
        }
        msgs.push(c);
    }
    if !open_calls.is_empty() {
        flush_unfulfilled(&mut msgs, &mut open_calls, &mut fulfilled);
    }
    msgs
}

/// Content-addressed wire request recorder (`FreeHand` `calltrace.py` style):
/// Opt-in via `TWIG_CALLTRACE=1` or `TWIG_CALLTRACE_DIR=/path`. Stores unmarked items once in
/// `blobs.jsonl` outside the workspace and logs per-call hash lists + `cache_points` in `requests.jsonl`.
fn record_wire_calltrace(cand: &str, unmarked_msgs: &[Value], wire_msgs: &[Value]) {
    let dir = if let Ok(custom) = std::env::var("TWIG_CALLTRACE_DIR") {
        if custom.trim().is_empty() {
            return;
        }
        std::path::PathBuf::from(custom)
    } else if std::env::var("TWIG_CALLTRACE").ok().as_deref() == Some("1") {
        let sid = std::env::var("TWIG_SESSION_ID")
            .ok()
            .filter(|s| paths::valid_session(s))
            .unwrap_or_else(|| "default".into());
        paths::state_dir().join("traces").join(sid)
    } else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    static SEEN_BLOBS: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    let seen = SEEN_BLOBS.get_or_init(|| Mutex::new(HashSet::new()));
    let blobs_path = dir.join("blobs.jsonl");
    let mut msg_hashes = Vec::with_capacity(unmarked_msgs.len());
    let mut new_blob_lines = String::new();
    for item in unmarked_msgs {
        let raw = item.to_string();
        let h = blake3::hash(raw.as_bytes()).to_hex()[..32].to_owned();
        let is_new = seen.lock().ok().is_some_and(|mut s| s.insert(h.clone()));
        if is_new {
            new_blob_lines.push_str(&json!({"hash": h, "item": item}).to_string());
            new_blob_lines.push('\n');
        }
        msg_hashes.push(h);
    }
    if !new_blob_lines.is_empty() {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&blobs_path)
        {
            let _ = std::io::Write::write_all(&mut f, new_blob_lines.as_bytes());
        }
    }
    let cache_points: Vec<usize> = wire_msgs
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            m["content"]
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p.get("cache_control").is_some()))
                .then_some(i)
        })
        .collect();
    let ts_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("requests.jsonl"))
    {
        let rec = json!({"ts": ts_ms, "model": cand, "msg_hashes": msg_hashes, "cache_points": cache_points});
        let _ = std::io::Write::write_all(&mut f, format!("{rec}\n").as_bytes());
    }
}

/// Place up to 3 sliding `cache_control: {"type": "ephemeral"}` breakpoints (system + last 2
/// non-assistant turn boundaries) for Claude models so tail edits preserve prefix KV-cache hits.
fn with_claude_cache_breakpoints(base_msgs: &[Value], enabled: bool) -> Vec<Value> {
    if !enabled || std::env::var("TWIG_NO_CACHE_CONTROL").ok().as_deref() == Some("1") {
        return base_msgs.to_vec();
    }
    let mut out = base_msgs.to_vec();
    let mut marks = Vec::with_capacity(3);
    if out.first().and_then(|m| m["content"].as_str()).is_some_and(|s| s.len() >= 256) {
        marks.push(0usize);
    }
    let mut tail_picks = Vec::with_capacity(2);
    for idx in (1..out.len()).rev() {
        let role = out[idx]["role"].as_str().unwrap_or("");
        if matches!(role, "user" | "tool")
            && out[idx]["content"].as_str().is_some_and(|s| s.len() >= 128)
        {
            tail_picks.push(idx);
            if tail_picks.len() == 2 {
                break;
            }
        }
    }
    marks.extend(tail_picks);
    for idx in marks {
        if let Some(txt) = out[idx]["content"].as_str().map(str::to_owned) {
            out[idx]["content"] = json!([{
                "type": "text",
                "text": txt,
                "cache_control": {"type": "ephemeral"}
            }]);
        }
    }
    out
}

fn step_down_effort(cur: &str) -> Option<&'static str> {
    match cur {
        "ultra" | "max" => Some("xhigh"),
        "xhigh" => Some("high"),
        _ => None,
    }
}

impl Default for Provider {
    fn default() -> Self {
        Self::new()
    }
}

impl Llm for Provider {
    fn roles(&self) -> &Roles {
        &self.roles
    }

    fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    fn effort(&self) -> Option<String> {
        self.effort.lock().ok().and_then(|e| e.clone())
    }

    fn role_effort(&self, role: &str) -> Option<String> {
        let canon = canonicalize_role_name(role).unwrap_or(role);
        self.role_efforts
            .get(canon)
            .or_else(|| self.role_efforts.get(role))
            .cloned()
    }

    fn set_effort(&self, effort: Option<&str>) {
        if let Ok(mut guard) = self.effort.lock() {
            *guard = effort.map(str::to_owned);
        }
    }

    fn set_workdir(&self, dir: &std::path::Path) {
        if let Ok(mut guard) = self.workdir.lock() {
            *guard = Some(dir.to_path_buf());
        }
        if std::env::var_os("TWIG_FALLBACK_MODELS").is_none() {
            let empty = self.fallbacks.lock().ok().is_some_and(|g| g.is_empty());
            if empty {
                if let Ok(raw) = std::fs::read_to_string(dir.join(".twig/project.json")) {
                    if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                        let parsed = match v.get("fallback_models") {
                            Some(Value::String(s)) => parse_fallback_list(s),
                            Some(Value::Array(arr)) => arr
                                .iter()
                                .filter_map(Value::as_str)
                                .flat_map(parse_fallback_list)
                                .collect(),
                            _ => Vec::new(),
                        };
                        if !parsed.is_empty() {
                            self.set_fallbacks(&parsed);
                        }
                    }
                }
            }
        }
    }

    fn set_max_tokens(&self, max_tokens: u32) {
        self.max_tokens.store(max_tokens, Ordering::Relaxed);
    }

    fn set_fallbacks(&self, models: &[String]) {
        if let Ok(mut guard) = self.fallbacks.lock() {
            *guard = models
                .iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }

    fn complete(
        &self,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: Option<&Value>,
    ) -> Result<Reply, String> {
        let mut candidates = vec![model.to_owned()];
        if let Ok(fbs) = self.fallbacks.lock() {
            for fb in fbs.iter() {
                if !candidates.iter().any(|c| c == fb) {
                    candidates.push(fb.clone());
                }
            }
        }
        let max_retries = if candidates.len() > 1 { 0 } else { MAX_RETRIES };
        let wdir = self.workdir.lock().ok().and_then(|g| g.clone());
        let eff = self.effort();

        for (idx, cand) in candidates.iter().enumerate() {
            let msgs = clean_api_messages_for_model(cand, system, messages);
            let res: Result<Reply, String> = if is_cli_model(cand) {
                self.calls.fetch_add(1, Ordering::Relaxed);
                cli::complete(
                    cand,
                    system,
                    messages,
                    tools,
                    wdir.as_deref(),
                    eff.as_deref(),
                    self.timeout,
                    None,
                    None,
                )
            } else {
                let mut cur_eff = eff.clone();
                let mut use_or_floor = true;
                let mut use_cache_ctrl = is_claude_cacheable_model(cand);
                let mut cache_key = if self.no_cache_key_models.lock().map(|s| s.contains(cand)).unwrap_or(false) {
                    None
                } else {
                    derive_prompt_cache_key(cand, system, &msgs)
                };
                let mut cur_max_tok = self.max_tokens.load(Ordering::Relaxed);
                let mut use_completion_key = self
                    .completion_tokens_models
                    .lock()
                    .map(|s| s.contains(cand))
                    .unwrap_or(false);
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(15).min(self.timeout))
                    .timeout_write(Duration::from_secs(30).min(self.timeout))
                    .timeout_read(self.timeout)
                    .build();
                self.calls.fetch_add(1, Ordering::Relaxed);
                let text_res: Result<(String, Option<String>), String> = loop {
                    let wire_msgs = with_claude_cache_breakpoints(&msgs, use_cache_ctrl);
                    record_wire_calltrace(cand, &msgs, &wire_msgs);
                    let mut payload = json!({
                        "model": cand,
                        "messages": wire_msgs,
                    });
                    if let Some(ref ck) = cache_key {
                        payload["prompt_cache_key"] = json!(ck);
                    }
                    apply_max_tokens(&mut payload, cur_max_tok, use_completion_key);
                    if let Some(ref level) = cur_eff {
                        payload["reasoning_effort"] = json!(level);
                    } else {
                        payload["temperature"] = json!(0.0);
                    }
                    if let Some(tools) = tools {
                        payload["tools"] = tools.clone();
                        payload["tool_choice"] = json!("auto");
                    }
                    if use_or_floor {
                        apply_openrouter_precision_floor(&self.base, &mut payload);
                    }
                    let had_provider = payload.get("provider").is_some();
                    let body_str = payload.to_string();
                    let mut attempt = 0u32;
                    let res = loop {
                        let response = agent
                            .post(&format!("{}/chat/completions", self.base))
                            .set("Content-Type", "application/json")
                            .set("Authorization", &format!("Bearer {}", self.key))
                            .send_string(&body_str);
                        match response {
                            Ok(r) => {
                                let receipt = r
                                    .header("x-verirelay-request-id")
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned);
                                let body_txt = r.into_string().map_err(|e| format!("read body: {e}"))?;
                                break Ok((body_txt, receipt));
                            }
                            Err(ureq::Error::Status(code, r)) => {
                                let body = r.into_string().unwrap_or_default();
                                let snippet: String = body.chars().take(400).collect();
                                if is_retryable_status(code) && attempt < max_retries {
                                    attempt += 1;
                                    std::thread::sleep(Duration::from_secs(1u64 << (attempt - 1)));
                                    continue;
                                }
                                break Err((code, format!("magpie HTTP {code}: {snippet}")));
                            }
                            Err(e) => {
                                if attempt < max_retries {
                                    attempt += 1;
                                    std::thread::sleep(Duration::from_secs(1u64 << (attempt - 1)));
                                    continue;
                                }
                                break Err((0, format!("magpie unreachable at {}: {e}", self.base)));
                            }
                        }
                    };
                    match res {
                        Ok(t) => break Ok(t),
                        Err((code, ref msg))
                            if matches!(code, 400 | 422)
                                && cur_max_tok > 0
                                && !use_completion_key
                                && is_completion_tokens_param_rejection(msg) =>
                        {
                            use_completion_key = true;
                            if let Ok(mut s) = self.completion_tokens_models.lock() {
                                s.insert(cand.clone());
                            }
                        }
                        Err((code, ref msg))
                            if matches!(code, 400 | 422)
                                && cur_max_tok > 0
                                && is_max_tokens_param_rejection(msg) =>
                        {
                            cur_max_tok = 0;
                        }
                        Err((code, _)) if use_cache_ctrl && matches!(code, 400 | 422) => {
                            use_cache_ctrl = false;
                        }
                        Err((code, _)) if cache_key.is_some() && matches!(code, 400 | 422) => {
                            cache_key = None;
                            if let Ok(mut s) = self.no_cache_key_models.lock() {
                                s.insert(cand.clone());
                            }
                        }
                        Err((code, _)) if had_provider && matches!(code, 400 | 404 | 422) => {
                            use_or_floor = false;
                        }
                        Err((code, _)) if matches!(code, 400 | 422) && cur_eff.is_some() => {
                            cur_eff = cur_eff.as_deref().and_then(step_down_effort).map(str::to_owned);
                        }
                        Err((_, msg)) => break Err(msg),
                    }
                };
                text_res.and_then(|(t, receipt)| {
                    let body: Value = serde_json::from_str(&t)
                        .map_err(|e| format!("magpie returned non-JSON: {e}"))?;
                    let mut reply = parse_reply(&body)?;
                    reply.usage.relay_receipt = receipt;
                    if let Some(ref rm) = reply.usage.response_model {
                        reply.usage.model_mismatch = types::is_silent_model_swap(cand, rm);
                    }
                    Ok(reply)
                })
            };
            match res {
                Ok(reply) => return Ok(reply),
                Err(e) if idx + 1 < candidates.len() && is_failover_error(&e) => continue,
                Err(e) => return Err(e),
            }
        }
        Err("all candidate models failed".into())
    }

    fn stream(
        &self,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: Option<&Value>,
        control: &Control,
        emit: &mut dyn FnMut(Value),
    ) -> Result<Reply, String> {
        let mut candidates = vec![model.to_owned()];
        if let Ok(fbs) = self.fallbacks.lock() {
            for fb in fbs.iter() {
                if !candidates.iter().any(|c| c == fb) {
                    candidates.push(fb.clone());
                }
            }
        }
        let wdir = self.workdir.lock().ok().and_then(|g| g.clone());
        let eff = self.effort();

        for (idx, cand) in candidates.iter().enumerate() {
            let msgs = clean_api_messages_for_model(cand, system, messages);
            let emitted_any = std::cell::Cell::new(false);
            let mut tracked_emit = |ev: Value| {
                if matches!(ev["ev"].as_str(), Some("model.delta" | "model.reasoning")) {
                    emitted_any.set(true);
                }
                emit(ev);
            };
            let res: Result<Reply, String> = if is_cli_model(cand) {
                self.calls.fetch_add(1, Ordering::Relaxed);
                cli::complete(
                    cand,
                    system,
                    messages,
                    tools,
                    wdir.as_deref(),
                    eff.as_deref(),
                    self.timeout,
                    Some(control),
                    Some(&mut tracked_emit),
                )
            } else {
                let mut cur_eff = eff.clone();
                let mut use_or_floor = true;
                let mut use_cache_ctrl = is_claude_cacheable_model(cand);
                let mut cache_key = if self.no_cache_key_models.lock().map(|s| s.contains(cand)).unwrap_or(false) {
                    None
                } else {
                    derive_prompt_cache_key(cand, system, &msgs)
                };
                let mut cur_max_tok = self.max_tokens.load(Ordering::Relaxed);
                let mut use_completion_key = self
                    .completion_tokens_models
                    .lock()
                    .map(|s| s.contains(cand))
                    .unwrap_or(false);
                self.calls.fetch_add(1, Ordering::Relaxed);
                loop {
                    let wire_msgs = with_claude_cache_breakpoints(&msgs, use_cache_ctrl);
                    record_wire_calltrace(cand, &msgs, &wire_msgs);
                    let mut payload = json!({
                        "model": cand,
                        "messages": wire_msgs,
                        "stream": true,
                        "stream_options": {"include_usage": true},
                    });
                    if let Some(ref ck) = cache_key {
                        payload["prompt_cache_key"] = json!(ck);
                    }
                    apply_max_tokens(&mut payload, cur_max_tok, use_completion_key);
                    if let Some(ref level) = cur_eff {
                        payload["reasoning_effort"] = json!(level);
                    }
                    if let Some(t) = tools {
                        payload["tools"] = t.clone();
                    }
                    if use_or_floor {
                        apply_openrouter_precision_floor(&self.base, &mut payload);
                    }
                    let had_provider = payload.get("provider").is_some();
                    match stream::complete(
                        self.base.clone(),
                        self.key.clone(),
                        payload,
                        self.timeout,
                        control,
                        &mut tracked_emit,
                    ) {
                        Ok(r) => break Ok(r),
                        Err(e)
                            if cur_max_tok > 0
                                && !use_completion_key
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 422:"))
                                && is_completion_tokens_param_rejection(&e) =>
                        {
                            use_completion_key = true;
                            if let Ok(mut s) = self.completion_tokens_models.lock() {
                                s.insert(cand.clone());
                            }
                        }
                        Err(e)
                            if cur_max_tok > 0
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 422:"))
                                && is_max_tokens_param_rejection(&e) =>
                        {
                            cur_max_tok = 0;
                        }
                        Err(e)
                            if use_cache_ctrl
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 422:")) =>
                        {
                            use_cache_ctrl = false;
                        }
                        Err(e)
                            if cache_key.is_some()
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 422:")) =>
                        {
                            cache_key = None;
                            if let Ok(mut s) = self.no_cache_key_models.lock() {
                                s.insert(cand.clone());
                            }
                        }
                        Err(e)
                            if had_provider
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 404:")
                                    || e.starts_with("magpie HTTP 422:")) =>
                        {
                            use_or_floor = false;
                        }
                        Err(e)
                            if cur_eff.is_some()
                                && !emitted_any.get()
                                && (e.starts_with("magpie HTTP 400:")
                                    || e.starts_with("magpie HTTP 422:")) =>
                        {
                            cur_eff = cur_eff
                                .as_deref()
                                .and_then(step_down_effort)
                                .map(str::to_owned);
                        }
                        Err(e) => break Err(e),
                    }
                }
            };
            match res {
                Ok(r) => return Ok(r),
                Err(e)
                    if idx + 1 < candidates.len()
                        && !emitted_any.get()
                        && !control.cancelled()
                        && is_failover_error(&e) =>
                {
                    emit(json!({
                        "ev": "model.retry",
                        "from": cand,
                        "to": candidates[idx + 1],
                        "reason": e,
                    }));
                    continue;
                }
                Err(e) => return Err(e),
            }
        }
        Err("all candidate models failed".into())
    }

    fn keepalive_cache(
        &self,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: Option<&Value>,
    ) -> Result<Option<(Usage, bool)>, String> {
        if !is_claude_cacheable_model(model)
            || messages.is_empty()
            || std::env::var("TWIG_CACHE_KEEPALIVE").ok().as_deref() == Some("0")
        {
            return Ok(None);
        }
        let mut msgs = Vec::with_capacity(messages.len() + 2);
        msgs.push(json!({"role": "system", "content": system}));
        msgs.extend_from_slice(messages);
        msgs.push(json!({"role": "user", "content": "."}));

        let build_req = |zero_tok: bool| -> Value {
            let mut p = json!({
                "model": model,
                "messages": msgs,
                "stream": false,
                "temperature": 0.0,
                "max_tokens": if zero_tok { 0 } else { 1 },
            });
            if !zero_tok {
                p["stop"] = json!(["\n", " "]);
            }
            if let Some(t) = tools {
                p["tools"] = t.clone();
            }
            p
        };

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout_write(Duration::from_secs(12))
            .timeout_read(Duration::from_secs(20))
            .build();
        let send_once = |body_val: &Value| -> Result<String, (Option<u16>, String)> {
            match agent
                .post(&format!("{}/chat/completions", self.base))
                .set("Content-Type", "application/json")
                .set("Authorization", &format!("Bearer {}", self.key))
                .send_string(&body_val.to_string())
            {
                Ok(r) => r.into_string().map_err(|e| (None, e.to_string())),
                Err(ureq::Error::Status(code, r)) => {
                    let b = r.into_string().unwrap_or_default();
                    Err((Some(code), b.chars().take(240).collect()))
                }
                Err(e) => Err((None, e.to_string())),
            }
        };

        let try_zero = !self.zero_token_unsupported.load(Ordering::Relaxed);
        let (resp_text, used_zero) = if try_zero {
            match send_once(&build_req(true)) {
                Ok(txt) => (txt, true),
                Err((Some(400 | 422), _)) => {
                    self.zero_token_unsupported.store(true, Ordering::Relaxed);
                    let txt = send_once(&build_req(false)).map_err(|(_, e)| e)?;
                    (txt, false)
                }
                Err((_, e)) => return Err(e),
            }
        } else {
            let txt = send_once(&build_req(false)).map_err(|(_, e)| e)?;
            (txt, false)
        };
        let body: Value = serde_json::from_str(&resp_text).map_err(|e| e.to_string())?;
        Ok(Some((Usage::parse(&body["usage"]), used_zero)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn test_provider(base: String) -> Provider {
        Provider {
            base,
            key: "test-key".into(),
            roles: Roles::default(),
            role_efforts: HashMap::new(),
            effort: Mutex::new(None),
            workdir: Mutex::new(None),
            fallbacks: Mutex::new(Vec::new()),
            calls: AtomicU64::new(0),
            zero_token_unsupported: AtomicBool::new(false),
            max_tokens: AtomicU32::new(crate::config::DEFAULT_MAX_TOKENS),
            completion_tokens_models: Mutex::new(HashSet::new()),
            no_cache_key_models: Mutex::new(HashSet::new()),
            timeout: Duration::from_secs(5),
        }
    }

    #[test]
    fn fallback_model_failover_recovers_from_transient_503() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let b1 = read_http_json_body(&mut s1);
            assert_eq!(b1["model"], "primary-overloaded");
            let err = r#"{"error":{"message":"overloaded"}}"#;
            write!(
                s1,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}",
                err.len()
            )
            .unwrap();

            let (mut s2, _) = listener.accept().unwrap();
            let b2 = read_http_json_body(&mut s2);
            assert_eq!(b2["model"], "backup-sonnet");
            let ok = r#"{"choices":[{"message":{"content":"recovered via backup"}}],"usage":{"prompt_tokens":12,"completion_tokens":4}}"#;
            write!(
                s2,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok}",
                ok.len()
            )
            .unwrap();
        });

        let provider = test_provider(format!("http://{addr}/v1"));
        provider.set_fallbacks(&["backup-sonnet".to_owned()]);
        let reply = provider
            .complete(
                "primary-overloaded",
                "sys",
                &[json!({"role": "user", "content": "ping"})],
                None,
            )
            .unwrap();
        assert_eq!(reply.text, "recovered via backup");
        server.join().unwrap();
    }

    fn read_http_json_body(stream: &mut std::net::TcpStream) -> Value {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let mut header_end = None;
        let mut content_len = 0usize;
        loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if header_end.is_none() {
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let hdr = String::from_utf8_lossy(&buf[..pos]);
                    for line in hdr.lines() {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("content-length") {
                                content_len = v.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if buf.len() >= end + content_len {
                    return serde_json::from_slice(&buf[end..end + content_len]).unwrap();
                }
            }
        }
        Value::Null
    }

    #[test]
    fn claude_keepalive_model_filter_and_zero_to_one_token_fallback_work() {
        assert!(is_claude_cacheable_model("claude-sonnet-4-5-20250929"));
        assert!(is_claude_cacheable_model("anthropic/claude-opus-4-1"));
        assert!(!is_claude_cacheable_model("cli:claude"));
        assert!(!is_claude_cacheable_model("gpt-5.2-codex"));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            // Request 1: gateway rejects max_tokens=0 with 400.
            let (mut s1, _) = listener.accept().unwrap();
            let b1 = read_http_json_body(&mut s1);
            assert_eq!(b1["max_tokens"], 0);
            assert_eq!(b1["stream"], false);
            assert_eq!(b1["messages"].as_array().unwrap().last().unwrap()["content"], ".");
            let err = r#"{"error":{"message":"max_tokens must be >= 1"}}"#;
            write!(
                s1,
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}",
                err.len()
            )
            .unwrap();

            // Request 2: automatic fallback to max_tokens=1 + stop sequences.
            let (mut s2, _) = listener.accept().unwrap();
            let b2 = read_http_json_body(&mut s2);
            assert_eq!(b2["max_tokens"], 1);
            assert_eq!(b2["stop"], json!(["\n", " "]));
            assert_eq!(b2["tools"][0]["function"]["name"], "read");
            let ok = r#"{"usage":{"prompt_tokens":8192,"completion_tokens":1,"prompt_tokens_details":{"cached_tokens":8000}}}"#;
            write!(
                s2,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok}",
                ok.len()
            )
            .unwrap();

            // Request 3: latched fallback skips max_tokens=0 and sends max_tokens=1 directly.
            let (mut s3, _) = listener.accept().unwrap();
            let b3 = read_http_json_body(&mut s3);
            assert_eq!(b3["max_tokens"], 1);
            write!(
                s3,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok}",
                ok.len()
            )
            .unwrap();
        });

        let provider = test_provider(format!("http://{addr}/v1"));
        let msgs = vec![json!({"role": "user", "content": "hello"}), json!({"role": "assistant", "content": "hi"})];
        let tools = json!([{"type": "function", "function": {"name": "read"}}]);

        let (u1, zero1) = provider
            .keepalive_cache("claude-sonnet-4-5", "sys", &msgs, Some(&tools))
            .unwrap()
            .unwrap();
        assert!(!zero1);
        assert_eq!(u1.cached_input_tokens, Some(8000));
        assert_eq!(u1.output_tokens, Some(1));

        let (u2, zero2) = provider
            .keepalive_cache("claude-sonnet-4-5", "sys", &msgs, Some(&tools))
            .unwrap()
            .unwrap();
        assert!(!zero2);
        assert_eq!(u2.cached_input_tokens, Some(8000));
        server.join().unwrap();
    }

    #[test]
    fn default_max_tokens_and_completion_key_fallback_work() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut s1, _) = listener.accept().unwrap();
            let b1 = read_http_json_body(&mut s1);
            assert_eq!(b1["max_tokens"], crate::config::DEFAULT_MAX_TOKENS);
            let err = r#"{"error":{"message":"Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead."}}"#;
            write!(
                s1,
                "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}",
                err.len()
            )
            .unwrap();

            let (mut s2, _) = listener.accept().unwrap();
            let b2 = read_http_json_body(&mut s2);
            assert!(b2.get("max_tokens").is_none());
            assert_eq!(b2["max_completion_tokens"], crate::config::DEFAULT_MAX_TOKENS);
            let ok = r#"{"choices":[{"finish_reason":"length","message":{"content":"partial output"}}],"usage":{"prompt_tokens":100,"completion_tokens":16384}}"#;
            write!(
                s2,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok}",
                ok.len()
            )
            .unwrap();
        });

        let provider = test_provider(format!("http://{addr}/v1"));
        let reply = provider
            .complete(
                "o3-mini",
                "sys",
                &[json!({"role": "user", "content": "hi"})],
                None,
            )
            .unwrap();
        assert_eq!(reply.text, "partial output");
        assert_eq!(reply.finish_reason.as_deref(), Some("length"));
        server.join().unwrap();
    }

    #[test]
    fn claude_sliding_cache_breakpoints_mark_system_and_last_two_boundaries() {
        let big_sys = "S".repeat(300);
        let m1 = "U1_".repeat(60);
        let m2 = "U2_".repeat(60);
        let m3 = "U3_".repeat(60);
        let base = clean_api_messages_for_model(
            "claude-opus-5-5",
            &big_sys,
            &[
                json!({"role": "user", "content": m1}),
                json!({"role": "assistant", "content": "a1", "tool_calls": [{"id": "t1", "type": "function", "function": {"name": "bash", "arguments": "{}"}}]}),
                json!({"role": "tool", "tool_call_id": "t1", "content": m2}),
                json!({"role": "user", "content": m3}),
            ],
        );
        let marked = with_claude_cache_breakpoints(&base, true);
        assert_eq!(marked[0]["content"][0]["cache_control"]["type"], "ephemeral");
        assert!(marked[1]["content"].is_string(), "older user turn stays plain");
        assert_eq!(marked[3]["content"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(marked[4]["content"][0]["cache_control"]["type"], "ephemeral");
        let untouched = with_claude_cache_breakpoints(&base, false);
        assert!(untouched[0]["content"].is_string());

        // Cross-vendor hygiene: drops orphan tool outputs, fills dangling calls, strips foreign/unsigned blocks
        let dirty = vec![
            json!({"role": "tool", "tool_call_id": "orphan", "content": "stale"}),
            json!({
                "role": "assistant",
                "content": "step",
                "thinking_blocks": [{"type": "thinking", "thinking": "no-sig"}],
                "thought_signature": "gem-sig",
                "tool_calls": [{"id": "c1", "function": {"name": "bash"}}, {"id": "c2", "function": {"name": "bash"}}]
            }),
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"}),
            json!({"role": "user", "content": "next"}),
        ];
        let cleaned_gpt = clean_api_messages_for_model("gpt-6-astra", "sys", &dirty);
        assert_eq!(cleaned_gpt.len(), 5);
        assert!(cleaned_gpt[1].get("thinking_blocks").is_none());
        assert!(cleaned_gpt[1].get("thought_signature").is_none());
        assert_eq!(cleaned_gpt[2]["tool_call_id"], "c1");
        assert_eq!(cleaned_gpt[3]["tool_call_id"], "c2");
        assert_eq!(cleaned_gpt[3]["content"], "[interrupted or omitted]");
        let cleaned_claude = clean_api_messages_for_model("claude-opus-5-5", "sys", &dirty);
        assert!(cleaned_claude[1].get("thinking_blocks").is_none(), "unsigned thinking block must be stripped");
    }
}
