//! Zero-dependency warm stdio LSP 3.17 pool (`Content-Length` framing) with:
//! - Per-workspace persistent server reuse (activity refreshed on request settlement),
//! - 5-minute idle document `didClose` GC and 3-minute init-failure backoff,
//! - Post-edit `DiagnosticsLedger` that strips `file:line:col` prefixes before computing
//!   multiset deltas so shifting existing warnings produces zero context noise, and
//! - Edit-mismatch anchor reveal (returns up to 20 numbered lines near the closest anchor).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const LSP_TIMEOUT: Duration = Duration::from_secs(8);
const DIAG_WAIT: Duration = Duration::from_millis(1_500);
const DOC_IDLE_TTL: Duration = Duration::from_secs(300);
const SERVER_IDLE_TTL: Duration = Duration::from_secs(600);
const INIT_FAILURE_BACKOFF: Duration = Duration::from_secs(180);
const REVEAL_CAP_LINES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LspDiag {
    pub line: u64,
    pub col: u64,
    pub severity: u64,
    pub code: String,
    pub message: String,
}

impl LspDiag {
    fn sev_label(&self) -> &'static str {
        match self.severity {
            1 => "error",
            2 => "warn",
            3 => "info",
            _ => "hint",
        }
    }

    fn normalized_sig(&self) -> String {
        format!(
            "{}|{}|{}",
            self.severity,
            self.code.trim(),
            strip_leading_location(&self.message)
        )
    }
}

/// Strip leading `path/to/file.rs:123:45:` or `123:45:` prefixes so shifting lines
/// does not make an unchanged warning look like a brand-new diagnostic.
fn strip_leading_location(msg: &str) -> String {
    let trimmed = msg.trim();
    let mut parts = trimmed.splitn(4, ':');
    if let (Some(a), Some(b), Some(c), Some(rest)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    {
        let a_ok = !a.is_empty() && !a.contains(' ') && (a.contains('.') || a.contains('/'));
        let b_num = !b.is_empty() && b.chars().all(|ch| ch.is_ascii_digit());
        let c_num = !c.is_empty() && c.chars().all(|ch| ch.is_ascii_digit());
        if a_ok && b_num && c_num {
            return rest.trim().to_owned();
        }
    }
    let mut two = trimmed.splitn(3, ':');
    if let (Some(a), Some(b), Some(rest)) = (two.next(), two.next(), two.next()) {
        if !a.is_empty()
            && a.chars().all(|ch| ch.is_ascii_digit())
            && !b.is_empty()
            && b.chars().all(|ch| ch.is_ascii_digit())
        {
            return rest.trim().to_owned();
        }
    }
    trimmed.to_owned()
}

/// Line-shift-invariant multiset delta ledger (inspired by `omp` `DiagnosticsLedger`).
#[derive(Default)]
pub(super) struct DiagnosticsLedger {
    baselines: HashMap<PathBuf, HashMap<String, usize>>,
}

impl DiagnosticsLedger {
    pub(super) fn reduce(&mut self, path: &Path, current: &[LspDiag]) -> Vec<LspDiag> {
        let mut cur_counts: HashMap<String, usize> = HashMap::new();
        for d in current {
            *cur_counts.entry(d.normalized_sig()).or_insert(0) += 1;
        }
        let prev = self.baselines.get(path);
        let mut remaining_prev: HashMap<String, usize> = prev.cloned().unwrap_or_default();
        let mut fresh = Vec::new();
        for d in current {
            let sig = d.normalized_sig();
            if let Some(cnt) = remaining_prev.get_mut(&sig) {
                if *cnt > 0 {
                    *cnt -= 1;
                    continue;
                }
            }
            fresh.push(d.clone());
        }
        self.baselines.insert(path.to_path_buf(), cur_counts);
        fresh
    }
}

struct DiagStore {
    by_uri: HashMap<String, (u64, Vec<LspDiag>)>,
}

struct LspClient {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    rx: Receiver<Value>,
    diags: Arc<(Mutex<DiagStore>, Condvar)>,
    next_id: u64,
}

impl Drop for LspClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct WarmServer {
    client: LspClient,
    open_docs: HashMap<String, (i64, Instant)>,
    last_activity: Instant,
    dead: bool,
}

#[derive(Default)]
struct LspPool {
    servers: HashMap<(PathBuf, &'static str), Arc<Mutex<WarmServer>>>,
    backoff: HashMap<(PathBuf, &'static str), Instant>,
    ledger: DiagnosticsLedger,
}

fn pool() -> &'static Mutex<LspPool> {
    static POOL: OnceLock<Mutex<LspPool>> = OnceLock::new();
    POOL.get_or_init(|| Mutex::new(LspPool::default()))
}

fn bin_available(bin: &'static str) -> bool {
    static PROBES: OnceLock<Mutex<HashMap<&'static str, bool>>> = OnceLock::new();
    let cache = PROBES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&ok) = guard.get(bin) {
            return ok;
        }
    }
    let ok = Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok();
    if let Ok(mut guard) = cache.lock() {
        guard.insert(bin, ok);
    }
    ok
}

