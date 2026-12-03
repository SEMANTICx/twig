//! Built-in zero-dependency Web & Mobile Cockpit (`twig web`) synthesizing the strongest
//! workflows from Codex Desktop, Claude Desktop, T3 Code, `bb`, Zed, Cline, and Linear:
//! - 3-pane quantitative `4px`-grid UI (`Projects & Threads` + `Timeline / Artifacts / Diff` + `Workspace Inspector`)
//! - Brand-authentic `Claude` & `Codex` + `Studio` & `Obsidian` palettes with live `System` dark/light auto-sync
//! - Multi-project switcher, recurring `Scheduled` routines, GitHub `Automations`, live SSE + mid-turn `Steer`,
//!   `GIT_INDEX_FILE` checkpoints, intraline diffs, and curated `Customize` / Plugin workflow packs.

mod assets;
mod bots;
pub mod control;
mod hub;
mod notify;
mod pty;
mod relay;
mod workspace;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::config::{paths, HarnessConfig};
use crate::llm::{cli, Llm, Provider};
use crate::runtime::guidance::SkillStore;
use crate::runtime::session::{archive_session, locate_session_jsonl, search_sessions};
use crate::runtime::workflows::build_goal_prompt;
use crate::runtime::Daemon;

pub(super) const MAX_SSE_CLIENTS: usize = 32;

const COCKPIT_TEMPLATE: &str = concat!(
    "<!doctype html>\n<html lang=\"en\" data-theme=\"studio-dark\">\n<head>\n\
     <meta charset=\"utf-8\">\n\
     <meta name=\"viewport\" content=\"width=device-width,initial-scale=1,viewport-fit=cover\">\n\
     <meta name=\"theme-color\" content=\"#111318\">\n\
     <meta name=\"apple-mobile-web-app-capable\" content=\"yes\">\n\
     <meta name=\"mobile-web-app-capable\" content=\"yes\">\n\
     <link rel=\"manifest\" href=\"/manifest.webmanifest\" crossorigin=\"use-credentials\">\n\
     <meta name=\"twig-csrf\" content=\"__TWIG_CSRF__\">\n\
     <title>twig</title>\n\
     <link rel=\"icon\" id=\"fav-ico\" type=\"image/svg+xml\" href=\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' fill='none'%3E%3Crect x='2' y='2' width='16' height='16' rx='4.5' fill='%2318181b' stroke='%23ece9e2' stroke-width='1.5'/%3E%3Cpath d='M7 13L13 7M13 7H8.2M13 7v4.8' stroke='%23ece9e2' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E\">\n\
     <script>(function(){try{var p=localStorage.getItem('twig_palette')||'studio';if(['studio','obsidian','claude','codex'].indexOf(p)<0)p='studio';var m=localStorage.getItem('twig_cmode')||'system';var d=m==='dark'||(m!=='light'&&window.matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.setAttribute('data-theme',p+'-'+(d?'dark':'light'));}catch(_){}})();</script>\n\
     <style>\n",
    include_str!("styles.css"),
    "\n</style>\n</head>\n",
    include_str!("shell.html"),
    "\n<script defer src=\"/assets/state.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/motion.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/math.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/markdown.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/timeline.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/orb.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/settings.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/bots.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/editor.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n<script defer src=\"/assets/composer.js?v=__TWIG_ASSETS_VER__\"></script>\
     \n</body>\n</html>\n"
);

const LOGIN_HTML: &str = include_str!("login.html");

pub(super) struct ActiveRun {
    pub(super) pid: u32,
    pub(super) stdin: Arc<Mutex<Option<ChildStdin>>>,
}

pub(super) struct WebState {
    pub(super) default_repo: PathBuf,
    pub(super) token: Option<String>,
    pub(super) csrf_token: String,
    pub(super) listen_port: u16,
    pub(super) runs: Mutex<HashMap<String, ActiveRun>>,
    pub(super) terminals: Mutex<HashMap<String, workspace::TermSession>>,
    pty: pty::PtyHub,
    pub(super) sse_clients: Mutex<Vec<(u64, SyncSender<String>)>>,
    coalescer: Mutex<relay::StreamCoalescer>,
    control: control::ControlPlane,
    pub(super) next_sse_id: AtomicU64,
    pub(super) automation_running: AtomicBool,
}

