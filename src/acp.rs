//! Agent Client Protocol (ACP) JSON-RPC 2.0 NDJSON stdio adapter (`twig acp`).
//!
//! Enables Zed, JetBrains IDEs, Neovim (Avante/CodeCompanion), and other ACP-compliant
//! editors to drive Twig's durable `Daemon`, multi-model/CLI routing, worktree isolation,
//! `/pin` focus files, and structured `verification` receipts with zero IDE-specific plugins.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

use serde_json::{json, Value};

use crate::config::{paths, HarnessConfig};
use crate::control::Control;
use crate::llm::{Llm, Provider};
use crate::runtime::Daemon;

/// Latest ACP protocol version implemented and verified by Twig.
/// Per the ACP initialization spec, if a client requests an unsupported version
/// (e.g. `999`), Twig responds with `SUPPORTED_ACP_PROTOCOL_VERSION` rather than echoing it.
pub const SUPPORTED_ACP_PROTOCOL_VERSION: u64 = 1;

struct AcpSession {
    sid: String,
    cwd: PathBuf,
    mode: String,
    control: Arc<Control>,
}

pub struct AcpServer<L: Llm> {
    llm: L,
    cfg: HarnessConfig,
    runs_dir: PathBuf,
    default_cwd: PathBuf,
    sessions: HashMap<String, AcpSession>,
    active_controls: Arc<Mutex<HashMap<String, Arc<Control>>>>,
}

fn tool_kind(name: &str) -> &'static str {
    match name {
        "read" | "outline" | "skill" => "read",
        "grep" | "find" | "web_fetch" | "web_search" => "search",
        "edit" | "write" | "apply_patch" => "edit",
        "bash" | "task" => "execute",
        _ => "other",
    }
}

/// Extract text from a stored session message `content` field (string or multimodal array).
fn message_content_text(content: &Value) -> String {
    if let Some(s) = content.as_str() {
        return s.to_owned();
    }
    let Some(items) = content.as_array() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for item in items {
        if let Some(s) = item.as_str().filter(|s| !s.is_empty()) {
            parts.push(s.to_owned());
            continue;
        }
        match item["type"].as_str().unwrap_or("") {
            "text" => {
                if let Some(t) = item["text"].as_str().filter(|s| !s.is_empty()) {
                    parts.push(t.to_owned());
                }
            }
            "image_url" => parts.push("[Image attachment]".to_owned()),
            _ => {}
        }
    }
    parts.join("\n")
}

/// Replay a stored session message chronologically as zero or more ACP `session/update` items.
fn replay_message_updates(msg: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let role = msg["role"].as_str().unwrap_or("");
    match role {
        "user" => {
            if msg["synthetic"].as_bool() == Some(true) {
                return out;
            }
            let text = message_content_text(&msg["content"]);
            let trimmed = text.trim();
            if !trimmed.is_empty()
                && !(trimmed.starts_with("<system-reminder>")
                    && trimmed.ends_with("</system-reminder>"))
            {
                out.push(json!({
                    "sessionUpdate": "user_message_chunk",
                    "content": { "type": "text", "text": text }
                }));
            }
        }
        "assistant" => {
            if let Some(thought) = msg["reasoning_content"]
                .as_str()
                .or_else(|| msg["reasoning"].as_str())
                .filter(|s| !s.is_empty())
            {
                out.push(json!({
                    "sessionUpdate": "agent_thought_chunk",
                    "content": { "type": "text", "text": thought }
                }));
            }
            let text = message_content_text(&msg["content"]);
            if !text.is_empty() {
                out.push(json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": { "type": "text", "text": text }
                }));
            }
            if let Some(calls) = msg["tool_calls"].as_array() {
                for tc in calls {
                    let call_id = tc["id"].as_str().unwrap_or("tool");
                    let tool = tc["function"]["name"]
                        .as_str()
                        .or_else(|| tc["name"].as_str())
                        .unwrap_or("tool");
                    let raw_args = tc["function"]["arguments"]
                        .as_str()
                        .and_then(|s| serde_json::from_str::<Value>(s).ok())
                        .or_else(|| tc.get("args").cloned())
                        .unwrap_or(Value::Null);
                    let title = raw_args["command"]
                        .as_str()
                        .or_else(|| raw_args["path"].as_str())
                        .map(|detail| format!("{tool}: {detail}"))
                        .unwrap_or_else(|| tool.to_owned());
                    out.push(json!({
                        "sessionUpdate": "tool_call",
                        "toolCallId": call_id,
                        "title": title,
                        "kind": tool_kind(tool),
                        "status": "in_progress",
                        "rawInput": raw_args,
                    }));
                }
            }
        }
        "tool" => {
            let call_id = msg["tool_call_id"]
                .as_str()
                .or_else(|| msg["id"].as_str())
                .unwrap_or("tool");
            let text = message_content_text(&msg["content"]);
            let failed = msg["is_error"].as_bool() == Some(true)
                || msg["exit_code"].as_i64().is_some_and(|c| c != 0);
            let mut upd = json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": call_id,
                "status": if failed { "failed" } else { "completed" },
            });
            if !text.is_empty() {
                let clipped: String = text.chars().take(8_192).collect();
                upd["content"] = json!([{
                    "type": "content",
                    "content": { "type": "text", "text": clipped }
                }]);
            }
            out.push(upd);
        }
        _ => {}
    }
    out
}