fn has_project_marker(root: &Path) -> bool {
    [
        "Cargo.toml",
        "go.mod",
        "tsconfig.json",
        "package.json",
        "pyproject.toml",
        "compile_commands.json",
    ]
    .iter()
    .any(|m| root.join(m).is_file())
}

fn detect_server(
    root: &Path,
    target: &Path,
) -> Option<(&'static str, &'static [&'static str], &'static str)> {
    let ext = target
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let candidates: &[(&str, &[&str], &str)] = match ext.as_str() {
        "rs" => &[("rust-analyzer", &[], "rust")],
        "go" => &[("gopls", &["serve"], "go")],
        "py" => &[("pyright-langserver", &["--stdio"], "python")],
        "ts" | "tsx" | "js" | "jsx" | "mjs" => {
            &[("typescript-language-server", &["--stdio"], "typescript")]
        }
        "c" | "h" | "cpp" | "hpp" => &[("clangd", &["--log=error"], "cpp")],
        _ if target.is_dir() => {
            if root.join("Cargo.toml").is_file() {
                &[("rust-analyzer", &[], "rust")]
            } else if root.join("go.mod").is_file() {
                &[("gopls", &["serve"], "go")]
            } else if root.join("tsconfig.json").is_file() {
                &[("typescript-language-server", &["--stdio"], "typescript")]
            } else if root.join("pyproject.toml").is_file() {
                &[("pyright-langserver", &["--stdio"], "python")]
            } else {
                return None;
            }
        }
        _ => return None,
    };
    candidates
        .iter()
        .copied()
        .find(|&(bin, _, _)| bin_available(bin))
}

fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len() + 12);
    out.push_str("file://");
    if !raw.starts_with('/') {
        out.push('/');
    }
    for (i, &b) in bytes.iter().enumerate() {
        let win_drive_colon = i == 1 && b == b':' && bytes[0].is_ascii_alphabetic();
        if b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/')
            || win_drive_colon
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn symbol_kind_label(kind: u64) -> &'static str {
    match kind {
        2 | 3 => "mod",
        5 => "class",
        6 => "method",
        10 => "enum",
        11 => "interface",
        12 => "fn",
        13 => "var",
        14 => "const",
        23 => "struct",
        26 => "type",
        _ => "sym",
    }
}

fn parse_publish_diagnostics(params: &Value) -> Option<(String, Vec<LspDiag>)> {
    let uri = params.get("uri").and_then(Value::as_str)?.to_owned();
    let arr = params.get("diagnostics").and_then(Value::as_array)?;
    let mut out = Vec::with_capacity(arr.len());
    for d in arr {
        let sev = d.get("severity").and_then(Value::as_u64).unwrap_or(1);
        let line = d
            .pointer("/range/start/line")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        let col = d
            .pointer("/range/start/character")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        let code = match d.get("code") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        let message = d
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_owned();
        if !message.is_empty() {
            out.push(LspDiag {
                line,
                col,
                severity: sev,
                code,
                message,
            });
        }
    }
    Some((uri, out))
}

impl LspClient {
    fn write_frame(stdin: &Mutex<ChildStdin>, msg: &Value) -> Result<(), String> {
        let body = msg.to_string();
        let mut out = stdin.lock().map_err(|_| "lsp stdin poisoned".to_owned())?;
        write!(out, "Content-Length: {}\r\n\r\n{}", body.len(), body)
            .map_err(|e| format!("lsp write: {e}"))?;
        out.flush().map_err(|e| format!("lsp flush: {e}"))
    }