impl WebState {
    fn new(default_repo: PathBuf, token: Option<String>, csrf_token: String) -> Self {
        Self {
            default_repo,
            token,
            csrf_token,
            listen_port: 3426,
            runs: Mutex::new(HashMap::new()),
            terminals: Mutex::new(HashMap::new()),
            pty: pty::PtyHub::default(),
            sse_clients: Mutex::new(Vec::new()),
            coalescer: Mutex::new(relay::StreamCoalescer::default()),
            control: control::ControlPlane::default(),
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
    let mut relay_url: Option<String> = None;
    let mut webhook_url = std::env::var("TWIG_NOTIFY_WEBHOOK").ok().filter(|s| !s.trim().is_empty());
    let mut webhook_body = std::env::var("TWIG_NOTIFY_INCLUDE_BODY").ok().is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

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
            "--relay" => {
                i += 1;
                relay_url = Some(args.get(i).cloned().ok_or("--relay requires ws:// URL")?);
            }
            "--notify-webhook" => {
                i += 1;
                webhook_url = Some(args.get(i).cloned().ok_or("--notify-webhook requires URL")?);
            }
            "--help" | "-h" => {
                println!(
                    "usage: twig web [--port 3426] [--bind 127.0.0.1] [--repo DIR] [--token TOK] [--relay ws://URL] [--notify-webhook URL] [--notify-include-body]"
                );
                return Ok(());
            }
            "--notify-include-body" => webhook_body = true,
            other if other.starts_with('-') => {
                return Err(format!("unknown twig web flag {other:?} (try `twig web --help`)"));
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
    let bound = listener.local_addr().unwrap_or(addr);
    let actual_port = bound.port();
    let default_repo = Path::new(&repo)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(&repo));

    println!("twig web cockpit listening on http://{bound}");
    if let Some(ref tok) = token {
        println!("access token (enter on sign-in screen, never passed in URL): {tok}");
    }
    let _ = std::io::stdout().flush();

    let mut raw_state = WebState::new(default_repo, token, csrf_token);
    raw_state.listen_port = actual_port;
    raw_state.control.webhook.override_from_cli(webhook_url, webhook_body);
    control::write_server_descriptor(bound.ip(), actual_port, raw_state.token.as_deref(), &raw_state.csrf_token);
    let state = Arc::new(raw_state);
    hub::spawn_scheduler_loop(state.clone());
    relay::spawn_coalescer_ticker(state.clone());
    if let Some(rurl) = relay_url {
        let offer = relay::create_relay_offer(&rurl)?;
        println!("E2EE zero-knowledge relay offer (Noise_NK): http://{bound}/{}", offer.fragment);
        relay::spawn_outbound_relay(rurl, offer, state.clone());
    }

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
    if let Ok(mut coal) = state.coalescer.lock() {
        for item in coal.ingest(ev) {
            control::broadcast_sse_raw(state, &item);
        }
    } else {
        control::broadcast_sse_raw(state, ev);
    }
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
    COCKPIT_TEMPLATE
        .replace("__TWIG_CSRF__", csrf_token)
        .replace("__TWIG_ASSETS_VER__", &assets::assets_version())
}

fn cockpit_etag(csrf_token: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(COCKPIT_TEMPLATE.as_bytes());
    h.update(b":");
    h.update(assets::assets_version().as_bytes());
    h.update(b":");
    h.update(csrf_token.as_bytes());
    format!("\"{}\"", &h.finalize().to_hex()[..24])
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
    let mut if_none_match = String::new();
    let mut last_event_id = 0u64;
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
                "if-none-match" => if_none_match = val.to_owned(),
                "last-event-id" => last_event_id = val.parse::<u64>().unwrap_or(0),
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

    if method == "GET" && path == "/manifest.webmanifest" {
        return write_http(
            &mut stream,
            200,
            "application/manifest+json; charset=utf-8",
            notify::PWA_MANIFEST_JSON.as_bytes(),
            None,
        );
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
        return write_cockpit_cached(&mut stream, &state.csrf_token, &if_none_match);
    }

    if !authed {
        let err = json!({"error": "unauthorized — sign in or pass Authorization: Bearer token"}).to_string();
        return write_http(&mut stream, 401, "application/json", err.as_bytes(), None);
    }

    if method == "GET" && path.starts_with("/assets/") {
        let name = path.trim_start_matches("/assets/");
        return assets::write_js_asset(&mut stream, name, &if_none_match);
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

    if path.starts_with("/api/preview/") {
        return control::handle_loopback_preview(&mut stream, method, path, query, state);
    }
    if method == "GET" && path == "/api/events" {
        if !origin_header.is_empty() && !origin_matches_host(&origin_header, &host_header) {
            let err = json!({"error": "cross-origin SSE rejected"}).to_string();
            return write_http(&mut stream, 403, "application/json", err.as_bytes(), None);
        }
        return control::serve_sse_stream(stream, state, last_event_id);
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
        ("GET", "/api/diff") => workspace::collect_scoped_diff(query, &state.default_repo),
        ("GET", "/api/worktrees") => workspace::list_managed_worktrees(query, &state.default_repo),
        ("GET", "/api/terminal") => Ok(workspace::collect_terminal_state(query, state)),
        ("GET", "/api/pty") => pty::handle_get(query, state),
        ("GET", "/api/files") => list_worktree_files(query, &state.default_repo),
        ("GET", "/api/file") => hub::preview_repo_file(query, &state.default_repo),
        ("GET", "/api/artifacts") => workspace::handle_artifact_get(query),
        ("GET", "/api/bots") => bots::handle_get(query, state),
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
                .filter(|s| !s.is_empty());
            let target = repo_q
                .as_deref()
                .and_then(|r| hub::resolve_allowed_web_workspace(Some(r), &state.default_repo).ok())
                .unwrap_or_else(|| state.default_repo.clone());
            let filter = (!all).then_some(target.as_path());
            Ok(json!({ "hits": search_sessions(&q, filter, 20) }))
        }
        ("GET", "/api/settings") => hub::collect_settings(query, state),
        ("GET", "/api/automations") => Ok(hub::collect_automations(query, state)),
        ("GET", "/api/sessions") => Ok(workspace::list_web_sessions(query, state)),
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
                let sid = req["sid"].as_str().ok_or("sid required")?.trim();
                if !paths::valid_session(sid) {
                    return Err("invalid session id".into());
                }
                if req["restore"].as_bool() == Some(true) {
                    let sdir = paths::state_dir().join("sessions");
                    let src = sdir.join("archive").join(format!("{sid}.jsonl"));
                    let dst = sdir.join(format!("{sid}.jsonl"));
                    std::fs::rename(&src, &dst).map_err(|e| format!("restore archived session: {e}"))?;
                    return Ok(json!({"archived": false, "restored": true, "path": dst.display().to_string()}));
                }
                let _ = cancel_running_turn(&req, state);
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
            .and_then(|req| dispatch_session_rpc(&req, state)),
        ("POST", "/api/shell") | ("POST", "/api/terminal") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| workspace::run_quick_shell(&req, state)),
        ("POST", "/api/pty") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| pty::handle_post(&req, state)),
        ("POST", "/api/settings") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_settings(&req, state)),
        ("POST", "/api/projects") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_projects(&req, state)),
        ("POST", "/api/schedules") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_schedules(&req, state)),
        ("POST", "/api/discard") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| workspace::discard_worktree_file(&req, &state.default_repo)),
        ("POST", "/api/diff/revert-hunk") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| {
                let wt = hub::resolve_allowed_web_workspace(
                    req["worktree"].as_str(),
                    &state.default_repo,
                )?;
                let file = req["file"].as_str().unwrap_or("");
                let hunk_index = req["hunk_index"]
                    .as_u64()
                    .ok_or_else(|| "hunk_index is required".to_owned())?
                    as usize;
                let hunk_header = req["hunk_header"].as_str();
                let msg = crate::runtime::tools::undo::revert_worktree_hunk(
                    &wt,
                    file,
                    hunk_index,
                    hunk_header,
                )?;
                Ok(json!({"ok": true, "message": msg}))
            }),
        ("POST", "/api/worktrees") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| workspace::cleanup_managed_worktrees(&req, &state.default_repo)),
        ("POST", "/api/automations") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::apply_automations(&req, state)),
        ("POST", "/api/artifacts") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| workspace::handle_artifact_post(&req, state)),
        ("POST", "/api/bots") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| bots::handle_post(&req, state)),
        ("POST", "/api/memory") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| {
                let rp = hub::resolve_allowed_web_workspace(req["repo"].as_str(), &state.default_repo)?;
                crate::runtime::tools::memory::web_dispatch(&rp, &req)
            }),
        ("POST", "/api/workflows") => serde_json::from_slice::<Value>(&body_bytes)
            .map_err(|e| e.to_string())
            .and_then(|req| hub::run_web_workflow(&req, &state.default_repo)),
        _ => control::try_handle_api(method, path, &body_bytes, state)
            .unwrap_or_else(|| Err(format!("not found: {method} {path}"))),
    };

    match resp_json {
        Ok(v) => write_http(&mut stream, 200, "application/json", v.to_string().as_bytes(), None),
        Err(e) => write_http(
            &mut stream,
            if e.starts_with("CONFLICT:") { 409 } else { 400 },
            "application/json",
            json!({"error": e}).to_string().as_bytes(),
            None,
        ),
    }
}

