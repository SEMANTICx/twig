//! Control plane extensions for `twig web` inspired by Rex, Herdr, and Moshi:
//! 1. **Client Registry & Remote Control Action Bus** (Rex): connected desktop/mobile/TUI clients
//!    advertise capabilities (`focus_session`, `open_diff`, `open_preview`, `toast`, etc.) gated
//!    by an explicit `remote_control` opt-in, so agents or operators can drive any/all clients.
//! 2. **Self-Describing Control API** (Rex / Herdr OpenRPC): single method catalog serving both
//!    `GET /api/control/schema` and `POST /api/control/call`, plus `twig api` / `twig client` /
//!    `twig events` CLI commands.
//! 3. **512-Event Sequenced SSE Ring Buffer** (Herdr `EventHub`): enables seamless mobile/Wi-Fi->5G
//!    reconnection via `Last-Event-ID` replay with explicit `events_lost` resync notice.
//! 4. **Blocked-Session Safety Guard** (Herdr-core): refuses injecting ordinary prompts into a
//!    session currently waiting on a permission/question dialog unless `force: true`.
//! 5. **Safe Loopback Dev-Server Reverse Proxy** (Moshi): `/api/preview/<port>/<path>` proxies
//!    only `127.0.0.1:1024..=65535` (zero SSRF) so mobile/remote users preview local dev servers.
//! 6. **Privacy-Safe Push Webhook** (Moshi): `--notify-webhook` / `TWIG_NOTIFY_WEBHOOK` posts
//!    minimal alerts (never leaking code/prompts unless `--notify-include-body` is explicitly set).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;

use super::{
    dispatch_background_turn, resolve_session_approval, workspace, WebState, MAX_SSE_CLIENTS,
};

const MAX_EVENT_RING: usize = 512;
const CLIENT_TTL_MS: u64 = 120_000;
const MAX_PREVIEW_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOC_BYTES: usize = 256 * 1024;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Debug)]
pub(super) struct ClientRecord {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub active_sid: Option<String>,
    pub focused: bool,
    pub has_draft: bool,
    pub remote_control: bool,
    pub actions: Vec<String>,
    pub connected_at_ms: u64,
    pub last_seen_ms: u64,
}

impl ClientRecord {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "label": self.label,
            "kind": self.kind,
            "active_sid": self.active_sid,
            "focused": self.focused,
            "has_draft": self.has_draft,
            "remote_control": self.remote_control,
            "actions": self.actions,
            "connected_at_ms": self.connected_at_ms,
            "last_seen_ms": self.last_seen_ms,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ControlDoc {
    version: u64,
    updated_at_ms: u64,
    value: Value,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ReplayResult {
    Events(Vec<(u64, String)>),
    Lost { oldest: u64, latest: u64 },
}

#[derive(Default)]
pub(super) struct EventRing {
    next_seq: u64,
    entries: VecDeque<(u64, String)>,
}

impl EventRing {
    pub(super) fn push(&mut self, payload: String) -> u64 {
        self.next_seq = self.next_seq.saturating_add(1);
        let seq = self.next_seq;
        if self.entries.len() >= MAX_EVENT_RING {
            self.entries.pop_front();
        }
        self.entries.push_back((seq, payload));
        seq
    }

    pub(super) fn latest_seq(&self) -> u64 {
        self.next_seq
    }

    pub(super) fn replay_after(&self, last_id: u64) -> ReplayResult {
        if last_id == 0 || last_id == self.next_seq {
            return ReplayResult::Events(Vec::new());
        }
        if last_id > self.next_seq {
            let oldest = self.entries.front().map_or(1, |(s, _)| *s);
            return ReplayResult::Lost {
                oldest,
                latest: self.next_seq,
            };
        }
        let Some(&(oldest, _)) = self.entries.front() else {
            return ReplayResult::Lost {
                oldest: 1,
                latest: self.next_seq,
            };
        };
        if last_id + 1 < oldest {
            return ReplayResult::Lost {
                oldest,
                latest: self.next_seq,
            };
        }
        let missed = self
            .entries
            .iter()
            .filter(|(seq, _)| *seq > last_id)
            .cloned()
            .collect();
        ReplayResult::Events(missed)
    }

    pub(super) fn recent(&self, limit: usize, sid_filter: Option<&str>) -> Vec<Value> {
        let cap = limit.clamp(1, MAX_EVENT_RING);
        let mut out = Vec::new();
        for (seq, raw) in self.entries.iter().rev() {
            if let Ok(mut v) = serde_json::from_str::<Value>(raw) {
                if let Some(want) = sid_filter {
                    if v.get("sid").and_then(Value::as_str) != Some(want) {
                        continue;
                    }
                }
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("seq".into(), json!(seq));
                }
                out.push(v);
                if out.len() >= cap {
                    break;
                }
            }
        }
        out.reverse();
        out
    }
}

use super::notify::WebhookStore;
#[cfg(test)]
use super::notify::build_webhook_payload;

type AckWaiter = Arc<(Mutex<Option<Value>>, Condvar)>;

pub(super) struct ControlPlane {
    pub(super) ring: Mutex<EventRing>,
    clients: Mutex<HashMap<String, ClientRecord>>,
    blocked_sids: Mutex<HashMap<String, String>>,
    ack_waiters: Mutex<HashMap<String, AckWaiter>>,
    docs_lock: Mutex<()>,
    docs_path: PathBuf,
    next_action_id: std::sync::atomic::AtomicU64,
    pub(super) webhook: WebhookStore,
}

impl Default for ControlPlane {
    fn default() -> Self {
        Self {
            ring: Mutex::new(EventRing::default()),
            clients: Mutex::new(HashMap::new()),
            blocked_sids: Mutex::new(HashMap::new()),
            ack_waiters: Mutex::new(HashMap::new()),
            docs_lock: Mutex::new(()),
            docs_path: paths::state_dir().join("control-docs.json"),
            next_action_id: std::sync::atomic::AtomicU64::new(1),
            webhook: WebhookStore::default(),
        }
    }
}

impl ControlPlane {

