//! Canonical local CLI runner bridge (`cli:codex`, `cli:claude`, `cli:agy`, `cli:gemini`).
//!
//! Single source of truth for parsing `cli:<engine>[:<submodel>]` specs, discovering
//! installed CLI binaries, constructing read-only vs full-auto `Command` invocations,
//! and executing bounded process-group-reaped CLI completions.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use super::types::{Reply, Usage};
use crate::control::Control;
use crate::exec::run_process_watched;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliEngine {
    Codex,
    Claude,
    Agy,
    Gemini,
}

impl CliEngine {
    const ALL: [Self; 4] = [Self::Codex, Self::Claude, Self::Agy, Self::Gemini];

    fn binary(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Claude => "claude",
            Self::Agy => "agy",
            Self::Gemini => "gemini",
        }
    }

    fn spec_id(self) -> &'static str {
        match self {
            Self::Codex => "cli:codex",
            Self::Claude => "cli:claude",
            Self::Agy => "cli:agy",
            Self::Gemini => "cli:gemini",
        }
    }
}

/// Probe installed local CLI runners (`codex`, `claude`, `agy`, `gemini`) for `/model`.
pub(crate) fn detected_runners() -> Vec<String> {
    let mut out = Vec::new();
    for engine in CliEngine::ALL {
        let found = Command::new(engine.binary())
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok();
        if found {
            out.push(engine.spec_id().to_owned());
        }
    }
    out
}

/// Curated fallback submodel presets for local CLI runners (newest first).
pub(crate) fn default_submodels_for(spec_id: &str) -> &'static [&'static str] {
    match spec_id {
        "cli:agy" => &[
            "gemini-4-neon",
            "gemini-4-carbon",
            "gemini-4-hydrogen",
            "gemini-4-argon",
            "gemini-pro-orchestrator-neon",
            "claude-opus-5-5",
            "claude-sonnet-4-6",
            "gemini-3.8-flash",
        ],
        "cli:codex" => &["gpt-5.3-codex", "gpt-5.2-codex", "o3", "o4-mini"],
        "cli:claude" => &["opus", "sonnet", "haiku"],
        "cli:gemini" => &["gemini-2.5-pro", "gemini-2.5-flash"],
        _ => &[],
    }
}

/// Parse model slugs from `agy models` stdout while ignoring headers/error prose.
fn parse_agy_models_output(raw: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("Error:")
            || trimmed.starts_with("Usage:")
            || trimmed.starts_with("Available")
            || trimmed.starts_with("Model")
            || trimmed.starts_with('-')
        {
            continue;
        }
        // Scan tokens for canonical model slug patterns (`gemini-*`, `claude-*`, `gpt-*`, `*orchestrator*`).
        for tok in trimmed.split(|c: char| c.is_whitespace() || matches!(c, '|' | ',' | '(' | ')' | '[' | ']' | '`')) {
            let clean = tok.trim_matches(|c: char| matches!(c, '*' | ':' | '"' | '\''));
            let low = clean.to_ascii_lowercase();
            let looks_model = (low.starts_with("gemini-")
                || low.starts_with("claude-")
                || low.starts_with("gpt-")
                || low.contains("orchestrator"))
                && clean.len() >= 6
                && clean.len() <= 64
                && clean
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if looks_model && !found.iter().any(|x| x == clean) {
                found.push(clean.to_owned());
            }
        }
    }
    found
}

fn probe_agy_models_live() -> Vec<String> {
    let Ok(mut child) = Command::new("agy")
        .arg("models")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let deadline = std::time::Instant::now() + Duration::from_millis(1200);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Vec::new();
                }
                let mut buf = String::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = std::io::Read::read_to_string(&mut out, &mut buf);
                }
                return parse_agy_models_output(&buf);
            }
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return Vec::new(),
        }
    }
}

/// Cached CLI submodel catalog (live `agy models` merged with curated defaults).
pub(crate) fn discovered_submodels() -> HashMap<String, Vec<String>> {
    static CACHE: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut map = HashMap::new();
            for engine in CliEngine::ALL {
                let id = engine.spec_id();
                let mut list: Vec<String> = Vec::new();
                if engine == CliEngine::Agy {
                    for live in probe_agy_models_live() {
                        if !list.contains(&live) {
                            list.push(live);
                        }
                    }
                }
                for &preset in default_submodels_for(id) {
                    if !list.iter().any(|x| x == preset) {
                        list.push(preset.to_owned());
                    }
                }
                map.insert(id.to_owned(), list);
            }
            map
        })
        .clone()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliSpec {
    engine: CliEngine,
    submodel: Option<String>,
}

pub(crate) fn is_cli_model(model: &str) -> bool {
    model.trim().starts_with("cli:")
}

/// Return the canonical CLI engine identifier (`"codex"`, `"claude"`, `"agy"`, `"gemini"`)
/// for a `cli:<engine>[:<submodel>]` spec, or `None` for non-CLI models.
pub(crate) fn cli_engine_name(model: &str) -> Option<&'static str> {
    if !is_cli_model(model) {
        return None;
    }
    CliSpec::parse(model).ok().map(|s| s.engine.binary())
}

