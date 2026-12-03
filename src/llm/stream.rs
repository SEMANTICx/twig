//! OpenAI SSE decoding with bounded per-line reads.
//!
//! Cancellation detaches the HTTP reader immediately; receiver disconnect then
//! closes it on the next transport event or read timeout.

use std::io::{BufRead, Read};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{json, Value};

use super::is_retryable_status;
use super::types::{is_silent_model_swap, parse_reply, Reply, Usage};
use crate::control::Control;

const MAX_LINE_BYTES: usize = 1_048_576;
const MAX_STREAM_RETRIES: u32 = 3;

fn read_bounded_line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> Result<usize, String> {
    buf.clear();
    let mut limited = reader.by_ref().take((MAX_LINE_BYTES + 1) as u64);
    let n = limited.read_until(b'\n', buf).map_err(|e| e.to_string())?;
    if buf.len() > MAX_LINE_BYTES {
        return Err("stream event too large".into());
    }
    Ok(n)
}

fn sleep_cancellable(duration: Duration, control: &Control) -> bool {
    let step = Duration::from_millis(50);
    let mut elapsed = Duration::ZERO;
    while elapsed < duration {
        if control.cancelled() {
            return false;
        }
        let chunk = step.min(duration - elapsed);
        std::thread::sleep(chunk);
        elapsed += chunk;
    }
    !control.cancelled()
}

pub fn complete(
    base: String,
    key: String,
    payload: Value,
    timeout: Duration,
    control: &Control,
    emit: &mut dyn FnMut(Value),
) -> Result<Reply, String> {
    let body_str = payload.to_string();
    let mut attempt = 0u32;
    loop {
        if control.cancelled() {
            return Err("cancelled".into());
        }
        let mut emitted_text = false;
        match stream_once(&base, &key, &body_str, timeout, control, &mut |ev| {
            if ev["ev"].as_str() == Some("model.delta") {
                emitted_text = true;
            }
            emit(ev);
        }) {
            Ok(reply)
                if reply.text.trim().is_empty()
                    && reply.calls.is_empty()
                    && !emitted_text
                    && attempt < MAX_STREAM_RETRIES =>
            {
                attempt += 1;
                let backoff = Duration::from_secs(1u64 << (attempt - 1));
                emit(json!({
                    "ev": "model.retry",
                    "attempt": attempt,
                    "backoff_secs": backoff.as_secs(),
                    "reason": "upstream returned empty completion"
                }));
                if !sleep_cancellable(backoff, control) {
                    return Err("cancelled".into());
                }
            }
            Ok(mut reply) => {
                if let (Some(req_m), Some(ret_m)) =
                    (payload["model"].as_str(), reply.usage.response_model.as_deref())
                {
                    if is_silent_model_swap(req_m, ret_m) {
                        reply.usage.model_mismatch = true;
                        emit(json!({
                            "ev": "model.mismatch",
                            "requested": req_m,
                            "returned": ret_m,
                        }));
                    }
                }
                return Ok(reply);
            }
            Err(StreamFailure::Retryable(msg)) if !emitted_text && attempt < MAX_STREAM_RETRIES => {
                attempt += 1;
                let backoff = Duration::from_secs(1u64 << (attempt - 1));
                emit(json!({
                    "ev": "model.retry",
                    "attempt": attempt,
                    "backoff_secs": backoff.as_secs(),
                    "reason": msg
                }));
                if !sleep_cancellable(backoff, control) {
                    return Err("cancelled".into());
                }
            }
            Err(StreamFailure::Retryable(msg) | StreamFailure::Fatal(msg)) => return Err(msg),
        }
    }
}

enum StreamFailure {
    Retryable(String),
    Fatal(String),
}

