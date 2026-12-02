//! Interactive `libc::openpty` streaming pseudo-terminal (`Web PTY`) for `twig web`.
//!
//! Spawns a real controlling TTY (`setsid` + `TIOCSCTTY`), streams output chunks to
//! connected SSE clients with zero `EventRing` churn while keeping a 64 KB per-PTY
//! scrollback buffer so browser reloads reconnect seamlessly to running shells/TUIs.

use std::collections::HashMap;
use std::fs::File;
#[cfg(unix)]
use std::io::Read;
use std::io::Write;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
#[cfg(unix)]
use std::sync::mpsc::TrySendError;
use std::sync::{Arc, Mutex};
#[cfg(unix)]
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::WebState;

const MAX_RUNNING_PTYS: usize = 6;
const MAX_STORED_PTYS: usize = 12;
#[cfg(unix)]
const MAX_PTY_SCROLLBACK: usize = 64 * 1024;
const MAX_PTY_INPUT_BYTES: usize = 16 * 1024;

static PTY_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) struct PtyEntry {
    pub id: String,
    pub cwd: PathBuf,
    pub shell: String,
    pub pid: u32,
    pub cols: AtomicU16,
    pub rows: AtomicU16,
    pub running: AtomicBool,
    pub created_seq: u64,
    writer: Mutex<Option<File>>,
    buffer: Mutex<String>,
    exit_code: Mutex<Option<i32>>,
}

impl PtyEntry {
    fn summary_json(&self, include_buffer: bool) -> Value {
        let mut v = json!({
            "id": self.id,
            "cwd": self.cwd.display().to_string(),
            "shell": self.shell,
            "pid": self.pid,
            "cols": self.cols.load(Ordering::Relaxed),
            "rows": self.rows.load(Ordering::Relaxed),
            "running": self.running.load(Ordering::Relaxed),
            "exit_code": self.exit_code.lock().ok().and_then(|g| *g),
        });
        if include_buffer {
            let buf = self.buffer.lock().map(|b| b.clone()).unwrap_or_default();
            v["buffer"] = json!(buf);
        }
        v
    }
}

#[derive(Default)]
pub(super) struct PtyHub {
    sessions: Mutex<HashMap<String, Arc<PtyEntry>>>,
}

/// Push an unnumbered SSE frame directly to connected browser tabs so high-throughput
/// terminal output streams with 0ms echo latency without evicting session events from `EventRing`.
#[cfg(unix)]
fn broadcast_pty_sse(state: &WebState, ev: &Value) {
    let Ok(mut clients) = state.sse_clients.lock() else {
        return;
    };
    if clients.is_empty() {
        return;
    }
    let frame = format!("data: {ev}\n\n");
    clients.retain(|(_, tx)| match tx.try_send(frame.clone()) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
    });
}

#[cfg(unix)]
fn append_scrollback(buf: &mut String, chunk: &str) {
    buf.push_str(chunk);
    if buf.len() > MAX_PTY_SCROLLBACK {
        let target = buf.len() - (MAX_PTY_SCROLLBACK * 3 / 4);
        let boundary = buf
            .char_indices()
            .map(|(i, _)| i)
            .find(|&i| i >= target)
            .unwrap_or(0);
        buf.drain(..boundary);
    }
}

#[cfg(unix)]
fn default_shell() -> String {
    if let Ok(sh) = std::env::var("SHELL") {
        let t = sh.trim();
        if !t.is_empty() && Path::new(t).is_file() {
            return t.to_owned();
        }
    }
    for cand in ["/bin/bash", "/usr/bin/bash", "/bin/zsh", "/bin/sh"] {
        if Path::new(cand).is_file() {
            return cand.to_owned();
        }
    }
    "/bin/sh".into()
}

