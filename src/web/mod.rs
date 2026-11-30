//! Built-in zero-dependency Web & Mobile Cockpit (`twig web`) synthesizing the strongest
//! workflows from Codex Desktop, Claude Desktop, T3 Code, `bb`, Zed, Cline, and Linear:
//! - 3-pane quantitative `4px`-grid UI (`Projects & Threads` + `Timeline / Artifacts / Diff` + `Workspace Inspector`)
//! - Brand-authentic `Claude` & `Codex` + `Studio` & `Obsidian` palettes with live `System` dark/light auto-sync
//! - Multi-project switcher, recurring `Scheduled` routines, GitHub `Automations`, live SSE + mid-turn `Steer`,
//!   `GIT_INDEX_FILE` checkpoints, intraline diffs, and curated `Customize` / Plugin workflow packs.

mod hub;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::config::{paths, HarnessConfig};
use crate::exec::{run_process, shell_command};
use crate::llm::{cli, Llm, Provider};
use crate::runtime::guidance::SkillStore;
use crate::runtime::policy::{Policy, Tier};
use crate::runtime::session::{archive_session, scan_sessions, search_sessions};
use crate::runtime::workflows::build_goal_prompt;
use crate::runtime::Daemon;

const MAX_SSE_CLIENTS: usize = 32;

const COCKPIT_TEMPLATE: &str = concat!(
    "<!doctype html>\n<html lang=\"en\" data-theme=\"claude-dark\">\n<head>\n\
     <meta charset=\"utf-8\">\n\
     <meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\n\
     <meta name=\"twig-csrf\" content=\"__TWIG_CSRF__\">\n\
     <title>twig</title>\n<style>\n",
    include_str!("styles.css"),
    "\n</style>\n</head>\n",
    include_str!("shell.html"),
    "\n<script>\n",
    include_str!("app.js"),
    "\n</script>\n</body>\n</html>\n"
);