/// Extract text and embedded file/resource context blocks from an ACP `session/prompt` array.
pub fn extract_acp_prompt_text(prompt: &Value) -> String {
    if let Some(s) = prompt.as_str() {
        return s.to_owned();
    }
    let Some(items) = prompt.as_array() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for item in items {
        let kind = item["type"].as_str().unwrap_or("");
        match kind {
            "text" => {
                if let Some(t) = item["text"].as_str().filter(|s| !s.trim().is_empty()) {
                    parts.push(t.to_owned());
                }
            }
            "resource" => {
                let res = &item["resource"];
                let uri = res["uri"].as_str().unwrap_or("resource");
                if let Some(t) = res["text"].as_str().filter(|s| !s.trim().is_empty()) {
                    let clipped: String = t.chars().take(16_384).collect();
                    parts.push(format!("[IDE Resource: {uri}]\n```\n{clipped}\n```"));
                }
            }
            "resource_link" => {
                let uri = item["uri"].as_str().unwrap_or("");
                let name = item["name"].as_str().unwrap_or(uri);
                if !uri.is_empty() {
                    parts.push(format!("[IDE Resource Link: {name} ({uri})]"));
                }
            }
            _ => {}
        }
    }
    parts.join("\n\n")
}

/// Map a Twig daemon event into an ACP `session/update` payload (if applicable).
pub fn map_daemon_event_to_acp_update(ev: &Value) -> Option<Value> {
    let kind = ev["ev"].as_str()?;
    match kind {
        "model.reasoning" => {
            let text = ev["text"].as_str().filter(|s| !s.is_empty())?;
            Some(json!({
                "sessionUpdate": "agent_thought_chunk",
                "content": { "type": "text", "text": text }
            }))
        }
        "model.delta" => {
            let text = ev["text"].as_str().filter(|s| !s.is_empty())?;
            Some(json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": text }
            }))
        }
        "tool.started" => {
            let call_id = ev["id"].as_str().unwrap_or("tool");
            let tool = ev["tool"].as_str().unwrap_or("tool");
            let title = ev["args"]["command"]
                .as_str()
                .or_else(|| ev["args"]["path"].as_str())
                .map(|detail| format!("{tool}: {detail}"))
                .unwrap_or_else(|| tool.to_owned());
            Some(json!({
                "sessionUpdate": "tool_call",
                "toolCallId": call_id,
                "title": title,
                "kind": tool_kind(tool),
                "status": "in_progress",
                "rawInput": ev.get("args").cloned().unwrap_or(Value::Null),
            }))
        }
        "tool.completed" => {
            let call_id = ev["id"].as_str().unwrap_or("tool");
            let ok = ev["exit_code"].as_i64().is_none_or(|c| c == 0);
            Some(json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": call_id,
                "status": if ok { "completed" } else { "failed" },
            }))
        }
        "todo.updated" => {
            let items = ev["items"].as_array()?;
            let entries: Vec<Value> = items
                .iter()
                .filter_map(|it| {
                    let content = it["content"].as_str().or_else(|| it["text"].as_str())?;
                    let st = match it["status"].as_str().unwrap_or("pending") {
                        "completed" | "done" => "completed",
                        "in_progress" => "in_progress",
                        _ => "pending",
                    };
                    Some(json!({"content": content, "priority": "medium", "status": st}))
                })
                .collect();
            Some(json!({ "sessionUpdate": "plan", "entries": entries }))
        }
        _ => None,
    }
}

impl<L: Llm> AcpServer<L> {
    pub fn new(llm: L, cfg: HarnessConfig, runs_dir: PathBuf, default_cwd: PathBuf) -> Self {
        Self {
            llm,
            cfg,
            runs_dir,
            default_cwd,
            sessions: HashMap::new(),
            active_controls: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn active_controls(&self) -> Arc<Mutex<HashMap<String, Arc<Control>>>> {
        self.active_controls.clone()
    }

    fn register_control(&mut self, sid: &str, control: Arc<Control>) {
        if let Some(sess) = self.sessions.get_mut(sid) {
            sess.control = control.clone();
        }
        if let Ok(mut map) = self.active_controls.lock() {
            map.insert(sid.to_owned(), control);
        }
    }

    fn emit_update(notify: &mut dyn FnMut(Value), session_id: &str, update: Value) {
        notify(json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {
                "sessionId": session_id,
                "update": update,
            }
        }));
    }

