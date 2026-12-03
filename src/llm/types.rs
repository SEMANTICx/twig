//! Model protocol types, OpenAI reply parsing, and provider-reported token telemetry.
//!
//! Pure leaf layer for `llm`: depends only on `crate::control::Control`.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::control::Control;

/// Provider-reported tokens, never inferred from text or called dollars.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Usage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub reasoning_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub response_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub relay_receipt: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub model_mismatch: bool,
}

/// Detect silent proxy/relay model downgrades or cross-vendor swaps (e.g. requesting `claude-opus`
/// and receiving `haiku` or `gpt-4o-mini`).
pub fn is_silent_model_swap(requested: &str, returned: &str) -> bool {
    let req = requested
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ret = returned
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if req.is_empty()
        || ret.is_empty()
        || req == "default"
        || requested.trim().starts_with("cli:")
        || req == ret
    {
        return false;
    }
    fn toks(s: &str) -> Vec<&str> {
        s.split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect()
    }
    let req_t = toks(&req);
    let ret_t = toks(&ret);
    let has = |list: &[&str], w: &str| list.contains(&w);
    let vendor = |list: &[&str]| {
        if has(list, "claude") || has(list, "opus") || has(list, "sonnet") || has(list, "haiku") {
            Some("anthropic")
        } else if has(list, "gpt")
            || has(list, "o1")
            || has(list, "o3")
            || has(list, "o4")
            || has(list, "codex")
        {
            Some("openai")
        } else if has(list, "gemini") {
            Some("google")
        } else if has(list, "deepseek") {
            Some("deepseek")
        } else {
            None
        }
    };
    if let (Some(vr), Some(vt)) = (vendor(&req_t), vendor(&ret_t)) {
        if vr != vt {
            return true;
        }
    }
    (has(&req_t, "opus") && (has(&ret_t, "sonnet") || has(&ret_t, "haiku")))
        || (has(&req_t, "sonnet") && has(&ret_t, "haiku"))
        || (has(&req_t, "pro") && (has(&ret_t, "flash") || has(&ret_t, "lite")))
        || (!has(&req_t, "mini")
            && !has(&req_t, "nano")
            && (has(&ret_t, "mini") || has(&ret_t, "nano")))
}