    /// Update blocked-session state and fire privacy-safe external push webhooks when attention is needed.
    pub(super) fn observe_event_side_effects(&self, ev: &Value, repo_label: &str) {
        let ev_name = ev.get("ev").and_then(Value::as_str).unwrap_or("");
        let sid = ev.get("sid").and_then(Value::as_str).unwrap_or("");
        if sid.is_empty() {
            return;
        }
        match ev_name {
            "approval.requested" | "approval.needed" => {
                let tool = ev
                    .get("name")
                    .or_else(|| ev.get("tool"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                if let Ok(mut b) = self.blocked_sids.lock() {
                    b.insert(sid.to_owned(), tool.to_owned());
                }
                self.maybe_notify_webhook("blocked", sid, repo_label, ev);
            }
            "turn.completed" if ev.get("reason").and_then(Value::as_str) == Some("awaiting_parent") => {
                if let Ok(mut b) = self.blocked_sids.lock() {
                    b.insert(sid.to_owned(), "awaiting_parent".to_owned());
                }
                self.maybe_notify_webhook("blocked", sid, repo_label, ev);
            }
            "approval.resolved" | "session.started" | "session.settled" => {
                if let Ok(mut b) = self.blocked_sids.lock() {
                    b.remove(sid);
                }
            }
            "session.idle" => {
                if let Ok(mut b) = self.blocked_sids.lock() {
                    b.remove(sid);
                }
                let kind = if ev.get("error").is_some_and(|e| !e.is_null()) {
                    "error"
                } else {
                    "done"
                };
                self.maybe_notify_webhook(kind, sid, repo_label, ev);
            }
            _ => {}
        }
    }

    #[cfg(test)]
    pub(super) fn record_event(&self, ev: &Value, payload: String, repo_label: &str) -> u64 {
        let seq = self.ring.lock().map(|mut r| r.push(payload)).unwrap_or(0);
        self.observe_event_side_effects(ev, repo_label);
        seq
    }

    pub(super) fn blocked_reason(&self, sid: &str) -> Option<String> {
        self.blocked_sids
            .lock()
            .ok()
            .and_then(|b| b.get(sid).cloned())
    }

    pub(super) fn active_draft_holder(&self, sid: &str, sender_id: Option<&str>) -> Option<String> {
        let mut map = self.clients.lock().ok()?;
        Self::prune_stale_clients(&mut map);
        map.values()
            .find(|c| {
                c.focused
                    && c.has_draft
                    && c.active_sid.as_deref() == Some(sid)
                    && sender_id != Some(c.id.as_str())
            })
            .map(|c| format!("{} ({})", c.label, c.id))
    }

    fn prune_stale_clients(map: &mut HashMap<String, ClientRecord>) {
        let cutoff = now_ms().saturating_sub(CLIENT_TTL_MS);
        map.retain(|_, c| c.last_seen_ms >= cutoff);
    }

    fn is_session_focused_on_desktop(&self, sid: &str) -> bool {
        let Ok(mut map) = self.clients.lock() else {
            return false;
        };
        Self::prune_stale_clients(&mut map);
        map.values().any(|c| {
            c.kind != "mobile" && c.focused && c.active_sid.as_deref() == Some(sid)
        })
    }

    fn maybe_notify_webhook(&self, state_kind: &str, sid: &str, repo_label: &str, ev: &Value) {
        if state_kind != "blocked" && self.is_session_focused_on_desktop(sid) {
            return;
        }
        self.webhook.spawn_notify(state_kind, sid, repo_label, ev);
    }
}

pub(super) fn register_client(req: &Value, state: &WebState) -> Result<Value, String> {
    let id = req
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .ok_or("missing or invalid client id")?
        .to_owned();
    let label = req
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or("Web Cockpit")
        .chars()
        .take(64)
        .collect::<String>();
    let kind = req
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| matches!(*k, "web" | "mobile" | "tui" | "cli"))
        .unwrap_or("web")
        .to_owned();
    let active_sid = req
        .get("active_sid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let focused = req.get("focused").and_then(Value::as_bool).unwrap_or(false);
    let has_draft = req.get("has_draft").and_then(Value::as_bool).unwrap_or(false);
    let remote_control = req
        .get("remote_control")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let actions: Vec<String> = req
        .get("actions")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .take(32)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let now = now_ms();
    let record = {
        let mut map = state.control.clients.lock().map_err(|e| e.to_string())?;
        ControlPlane::prune_stale_clients(&mut map);
        let connected_at_ms = map.get(&id).map(|c| c.connected_at_ms).unwrap_or(now);
        let rec = ClientRecord {
            id: id.clone(),
            label,
            kind,
            active_sid,
            focused,
            has_draft,
            remote_control,
            actions,
            connected_at_ms,
            last_seen_ms: now,
        };
        map.insert(id, rec.clone());
        rec
    };
    Ok(json!({"ok": true, "client": record.to_json()}))
}

pub(super) fn list_clients(state: &WebState) -> Value {
    let Ok(mut map) = state.control.clients.lock() else {
        return json!({"clients": []});
    };
    ControlPlane::prune_stale_clients(&mut map);
    let mut rows: Vec<ClientRecord> = map.values().cloned().collect();
    rows.sort_by(|a, b| b.focused.cmp(&a.focused).then_with(|| b.last_seen_ms.cmp(&a.last_seen_ms)));
    json!({"clients": rows.iter().map(ClientRecord::to_json).collect::<Vec<_>>()})
}

pub(super) fn inspect_client(id: &str, state: &WebState) -> Result<Value, String> {
    let mut map = state.control.clients.lock().map_err(|e| e.to_string())?;
    ControlPlane::prune_stale_clients(&mut map);
    let rec = map
        .get(id)
        .ok_or_else(|| format!("client not found: {id}"))?;
    Ok(json!({"client": rec.to_json()}))
}

pub(super) fn call_client_action(req: &Value, state: &WebState) -> Result<Value, String> {
    let target = req
        .get("target")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("active");
    let action = req
        .get("action")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64)
        .ok_or("missing action name")?;
    let args = req.get("args").cloned().unwrap_or_else(|| json!({}));
    let wait_ms = req
        .get("wait_ms")
        .and_then(Value::as_u64)
        .unwrap_or(if target == "all" { 0 } else { 2_500 })
        .min(10_000);

    let targets: Vec<String> = {
        let mut map = state.control.clients.lock().map_err(|e| e.to_string())?;
        ControlPlane::prune_stale_clients(&mut map);
        match target {
            "all" => map
                .values()
                .filter(|c| c.remote_control)
                .map(|c| c.id.clone())
                .collect(),
            "active" => {
                let mut elig: Vec<&ClientRecord> =
                    map.values().filter(|c| c.remote_control).collect();
                elig.sort_by(|a, b| {
                    b.focused
                        .cmp(&a.focused)
                        .then_with(|| b.last_seen_ms.cmp(&a.last_seen_ms))
                });
                elig.first().map(|c| vec![c.id.clone()]).unwrap_or_default()
            }
            explicit => {
                let rec = map
                    .get(explicit)
                    .ok_or_else(|| format!("client not found: {explicit}"))?;
                if !rec.remote_control {
                    return Err(format!(
                        "client `{explicit}` has Remote Control disabled (enable it in Web Settings)"
                    ));
                }
                vec![rec.id.clone()]
            }
        }
    };
    if targets.is_empty() {
        return Err("no connected clients with Remote Control enabled".into());
    }

    let aid = format!(
        "act-{}",
        state
            .control
            .next_action_id
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let waiter = if wait_ms > 0 && targets.len() == 1 {
        let w: AckWaiter = Arc::new((Mutex::new(None), Condvar::new()));
        if let Ok(mut m) = state.control.ack_waiters.lock() {
            m.insert(aid.clone(), w.clone());
        }
        Some(w)
    } else {
        None
    };

    broadcast_sse_raw(
        state,
        &json!({
            "ev": "client.action",
            "action_id": aid,
            "targets": targets,
            "action": action,
            "args": args,
        }),
    );

    let ack = if let Some(w) = waiter {
        let (lock, cv) = &*w;
        let result = lock
            .lock()
            .ok()
            .and_then(|g| {
                if g.is_some() {
                    g.clone()
                } else {
                    cv.wait_timeout(g, Duration::from_millis(wait_ms))
                        .ok()
                        .and_then(|(g2, _)| g2.clone())
                }
            });
        if let Ok(mut m) = state.control.ack_waiters.lock() {
            m.remove(&aid);
        }
        result
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "action_id": aid,
        "targets": targets,
        "action": action,
        "ack": ack,
    }))
}

pub(super) fn record_client_ack(req: &Value, state: &WebState) -> Result<Value, String> {
    let aid = req
        .get("action_id")
        .and_then(Value::as_str)
        .ok_or("missing action_id")?;
    let waiter = state
        .control
        .ack_waiters
        .lock()
        .ok()
        .and_then(|m| m.get(aid).cloned());
    if let Some(w) = waiter {
        let (lock, cv) = &*w;
        if let Ok(mut g) = lock.lock() {
            *g = Some(json!({
                "client_id": req.get("client_id").cloned().unwrap_or(Value::Null),
                "ok": req.get("ok").and_then(Value::as_bool).unwrap_or(true),
                "result": req.get("result").cloned().unwrap_or(Value::Null),
                "error": req.get("error").cloned().unwrap_or(Value::Null),
            }));
            cv.notify_all();
        }
    }
    Ok(json!({"ok": true}))
}

/// Self-describing OpenRPC-compatible method catalog (`GET /api/control/schema`).
pub(super) fn control_schema() -> Value {
    json!({
        "openrpc": "1.3.2",
        "info": {
            "title": "Twig Control Plane API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Self-describing RPC for driving twig sessions and connected desktop/mobile clients."
        },
        "methods": [
            {
                "name": "clients.list",
                "summary": "List connected web/mobile/TUI clients, focus state, Remote Control status, and actions.",
                "params": {"type": "object", "properties": {}, "additionalProperties": false},
                "example": "twig api call clients.list"
            },
            {
                "name": "clients.inspect",
                "summary": "Inspect one connected client by ID.",
                "params": {"type": "object", "required": ["id"], "properties": {"id": {"type": "string"}}},
                "example": "twig client inspect <id>"
            },
            {
                "name": "clients.call",
                "summary": "Dispatch a UI/client action to a specific client, 'active', or 'all' Remote-Control-enabled clients.",
                "params": {
                    "type": "object",
                    "required": ["action"],
                    "properties": {
                        "target": {"type": "string", "description": "client id, 'active', or 'all' (default: 'active')"},
                        "action": {"type": "string", "enum": ["focus_session", "open_diff", "open_preview", "open_terminal", "open_drawer", "toggle_activity", "zoom_font", "toast", "set_theme", "copy_clipboard", "reload"]},
                        "args": {"type": "object"},
                        "wait_ms": {"type": "integer", "minimum": 0, "maximum": 10000}
                    }
                },
                "example": "twig client call active open_diff '{\"path\":\"src/main.rs\"}'"
            },
            {
                "name": "sessions.list",
                "summary": "List active and recent sessions known to twig web.",
                "params": {"type": "object", "properties": {"repo": {"type": "string"}}},
                "example": "twig api call sessions.list"
            },
            {
                "name": "session.send",
                "summary": "Send a prompt to a session (refuses if session is blocked on approval or has a live focused foreign draft unless force:true).",
                "params": {
                    "type": "object",
                    "required": ["prompt"],
                    "properties": {"sid": {"type": "string"}, "prompt": {"type": "string"}, "repo": {"type": "string"}, "client_id": {"type": "string"}, "force": {"type": "boolean"}}
                },
                "example": "twig api call session.send '{\"prompt\":\"Run cargo test\"}'"
            },
            {
                "name": "session.wait",
                "summary": "Wait until a session (and optionally all descendant subagent sessions) settles or blocks.",
                "params": {
                    "type": "object",
                    "required": ["sid"],
                    "properties": {"sid": {"type": "string"}, "recursive": {"type": "boolean"}, "timeout_secs": {"type": "integer", "minimum": 1, "maximum": 300}}
                },
                "example": "twig api call session.wait '{\"sid\":\"...\",\"recursive\":true}'"
            },
            {
                "name": "session.approve",
                "summary": "Resolve a pending tool approval or question in a live session.",
                "params": {
                    "type": "object",
                    "required": ["sid", "id", "allow"],
                    "properties": {"sid": {"type": "string"}, "id": {"type": "string"}, "allow": {"type": "boolean"}, "always": {"type": "boolean"}}
                },
                "example": "twig api call session.approve '{\"sid\":\"...\",\"id\":\"...\",\"allow\":true}'"
            },
            {
                "name": "doc.get",
                "summary": "Read a shared JSON document and its optimistic-concurrency version from the control store.",
                "params": {"type": "object", "required": ["key"], "properties": {"key": {"type": "string"}}},
                "example": "twig api call doc.get '{\"key\":\"notes/plan\"}'"
            },
            {
                "name": "doc.set",
                "summary": "Create or update a shared JSON document (`<= 256 KiB`) with optional `expected_version` CAS check.",
                "params": {
                    "type": "object",
                    "required": ["key", "value"],
                    "properties": {"key": {"type": "string"}, "value": {}, "expected_version": {"type": "integer", "minimum": 0}}
                },
                "example": "twig api call doc.set '{\"key\":\"notes/plan\",\"value\":{\"step\":1},\"expected_version\":0}'"
            },
            {
                "name": "doc.list",
                "summary": "List shared control documents and their current CAS versions.",
                "params": {"type": "object", "properties": {"prefix": {"type": "string"}}},
                "example": "twig api call doc.list"
            },
            {
                "name": "events.recent",
                "summary": "Read recent sequenced events from the 512-event ring buffer.",
                "params": {"type": "object", "properties": {"limit": {"type": "integer", "minimum": 1, "maximum": 512}, "sid": {"type": "string"}}},
                "example": "twig api call events.recent '{\"limit\":20}'"
            }
        ]
    })
}

fn valid_doc_key(raw: &str) -> Result<String, String> {
    let k = raw.trim();
    if k.is_empty()
        || k.len() > 128
        || k.contains("..")
        || k.starts_with('/')
        || !k
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | ':' | '-'))
    {
        return Err(format!("invalid doc key {raw:?}"));
    }
    Ok(k.to_owned())
}