    fn emit_available_commands(notify: &mut dyn FnMut(Value), session_id: &str) {
        Self::emit_update(
            notify,
            session_id,
            json!({
                "sessionUpdate": "available_commands_update",
                "availableCommands": [
                    {"name": "pin", "description": "Pin 1..6 focus files into session context perimeter"},
                    {"name": "unpin", "description": "Unpin focus file or `all`"},
                    {"name": "pins", "description": "List currently pinned focus files"},
                ]
            }),
        );
    }

    fn resolve_cwd(&self, params: &Value) -> Result<PathBuf, (i64, String)> {
        match params.get("cwd") {
            None | Some(Value::Null) => Ok(self.default_cwd.clone()),
            Some(v) => {
                let Some(raw) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                    return Err((
                        -32602,
                        format!("invalid cwd: expected non-empty directory path, got {v}"),
                    ));
                };
                let path = PathBuf::from(raw);
                if !path.is_dir() {
                    return Err((
                        -32602,
                        format!("invalid cwd: directory does not exist: {raw}"),
                    ));
                }
                Ok(path)
            }
        }
    }

    fn modes_payload(current: &str) -> Value {
        json!({
            "currentModeId": current,
            "availableModes": [
                {"id": "code", "name": "Code", "description": "Read, edit, run tools, and orchestrate subagents"},
                {"id": "plan", "name": "Plan (Read-only)", "description": "Explore repository and plan without mutating files"}
            ]
        })
    }

    pub fn handle_message(
        &mut self,
        req: &Value,
        notify: &mut dyn FnMut(Value),
    ) -> Option<Value> {
        self.handle_message_with_control(req, None, notify)
    }

    pub fn handle_message_with_control(
        &mut self,
        req: &Value,
        turn_control: Option<Arc<Control>>,
        notify: &mut dyn FnMut(Value),
    ) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        let res: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": SUPPORTED_ACP_PROTOCOL_VERSION,
                "agentInfo": {
                    "name": "twig",
                    "title": "twig",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "agentCapabilities": {
                    "loadSession": true,
                    "promptCapabilities": {
                        "image": false,
                        "audio": false,
                        "embeddedContext": true,
                    },
                },
                "authMethods": [],
            })),
            "authenticate" => Ok(json!({})),
            "session/new" => match self.resolve_cwd(&params) {
                Ok(cwd) => {
                    let sid = paths::session_id();
                    let control = Arc::new(Control::default());
                    self.sessions.insert(
                        sid.clone(),
                        AcpSession {
                            sid: sid.clone(),
                            cwd,
                            mode: "code".into(),
                            control: control.clone(),
                        },
                    );
                    self.register_control(&sid, control);
                    Self::emit_available_commands(notify, &sid);
                    Ok(json!({
                        "sessionId": sid,
                        "modes": Self::modes_payload("code"),
                    }))
                }
                Err(e) => Err(e),
            },
            "session/load" => {
                let sid = params
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let record_exists = self.runs_dir.join(format!("{sid}.jsonl")).is_file();
                let known_in_mem = self.sessions.contains_key(&sid);
                if !paths::valid_session(&sid) {
                    Err((-32602, format!("invalid sessionId {sid:?}")))
                } else if !record_exists && !known_in_mem {
                    Err((-32602, format!("session not found: {sid:?}")))
                } else {
                    match self.resolve_cwd(&params) {
                        Ok(cwd) => {
                            let mut mode = self
                                .sessions
                                .get(&sid)
                                .map(|s| s.mode.clone())
                                .unwrap_or_else(|| "code".to_owned());
                            if record_exists {
                                if let Ok(mut d) =
                                    Daemon::new(&self.llm, &cwd, &self.runs_dir, &sid, &self.cfg)
                                {
                                    if let Ok(hist) =
                                        d.dispatch("session.history", &json!({}), &mut |_| {})
                                    {
                                        mode = if hist["plan"].as_bool() == Some(true) {
                                            "plan".to_owned()
                                        } else {
                                            "code".to_owned()
                                        };
                                        if let Some(msgs) = hist["messages"].as_array() {
                                            for m in msgs {
                                                for upd in replay_message_updates(m) {
                                                    Self::emit_update(notify, &sid, upd);
                                                }
                                            }
                                        }
                                        if let Some(todos) =
                                            hist["todos"].as_array().filter(|t| !t.is_empty())
                                        {
                                            if let Some(plan_upd) = map_daemon_event_to_acp_update(
                                                &json!({"ev": "todo.updated", "items": todos}),
                                            ) {
                                                Self::emit_update(notify, &sid, plan_upd);
                                            }
                                        }
                                    }
                                }
                            }
                            let control = Arc::new(Control::default());
                            self.sessions.insert(
                                sid.clone(),
                                AcpSession {
                                    sid: sid.clone(),
                                    cwd,
                                    mode: mode.clone(),
                                    control: control.clone(),
                                },
                            );
                            self.register_control(&sid, control);
                            Self::emit_available_commands(notify, &sid);
                            Ok(json!({
                                "sessionId": sid,
                                "modes": Self::modes_payload(&mode),
                            }))
                        }
                        Err(e) => Err(e),
                    }
                }
            }
            "session/set_mode" => {
                let sid = params.get("sessionId").and_then(Value::as_str).unwrap_or("");
                let mode = params
                    .get("modeId")
                    .and_then(Value::as_str)
                    .unwrap_or("code");
                if !matches!(mode, "code" | "plan") {
                    Err((-32602, format!("unsupported modeId {mode:?}")))
                } else if let Some(sess) = self.sessions.get_mut(sid) {
                    let cwd = sess.cwd.clone();
                    let sid_owned = sess.sid.clone();
                    let persist = Daemon::new(&self.llm, &cwd, &self.runs_dir, &sid_owned, &self.cfg)
                        .and_then(|mut d| {
                            d.dispatch("mode.set", &json!({"plan": mode == "plan"}), &mut |_| {})
                                .map(|_| ())
                        });
                    if let Err(e) = persist {
                        Err((-32000, e))
                    } else {
                        sess.mode = mode.to_owned();
                        Self::emit_update(
                            notify,
                            sid,
                            json!({"sessionUpdate": "current_mode_update", "currentModeId": mode}),
                        );
                        Ok(json!({}))
                    }
                } else {
                    Err((-32602, format!("unknown sessionId {sid:?}")))
                }
            }
            "session/cancel" => {
                let sid = params.get("sessionId").and_then(Value::as_str).unwrap_or("");
                if let Ok(map) = self.active_controls.lock() {
                    if let Some(ctrl) = map.get(sid) {
                        ctrl.cancel();
                    }
                }
                if let Some(sess) = self.sessions.get(sid) {
                    sess.control.cancel();
                }
                return None;
            }
            "session/prompt" => {
                let sid = params.get("sessionId").and_then(Value::as_str).unwrap_or("");
                let Some(sess) = self.sessions.get(sid) else {
                    return id.map(|req_id| {
                        json!({"jsonrpc": "2.0", "id": req_id, "error": {"code": -32602, "message": format!("unknown sessionId {sid:?}")}})
                    });
                };
                let cwd = sess.cwd.clone();
                let mode = sess.mode.clone();
                let sid_owned = sess.sid.clone();
                let control = turn_control.unwrap_or_else(|| Arc::new(Control::default()));
                self.register_control(&sid_owned, control.clone());

                let prompt_text = extract_acp_prompt_text(&params["prompt"]);
                let mut streamed_any = false;
                let turn_res = (|| -> Result<Value, String> {
                    let mut daemon =
                        Daemon::new(&self.llm, &cwd, &self.runs_dir, &sid_owned, &self.cfg)?
                            .with_control(control.clone());
                    if mode == "plan" {
                        daemon.dispatch("mode.set", &json!({"plan": true}), &mut |_| {})?;
                    }
                    let role = if mode == "plan" { "plan" } else { "code" };
                    daemon.dispatch(
                        "turn",
                        &json!({"input": prompt_text, "role": role}),
                        &mut |ev| {
                            if ev["ev"] == "model.delta" {
                                streamed_any = true;
                            }
                            if let Some(upd) = map_daemon_event_to_acp_update(&ev) {
                                Self::emit_update(notify, &sid_owned, upd);
                            }
                        },
                    )
                })();
                match turn_res {
                    Ok(out) => {
                        if !streamed_any && !control.cancelled() {
                            if let Some(txt) = out["text"].as_str().filter(|s| !s.is_empty()) {
                                Self::emit_update(
                                    notify,
                                    &sid_owned,
                                    json!({
                                        "sessionUpdate": "agent_message_chunk",
                                        "content": {"type": "text", "text": txt}
                                    }),
                                );
                            }
                        }
                        let stop_reason = if control.cancelled() {
                            "cancelled"
                        } else {
                            match out["reason"].as_str().unwrap_or("final") {
                                "cancelled" => "cancelled",
                                "max_turns" | "budget" | "budget_exhausted" => "max_turn_requests",
                                "awaiting_approval" | "verify_failed" => "refusal",
                                _ => "end_turn",
                            }
                        };
                        Ok(json!({
                            "stopReason": stop_reason,
                            "_meta": {
                                "verified": out.get("verified").cloned().unwrap_or(Value::Null),
                                "verification": out.get("verification").cloned().unwrap_or(Value::Null),
                            }
                        }))
                    }
                    Err(e) if control.cancelled() || e.contains("cancelled") => {
                        Ok(json!({ "stopReason": "cancelled" }))
                    }
                    Err(e) => Err((-32000, e)),
                }
            }
            other => Err((-32601, format!("method not found: {other}"))),
        };

        let req_id = id?;
        Some(match res {
            Ok(result) => json!({"jsonrpc": "2.0", "id": req_id, "result": result}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": message}})
            }
        })
    }
}