    fn spawn(root: &Path, bin: &str, args: &[&str]) -> Result<Self, String> {
        let mut child = Command::new(bin)
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("spawn {bin}: {e}"))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("lsp missing stdin")?));
        let stdin_bg = stdin.clone();
        let stdout = child.stdout.take().ok_or("lsp missing stdout")?;
        let (tx, rx) = mpsc::channel();
        let diags = Arc::new((Mutex::new(DiagStore { by_uri: HashMap::new() }), Condvar::new()));
        let diags_bg = diags.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut content_len: Option<usize> = None;
                let mut header = String::new();
                loop {
                    header.clear();
                    match reader.read_line(&mut header) {
                        Ok(0) | Err(_) => return,
                        Ok(_) => {
                            let trimmed = header.trim();
                            if trimmed.is_empty() {
                                break;
                            }
                            if let Some((k, v)) = trimmed.split_once(':') {
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    content_len = v.trim().parse::<usize>().ok();
                                }
                            }
                        }
                    }
                }
                let Some(len) = content_len else {
                    continue;
                };
                if len == 0 {
                    continue;
                }
                if len > 8 * 1024 * 1024 {
                    if std::io::copy(&mut (&mut reader).take(len as u64), &mut std::io::sink()).is_err() {
                        return;
                    }
                    continue;
                }
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_err() {
                    return;
                }
                if let Ok(val) = serde_json::from_slice::<Value>(&buf) {
                    if let Some(method) = val.get("method").and_then(Value::as_str) {
                        if method == "textDocument/publishDiagnostics" {
                            if let Some((uri, list)) =
                                val.get("params").and_then(parse_publish_diagnostics)
                            {
                                if let Ok(mut st) = diags_bg.0.lock() {
                                    let next_gen = st
                                        .by_uri
                                        .get(&uri)
                                        .map(|(g, _)| g.saturating_add(1))
                                        .unwrap_or(1);
                                    st.by_uri.insert(uri, (next_gen, list));
                                    diags_bg.1.notify_all();
                                }
                            }
                        } else if let Some(req_id) = val.get("id") {
                            let result = if method == "workspace/configuration" {
                                let n = val
                                    .pointer("/params/items")
                                    .and_then(Value::as_array)
                                    .map_or(1, Vec::len);
                                Value::Array(vec![Value::Null; n])
                            } else {
                                Value::Null
                            };
                            let _ = Self::write_frame(
                                &stdin_bg,
                                &json!({"jsonrpc": "2.0", "id": req_id, "result": result}),
                            );
                        }
                        continue;
                    }
                    if val.get("id").is_some() && tx.send(val).is_err() {
                        return;
                    }
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            rx,
            diags,
            next_id: 0,
        })
    }

    fn send_frame(&mut self, msg: &Value) -> Result<(), String> {
        Self::write_frame(&self.stdin, msg)
    }

    fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.send_frame(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        self.send_frame(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        let deadline = Instant::now() + timeout;
        loop {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Err(format!("LSP `{method}` timed out after {}s", timeout.as_secs()));
            }
            match self.rx.recv_timeout(rem.min(Duration::from_millis(100))) {
                Ok(v) => {
                    if v.get("id").and_then(Value::as_u64) != Some(id) {
                        continue;
                    }
                    if let Some(err) = v.get("error") {
                        return Err(err["message"]
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| err.to_string()));
                    }
                    return Ok(v.get("result").cloned().unwrap_or(Value::Null));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err("LSP server closed stdout".into());
                }
            }
        }
    }

    fn diag_gen(&self, uri: &str) -> u64 {
        self.diags
            .0
            .lock()
            .ok()
            .and_then(|s| s.by_uri.get(uri).map(|(g, _)| *g))
            .unwrap_or(0)
    }

    fn wait_diagnostics(&self, uri: &str, after_gen: u64, timeout: Duration) -> Option<Vec<LspDiag>> {
        let (lock, cv) = &*self.diags;
        let mut st = lock.lock().ok()?;
        let deadline = Instant::now() + timeout;
        loop {
            if let Some((g, list)) = st.by_uri.get(uri) {
                if *g > after_gen {
                    return Some(list.clone());
                }
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return None;
            }
            let (next_st, _) = cv.wait_timeout(st, rem).ok()?;
            st = next_st;
        }
    }
}