fn load_docs_map(path: &Path) -> BTreeMap<String, ControlDoc> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_docs_map(path: &Path, map: &BTreeMap<String, ControlDoc>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    let bytes = serde_json::to_vec(map).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(&bytes).and_then(|()| f.flush()).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

pub(super) fn dispatch_control_call(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let method = req
        .get("method")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("missing control method")?;
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    match method {
        "clients.list" => Ok(list_clients(state)),
        "clients.inspect" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("missing params.id")?;
            inspect_client(id, state)
        }
        "clients.call" => call_client_action(&params, state),
        "sessions.list" => {
            let repo_q = params
                .get("repo")
                .and_then(Value::as_str)
                .map(|r| format!("repo={r}"))
                .unwrap_or_default();
            Ok(workspace::list_web_sessions(&repo_q, state))
        }
        "session.send" => {
            let force = params.get("force").and_then(Value::as_bool).unwrap_or(false);
            if !force {
                if let Some(sid) = params.get("sid").and_then(Value::as_str) {
                    if let Some(tool) = state.control.blocked_reason(sid) {
                        return Err(format!(
                            "blocked: session `{sid}` is waiting on approval ({tool}); resolve approval first or pass force:true"
                        ));
                    }
                    let sender_id = params.get("client_id").and_then(Value::as_str);
                    if let Some(holder) = state.control.active_draft_holder(sid, sender_id) {
                        return Err(format!(
                            "draft_guard: `{holder}` is actively composing a draft in session `{sid}`; pass force:true to override"
                        ));
                    }
                }
            }
            dispatch_background_turn(&params, state)
        }
        "session.wait" => {
            let sid = params.get("sid").and_then(Value::as_str).ok_or("missing params.sid")?;
            let recursive = params.get("recursive").and_then(Value::as_bool).unwrap_or(true);
            let secs = params
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(60)
                .clamp(1, 300);
            crate::runtime::schema::wait_session_tree(sid, recursive, Duration::from_secs(secs))
        }
        "session.approve" => resolve_session_approval(&params, state),
        "doc.get" => {
            let key = valid_doc_key(params.get("key").and_then(Value::as_str).unwrap_or(""))?;
            let _g = state.control.docs_lock.lock().map_err(|e| e.to_string())?;
            let map = load_docs_map(&state.control.docs_path);
            match map.get(&key) {
                Some(doc) => Ok(json!({
                    "exists": true,
                    "key": key,
                    "version": doc.version,
                    "updated_at_ms": doc.updated_at_ms,
                    "value": doc.value,
                })),
                None => Ok(json!({
                    "exists": false,
                    "key": key,
                    "version": 0,
                    "value": Value::Null,
                })),
            }
        }
        "doc.set" => {
            let key = valid_doc_key(params.get("key").and_then(Value::as_str).unwrap_or(""))?;
            let val = params.get("value").cloned().ok_or("missing params.value")?;
            let val_bytes = val.to_string().len();
            if val_bytes > MAX_DOC_BYTES {
                return Err(format!(
                    "doc value exceeds 256 KiB limit ({val_bytes} bytes)"
                ));
            }
            let expected = params.get("expected_version").and_then(Value::as_u64);
            let (new_ver, ts) = {
                let _g = state.control.docs_lock.lock().map_err(|e| e.to_string())?;
                let mut map = load_docs_map(&state.control.docs_path);
                let cur_ver = map.get(&key).map_or(0, |d| d.version);
                if let Some(exp) = expected {
                    if exp != cur_ver {
                        return Err(format!(
                            "cas_conflict: key `{key}` is at version {cur_ver}, expected {exp}"
                        ));
                    }
                }
                let next_ver = cur_ver.saturating_add(1);
                let ts = now_ms();
                map.insert(
                    key.clone(),
                    ControlDoc {
                        version: next_ver,
                        updated_at_ms: ts,
                        value: val,
                    },
                );
                save_docs_map(&state.control.docs_path, &map)?;
                (next_ver, ts)
            };
            broadcast_sse_raw(
                state,
                &json!({"ev": "doc.updated", "key": key, "version": new_ver, "updated_at_ms": ts}),
            );
            Ok(json!({"ok": true, "key": key, "version": new_ver, "updated_at_ms": ts}))
        }
        "doc.list" => {
            let prefix = params.get("prefix").and_then(Value::as_str).unwrap_or("");
            let _g = state.control.docs_lock.lock().map_err(|e| e.to_string())?;
            let map = load_docs_map(&state.control.docs_path);
            let docs: Vec<Value> = map
                .iter()
                .filter(|(k, _)| prefix.is_empty() || k.starts_with(prefix))
                .map(|(k, d)| {
                    json!({
                        "key": k,
                        "version": d.version,
                        "updated_at_ms": d.updated_at_ms,
                        "bytes": d.value.to_string().len(),
                    })
                })
                .collect();
            Ok(json!({"docs": docs}))
        }
        "events.recent" => {
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50) as usize;
            let sid = params.get("sid").and_then(Value::as_str);
            let ring = state.control.ring.lock().map_err(|e| e.to_string())?;
            Ok(json!({
                "latest_seq": ring.latest_seq(),
                "events": ring.recent(limit, sid),
            }))
        }
        other => Err(format!("unknown control method `{other}`; run `twig api list`")),
    }
}