fn write_cockpit_cached(
    stream: &mut TcpStream,
    csrf_token: &str,
    if_none_match: &str,
) -> std::io::Result<()> {
    let etag = cockpit_etag(csrf_token);
    let matched = !if_none_match.is_empty()
        && if_none_match
            .split(',')
            .any(|t| t.trim().trim_start_matches("W/") == etag);
    let csp = "Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-src 'self' data: blob: http://localhost:* http://127.0.0.1:*; style-src 'unsafe-inline'; script-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'\r\n";
    if matched {
        write!(
            stream,
            "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\n{csp}X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nCache-Control: private, no-cache\r\nConnection: close\r\n\r\n"
        )?;
        return stream.flush();
    }
    let page = render_cockpit_html(csrf_token);
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nETag: {etag}\r\n{csp}X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Length: {}\r\nCache-Control: private, no-cache\r\nConnection: close\r\n\r\n",
        page.len()
    )?;
    stream.write_all(page.as_bytes())?;
    stream.flush()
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
        "Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-src 'self' data: blob: http://localhost:* http://127.0.0.1:*; style-src 'unsafe-inline'; script-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'\r\n"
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
    let fast = query.split('&').any(|kv| kv == "fast=1");
    let wt_raw = query.split('&').find_map(|kv| kv.strip_prefix("wt=")).map(url_decode_simple);
    let repo_dir = hub::resolve_allowed_web_workspace(wt_raw.as_deref(), &state.default_repo)
        .unwrap_or_else(|_| state.default_repo.clone());
    let provider = Provider::new();
    let active_model = provider.roles().get("code").to_owned();
    let cli_list = cli::detected_runners();
    let mut models = Vec::new();
    let mut catalog: Vec<Value> = Vec::new();
    if !fast {
        if let Ok(gw_cat) = provider.list_model_catalog() {
            for m in gw_cat {
                if let Some(id) = m["id"].as_str() {
                    models.push(id.to_owned());
                }
                catalog.push(m);
            }
        }
    }
    for r in &cli_list {
        if !models.contains(r) {
            models.push(r.clone());
        }
        let levels = if r.contains("agy") {
            json!(["low", "medium", "high", "xhigh", "max"])
        } else if r.contains("claude") {
            json!(["low", "medium", "high", "max"])
        } else if r.contains("codex") {
            json!(["low", "medium", "high", "xhigh"])
        } else {
            json!([])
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
        "cli_submodels": cli::discovered_submodels(),
        "skills": skills,
        "user_commands": crate::runtime::freehand::discover_user_commands(&repo_dir),
        "ports": workspace::scan_local_listening_ports(state.listen_port),
        "trust": hub::workspace_trust_meta(&repo_dir, &state.default_repo),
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

fn list_worktree_files(query: &str, default_repo: &Path) -> Result<Value, String> {
    let wt_raw = query.split('&').find_map(|kv| kv.strip_prefix("wt=")).map(url_decode_simple);
    let wt = hub::resolve_allowed_web_workspace(wt_raw.as_deref(), default_repo)?;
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
    Ok(json!({ "files": files }))
}

fn inspect_session_detail(sid: &str, state: &Arc<WebState>) -> Result<Value, String> {
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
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
    val["telemetry"]["breakdown"] = workspace::compute_context_breakdown(wt);
    if let Some(d) = val["diff"].as_str() {
        val["diff_risk"] = json!(crate::runtime::steward::classify_diff_risk(d));
    }
    if let Ok(arts) = crate::runtime::tools::artifact::web_dispatch("list", &json!({"sid": sid}), None) {
        val["artifacts"] = arts["items"].clone();
    }
    workspace::enrich_session_detail(sid, &state.default_repo, &mut val);
    Ok(val)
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
    let wt_arg = req["worktree"].as_str().or_else(|| req["repo"].as_str());
    let mut repo_pb = hub::resolve_allowed_web_workspace(wt_arg, &state.default_repo)?;
    let term_scope_pb = repo_pb.clone();
    if let Some(slug) = req["new_worktree_slug"].as_str().filter(|s| !s.trim().is_empty()) {
        repo_pb = workspace::provision_isolated_worktree(
            &repo_pb,
            slug,
            req["branch_prefix"].as_str(),
        )?;
    }
    let repo = repo_pb.display().to_string();
    let mut forced_role: Option<&str> = None;
    let mut enable_study = false;
    let mut prompt = if let Some(goal) = raw_prompt.strip_prefix("/goal ").map(str::trim).filter(|s| !s.is_empty()) {
        forced_role = Some("code");
        build_goal_prompt(goal)
    } else if raw_prompt == "/evolve" || raw_prompt.starts_with("/evolve ") {
        forced_role = Some("code");
        let focus = raw_prompt.strip_prefix("/evolve").map(str::trim).filter(|s| !s.is_empty());
        crate::runtime::workflows::build_evolve_prompt(&repo_pb, focus)
    } else if let Some(plan_q) = raw_prompt.strip_prefix("/plan ").map(str::trim).filter(|s| !s.is_empty()) {
        forced_role = Some("plan");
        plan_q.to_owned()
    } else if let Some(target) = raw_prompt.strip_prefix("/study ").map(str::trim).filter(|s| !s.is_empty()) {
        enable_study = true;
        crate::runtime::workflows::build_study_prompt(target)
    } else if let Some(idea) = raw_prompt.strip_prefix("/grill ").map(str::trim).filter(|s| !s.is_empty()) {
        crate::runtime::workflows::build_grill_prompt(idea)
    } else if let Some(goal) = raw_prompt.strip_prefix("/prototype ").map(str::trim).filter(|s| !s.is_empty()) {
        crate::runtime::workflows::build_prototype_prompt(goal)
    } else if raw_prompt.is_empty() {
        "Inspect the attached image(s).".to_owned()
    } else {
        raw_prompt.to_owned()
    };
    let model = req["model"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    if !imgs.is_empty() && (model.as_deref().is_some_and(|m| m.starts_with("cli:"))
        || (model.is_none() && Provider::new().roles().get("code").starts_with("cli:")))
    {
        let staged = stage_data_images(&sid, &imgs);
        if !staged.is_empty() {
            prompt = format!("{} {prompt}", staged.join(" "));
        }
    }
    prompt = workspace::expand_terminal_mention(&prompt, &term_scope_pb, state);
    prompt = workspace::expand_web_mentions(&prompt, &repo_pb, state);
    let role = forced_role
        .map(str::to_owned)
        .or_else(|| req["role"].as_str().filter(|s| !s.is_empty()).map(str::to_owned));
    let effort = req.get("effort").and_then(Value::as_str).map(str::to_owned);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;

    struct RunReserveGuard<'a> {
        state: &'a WebState,
        sid: String,
        armed: bool,
    }
    impl Drop for RunReserveGuard<'_> {
        fn drop(&mut self) {
            if self.armed {
                if let Ok(mut g) = self.state.runs.lock() {
                    if g.get(&self.sid).is_some_and(|r| r.pid == 0) {
                        g.remove(&self.sid);
                    }
                }
            }
        }
    }
    let stdin_arc = Arc::new(Mutex::new(None));
    {
        let mut g = state.runs.lock().map_err(|e| e.to_string())?;
        if g.contains_key(&sid) {
            return Err("session is already running a turn".into());
        }
        g.insert(
            sid.clone(),
            ActiveRun {
                pid: 0,
                stdin: stdin_arc.clone(),
            },
        );
    }
    let mut reserve_guard = RunReserveGuard {
        state,
        sid: sid.clone(),
        armed: true,
    };

    let runs_dir = locate_session_jsonl(&sid)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| paths::state_dir().join("sessions"));
    let mut cmd = Command::new(exe);
    cmd.args(["serve", &repo, &runs_dir.display().to_string(), &sid])
        .env("TWIG_WEB_URL", format!("http://127.0.0.1:{}", state.listen_port))
        .env("TWIG_WEB_TOKEN", state.token.as_deref().unwrap_or(""))
        .env("TWIG_WEB_CSRF", &state.csrf_token)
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

    let mut boot_lines = String::new();
    if let Some(ref m) = model {
        boot_lines.push_str(&format!(
            "{}\n",
            json!({"id": "cfg-m", "method": "model.set", "params": {"model": m}})
        ));
    }
    if let Some(ref e) = effort {
        boot_lines.push_str(&format!(
            "{}\n",
            json!({"id": "cfg-e", "method": "effort.set", "params": {"effort": e}})
        ));
    }
    if enable_study {
        boot_lines.push_str(&format!(
            "{}\n",
            json!({"id": "cfg-st", "method": "mode.study", "params": {"enabled": true}})
        ));
    }
    let gate_edits = if forced_role == Some("code") {
        Some(false)
    } else {
        req.get("gate_edits").and_then(Value::as_bool)
    };
    let req_min = req.get("minimal").and_then(Value::as_bool);
    let req_adp = req.get("adaptive").and_then(Value::as_bool);
    if role.is_some() || gate_edits.is_some() || req_min.is_some() || req_adp.is_some() {
        let is_plan = role.as_deref() == Some("plan");
        let is_ro = role.as_deref().is_some_and(|r| matches!(r, "advisor" | "scout" | "reviewer"));
        boot_lines.push_str(&format!(
            "{}\n",
            json!({"id": "cfg-p", "method": "mode.set", "params": {"plan": is_plan, "read_only": is_ro, "gate_edits": gate_edits.unwrap_or(false), "minimal": req_min, "adaptive": req_adp}})
        ));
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
    boot_lines.push_str(&format!("{turn_req}\n"));

    if let Err(e) = stdin_pipe
        .write_all(boot_lines.as_bytes())
        .and_then(|_| stdin_pipe.flush())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("write turn rpc: {e}"));
    }
    if let Ok(mut guard) = stdin_arc.lock() {
        *guard = Some(stdin_pipe);
    }
    {
        let mut g = state.runs.lock().map_err(|e| e.to_string())?;
        if let Some(slot) = g.get_mut(&sid) {
            slot.pid = pid;
            reserve_guard.armed = false;
        } else {
            if let Ok(mut guard) = stdin_arc.lock() {
                *guard = None;
            }
            let _ = child.kill();
            let _ = child.wait();
            return Ok(json!({"sid": sid, "worktree": repo, "queued": false, "cancelled": true}));
        }
    }
    broadcast_sse(state, &json!({"ev": "session.started", "sid": sid}));

    let st = state.clone();
    let sid_bg = sid.clone();
    let stdin_reader_arc = stdin_arc.clone();
    std::thread::spawn(move || {
        let mut turn_err: Option<Value> = None;
        for line in BufReader::new(stdout_pipe).lines().map_while(Result::ok) {
            let Ok(mut v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if let Some(ev_name) = v.get("ev").and_then(Value::as_str).map(str::to_owned) {
                if ev_name != "subagent.stream" {
                    if let Some(obj) = v.as_object_mut() {
                        if let Some(prev_sid) = obj.get("sid").cloned() {
                            if prev_sid.as_str() != Some(sid_bg.as_str()) {
                                obj.insert("child_sid".into(), prev_sid);
                            }
                        }
                        obj.insert("sid".into(), json!(sid_bg));
                    }
                    broadcast_sse(&st, &v);
                }
            }
            if v.get("id") == Some(&json!("turn-1")) {
                if let Ok(mut guard) = stdin_reader_arc.lock() {
                    *guard = None;
                }
                let err_val = v.get("error").cloned().filter(|e| !e.is_null());
                turn_err = err_val.clone();
                broadcast_sse(
                    &st,
                    &json!({
                        "ev": "session.idle",
                        "sid": sid_bg,
                        "error": err_val.unwrap_or(Value::Null),
                    }),
                );
                break;
            }
        }
        if let Ok(mut guard) = stdin_reader_arc.lock() {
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
            broadcast_sse(
                &st,
                &json!({
                    "ev": "session.settled",
                    "sid": sid_bg,
                    "error": turn_err.unwrap_or(Value::Null),
                }),
            );
        }
    });

    Ok(json!({"sid": sid, "worktree": repo, "queued": true}))
}