const LOGIN_HTML: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n\
<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n\
<title>Sign in · twig</title>\n<style>\n\
*{box-sizing:border-box;margin:0;padding:0}\n\
body{min-height:100dvh;display:flex;align-items:center;justify-content:center;background:#1a1917;color:#ece9e2;font:400 14px/1.5 -apple-system,BlinkMacSystemFont,Inter,system-ui,sans-serif;padding:16px}\n\
.card{width:min(92vw,380px);background:#22201d;border:1px solid rgba(255,248,235,.14);border-radius:14px;padding:22px;display:flex;flex-direction:column;gap:12px;box-shadow:0 18px 44px rgba(0,0,0,.55)}\n\
h1{font-size:16px;font-weight:600;display:flex;align-items:center;gap:8px}\n\
p{font-size:12.5px;color:#b0aba0}\n\
input{height:36px;padding:0 11px;border-radius:8px;border:1px solid rgba(255,248,235,.18);background:#141311;color:#ece9e2;font:13px/1 ui-monospace,SFMono-Regular,Menlo,monospace;outline:none}\n\
input:focus{border-color:#d97757}\n\
button{height:36px;border-radius:8px;border:0;background:#d97757;color:#fff;font-size:13px;font-weight:600;cursor:pointer}\n\
#err{font-size:12px;color:#f87171;min-height:18px}\n\
</style>\n</head>\n<body>\n\
<form class=\"card\" id=\"f\">\n\
  <h1><span style=\"color:#d97757\">✻</span> twig cockpit</h1>\n\
  <p>Enter the access token printed in the terminal where <code>twig web</code> was started.</p>\n\
  <input id=\"pw\" type=\"password\" placeholder=\"Access token\" autocomplete=\"off\" autofocus required>\n\
  <button type=\"submit\">Sign in</button>\n\
  <div id=\"err\"></div>\n\
</form>\n<script>\n\
if(location.search)history.replaceState(null,'',location.pathname);\n\
document.getElementById('f').addEventListener('submit',async e=>{\n\
  e.preventDefault();\n\
  const token=document.getElementById('pw').value.trim();\n\
  const r=await fetch('/api/auth',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({token})});\n\
  if(r.ok)location.reload();\n\
  else document.getElementById('err').textContent='Invalid access token';\n\
});\n\
</script>\n</body>\n</html>\n";

pub(super) struct ActiveRun {
    pub(super) pid: u32,
    pub(super) stdin: Arc<Mutex<Option<ChildStdin>>>,
}

pub(super) struct WebState {
    pub(super) default_repo: PathBuf,
    pub(super) token: Option<String>,
    pub(super) csrf_token: String,
    pub(super) runs: Mutex<HashMap<String, ActiveRun>>,
    pub(super) sse_clients: Mutex<Vec<(u64, SyncSender<String>)>>,
    pub(super) next_sse_id: AtomicU64,
    pub(super) automation_running: AtomicBool,
}

impl WebState {
    fn new(default_repo: PathBuf, token: Option<String>, csrf_token: String) -> Self {
        Self {
            default_repo,
            token,
            csrf_token,
            runs: Mutex::new(HashMap::new()),
            sse_clients: Mutex::new(Vec::new()),
            next_sse_id: AtomicU64::new(1),
            automation_running: AtomicBool::new(false),
        }
    }
}

fn generate_ephemeral_secret(tag: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let mut seed = format!(
        "{tag}-{}-{}-{:?}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
    .into_bytes();
    if let Ok(mut urandom) = std::fs::File::open("/dev/urandom") {
        let mut entropy = [0u8; 32];
        if urandom.read_exact(&mut entropy).is_ok() {
            seed.extend_from_slice(&entropy);
        }
    }
    blake3::hash(&seed).to_hex()[..32].to_string()
}

/// Start the `twig web` HTTP cockpit server (`twig web [--port 3426] [--bind 127.0.0.1] [--repo .] [--token T]`).
pub fn serve_web(args: &[String]) -> Result<(), String> {
    let mut bind_host = String::from("127.0.0.1");
    let mut port: u16 = 3426;
    let mut repo = String::from(".");
    let mut explicit_token: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--port" | "-p" => {
                i += 1;
                port = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or("invalid --port")?;
            }
            "--bind" | "-b" => {
                i += 1;
                bind_host = args.get(i).cloned().ok_or("--bind requires host")?;
            }
            "--repo" | "-C" => {
                i += 1;
                repo = args.get(i).cloned().ok_or("--repo requires path")?;
            }
            "--token" => {
                i += 1;
                explicit_token = Some(args.get(i).cloned().ok_or("--token requires value")?);
            }
            _ => {}
        }
        i += 1;
    }

    let addr: SocketAddr = format!("{bind_host}:{port}")
        .parse()
        .map_err(|e| format!("invalid bind address {bind_host}:{port}: {e}"))?;
    let _is_loopback = match addr.ip() {
        IpAddr::V4(v4) => v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback(),
    };
    let token = Some(explicit_token.unwrap_or_else(|| generate_ephemeral_secret("auth")[..24].to_string()));
    let csrf_token = generate_ephemeral_secret("csrf");

    let listener = TcpListener::bind(addr).map_err(|e| format!("bind {addr}: {e}"))?;
    let default_repo = Path::new(&repo)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(&repo));

    println!("twig web cockpit listening on http://{addr}");
    if let Some(ref tok) = token {
        println!("access token (enter on sign-in screen, never passed in URL): {tok}");
    }

    let state = Arc::new(WebState::new(default_repo, token, csrf_token));
    hub::spawn_scheduler_loop(state.clone());

    for incoming in listener.incoming() {
        let Ok(stream) = incoming else { continue };
        let st = state.clone();
        std::thread::spawn(move || {
            let _ = handle_conn(stream, &st);
        });
    }
    Ok(())
}

pub(super) fn broadcast_sse(state: &WebState, ev: &Value) {
    let Ok(mut clients) = state.sse_clients.lock() else {
        return;
    };
    if clients.is_empty() {
        return;
    }
    let payload = ev.to_string();
    clients.retain(|(_, tx)| match tx.try_send(payload.clone()) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
    });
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

fn serve_sse_stream(mut stream: TcpStream, state: &Arc<WebState>) -> std::io::Result<()> {
    let (tx, rx) = mpsc::sync_channel::<String>(256);
    let client_id = state.next_sse_id.fetch_add(1, Ordering::Relaxed);
    {
        let Ok(mut clients) = state.sse_clients.lock() else {
            return Ok(());
        };
        if clients.len() >= MAX_SSE_CLIENTS {
            drop(clients);
            let err = json!({"error": "too many concurrent SSE clients"}).to_string();
            return write_http(&mut stream, 429, "application/json", err.as_bytes(), None);
        }
        clients.push((client_id, tx));
    }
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
    stream.flush()?;
    loop {
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(msg) => {
                if write!(stream, "data: {msg}\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if write!(stream, ": ping\n\n").is_err() || stream.flush().is_err() {
                    break;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.as_bytes().iter().zip(b.as_bytes().iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn derive_session_cookie(token: &str) -> String {
    blake3::hash(format!("twig-web-cookie-v1:{token}").as_bytes())
        .to_hex()
        .to_string()
}

fn extract_cookie<'a>(cookie_hdr: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_hdr.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            if k.trim() == name {
                return Some(v.trim());
            }
        }
    }
    None
}

fn is_authenticated(auth_hdr: &str, cookie_hdr: &str, expected_token: Option<&str>) -> bool {
    let Some(expected) = expected_token else {
        return true;
    };
    if let Some(bearer) = auth_hdr.strip_prefix("Bearer ") {
        if ct_eq(bearer.trim(), expected) {
            return true;
        }
    }
    if let Some(cookie_val) = extract_cookie(cookie_hdr, "twig_session") {
        let want_cookie = derive_session_cookie(expected);
        if ct_eq(cookie_val, &want_cookie) {
            return true;
        }
    }
    false
}

fn render_cockpit_html(csrf_token: &str) -> String {
    COCKPIT_TEMPLATE.replace("__TWIG_CSRF__", csrf_token)
}

fn origin_matches_host(origin: &str, host: &str) -> bool {
    if origin.is_empty() || host.is_empty() {
        return false;
    }
    let Some((scheme, after_scheme)) = origin.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let origin_host = after_scheme.split('/').next().unwrap_or("");
    !origin_host.is_empty() && origin_host.eq_ignore_ascii_case(host)
}

fn handle_conn(mut stream: TcpStream, state: &Arc<WebState>) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let mut reader = BufReader::new(stream.try_clone()?);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Ok(());
    }
    let method = parts[0];
    let raw_target = parts[1];
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (raw_target, ""),
    };

    let mut content_len = 0usize;
    let mut auth_header = String::new();
    let mut cookie_header = String::new();
    let mut content_type = String::new();
    let mut origin_header = String::new();
    let mut host_header = String::new();
    let mut csrf_header = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let val = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "content-length" => content_len = val.parse::<usize>().unwrap_or(0).min(25_165_824),
                "authorization" => auth_header = val.to_owned(),
                "cookie" => cookie_header = val.to_owned(),
                "content-type" => content_type = val.to_ascii_lowercase(),
                "origin" => origin_header = val.to_owned(),
                "host" => host_header = val.to_owned(),
                "x-twig-csrf" => csrf_header = val.to_owned(),
                _ => {}
            }
        }
    }

    let mut body_bytes = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body_bytes)?;
    }

    if method == "POST" && path == "/api/auth" {
        if !content_type.starts_with("application/json") {
            let err = json!({"error": "Content-Type: application/json required"}).to_string();
            return write_http(&mut stream, 400, "application/json", err.as_bytes(), None);
        }
        if !origin_matches_host(&origin_header, &host_header) {
            let err = json!({"error": "same-origin Origin header required"}).to_string();
            return write_http(&mut stream, 403, "application/json", err.as_bytes(), None);
        }
        let supplied = serde_json::from_slice::<Value>(&body_bytes)
            .ok()
            .and_then(|v| v.get("token").and_then(Value::as_str).map(str::to_owned))
            .unwrap_or_default();
        match state.token.as_deref() {
            Some(expected) if ct_eq(supplied.trim(), expected) => {
                let cookie = format!(
                    "twig_session={}; HttpOnly; SameSite=Strict; Path=/",
                    derive_session_cookie(expected)
                );
                let ok = json!({"ok": true}).to_string();
                return write_http(&mut stream, 200, "application/json", ok.as_bytes(), Some(&cookie));
            }
            None => {
                let ok = json!({"ok": true}).to_string();
                return write_http(&mut stream, 200, "application/json", ok.as_bytes(), None);
            }
            Some(_) => {
                let err = json!({"error": "invalid access token"}).to_string();
                return write_http(&mut stream, 401, "application/json", err.as_bytes(), None);
            }
        }
    }

    let authed = is_authenticated(&auth_header, &cookie_header, state.token.as_deref());

    if path == "/" || path == "/index.html" {
        if !authed {
            return write_http(
                &mut stream,
                401,
                "text/html; charset=utf-8",
                LOGIN_HTML.as_bytes(),
                None,
            );
        }
        let page = render_cockpit_html(&state.csrf_token);
        return write_http(&mut stream, 200, "text/html; charset=utf-8", page.as_bytes(), None);
    }

    if !authed {
        let err = json!({"error": "unauthorized — sign in or pass Authorization: Bearer token"}).to_string();
        return write_http(&mut stream, 401, "application/json", err.as_bytes(), None);
    }

    if method == "GET" && path.starts_with("/artifacts/") {
        let art_id = url_decode_simple(path.trim_start_matches("/artifacts/").trim_matches('/'));
        let req_ver = query
            .split('&')
            .find_map(|kv| kv.strip_prefix("v="))
            .and_then(|v| v.parse::<u32>().ok());
        return match crate::runtime::tools::artifact::render_standalone_html(
            &art_id,
            req_ver,
            &state.csrf_token,
            None,
        ) {
            Ok(html) => write_http(&mut stream, 200, "text/html; charset=utf-8", html.as_bytes(), None),
            Err(e) => write_http(&mut stream, 404, "text/plain; charset=utf-8", e.as_bytes(), None),
        };
    }

    if method == "GET" && path == "/api/events" {
        if !origin_header.is_empty() && !origin_matches_host(&origin_header, &host_header) {
            let err = json!({"error": "cross-origin SSE rejected"}).to_string();
            return write_http(&mut stream, 403, "application/json", err.as_bytes(), None);
        }
        return serve_sse_stream(stream, state);
    }

    if method == "POST" {
        if !content_type.starts_with("application/json") {
            let err = json!({"error": "Content-Type: application/json required"}).to_string();
            return write_http(&mut stream, 400, "application/json", err.as_bytes(), None);
        }
        if !origin_matches_host(&origin_header, &host_header) {
            let err = json!({"error": "missing or cross-origin Origin header rejected"}).to_string();
            return write_http(&mut stream, 403, "application/json", err.as_bytes(), None);
        }
        if !ct_eq(&csrf_header, &state.csrf_token) {
            let err = json!({"error": "missing or invalid X-Twig-Csrf token"}).to_string();
            return write_http(&mut stream, 403, "application/json", err.as_bytes(), None);
        }
        if path == "/api/logout" {
            let clear = "twig_session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0";
            let ok = json!({"ok": true}).to_string();
            return write_http(&mut stream, 200, "application/json", ok.as_bytes(), Some(clear));
        }
    }

    let resp_json: Result<Value, String> = match (method, path) {
        ("GET", "/api/meta") => Ok(collect_meta(query, state)),
        ("GET", "/api/files") => Ok(list_worktree_files(query, &state.default_repo)),
        ("GET", "/api/file") => hub::preview_repo_file(query, &state.default_repo),
        ("GET", "/api/artifacts") => {
            let id = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("id="))
                .map(url_decode_simple)
                .filter(|s| !s.is_empty());
            let sid = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("sid="))
                .map(url_decode_simple)
                .filter(|s| !s.is_empty());
            let ver = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("v="))
                .and_then(|v| v.parse::<u32>().ok());
            if let Some(id) = id {
                crate::runtime::tools::artifact::web_dispatch(
                    "get",
                    &json!({"id": id, "version": ver}),
                    None,
                )
            } else {
                crate::runtime::tools::artifact::web_dispatch("list", &json!({"sid": sid}), None)
            }
        }
        ("GET", "/api/usage") => Ok(hub::collect_usage_dashboard()),
        ("GET", "/api/projects") => Ok(hub::collect_projects(state)),
        ("GET", "/api/schedules") => Ok(hub::collect_schedules(state)),
        ("GET", "/api/search") => {
            let q = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("q="))
                .map(url_decode_simple)
                .unwrap_or_default();
            let all = query.split('&').any(|kv| kv == "all=1");
            let repo_q = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("repo="))
                .map(url_decode_simple)
                .filter(|s| !s.is_empty() && Path::new(s).is_dir())
                .map(PathBuf::from);
            let target = repo_q.as_deref().unwrap_or(state.default_repo.as_path());
            let filter = (!all).then_some(target);
            Ok(json!({ "hits": search_sessions(&q, filter, 20) }))
        }
        ("GET", "/api/settings") => hub::collect_settings(query, &state.default_repo),
        ("GET", "/api/automations") => Ok(hub::collect_automations(query, state)),
        ("GET", "/api/sessions") => {
            let all = query.split('&').any(|kv| kv == "all=1");
            let repo_q = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("repo="))
                .map(url_decode_simple)
                .filter(|s| !s.is_empty() && Path::new(s).is_dir())
                .map(PathBuf::from);
            let active_repo = repo_q.unwrap_or_else(|| state.default_repo.clone());
            let running: std::collections::HashSet<String> = state
                .runs
                .lock()
                .map(|g| g.keys().cloned().collect())
                .unwrap_or_default();
            let filter = (!all).then_some(active_repo.as_path());
            let mut items = scan_sessions(filter, 50);
            for s in &mut items {
                if running.contains(&s.sid) && s.status != "approval" {
                    s.status = "running".to_owned();
                }
            }
            Ok(json!({
                "default_repo": active_repo.display().to_string(),
                "sessions": items,
            }))
        }
        ("GET", p) if p.starts_with("/api/session/") => {
            let sid = p.trim_start_matches("/api/session/").trim();
            inspect_session_detail(sid, state)
        }
        ("POST", "/api/send") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| dispatch_background_turn(&req, state)),
        ("POST", "/api/steer") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| steer_running_turn(&req, state)),
        ("POST", "/api/cancel") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| cancel_running_turn(&req, state)),
        ("POST", "/api/archive") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| {
                let sid = req["sid"].as_str().ok_or("sid required")?;
                let dst = archive_session(sid)?;
                Ok(json!({"archived": true, "path": dst}))
            }),
        ("POST", "/api/approve") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| resolve_session_approval(&req, state)),
        ("POST", "/api/commit") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| commit_session_worktree(&req, &state.default_repo)),
        ("POST", "/api/rpc") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| dispatch_session_rpc(&req, &state.default_repo)),
        ("POST", "/api/shell") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| run_quick_shell(&req, &state.default_repo)),
        ("POST", "/api/settings") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_settings(&req, &state.default_repo)),
        ("POST", "/api/projects") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_projects(&req, state)),
        ("POST", "/api/schedules") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_schedules(&req, state)),
        ("POST", "/api/discard") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| discard_worktree_file(&req, &state.default_repo)),
        ("POST", "/api/automations") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_automations(&req, state)),
        ("POST", "/api/artifacts") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| handle_artifact_post(&req, state)),
        ("POST", "/api/memory") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| {
                let rp = req["repo"].as_str().filter(|s| Path::new(s).is_dir()).map(Path::new).unwrap_or(&state.default_repo);
                crate::runtime::tools::memory::web_dispatch(rp, &req)
            }),
        ("POST", "/api/workflows") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::run_web_workflow(&req, &state.default_repo)),
        _ => Err(format!("not found: {method} {path}")),
    };

    match resp_json {
        Ok(v) => write_http(&mut stream, 200, "application/json", v.to_string().as_bytes(), None),
        Err(e) => write_http(
            &mut stream,
            400,
            "application/json",
            json!({"error": e}).to_string().as_bytes(),
            None,
        ),
    }
}