fn write_acp_line<W: Write>(out: &Arc<Mutex<W>>, msg: &Value) -> io::Result<()> {
    let mut guard = out
        .lock()
        .map_err(|_| io::Error::other("acp output lock poisoned"))?;
    writeln!(guard, "{msg}")?;
    guard.flush()
}

/// Concurrent NDJSON ACP transport loop: a dedicated reader thread intercepts `session/cancel`
/// notifications immediately (signaling the in-flight `Daemon`'s `Control`) while the worker
/// thread executes `session/prompt` turns and streams `session/update` notifications.
pub fn serve_acp_loop<L: Llm + Send>(
    server: &mut AcpServer<L>,
    input: impl BufRead,
    out: impl Write + Send,
) -> io::Result<()> {
    let output = Arc::new(Mutex::new(out));
    let active_controls = server.active_controls();
    let (tx, rx) = mpsc::channel::<(Value, Option<Arc<Control>>)>();

    std::thread::scope(|scope| {
        let worker_out = output.clone();
        let worker = scope.spawn(move || -> io::Result<()> {
            while let Ok((req, turn_ctrl)) = rx.recv() {
                let mut send = |msg: Value| {
                    let _ = write_acp_line(&worker_out, &msg);
                };
                if let Some(resp) = server.handle_message_with_control(&req, turn_ctrl, &mut send) {
                    write_acp_line(&worker_out, &resp)?;
                }
            }
            Ok(())
        });

        for line in input.lines() {
            let Ok(raw) = line else {
                break;
            };
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let req: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(e) => {
                    let err = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": {"code": -32700, "message": format!("parse error: {e}")}
                    });
                    write_acp_line(&output, &err)?;
                    continue;
                }
            };
            let method = req.get("method").and_then(Value::as_str).unwrap_or("");
            if method == "session/cancel" {
                let sid = req["params"]["sessionId"].as_str().unwrap_or("");
                if let Ok(map) = active_controls.lock() {
                    if let Some(ctrl) = map.get(sid) {
                        ctrl.cancel();
                    }
                }
                continue;
            }
            let turn_ctrl = if method == "session/prompt" {
                let sid = req["params"]["sessionId"].as_str().unwrap_or("");
                if !sid.is_empty() {
                    let ctrl = Arc::new(Control::default());
                    if let Ok(mut map) = active_controls.lock() {
                        map.insert(sid.to_owned(), ctrl.clone());
                    }
                    Some(ctrl)
                } else {
                    None
                }
            } else {
                None
            };
            if tx.send((req, turn_ctrl)).is_err() {
                break;
            }
        }

        if let Ok(map) = active_controls.lock() {
            for ctrl in map.values() {
                ctrl.close_input();
            }
        }
        drop(tx);
        worker
            .join()
            .map_err(|_| io::Error::other("acp worker panicked"))?
    })
}