impl WarmServer {
    fn gc_idle_docs(&mut self) {
        let now = Instant::now();
        let stale: Vec<String> = self
            .open_docs
            .iter()
            .filter(|(_, (_, ts))| now.duration_since(*ts) >= DOC_IDLE_TTL)
            .map(|(uri, _)| uri.clone())
            .collect();
        for uri in stale {
            let _ = self
                .client
                .notify("textDocument/didClose", json!({"textDocument": {"uri": uri}}));
            self.open_docs.remove(&uri);
        }
    }

    fn sync_document(&mut self, uri: &str, lang_id: &str, text: &str) -> Result<(), String> {
        let now = Instant::now();
        if let Some((ver, ts)) = self.open_docs.get_mut(uri) {
            *ver += 1;
            *ts = now;
            let v = *ver;
            self.client.notify(
                "textDocument/didChange",
                json!({
                    "textDocument": {"uri": uri, "version": v},
                    "contentChanges": [{"text": text}]
                }),
            )?;
            let _ = self
                .client
                .notify("textDocument/didSave", json!({"textDocument": {"uri": uri}, "text": text}));
        } else {
            self.client.notify(
                "textDocument/didOpen",
                json!({
                    "textDocument": {"uri": uri, "languageId": lang_id, "version": 1, "text": text}
                }),
            )?;
            self.open_docs.insert(uri.to_owned(), (1, now));
        }
        Ok(())
    }
}

impl LspPool {
    fn gc_idle_servers(&mut self) {
        let now = Instant::now();
        self.servers.retain(|_, arc| {
            arc.try_lock()
                .map(|s| !s.dead && now.duration_since(s.last_activity) < SERVER_IDLE_TTL)
                .unwrap_or(true)
        });
    }
}

fn acquire_warm_server(
    canon: &Path,
    bin: &'static str,
    args: &'static [&'static str],
) -> Result<Arc<Mutex<WarmServer>>, String> {
    let key = (canon.to_path_buf(), bin);
    {
        let mut guard = pool().lock().map_err(|_| "lsp pool poisoned".to_owned())?;
        guard.gc_idle_servers();
        if let Some(failed_at) = guard.backoff.get(&key) {
            if Instant::now().duration_since(*failed_at) < INIT_FAILURE_BACKOFF {
                return Err(format!("{bin} is in 3-minute backoff after init failure"));
            }
            guard.backoff.remove(&key);
        }
        if let Some(existing) = guard.servers.get(&key).cloned() {
            return Ok(existing);
        }
    }
    let mut client = match LspClient::spawn(canon, bin, args) {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut guard) = pool().lock() {
                guard.backoff.insert(key, Instant::now());
            }
            return Err(e);
        }
    };
    let root_uri = file_uri(canon);
    let init_res = client.request(
        "initialize",
        json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                    "publishDiagnostics": {}
                },
                "workspace": {"symbol": {}}
            }
        }),
        LSP_TIMEOUT,
    );
    if let Err(e) = init_res.and_then(|_| client.notify("initialized", json!({}))) {
        if let Ok(mut guard) = pool().lock() {
            guard.backoff.insert(key, Instant::now());
        }
        return Err(e);
    }
    let arc = Arc::new(Mutex::new(WarmServer {
        client,
        open_docs: HashMap::new(),
        last_activity: Instant::now(),
        dead: false,
    }));
    let mut guard = pool().lock().map_err(|_| "lsp pool poisoned".to_owned())?;
    Ok(guard
        .servers
        .entry(key)
        .or_insert_with(|| arc.clone())
        .clone())
}

fn flatten_doc_symbols(items: &[Value], prefix: &str, out: &mut Vec<String>) {
    for item in items {
        if out.len() >= 200 {
            break;
        }
        let name = item["name"].as_str().unwrap_or("?");
        let kind = symbol_kind_label(item["kind"].as_u64().unwrap_or(0));
        let line = item
            .pointer("/selectionRange/start/line")
            .or_else(|| item.pointer("/range/start/line"))
            .or_else(|| item.pointer("/location/range/start/line"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
            + 1;
        let qualified = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}::{name}")
        };
        out.push(format!("{line:>4}: [{kind}] {qualified}"));
        if let Some(children) = item.get("children").and_then(Value::as_array) {
            flatten_doc_symbols(children, &qualified, out);
        }
    }
}