/// Whether `engine` supports stateful native `--resume <thread_id>` continuation.
pub(crate) fn engine_supports_resume(engine: &str) -> bool {
    matches!(engine, "codex" | "claude")
}

/// Construct a `Command` for a `cli:<engine>[:<submodel>]` spec with consistent
/// read-only vs full-auto flags, working directory, submodel, and reasoning effort.
#[cfg(test)]
pub(crate) fn build_command(
    raw_spec: &str,
    prompt: &str,
    read_only: bool,
    workdir: Option<&Path>,
    effort: Option<&str>,
) -> Result<Command, String> {
    let spec = CliSpec::parse(raw_spec)?;
    Ok(spec.command(prompt, read_only, false, workdir, effort, None))
}

/// Construct a JSONL-streaming `Command` for a `cli:<engine>[:<submodel>]` spec,
/// optionally resuming an existing native CLI session/thread (`codex exec ... resume <id>`
/// or `claude --resume <id>`).
pub(crate) fn build_stream_command(
    raw_spec: &str,
    prompt: &str,
    read_only: bool,
    workdir: Option<&Path>,
    effort: Option<&str>,
    resume_id: Option<&str>,
) -> Result<Command, String> {
    let spec = CliSpec::parse(raw_spec)?;
    Ok(spec.command(prompt, read_only, true, workdir, effort, resume_id))
}

fn valid_resume_token(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| {
        !s.is_empty()
            && !s.starts_with('-')
            && s.len() <= 128
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    })
}

impl CliSpec {
    fn parse(raw: &str) -> Result<Self, String> {
        let rest = raw.trim().strip_prefix("cli:").unwrap_or(raw.trim());
        let (engine_raw, submodel) = match rest.split_once(':') {
            Some((e, m)) if !m.trim().is_empty() => (e.trim(), Some(m.trim().to_owned())),
            Some((e, _)) => (e.trim(), None),
            None => (rest.trim(), None),
        };
        let engine = match engine_raw {
            "codex" => CliEngine::Codex,
            "claude" => CliEngine::Claude,
            "agy" | "antigravity" => CliEngine::Agy,
            "gemini" => CliEngine::Gemini,
            other => {
                return Err(format!(
                    "unsupported CLI model {other:?}; expected cli:codex, cli:claude, cli:agy, or cli:gemini"
                ));
            }
        };
        Ok(Self { engine, submodel })
    }

    fn command(
        &self,
        prompt: &str,
        read_only: bool,
        stream_json: bool,
        workdir: Option<&Path>,
        effort: Option<&str>,
        resume_id: Option<&str>,
    ) -> Command {
        let mut cmd = Command::new(self.engine.binary());
        let resume_tok = valid_resume_token(resume_id);
        let norm_eff = effort.map(str::trim).filter(|e| {
            matches!(
                *e,
                "low" | "medium" | "high" | "xhigh" | "max" | "ultra"
            )
        });
        match self.engine {
            CliEngine::Codex => {
                cmd.arg("exec");
                if let Some(dir) = workdir {
                    cmd.arg("-C").arg(dir);
                }
                if read_only {
                    cmd.args(["--sandbox", "read-only"]);
                } else {
                    cmd.arg("--full-auto");
                }
                if let Some(ref m) = self.submodel {
                    cmd.args(["-m", m]);
                }
                if let Some(eff) = norm_eff {
                    let codex_eff = if matches!(eff, "max" | "ultra") {
                        "xhigh"
                    } else {
                        eff
                    };
                    cmd.args(["-c", &format!("model_reasoning_effort=\"{codex_eff}\"")]);
                }
                if let Some(tid) = resume_tok {
                    cmd.args(["resume", "--skip-git-repo-check"]);
                    if stream_json {
                        cmd.arg("--json");
                    }
                    cmd.arg(tid).arg(prompt);
                } else {
                    cmd.arg("--skip-git-repo-check");
                    if stream_json {
                        cmd.arg("--json");
                    }
                    cmd.arg(prompt);
                }
            }
            CliEngine::Claude => {
                if let Some(sid) = resume_tok {
                    cmd.args(["--resume", sid]);
                }
                cmd.args(["-p", prompt]);
                if stream_json {
                    cmd.args(["--output-format", "stream-json", "--verbose"]);
                }
                if read_only {
                    cmd.args(["--permission-mode", "plan"]);
                } else {
                    cmd.arg("--dangerously-skip-permissions");
                }
                if let Some(ref m) = self.submodel {
                    cmd.args(["--model", m]);
                }
                if let Some(eff) = norm_eff {
                    let claude_eff = if matches!(eff, "xhigh" | "max" | "ultra") {
                        "max"
                    } else {
                        eff
                    };
                    cmd.args(["--effort", claude_eff]);
                }
            }
            CliEngine::Agy => {
                cmd.args(["-p", prompt, "--disable-slash-commands"]);
                if read_only {
                    cmd.args(["--mode", "plan"]);
                } else {
                    cmd.arg("--dangerously-skip-permissions");
                }
                if let Some(ref m) = self.submodel {
                    cmd.args(["--model", m]);
                }
                if let Some(eff) = norm_eff {
                    let agy_eff = if eff == "ultra" { "max" } else { eff };
                    cmd.args(["--effort", agy_eff]);
                }
            }
            CliEngine::Gemini => {
                cmd.args(["-p", prompt]);
                if !read_only {
                    cmd.arg("--yolo");
                }
                if let Some(ref m) = self.submodel {
                    cmd.args(["-m", m]);
                }
            }
        }
        if let Some(dir) = workdir {
            cmd.current_dir(dir);
        }
        cmd
    }
}