/// Atomically assign the next monotonic SSE sequence number inside `ring` while fanning out
/// to `sse_clients` under the same lock (`ring -> sse_clients`), then run non-blocking side effects.
pub(super) fn broadcast_sse_raw(state: &WebState, ev: &Value) {
    let payload = ev.to_string();
    let repo_label = state
        .default_repo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "twig".into());
    {
        let Ok(mut ring) = state.control.ring.lock() else {
            return;
        };
        let seq = ring.push(payload.clone());
        if let Ok(mut clients) = state.sse_clients.lock() {
            if !clients.is_empty() {
                let frame = format!("id: {seq}\ndata: {payload}\n\n");
                clients.retain(|(_, tx)| match tx.try_send(frame.clone()) {
                    Ok(()) => true,
                    Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
                });
            }
        }
    }
    state.control.observe_event_side_effects(ev, &repo_label);
}

struct SseClientGuard<'a> {
    state: &'a WebState,
    id: u64,
}

impl Drop for SseClientGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut clients) = self.state.sse_clients.lock() {
            clients.retain(|(cid, _)| *cid != self.id);
        }
    }
}

fn sse_peer_closed(stream: &TcpStream) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        let mut b = 0u8;
        let n = unsafe {
            libc::recv(
                stream.as_raw_fd(),
                (&mut b as *mut u8).cast::<libc::c_void>(),
                1,
                libc::MSG_PEEK | libc::MSG_DONTWAIT,
            )
        };
        if n == 0 {
            return true;
        }
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if !matches!(
                err.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
            ) {
                return true;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = stream;
    }
    false
}