fn steer_running_turn(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
    let raw_text = req["input"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("steer input required")?;
    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), &state.default_repo)
        .unwrap_or_else(|_| state.default_repo.clone());
    let text = workspace::expand_web_mentions(raw_text, &wt, state);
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
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
    let run_opt = state
        .runs
        .lock()
        .map_err(|e| e.to_string())?
        .remove(sid);
    let Some(run) = run_opt else {
        return Ok(json!({"stopped": false}));
    };
    if let Ok(mut guard) = run.stdin.try_lock() {
        if let Some(ref mut pipe) = *guard {
            let _ = writeln!(pipe, "{}", json!({"id": "cancel", "method": "cancel", "params": {}}));
            let _ = pipe.flush();
        }
        *guard = None;
    }
    let pid = run.pid;
    if pid > 0 {
        #[cfg(unix)]
        unsafe {
            let _ = libc::kill(-(pid as i32), libc::SIGINT);
            let _ = libc::kill(-(pid as i32), libc::SIGTERM);
        }
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .output();
        }
    }
    broadcast_sse(
        state,
        &json!({"ev": "session.settled", "sid": sid, "reason": "cancelled"}),
    );
    Ok(json!({"stopped": pid > 0, "pid": pid}))
}

pub(super) fn resolve_session_approval(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
    let call_id = req["id"].as_str().ok_or("approval id required")?;
    let allow = req["allow"].as_bool().unwrap_or(false);
    let remember = req["remember"]
        .as_bool()
        .or_else(|| req["always"].as_bool())
        .unwrap_or(false);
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

    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), &state.default_repo)?;
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = locate_session_jsonl(sid)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| paths::state_dir().join("sessions"));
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