impl Usage {
    pub fn parse(v: &Value) -> Self {
        Self {
            input_tokens: v
                .get("prompt_tokens")
                .or_else(|| v.get("input_tokens"))
                .and_then(Value::as_u64),
            output_tokens: v
                .get("completion_tokens")
                .or_else(|| v.get("output_tokens"))
                .and_then(Value::as_u64),
            cached_input_tokens: v
                .pointer("/prompt_tokens_details/cached_tokens")
                .and_then(Value::as_u64)
                .or_else(|| v.get("cached_input_tokens").and_then(Value::as_u64))
                .or_else(|| v.get("cache_read_input_tokens").and_then(Value::as_u64))
                .or_else(|| v.get("cached_content_token_count").and_then(Value::as_u64)),
            reasoning_tokens: v
                .pointer("/completion_tokens_details/reasoning_tokens")
                .and_then(Value::as_u64)
                .or_else(|| v.get("reasoning_tokens").and_then(Value::as_u64))
                .or_else(|| v.get("thinking_tokens").and_then(Value::as_u64)),
            response_model: v.get("response_model").and_then(Value::as_str).map(str::to_owned),
            relay_receipt: v.get("relay_receipt").and_then(Value::as_str).map(str::to_owned),
            model_mismatch: v.get("model_mismatch").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

/// Deterministic model-family token cost estimate in USD (10% rate on cached input tokens).
pub fn estimate_call_usd(model: &str, u: &Usage) -> f64 {
    let low = model.trim().to_ascii_lowercase();
    if low.starts_with("cli:") {
        return 0.0;
    }
    let (in_per_m, out_per_m) = if low.contains("opus") {
        (15.0, 75.0)
    } else if low.contains("haiku") {
        (0.80, 4.0)
    } else if low.contains("claude") || low.contains("sonnet") {
        (3.0, 15.0)
    } else if low.contains("mini") || low.contains("flash") || low.contains("nano") {
        (0.25, 1.0)
    } else if low.contains("gemini") {
        (1.25, 10.0)
    } else {
        (2.0, 8.0)
    };
    let inp = u.input_tokens.unwrap_or(0);
    let cached = u.cached_input_tokens.unwrap_or(0).min(inp);
    let uncached = inp.saturating_sub(cached);
    let out = u.output_tokens.unwrap_or(0);
    ((uncached as f64) * in_per_m + (cached as f64) * (in_per_m * 0.1) + (out as f64) * out_per_m)
        / 1_000_000.0
}

pub fn summarize_usage(rows: &[Value]) -> Value {
    let replies: Vec<_> = rows.iter().filter(|r| r["kind"] == "model.reply").collect();
    let known = replies
        .iter()
        .filter(|r| {
            r["usage"]["input_tokens"].is_u64() && r["usage"]["output_tokens"].is_u64()
        })
        .count();
    let sum = |field: &str| {
        replies
            .iter()
            .filter_map(|r| r["usage"][field].as_u64())
            .sum::<u64>()
    };
    let total = |field: &str| {
        (!replies.is_empty() && replies.iter().all(|r| r["usage"][field].is_u64()))
            .then(|| sum(field))
    };
    let est_usd: f64 = replies
        .iter()
        .map(|r| estimate_call_usd(r["model"].as_str().unwrap_or(""), &Usage::parse(&r["usage"])))
        .sum();
    json!({
        "input_tokens": total("input_tokens"),
        "output_tokens": total("output_tokens"),
        "cached_input_tokens": total("cached_input_tokens"),
        "reasoning_tokens": sum("reasoning_tokens"),
        "estimated_usd": (est_usd * 10_000.0).round() / 10_000.0,
        "cache_reported_calls": replies
            .iter()
            .filter(|r| r["usage"]["cached_input_tokens"].is_u64())
            .count(),
        "reported_calls": known,
        "calls": replies.len(),
        "complete": known == replies.len() && !replies.is_empty(),
        "models": replies
            .iter()
            .filter_map(|r| r["model"].as_str())
            .collect::<BTreeSet<_>>(),
        "model_mismatches": replies
            .iter()
            .filter(|r| r["usage"]["model_mismatch"] == true)
            .count(),
        "last_response_model": replies
            .iter()
            .rev()
            .find_map(|r| r["usage"]["response_model"].as_str()),
        "last_relay_receipt": replies
            .iter()
            .rev()
            .find_map(|r| r["usage"]["relay_receipt"].as_str()),
    })
}

#[derive(Debug, Clone)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

/// Provider-specific reasoning/signature metadata preserved verbatim across multi-turn
/// tool-call handoffs (e.g. Gemini `extra_content.google.thought_signature`,
/// `thought_signature`, and OpenRouter `reasoning_details`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReplyExtras {
    pub message_fields: serde_json::Map<String, Value>,
    pub tool_call_fields: HashMap<String, serde_json::Map<String, Value>>,
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub text: String,
    pub reasoning: String,
    pub calls: Vec<ToolCall>,
    pub usage: Usage,
    pub extras: ReplyExtras,
    pub finish_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Roles(pub HashMap<String, String>);

impl Default for Roles {
    fn default() -> Self {
        let mut m = HashMap::new();
        let model = std::env::var("TWIG_MODEL").unwrap_or_else(|_| "aihub/gpt-6.1-sol".into());
        for role in ["filter", "plan", "advisor", "code", "scout", "reviewer", "judge"] {
            m.insert(role.into(), model.clone());
        }
        Roles(m)
    }
}

impl Roles {
    pub fn get(&self, role: &str) -> &str {
        self.0
            .get(role)
            .or_else(|| match role {
                "scout" => self.0.get("filter"),
                "reviewer" => self.0.get("judge"),
                "advisor" => self.0.get("plan"),
                _ => None,
            })
            .or_else(|| self.0.get("code"))
            .map(String::as_str)
            .unwrap_or("aihub/gpt-6.1-sol")
    }
}

/// Extract a reply from an OpenAI-shaped response body.
pub fn parse_reply(body: &Value) -> Result<Reply, String> {
    let choice = body
        .get("choices")
        .and_then(|c| c.get(0))
        .ok_or("response has no choices")?;
    let message = choice.get("message").ok_or("choice has no message")?;
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let reasoning = message
        .get("reasoning_content")
        .or_else(|| message.get("reasoning"))
        .or_else(|| message.get("thinking"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut extras = ReplyExtras::default();
    for key in ["extra_content", "thought_signature", "reasoning_details"] {
        if let Some(v) = message.get(key) {
            if !v.is_null() {
                extras.message_fields.insert(key.to_owned(), v.clone());
            }
        }
    }
    let mut calls = Vec::new();
    for (i, tc) in message
        .get("tool_calls")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
        .iter()
        .enumerate()
    {
        let function = tc.get("function").ok_or("tool_call has no function")?;
        let name = function
            .get("name")
            .and_then(Value::as_str)
            .ok_or("tool_call has no name")?
            .to_string();
        let args = match function.get("arguments") {
            Some(Value::String(raw)) => {
                serde_json::from_str(raw).unwrap_or(json!({ "_raw": raw }))
            }
            Some(v) => v.clone(),
            None => json!({}),
        };
        let id = tc
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("call_{i}"));
        let mut tc_extra = serde_json::Map::new();
        for key in ["extra_content", "thought_signature"] {
            if let Some(v) = tc.get(key) {
                if !v.is_null() {
                    tc_extra.insert(key.to_owned(), v.clone());
                }
            }
        }
        if !tc_extra.contains_key("thought_signature") {
            if let Some(sig) = function.get("thought_signature").filter(|v| !v.is_null()) {
                tc_extra.insert("thought_signature".to_owned(), sig.clone());
            }
        }
        if !tc_extra.is_empty() {
            extras.tool_call_fields.insert(id.clone(), tc_extra);
        }
        calls.push(ToolCall { id, name, args });
    }
    let finish_reason = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(Reply {
        text,
        reasoning,
        calls,
        usage: {
            let mut u = Usage::parse(&body["usage"]);
            u.response_model = body["model"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            u
        },
        extras,
        finish_reason,
    })
}

pub trait Llm: Sync {
    fn roles(&self) -> &Roles;
    fn calls(&self) -> u64;
    fn effort(&self) -> Option<String> {
        None
    }
    fn role_effort(&self, _role: &str) -> Option<String> {
        None
    }
    fn set_effort(&self, _effort: Option<&str>) {}
    fn set_max_tokens(&self, _max_tokens: u32) {}
    fn set_workdir(&self, _dir: &std::path::Path) {}
    fn set_fallbacks(&self, _models: &[String]) {}
    fn complete(
        &self,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: Option<&Value>,
    ) -> Result<Reply, String>;
    fn stream(
        &self,
        model: &str,
        system: &str,
        messages: &[Value],
        tools: Option<&Value>,
        control: &Control,
        emit: &mut dyn FnMut(Value),
    ) -> Result<Reply, String> {
        if control.cancelled() {
            return Err("cancelled".into());
        }
        let reply = self.complete(model, system, messages, tools)?;
        if !reply.text.is_empty() {
            emit(json!({"ev": "model.delta", "text": reply.text}));
        }
        Ok(reply)
    }
    /// Optional OMP-style KV prompt cache keep-alive ping (`max_tokens: 0` with `1` fallback).
    /// Returns `Ok(Some((usage, used_zero_token)))` when a keep-alive request was sent.
    fn keepalive_cache(
        &self,
        _model: &str,
        _system: &str,
        _messages: &[Value],
        _tools: Option<&Value>,
    ) -> Result<Option<(Usage, bool)>, String> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_and_tool_calls() {
        let body = json!({
            "choices": [{"message": {
                "content": "working",
                "tool_calls": [
                    {"id":"a","type":"function","function":{"name":"bash","arguments":"{\"command\":\"ls\"}"}},
                    {"id":"b","type":"function","function":{"name":"read","arguments":"{\"path\":\"x\"}"}}
                ]
            }}]
        });
        let reply = parse_reply(&body).unwrap();
        assert_eq!(reply.text, "working");
        assert_eq!(reply.calls.len(), 2);
        assert_eq!(reply.calls[0].name, "bash");
        assert_eq!(reply.calls[0].args["command"], "ls");
    }

    #[test]
    fn tolerates_missing_tool_calls() {
        let body = json!({"choices":[{"message":{"content":"done"}}]});
        let reply = parse_reply(&body).unwrap();
        assert!(reply.calls.is_empty());
        assert_eq!(reply.text, "done");
    }

    #[test]
    fn malformed_arguments_are_kept_not_dropped() {
        let body = json!({"choices":[{"message":{"tool_calls":[
            {"id":"a","function":{"name":"bash","arguments":"not json"}}
        ]}}]});
        let reply = parse_reply(&body).unwrap();
        assert_eq!(reply.calls[0].args["_raw"], "not json");
    }

    #[test]
    fn preserves_cache_and_missing_usage_without_inventing_zero_cost() {
        let u = Usage::parse(&json!({"prompt_tokens":100,"completion_tokens":20,
            "prompt_tokens_details":{"cached_tokens":80}}));
        assert_eq!(u.input_tokens, Some(100));
        assert_eq!(u.cached_input_tokens, Some(80));
        assert_eq!(Usage::parse(&Value::Null).input_tokens, None);
        let s = summarize_usage(&[
            json!({"kind":"model.reply","usage":u,"model":"a"}),
            json!({"kind":"model.reply","model":"a"}),
        ]);
        assert_eq!(s["reported_calls"], 1);
        assert_eq!(s["complete"], false);
        assert_eq!(s["cached_input_tokens"], Value::Null);
        let no_cache = summarize_usage(&[
            json!({"kind":"model.reply","usage":{"input_tokens":10,"output_tokens":1}}),
        ]);
        assert_eq!(no_cache["complete"], true);
        assert_eq!(no_cache["cached_input_tokens"], Value::Null);
        assert_eq!(no_cache["cache_reported_calls"], 0);
    }

    #[test]
    fn roles_map_subagent_aliases_to_filter_and_judge() {
        let mut map = HashMap::new();
        map.insert("code".into(), "main-model".into());
        map.insert("filter".into(), "fast-model".into());
        map.insert("judge".into(), "review-model".into());
        let roles = Roles(map);
        assert_eq!(roles.get("scout"), "fast-model");
        assert_eq!(roles.get("reviewer"), "review-model");
        assert_eq!(roles.get("code"), "main-model");
    }

    #[test]
    fn silent_model_swap_flags_tier_downgrades_and_cross_vendor_spoofing() {
        assert!(is_silent_model_swap("anthropic/claude-opus-4-5", "claude-3-5-haiku-latest"));
        assert!(is_silent_model_swap("claude-sonnet-4-5", "gpt-4o-mini"));
        assert!(is_silent_model_swap("openai/gpt-5", "gpt-5-mini"));
        assert!(is_silent_model_swap("google/gemini-2.5-pro", "gemini-2.5-nano"));
        assert!(!is_silent_model_swap("auto", "gemini-2.5-pro"));
        assert!(!is_silent_model_swap("anthropic/claude-sonnet-4-5", "claude-sonnet-4-5-20260929"));
        assert!(!is_silent_model_swap("cli:codex", "gpt-5-mini"));
    }

    #[test]
    fn parse_reply_preserves_gemini_thought_signature_and_reasoning_details() {
        let body = json!({
            "model": "google/gemini-4-neon",
            "choices": [{
                "message": {
                    "content": "",
                    "reasoning_content": "Inspecting auth.rs first.",
                    "reasoning_details": [{"type": "reasoning.encrypted", "data": "enc-123"}],
                    "extra_content": {"google": {"thought_signature": "msg-sig-abc"}},
                    "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "extra_content": {"google": {"thought_signature": "tc-sig-xyz"}},
                        "function": {"name": "read", "arguments": "{\"path\":\"src/auth.rs\"}"}
                    }]
                }
            }]
        });
        let reply = parse_reply(&body).unwrap();
        assert_eq!(reply.reasoning, "Inspecting auth.rs first.");
        assert_eq!(
            reply.extras.message_fields["extra_content"]["google"]["thought_signature"],
            "msg-sig-abc"
        );
        assert_eq!(
            reply.extras.message_fields["reasoning_details"][0]["data"],
            "enc-123"
        );
        assert_eq!(
            reply.extras.tool_call_fields["call_1"]["extra_content"]["google"]["thought_signature"],
            "tc-sig-xyz"
        );
    }
}