/// Run the blocking NDJSON ACP JSON-RPC 2.0 server on stdin/stdout (`twig acp [--repo DIR]`).
pub fn run_acp_stdio(args: &[String]) -> Result<(), String> {
    let mut default_cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut i = 0;
    while i < args.len() {
        if matches!(args[i].as_str(), "--repo" | "-C") {
            if let Some(p) = args.get(i + 1) {
                default_cwd = PathBuf::from(p);
                i += 2;
                continue;
            }
        }
        i += 1;
    }
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs_dir = paths::state_dir().join("sessions");
    let mut server = AcpServer::new(provider, cfg, runs_dir, default_cwd);

    let stdin = io::stdin();
    let stdout = io::stdout();
    serve_acp_loop(&mut server, stdin.lock(), stdout).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::stub::StubLlm;
    use crate::llm::{Reply, Roles};
    use crate::record::Record;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    fn temp_test_dir(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "twig-acp-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn acp_initialize_negotiates_supported_version_and_handles_prompts() {
        let base = temp_test_dir("init");
        let repo = base.join("repo");
        let runs = base.join("runs");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::write(repo.join("Cargo.toml"), "[package]\nname=\"demo\"\n").unwrap();
        std::fs::write(repo.join("lib.rs"), "pub fn hi() {}\n").unwrap();

        let stub = StubLlm::new(vec![StubLlm::text("ACP verified reply")]);
        let mut srv = AcpServer::new(stub, HarnessConfig::default(), runs, repo.clone());
        let mut notes = Vec::new();

        // 1. Unsupported future protocolVersion (e.g. 999) MUST return Twig's supported version (1), not echo 999
        let init_999 = srv
            .handle_message(
                &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":999}}),
                &mut |n| notes.push(n),
            )
            .unwrap();
        assert_eq!(init_999["result"]["protocolVersion"], SUPPORTED_ACP_PROTOCOL_VERSION);
        assert_eq!(init_999["result"]["agentInfo"]["name"], "twig");
        assert_eq!(init_999["result"]["agentCapabilities"]["loadSession"], true);

        // 2. session/new
        let created = srv
            .handle_message(
                &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{"cwd": repo.to_str().unwrap()}}),
                &mut |n| notes.push(n),
            )
            .unwrap();
        let sid = created["result"]["sessionId"].as_str().unwrap().to_owned();
        assert!(!sid.is_empty());

        // 3. session/prompt with /pin slash command (handled without calling LLM)
        let pin_resp = srv
            .handle_message(
                &json!({"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"sessionId": sid, "prompt": [{"type":"text","text":"/pin lib.rs"}]}}),
                &mut |n| notes.push(n),
            )
            .unwrap();
        assert_eq!(pin_resp["result"]["stopReason"], "end_turn");

        // 4. session/prompt with embedded IDE resource block
        notes.clear();
        let prompt_resp = srv
            .handle_message(
                &json!({
                    "jsonrpc":"2.0","id":4,"method":"session/prompt",
                    "params":{
                        "sessionId": sid,
                        "prompt":[
                            {"type":"resource","resource":{"uri":"file:///repo/lib.rs","text":"pub fn hi() {}"}},
                            {"type":"text","text":"Explain hi()"}
                        ]
                    }
                }),
                &mut |n| notes.push(n),
            )
            .unwrap();
        assert_eq!(prompt_resp["result"]["stopReason"], "end_turn");
        assert!(notes.iter().any(|n| n["params"]["update"]["sessionUpdate"] == "agent_message_chunk"));

        // 5. Event mapping check for tool_call / tool_call_update
        let tc = map_daemon_event_to_acp_update(&json!({"ev":"tool.started","id":"t1","tool":"bash","args":{"command":"cargo test"}})).unwrap();
        assert_eq!(tc["sessionUpdate"], "tool_call");
        assert_eq!(tc["kind"], "execute");
        let tu = map_daemon_event_to_acp_update(&json!({"ev":"tool.completed","id":"t1","exit_code":0})).unwrap();
        assert_eq!(tu["status"], "completed");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn acp_session_load_replays_full_history_over_24_messages_and_non_text_blocks() {
        let base = temp_test_dir("load");
        let repo = base.join("repo");
        let runs = base.join("runs");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(&runs).unwrap();

        let sid = paths::session_id();
        {
            let (mut record, _) =
                Record::open_with_rows(runs.join(format!("{sid}.jsonl")), sid.clone()).unwrap();
            let mut msgs = Vec::new();
            // Seed 16 full turns (33 messages total) + reasoning + tool_call + tool output
            for idx in 0..16 {
                msgs.push(json!({"role": "user", "content": format!("user-turn-{idx}")}));
                if idx == 0 {
                    msgs.push(json!({
                        "role": "assistant",
                        "reasoning_content": "Inspecting lib.rs first",
                        "content": "assistant-turn-0",
                        "tool_calls": [{
                            "id": "call_0",
                            "type": "function",
                            "function": {"name": "read", "arguments": "{\"path\":\"lib.rs\"}"}
                        }]
                    }));
                    msgs.push(json!({
                        "role": "tool",
                        "tool_call_id": "call_0",
                        "content": "pub fn hi() {}"
                    }));
                } else {
                    msgs.push(json!({"role": "assistant", "content": format!("assistant-turn-{idx}")}));
                }
            }
            record
                .append("messages.checkpoint", json!({"messages": msgs}))
                .unwrap();
        }

        let mut srv = AcpServer::new(
            StubLlm::new(vec![]),
            HarnessConfig::default(),
            runs,
            repo.clone(),
        );
        let mut updates = Vec::new();
        let resp = srv
            .handle_message(
                &json!({"jsonrpc":"2.0","id":10,"method":"session/load","params":{"sessionId": sid, "cwd": repo.to_str().unwrap()}}),
                &mut |n| updates.push(n["params"]["update"].clone()),
            )
            .unwrap();
        assert_eq!(resp["result"]["sessionId"], sid);

        // Verify message 0 (beyond the old 24-message window!) AND message 15 are both replayed in order
        let first_user_pos = updates
            .iter()
            .position(|u| u["sessionUpdate"] == "user_message_chunk" && u["content"]["text"] == "user-turn-0");
        let last_asst_pos = updates
            .iter()
            .position(|u| u["sessionUpdate"] == "agent_message_chunk" && u["content"]["text"] == "assistant-turn-15");
        assert!(first_user_pos.is_some(), "earliest message user-turn-0 must not be truncated");
        assert!(last_asst_pos.is_some(), "latest message assistant-turn-15 must be replayed");
        assert!(first_user_pos.unwrap() < last_asst_pos.unwrap());

        // Verify reasoning, tool_call, and tool_call_update were all replayed
        assert!(updates.iter().any(|u| u["sessionUpdate"] == "agent_thought_chunk" && u["content"]["text"] == "Inspecting lib.rs first"));
        assert!(updates.iter().any(|u| u["sessionUpdate"] == "tool_call" && u["toolCallId"] == "call_0" && u["kind"] == "read"));
        assert!(updates.iter().any(|u| u["sessionUpdate"] == "tool_call_update" && u["toolCallId"] == "call_0" && u["status"] == "completed"));

        let _ = std::fs::remove_dir_all(&base);
    }

    struct SlowCancelableLlm {
        roles: Roles,
        entered: Arc<AtomicBool>,
    }

    impl Llm for SlowCancelableLlm {
        fn complete(
            &self,
            _model: &str,
            _system: &str,
            _messages: &[Value],
            _tools: Option<&Value>,
        ) -> Result<Reply, String> {
            Ok(Reply {
                text: "done".into(),
                reasoning: String::new(),
                calls: Vec::new(),
                usage: Default::default(),
                extras: Default::default(),
                finish_reason: Some("stop".into()),
            })
        }

        fn stream(
            &self,
            _model: &str,
            _system: &str,
            _messages: &[Value],
            _tools: Option<&Value>,
            control: &Control,
            _emit: &mut dyn FnMut(Value),
        ) -> Result<Reply, String> {
            self.entered.store(true, Ordering::SeqCst);
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(5) {
                if control.cancelled() {
                    return Err("cancelled".into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(Reply {
                text: "slow-uninterrupted-output".into(),
                reasoning: String::new(),
                calls: Vec::new(),
                usage: Default::default(),
                extras: Default::default(),
                finish_reason: Some("stop".into()),
            })
        }

        fn roles(&self) -> &Roles {
            &self.roles
        }

        fn calls(&self) -> u64 {
            1
        }
    }

    #[test]
    fn acp_stdio_loop_cancels_inflight_prompt_immediately() {
        let base = temp_test_dir("cancel");
        let repo = base.join("repo");
        let runs = base.join("runs");
        std::fs::create_dir_all(&repo).unwrap();

        let entered = Arc::new(AtomicBool::new(false));
        let llm = SlowCancelableLlm {
            roles: Roles::default(),
            entered: entered.clone(),
        };
        let mut srv = AcpServer::new(llm, HarnessConfig::default(), runs, repo.clone());

        // Pre-create session so we know its sessionId before starting the concurrent pipe
        let created = srv
            .handle_message(
                &json!({"jsonrpc":"2.0","id":1,"method":"session/new","params":{"cwd": repo.to_str().unwrap()}}),
                &mut |_| {},
            )
            .unwrap();
        let sid = created["result"]["sessionId"].as_str().unwrap().to_owned();

        // Real OS-like concurrent pipe via mpsc-backed Read/Write adapters
        let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
        let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();

        struct ChanReader {
            rx: mpsc::Receiver<Vec<u8>>,
            buf: Vec<u8>,
            pos: usize,
        }
        impl io::Read for ChanReader {
            fn read(&mut self, dst: &mut [u8]) -> io::Result<usize> {
                while self.pos >= self.buf.len() {
                    match self.rx.recv() {
                        Ok(chunk) => {
                            self.buf = chunk;
                            self.pos = 0;
                        }
                        Err(_) => return Ok(0),
                    }
                }
                let n = dst.len().min(self.buf.len() - self.pos);
                dst[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }
        struct ChanWriter(mpsc::Sender<Vec<u8>>);
        impl io::Write for ChanWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                let _ = self.0.send(buf.to_vec());
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let start = Instant::now();
        std::thread::scope(|s| {
            let entered_flag = entered.clone();
            let sid_for_client = sid.clone();
            let client = s.spawn(move || {
                let prompt_line = format!(
                    "{}\n",
                    json!({
                        "jsonrpc": "2.0",
                        "id": 42,
                        "method": "session/prompt",
                        "params": {"sessionId": sid_for_client, "prompt": [{"type": "text", "text": "Long task"}]}
                    })
                );
                in_tx.send(prompt_line.into_bytes()).unwrap();

                // Wait until SlowCancelableLlm::stream is genuinely executing mid-flight
                let wait_enter = Instant::now();
                while !entered_flag.load(Ordering::SeqCst)
                    && wait_enter.elapsed() < Duration::from_secs(2)
                {
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(entered_flag.load(Ordering::SeqCst), "turn must enter stream()");

                // Send IDE Stop (`session/cancel`) while `session/prompt` is blocked!
                let cancel_line = format!(
                    "{}\n",
                    json!({
                        "jsonrpc": "2.0",
                        "method": "session/cancel",
                        "params": {"sessionId": sid_for_client}
                    })
                );
                in_tx.send(cancel_line.into_bytes()).unwrap();
                drop(in_tx);
            });

            serve_acp_loop(
                &mut srv,
                io::BufReader::new(ChanReader {
                    rx: in_rx,
                    buf: Vec::new(),
                    pos: 0,
                }),
                ChanWriter(out_tx),
            )
            .unwrap();
            client.join().unwrap();
        });

        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_millis(1200),
            "session/cancel must interrupt 5s stream immediately, took {elapsed:?}"
        );

        let mut raw_out = Vec::new();
        while let Ok(chunk) = out_rx.try_recv() {
            raw_out.extend_from_slice(&chunk);
        }
        let lines: Vec<Value> = String::from_utf8_lossy(&raw_out)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let prompt_reply = lines
            .iter()
            .find(|v| v["id"] == 42)
            .expect("must receive JSON-RPC response for session/prompt id=42");
        assert_eq!(prompt_reply["result"]["stopReason"], "cancelled");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn acp_validates_explicit_cwd_persists_plan_mode_and_rejects_missing_session() {
        let base = temp_test_dir("strict");
        let default_repo = base.join("default-repo");
        let runs = base.join("runs");
        std::fs::create_dir_all(&default_repo).unwrap();
        std::fs::create_dir_all(&runs).unwrap();
        std::fs::write(default_repo.join("default-only.txt"), "secret\n").unwrap();

        let missing_dir = base.join("does-not-exist");
        let mut srv = AcpServer::new(
            StubLlm::new(vec![]),
            HarnessConfig::default(),
            runs.clone(),
            default_repo.clone(),
        );

        // 1. Explicit non-existent cwd MUST fail with -32602 instead of silently falling back to default_repo
        let bad_cwd = srv
            .handle_message(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "session/new",
                    "params": {"cwd": missing_dir.to_str().unwrap()}
                }),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(bad_cwd["error"]["code"], -32602);
        assert!(bad_cwd["result"].is_null());

        // 2. Loading a never-created session in a fresh state dir MUST fail with -32602
        let missing_load = srv
            .handle_message(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "session/load",
                    "params": {"sessionId": "never-created-session"}
                }),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(missing_load["error"]["code"], -32602);
        assert!(missing_load["result"].is_null());

        // 3. Omitting cwd uses default_repo; switching to `plan` persists across both same-server and fresh-server session/load
        let created = srv
            .handle_message(
                &json!({"jsonrpc": "2.0", "id": 3, "method": "session/new", "params": {}}),
                &mut |_| {},
            )
            .unwrap();
        let sid = created["result"]["sessionId"].as_str().unwrap().to_owned();
        assert_eq!(created["result"]["modes"]["currentModeId"], "code");

        let mut mode_notes = Vec::new();
        let set_res = srv
            .handle_message(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "session/set_mode",
                    "params": {"sessionId": sid, "modeId": "plan"}
                }),
                &mut |n| mode_notes.push(n),
            )
            .unwrap();
        assert!(set_res["error"].is_null());
        assert!(mode_notes
            .iter()
            .any(|n| n["params"]["update"]["currentModeId"] == "plan"));

        // Immediate reload in same server
        let reloaded_same = srv
            .handle_message(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 5,
                    "method": "session/load",
                    "params": {"sessionId": sid}
                }),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(reloaded_same["result"]["modes"]["currentModeId"], "plan");

        // Fresh server reload from disk ledger
        let mut srv2 = AcpServer::new(
            StubLlm::new(vec![]),
            HarnessConfig::default(),
            runs,
            default_repo,
        );
        let reloaded_fresh = srv2
            .handle_message(
                &json!({
                    "jsonrpc": "2.0",
                    "id": 6,
                    "method": "session/load",
                    "params": {"sessionId": sid}
                }),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(reloaded_fresh["result"]["modes"]["currentModeId"], "plan");

        let _ = std::fs::remove_dir_all(&base);
    }
}