fn write_http(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    body: &[u8],
    set_cookie: Option<&str>,
) -> std::io::Result<()> {
    let status = match code {
        200 => "200 OK",
        400 => "400 Bad Request",
        401 => "401 Unauthorized",
        403 => "403 Forbidden",
        429 => "429 Too Many Requests",
        _ => "404 Not Found",
    };
    let csp = if content_type.starts_with("text/html") {
        "Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-src 'self' data: blob:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'\r\n"
    } else {
        "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'\r\n"
    };
    let cookie_line = set_cookie
        .map(|c| format!("Set-Cookie: {c}\r\n"))
        .unwrap_or_default();
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\n{csp}X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\n{cookie_line}Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

fn collect_meta(query: &str, state: &Arc<WebState>) -> Value {
    let repo_dir = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("wt="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.default_repo.clone());
    let provider = Provider::new();
    let active_model = provider.roles().get("code").to_owned();
    let cli_list = cli::detected_runners();
    let mut models = Vec::new();
    let mut catalog: Vec<Value> = Vec::new();
    if let Ok(gw_cat) = provider.list_model_catalog() {
        for m in gw_cat {
            if let Some(id) = m["id"].as_str() {
                models.push(id.to_owned());
            }
            catalog.push(m);
        }
    }
    for r in &cli_list {
        if !models.contains(r) {
            models.push(r.clone());
        }
        let levels = if r.contains("claude") {
            json!(["low", "medium", "high", "max"])
        } else if r.contains("codex") {
            json!(["low", "medium", "high", "xhigh"])
        } else {
            json!(["low", "medium", "high"])
        };
        catalog.push(json!({
            "id": r,
            "provider": "cli",
            "display_name": r,
            "context_window": 200_000,
            "max_output_tokens": 32_000,
            "reasoning_levels": levels,
        }));
    }
    if !models.contains(&active_model) {
        models.insert(0, active_model.clone());
    }
    let branch = Command::new("git")
        .arg("-C")
        .arg(&repo_dir)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let diff = Command::new("git")
        .arg("-C")
        .arg(&repo_dir)
        .args(["diff", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).chars().take(64_000).collect::<String>())
        .unwrap_or_default();
    let skills: Vec<Value> = SkillStore::default_for(Some(&repo_dir))
        .catalog_for_autocomplete()
        .into_iter()
        .take(80)
        .map(|(name, scope, desc)| json!({"name": name, "scope": scope, "desc": desc}))
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "default_repo": repo_dir.display().to_string(),
        "branch": branch,
        "diff": diff,
        "active_model": active_model,
        "effort": provider.effort(),
        "models": models,
        "model_catalog": catalog,
        "skills": skills,
    })
}

