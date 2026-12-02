//! Lightweight pure-stdlib Debug Adapter Protocol (`dap`) tool (`Content-Length` JSON-RPC).
//!
//! Confines debuggee paths strictly inside the session worktree, allowlists known local
//! debug adapters (`lldb-dap`/`lldb-vscode`/`codelldb`, `gdb --interpreter=dap`, `dlv dap`,
//! `python3 -m debugpy.adapter`), and auto-snapshots threads + stack + local variables on
//! every stop so one tool call gives the model full execution context.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::runtime::policy::{is_control_plane_path, is_sensitive_secret_path};

const MAX_DAP_FRAME_BYTES: usize = 8 * 1024 * 1024;
const MAX_OUTPUT_BUF_BYTES: usize = 16 * 1024;
const MAX_DAP_SESSIONS: usize = 4;
const IDLE_TTL: Duration = Duration::from_secs(600);

static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
struct StoppedEvent {
    reason: String,
    thread_id: Option<i64>,
    description: Option<String>,
}

#[derive(Default)]
struct DapInner {
    responses: HashMap<u64, Value>,
    initialized: bool,
    stopped: Option<StoppedEvent>,
    terminated: bool,
    exit_code: Option<i64>,
    output_buf: String,
    reader_eof: bool,
}

struct DapSession {
    id: String,
    worktree: PathBuf,
    adapter: String,
    program: PathBuf,
    child: Option<Child>,
    writer: Box<dyn Write + Send>,
    next_seq: u64,
    active_thread_id: i64,
    top_frame_id: Option<i64>,
    last_used: Instant,
    state: Arc<(Mutex<DapInner>, Condvar)>,
}

impl Drop for DapSession {
    fn drop(&mut self) {
        if let Some(ref mut c) = self.child {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn sessions() -> &'static Mutex<HashMap<String, DapSession>> {
    static MAP: OnceLock<Mutex<HashMap<String, DapSession>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn schema() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "dap",
            "description": "Interactive Debug Adapter Protocol (`dap`) debugger for compiled Rust/C/C++ (`lldb-dap` / `gdb`), Go (`dlv dap`), and Python (`debugpy`) programs inside the worktree. `launch` starts the debuggee, sets breakpoints, runs to the first hit/crash, and returns the stop reason, stack trace, and local variables in one call.",
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["launch", "continue", "next", "step_in", "step_out", "stack", "variables", "evaluate", "breakpoints", "stop", "status"]
                    },
                    "program": {"type": "string", "description": "Worktree-relative path to binary or script (required for action=\"launch\")."},
                    "args": {"type": "array", "items": {"type": "string"}, "description": "CLI arguments passed to debuggee on launch."},
                    "cwd": {"type": "string", "description": "Optional working directory inside the worktree."},
                    "adapter": {"type": "string", "enum": ["auto", "lldb", "gdb", "debugpy", "dlv"]},
                    "stop_on_entry": {"type": "boolean"},
                    "breakpoints": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "file": {"type": "string"},
                                "line": {"type": "integer"},
                                "condition": {"type": "string"}
                            },
                            "required": ["file", "line"]
                        }
                    },
                    "file": {"type": "string", "description": "Shorthand source file path when passing `lines`."},
                    "lines": {"type": "array", "items": {"type": "integer"}, "description": "Shorthand 1-based line numbers for `file`."},
                    "session_id": {"type": "string", "description": "Active DAP session id (defaults to most recent session in this worktree)."},
                    "expression": {"type": "string", "description": "Expression to evaluate in the current stack frame (`action=\"evaluate\"`)."},
                    "frame_id": {"type": "integer"},
                    "variables_reference": {"type": "integer", "description": "Expand nested struct/slice/dict variablesReference (`action=\"variables\"`)."},
                    "timeout_secs": {"type": "integer", "description": "Max seconds to wait for debuggee stop (1..60, default 15)."}
                },
                "required": ["action"]
            }
        }
    })
}

pub(crate) fn is_read_only_action(args: &Value) -> bool {
    matches!(
        args.get("action").and_then(Value::as_str).unwrap_or("status"),
        "status" | "stack" | "variables"
    )
}