/// Serve `/api/events` SSE stream with atomic `Last-Event-ID` replay + live registration
/// so zero events are missed or duplicated between replay and live fanout.
pub(super) fn serve_sse_stream(
    mut stream: TcpStream,
    state: &Arc<WebState>,
    last_event_id: u64,
) -> std::io::Result<()> {
    let (tx, rx) = mpsc::sync_channel::<String>(256);
    let client_id = state.next_sse_id.fetch_add(1, Ordering::Relaxed);
    let replay = {
        let Ok(ring) = state.control.ring.lock() else {
            return Ok(());
        };
        let Ok(mut clients) = state.sse_clients.lock() else {
            return Ok(());
        };
        if clients.len() >= MAX_SSE_CLIENTS {
            drop(clients);
            drop(ring);
            let err = json!({"error": "too many concurrent SSE clients"}).to_string();
            return super::write_http(&mut stream, 429, "application/json", err.as_bytes(), None);
        }
        let r = ring.replay_after(last_event_id);
        clients.push((client_id, tx));
        r
    };
    let _guard = SseClientGuard {
        state,
        id: client_id,
    };

    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nX-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nCache-Control: no-cache, no-store\r\nConnection: keep-alive\r\nX-Accel-Buffering: no\r\n\r\n: connected\n\n"
    )?;
    match replay {
        ReplayResult::Events(items) => {
            for (seq, raw) in &items {
                write!(stream, "id: {seq}\ndata: {raw}\n\n")?;
            }
        }
        ReplayResult::Lost { oldest, latest } => {
            let notice = json!({
                "ev": "events_lost",
                "missed_before": oldest,
                "latest_seq": latest,
            });
            write!(stream, "id: {latest}\ndata: {notice}\n\n")?;
        }
    }
    stream.flush()?;
    let mut idle_ticks = 0u32;
    loop {
        if sse_peer_closed(&stream) {
            break;
        }
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(msg) => {
                idle_ticks = 0;
                if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if sse_peer_closed(&stream) {
                    break;
                }
                idle_ticks += 1;
                if idle_ticks >= 7 {
                    idle_ticks = 0;
                    if write!(stream, ": ping\n\n").is_err() || stream.flush().is_err() {
                        break;
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

/// Dispatch all control-plane HTTP API endpoints (`GET/POST /api/control/*`, `/api/clients/*`).
pub(super) fn try_handle_api(
    method: &str,
    path: &str,
    body_bytes: &[u8],
    state: &Arc<WebState>,
) -> Option<Result<Value, String>> {
    match (method, path) {
        ("GET", "/api/control/schema") => Some(Ok(control_schema())),
        ("POST", "/api/control/call") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| dispatch_control_call(&req, state)),
        ),
        ("GET", "/api/clients") => Some(Ok(list_clients(state))),
        ("POST", "/api/clients/register") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| register_client(&req, state)),
        ),
        ("POST", "/api/clients/call") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| call_client_action(&req, state)),
        ),
        ("POST", "/api/clients/ack") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| record_client_ack(&req, state)),
        ),
        ("POST", "/api/gitflow") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| {
                    let wt = super::hub::resolve_allowed_web_workspace(
                        req["worktree"].as_str(),
                        &state.default_repo,
                    )?;
                    let provider = crate::llm::Provider::new();
                    crate::runtime::git_ops::handle_gitflow_rpc(&wt, &provider, &req)
                }),
        ),
        ("POST", "/api/unsteer") => Some(
            serde_json::from_slice::<Value>(body_bytes)
                .map_err(|e| e.to_string())
                .and_then(|req| {
                    let sid = req["sid"].as_str().ok_or("sid required")?;
                    if !paths::valid_session(sid) {
                        return Err("invalid session id".into());
                    }
                    let stdin_arc = state
                        .runs
                        .lock()
                        .map_err(|e| e.to_string())?
                        .get(sid)
                        .map(|r| r.stdin.clone());
                    if let Some(stdin_arc) = stdin_arc {
                        if let Ok(mut guard) = stdin_arc.lock() {
                            if let Some(ref mut pipe) = *guard {
                                let _ = writeln!(pipe, "{}", json!({"id": "unsteer", "method": "unsteer", "params": {}}));
                                let _ = pipe.flush();
                            }
                        }
                    }
                    super::broadcast_sse(state, &json!({"ev": "steering.withdrawn", "sid": sid}));
                    Ok(json!({"withdrawn": true}))
                }),
        ),
        _ => None,
    }
}

/// Validate a local dev-server preview port (`1024..=65535` only, strictly loopback `127.0.0.1`).
pub(super) fn parse_preview_target(path: &str) -> Result<(u16, String), String> {
    let rest = path
        .strip_prefix("/api/preview/")
        .ok_or("not a preview path")?;
    let (port_str, tail) = match rest.split_once('/') {
        Some((p, t)) => (p, format!("/{t}")),
        None => (rest, "/".to_owned()),
    };
    let port: u16 = port_str
        .parse()
        .map_err(|_| format!("invalid preview port `{port_str}`"))?;
    if port < 1024 {
        return Err("preview proxy refuses privileged ports (< 1024)".into());
    }
    Ok((port, tail))
}