pub(super) fn query_lsp(root: &Path, base: &Path, symbol: Option<&str>) -> Result<String, String> {
    let (bin, args, lang_id) = detect_server(root, base)
        .ok_or_else(|| "no matching local LSP binary found".to_owned())?;
    let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let srv_arc = acquire_warm_server(&canon, bin, args)?;
    let mut srv = srv_arc.lock().map_err(|_| "warm lsp poisoned".to_owned())?;
    srv.gc_idle_docs();
    let res = if let Some(q) = symbol.map(str::trim).filter(|s| !s.is_empty()) {
        srv.client
            .request("workspace/symbol", json!({"query": q}), LSP_TIMEOUT)
            .and_then(|val| {
                let arr = val.as_array().cloned().unwrap_or_default();
                if arr.is_empty() {
                    return Err(format!("{bin} returned 0 workspace symbols for {q:?}"));
                }
                let mut lines = Vec::new();
                for item in arr.iter().take(80) {
                    let name = item["name"].as_str().unwrap_or("?");
                    let kind = symbol_kind_label(item["kind"].as_u64().unwrap_or(0));
                    let container = item["containerName"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(|c| format!(" (in {c})"))
                        .unwrap_or_default();
                    let uri = item.pointer("/location/uri").and_then(Value::as_str).unwrap_or("");
                    let rel = uri.strip_prefix(&format!("{}/", file_uri(&canon))).unwrap_or(uri);
                    let line = item
                        .pointer("/location/range/start/line")
                        .and_then(Value::as_u64)
                        .unwrap_or(0)
                        + 1;
                    lines.push(format!("[{kind}] {rel}:{line}: {name}{container}"));
                }
                Ok(format!("### LSP Workspace Symbols via `{bin}`\n{}", lines.join("\n")))
            })
    } else if base.is_file() {
        let text = std::fs::read_to_string(base).map_err(|e| e.to_string())?;
        let uri = file_uri(base);
        srv.sync_document(&uri, lang_id, &text)?;
        srv.client
            .request("textDocument/documentSymbol", json!({"textDocument": {"uri": uri}}), LSP_TIMEOUT)
            .and_then(|val| {
                let arr = val.as_array().cloned().unwrap_or_default();
                let mut lines = Vec::new();
                flatten_doc_symbols(&arr, "", &mut lines);
                if lines.is_empty() {
                    return Err(format!("{bin} returned 0 document symbols"));
                }
                Ok(format!("### LSP Document Symbols via `{bin}`\n{}", lines.join("\n")))
            })
    } else {
        Err("LSP directory mode requires `symbol` query or a single file `path`".into())
    };
    srv.last_activity = Instant::now();
    if matches!(&res, Err(e) if e.contains("closed stdout") || e.contains("lsp write")) {
        srv.dead = true;
    }
    res
}

/// Push an edited file to the warm workspace LSP server, wait briefly for fresh diagnostics,
/// and return ONLY newly introduced errors/warnings via `DiagnosticsLedger::reduce`.
pub(super) fn diagnostics_after_edit(root: &Path, target: &Path, rel: &str) -> Option<String> {
    if std::env::var("TWIG_LSP_DIAGNOSTICS").as_deref() == Ok("0") || !has_project_marker(root) {
        return None;
    }
    let text = std::fs::read_to_string(target).ok()?;
    let (bin, args, lang_id) = detect_server(root, target)?;
    let canon = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let srv_arc = acquire_warm_server(&canon, bin, args).ok()?;
    let uri = file_uri(target);
    let raw_diags = {
        let mut srv = srv_arc.lock().ok()?;
        srv.gc_idle_docs();
        let prev_gen = srv.client.diag_gen(&uri);
        if srv.sync_document(&uri, lang_id, &text).is_err() {
            srv.dead = true;
            return None;
        }
        let waited = srv.client.wait_diagnostics(&uri, prev_gen, DIAG_WAIT);
        srv.last_activity = Instant::now();
        waited?
    };
    let fresh: Vec<LspDiag> = pool()
        .lock()
        .ok()?
        .ledger
        .reduce(target, &raw_diags)
        .into_iter()
        .filter(|d| d.severity <= 2)
        .collect();
    if fresh.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(fresh.len().min(12));
    for d in fresh.iter().take(12) {
        let code = if d.code.is_empty() {
            String::new()
        } else {
            format!(" ({})", d.code)
        };
        lines.push(format!(
            "- {rel}:{}:{} [{}]{code} {}",
            d.line,
            d.col,
            d.sev_label(),
            d.message
        ));
    }
    Some(format!(
        "\n\n[LSP new diagnostics after edit ({bin}): {} issue(s)]\n{}",
        fresh.len(),
        lines.join("\n")
    ))
}

/// On `edit` match failure, locate the closest matching anchor line in `before` and
/// return up to 20 numbered surrounding lines so the model fixes the edit in one step
/// without burning an extra `read` turn (inspired by `omp` `SEEN_LINE_REVEAL_CAP`).
pub(super) fn reveal_edit_anchor(before: &str, old_string: &str, path: &str) -> String {
    let file_lines: Vec<&str> = before.lines().collect();
    if file_lines.is_empty() {
        return String::new();
    }
    let anchors: Vec<&str> = old_string
        .lines()
        .map(str::trim)
        .filter(|l| l.len() >= 3)
        .take(8)
        .collect();
    if anchors.is_empty() {
        return String::new();
    }
    let mut best_line: Option<(usize, usize)> = None;
    for (idx, line) in file_lines.iter().enumerate() {
        let tl = line.trim();
        if tl.is_empty() {
            continue;
        }
        let mut score = 0usize;
        for a in &anchors {
            if tl == *a {
                score += 100 + a.len();
            } else if tl.contains(a) || a.contains(tl) {
                score += 30 + tl.len().min(a.len());
            }
        }
        if score > 0 && best_line.is_none_or(|(_, s)| score > s) {
            best_line = Some((idx, score));
        }
    }
    let Some((center, _)) = best_line else {
        return String::new();
    };
    let start = center.saturating_sub(REVEAL_CAP_LINES / 3);
    let end = (start + REVEAL_CAP_LINES).min(file_lines.len());
    let line_hash2 = |line: &str| -> String {
        let mut h: u32 = 0x811c_9dc5;
        for &b in line.trim_end_matches('\r').as_bytes() {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
        format!("{:02x}", ((h >> 24) ^ (h >> 16) ^ (h >> 8) ^ h) & 0xff)
    };
    let snippet = file_lines[start..end]
        .iter()
        .enumerate()
        .map(|(i, l)| format!("{:>4}:{}| {l}", start + i + 1, line_hash2(l)))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "\n\n[Closest anchor in `{path}` around line {} (lines {}-{})]\n{snippet}",
        center + 1,
        start + 1,
        end
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_ledger_ignores_line_shifts_and_reports_only_new_errors() {
        let mut ledger = DiagnosticsLedger::default();
        let file = PathBuf::from("src/demo.rs");
        let before: Vec<LspDiag> = (1..=30)
            .map(|ln| LspDiag {
                line: ln * 2,
                col: 5,
                severity: 2,
                code: "dead_code".into(),
                message: format!("src/demo.rs:{}:5: function `old_{ln}` is never used", ln * 2),
            })
            .collect();
        let first = ledger.reduce(&file, &before);
        assert_eq!(first.len(), 30);

        // Shift all 30 warnings down by 3 lines and add 1 real type error.
        let mut after: Vec<LspDiag> = (1..=30)
            .map(|ln| LspDiag {
                line: ln * 2 + 3,
                col: 5,
                severity: 2,
                code: "dead_code".into(),
                message: format!(
                    "src/demo.rs:{}:5: function `old_{ln}` is never used",
                    ln * 2 + 3
                ),
            })
            .collect();
        after.push(LspDiag {
            line: 12,
            col: 9,
            severity: 1,
            code: "E0308".into(),
            message: "mismatched types: expected `usize`, found `&str`".into(),
        });
        let delta = ledger.reduce(&file, &after);
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].code, "E0308");
        assert_eq!(delta[0].line, 12);
    }

    #[test]
    fn reveal_edit_anchor_returns_numbered_window_around_closest_match() {
        let doc = (1..=50)
            .map(|n| format!("fn step_{n}() {{ let x = {n}; }}"))
            .collect::<Vec<_>>()
            .join("\n");
        let hint = reveal_edit_anchor(&doc, "fn step_25() {\n    let x = 999;\n}", "src/a.rs");
        assert!(hint.contains("around line 25"), "{hint}");
        assert!(hint.contains("  25:") && hint.contains("| fn step_25()"), "{hint}");
        assert!(hint.lines().count() <= 24);
    }

    #[test]
    fn file_uri_percent_encodes_spaces_and_special_chars() {
        let u = file_uri(Path::new("/tmp/my repo/[route]#1?a%b.ts"));
        assert_eq!(u, "file:///tmp/my%20repo/%5Broute%5D%231%3Fa%25b.ts");
    }
}