/// Returns `true` if any path argument in `args` touches sensitive/control-plane files or escapes `worktree`.
pub(crate) fn args_escape_or_touch_sensitive(worktree: &Path, args: &Value) -> bool {
    let canon_wt = worktree.canonicalize().unwrap_or_else(|_| worktree.to_path_buf());
    for key in ["program", "cwd", "file"] {
        if let Some(raw) = args.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            if check_confined(&canon_wt, raw).is_err() {
                return true;
            }
        }
    }
    if let Some(arr) = args.get("breakpoints").and_then(Value::as_array) {
        for bp in arr {
            if let Some(raw) = bp.get("file").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                if check_confined(&canon_wt, raw).is_err() {
                    return true;
                }
            }
        }
    }
    false
}

fn check_confined(canon_wt: &Path, raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("empty path".into());
    }
    if is_sensitive_secret_path(trimmed) || is_control_plane_path(trimmed) {
        return Err(format!("refused sensitive or control-plane path `{trimmed}`"));
    }
    let joined = if Path::new(trimmed).is_absolute() {
        PathBuf::from(trimmed)
    } else {
        canon_wt.join(trimmed)
    };
    if joined
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
        && !joined.exists()
    {
        return Err(format!("path `{trimmed}` escapes worktree"));
    }
    let resolved = if joined.exists() {
        joined
            .canonicalize()
            .map_err(|e| format!("cannot resolve `{trimmed}`: {e}"))?
    } else if let Some(parent) = joined.parent() {
        let cp = parent
            .canonicalize()
            .map_err(|e| format!("cannot resolve parent of `{trimmed}`: {e}"))?;
        cp.join(joined.file_name().unwrap_or_default())
    } else {
        joined
    };
    if !resolved.starts_with(canon_wt) {
        return Err(format!(
            "path `{trimmed}` resolves outside worktree `{}`",
            canon_wt.display()
        ));
    }
    Ok(resolved)
}

fn find_in_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|d| d.join(bin))
        .find(|p| p.is_file())
}

fn resolve_adapter(requested: &str, program: &Path) -> Result<(String, PathBuf, Vec<String>), String> {
    let ext = program
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = match requested {
        "" | "auto" => {
            if ext == "py" {
                "debugpy"
            } else if ext == "go" {
                "dlv"
            } else if find_in_path("lldb-dap").is_some()
                || find_in_path("lldb-vscode").is_some()
                || find_in_path("codelldb").is_some()
            {
                "lldb"
            } else if find_in_path("gdb").is_some() {
                "gdb"
            } else if find_in_path("dlv").is_some() {
                "dlv"
            } else {
                return Err(
                    "no supported DAP adapter found on PATH (install `lldb-dap`, `gdb` >= 14, `dlv`, or `python3 -m pip install debugpy`)"
                        .into(),
                );
            }
        }
        "lldb" | "gdb" | "debugpy" | "dlv" => requested,
        other => return Err(format!("unsupported adapter `{other}` (expected auto|lldb|gdb|debugpy|dlv)")),
    };

    match kind {
        "lldb" => {
            for cand in ["lldb-dap", "lldb-vscode", "codelldb"] {
                if let Some(p) = find_in_path(cand) {
                    return Ok((cand.to_owned(), p, Vec::new()));
                }
            }
            Err("`lldb-dap` / `lldb-vscode` not found on PATH".into())
        }
        "gdb" => {
            let p = find_in_path("gdb").ok_or("`gdb` not found on PATH")?;
            Ok(("gdb".into(), p, vec!["--interpreter=dap".into()]))
        }
        "dlv" => {
            let p = find_in_path("dlv").ok_or("`dlv` not found on PATH")?;
            Ok(("dlv".into(), p, vec!["dap".into()]))
        }
        "debugpy" => {
            let py = find_in_path("python3")
                .or_else(|| find_in_path("python"))
                .ok_or("`python3` not found on PATH")?;
            let ok = Command::new(&py)
                .args(["-c", "import debugpy"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                return Err("Python `debugpy` package is not installed (`python3 -m pip install debugpy`)".into());
            }
            Ok(("debugpy".into(), py, vec!["-m".into(), "debugpy.adapter".into()]))
        }
        _ => unreachable!(),
    }
}

fn read_dap_frame<R: BufRead>(reader: &mut R) -> Result<Value, String> {
    let mut content_len: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("EOF".into());
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if content_len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().ok();
            }
        }
    }
    let len = content_len.ok_or("missing Content-Length")?;
    if len > MAX_DAP_FRAME_BYTES {
        return Err(format!("DAP frame {len} bytes exceeds cap"));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
    serde_json::from_slice(&buf).map_err(|e| e.to_string())
}