fn commit_session_worktree(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let sid = req["sid"].as_str().ok_or("sid required")?;
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
    let hint = req["hint"].as_str();
    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), default_repo)?;
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = locate_session_jsonl(sid)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| paths::state_dir().join("sessions"));
    let mut daemon = Daemon::new(&provider, &wt, &runs, sid, &cfg)?;
    daemon.dispatch("git.commit", &json!({"hint": hint}), &mut |_| {})
}

fn dispatch_session_rpc(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let method = req["method"].as_str().ok_or("method required")?;
    if !matches!(
        method,
        "session.rename"
            | "session.btw"
            | "session.fork"
            | "session.compact"
            | "session.rewind"
            | "session.suggest"
            | "context.transcript"
            | "session.apply"
            | "session.verify"
            | "edit.undo"
            | "mode.set"
            | "mode.operator"
            | "mode.study"
            | "blackboard"
            | "tasks.list"
            | "tasks.cancel"
            | "roles.get"
            | "roles.set"
            | "skill.manage"
            | "mcp.list"
            | "git.pr"
            | "git.flow"
            | "git.steward"
            | "git.worktree"
    ) {
        return Err(format!("unsupported web rpc method {method:?}"));
    }
    let sid = req["sid"].as_str().filter(|s| !s.is_empty()).ok_or("sid required")?;
    if !paths::valid_session(sid) {
        return Err("invalid session id".into());
    }
    let wt = hub::resolve_allowed_web_workspace(req["worktree"].as_str(), &state.default_repo)?;
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    let runs = locate_session_jsonl(sid)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| paths::state_dir().join("sessions"));
    let mut daemon = Daemon::new(&provider, &wt, &runs, sid, &cfg)?;
    daemon.dispatch(method, &params, &mut |mut ev| {
        if let Some(obj) = ev.as_object_mut() {
            obj.insert("sid".into(), json!(sid));
        }
        broadcast_sse(state, &ev);
    })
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
            for _ in 0..13 {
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
        assert!(r1.contains("401 Unauthorized") && r1.contains("Sign in - twig"));
        assert!(r1.contains("X-Frame-Options: DENY") && r1.contains("frame-ancestors 'none'"));
        assert!(!r1.contains("What are we building"));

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

        // 3. Authenticated `GET /` via session cookie serves cockpit HTML with ETag + injected CSRF meta tag.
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
        let etag = cockpit_etag("csrf-secret-123");
        assert!(r2.contains(&format!("ETag: {etag}")));

        // 3b. Revalidation with matching `If-None-Match` returns zero-body `304 Not Modified`.
        let mut c2b = TcpStream::connect(addr).unwrap();
        write!(
            c2b,
            "GET / HTTP/1.1\r\nHost: localhost\r\nCookie: twig_session={cookie_val}\r\nIf-None-Match: {etag}\r\n\r\n"
        )
        .unwrap();
        let mut r2b = String::new();
        c2b.read_to_string(&mut r2b).unwrap();
        assert!(r2b.contains("304 Not Modified") && !r2b.contains("<title>twig</title>"));
        assert!(!COCKPIT_TEMPLATE.contains("localStorage.getItem('twig_tok')"));
        assert!(!COCKPIT_TEMPLATE.contains("?token="));
        // 3c. Modular JS assets are served with ETag and strict static allowlist (no traversal).
        let mut ca = TcpStream::connect(addr).unwrap();
        write!(ca, "GET /assets/orb.js HTTP/1.1\r\nHost: localhost\r\nCookie: twig_session={cookie_val}\r\n\r\n").unwrap();
        let mut ra = String::new();
        ca.read_to_string(&mut ra).unwrap();
        assert!(ra.contains("200 OK") && ra.contains("text/javascript") && ra.contains("ORB_MODES"));
        let mut cb = TcpStream::connect(addr).unwrap();
        write!(cb, "GET /assets/../mod.rs HTTP/1.1\r\nHost: localhost\r\nCookie: twig_session={cookie_val}\r\n\r\n").unwrap();
        let mut rb = String::new();
        cb.read_to_string(&mut rb).unwrap();
        assert!(rb.contains("404 Not Found"));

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