fn extract_msg_text(msg: &Value) -> String {
    msg["content"]
        .as_str()
        .map(str::to_owned)
        .or_else(|| {
            msg["content"].as_array().map(|arr| {
                arr.iter()
                    .filter_map(|p| {
                        if p["type"].as_str() == Some("image_url") {
                            Some("[attached image]".to_owned())
                        } else {
                            p["text"].as_str().map(str::to_owned)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        })
        .unwrap_or_else(|| msg["content"].to_string())
}

fn format_cli_prompt(system: &str, messages: &[Value], read_only: bool) -> String {
    let mut sections = Vec::new();
    if read_only {
        sections.push(
            "[Mode: strict read-only — do NOT modify, create, or delete files.]".to_owned(),
        );
    }
    let sys_trimmed = system.trim();
    if !sys_trimmed.is_empty() && sys_trimmed.len() <= 4_000 {
        sections.push(format!("[System]\n{sys_trimmed}"));
    }
    let mut tail = Vec::new();
    let mut budget = 48_000usize;
    for msg in messages.iter().rev() {
        let role = msg["role"].as_str().unwrap_or("user");
        let content = extract_msg_text(msg);
        let trimmed = content.trim();
        if trimmed.is_empty() || trimmed == "null" {
            continue;
        }
        let clipped: String = trimmed.chars().take(16_000).collect();
        let entry = format!("[{role}]\n{clipped}");
        if entry.len() > budget && !tail.is_empty() {
            break;
        }
        budget = budget.saturating_sub(entry.len());
        tail.push(entry);
    }
    tail.reverse();
    sections.extend(tail);
    sections.join("\n\n")
}

/// Per-engine `ProviderThread` bookmark tracking which prefix of `AppThread` messages
/// has already been synchronized into a native CLI session (`codex` / `claude`).
#[derive(Debug, Clone)]
struct CliBookmark {
    pub thread_id: String,
    pub synced_len: usize,
    pub req_prefix_hash: String,
    pub reply_text_hash: String,
}

fn hash_str(s: &str) -> String {
    blake3::hash(s.as_bytes()).to_hex().to_string()
}

fn hash_messages_slice(messages: &[Value]) -> String {
    let mut h = blake3::Hasher::new();
    for m in messages {
        h.update(m["role"].as_str().unwrap_or("").as_bytes());
        h.update(&[0]);
        h.update(extract_msg_text(m).trim().as_bytes());
        h.update(&[0xff]);
    }
    h.finalize().to_hex().to_string()
}

fn session_bookmark_key(workdir: Option<&Path>, messages: &[Value], engine: &str) -> Option<String> {
    let first = messages
        .iter()
        .find(|m| m["role"].as_str() != Some("system"))?;
    let mut h = blake3::Hasher::new();
    if let Some(dir) = workdir {
        h.update(dir.to_string_lossy().as_bytes());
    }
    h.update(&[0]);
    h.update(first["role"].as_str().unwrap_or("").as_bytes());
    h.update(&[0]);
    h.update(extract_msg_text(first).trim().as_bytes());
    Some(format!("{}:{engine}", h.finalize().to_hex()))
}

fn cli_bookmarks() -> &'static Mutex<HashMap<String, CliBookmark>> {
    static MAP: OnceLock<Mutex<HashMap<String, CliBookmark>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Compute `(resume_thread_id, prompt)` for `spec`:
/// - Same CLI engine continuing -> `(Some(thread_id), <only new turn>)`
/// - Returning to a previously used CLI engine after intermediate turns on other models/CLIs ->
///   `(Some(thread_id), <only unsynced delta turns + current request>)`
/// - Fresh engine or invalidated history (rewind/edit/compact) -> `(None, <full prompt>)`
fn plan_cli_handoff(
    spec: CliEngine,
    system: &str,
    messages: &[Value],
    read_only: bool,
    bookmark: Option<&CliBookmark>,
) -> (Option<String>, String) {
    if matches!(spec, CliEngine::Codex | CliEngine::Claude) {
        if let Some(bm) = bookmark {
            let req_len = bm.synced_len.saturating_sub(1);
            if bm.synced_len >= 2
                && messages.len() > bm.synced_len
                && hash_messages_slice(&messages[..req_len]) == bm.req_prefix_hash
                && hash_str(extract_msg_text(&messages[req_len]).trim()) == bm.reply_text_hash
            {
                let delta = &messages[bm.synced_len..];
                let mut parts = Vec::new();
                if read_only {
                    parts.push(
                        "[Mode: strict read-only — do NOT modify, create, or delete files.]"
                            .to_owned(),
                    );
                }
                if delta.len() == 1 {
                    let txt = extract_msg_text(&delta[0]);
                    parts.push(txt.trim().to_owned());
                } else {
                    let prior = &delta[..delta.len() - 1];
                    let mut handoff = Vec::new();
                    for m in prior {
                        let role = m["role"].as_str().unwrap_or("user");
                        let txt: String = extract_msg_text(m).trim().chars().take(12_000).collect();
                        if !txt.is_empty() && txt != "null" {
                            handoff.push(format!("[{role}]\n{txt}"));
                        }
                    }
                    if !handoff.is_empty() {
                        parts.push(format!(
                            "[Context Handoff — turns completed by other agents since your last turn]\n{}",
                            handoff.join("\n\n")
                        ));
                    }
                    let last_txt = extract_msg_text(&delta[delta.len() - 1]);
                    parts.push(format!("[Current Request]\n{}", last_txt.trim()));
                }
                return (Some(bm.thread_id.clone()), parts.join("\n\n"));
            }
        }
    }
    (None, format_cli_prompt(system, messages, read_only))
}

/// Stateful JSONL stream parser for external CLI engines (`codex exec --json`,
/// `claude --output-format stream-json`), normalizing native tool executions,
/// file changes, MCP calls, reasoning, text deltas, token usage, and thread IDs
/// into canonical `twig` runtime events.
pub(crate) struct CliStreamState {
    engine: CliEngine,
    thread_id: Option<String>,
    text: String,
    reasoning: String,
    usage: Usage,
    started_ids: HashSet<String>,
    seq: u64,
}

impl CliStreamState {
    pub fn for_spec(raw_spec: &str) -> Result<Self, String> {
        let spec = CliSpec::parse(raw_spec)?;
        Ok(Self::new(spec.engine))
    }

    fn new(engine: CliEngine) -> Self {
        Self {
            engine,
            thread_id: None,
            text: String::new(),
            reasoning: String::new(),
            usage: Usage::default(),
            started_ids: HashSet::new(),
            seq: 0,
        }
    }

    pub fn finish_subagent(
        self,
        raw_stdout: &[u8],
        raw_stderr: &[u8],
        prev_thread: Option<String>,
    ) -> (String, Usage, Option<String>) {
        let parsed = self.text.trim().to_owned();
        let full_text = if !parsed.is_empty() {
            parsed
        } else {
            let out = String::from_utf8_lossy(raw_stdout).trim().to_owned();
            if out.is_empty() {
                String::from_utf8_lossy(raw_stderr).trim().to_owned()
            } else {
                out
            }
        };
        (full_text, self.usage, self.thread_id.or(prev_thread))
    }

    fn into_reply(self, exit_code: Option<i32>, raw_stderr: &[u8], cli_spec: &str) -> Result<Reply, String> {
        if exit_code != Some(0) {
            let stderr = String::from_utf8_lossy(raw_stderr);
            let detail = if !stderr.trim().is_empty() {
                stderr.trim()
            } else {
                self.text.trim()
            };
            let clipped: String = detail.chars().take(600).collect();
            return Err(format!("{cli_spec} failed (exit {exit_code:?}): {clipped}"));
        }
        Ok(Reply {
            text: self.text.trim().to_owned(),
            reasoning: self.reasoning.trim().to_owned(),
            calls: Vec::new(),
            usage: self.usage,
            extras: Default::default(),
            finish_reason: Some("stop".into()),
        })
    }

    fn next_id(&mut self, raw: Option<&str>, prefix: &str) -> String {
        if let Some(id) = raw.map(str::trim).filter(|s| !s.is_empty()) {
            return id.to_owned();
        }
        self.seq += 1;
        format!("{prefix}-{}", self.seq)
    }

    pub fn feed_line(&mut self, line: &str, emit: &mut Option<&mut dyn FnMut(Value)>) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
            if let Some(u) = v.get("usage") {
                let parsed = Usage::parse(u);
                if parsed.input_tokens.is_some() {
                    self.usage.input_tokens = parsed.input_tokens;
                }
                if parsed.output_tokens.is_some() {
                    self.usage.output_tokens = parsed.output_tokens;
                }
                if parsed.cached_input_tokens.is_some() {
                    self.usage.cached_input_tokens = parsed.cached_input_tokens;
                }
                if parsed.reasoning_tokens.is_some() {
                    self.usage.reasoning_tokens = parsed.reasoning_tokens;
                }
            }
            match self.engine {
                CliEngine::Codex => {
                    self.feed_codex_json(&v, emit);
                    return;
                }
                CliEngine::Claude => {
                    self.feed_claude_json(&v, emit);
                    return;
                }
                CliEngine::Agy | CliEngine::Gemini => {}
            }
        }

        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let clean = line.trim_end_matches(['\r', '\n']);
        self.text.push_str(clean);
        if let Some(ref mut sink) = emit {
            sink(json!({"ev": "model.delta", "text": format!("{clean}\n")}));
        }
    }

    fn feed_codex_json(&mut self, v: &Value, emit: &mut Option<&mut dyn FnMut(Value)>) {
        let kind = v["type"].as_str().unwrap_or("");
        match kind {
            "thread.started" => {
                if let Some(tid) = valid_resume_token(v["thread_id"].as_str()) {
                    self.thread_id = Some(tid.to_owned());
                }
            }
            "turn.started" => {
                if let Some(ref mut sink) = emit {
                    sink(json!({"ev": "turn.started"}));
                }
            }
            "item.started" => {
                let item = &v["item"];
                if item["type"] == "command_execution" {
                    let id = self.next_id(item["id"].as_str(), "codex-cmd");
                    let cmd = item["command"].as_str().unwrap_or("");
                    if self.started_ids.insert(id.clone()) {
                        if let Some(ref mut sink) = emit {
                            sink(json!({
                                "ev": "tool.started",
                                "id": id,
                                "tool": "bash",
                                "args": {"command": cmd}
                            }));
                        }
                    }
                }
            }
            "item.completed" => {
                let item = &v["item"];
                match item["type"].as_str() {
                    Some("agent_message") => {
                        if let Some(t) = item["text"].as_str().filter(|s| !s.is_empty()) {
                            if !self.text.is_empty() {
                                self.text.push('\n');
                            }
                            self.text.push_str(t);
                            if let Some(ref mut sink) = emit {
                                sink(json!({"ev": "model.delta", "text": format!("{t}\n")}));
                            }
                        }
                    }
                    Some("reasoning") => {
                        if let Some(t) = item["text"].as_str().filter(|s| !s.is_empty()) {
                            if !self.reasoning.is_empty() {
                                self.reasoning.push('\n');
                            }
                            self.reasoning.push_str(t);
                            if let Some(ref mut sink) = emit {
                                sink(json!({"ev": "model.reasoning", "text": format!("{t}\n")}));
                            }
                        }
                    }
                    Some("command_execution") => {
                        let id = self.next_id(item["id"].as_str(), "codex-cmd");
                        let cmd = item["command"].as_str().unwrap_or("");
                        let out = item["aggregated_output"].as_str().unwrap_or("");
                        let code = item["exit_code"].as_i64().map(|c| c as i32);
                        if let Some(ref mut sink) = emit {
                            if self.started_ids.insert(id.clone()) {
                                sink(json!({
                                    "ev": "tool.started",
                                    "id": id,
                                    "tool": "bash",
                                    "args": {"command": cmd}
                                }));
                            }
                            if !out.is_empty() {
                                sink(json!({"ev": "tool.output", "id": id, "text": out}));
                            }
                            sink(json!({
                                "ev": "tool.completed",
                                "id": id,
                                "bytes": out.len(),
                                "exit_code": code
                            }));
                        }
                    }
                    Some("file_change") => {
                        let id = self.next_id(item["id"].as_str(), "codex-patch");
                        let files: Vec<String> = item["changes"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|c| {
                                let p = c["path"].as_str()?;
                                let k = c["kind"].as_str().unwrap_or("update");
                                Some(format!("{k}:{p}"))
                            })
                            .collect();
                        let summary = files.join(", ");
                        if let Some(ref mut sink) = emit {
                            sink(json!({
                                "ev": "tool.started",
                                "id": id,
                                "tool": "apply_patch",
                                "args": {"path": summary}
                            }));
                            sink(json!({
                                "ev": "tool.completed",
                                "id": id,
                                "bytes": summary.len(),
                                "exit_code": 0
                            }));
                        }
                    }
                    Some("mcp_tool_call") => {
                        let id = self.next_id(item["id"].as_str(), "codex-mcp");
                        let server = item["server"].as_str().unwrap_or("");
                        let tool = item["tool"].as_str().unwrap_or("");
                        let args = item.get("arguments").cloned().unwrap_or_else(|| json!({}));
                        let ok = item["error"].is_null();
                        if let Some(ref mut sink) = emit {
                            sink(json!({
                                "ev": "tool.started",
                                "id": id,
                                "tool": "mcp",
                                "args": {"server": server, "tool": tool, "arguments": args}
                            }));
                            sink(json!({
                                "ev": "tool.completed",
                                "id": id,
                                "bytes": 0,
                                "exit_code": if ok { 0 } else { 1 }
                            }));
                        }
                    }
                    Some("web_search") => {
                        let id = self.next_id(item["id"].as_str(), "codex-web");
                        let q = item["query"].as_str().unwrap_or("");
                        if let Some(ref mut sink) = emit {
                            sink(json!({
                                "ev": "tool.started",
                                "id": id,
                                "tool": "web_search",
                                "args": {"query": q}
                            }));
                            sink(json!({"ev": "tool.completed", "id": id, "bytes": 0, "exit_code": 0}));
                        }
                    }
                    Some("todo_list") => {
                        let items: Vec<Value> = item["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|it| {
                                let text = it["text"].as_str()?.trim();
                                (!text.is_empty()).then(|| {
                                    json!({
                                        "content": text,
                                        "status": if it["completed"] == true { "completed" } else { "pending" }
                                    })
                                })
                            })
                            .collect();
                        if !items.is_empty() {
                            if let Some(ref mut sink) = emit {
                                sink(json!({"ev": "todo.updated", "items": items}));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn feed_claude_json(&mut self, v: &Value, emit: &mut Option<&mut dyn FnMut(Value)>) {
        if let Some(sid) = valid_resume_token(v["session_id"].as_str()) {
            self.thread_id = Some(sid.to_owned());
        }
        match v["type"].as_str() {
            Some("stream_event") => {
                let delta = &v["event"]["delta"];
                match delta["type"].as_str() {
                    Some("text_delta") => {
                        if let Some(t) = delta["text"].as_str().filter(|s| !s.is_empty()) {
                            self.text.push_str(t);
                            if let Some(ref mut sink) = emit {
                                sink(json!({"ev": "model.delta", "text": t}));
                            }
                        }
                    }
                    Some("thinking_delta") => {
                        if let Some(t) = delta["thinking"].as_str().filter(|s| !s.is_empty()) {
                            self.reasoning.push_str(t);
                            if let Some(ref mut sink) = emit {
                                sink(json!({"ev": "model.reasoning", "text": t}));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Some("assistant") => {
                let want_text = self.text.is_empty();
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("text") if want_text => {
                            if let Some(t) = block["text"].as_str().filter(|s| !s.is_empty()) {
                                self.text.push_str(t);
                                if let Some(ref mut sink) = emit {
                                    sink(json!({"ev": "model.delta", "text": t}));
                                }
                            }
                        }
                        Some("tool_use") => {
                            let id = self.next_id(block["id"].as_str(), "claude-tool");
                            let name = block["name"].as_str().unwrap_or("tool").to_ascii_lowercase();
                            let args = block.get("input").cloned().unwrap_or_else(|| json!({}));
                            if self.started_ids.insert(id.clone()) {
                                if let Some(ref mut sink) = emit {
                                    sink(json!({
                                        "ev": "tool.started",
                                        "id": id,
                                        "tool": name,
                                        "args": args
                                    }));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for block in v["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_result" {
                        let id = self.next_id(block["tool_use_id"].as_str(), "claude-tool");
                        let out = block["content"].as_str().unwrap_or("");
                        let err = block["is_error"].as_bool().unwrap_or(false);
                        if let Some(ref mut sink) = emit {
                            if !out.is_empty() {
                                sink(json!({"ev": "tool.output", "id": id, "text": out}));
                            }
                            sink(json!({
                                "ev": "tool.completed",
                                "id": id,
                                "bytes": out.len(),
                                "exit_code": if err { 1 } else { 0 }
                            }));
                        }
                    }
                }
            }
            Some("result") if self.text.is_empty() => {
                if let Some(r) = v["result"].as_str().filter(|s| !s.is_empty()) {
                    self.text.push_str(r);
                    if let Some(ref mut sink) = emit {
                        sink(json!({"ev": "model.delta", "text": r}));
                    }
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn complete(
    cli_spec: &str,
    system: &str,
    messages: &[Value],
    tools: Option<&Value>,
    workdir: Option<&Path>,
    effort: Option<&str>,
    timeout: Duration,
    control: Option<&Control>,
    mut emit: Option<&mut dyn FnMut(Value)>,
) -> Result<Reply, String> {
    let spec = CliSpec::parse(cli_spec)?;
    let read_only = tools.is_none()
        || system.contains("Plan mode")
        || system.contains("read-only")
        || messages.iter().any(|m| {
            m["role"] == "system"
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.contains("Plan mode is active") || s.contains("read-only"))
        });
    let bm_key = session_bookmark_key(workdir, messages, spec.engine.binary());
    let saved_bm = bm_key
        .as_ref()
        .and_then(|k| cli_bookmarks().lock().ok().and_then(|m| m.get(k).cloned()));
    let (resume_tid, prompt) =
        plan_cli_handoff(spec.engine, system, messages, read_only, saved_bm.as_ref());
    let want_json = emit.is_some() || matches!(spec.engine, CliEngine::Codex | CliEngine::Claude);
    let mut cmd = spec.command(
        &prompt,
        read_only,
        want_json,
        workdir,
        effort,
        resume_tid.as_deref(),
    );
    let mut state = CliStreamState::new(spec.engine);

    let mut capture = run_process_watched(
        &mut cmd,
        &[],
        timeout,
        2 * 1024 * 1024,
        control,
        &mut |line| {
            state.feed_line(line, &mut emit);
        },
    )
    .map_err(|e| {
        if e.kind() == ErrorKind::Interrupted {
            "cancelled".into()
        } else {
            format!("spawn {cli_spec}: {e}")
        }
    })?;

    // Self-healing fallback: if native `--resume <id>` failed (e.g. CLI GC'd local session state),
    // drop the stale bookmark and replay cleanly without `--resume`.
    if resume_tid.is_some() && !capture.timed_out && capture.exit_code != Some(0) {
        if let Some(ref k) = bm_key {
            if let Ok(mut map) = cli_bookmarks().lock() {
                map.remove(k);
            }
        }
        let full_prompt = format_cli_prompt(system, messages, read_only);
        let mut retry_cmd = spec.command(&full_prompt, read_only, want_json, workdir, effort, None);
        state = CliStreamState::new(spec.engine);
        capture = run_process_watched(
            &mut retry_cmd,
            &[],
            timeout,
            2 * 1024 * 1024,
            control,
            &mut |line| {
                state.feed_line(line, &mut emit);
            },
        )
        .map_err(|e| {
            if e.kind() == ErrorKind::Interrupted {
                "cancelled".into()
            } else {
                format!("spawn {cli_spec}: {e}")
            }
        })?;
    }

    if capture.timed_out {
        return Err(format!("{cli_spec} timed out after {}s", timeout.as_secs()));
    }
    let discovered_tid = state.thread_id.clone().or(resume_tid);
    let reply = state.into_reply(capture.exit_code, &capture.stderr, cli_spec)?;
    if let (Some(k), Some(tid)) = (bm_key, discovered_tid) {
        if matches!(spec.engine, CliEngine::Codex | CliEngine::Claude) && !messages.is_empty() {
            let bm = CliBookmark {
                thread_id: tid,
                synced_len: messages.len() + 1,
                req_prefix_hash: hash_messages_slice(messages),
                reply_text_hash: hash_str(reply.text.trim()),
            };
            if let Ok(mut map) = cli_bookmarks().lock() {
                if map.len() >= 256 && !map.contains_key(&k) {
                    map.clear();
                }
                map.insert(k, bm);
            }
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_spec_parses_engines_submodels_and_resume_flags() {
        let codex = CliSpec::parse("cli:codex:o3").unwrap();
        assert_eq!(codex.engine, CliEngine::Codex);
        assert_eq!(codex.submodel.as_deref(), Some("o3"));
        let cmd = build_command("cli:codex:o3", "review plan", true, Some(Path::new("/tmp")), None).unwrap();
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.contains(&"read-only".to_owned()));
        assert!(args.contains(&"o3".to_owned()));

        let resumed = build_stream_command(
            "cli:codex:o3",
            "follow up",
            true,
            Some(Path::new("/tmp")),
            Some("high"),
            Some("019a0000-1111-2222-3333-444444444444"),
        )
        .unwrap();
        let r_args: Vec<String> = resumed
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(r_args.contains(&"resume".to_owned()), "{r_args:?}");
        assert!(r_args.contains(&"--json".to_owned()), "{r_args:?}");
        assert!(
            r_args.contains(&"019a0000-1111-2222-3333-444444444444".to_owned()),
            "{r_args:?}"
        );

        let agy = CliSpec::parse("cli:antigravity:pro").unwrap();
        assert_eq!(agy.engine, CliEngine::Agy);
        let agy_cmd = build_command("cli:antigravity:pro", "fix bug", false, None, Some("high")).unwrap();
        let agy_args: Vec<String> = agy_cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(agy_args.contains(&"--dangerously-skip-permissions".to_owned()));
        assert!(agy_args.contains(&"--effort".to_owned()));
        assert!(agy_args.contains(&"high".to_owned()));
    }

    #[test]
    fn cli_stream_parser_extracts_codex_trajectory_thread_id_and_claude_deltas() {
        let mut codex_state = CliStreamState::new(CliEngine::Codex);
        let mut events = Vec::new();
        {
            let mut sink_fn = |ev: Value| events.push(ev);
            let mut opt_sink: Option<&mut dyn FnMut(Value)> = Some(&mut sink_fn);
            codex_state.feed_line(
                r#"{"type":"thread.started","thread_id":"019a-codex-thread-99"}"#,
                &mut opt_sink,
            );
            codex_state.feed_line(
                r#"{"type":"item.completed","item":{"type":"reasoning","text":"checking invariants"}}"#,
                &mut opt_sink,
            );
            codex_state.feed_line(
                r#"{"type":"item.completed","item":{"id":"cmd_1","type":"command_execution","command":"cargo test --lib","aggregated_output":"ok 12 passed","exit_code":0}}"#,
                &mut opt_sink,
            );
            codex_state.feed_line(
                r#"{"type":"item.completed","item":{"id":"fc_1","type":"file_change","changes":[{"path":"src/lib.rs","kind":"update"}]}}"#,
                &mut opt_sink,
            );
            codex_state.feed_line(
                r#"{"type":"item.completed","item":{"type":"agent_message","text":"fixed parser"}}"#,
                &mut opt_sink,
            );
            codex_state.feed_line(
                r#"{"type":"turn.completed","usage":{"input_tokens":1200,"cached_input_tokens":900,"output_tokens":85}}"#,
                &mut opt_sink,
            );
        }
        assert_eq!(codex_state.thread_id.as_deref(), Some("019a-codex-thread-99"));
        assert_eq!(codex_state.text, "fixed parser");
        assert_eq!(codex_state.usage.input_tokens, Some(1200));
        assert_eq!(codex_state.usage.cached_input_tokens, Some(900));
        assert_eq!(codex_state.usage.output_tokens, Some(85));
        assert!(events.iter().any(|e| e["ev"] == "tool.started" && e["tool"] == "bash"));
        assert!(events.iter().any(|e| e["ev"] == "tool.started" && e["tool"] == "apply_patch"));

        let mut claude_state = CliStreamState::new(CliEngine::Claude);
        let mut no_sink: Option<&mut dyn FnMut(Value)> = None;
        claude_state.feed_line(
            r#"{"type":"stream_event","session_id":"claude-sess-7","event":{"delta":{"type":"text_delta","text":"hello "}}}"#,
            &mut no_sink,
        );
        claude_state.feed_line(
            r#"{"type":"result","result":"hello world","usage":{"input_tokens":500,"cache_read_input_tokens":400,"output_tokens":40}}"#,
            &mut no_sink,
        );
        assert_eq!(claude_state.thread_id.as_deref(), Some("claude-sess-7"));
        assert_eq!(claude_state.text, "hello ");
        assert_eq!(claude_state.usage.input_tokens, Some(500));
        assert_eq!(claude_state.usage.cached_input_tokens, Some(400));
        assert_eq!(claude_state.usage.output_tokens, Some(40));
    }

    #[test]
    fn cli_provider_bookmark_resumes_same_engine_and_delta_syncs_across_engines_and_rewinds() {
        let m1 = vec![json!({"role": "user", "content": "Design the API schema"})];
        let claude_bm_t1 = CliBookmark {
            thread_id: "claude-uuid-1".into(),
            synced_len: 2,
            req_prefix_hash: hash_messages_slice(&m1),
            reply_text_hash: hash_str("Schema drafted: /v1/tasks"),
        };

        // Turn 2 on SAME engine (Claude): resumes claude-uuid-1 with ONLY the new user message
        let m2 = vec![
            json!({"role": "user", "content": "Design the API schema"}),
            json!({"role": "assistant", "content": "Schema drafted: /v1/tasks"}),
            json!({"role": "user", "content": "Add pagination cursor"}),
        ];
        let (tid2, p2) = plan_cli_handoff(
            CliEngine::Claude,
            "sys",
            &m2,
            false,
            Some(&claude_bm_t1),
        );
        assert_eq!(tid2.as_deref(), Some("claude-uuid-1"));
        assert_eq!(p2, "Add pagination cursor");
        assert!(!p2.contains("Design the API schema"));

        let claude_bm_t2 = CliBookmark {
            thread_id: "claude-uuid-1".into(),
            synced_len: 4,
            req_prefix_hash: hash_messages_slice(&m2),
            reply_text_hash: hash_str("Added next_cursor field"),
        };

        // Turn 3 switches to Codex (no Codex bookmark yet): must NOT leak claude-uuid-1, sends full context
        let m3 = vec![
            json!({"role": "user", "content": "Design the API schema"}),
            json!({"role": "assistant", "content": "Schema drafted: /v1/tasks"}),
            json!({"role": "user", "content": "Add pagination cursor"}),
            json!({"role": "assistant", "content": "Added next_cursor field"}),
            json!({"role": "user", "content": "Implement frontend table in Codex"}),
        ];
        let (tid3, p3) = plan_cli_handoff(CliEngine::Codex, "sys", &m3, false, None);
        assert!(tid3.is_none());
        assert!(p3.contains("Design the API schema"));
        assert!(p3.contains("Implement frontend table in Codex"));

        // Turn 4 switches BACK to Claude after Codex completed Turn 3:
        // resumes claude-uuid-1 and injects ONLY Turn 3 delta + Turn 4 request!
        let m4 = vec![
            json!({"role": "user", "content": "Design the API schema"}),
            json!({"role": "assistant", "content": "Schema drafted: /v1/tasks"}),
            json!({"role": "user", "content": "Add pagination cursor"}),
            json!({"role": "assistant", "content": "Added next_cursor field"}),
            json!({"role": "user", "content": "Implement frontend table in Codex"}),
            json!({"role": "assistant", "content": "Built TasksTable.tsx using next_cursor"}),
            json!({"role": "user", "content": "Wire backend handler to match TasksTable.tsx"}),
        ];
        let (tid4, p4) = plan_cli_handoff(
            CliEngine::Claude,
            "sys",
            &m4,
            false,
            Some(&claude_bm_t2),
        );
        assert_eq!(tid4.as_deref(), Some("claude-uuid-1"));
        assert!(p4.contains("[Context Handoff"));
        assert!(p4.contains("Built TasksTable.tsx using next_cursor"));
        assert!(p4.contains("Wire backend handler to match TasksTable.tsx"));
        assert!(!p4.contains("Design the API schema"), "already-synced turns must not be resent");

        // Inline edit / rewind of an earlier message invalidates prefix hash -> safe full replay
        let mut edited = m4;
        edited[0] = json!({"role": "user", "content": "EDITED EARLIER PROMPT"});
        let (tid_ed, p_ed) = plan_cli_handoff(
            CliEngine::Claude,
            "sys",
            &edited,
            false,
            Some(&claude_bm_t2),
        );
        assert!(tid_ed.is_none());
        assert!(p_ed.contains("EDITED EARLIER PROMPT"));
    }
}