/// Authenticated loopback-only reverse proxy (`/api/preview/<port>/<path>`) inspired by Moshi.
pub(super) fn handle_loopback_preview(
    stream: &mut TcpStream,
    method: &str,
    path: &str,
    query: &str,
    state: &WebState,
) -> std::io::Result<()> {
    let (port, tail) = match parse_preview_target(path) {
        Ok(v) => v,
        Err(e) => {
            let body = json!({"error": e}).to_string();
            return super::write_http(stream, 400, "application/json", body.as_bytes(), None);
        }
    };
    if port == state.listen_port || port == 3425 {
        let body = json!({"error": "preview proxy refuses twig web and LLM gateway ports"}).to_string();
        return super::write_http(stream, 403, "application/json", body.as_bytes(), None);
    }
    if !matches!(method, "GET" | "HEAD") {
        let body = json!({"error": "preview proxy allows only GET/HEAD"}).to_string();
        return super::write_http(stream, 405, "application/json", body.as_bytes(), None);
    }
    let upstream_addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut up) = TcpStream::connect_timeout(&upstream_addr, Duration::from_secs(3)) else {
        let body = format!("local dev server not listening on 127.0.0.1:{port}");
        return super::write_http(stream, 502, "text/plain; charset=utf-8", body.as_bytes(), None);
    };
    let _ = up.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = up.set_write_timeout(Some(Duration::from_secs(5)));
    let target = if query.is_empty() {
        tail
    } else {
        format!("{tail}?{query}")
    };
    let clean_target: String = target.chars().filter(|c| !c.is_control()).collect();
    let req = format!(
        "{method} {clean_target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept-Encoding: identity\r\n\r\n"
    );
    if up.write_all(req.as_bytes()).is_err() || up.flush().is_err() {
        return super::write_http(stream, 502, "text/plain; charset=utf-8", b"upstream write failed", None);
    }

    let mut reader = BufReader::new(up);
    let mut status_line = String::new();
    if reader.read_line(&mut status_line)? == 0 {
        return super::write_http(stream, 502, "text/plain; charset=utf-8", b"empty upstream response", None);
    }
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let mut content_type = String::from("application/octet-stream");
    let mut location: Option<String> = None;
    let mut upstream_len: Option<usize> = None;
    let mut is_chunked = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let val: String = v.trim().chars().filter(|c| !c.is_control()).collect();
            match k.trim().to_ascii_lowercase().as_str() {
                "content-type" if !val.is_empty() => content_type = val,
                "content-length" => upstream_len = val.parse::<usize>().ok(),
                "location" if val.starts_with('/') => {
                    location = Some(format!("/api/preview/{port}{val}"));
                }
                "transfer-encoding" if val.to_ascii_lowercase().contains("chunked") => {
                    is_chunked = true;
                }
                _ => {}
            }
        }
    }
    let mut body = Vec::new();
    let no_body_status = matches!(status_code, 100..=199 | 204 | 304);
    if method != "HEAD" && !no_body_status {
        if is_chunked {
            loop {
                let mut sz_line = String::new();
                if reader.read_line(&mut sz_line)? == 0 {
                    break;
                }
                let hex = sz_line.trim().split(';').next().unwrap_or("0");
                let Ok(sz) = usize::from_str_radix(hex, 16) else {
                    break;
                };
                if sz == 0 || body.len() + sz > MAX_PREVIEW_BYTES {
                    break;
                }
                let start = body.len();
                body.resize(start + sz, 0);
                if reader.read_exact(&mut body[start..]).is_err() {
                    break;
                }
                let mut crlf = [0u8; 2];
                let _ = reader.read_exact(&mut crlf);
            }
        } else if let Some(cl) = upstream_len {
            let cap = cl.min(MAX_PREVIEW_BYTES);
            let _ = reader.take(cap as u64).read_to_end(&mut body);
        } else {
            let _ = reader.take(MAX_PREVIEW_BYTES as u64).read_to_end(&mut body);
        }
    }
    let reason = match status_code {
        200 => "OK",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        404 => "Not Found",
        _ => "OK",
    };
    let loc_hdr = location
        .as_deref()
        .map(|l| format!("Location: {l}\r\n"))
        .unwrap_or_default();
    let sandbox_csp = "Content-Security-Policy: sandbox allow-scripts allow-forms allow-popups; frame-ancestors 'self'\r\n";
    write!(
        stream,
        "HTTP/1.1 {status_code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{sandbox_csp}X-Frame-Options: SAMEORIGIN\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\n{loc_hdr}Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)?;
    stream.flush()
}