fn spawn_reader_thread<R: Read + Send + 'static>(raw_out: R, state: Arc<(Mutex<DapInner>, Condvar)>) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(raw_out);
        while let Ok(msg) = read_dap_frame(&mut reader) {
            let Ok(mut inner) = state.0.lock() else { break };
            match msg.get("type").and_then(Value::as_str).unwrap_or("") {
                "response" => {
                    if let Some(rseq) = msg.get("request_seq").and_then(Value::as_u64) {
                        inner.responses.insert(rseq, msg);
                    }
                }
                "event" => match msg.get("event").and_then(Value::as_str).unwrap_or("") {
                    "initialized" => inner.initialized = true,
                    "stopped" => {
                        let body = msg.get("body").unwrap_or(&Value::Null);
                        inner.stopped = Some(StoppedEvent {
                            reason: body
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or("stopped")
                                .to_owned(),
                            thread_id: body.get("threadId").and_then(Value::as_i64),
                            description: body
                                .get("description")
                                .or_else(|| body.get("text"))
                                .and_then(Value::as_str)
                                .map(str::to_owned),
                        });
                    }
                    "exited" => {
                        if let Some(code) = msg.pointer("/body/exitCode").and_then(Value::as_i64) {
                            inner.exit_code = Some(code);
                        }
                    }
                    "terminated" => inner.terminated = true,
                    "output" => {
                        let cat = msg
                            .pointer("/body/category")
                            .and_then(Value::as_str)
                            .unwrap_or("console");
                        if cat != "telemetry" {
                            if let Some(txt) = msg.pointer("/body/output").and_then(Value::as_str) {
                                inner.output_buf.push_str(txt);
                                if inner.output_buf.len() > MAX_OUTPUT_BUF_BYTES {
                                    let keep_from = inner.output_buf.len() - MAX_OUTPUT_BUF_BYTES / 2;
                                    let boundary = inner
                                        .output_buf
                                        .char_indices()
                                        .map(|(i, _)| i)
                                        .find(|&i| i >= keep_from)
                                        .unwrap_or(0);
                                    inner.output_buf.drain(..boundary);
                                }
                            }
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
            state.1.notify_all();
        }
        if let Ok(mut inner) = state.0.lock() {
            inner.reader_eof = true;
            inner.terminated = true;
            state.1.notify_all();
        }
    });
}

impl DapSession {
    fn from_transport<R: Read + Send + 'static, W: Write + Send + 'static>(
        id: String,
        worktree: PathBuf,
        adapter: String,
        program: PathBuf,
        child: Option<Child>,
        writer: W,
        reader: R,
    ) -> Self {
        let state = Arc::new((Mutex::new(DapInner::default()), Condvar::new()));
        spawn_reader_thread(reader, state.clone());
        Self {
            id,
            worktree,
            adapter,
            program,
            child,
            writer: Box::new(writer),
            next_seq: 1,
            active_thread_id: 1,
            top_frame_id: None,
            last_used: Instant::now(),
            state,
        }
    }

    fn send_request_async(&mut self, command: &str, arguments: Value) -> Result<u64, String> {
        let seq = self.next_seq;
        self.next_seq += 1;
        let payload = serde_json::to_vec(&json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        }))
        .map_err(|e| e.to_string())?;
        write!(self.writer, "Content-Length: {}\r\n\r\n", payload.len())
            .and_then(|()| self.writer.write_all(&payload))
            .and_then(|()| self.writer.flush())
            .map_err(|e| format!("DAP write `{command}` failed: {e}"))?;
        Ok(seq)
    }

    fn wait_response(&self, seq: u64, timeout: Duration) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        let mut inner = self.state.0.lock().map_err(|_| "DAP lock poisoned")?;
        loop {
            if let Some(resp) = inner.responses.remove(&seq) {
                if resp.get("success").and_then(Value::as_bool) == Some(false) {
                    let msg = resp
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("request failed");
                    return Err(msg.to_owned());
                }
                return Ok(resp.get("body").cloned().unwrap_or(Value::Null));
            }
            if inner.reader_eof {
                return Err("DAP adapter closed stdout unexpectedly".into());
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("timed out waiting for DAP response #{seq}"));
            }
            let (g, _) = self
                .state
                .1
                .wait_timeout(inner, deadline - now)
                .map_err(|_| "DAP condvar poisoned")?;
            inner = g;
        }
    }

    fn request(&mut self, command: &str, arguments: Value, timeout: Duration) -> Result<Value, String> {
        let seq = self.send_request_async(command, arguments)?;
        self.wait_response(seq, timeout)
    }

    fn wait_initialized(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let Ok(mut inner) = self.state.0.lock() else { return };
        while !inner.initialized && !inner.reader_eof {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let Ok((g, _)) = self.state.1.wait_timeout(inner, deadline - now) else {
                break;
            };
            inner = g;
        }
    }

    fn clear_stop_flag(&self) {
        if let Ok(mut inner) = self.state.0.lock() {
            inner.stopped = None;
        }
    }

    fn wait_stop_or_exit(&mut self, timeout: Duration) -> Result<Value, String> {
        let deadline = Instant::now() + timeout;
        let stopped_opt = {
            let mut inner = self.state.0.lock().map_err(|_| "DAP lock poisoned")?;
            loop {
                if let Some(st) = inner.stopped.clone() {
                    break Some(st);
                }
                if inner.terminated || inner.exit_code.is_some() || inner.reader_eof {
                    break None;
                }
                let now = Instant::now();
                if now >= deadline {
                    let out = drain_output(&mut inner);
                    return Ok(json!({
                        "session_id": self.id,
                        "status": "running",
                        "notice": format!("debuggee did not hit a breakpoint within {}s (still running)", timeout.as_secs()),
                        "output": out,
                    }));
                }
                let (g, _) = self
                    .state
                    .1
                    .wait_timeout(inner, deadline - now)
                    .map_err(|_| "DAP condvar poisoned")?;
                inner = g;
            }
        };

        if let Some(st) = stopped_opt {
            if let Some(tid) = st.thread_id {
                self.active_thread_id = tid;
            } else if let Ok(tb) = self.request("threads", json!({}), Duration::from_secs(3)) {
                if let Some(tid) = tb.pointer("/threads/0/id").and_then(Value::as_i64) {
                    self.active_thread_id = tid;
                }
            }
            let frames = self.fetch_frames(12);
            let location = frames.first().cloned().unwrap_or(Value::Null);
            let locals = if let Some(fid) = self.top_frame_id {
                self.fetch_frame_locals(fid)
            } else {
                Vec::new()
            };
            let out = self
                .state
                .0
                .lock()
                .ok()
                .map(|mut g| drain_output(&mut g))
                .unwrap_or_default();
            Ok(json!({
                "session_id": self.id,
                "adapter": self.adapter,
                "status": "stopped",
                "reason": st.reason,
                "description": st.description,
                "thread_id": self.active_thread_id,
                "location": location,
                "stack": frames,
                "locals": locals,
                "output": out,
            }))
        } else {
            let (exit_code, out) = self
                .state
                .0
                .lock()
                .ok()
                .map(|mut g| (g.exit_code, drain_output(&mut g)))
                .unwrap_or((None, String::new()));
            Ok(json!({
                "session_id": self.id,
                "adapter": self.adapter,
                "status": "exited",
                "exit_code": exit_code,
                "output": out,
            }))
        }
    }

    fn fetch_frames(&mut self, levels: u64) -> Vec<Value> {
        let Ok(st) = self.request(
            "stackTrace",
            json!({"threadId": self.active_thread_id, "startFrame": 0, "levels": levels}),
            Duration::from_secs(3),
        ) else {
            return Vec::new();
        };
        let arr = st
            .get("stackFrames")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.top_frame_id = arr.first().and_then(|f| f.get("id").and_then(Value::as_i64));
        arr.into_iter()
            .map(|f| {
                let raw_path = f.pointer("/source/path").and_then(Value::as_str).unwrap_or("");
                let rel = Path::new(raw_path)
                    .strip_prefix(&self.worktree)
                    .ok()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| raw_path.to_owned());
                json!({
                    "frame_id": f.get("id").and_then(Value::as_i64).unwrap_or(0),
                    "name": f.get("name").and_then(Value::as_str).unwrap_or("?"),
                    "file": rel,
                    "line": f.get("line").and_then(Value::as_i64).unwrap_or(0),
                })
            })
            .collect()
    }

    fn fetch_frame_locals(&mut self, frame_id: i64) -> Vec<Value> {
        let Ok(sc) = self.request("scopes", json!({"frameId": frame_id}), Duration::from_secs(3)) else {
            return Vec::new();
        };
        let Some(scopes) = sc.get("scopes").and_then(Value::as_array) else {
            return Vec::new();
        };
        let target = scopes
            .iter()
            .find(|s| !s.get("expensive").and_then(Value::as_bool).unwrap_or(false))
            .or_else(|| scopes.first());
        let Some(vref) = target
            .and_then(|s| s.get("variablesReference"))
            .and_then(Value::as_i64)
            .filter(|&r| r > 0)
        else {
            return Vec::new();
        };
        self.fetch_variables_by_ref(vref)
    }

    fn fetch_variables_by_ref(&mut self, vref: i64) -> Vec<Value> {
        let Ok(vb) = self.request(
            "variables",
            json!({"variablesReference": vref, "count": 24}),
            Duration::from_secs(3),
        ) else {
            return Vec::new();
        };
        vb.get("variables")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .take(24)
                    .map(|v| {
                        json!({
                            "name": v.get("name").and_then(Value::as_str).unwrap_or(""),
                            "value": v.get("value").and_then(Value::as_str).unwrap_or(""),
                            "type": v.get("type").and_then(Value::as_str).unwrap_or(""),
                            "variables_reference": v.get("variablesReference").and_then(Value::as_i64).unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn apply_breakpoints(&mut self, canon_wt: &Path, args: &Value) -> Result<Vec<Value>, String> {
        let mut grouped: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
        if let Some(arr) = args.get("breakpoints").and_then(Value::as_array) {
            for bp in arr {
                let raw_f = bp.get("file").and_then(Value::as_str).unwrap_or("");
                let line = bp.get("line").and_then(Value::as_i64).unwrap_or(0);
                if line <= 0 {
                    continue;
                }
                let fpath = check_confined(canon_wt, raw_f)?;
                let mut item = json!({"line": line});
                if let Some(cond) = bp.get("condition").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                    item["condition"] = json!(cond);
                }
                grouped.entry(fpath).or_default().push(item);
            }
        }
        if let Some(raw_f) = args.get("file").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            let fpath = check_confined(canon_wt, raw_f)?;
            let entry = grouped.entry(fpath).or_default();
            if let Some(lines) = args.get("lines").and_then(Value::as_array) {
                for l in lines.iter().filter_map(Value::as_i64).filter(|&l| l > 0) {
                    entry.push(json!({"line": l}));
                }
            }
        }
        let mut verified = Vec::new();
        for (fpath, bps) in grouped {
            let body = self.request(
                "setBreakpoints",
                json!({
                    "source": {"path": fpath.display().to_string()},
                    "breakpoints": bps,
                }),
                Duration::from_secs(4),
            )?;
            let rel = fpath
                .strip_prefix(canon_wt)
                .ok()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| fpath.display().to_string());
            if let Some(res_bps) = body.get("breakpoints").and_then(Value::as_array) {
                for b in res_bps {
                    verified.push(json!({
                        "file": rel,
                        "line": b.get("line").and_then(Value::as_i64),
                        "verified": b.get("verified").and_then(Value::as_bool).unwrap_or(true),
                    }));
                }
            }
        }
        Ok(verified)
    }

    fn initialize_and_launch(
        &mut self,
        canon_wt: &Path,
        cwd: &Path,
        cli_args: &[String],
        stop_on_entry: bool,
        args: &Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let _ = self.request(
            "initialize",
            json!({
                "clientID": "twig",
                "adapterID": self.adapter,
                "pathFormat": "path",
                "linesStartAt1": true,
                "columnsStartAt1": true,
            }),
            Duration::from_secs(6),
        )?;
        let dlv_mode = if self.program.extension().and_then(|s| s.to_str()) == Some("go") {
            "debug"
        } else {
            "exec"
        };
        let launch_seq = self.send_request_async(
            "launch",
            json!({
                "program": self.program.display().to_string(),
                "args": cli_args,
                "cwd": cwd.display().to_string(),
                "stopOnEntry": stop_on_entry,
                "console": "internalConsole",
                "mode": dlv_mode,
            }),
        )?;
        self.wait_initialized(Duration::from_secs(3));
        let verified_bps = self.apply_breakpoints(canon_wt, args)?;
        let _ = self.request("configurationDone", json!({}), Duration::from_secs(3));
        self.wait_response(launch_seq, Duration::from_secs(6))?;
        let mut snap = self.wait_stop_or_exit(timeout)?;
        if let Some(obj) = snap.as_object_mut() {
            obj.insert("breakpoints".into(), json!(verified_bps));
        }
        Ok(snap)
    }
}

fn drain_output(inner: &mut DapInner) -> String {
    std::mem::take(&mut inner.output_buf)
}

fn reap_stale(map: &mut HashMap<String, DapSession>) {
    let now = Instant::now();
    map.retain(|_, s| now.duration_since(s.last_used) < IDLE_TTL);
}

fn resolve_session_id(
    map: &HashMap<String, DapSession>,
    canon_wt: &Path,
    explicit: Option<&str>,
) -> Result<String, String> {
    if let Some(id) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let s = map.get(id).ok_or_else(|| format!("unknown DAP session `{id}`"))?;
        if s.worktree != canon_wt {
            return Err(format!("DAP session `{id}` belongs to a different worktree"));
        }
        return Ok(id.to_owned());
    }
    map.values()
        .filter(|s| s.worktree == canon_wt)
        .max_by_key(|s| s.last_used)
        .map(|s| s.id.clone())
        .ok_or_else(|| "no active DAP session in this worktree (run action=\"launch\" first)".into())
}

