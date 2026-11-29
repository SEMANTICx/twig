//! Subagent child event summarization, structured trajectory extraction, and
//! external CLI `.jsonl` session ledger persistence.

use std::path::Path;

use serde_json::{json, Value};

fn compact_arg_snippet(raw: &str, max_chars: usize) -> String {
    let single = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = single.trim();
    let count = trimmed.chars().count();
    if count <= max_chars {
        trimmed.to_owned()
    } else {
        let mut s: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn compact_path_tail(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches("./");
    let parts: Vec<&str> = trimmed.split('/').filter(|p| !p.is_empty()).collect();
    let shown = if parts.len() > 2 {
        parts[parts.len() - 2..].join("/")
    } else {
        trimmed.to_owned()
    };
    compact_arg_snippet(&shown, 32)
}

/// Convert a child JSONL event into a tiny UI-only `(activity, turns)` tuple.
pub(super) fn summarize_child_progress_event(
    ev: &Value,
    current_turns: u32,
) -> Option<(String, u32)> {
    match ev["ev"].as_str()? {
        "turn.started" => {
            let next = ev["turns_used"]
                .as_u64()
                .map(|n| n as u32 + 1)
                .unwrap_or(current_turns.saturating_add(1));
            Some((format!("thinking (t{next})"), next))
        }
        "model.retry" => Some(("retrying model…".into(), current_turns.max(1))),
        "tool.started" => {
            let tool = ev["tool"].as_str().unwrap_or("tool");
            let args = &ev["args"];
            let label = match tool {
                "read" | "read_file" => {
                    let p = args["path"].as_str().unwrap_or("");
                    if p.is_empty() {
                        "Read".into()
                    } else {
                        format!("Read({})", compact_path_tail(p))
                    }
                }
                "edit" | "edit_file" => {
                    let p = args["path"].as_str().unwrap_or("");
                    if p.is_empty() {
                        "Edit".into()
                    } else {
                        format!("Edit({})", compact_path_tail(p))
                    }
                }
                "write" | "write_file" => {
                    let p = args["path"].as_str().unwrap_or("");
                    if p.is_empty() {
                        "Write".into()
                    } else {
                        format!("Write({})", compact_path_tail(p))
                    }
                }
                "outline" => {
                    let p = args["path"].as_str().unwrap_or("");
                    if p.is_empty() {
                        "Outline".into()
                    } else {
                        format!("Outline({})", compact_path_tail(p))
                    }
                }
                "apply_patch" => "Patch".into(),
                "grep" => {
                    let q = args["pattern"].as_str().unwrap_or("");
                    if q.is_empty() {
                        "Grep".into()
                    } else {
                        format!("Grep({})", compact_arg_snippet(q, 24))
                    }
                }
                "glob" => {
                    let q = args["pattern"].as_str().unwrap_or("");
                    if q.is_empty() {
                        "Glob".into()
                    } else {
                        format!("Glob({})", compact_arg_snippet(q, 24))
                    }
                }
                "list_dir" => {
                    let p = args["path"].as_str().unwrap_or(".");
                    format!("List({})", compact_path_tail(p))
                }
                "bash" => {
                    let c = args["command"].as_str().unwrap_or("");
                    if c.is_empty() {
                        "Bash".into()
                    } else {
                        format!("Bash({})", compact_arg_snippet(c, 28))
                    }
                }
                "skill" => {
                    let n = args["name"].as_str().unwrap_or("");
                    if n.is_empty() {
                        "Skill".into()
                    } else {
                        format!("Skill({n})")
                    }
                }
                "mcp" => {
                    let s = args["server"].as_str().unwrap_or("");
                    let t = args["tool"].as_str().unwrap_or("");
                    if !s.is_empty() && !t.is_empty() {
                        format!("MCP({s}/{t})")
                    } else {
                        "MCP".into()
                    }
                }
                "todo" => "Todo".into(),
                "task" => {
                    let a = args["action"].as_str().unwrap_or("");
                    if a.is_empty() {
                        "Task".into()
                    } else {
                        format!("Task({a})")
                    }
                }
                "web_search" => {
                    let q = args["query"].as_str().unwrap_or("");
                    format!("WebSearch({})", compact_arg_snippet(q, 24))
                }
                "web_fetch" => {
                    let u = args["url"].as_str().unwrap_or("");
                    format!("WebFetch({})", compact_arg_snippet(u, 24))
                }
                "ask" => {
                    let q = args["question"].as_str().unwrap_or("");
                    format!("Ask({})", compact_arg_snippet(q, 24))
                }
                other => other.to_owned(),
            };
            Some((label, current_turns.max(1)))
        }
        "subagent.ask" => {
            let q = ev["question"]["question"].as_str().unwrap_or("");
            Some((
                format!("Ask({})", compact_arg_snippet(q, 24)),
                current_turns.max(1),
            ))
        }
        _ => None,
    }
}

pub(super) fn load_cli_thread_id(record_path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(record_path).ok()?;
    raw.lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v["kind"] == "cli.session")
        .and_then(|v| v["thread_id"].as_str().map(str::to_owned))
        .filter(|s| !s.trim().is_empty())
}

fn extract_cli_ask_parent(text: &str) -> Option<Value> {
    let obj = super::extract_json_object(text)?;
    let ask = obj.get("ask_parent")?.as_object()?;
    let q = ask.get("question")?.as_str()?.trim();
    if q.is_empty() {
        return None;
    }
    let mut out = json!({ "question": q });
    if let Some(ctx) = ask
        .get("context")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        out["context"] = Value::String(ctx.trim().to_owned());
    }
    if let Some(opts) = ask
        .get("options")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    {
        out["options"] = Value::Array(opts.clone());
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finalize_cli_turn(
    record_path: &Path,
    sid: &str,
    worktree: &Path,
    parent_sid: Option<&str>,
    role: &str,
    model: &str,
    thread_id: Option<&str>,
    task: &str,
    reply_text: &str,
    ok: bool,
    usage: &crate::llm::Usage,
    events: &mut Vec<Value>,
) -> Option<Value> {
    let pending_question = if ok {
        extract_cli_ask_parent(reply_text)
    } else {
        None
    };
    if let Some(ref q) = pending_question {
        events.push(json!({"ev": "subagent.ask", "id": "cli-ask", "question": q}));
    }
    if let Ok(mut rec) = crate::record::Record::open(record_path.to_path_buf(), sid.to_owned()) {
        let _ = rec.append(
            "session.meta",
            json!({
                "worktree": worktree.display().to_string(),
                "parent_sid": parent_sid,
                "role": role,
                "model": model,
            }),
        );
        if let Some(tid) = thread_id {
            let _ = rec.append("cli.session", json!({"thread_id": tid, "runner": model}));
        }
        let _ = rec.append("message", json!({"message": {"role": "user", "content": task}}));
        for ev in events.iter() {
            match ev["ev"].as_str().unwrap_or("") {
                "model.reasoning" => {
                    let _ = rec.append("model.reasoning", json!({"text": ev["text"]}));
                }
                "tool.started" => {
                    let _ = rec.append(
                        "tool.started",
                        json!({"id": ev["id"], "tool": ev["tool"], "args": ev["args"], "tier": "auto"}),
                    );
                }
                "tool.completed" => {
                    let _ = rec.append(
                        "tool.result",
                        json!({"id": ev["id"], "exit_code": ev["exit_code"], "bytes": ev["bytes"]}),
                    );
                }
                _ => {}
            }
        }
        if !reply_text.is_empty() {
            let _ = rec.append(
                "message",
                json!({"message": {"role": "assistant", "content": reply_text}}),
            );
        }
        let _ = rec.append(
            "model.reply",
            json!({"model": model, "text": reply_text, "usage": usage}),
        );
        if let Some(ref q) = pending_question {
            let _ = rec.append("subagent.ask", json!({"question": q}));
            let _ = rec.append("turn.completed", json!({"reason": "awaiting_parent", "question": q}));
        } else {
            let _ = rec.append("turn.completed", json!({"reason": "final"}));
        }
    }
    pending_question
}

struct ToolRec {
    turn: u32,
    id: String,
    label: String,
    args: Value,
    output: String,
    preview: String,
    exit_code: Option<i32>,
    bytes: usize,
}

enum Step {
    Thought(u32, String),
    Tool(usize),
    Ask(u32, Value),
}

fn cap_inline_steps(inline_lines: Vec<String>) -> Vec<String> {
    if inline_lines.len() > 28 {
        let mut v = inline_lines[..10].to_vec();
        v.push(format!(
            "... ({} middle steps omitted; inspect full trace via trajectory_artifact) ...",
            inline_lines.len() - 26
        ));
        v.extend_from_slice(&inline_lines[inline_lines.len() - 16..]);
        v
    } else {
        inline_lines
    }
}

pub(super) fn build_trajectory_report(
    sid: &str,
    role: &str,
    model: &str,
    events: &[Value],
    final_text: &str,
    pending_question: Option<&Value>,
) -> (Value, String) {
    let mut turns = 0u32;
    let mut tools: Vec<ToolRec> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();

    for ev in events {
        match ev["ev"].as_str().unwrap_or("") {
            "turn.started" => turns = turns.saturating_add(1),
            "model.reasoning" => {
                let t = turns.max(1);
                let chunk = ev["text"].as_str().unwrap_or("").trim();
                if chunk.is_empty() {
                    continue;
                }
                if let Some(Step::Thought(pt, buf)) = steps.last_mut() {
                    if *pt == t && buf.len() < 1200 {
                        buf.push(' ');
                        buf.push_str(chunk);
                        continue;
                    }
                }
                steps.push(Step::Thought(t, chunk.chars().take(1200).collect()));
            }
            "tool.started" => {
                let t = turns.max(1);
                let label = summarize_child_progress_event(ev, t)
                    .map(|(l, _)| l)
                    .unwrap_or_else(|| ev["tool"].as_str().unwrap_or("tool").to_owned());
                let idx = tools.len();
                tools.push(ToolRec {
                    turn: t,
                    id: ev["id"].as_str().unwrap_or("").to_owned(),
                    label,
                    args: ev["args"].clone(),
                    output: String::new(),
                    preview: String::new(),
                    exit_code: None,
                    bytes: 0,
                });
                steps.push(Step::Tool(idx));
            }
            "tool.output" => {
                let id = ev["id"].as_str().unwrap_or("");
                if let Some(tr) = tools.iter_mut().rev().find(|x| x.id == id) {
                    if tr.output.len() < 4096 {
                        tr.output.push_str(ev["text"].as_str().unwrap_or(""));
                    }
                }
            }
            "tool.completed" => {
                let id = ev["id"].as_str().unwrap_or("");
                if let Some(tr) = tools.iter_mut().rev().find(|x| x.id == id) {
                    tr.exit_code = ev["exit_code"].as_i64().map(|c| c as i32);
                    tr.bytes = ev["bytes"].as_u64().unwrap_or(tr.output.len() as u64) as usize;
                    if let Some(p) = ev["preview"].as_str().filter(|s| !s.is_empty()) {
                        tr.preview = p.to_owned();
                    }
                }
            }
            "subagent.ask" => {
                steps.push(Step::Ask(turns.max(1), ev["question"].clone()));
            }
            _ => {}
        }
    }
    let total_turns = turns.max(u32::from(!steps.is_empty() || !final_text.is_empty()));
    let mut inline_lines: Vec<String> = Vec::with_capacity(steps.len());
    let mut md = format!("# Subagent Trajectory (`{sid}` · `{role}` · `{model}`)\n\n");
    for step in &steps {
        match step {
            Step::Thought(t, text) => {
                inline_lines.push(format!("[t{t}] thought: {}", compact_arg_snippet(text, 120)));
                md.push_str(&format!("### [t{t}] Reasoning\n{text}\n\n"));
            }
            Step::Tool(idx) => {
                let tr = &tools[*idx];
                let status = match tr.exit_code {
                    Some(0) | None => "ok".to_owned(),
                    Some(c) => format!("exit {c}"),
                };
                let snip_src = if !tr.preview.is_empty() {
                    tr.preview.as_str()
                } else {
                    tr.output.trim()
                };
                let snip = if snip_src.is_empty() {
                    format!("({}B)", tr.bytes)
                } else {
                    compact_arg_snippet(snip_src, 110)
                };
                inline_lines.push(format!("[t{}] {} -> {status}: {snip}", tr.turn, tr.label));
                md.push_str(&format!(
                    "### [t{}] Tool `{}` ({status}, {} bytes)\nArgs: `{}`\n",
                    tr.turn, tr.label, tr.bytes, tr.args
                ));
                let body = if !tr.output.trim().is_empty() {
                    tr.output.trim()
                } else {
                    tr.preview.trim()
                };
                if !body.is_empty() {
                    let clipped: String = body.chars().take(2048).collect();
                    md.push_str(&format!("```text\n{clipped}\n```\n\n"));
                } else {
                    md.push('\n');
                }
            }
            Step::Ask(t, q) => {
                let qtext = q["question"].as_str().unwrap_or("");
                inline_lines.push(format!("[t{t}] ask -> {}", compact_arg_snippet(qtext, 140)));
                md.push_str(&format!("### [t{t}] Ask Parent Agent\n`{q}`\n\n"));
            }
        }
    }
    if let Some(q) = pending_question {
        md.push_str(&format!(
            "## Pending Question for Parent Agent\n```json\n{}\n```\n\n",
            serde_json::to_string_pretty(q).unwrap_or_default()
        ));
    }
    if !final_text.trim().is_empty() {
        md.push_str(&format!("## Final Output\n{}\n", final_text.trim()));
    }
    let digest = json!({
        "turns": total_turns,
        "tool_calls": tools.len(),
        "steps": cap_inline_steps(inline_lines),
    });
    (digest, md)
}