/// Persist local server coordinates atomically (`0600`) so `twig api`, `twig client`, and
/// `twig events` connect seamlessly without exposing credentials during write.
pub(super) fn write_server_descriptor(ip: IpAddr, port: u16, token: Option<&str>, csrf: &str) {
    let path = server_descriptor_path();
    let Some(parent) = path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(parent);
    let client_host = match ip {
        IpAddr::V4(v4) if v4.is_unspecified() => "127.0.0.1".to_owned(),
        IpAddr::V6(v6) if v6.is_unspecified() => "[::1]".to_owned(),
        IpAddr::V6(v6) => format!("[{v6}]"),
        IpAddr::V4(v4) => v4.to_string(),
    };
    let payload = json!({
        "url": format!("http://{client_host}:{port}"),
        "token": token.unwrap_or(""),
        "csrf": csrf,
        "pid": std::process::id(),
        "started_at_ms": now_ms(),
    })
    .to_string();
    let tmp = parent.join(format!(".web-server-{}.tmp", std::process::id()));
    #[cfg(unix)]
    let ok = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| f.write_all(payload.as_bytes()).and_then(|()| f.flush()))
            .is_ok()
    };
    #[cfg(not(unix))]
    let ok = std::fs::write(&tmp, payload.as_bytes()).is_ok();
    if ok {
        let _ = std::fs::rename(&tmp, &path);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn server_descriptor_path() -> PathBuf {
    paths::state_dir().join("web-server.json")
}

struct CliConn {
    url: String,
    token: String,
    csrf: String,
}

fn resolve_cli_conn() -> Result<CliConn, String> {
    if let Ok(url) = std::env::var("TWIG_WEB_URL") {
        let url = url.trim().trim_end_matches('/').to_owned();
        if !url.is_empty() {
            return Ok(CliConn {
                url,
                token: std::env::var("TWIG_WEB_TOKEN").unwrap_or_default(),
                csrf: std::env::var("TWIG_WEB_CSRF").unwrap_or_default(),
            });
        }
    }
    let path = server_descriptor_path();
    let raw = std::fs::read_to_string(&path).map_err(|_| {
        format!(
            "no running `twig web` found ({} missing; start `twig web` or set TWIG_WEB_URL)",
            path.display()
        )
    })?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    let url = v["url"]
        .as_str()
        .unwrap_or("http://127.0.0.1:3426")
        .trim_end_matches('/')
        .to_owned();
    Ok(CliConn {
        url,
        token: v["token"].as_str().unwrap_or("").to_owned(),
        csrf: v["csrf"].as_str().unwrap_or("").to_owned(),
    })
}

fn cli_get_json(conn: &CliConn, path: &str) -> Result<Value, String> {
    let mut req = ureq::get(&format!("{}{path}", conn.url));
    if !conn.token.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", conn.token));
    }
    let resp = req.call().map_err(|e| format!("GET {path}: {e}"))?;
    let text = resp.into_string().map_err(|e| format!("read {path}: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("parse {path}: {e}"))
}

fn cli_post_json(conn: &CliConn, path: &str, body: &Value) -> Result<Value, String> {
    let mut req = ureq::post(&format!("{}{path}", conn.url))
        .set("Content-Type", "application/json")
        .set("Origin", &conn.url)
        .set("X-Twig-Csrf", &conn.csrf);
    if !conn.token.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", conn.token));
    }
    match req.send_string(&body.to_string()) {
        Ok(resp) => {
            let text = resp.into_string().map_err(|e| format!("read {path}: {e}"))?;
            serde_json::from_str(&text).map_err(|e| format!("parse {path}: {e}"))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                if let Some(msg) = v.get("error").and_then(Value::as_str) {
                    return Err(format!("HTTP {code}: {msg}"));
                }
            }
            Err(format!("HTTP {code}: {text}"))
        }
        Err(e) => Err(format!("POST {path}: {e}")),
    }
}

/// CLI entrypoint for `twig api <list | schema | describe <method> | call <method> [json]>`.
pub fn run_api_cli(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    match sub {
        "--help" | "-h" | "help" => {
            println!("usage: twig api <list | schema | describe <method> | call <method> [json]>");
            Ok(())
        }
        "list" | "schema" => {
            let schema = resolve_cli_conn()
                .and_then(|c| cli_get_json(&c, "/api/control/schema"))
                .unwrap_or_else(|_| control_schema());
            if args.iter().any(|a| a == "--json") || sub == "schema" {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&schema).unwrap_or_else(|_| schema.to_string())
                );
            } else if let Some(methods) = schema.get("methods").and_then(Value::as_array) {
                for m in methods {
                    let name = m["name"].as_str().unwrap_or("");
                    let sum = m["summary"].as_str().unwrap_or("");
                    println!("{name:<18} {sum}");
                }
            }
            Ok(())
        }
        "describe" => {
            let name = args.get(1).ok_or("usage: twig api describe <method>")?;
            let schema = resolve_cli_conn()
                .and_then(|c| cli_get_json(&c, "/api/control/schema"))
                .unwrap_or_else(|_| control_schema());
            let found = schema
                .get("methods")
                .and_then(Value::as_array)
                .and_then(|arr| arr.iter().find(|m| m["name"].as_str() == Some(name.as_str())))
                .ok_or_else(|| format!("unknown control method `{name}`"))?;
            println!(
                "{}",
                serde_json::to_string_pretty(found).unwrap_or_else(|_| found.to_string())
            );
            Ok(())
        }
        "call" => {
            let method = args.get(1).ok_or("usage: twig api call <method> [json_params]")?;
            let params: Value = match args.get(2) {
                Some(raw) => serde_json::from_str(raw).map_err(|e| format!("invalid JSON params: {e}"))?,
                None => json!({}),
            };
            let conn = resolve_cli_conn()?;
            let res = cli_post_json(&conn, "/api/control/call", &json!({"method": method, "params": params}))?;
            println!(
                "{}",
                serde_json::to_string_pretty(&res).unwrap_or_else(|_| res.to_string())
            );
            Ok(())
        }
        _ => Err("usage: twig api <list | schema | describe <method> | call <method> [json]>".into()),
    }
}

/// CLI entrypoint for `twig client <ls | inspect <id> | call <target> <action> [json]>`.
pub fn run_client_cli(args: &[String]) -> Result<(), String> {
    let sub = args.first().map(String::as_str).unwrap_or("ls");
    if matches!(sub, "--help" | "-h" | "help") {
        println!("usage: twig client <ls | inspect <id> | call <id|active|all> <action> [json]>");
        return Ok(());
    }
    let conn = resolve_cli_conn()?;
    match sub {
        "ls" | "list" => {
            let res = cli_get_json(&conn, "/api/clients")?;
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
                return Ok(());
            }
            let clients = res.get("clients").and_then(Value::as_array);
            if clients.is_none_or(Vec::is_empty) {
                println!("no connected clients (open twig web in a browser)");
                return Ok(());
            }
            for c in clients.unwrap() {
                let id = c["id"].as_str().unwrap_or("");
                let kind = c["kind"].as_str().unwrap_or("web");
                let label = c["label"].as_str().unwrap_or("");
                let rc = if c["remote_control"] == true { "rc:on" } else { "rc:off" };
                let foc = if c["focused"] == true { "focused" } else { "bg" };
                let sid = c["active_sid"].as_str().unwrap_or("-");
                println!("{id:<16} {kind:<7} {foc:<8} {rc:<7} sid={sid:<12} {label}");
            }
            Ok(())
        }
        "inspect" => {
            let id = args.get(1).ok_or("usage: twig client inspect <id>")?;
            let res = cli_post_json(
                &conn,
                "/api/control/call",
                &json!({"method": "clients.inspect", "params": {"id": id}}),
            )?;
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            Ok(())
        }
        "call" => {
            let target = args.get(1).ok_or("usage: twig client call <id|active|all> <action> [json]")?;
            let action = args.get(2).ok_or("usage: twig client call <id|active|all> <action> [json]")?;
            let action_args: Value = match args.get(3) {
                Some(raw) => serde_json::from_str(raw).map_err(|e| format!("invalid JSON args: {e}"))?,
                None => json!({}),
            };
            let res = cli_post_json(
                &conn,
                "/api/clients/call",
                &json!({"target": target, "action": action, "args": action_args}),
            )?;
            println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            Ok(())
        }
        _ => Err("usage: twig client <ls | inspect <id> | call <id|active|all> <action> [json]>".into()),
    }
}