pub(super) fn invoke_tool(args: &Value, worktree: &Path) -> (String, i32) {
    match invoke_inner(args, worktree) {
        Ok(val) => (
            serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string()),
            0,
        ),
        Err(e) => (format!("dap error: {e}"), 1),
    }
}

fn invoke_inner(args: &Value, worktree: &Path) -> Result<Value, String> {
    let canon_wt = worktree.canonicalize().unwrap_or_else(|_| worktree.to_path_buf());
    let action = args.get("action").and_then(Value::as_str).unwrap_or("status");
    let timeout = Duration::from_secs(
        args.get("timeout_secs")
            .and_then(Value::as_u64)
            .unwrap_or(15)
            .clamp(1, 60),
    );

    if action == "status" {
        let mut map = sessions().lock().map_err(|_| "DAP lock poisoned")?;
        reap_stale(&mut map);
        let list: Vec<Value> = map
            .values()
            .filter(|s| s.worktree == canon_wt)
            .map(|s| {
                json!({
                    "session_id": s.id,
                    "adapter": s.adapter,
                    "program": s.program.strip_prefix(&canon_wt).unwrap_or(&s.program).display().to_string(),
                    "thread_id": s.active_thread_id,
                    "idle_secs": s.last_used.elapsed().as_secs(),
                })
            })
            .collect();
        return Ok(json!({"sessions": list}));
    }

    if action == "launch" {
        let raw_prog = args
            .get("program")
            .and_then(Value::as_str)
            .ok_or("`program` is required for action=\"launch\"")?;
        let program = check_confined(&canon_wt, raw_prog)?;
        if !program.is_file() {
            return Err(format!("program `{}` does not exist (compile it first)", program.display()));
        }
        let cwd = match args.get("cwd").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            Some(c) => check_confined(&canon_wt, c)?,
            None => canon_wt.clone(),
        };
        let cli_args: Vec<String> = args
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();
        let stop_on_entry = args.get("stop_on_entry").and_then(Value::as_bool).unwrap_or(false);
        let req_adapter = args.get("adapter").and_then(Value::as_str).unwrap_or("auto");
        let (adapter_name, bin, adapter_args) = resolve_adapter(req_adapter, &program)?;

        let mut map = sessions().lock().map_err(|_| "DAP lock poisoned")?;
        reap_stale(&mut map);
        if map.len() >= MAX_DAP_SESSIONS {
            return Err(format!(
                "maximum concurrent DAP sessions ({MAX_DAP_SESSIONS}) reached; call action=\"stop\" first"
            ));
        }
        let mut child = Command::new(&bin)
            .args(&adapter_args)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn `{adapter_name}`: {e}"))?;
        let stdin = child.stdin.take().ok_or("missing DAP stdin")?;
        let stdout = child.stdout.take().ok_or("missing DAP stdout")?;
        let id = format!("dap-{}", SESSION_SEQ.fetch_add(1, Ordering::Relaxed));
        let mut sess = DapSession::from_transport(
            id.clone(),
            canon_wt.clone(),
            adapter_name,
            program,
            Some(child),
            stdin,
            stdout,
        );
        let snap = sess.initialize_and_launch(&canon_wt, &cwd, &cli_args, stop_on_entry, args, timeout)?;
        if snap.get("status").and_then(Value::as_str) != Some("exited") {
            map.insert(id, sess);
        }
        return Ok(snap);
    }

    let mut map = sessions().lock().map_err(|_| "DAP lock poisoned")?;
    reap_stale(&mut map);
    let sid = resolve_session_id(&map, &canon_wt, args.get("session_id").and_then(Value::as_str))?;

    if action == "stop" {
        if let Some(mut sess) = map.remove(&sid) {
            let _ = sess.request(
                "disconnect",
                json!({"terminateDebuggee": true}),
                Duration::from_secs(2),
            );
        }
        return Ok(json!({"stopped": true, "session_id": sid}));
    }

    let sess = map.get_mut(&sid).ok_or("DAP session disappeared")?;
    sess.last_used = Instant::now();

    let result = match action {
        "continue" | "next" | "step_in" | "step_out" => {
            let cmd = match action {
                "continue" => "continue",
                "next" => "next",
                "step_in" => "stepIn",
                _ => "stepOut",
            };
            sess.clear_stop_flag();
            sess.request(cmd, json!({"threadId": sess.active_thread_id}), Duration::from_secs(4))?;
            sess.wait_stop_or_exit(timeout)
        }
        "stack" => {
            let frames = sess.fetch_frames(20);
            Ok(json!({"session_id": sid, "thread_id": sess.active_thread_id, "stack": frames}))
        }
        "variables" => {
            let vref = args
                .get("variables_reference")
                .or_else(|| args.get("ref_id"))
                .and_then(Value::as_i64);
            let vars = if let Some(r) = vref.filter(|&r| r > 0) {
                sess.fetch_variables_by_ref(r)
            } else if let Some(fid) = args.get("frame_id").and_then(Value::as_i64).or(sess.top_frame_id) {
                sess.fetch_frame_locals(fid)
            } else {
                Vec::new()
            };
            Ok(json!({"session_id": sid, "variables": vars}))
        }
        "evaluate" => {
            let expr = args
                .get("expression")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or("`expression` is required for action=\"evaluate\"")?;
            let fid = args.get("frame_id").and_then(Value::as_i64).or(sess.top_frame_id);
            let mut req_args = json!({"expression": expr, "context": "repl"});
            if let Some(f) = fid {
                req_args["frameId"] = json!(f);
            }
            let body = sess.request("evaluate", req_args, Duration::from_secs(5))?;
            Ok(json!({
                "session_id": sid,
                "expression": expr,
                "result": body.get("result").and_then(Value::as_str).unwrap_or(""),
                "type": body.get("type").and_then(Value::as_str).unwrap_or(""),
                "variables_reference": body.get("variablesReference").and_then(Value::as_i64).unwrap_or(0),
            }))
        }
        "breakpoints" => {
            let bps = sess.apply_breakpoints(&canon_wt, args)?;
            Ok(json!({"session_id": sid, "breakpoints": bps}))
        }
        other => Err(format!("unknown dap action `{other}`")),
    };

    if result
        .as_ref()
        .ok()
        .and_then(|v| v.get("status"))
        .and_then(Value::as_str)
        == Some("exited")
    {
        map.remove(&sid);
    }
    result
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixStream;

    fn write_frame(w: &mut UnixStream, body: &Value) {
        let raw = serde_json::to_vec(body).unwrap();
        write!(w, "Content-Length: {}\r\n\r\n", raw.len()).unwrap();
        w.write_all(&raw).unwrap();
        w.flush().unwrap();
    }

    #[test]
    fn dap_full_lifecycle_framing_and_worktree_confinement() {
        let tmp = std::env::temp_dir().join(format!("twig-dap-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();
        std::fs::write(tmp.join("src/main.rs"), "fn main() {\n    let x = 41;\n}\n").unwrap();
        std::fs::write(tmp.join("app_bin"), b"\x7fELFmock").unwrap();
        let canon = tmp.canonicalize().unwrap();

        // Confinement & sensitive-file guardrails.
        assert!(args_escape_or_touch_sensitive(&canon, &json!({"program": "../outside"})));
        assert!(args_escape_or_touch_sensitive(&canon, &json!({"program": ".env"})));
        assert!(args_escape_or_touch_sensitive(&canon, &json!({"program": ".twig/project.json"})));
        assert!(!args_escape_or_touch_sensitive(
            &canon,
            &json!({"program": "app_bin", "breakpoints": [{"file": "src/main.rs", "line": 2}]})
        ));

        let (client_sock, mut srv_sock) = UnixStream::pair().unwrap();
        let client_read = client_sock.try_clone().unwrap();

        let srv_src = canon.join("src/main.rs").display().to_string();
        let srv = std::thread::spawn(move || {
            let mut reader = BufReader::new(srv_sock.try_clone().unwrap());
            let mut launch_seq = 0u64;
            while let Ok(req) = read_dap_frame(&mut reader) {
                let seq = req["seq"].as_u64().unwrap();
                let cmd = req["command"].as_str().unwrap();
                match cmd {
                    "initialize" => {
                        write_frame(&mut srv_sock, &json!({"seq": 1, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {}}));
                    }
                    "launch" => {
                        // Simulate debugpy-style ordering: emit `initialized` after `launch`, reply to `launch` after `configurationDone`.
                        launch_seq = seq;
                        write_frame(&mut srv_sock, &json!({"seq": 2, "type": "event", "event": "initialized"}));
                    }
                    "setBreakpoints" => {
                        let line = req["arguments"]["breakpoints"][0]["line"].as_i64().unwrap_or(1);
                        write_frame(&mut srv_sock, &json!({"seq": 3, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {"breakpoints": [{"verified": true, "line": line}]}}));
                    }
                    "configurationDone" => {
                        write_frame(&mut srv_sock, &json!({"seq": 4, "type": "response", "request_seq": seq, "success": true, "command": cmd}));
                        write_frame(&mut srv_sock, &json!({"seq": 5, "type": "response", "request_seq": launch_seq, "success": true, "command": "launch"}));
                        write_frame(&mut srv_sock, &json!({"seq": 6, "type": "event", "event": "output", "body": {"category": "stdout", "output": "booting\n"}}));
                        write_frame(&mut srv_sock, &json!({"seq": 7, "type": "event", "event": "stopped", "body": {"reason": "breakpoint", "threadId": 7}}));
                    }
                    "stackTrace" => {
                        write_frame(&mut srv_sock, &json!({"seq": 8, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {"stackFrames": [{"id": 101, "name": "main", "source": {"path": srv_src}, "line": 2}]}}));
                    }
                    "scopes" => {
                        write_frame(&mut srv_sock, &json!({"seq": 9, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {"scopes": [{"name": "Locals", "variablesReference": 501, "expensive": false}]}}));
                    }
                    "variables" => {
                        write_frame(&mut srv_sock, &json!({"seq": 10, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {"variables": [{"name": "x", "value": "41", "type": "i32", "variablesReference": 0}]}}));
                    }
                    "evaluate" => {
                        write_frame(&mut srv_sock, &json!({"seq": 11, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {"result": "42", "type": "i32", "variablesReference": 0}}));
                    }
                    "continue" => {
                        write_frame(&mut srv_sock, &json!({"seq": 12, "type": "response", "request_seq": seq, "success": true, "command": cmd, "body": {}}));
                        write_frame(&mut srv_sock, &json!({"seq": 13, "type": "event", "event": "exited", "body": {"exitCode": 0}}));
                        write_frame(&mut srv_sock, &json!({"seq": 14, "type": "event", "event": "terminated"}));
                        break;
                    }
                    _ => {}
                }
            }
        });

        let mut sess = DapSession::from_transport(
            "dap-test".into(),
            canon.clone(),
            "mock".into(),
            canon.join("app_bin"),
            None,
            client_sock,
            client_read,
        );
        let snap = sess
            .initialize_and_launch(
                &canon,
                &canon,
                &[],
                false,
                &json!({"breakpoints": [{"file": "src/main.rs", "line": 2}]}),
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(snap["status"], "stopped");
        assert_eq!(snap["reason"], "breakpoint");
        assert_eq!(snap["location"]["file"], "src/main.rs");
        assert_eq!(snap["location"]["line"], 2);
        assert_eq!(snap["locals"][0]["name"], "x");
        assert_eq!(snap["locals"][0]["value"], "41");
        assert_eq!(snap["output"], "booting\n");

        sessions().lock().unwrap().insert("dap-test".into(), sess);
        let (eval_txt, eval_code) = invoke_tool(&json!({"action": "evaluate", "expression": "x + 1"}), &canon);
        assert_eq!(eval_code, 0);
        assert!(eval_txt.contains("\"42\""), "{eval_txt}");

        let (cont_txt, cont_code) = invoke_tool(&json!({"action": "continue"}), &canon);
        assert_eq!(cont_code, 0);
        assert!(cont_txt.contains("\"exited\""), "{cont_txt}");

        srv.join().unwrap();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