pub(super) fn url_decode_simple(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn list_worktree_files(query: &str, default_repo: &Path) -> Value {
    let wt = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("wt="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let files: Vec<String> = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["ls-files", "--cached", "--others", "--exclude-standard"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.is_empty() && !crate::runtime::policy::is_sensitive_secret_path(l))
                .take(800)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    json!({ "files": files })
}

fn inspect_session_detail(sid: &str, state: &Arc<WebState>) -> Result<Value, String> {
    let in_flight = state
        .runs
        .lock()
        .map(|g| g.contains_key(sid))
        .unwrap_or(false);
    let mut val = crate::runtime::session::inspect_session_detail(sid, &state.default_repo, in_flight)?;
    let wt = val["worktree"]
        .as_str()
        .filter(|s| Path::new(s).is_dir())
        .map(Path::new)
        .unwrap_or(&state.default_repo);
    val["telemetry"]["breakdown"] = hub::compute_context_breakdown(wt);
    if let Ok(arts) = crate::runtime::tools::artifact::web_dispatch("list", &json!({"sid": sid}), None) {
        val["artifacts"] = arts["items"].clone();
    }
    Ok(val)
}

fn handle_artifact_post(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let action = req.get("action").and_then(Value::as_str).unwrap_or("get");
    let mut out = crate::runtime::tools::artifact::web_dispatch(action, req, None)?;
    if matches!(action, "approve" | "comment" | "delete") {
        broadcast_sse(
            state,
            &json!({
                "ev": "artifact.updated",
                "sid": out.get("sid").cloned().unwrap_or(Value::Null),
                "artifact": out.get("artifact").cloned().unwrap_or(Value::Null),
            }),
        );
    }
    if matches!(action, "approve" | "comment")
        && req.get("dispatch").and_then(Value::as_bool) == Some(true)
    {
        if let Some(sid) = out.get("sid").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            let prompt = out.get("prompt").and_then(Value::as_str).unwrap_or("");
            let wt = out.get("worktree").and_then(Value::as_str).unwrap_or("");
            let mut turn_req = json!({
                "sid": sid,
                "worktree": wt,
                "prompt": prompt,
            });
            if action == "approve" {
                turn_req["role"] = json!("code");
            }
            if dispatch_background_turn(&turn_req, state).is_ok() {
                out["dispatched"] = json!(true);
            }
        }
    }
    Ok(out)
}

fn provision_isolated_worktree(base_repo: &Path, raw_slug: &str) -> Result<PathBuf, String> {
    let slug: String = raw_slug
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect();
    if slug.is_empty() {
        return Err("invalid worktree slug".into());
    }
    let repo_name = base_repo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repo".into());
    let wt_root = base_repo
        .parent()
        .map(|p| p.join(".twig-worktrees"))
        .unwrap_or_else(|| paths::state_dir().join("worktrees"));
    std::fs::create_dir_all(&wt_root).map_err(|e| format!("create worktree dir: {e}"))?;
    let dst = wt_root.join(format!("{repo_name}-{slug}"));
    if !dst.exists() {
        let branch = format!("twig/{slug}");
        let add = Command::new("git")
            .arg("-C")
            .arg(base_repo)
            .args(["worktree", "add", "-b", &branch])
            .arg(&dst)
            .output()
            .map_err(|e| format!("git worktree add: {e}"))?;
        if !add.status.success() {
            let fallback = Command::new("git")
                .arg("-C")
                .arg(base_repo)
                .args(["worktree", "add"])
                .arg(&dst)
                .arg(&branch)
                .output()
                .map_err(|e| format!("git worktree add existing: {e}"))?;
            if !fallback.status.success() {
                return Err(format!(
                    "git worktree add failed: {}",
                    String::from_utf8_lossy(&fallback.stderr).trim()
                ));
            }
        }
    }
    Ok(dst.canonicalize().unwrap_or(dst))
}

fn decode_b64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let a = val(*chunk.first()?)?;
        let b = val(*chunk.get(1)?)?;
        out.push((a << 2) | (b >> 4));
        if let Some(&c_raw) = chunk.get(2) {
            let c = val(c_raw)?;
            out.push((b << 4) | (c >> 2));
            if let Some(&d_raw) = chunk.get(3) {
                let d = val(d_raw)?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

fn stage_data_images(sid: &str, imgs: &[Value]) -> Vec<String> {
    let dir = paths::state_dir().join("web-uploads");
    let _ = std::fs::create_dir_all(&dir);
    let mut refs = Vec::new();
    for (idx, item) in imgs.iter().take(4).enumerate() {
        let Some(url) = item["url"].as_str() else { continue };
        let Some((hdr, b64)) = url.split_once(";base64,") else { continue };
        let ext = if hdr.contains("jpeg") || hdr.contains("jpg") {
            "jpg"
        } else if hdr.contains("webp") {
            "webp"
        } else if hdr.contains("gif") {
            "gif"
        } else {
            "png"
        };
        let Some(bytes) = decode_b64(b64) else { continue };
        if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
            continue;
        }
        let path = dir.join(format!("{sid}-{idx}-{}.{ext}", std::process::id()));
        if std::fs::write(&path, bytes).is_ok() {
            refs.push(format!("@{}", path.display()));
        }
    }
    refs
}

pub(super) fn dispatch_background_turn(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let raw_prompt = req["prompt"].as_str().map(str::trim).unwrap_or("");
    let imgs = req["images"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if raw_prompt.is_empty() && imgs.is_empty() {
        return Err("prompt required".into());
    }
    let sid = req["sid"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(paths::session_id);
    if !paths::valid_session(&sid) {
        return Err("invalid session id".into());
    }
    let mut prompt = if let Some(goal) = raw_prompt.strip_prefix("/goal ") {
        build_goal_prompt(goal.trim())
    } else if raw_prompt.is_empty() {
        "Inspect the attached image(s).".to_owned()
    } else {
        raw_prompt.to_owned()
    };
    let model = req["model"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let effective_cli = model
        .as_deref()
        .is_some_and(|m| m.starts_with("cli:"))
        || (model.is_none() && Provider::new().roles().get("code").starts_with("cli:"));
    if !imgs.is_empty() && effective_cli {
        let staged = stage_data_images(&sid, &imgs);
        if !staged.is_empty() {
            prompt = format!("{} {prompt}", staged.join(" "));
        }
    }
    let mut repo = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| state.default_repo.display().to_string());
    if let Some(slug) = req["new_worktree_slug"].as_str().filter(|s| !s.trim().is_empty()) {
        let wt = provision_isolated_worktree(Path::new(&repo), slug)?;
        repo = wt.display().to_string();
    }
    let role = req["role"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let effort = req.get("effort").and_then(Value::as_str).map(str::to_owned);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;

    {
        let g = state.runs.lock().map_err(|e| e.to_string())?;
        if g.contains_key(&sid) {
            return Err("session is already running a turn".into());
        }
    }

    let runs_dir = paths::state_dir().join("sessions");
    let mut cmd = Command::new(exe);
    cmd.args([
        "serve",
        &repo,
        &runs_dir.display().to_string(),
        &sid,
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| format!("spawn twig serve: {e}"))?;
    let pid = child.id();
    let mut stdin_pipe = child.stdin.take().ok_or("missing child stdin")?;
    let stdout_pipe = child.stdout.take().ok_or("missing child stdout")?;

    if let Some(ref m) = model {
        let _ = writeln!(
            stdin_pipe,
            "{}",
            json!({"id": "cfg-m", "method": "model.set", "params": {"model": m}})
        );
    }
    if let Some(ref e) = effort {
        let _ = writeln!(
            stdin_pipe,
            "{}",
            json!({"id": "cfg-e", "method": "effort.set", "params": {"effort": e}})
        );
    }
    let gate_edits = req.get("gate_edits").and_then(Value::as_bool);
    if role.is_some() || gate_edits.is_some() {
        let is_ro = role
            .as_deref()
            .is_some_and(|r| matches!(r, "plan" | "advisor" | "scout" | "reviewer"));
        let _ = writeln!(
            stdin_pipe,
            "{}",
            json!({"id": "cfg-p", "method": "mode.set", "params": {"plan": is_ro, "gate_edits": gate_edits.unwrap_or(false)}})
        );
    }
    let turn_req = json!({
        "id": "turn-1",
        "method": "turn",
        "params": {
            "input": prompt,
            "role": role.as_deref().unwrap_or("code"),
            "images": imgs,
        }
    });
    writeln!(stdin_pipe, "{turn_req}").map_err(|e| format!("write turn rpc: {e}"))?;
    let _ = stdin_pipe.flush();

    let stdin_arc = Arc::new(Mutex::new(Some(stdin_pipe)));
    if let Ok(mut g) = state.runs.lock() {
        g.insert(
            sid.clone(),
            ActiveRun {
                pid,
                stdin: stdin_arc.clone(),
            },
        );
    }
    broadcast_sse(state, &json!({"ev": "session.started", "sid": sid}));

    let st = state.clone();
    let sid_bg = sid.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout_pipe).lines().map_while(Result::ok) {
            let Ok(mut v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if v.get("ev").is_some() {
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("sid".into(), json!(sid_bg));
                }
                broadcast_sse(&st, &v);
            }
            if v.get("id") == Some(&json!("turn-1")) {
                if let Ok(mut guard) = stdin_arc.lock() {
                    *guard = None;
                }
                broadcast_sse(
                    &st,
                    &json!({
                        "ev": "session.idle",
                        "sid": sid_bg,
                        "error": v.get("error").cloned().unwrap_or(Value::Null),
                    }),
                );
                break;
            }
        }
        if let Ok(mut guard) = stdin_arc.lock() {
            *guard = None;
        }
        let _ = child.wait();
        let removed = st
            .runs
            .lock()
            .ok()
            .and_then(|mut g| {
                if g.get(&sid_bg).is_some_and(|r| r.pid == pid) {
                    g.remove(&sid_bg)
                } else {
                    None
                }
            });
        if removed.is_some() {
            broadcast_sse(&st, &json!({"ev": "session.settled", "sid": sid_bg}));
        }
    });

    Ok(json!({"sid": sid, "worktree": repo, "queued": true}))
}

fn steer_running_turn(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    let text = req["input"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("steer input required")?;
    let stdin_arc = {
        let g = state.runs.lock().map_err(|e| e.to_string())?;
        g.get(sid).map(|r| r.stdin.clone())
    };
    let Some(stdin_arc) = stdin_arc else {
        return Ok(json!({"queued": false, "idle": true}));
    };
    let mut guard = stdin_arc.lock().map_err(|e| e.to_string())?;
    let Some(ref mut pipe) = *guard else {
        return Ok(json!({"queued": false, "idle": true}));
    };
    writeln!(
        pipe,
        "{}",
        json!({"id": "steer", "method": "steer", "params": {"input": text}})
    )
    .map_err(|e| format!("steer write: {e}"))?;
    let _ = pipe.flush();
    drop(guard);
    broadcast_sse(state, &json!({"ev": "steering.queued", "sid": sid, "text": text}));
    Ok(json!({"queued": true}))
}

fn cancel_running_turn(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    let run_opt = state
        .runs
        .lock()
        .map_err(|e| e.to_string())?
        .remove(sid);
    let Some(run) = run_opt else {
        return Ok(json!({"stopped": false}));
    };
    if let Ok(mut guard) = run.stdin.lock() {
        if let Some(ref mut pipe) = *guard {
            let _ = writeln!(pipe, "{}", json!({"id": "cancel", "method": "cancel", "params": {}}));
            let _ = pipe.flush();
        }
        *guard = None;
    }
    let pid = run.pid;
    #[cfg(unix)]
    unsafe {
        let _ = libc::kill(-(pid as i32), libc::SIGINT);
        let _ = libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .output();
    }
    broadcast_sse(state, &json!({"ev": "session.settled", "sid": sid}));
    Ok(json!({"stopped": true, "pid": pid}))
}

fn resolve_session_approval(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    let call_id = req["id"].as_str().ok_or("approval id required")?;
    let allow = req["allow"].as_bool().unwrap_or(false);
    let remember = req["remember"].as_bool().unwrap_or(false);
    let note = req.get("note").and_then(Value::as_str);

    // Hot path: if `twig serve` is currently parked on `control.wait_approval(call_id)`,
    // deliver `approval.resolve` directly over its stdio pipe so the active turn resumes
    // in-place with zero extra user message bubble.
    let live_stdin = state
        .runs
        .lock()
        .ok()
        .and_then(|g| g.get(sid).map(|r| r.stdin.clone()));
    if let Some(stdin_arc) = live_stdin {
        if let Ok(mut guard) = stdin_arc.lock() {
            if let Some(ref mut pipe) = *guard {
                let rpc = json!({
                    "id": "ap-res",
                    "method": "approval.resolve",
                    "params": {"id": call_id, "allow": allow, "remember": remember, "note": note}
                });
                if writeln!(pipe, "{rpc}").is_ok() && pipe.flush().is_ok() {
                    return Ok(json!({
                        "id": call_id,
                        "allow": allow,
                        "resumed_live": true,
                    }));
                }
            }
        }
    }

    let wt = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.default_repo.clone());
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = paths::state_dir().join("sessions");
    let mut daemon = Daemon::new(&provider, &wt, &runs, sid, &cfg)?;
    let mut out = daemon.dispatch(
        "approval.resolve",
        &json!({"id": call_id, "allow": allow, "remember": remember, "note": note}),
        &mut |_| {},
    )?;
    if let Some(obj) = out.as_object_mut() {
        obj.insert("resumed_live".into(), json!(false));
    }
    Ok(out)
}

fn discard_worktree_file(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let rel = req["file"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("file path required")?;
    if rel.starts_with('/')
        || Path::new(rel).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("invalid relative file path".into());
    }
    let wt = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let _ = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["reset", "-q", "HEAD", "--", rel])
        .output();
    let co = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["checkout", "--", rel])
        .output()
        .map_err(|e| format!("git checkout: {e}"))?;
    if !co.status.success() {
        let cl = Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args(["clean", "-f", "--", rel])
            .output()
            .map_err(|e| format!("git clean: {e}"))?;
        if !cl.status.success() {
            return Err(format!(
                "discard failed: {}",
                String::from_utf8_lossy(&co.stderr).trim()
            ));
        }
    }
    Ok(json!({"discarded": rel}))
}

fn commit_session_worktree(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    let hint = req["hint"].as_str();
    let wt = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = paths::state_dir().join("sessions");
    let mut daemon = Daemon::new(&provider, &wt, &runs, sid, &cfg)?;
    daemon.dispatch("git.commit", &json!({"hint": hint}), &mut |_| {})
}

fn dispatch_session_rpc(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let method = req["method"].as_str().ok_or("method required")?;
    if !matches!(
        method,
        "session.rename"
            | "session.btw"
            | "session.fork"
            | "session.compact"
            | "session.rewind"
            | "session.apply"
            | "mode.set"
            | "git.pr"
            | "git.worktree"
    ) {
        return Err(format!("unsupported web rpc method {method:?}"));
    }
    let sid = req["sid"].as_str().filter(|s| !s.is_empty()).ok_or("sid required")?;
    let wt = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = paths::state_dir().join("sessions");
    let mut daemon = Daemon::new(&provider, &wt, &runs, sid, &cfg)?;
    daemon.dispatch(method, &params, &mut |_| {})
}

fn run_quick_shell(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let command = req["command"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("command required")?;
    let tier = Policy::new().classify(command);
    if tier == Tier::Deny {
        return Err(
            "refused by policy: destructive, secret-reading, or control-plane command requires interactive TUI approval"
                .into(),
        );
    }
    let wt = req["worktree"]
        .as_str()
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let mut cmd = shell_command(command);
    cmd.current_dir(&wt);
    let out = run_process(&mut cmd, &[], Duration::from_secs(20), 65_536)
        .map_err(|e| format!("shell exec: {e}"))?;
    Ok(json!({
        "exit_code": out.exit_code.unwrap_or(-1),
        "timed_out": out.timed_out,
        "tier": tier.as_str(),
        "stdout": String::from_utf8_lossy(&out.stdout),
        "stderr": String::from_utf8_lossy(&out.stderr),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_cockpit_enforces_auth_antiframing_strict_origin_csrf_and_sse_cleanup() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let state = Arc::new(WebState::new(
            PathBuf::from("."),
            Some("secret-tok".into()),
            "csrf-secret-123".into(),
        ));
        let st_srv = state.clone();

        let server = std::thread::spawn(move || {
            for _ in 0..10 {
                if let Ok((stream, _)) = listener.accept() {
                    let s = st_srv.clone();
                    std::thread::spawn(move || {
                        let _ = handle_conn(stream, &s);
                    });
                }
            }
        });

        // 1. Unauthenticated `GET /` returns 401 sign-in gate with anti-framing headers, never COCKPIT_TEMPLATE.
        let mut c1 = TcpStream::connect(addr).unwrap();
        write!(c1, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut r1 = String::new();
        c1.read_to_string(&mut r1).unwrap();
        assert!(r1.contains("401 Unauthorized") && r1.contains("Sign in · twig"));
        assert!(r1.contains("X-Frame-Options: DENY") && r1.contains("frame-ancestors 'none'"));
        assert!(!r1.contains("What should we build"));

        // 2. `POST /api/auth` with same-origin `Origin` sets `HttpOnly; SameSite=Strict` session cookie.
        let mut c_auth = TcpStream::connect(addr).unwrap();
        c_auth
            .write_all(
                b"POST /api/auth HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nContent-Type: application/json\r\nContent-Length: 22\r\n\r\n{\"token\":\"secret-tok\"}",
            )
            .unwrap();
        let mut r_auth = String::new();
        c_auth.read_to_string(&mut r_auth).unwrap();
        assert!(r_auth.contains("200 OK") && r_auth.contains("HttpOnly; SameSite=Strict"));
        let cookie_val = derive_session_cookie("secret-tok");

        // 3. Authenticated `GET /` via session cookie serves cockpit HTML with injected CSRF meta tag.
        let mut c2 = TcpStream::connect(addr).unwrap();
        write!(
            c2,
            "GET / HTTP/1.1\r\nHost: localhost\r\nCookie: twig_session={cookie_val}\r\n\r\n"
        )
        .unwrap();
        let mut r2 = String::new();
        c2.read_to_string(&mut r2).unwrap();
        assert!(r2.contains("200 OK") && r2.contains("<title>twig</title>"));
        assert!(r2.contains("content=\"csrf-secret-123\""));
        assert!(r2.contains("X-Frame-Options: DENY") && r2.contains("frame-ancestors 'none'"));
        assert!(!COCKPIT_TEMPLATE.contains("localStorage.getItem('twig_tok')"));
        assert!(!COCKPIT_TEMPLATE.contains("?token="));

        // 4. Query-string `?token=...` on `/api/events` is strictly rejected (401).
        let mut c3 = TcpStream::connect(addr).unwrap();
        write!(
            c3,
            "GET /api/events?token=secret-tok HTTP/1.1\r\nHost: localhost\r\n\r\n"
        )
        .unwrap();
        let mut r3 = String::new();
        c3.read_to_string(&mut r3).unwrap();
        assert!(r3.contains("401 Unauthorized"));

        // 5. `POST` without `Origin` header is strictly rejected (403), even with Bearer token + CSRF!
        let mut c4 = TcpStream::connect(addr).unwrap();
        c4.write_all(
            b"POST /api/cancel HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer secret-tok\r\nX-Twig-Csrf: csrf-secret-123\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{\"sid\":\"s1\"}",
        )
        .unwrap();
        let mut r4 = String::new();
        c4.read_to_string(&mut r4).unwrap();
        assert!(r4.contains("403 Forbidden"));

        // 6. `POST` with cross-origin `Origin` is rejected (403).
        let mut c5 = TcpStream::connect(addr).unwrap();
        c5.write_all(
            b"POST /api/cancel HTTP/1.1\r\nHost: 127.0.0.1:3426\r\nOrigin: https://evil.example\r\nAuthorization: Bearer secret-tok\r\nX-Twig-Csrf: csrf-secret-123\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{\"sid\":\"s1\"}",
        )
        .unwrap();
        let mut r5 = String::new();
        c5.read_to_string(&mut r5).unwrap();
        assert!(r5.contains("403 Forbidden"));

        // 7. `POST` with valid same-origin `Origin` but missing `X-Twig-Csrf` is rejected (403).
        let mut c6 = TcpStream::connect(addr).unwrap();
        c6.write_all(
            b"POST /api/cancel HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nAuthorization: Bearer secret-tok\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{\"sid\":\"s1\"}",
        )
        .unwrap();
        let mut r6 = String::new();
        c6.read_to_string(&mut r6).unwrap();
        assert!(r6.contains("403 Forbidden"));

        // 8. `POST` with valid auth + same-origin `Origin` + valid `X-Twig-Csrf` succeeds (200 OK).
        let mut c7 = TcpStream::connect(addr).unwrap();
        write!(
            c7,
            "POST /api/cancel HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\nCookie: twig_session={cookie_val}\r\nX-Twig-Csrf: csrf-secret-123\r\nContent-Type: application/json\r\nContent-Length: 12\r\n\r\n{{\"sid\":\"s1\"}}"
        )
        .unwrap();
        let mut r7 = String::new();
        c7.read_to_string(&mut r7).unwrap();
        assert!(r7.contains("200 OK") && r7.contains("\"stopped\":false"));

        // 9. SSE client registers on connect and explicitly unregisters when stream disconnects.
        let mut c_sse = TcpStream::connect(addr).unwrap();
        write!(
            c_sse,
            "GET /api/events HTTP/1.1\r\nHost: localhost\r\nCookie: twig_session={cookie_val}\r\n\r\n"
        )
        .unwrap();
        let mut sse_rdr = BufReader::new(c_sse.try_clone().unwrap());
        let mut line = String::new();
        sse_rdr.read_line(&mut line).unwrap();
        assert!(line.contains("200 OK"));
        for _ in 0..40 {
            if state.sse_clients.lock().unwrap().len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(state.sse_clients.lock().unwrap().len(), 1);
        drop(sse_rdr);
        drop(c_sse);
        for _ in 0..60 {
            broadcast_sse(&state, &json!({"ev": "ping"}));
            if state.sse_clients.lock().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            state.sse_clients.lock().unwrap().len(),
            0,
            "disconnected SSE client must be unregistered promptly"
        );

        let mut c_done = TcpStream::connect(addr).unwrap();
        let _ = write!(c_done, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let _ = server.join();
    }

    #[test]
    fn live_approval_resolve_forwards_json_rpc_to_hot_serve_pipe() {
        let mut reader_child = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = reader_child.stdin.take().unwrap();
        let mut stdout = reader_child.stdout.take().unwrap();
        let stdin_arc = Arc::new(Mutex::new(Some(stdin)));

        let state = Arc::new(WebState::new(PathBuf::from("."), None, "csrf-test".into()));
        state.runs.lock().unwrap().insert(
            "s-live".to_owned(),
            ActiveRun {
                pid: reader_child.id(),
                stdin: stdin_arc.clone(),
            },
        );

        let out = resolve_session_approval(
            &json!({"sid": "s-live", "id": "call-7", "allow": true, "remember": true, "note": "ok"}),
            &state,
        )
        .unwrap();
        assert_eq!(out["resumed_live"], true);
        *stdin_arc.lock().unwrap() = None;

        let mut forwarded = String::new();
        stdout.read_to_string(&mut forwarded).unwrap();
        let _ = reader_child.wait();
        let msg: Value = serde_json::from_str(forwarded.trim()).unwrap();
        assert_eq!(msg["method"], "approval.resolve");
        assert_eq!(msg["params"]["id"], "call-7");
        assert_eq!(msg["params"]["allow"], true);
        assert_eq!(msg["params"]["remember"], true);
    }

    #[test]
    fn repo_file_preview_enforces_worktree_confinement_and_secret_denylist() {
        let dir = std::env::temp_dir().join(format!("twig-web-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/demo.rs"), "fn a() {}\nfn b() {}\nfn c() {}\n").unwrap();
        std::fs::write(dir.join(".env"), "TOKEN=top-secret\n").unwrap();

        let ok = hub::preview_repo_file(
            &format!("wt={}&path=src/demo.rs&line=2", dir.display()),
            &dir,
        )
        .unwrap();
        assert_eq!(ok["path"], "src/demo.rs");
        assert_eq!(ok["line"], 2);
        assert!(ok["snippet"].as_str().unwrap().contains("▶   2 │ fn b() {}"));

        assert!(hub::preview_repo_file("path=.env&line=1", &dir).is_err());
        assert!(hub::preview_repo_file("path=../../etc/hosts&line=1", &dir).is_err());

        let usg = hub::collect_usage_dashboard();
        assert_eq!(usg["daily"].as_array().unwrap().len(), 371);
        assert!(usg["totals"]["requests"].is_u64());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