fn stream_once(
    base: &str,
    key: &str,
    body_str: &str,
    timeout: Duration,
    control: &Control,
    emit: &mut dyn FnMut(Value),
) -> Result<Reply, StreamFailure> {
    let (tx, rx) = mpsc::sync_channel::<Result<Value, StreamFailure>>(16);
    let url = format!("{base}/chat/completions");
    let auth = format!("Bearer {key}");
    let body_owned = body_str.to_owned();
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(12).min(timeout))
            .timeout_write(Duration::from_secs(30).min(timeout))
            .timeout_read(Duration::from_secs(90).min(timeout))
            .build();
        let r = agent
            .post(&url)
            .set("Content-Type", "application/json")
            .set("Authorization", &auth)
            .send_string(&body_owned);
        match r {
            Ok(r) => {
                if let Some(rcpt) = r.header("x-verirelay-request-id").filter(|s| !s.is_empty()) {
                    let _ = tx.send(Ok(json!({"__relay_receipt": rcpt})));
                }
                if !r
                    .header("content-type")
                    .unwrap_or("")
                    .contains("text/event-stream")
                {
                    let body = r
                        .into_string()
                        .map_err(|e| StreamFailure::Retryable(format!("magpie unreachable: {e}")))
                        .and_then(|s| {
                            serde_json::from_str(&s)
                                .map_err(|e| StreamFailure::Fatal(e.to_string()))
                        });
                    let _ = tx.send(body);
                    return;
                }
                let mut reader = std::io::BufReader::new(r.into_reader());
                let mut raw = Vec::new();
                loop {
                    match read_bounded_line(&mut reader, &mut raw) {
                        Ok(0) => break,
                        Ok(_) => {
                            let line = String::from_utf8_lossy(&raw);
                            if let Some(s) = line.trim().strip_prefix("data:") {
                                if s.trim() == "[DONE]" {
                                    break;
                                }
                                match serde_json::from_str(s.trim()) {
                                    Ok(v) => {
                                        if tx.send(Ok(v)).is_err() {
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        let _ = tx.send(Err(StreamFailure::Fatal(format!(
                                            "stream JSON: {e}"
                                        ))));
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(Err(StreamFailure::Retryable(format!(
                                "magpie unreachable: {e}"
                            ))));
                            break;
                        }
                    }
                }
            }
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                let snippet: String = body.chars().take(300).collect();
                let msg = format!("magpie HTTP {code}: {snippet}");
                let err = if is_retryable_status(code) {
                    StreamFailure::Retryable(msg)
                } else {
                    StreamFailure::Fatal(msg)
                };
                let _ = tx.send(Err(err));
            }
            Err(e) => {
                let _ = tx.send(Err(StreamFailure::Retryable(format!(
                    "magpie unreachable: {e}"
                ))));
            }
        }
    });
    let mut text = String::new();
    let mut reasoning = String::new();
    let mut msg_extras = serde_json::Map::<String, Value>::new();
    let mut calls = std::collections::BTreeMap::<u64, Value>::new();
    let mut usage = Usage::default();
    let mut stream_model: Option<String> = None;
    let mut relay_receipt: Option<String> = None;
    let mut finished = false;
    let mut finish_reason: Option<String> = None;
    loop {
        if control.cancelled() {
            return Err(StreamFailure::Fatal("cancelled".into()));
        }
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(Err(e)) => return Err(e),
            Ok(Ok(v)) => {
                if let Some(rcpt) = v["__relay_receipt"].as_str() {
                    relay_receipt = Some(rcpt.to_owned());
                    continue;
                }
                if stream_model.is_none() {
                    stream_model = v["model"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                }
                if v.pointer("/choices/0/message").is_some() {
                    let mut r = parse_reply(&v).map_err(StreamFailure::Fatal)?;
                    if r.usage.relay_receipt.is_none() {
                        r.usage.relay_receipt = relay_receipt;
                    }
                    if !r.text.is_empty() {
                        emit(json!({"ev": "model.delta", "text": r.text}));
                    }
                    return Ok(r);
                }
                if !v["error"].is_null() {
                    let msg = v["error"].to_string();
                    let low = msg.to_ascii_lowercase();
                    if low.contains("rate") || low.contains("overload") || low.contains("timeout") || low.contains("503") || low.contains("429") {
                        return Err(StreamFailure::Retryable(msg));
                    }
                    return Err(StreamFailure::Fatal(msg));
                }
                if !v["usage"].is_null() {
                    usage = Usage::parse(&v["usage"]);
                }
                if let Some(fr) = v["choices"][0]["finish_reason"].as_str() {
                    finished = true;
                    finish_reason = Some(fr.to_owned());
                } else if !v["choices"][0]["finish_reason"].is_null() {
                    finished = true;
                }
                let delta = &v["choices"][0]["delta"];
                for key in ["extra_content", "thought_signature"] {
                    if let Some(ev) = delta.get(key).filter(|val| !val.is_null()) {
                        msg_extras.insert(key.to_owned(), ev.clone());
                    }
                }
                if let Some(details) = delta.get("reasoning_details").and_then(Value::as_array) {
                    if !details.is_empty() {
                        let entry = msg_extras
                            .entry("reasoning_details".to_owned())
                            .or_insert_with(|| Value::Array(Vec::new()));
                        if let Some(arr) = entry.as_array_mut() {
                            arr.extend(details.iter().cloned());
                        }
                    }
                }
                if let Some(s) = delta["reasoning_content"]
                    .as_str()
                    .or_else(|| delta["reasoning"].as_str())
                    .or_else(|| delta["thinking"].as_str())
                {
                    if !s.is_empty() {
                        reasoning.push_str(s);
                        emit(json!({"ev": "model.reasoning", "text": s}));
                    }
                }
                if let Some(s) = delta["content"].as_str() {
                    if !s.is_empty() {
                        text.push_str(s);
                        emit(json!({"ev": "model.delta", "text": s}));
                    }
                }
                for c in delta["tool_calls"].as_array().into_iter().flatten() {
                    let idx_key = c["index"].as_u64().unwrap_or_else(|| {
                        if let Some(cid) = c["id"].as_str().filter(|s| !s.is_empty()) {
                            calls
                                .iter()
                                .find(|(_, v)| v["id"].as_str() == Some(cid))
                                .map(|(&k, _)| k)
                                .unwrap_or_else(|| calls.len() as u64)
                        } else {
                            calls.keys().next_back().copied().unwrap_or(0)
                        }
                    });
                    let slot = calls
                        .entry(idx_key)
                        .or_insert_with(|| json!({"id":"","function":{"name":"","arguments":""}}));
                    for field in ["id", "function/name", "function/arguments"] {
                        let pointer = format!("/{field}");
                        if let Some(s) = c.pointer(&pointer).and_then(Value::as_str) {
                            let old = slot
                                .pointer(&pointer)
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let next = if field != "function/arguments" && !old.is_empty() {
                                old
                            } else {
                                old + s
                            };
                            *slot.pointer_mut(&pointer).expect("stream slot") = json!(next);
                        }
                    }
                    for extra_k in ["extra_content", "thought_signature"] {
                        if let Some(ev) = c.get(extra_k).filter(|val| !val.is_null()) {
                            if let Some(obj) = slot.as_object_mut() {
                                obj.insert(extra_k.to_owned(), ev.clone());
                            }
                        }
                    }
                    if let Some(sig) = c
                        .pointer("/function/thought_signature")
                        .filter(|val| !val.is_null())
                    {
                        if let Some(obj) = slot.as_object_mut() {
                            obj.entry("thought_signature".to_owned())
                                .or_insert_with(|| sig.clone());
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if !finished {
        return Err(StreamFailure::Retryable(
            "model stream ended before finish_reason".into(),
        ));
    }
    let mut synthetic_msg = json!({
        "content": text,
        "tool_calls": calls.into_values().collect::<Vec<_>>(),
    });
    if let Some(obj) = synthetic_msg.as_object_mut() {
        for (k, v) in msg_extras {
            obj.insert(k, v);
        }
    }
    let mut reply = parse_reply(&json!({"choices": [{"message": synthetic_msg}]}))
        .map_err(StreamFailure::Fatal)?;
    reply.reasoning = reasoning;
    if usage.response_model.is_none() {
        usage.response_model = stream_model;
    }
    usage.relay_receipt = relay_receipt;
    reply.usage = usage;
    reply.finish_reason = finish_reason;
    Ok(reply)
}