/// CLI entrypoint for `twig events [--session <sid>] [--since <seq>]`: streams live SSE as NDJSON.
pub fn run_events_cli(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: twig events [--session <sid>] [--since <seq>]");
        return Ok(());
    }
    let mut sid_filter: Option<String> = None;
    let mut since: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--session" | "-s" => {
                i += 1;
                sid_filter = args.get(i).cloned();
            }
            "--since" => {
                i += 1;
                since = args.get(i).cloned();
            }
            _ => {}
        }
        i += 1;
    }
    let conn = resolve_cli_conn()?;
    let mut req = ureq::get(&format!("{}/api/events", conn.url));
    if !conn.token.is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", conn.token));
    }
    if let Some(id) = since {
        req = req.set("Last-Event-ID", &id);
    }
    let resp = req.call().map_err(|e| format!("connect /api/events: {e}"))?;
    let reader = BufReader::new(resp.into_reader());
    for line in reader.lines().map_while(Result::ok) {
        let Some(data) = line.strip_prefix("data: ") else {
            continue;
        };
        if let Some(ref want) = sid_filter {
            if let Ok(v) = serde_json::from_str::<Value>(data) {
                if v.get("sid").and_then(Value::as_str) != Some(want.as_str()) {
                    continue;
                }
            }
        }
        println!("{data}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_ring_replays_exact_delta_and_flags_overflow_or_restart_gap() {
        let mut ring = EventRing::default();
        // Server restart case: client has Last-Event-ID=99 while fresh server has next_seq=0
        assert!(matches!(ring.replay_after(99), ReplayResult::Lost { .. }));
        let s1 = ring.push(r#"{"ev":"a"}"#.into());
        let s2 = ring.push(r#"{"ev":"b"}"#.into());
        assert_eq!(s1, 1);
        assert_eq!(s2, 2);
        assert_eq!(
            ring.replay_after(1),
            ReplayResult::Events(vec![(2, r#"{"ev":"b"}"#.into())])
        );
        for i in 0..600 {
            ring.push(format!(r#"{{"ev":"x","i":{i}}}"#));
        }
        assert!(matches!(ring.replay_after(1), ReplayResult::Lost { .. }));
    }

    #[test]
    fn client_registry_enforces_remote_control_draft_guard_and_cas_docs() {
        let dir = std::env::temp_dir().join(format!("twig-ctrl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut raw_state = WebState::new(dir.clone(), None, "csrf".into());
        raw_state.control.docs_path = dir.join("control-docs.json");
        let state = Arc::new(raw_state);

        register_client(
            &json!({"id": "c-off", "label": "Locked", "kind": "mobile", "remote_control": false}),
            &state,
        )
        .unwrap();
        let denied = call_client_action(
            &json!({"target": "c-off", "action": "toast", "wait_ms": 0}),
            &state,
        );
        assert!(denied.unwrap_err().contains("Remote Control disabled"));

        register_client(
            &json!({
                "id": "c-on",
                "label": "Desktop",
                "kind": "web",
                "active_sid": "s-draft",
                "focused": true,
                "has_draft": true,
                "remote_control": true
            }),
            &state,
        )
        .unwrap();
        let ok = call_client_action(
            &json!({"target": "active", "action": "open_diff", "args": {"path": "src/lib.rs"}, "wait_ms": 0}),
            &state,
        )
        .unwrap();
        assert_eq!(ok["targets"], json!(["c-on"]));

        // Foreign Draft Guard refuses remote prompt injection while Desktop is actively typing a draft!
        let draft_err = dispatch_control_call(
            &json!({"method": "session.send", "params": {"sid": "s-draft", "prompt": "interrupt"}}),
            &state,
        )
        .unwrap_err();
        assert!(draft_err.contains("draft_guard"), "{draft_err}");

        // Blocked-session guard matches `approval.requested` emitted by runtime
        state.control.record_event(
            &json!({"ev": "approval.requested", "sid": "s-blocked", "tool": "bash"}),
            r#"{"ev":"approval.requested","sid":"s-blocked","tool":"bash"}"#.into(),
            "twig",
        );
        let err = dispatch_control_call(
            &json!({"method": "session.send", "params": {"sid": "s-blocked", "prompt": "continue"}}),
            &state,
        )
        .unwrap_err();
        assert!(err.contains("blocked: session `s-blocked`"), "{err}");

        // Optimistic-concurrency `doc.set` / `doc.get` / `doc.list` CAS store
        let set1 = dispatch_control_call(
            &json!({"method": "doc.set", "params": {"key": "notes/plan", "value": {"step": 1}, "expected_version": 0}}),
            &state,
        )
        .unwrap();
        assert_eq!(set1["version"], 1);
        let conflict = dispatch_control_call(
            &json!({"method": "doc.set", "params": {"key": "notes/plan", "value": {"step": 2}, "expected_version": 0}}),
            &state,
        )
        .unwrap_err();
        assert!(conflict.contains("cas_conflict"), "{conflict}");
        let set2 = dispatch_control_call(
            &json!({"method": "doc.set", "params": {"key": "notes/plan", "value": {"step": 2}, "expected_version": 1}}),
            &state,
        )
        .unwrap();
        assert_eq!(set2["version"], 2);
        let got = dispatch_control_call(
            &json!({"method": "doc.get", "params": {"key": "notes/plan"}}),
            &state,
        )
        .unwrap();
        assert_eq!(got["value"]["step"], 2);
        assert_eq!(got["version"], 2);
        let listed = dispatch_control_call(
            &json!({"method": "doc.list", "params": {"prefix": "notes/"}}),
            &state,
        )
        .unwrap();
        assert_eq!(listed["docs"].as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_port_and_privacy_webhook_defaults_are_safe() {
        assert!(parse_preview_target("/api/preview/80/index.html").is_err());
        assert_eq!(
            parse_preview_target("/api/preview/5173/app.js").unwrap(),
            (5173, "/app.js".to_owned())
        );
        let ev = json!({"ev": "approval.needed", "sid": "abcdef123456", "name": "bash", "error": "secret"});
        let priv_body = build_webhook_payload("blocked", "abcdef123456", "twig", &ev, false);
        assert!(priv_body.get("tool").is_none());
        assert!(priv_body.get("detail").is_none());
        let full_body = build_webhook_payload("blocked", "abcdef123456", "twig", &ev, true);
        assert_eq!(full_body["tool"], "bash");
    }
}