#[cfg(unix)]
fn spawn_unix_pty(
    id: String,
    seq: u64,
    cwd: PathBuf,
    cols: u16,
    rows: u16,
    command_override: Option<&str>,
    state: Option<Arc<WebState>>,
) -> Result<Arc<PtyEntry>, String> {
    use std::os::fd::{FromRawFd, OwnedFd};
    use std::os::unix::process::CommandExt;

    #[cfg(target_vendor = "apple")]
    let mut ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    #[cfg(not(target_vendor = "apple"))]
    let ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    #[cfg(target_vendor = "apple")]
    let ws_ptr: *mut libc::winsize = &mut ws;
    #[cfg(not(target_vendor = "apple"))]
    let ws_ptr: *const libc::winsize = &ws;
    let mut master_raw: libc::c_int = -1;
    let mut slave_raw: libc::c_int = -1;
    let rc = unsafe {
        libc::openpty(
            &mut master_raw,
            &mut slave_raw,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            ws_ptr,
        )
    };
    if rc != 0 || master_raw < 0 || slave_raw < 0 {
        return Err(format!("openpty failed: {}", std::io::Error::last_os_error()));
    }
    let master_owned = unsafe { OwnedFd::from_raw_fd(master_raw) };
    let slave_owned = unsafe { OwnedFd::from_raw_fd(slave_raw) };
    let reader_fd = master_owned
        .try_clone()
        .map_err(|e| format!("clone master pty fd: {e}"))?;
    let slave_in = slave_owned
        .try_clone()
        .map_err(|e| format!("clone slave stdin: {e}"))?;
    let slave_out = slave_owned
        .try_clone()
        .map_err(|e| format!("clone slave stdout: {e}"))?;

    let shell = default_shell();
    let mut cmd = Command::new(&shell);
    if let Some(c) = command_override.map(str::trim).filter(|s| !s.is_empty()) {
        cmd.arg("-c").arg(c);
    } else {
        cmd.arg("-i");
    }
    cmd.current_dir(&cwd)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .stdin(Stdio::from(slave_in))
        .stdout(Stdio::from(slave_out))
        .stderr(Stdio::from(slave_owned));

    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            let _ = libc::ioctl(0, libc::TIOCSCTTY as _, 0 as libc::c_int);
            Ok(())
        });
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("spawn PTY shell `{shell}` failed: {e}"))?;
    drop(cmd);

    let pid = child.id();
    let writer_file = File::from(master_owned);
    let mut reader_file = File::from(reader_fd);

    let entry = Arc::new(PtyEntry {
        id: id.clone(),
        cwd,
        shell,
        pid,
        cols: AtomicU16::new(cols),
        rows: AtomicU16::new(rows),
        running: AtomicBool::new(true),
        created_seq: seq,
        writer: Mutex::new(Some(writer_file)),
        buffer: Mutex::new(String::new()),
        exit_code: Mutex::new(None),
    });

    let entry_bg = entry.clone();
    std::thread::spawn(move || {
        let mut raw = [0u8; 4096];
        let mut carry: Vec<u8> = Vec::with_capacity(8);
        let mut pending = String::new();
        let mut last_emit = Instant::now()
            .checked_sub(Duration::from_millis(50))
            .unwrap_or_else(Instant::now);

        let flush_pending = |pending: &mut String, entry_bg: &PtyEntry, state: &Option<Arc<WebState>>| {
            if pending.is_empty() {
                return;
            }
            let chunk = std::mem::take(pending);
            if let Ok(mut b) = entry_bg.buffer.lock() {
                append_scrollback(&mut b, &chunk);
            }
            if let Some(ref st) = state {
                broadcast_pty_sse(
                    st,
                    &json!({"ev": "pty.output", "pty_id": entry_bg.id, "data": chunk}),
                );
            }
        };

        loop {
            match reader_file.read(&mut raw) {
                Ok(0) => break,
                Ok(n) => {
                    carry.extend_from_slice(&raw[..n]);
                    let valid_len = match std::str::from_utf8(&carry) {
                        Ok(_) => carry.len(),
                        Err(e) if e.error_len().is_none() => e.valid_up_to(),
                        Err(_) => carry.len(),
                    };
                    if valid_len > 0 {
                        let text = String::from_utf8_lossy(&carry[..valid_len]).into_owned();
                        carry.drain(..valid_len);
                        pending.push_str(&text);
                    }
                    let now = Instant::now();
                    if now.duration_since(last_emit) >= Duration::from_millis(12)
                        || pending.len() >= 8192
                    {
                        flush_pending(&mut pending, &entry_bg, &state);
                        last_emit = now;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
        if !carry.is_empty() {
            pending.push_str(&String::from_utf8_lossy(&carry));
        }
        flush_pending(&mut pending, &entry_bg, &state);

        let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        if let Ok(mut ec) = entry_bg.exit_code.lock() {
            *ec = Some(code);
        }
        if let Ok(mut w) = entry_bg.writer.lock() {
            *w = None;
        }
        entry_bg.running.store(false, Ordering::Relaxed);
        if let Some(ref st) = state {
            broadcast_pty_sse(
                st,
                &json!({"ev": "pty.exited", "pty_id": entry_bg.id, "exit_code": code}),
            );
        }
    });

    Ok(entry)
}

#[cfg(not(unix))]
fn spawn_unix_pty(
    _id: String,
    _seq: u64,
    _cwd: PathBuf,
    _cols: u16,
    _rows: u16,
    _command_override: Option<&str>,
    _state: Option<Arc<WebState>>,
) -> Result<Arc<PtyEntry>, String> {
    Err("interactive openpty is only supported on Unix platforms".into())
}

#[cfg(unix)]
fn resize_pty_fd(file: &File, cols: u16, rows: u16) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    let ws = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
    if rc != 0 {
        return Err(format!("TIOCSWINSZ failed: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

#[cfg(not(unix))]
fn resize_pty_fd(_file: &File, _cols: u16, _rows: u16) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn signal_pty_group(pid: u32) {
    if pid > 1 {
        unsafe {
            let _ = libc::kill(-(pid as libc::pid_t), libc::SIGHUP);
            let _ = libc::kill(-(pid as libc::pid_t), libc::SIGTERM);
        }
    }
}

#[cfg(not(unix))]
fn signal_pty_group(_pid: u32) {}

impl PtyHub {
    fn prune_finished(map: &mut HashMap<String, Arc<PtyEntry>>) {
        if map.len() <= MAX_STORED_PTYS {
            return;
        }
        let mut exited: Vec<(u64, String)> = map
            .iter()
            .filter(|(_, e)| !e.running.load(Ordering::Relaxed))
            .map(|(k, e)| (e.created_seq, k.clone()))
            .collect();
        exited.sort_by_key(|(seq, _)| *seq);
        for (_, k) in exited {
            if map.len() <= MAX_STORED_PTYS {
                break;
            }
            map.remove(&k);
        }
    }

    pub(super) fn list_json(&self, id_filter: Option<&str>) -> Value {
        let Ok(map) = self.sessions.lock() else {
            return json!({"sessions": []});
        };
        if let Some(id) = id_filter.filter(|s| !s.is_empty()) {
            return match map.get(id) {
                Some(e) => e.summary_json(true),
                None => json!({"error": format!("PTY `{id}` not found")}),
            };
        }
        let mut list: Vec<(u64, Value)> = map
            .values()
            .map(|e| (e.created_seq, e.summary_json(false)))
            .collect();
        list.sort_by_key(|(seq, _)| *seq);
        json!({"sessions": list.into_iter().map(|(_, v)| v).collect::<Vec<_>>()})
    }

    pub(super) fn open_session(
        &self,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
        command: Option<&str>,
        state: Option<Arc<WebState>>,
    ) -> Result<Arc<PtyEntry>, String> {
        let mut map = self.sessions.lock().map_err(|_| "PTY lock poisoned")?;
        Self::prune_finished(&mut map);
        let running_cnt = map
            .values()
            .filter(|e| e.running.load(Ordering::Relaxed))
            .count();
        if running_cnt >= MAX_RUNNING_PTYS {
            return Err(format!(
                "maximum concurrent PTY tabs ({MAX_RUNNING_PTYS}) reached; close an existing PTY first"
            ));
        }
        let seq = PTY_SEQ.fetch_add(1, Ordering::Relaxed);
        let id = format!("pty-{seq}");
        let entry = spawn_unix_pty(
            id.clone(),
            seq,
            cwd,
            cols.clamp(20, 400),
            rows.clamp(6, 200),
            command,
            state,
        )?;
        map.insert(id, entry.clone());
        Ok(entry)
    }

    pub(super) fn write_input(&self, id: &str, data: &str) -> Result<(), String> {
        if data.len() > MAX_PTY_INPUT_BYTES {
            return Err("PTY input exceeds 16 KB chunk limit".into());
        }
        let entry = self
            .sessions
            .lock()
            .map_err(|_| "PTY lock poisoned")?
            .get(id)
            .cloned()
            .ok_or_else(|| format!("PTY `{id}` not found"))?;
        let mut guard = entry.writer.lock().map_err(|_| "PTY writer lock poisoned")?;
        let file = guard.as_mut().ok_or("PTY has already exited")?;
        file.write_all(data.as_bytes())
            .and_then(|()| file.flush())
            .map_err(|e| format!("PTY write failed: {e}"))
    }

    pub(super) fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let cols = cols.clamp(20, 400);
        let rows = rows.clamp(6, 200);
        let entry = self
            .sessions
            .lock()
            .map_err(|_| "PTY lock poisoned")?
            .get(id)
            .cloned()
            .ok_or_else(|| format!("PTY `{id}` not found"))?;
        let guard = entry.writer.lock().map_err(|_| "PTY writer lock poisoned")?;
        if let Some(ref file) = *guard {
            resize_pty_fd(file, cols, rows)?;
            entry.cols.store(cols, Ordering::Relaxed);
            entry.rows.store(rows, Ordering::Relaxed);
        }
        Ok(())
    }

    pub(super) fn clear_scrollback(&self, id: &str) -> Result<(), String> {
        let entry = self
            .sessions
            .lock()
            .map_err(|_| "PTY lock poisoned")?
            .get(id)
            .cloned()
            .ok_or_else(|| format!("PTY `{id}` not found"))?;
        if let Ok(mut b) = entry.buffer.lock() {
            b.clear();
        }
        Ok(())
    }

    pub(super) fn close(&self, id: &str) -> Result<(), String> {
        let removed = self
            .sessions
            .lock()
            .map_err(|_| "PTY lock poisoned")?
            .remove(id);
        if let Some(entry) = removed {
            entry.running.store(false, Ordering::Relaxed);
            if let Ok(mut w) = entry.writer.lock() {
                *w = None;
            }
            signal_pty_group(entry.pid);
        }
        Ok(())
    }
}

pub(super) fn handle_get(query: &str, state: &WebState) -> Result<Value, String> {
    let id = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("id="))
        .map(super::url_decode_simple);
    let out = state.pty.list_json(id.as_deref());
    if let Some(err) = out.get("error").and_then(Value::as_str) {
        return Err(err.to_owned());
    }
    Ok(out)
}

pub(super) fn handle_post(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let action = req.get("action").and_then(Value::as_str).unwrap_or("open");
    match action {
        "open" => {
            let wt = super::hub::resolve_allowed_web_workspace(
                req.get("worktree").and_then(Value::as_str),
                &state.default_repo,
            )?;
            let cols = req.get("cols").and_then(Value::as_u64).unwrap_or(100) as u16;
            let rows = req.get("rows").and_then(Value::as_u64).unwrap_or(28) as u16;
            let cmd = req.get("command").and_then(Value::as_str);
            let entry = state
                .pty
                .open_session(wt, cols, rows, cmd, Some(state.clone()))?;
            Ok(entry.summary_json(true))
        }
        "input" => {
            let id = req.get("id").and_then(Value::as_str).ok_or("id required")?;
            let data = req.get("data").and_then(Value::as_str).unwrap_or("");
            state.pty.write_input(id, data)?;
            Ok(json!({"ok": true}))
        }
        "resize" => {
            let id = req.get("id").and_then(Value::as_str).ok_or("id required")?;
            let cols = req.get("cols").and_then(Value::as_u64).unwrap_or(100) as u16;
            let rows = req.get("rows").and_then(Value::as_u64).unwrap_or(28) as u16;
            state.pty.resize(id, cols, rows)?;
            Ok(json!({"ok": true, "cols": cols.clamp(20, 400), "rows": rows.clamp(6, 200)}))
        }
        "read" => {
            let id = req.get("id").and_then(Value::as_str).ok_or("id required")?;
            let out = state.pty.list_json(Some(id));
            if let Some(err) = out.get("error").and_then(Value::as_str) {
                return Err(err.to_owned());
            }
            Ok(out)
        }
        "list" => Ok(state.pty.list_json(None)),
        "clear" => {
            let id = req.get("id").and_then(Value::as_str).ok_or("id required")?;
            state.pty.clear_scrollback(id)?;
            Ok(json!({"ok": true}))
        }
        "close" => {
            let id = req.get("id").and_then(Value::as_str).ok_or("id required")?;
            state.pty.close(id)?;
            Ok(json!({"ok": true}))
        }
        other => Err(format!("unknown pty action `{other}`")),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn openpty_streams_interactive_io_resizes_and_reaps_cleanly() {
        let hub = PtyHub::default();
        let dir = std::env::temp_dir();
        let entry = hub.open_session(dir, 90, 24, None, None).unwrap();
        let id = entry.id.clone();

        hub.resize(&id, 132, 40).unwrap();
        assert_eq!(entry.cols.load(Ordering::Relaxed), 132);
        assert_eq!(entry.rows.load(Ordering::Relaxed), 40);

        hub.write_input(&id, "printf 'TWIG_PTY_%d\\n' $((19+23)); exit 0\r")
            .unwrap();

        let deadline = Instant::now() + Duration::from_secs(5);
        while entry.running.load(Ordering::Relaxed) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!entry.running.load(Ordering::Relaxed), "PTY should have exited");
        let snap = hub.list_json(Some(&id));
        assert_eq!(snap["exit_code"], 0);
        let buf = snap["buffer"].as_str().unwrap_or("");
        assert!(buf.contains("TWIG_PTY_42"), "unexpected scrollback: {buf:?}");
        hub.close(&id).unwrap();
    }
}
