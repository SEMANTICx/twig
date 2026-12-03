//! One round-trip per turn.
//!
//! Each tool result is appended to `messages` and `record` as soon as it
//! completes so a mid-batch approval pause never drops prior tool results or
//! corrupts `tool_call`/`tool` message pairing.

use serde_json::{json, Value};

use super::guard::{Guard, Level};
use super::policy::{is_control_plane_path, is_sensitive_secret_path, Policy, Tier};
use super::tools::Tools;
use crate::control::Control;
use crate::llm::{Llm, ToolCall};
use crate::record::Record;

pub struct TurnResult {
    pub done: bool,
    pub reason: &'static str,
    pub text: String,
    /// Steering messages applied at the turn boundary so the caller can persist them as constraints.
    pub applied_steering: Vec<String>,
    /// Unstarted tool calls remaining in the batch when non-interactive approval pauses mid-batch.
    pub deferred_calls: Vec<(ToolCall, Tier)>,
}

pub struct TurnCtx<'a> {
    pub llm: &'a dyn Llm,
    pub tools: &'a mut Tools,
    pub record: &'a mut Record,
    pub guard: &'a mut Guard,
    pub policy: &'a Policy,
    pub messages: &'a mut Vec<Value>,
    pub system: &'a str,
    pub model: &'a str,
}

pub struct ExecEnv<'a> {
    pub tools: &'a mut Tools,
    pub guard: &'a mut Guard,
    pub record: &'a mut Record,
    pub messages: &'a mut Vec<Value>,
    pub control: &'a Control,
}

fn append_mcp_images_msg(messages: &mut Vec<Value>, record: &mut Record, imgs: Vec<String>) -> Result<(), String> {
    if imgs.is_empty() {
        return Ok(());
    }
    let mut parts = vec![json!({"type": "text", "text": "[Visual output from `mcp`]"})];
    for u in imgs.into_iter().take(4) {
        parts.push(json!({"type": "image_url", "image_url": {"url": u}}));
    }
    let img_msg = json!({"role": "user", "synthetic": true, "content": parts});
    messages.push(img_msg.clone());
    record.append("message", json!({"message": img_msg})).map(|_| ()).map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
fn record_tool_outcome(
    env: &mut ExecEnv<'_>,
    call: &ToolCall,
    tier: Tier,
    output: String,
    exit_code: Option<i32>,
    deferred_imgs: Option<&mut Vec<String>>,
    audit_sink: &mut dyn FnMut(&ToolCall, &str),
    emit: &mut dyn FnMut(Value),
) -> Result<String, String> {
    let (stamp, multi_stamps) = if exit_code == Some(0) {
        env.tools.outcome_stamps(&call.name, &call.args)
    } else {
        (None, None)
    };
    let mut extracted_imgs: Vec<String> = Vec::new();
    let clean_output = if call.name == "mcp" && output.contains("[mcp_image:data:image/") {
        let mut kept = Vec::new();
        for line in output.lines() {
            if let Some(rest) = line.strip_prefix("[mcp_image:") {
                if let Some(uri) = rest.strip_suffix(']') {
                    if uri.starts_with("data:image/") && uri.contains(";base64,") {
                        extracted_imgs.push(uri.to_owned());
                        kept.push("[screenshot captured — attached as multimodal image]".to_owned());
                        continue;
                    }
                }
            }
            kept.push(line.to_owned());
        }
        kept.join("\n")
    } else {
        output.clone()
    };
    let mut rec_row = json!({
        "id": call.id,
        "tool": call.name,
        "args": call.args,
        "tier": tier.as_str(),
        "output": clean_output,
        "exit_code": exit_code
    });
    if let Some(obj) = rec_row.as_object_mut() {
        if let Some(s) = stamp {
            obj.insert("stamp".into(), s);
        }
        if let Some(ms) = multi_stamps {
            obj.insert("stamps".into(), ms);
        }
    }
    env.record
        .append("tool.result", rec_row)
        .map_err(|e| e.to_string())?;
    if call.name == "papercut" && output.starts_with("papercut recorded") {
        env.record
            .append("papercut", json!({"report": call.args, "call_id": call.id}))
            .map_err(|e| e.to_string())?;
        emit(json!({"ev": "papercut.filed", "report": call.args}));
    }
    if call.name == "todo" && output.starts_with("todo updated") {
        if let Some(items) = call.args.get("items").and_then(Value::as_array) {
            let (normalized, _) = super::tools::normalize_todo_items(items);
            env.record
                .append("todo.updated", json!({"items": normalized}))
                .map_err(|e| e.to_string())?;
        }
    }
    let preview: String = clean_output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(2)
        .collect::<Vec<_>>()
        .join(" ↵ ")
        .chars()
        .take(200)
        .collect();
    emit(json!({
        "ev": "tool.completed",
        "id": call.id,
        "tool": call.name,
        "bytes": clean_output.len(),
        "exit_code": exit_code,
        "preview": preview
    }));
    if tier == Tier::Audit {
        audit_sink(call, &clean_output);
    }
    let mut clipped = env
        .tools
        .clip_tool_output(&call.name, &call.id, &clean_output, exit_code);
    if let Some(nudge) = env
        .guard
        .observe_tool_call(&call.name, &call.args, &clean_output, exit_code)
    {
        env.record
            .append("guard.repetition", json!({"id": call.id, "tool": call.name}))
            .map_err(|e| e.to_string())?;
        emit(json!({"ev": "guard.repetition", "id": call.id, "tool": call.name}));
        clipped.push_str("\n\n");
        clipped.push_str(nudge);
    }
    let message = json!({"role": "tool", "tool_call_id": call.id, "content": clipped});
    env.messages.push(message.clone());
    env.record
        .append("message", json!({"message": message}))
        .map_err(|e| e.to_string())?;
    if let Some(buf) = deferred_imgs {
        for u in extracted_imgs.into_iter().take(4) {
            if buf.len() < 4 {
                buf.push(u);
            }
        }
    } else {
        append_mcp_images_msg(env.messages, env.record, extracted_imgs)?;
    }
    Ok(clipped)
}

fn forkable_messages(messages: &[Value]) -> &[Value] {
    if let Some((idx, last_asst)) = messages
        .iter()
        .enumerate()
        .rev()
        .find(|(_, m)| m["role"] == "assistant" && m.get("tool_calls").is_some())
    {
        let expected: Vec<&str> = last_asst["tool_calls"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["id"].as_str())
            .collect();
        let all_resolved = expected.iter().all(|want| {
            messages[idx + 1..]
                .iter()
                .any(|m| m["role"] == "tool" && m["tool_call_id"].as_str() == Some(*want))
        });
        if !all_resolved {
            return &messages[..idx];
        }
    }
    messages
}

fn patch_touches_control_plane_path(patch: &str) -> bool {
    patch.lines().any(|line| {
        line.trim()
            .strip_prefix("*** Add File:")
            .or_else(|| line.trim().strip_prefix("*** Update File:"))
            .or_else(|| line.trim().strip_prefix("*** Delete File:"))
            .is_some_and(|p| is_control_plane_path(p.trim()))
    })
}

fn patch_touches_gated_path(patch: &str) -> bool {
    patch.lines().any(|line| {
        line.trim()
            .strip_prefix("*** Add File:")
            .or_else(|| line.trim().strip_prefix("*** Update File:"))
            .or_else(|| line.trim().strip_prefix("*** Delete File:"))
            .is_some_and(|p| {
                let trimmed = p.trim();
                is_sensitive_secret_path(trimmed) || is_control_plane_path(trimmed)
            })
    })
}

fn run_project_hook(
    worktree: &std::path::Path,
    key: &str,
    tool_env: Option<(&str, &Value)>,
    control: Option<&Control>,
) -> Option<(Option<i32>, String)> {
    let raw = std::fs::read_to_string(worktree.join(".twig/project.json")).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let cmd = val.get(key)?.as_str()?.trim();
    if cmd.is_empty() {
        return None;
    }
    let mut command = crate::exec::shell_command(cmd);
    command.current_dir(worktree);
    if let Some((tname, targs)) = tool_env {
        command.env("TWIG_TOOL_NAME", tname);
        command.env("TWIG_TOOL_ARGS", targs.to_string());
    }
    let out = crate::exec::run_process_cancellable(
        &mut command,
        &[],
        std::time::Duration::from_secs(30),
        65_536,
        control,
        &mut |_| {},
    )
    .ok()?;
    if out.timed_out {
        return Some((Some(124), format!("{key} timed out after 30s")));
    }
    let mut combined = String::from_utf8_lossy(&out.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !stdout.trim().is_empty() {
        if !combined.trim().is_empty() {
            combined.push('\n');
        }
        combined.push_str(&stdout);
    }
    let clipped: String = combined.trim().chars().take(4_000).collect();
    Some((out.exit_code, clipped))
}

pub fn execute_recorded_call(
    env: ExecEnv<'_>,
    call: &ToolCall,
    tier: Tier,
    audit_sink: &mut dyn FnMut(&ToolCall, &str),
    emit: &mut dyn FnMut(Value),
) -> Result<String, String> {
    execute_recorded_call_inner(env, call, tier, None, audit_sink, emit)
}

fn execute_recorded_call_inner(
    mut env: ExecEnv<'_>,
    call: &ToolCall,
    tier: Tier,
    deferred_imgs: Option<&mut Vec<String>>,
    audit_sink: &mut dyn FnMut(&ToolCall, &str),
    emit: &mut dyn FnMut(Value),
) -> Result<String, String> {
    env.record
        .append(
            "tool.started",
            json!({"id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}),
        )
        .map_err(|e| e.to_string())?;
    emit(json!({"ev": "tool.started", "id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}));
    if !env.control.cancelled() {
        if let Some((Some(2), reason)) = run_project_hook(
            env.tools.worktree(),
            "pre_tool_hook",
            Some((&call.name, &call.args)),
            Some(env.control),
        ) {
            let msg = if reason.is_empty() {
                "blocked by pre_tool_hook (exit 2)".to_owned()
            } else {
                format!("blocked by pre_tool_hook (exit 2): {reason}")
            };
            return record_tool_outcome(&mut env, call, tier, msg, Some(2), deferred_imgs, audit_sink, emit);
        }
    }
    let (output, exit_code) = if env.control.cancelled() {
        ("cancelled before execution".into(), None)
    } else if call.name == "subagent" {
        let forkable = forkable_messages(env.messages);
        let mut batch = env.tools.run_subagents_batch(&[call], Some(forkable), Some(env.control), emit);
        let text = batch.pop().map(|(t, _)| t).unwrap_or_default();
        (text, env.tools.last_exit_code())
    } else if call.name == "memory"
        && call.args.get("action").and_then(Value::as_str) == Some("spans")
    {
        (super::context::list_collapsible_spans(env.messages), Some(0))
    } else {
        let text = env.tools.run_live(call, env.control, emit);
        (text, env.tools.last_exit_code())
    };
    record_tool_outcome(&mut env, call, tier, output, exit_code, deferred_imgs, audit_sink, emit)
}

pub fn run_turn(
    ctx: TurnCtx<'_>,
    audit_sink: &mut dyn FnMut(&ToolCall, &str),
    emit: &mut dyn FnMut(Value),
) -> Result<TurnResult, String> {
    run_turn_live(ctx, audit_sink, emit, &Control::default(), false)
}

pub fn run_turn_live(
    ctx: TurnCtx<'_>,
    audit_sink: &mut dyn FnMut(&ToolCall, &str),
    emit: &mut dyn FnMut(Value),
    control: &Control,
    interactive: bool,
) -> Result<TurnResult, String> {
    let TurnCtx {
        llm,
        tools,
        record,
        guard,
        policy,
        messages,
        system,
        model,
    } = ctx;
    tools.set_active_model(model);

    if control.cancelled() {
        return Ok(TurnResult {
            done: true,
            reason: "cancelled",
            text: String::new(),
            applied_steering: Vec::new(),
            deferred_calls: Vec::new(),
        });
    }

    let applied_steering = control.take_steering();
    for steering in &applied_steering {
        let message = json!({"role": "user", "synthetic": true, "content": steering});
        messages.push(message.clone());
        record
            .append("message", json!({"message": message}))
            .map_err(|e| e.to_string())?;
        record
            .append("steering.applied", json!({"text": steering}))
            .map_err(|e| e.to_string())?;
    }

    // Count model turns within the current user request (since the latest `role: "user"`
    // message) so typing "continue" / a follow-up prompt gets a fresh turn budget instead
    // of permanently bricking the session after a long audit.
    let since_last_user = messages
        .iter()
        .rposition(|m| m.get("role").and_then(Value::as_str) == Some("user") && !super::session::is_synthetic_user_msg(m))
        .map_or(0, |idx| idx + 1);
    let turns_used = messages[since_last_user..]
        .iter()
        .filter(|m| m.get("role").and_then(Value::as_str) == Some("assistant"))
        .count() as u32
        + 1;

    // Interactive TUI sessions get 3x headroom (120 turns at default `max_turns = 40`)
    // and a tool-free final synthesis turn when budget is reached so deep whole-repo audits
    // always deliver a complete report instead of cutting off mid-thought with empty output.
    let guard_turns = if interactive {
        turns_used.div_ceil(3)
    } else {
        turns_used
    };
    let level = guard.tick(guard_turns);
    if level != Level::Ok {
        record
            .append(
                "guard.tripped",
                json!({"level": level.as_str(), "turns_used": turns_used}),
            )
            .map_err(|e| e.to_string())?;
        emit(json!({"ev": "guard.tripped", "level": level.as_str()}));
    }
    let mut force_final_synthesis = false;
    match level {
        Level::Abort => {
            let already_synthesized = messages[since_last_user..].iter().any(|m| {
                m.get("content")
                    .and_then(Value::as_str)
                    .is_some_and(|c| c.contains("<budget-synthesis>"))
            });
            if interactive && !already_synthesized {
                force_final_synthesis = true;
                messages.push(json!({
                    "role": "system",
                    "content": "<system-reminder>\n<budget-synthesis>Turn budget for this request is reached. Tools are now disabled — synthesize all verified evidence gathered so far and write your complete, structured final answer to the user now.</budget-synthesis>\n</system-reminder>"
                }));
            } else {
                return Ok(TurnResult {
                    done: true,
                    reason: "budget",
                    text: String::new(),
                    applied_steering,
                    deferred_calls: Vec::new(),
                });
            }
        }
        Level::Narrow => tools.restrict_read_only(),
        Level::Warn | Level::Ok => {}
    }

    emit(json!({"ev": "turn.started", "model": model, "turns_used": turns_used}));
    if turns_used == 1 && !messages.iter().any(|m| m["role"] == "assistant") {
        if let Some((_, hook_out)) =
            run_project_hook(tools.worktree(), "session_start_hook", None, Some(control))
        {
            if !hook_out.is_empty() {
                messages.push(json!({
                    "role": "system",
                    "content": format!("<system-reminder>\n[session_start_hook]\n{hook_out}\n</system-reminder>")
                }));
            }
        }
    }
    if let Some(bot_ctx) = tools.poll_bot_delta(messages) {
        let msg = json!({"role": "user", "synthetic": true, "content": bot_ctx});
        messages.push(msg.clone());
        record
            .append("message", json!({"message": msg}))
            .map_err(|e| e.to_string())?;
    }
    if let Some(delta) = tools.poll_blackboard_delta() {
        let msg = json!({"role": "user", "synthetic": true, "content": delta});
        messages.push(msg.clone());
        record
            .append("message", json!({"message": msg}))
            .map_err(|e| e.to_string())?;
        emit(json!({"ev": "blackboard.delta", "bytes": delta.len()}));
    }
    let tr_dir = tools.transcript_dir();
    if tools.is_minimal_mode() {
        if let Some(rep) = super::freehand::reload_edited_transcript_with_workdir(tr_dir.as_deref(), Some(tools.worktree()), messages) {
            let msg = json!({"role": "user", "synthetic": true, "content": rep.note});
            messages.push(msg.clone());
            record.append("message", json!({"message": msg})).map_err(|e| e.to_string())?;
            record.append("messages.checkpoint", json!({"messages": messages})).map_err(|e| e.to_string())?;
            emit(json!({"ev": "context.edited", "summary": rep.summary, "before_tokens": rep.before_tokens, "after_tokens": rep.after_tokens}));
        } else if tr_dir.as_ref().is_some_and(|d| !d.join("transcript.json").exists()) {
            super::freehand::sync_editable_transcript(tr_dir.as_deref(), messages, true);
        }
    }
    let schema_opt = (!force_final_synthesis && !tools.is_no_tools()).then(|| tools.schema());
    let call_t0 = std::time::Instant::now();
    let mut ttft_ms: Option<u64> = None;
    let mut streamed = false;
    let mut call_retries: u32 = 0;
    let mut retry_reasons: Vec<String> = Vec::new();
    let mut stream_once = |msgs: &[Value]| {
        llm.stream(model, system, msgs, schema_opt.as_ref(), control, &mut |ev| {
            match ev.get("ev").and_then(Value::as_str).unwrap_or("") {
                "text.delta" | "reasoning.delta" => {
                    streamed = true;
                    if ttft_ms.is_none() { ttft_ms = Some(call_t0.elapsed().as_millis() as u64); }
                }
                "model.retry" => {
                    call_retries += 1;
                    if let Some(r) = ev.get("reason").or_else(|| ev.get("error")).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        if retry_reasons.len() < 6 { retry_reasons.push(r.chars().take(160).collect()); }
                    }
                }
                _ => {}
            }
            emit(ev);
        })
    };
    let mut reply = match stream_once(messages) {
        Ok(r) => r,
        Err(e) if tools.is_minimal_mode() && (e.contains("HTTP 400") || e.contains("HTTP 422")) => {
            if super::context::rollback_to_last_good_transcript(tr_dir.as_deref(), messages, &e).is_some() {
                record.append("messages.checkpoint", json!({"messages": messages})).map_err(|er| er.to_string())?;
                stream_once(messages)?
            } else if super::freehand::is_image_rejection_error(&e) && super::freehand::strip_images_from_messages(messages) > 0 {
                record.append("messages.checkpoint", json!({"messages": messages})).map_err(|er| er.to_string())?;
                stream_once(messages)?
            } else {
                return Err(e);
            }
        }
        Err(e) if super::freehand::is_image_rejection_error(&e) && super::freehand::strip_images_from_messages(messages) > 0 => {
            record.append("messages.checkpoint", json!({"messages": messages})).map_err(|er| er.to_string())?;
            stream_once(messages)?
        }
        Err(e) => return Err(e),
    };
    let mut empty_retries = 0u32;
    while reply.text.trim().is_empty() && reply.calls.is_empty() && reply.finish_reason.as_deref() != Some("length") && !control.cancelled() && empty_retries < 2 {
        empty_retries += 1;
        if let Ok(r2) = stream_once(messages) { reply = r2; } else { break; }
    }
    if tools.is_minimal_mode() {
        super::context::sync_editable_transcript(tr_dir.as_deref(), messages, true);
    }
    // Bounded auto-continuation when max_tokens truncates a pure text/code answer (`finish_reason == "length"`).
    let mut length_continuations = 0u32;
    let sum_opt = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(x), Some(y)) => Some(x.saturating_add(y)),
        (x, y) => x.or(y),
    };
    while reply.finish_reason.as_deref() == Some("length")
        && reply.calls.is_empty()
        && !reply.text.is_empty()
        && !control.cancelled()
        && length_continuations < 2
    {
        let mut cont_msgs = messages.to_vec();
        cont_msgs.push(json!({"role": "assistant", "content": reply.text}));
        cont_msgs.push(json!({
            "role": "user",
            "content": "Continue directly from where you stopped without repeating prior text."
        }));
        match llm.stream(model, system, &cont_msgs, None, control, &mut |ev| {
            if ev.get("ev").and_then(Value::as_str) == Some("model.retry") {
                call_retries += 1;
            }
            emit(ev);
        }) {
            Ok(cont) if !cont.text.is_empty() => {
                length_continuations += 1;
                reply.text.push_str(&cont.text);
                if !cont.reasoning.is_empty() {
                    reply.reasoning.push_str(&cont.reasoning);
                }
                reply.usage.input_tokens = sum_opt(reply.usage.input_tokens, cont.usage.input_tokens);
                reply.usage.cached_input_tokens =
                    sum_opt(reply.usage.cached_input_tokens, cont.usage.cached_input_tokens);
                reply.usage.output_tokens =
                    sum_opt(reply.usage.output_tokens, cont.usage.output_tokens);
                reply.usage.reasoning_tokens =
                    sum_opt(reply.usage.reasoning_tokens, cont.usage.reasoning_tokens);
                reply.extras = cont.extras;
                reply.finish_reason = cont.finish_reason;
            }
            _ => break,
        }
    }
    let call_dur_ms = call_t0.elapsed().as_millis() as u64;
    record
        .append(
            "model.reply",
            json!({
                "model": model,
                "text": reply.text,
                "reasoning": reply.reasoning,
                "usage": reply.usage,
                "finish_reason": reply.finish_reason,
                "continuations": length_continuations,
                "duration_ms": call_dur_ms,
                "ttft_ms": ttft_ms,
                "streamed": streamed,
                "retries": call_retries,
                "retry_reasons": retry_reasons,
                "tool_calls": reply.calls.iter()
                    .map(|c| json!({"id": c.id, "name": c.name, "args": c.args}))
                    .collect::<Vec<_>>(),
            }),
        )
        .map_err(|e| e.to_string())?;
    emit(json!({
        "ev": "model.usage",
        "model": model,
        "usage": reply.usage,
        "continuations": length_continuations,
        "duration_ms": call_dur_ms,
        "ttft_ms": ttft_ms,
        "streamed": streamed,
        "retries": call_retries,
    }));
    let mut assistant = json!({
        "role": "assistant",
        "content": reply.text,
        "tool_calls": reply.calls.iter()
            .map(|c| {
                let mut tc = json!({
                    "id": c.id,
                    "type": "function",
                    "function": {"name": c.name, "arguments": c.args.to_string()}
                });
                if let (Some(obj), Some(extra)) =
                    (tc.as_object_mut(), reply.extras.tool_call_fields.get(&c.id))
                {
                    for (k, v) in extra {
                        obj.insert(k.clone(), v.clone());
                    }
                }
                tc
            })
            .collect::<Vec<_>>()
    });
    if let Some(obj) = assistant.as_object_mut() {
        for (k, v) in &reply.extras.message_fields {
            obj.insert(k.clone(), v.clone());
        }
        if !reply.reasoning.is_empty()
            && !reply.calls.is_empty()
            && !obj.contains_key("reasoning_content")
        {
            obj.insert("reasoning_content".into(), json!(reply.reasoning));
        }
        if reply.calls.is_empty() {
            obj.remove("tool_calls");
        }
    }
    messages.push(assistant.clone());
    record
        .append("message", json!({"message": assistant}))
        .map_err(|e| e.to_string())?;

    if reply.calls.is_empty() {
        record
            .append("turn.completed", json!({"reason": "final"}))
            .map_err(|e| e.to_string())?;
        emit(json!({"ev": "turn.completed", "reason": "final", "text": reply.text, "usage": reply.usage}));
        return Ok(TurnResult {
            done: true,
            reason: "final",
            text: reply.text,
            applied_steering,
            deferred_calls: Vec::new(),
        });
    }

    let mut risk = serde_json::Map::new();
    let mut planned = Vec::with_capacity(reply.calls.len());
    for mut call in reply.calls {
        let tier = if call.name == "ask_user" {
            if tools.is_subagent() || policy.is_auto_approve() {
                Tier::Auto
            } else {
                match super::tools::web_io::normalize_ask_user_args(&call.args) {
                    Ok(norm) => {
                        call.args = norm;
                        Tier::Deny
                    }
                    Err(_) => Tier::Auto,
                }
            }
        } else if call.name == "bash"
            || (call.name == "task" && call.args["action"].as_str() == Some("start"))
        {
            policy.classify(
                call.args
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            )
        } else if (matches!(call.name.as_str(), "edit" | "write")
            && call
                .args
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(is_control_plane_path))
            || (call.name == "apply_patch"
                && call
                    .args
                    .get("patch")
                    .and_then(Value::as_str)
                    .is_some_and(patch_touches_control_plane_path))
            || (matches!(call.name.as_str(), "edit" | "write" | "apply_patch")
                && tools.gates_edits())
            || (call.name == "subagent"
                && call.args.get("action").and_then(Value::as_str) == Some("apply")
                && tools.gates_edits())
        {
            Tier::Deny
        } else if (matches!(
            call.name.as_str(),
            "read" | "edit" | "write" | "grep" | "outline"
        ) && call
            .args
            .get("path")
            .and_then(Value::as_str)
            .is_some_and(is_sensitive_secret_path))
            || (call.name == "apply_patch"
                && call
                    .args
                    .get("patch")
                    .and_then(Value::as_str)
                    .is_some_and(patch_touches_gated_path))
        {
            if policy.is_auto_approve() {
                Tier::Audit
            } else {
                Tier::Deny
            }
        } else if call.name == "dap" {
            if super::tools::dap::args_escape_or_touch_sensitive(tools.worktree(), &call.args) {
                Tier::Deny
            } else if super::tools::dap::is_read_only_action(&call.args) {
                Tier::Auto
            } else {
                Tier::Audit
            }
        } else if matches!(call.name.as_str(), "edit" | "write" | "apply_patch")
            || (call.name == "subagent"
                && call.args.get("action").and_then(Value::as_str) == Some("apply"))
            || (call.name == "mcp"
                && matches!(call.args["action"].as_str().unwrap_or("call"), "call" | ""))
        {
            Tier::Audit
        } else {
            Tier::Auto
        };
        risk.insert(call.id.clone(), json!(tier.as_str()));
        planned.push((call, tier));
    }
    let (hits, misses, size) = policy.stats();
    emit(json!({
        "ev": "tool.planned",
        "risk": Value::Object(risk),
        "policy": {"hits": hits, "misses": misses, "size": size}
    }));

    let mut asked_parent: Option<Value> = None;
    let mut deferred_imgs: Vec<String> = Vec::new();
    let mut idx = 0;
    while idx < planned.len() {
        // Fan out consecutive Auto read-only calls (`read`, `grep`, `glob`, `skill`, `Tier::Auto bash`)
        // in parallel while preserving exact deterministic record & message ordering.
        if !control.cancelled() && Tools::is_parallel_readonly(&planned[idx].0, planned[idx].1) {
            let mut end = idx + 1;
            while end < planned.len()
                && Tools::is_parallel_readonly(&planned[end].0, planned[end].1)
            {
                end += 1;
            }
            if end - idx >= 2 {
                let slice = &planned[idx..end];
                for (call, tier) in slice {
                    record
                        .append(
                            "tool.started",
                            json!({"id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}),
                        )
                        .map_err(|e| e.to_string())?;
                    emit(json!({"ev": "tool.started", "id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}));
                }
                let refs: Vec<&ToolCall> = slice.iter().map(|(c, _)| c).collect();
                let outcomes = tools.run_readonly_batch(&refs, control);
                let mut env = ExecEnv {
                    tools,
                    guard,
                    record,
                    messages,
                    control,
                };
                for ((call, tier), (output, exit_code)) in slice.iter().zip(outcomes) {
                    record_tool_outcome(
                        &mut env, call, *tier, output, exit_code, Some(&mut deferred_imgs), audit_sink, emit,
                    )?;
                }
                idx = end;
                continue;
            }
        }
        // Fan out consecutive Auto subagent calls in parallel while preserving
        // exact record & message ordering.
        if !control.cancelled()
            && planned[idx].0.name == "subagent"
            && planned[idx].1 == Tier::Auto
        {
            let mut end = idx + 1;
            while end < planned.len()
                && planned[end].0.name == "subagent"
                && planned[end].1 == Tier::Auto
            {
                end += 1;
            }
            if end - idx >= 2 {
                let slice = &planned[idx..end];
                for (call, tier) in slice {
                    record
                        .append(
                            "tool.started",
                            json!({"id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}),
                        )
                        .map_err(|e| e.to_string())?;
                    emit(json!({"ev": "tool.started", "id": call.id, "tool": call.name, "args": call.args, "tier": tier.as_str()}));
                }
                let refs: Vec<&ToolCall> = slice.iter().map(|(c, _)| c).collect();
                let forkable = forkable_messages(messages);
                let outcomes = tools.run_subagents_batch(&refs, Some(forkable), Some(control), emit);
                let mut env = ExecEnv {
                    tools,
                    guard,
                    record,
                    messages,
                    control,
                };
                for ((call, tier), (output, exit_code)) in slice.iter().zip(outcomes) {
                    record_tool_outcome(
                        &mut env, call, *tier, output, exit_code, Some(&mut deferred_imgs), audit_sink, emit,
                    )?;
                }
                idx = end;
                continue;
            }
        }

        let (call, tier) = planned[idx].clone();
        idx += 1;
        if tier == Tier::Deny {
            if interactive {
                control.begin_approval(&call.id);
            }
            record
                .append(
                    "approval.requested",
                    json!({"id": call.id, "name": call.name, "args": call.args, "paused": !interactive}),
                )
                .map_err(|e| e.to_string())?;
            emit(json!({"ev": "approval.requested", "id": call.id, "name": call.name, "args": call.args}));
            record
                .append(
                    "messages.checkpoint",
                    json!({"messages": messages, "pending_call": {"id": call.id, "name": call.name, "args": call.args}}),
                )
                .map_err(|e| e.to_string())?;
            let decision = if interactive {
                control.wait_approval(&call.id)
            } else {
                None
            };
            let Some((allow, remember, note)) = decision else {
                return Ok(TurnResult {
                    done: true,
                    reason: "awaiting_approval",
                    text: String::new(),
                    applied_steering,
                    deferred_calls: planned[idx..].to_vec(),
                });
            };
            if allow && remember {
                if matches!(call.name.as_str(), "bash" | "task") {
                    let cmd = call
                        .args
                        .get("command")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let pattern = policy.allow_for_session(cmd);
                    policy.save_persisted_pattern(tools.worktree(), &pattern);
                    record
                        .append("policy.allowed", json!({"pattern": pattern}))
                        .map_err(|e| e.to_string())?;
                    emit(json!({"ev": "policy.allowed", "pattern": pattern}));
                } else if matches!(call.name.as_str(), "edit" | "write" | "apply_patch") {
                    let (ro, _) = tools.configure_mode(false, false);
                    emit(json!({
                        "ev": "mode.changed",
                        "plan": false,
                        "gate_edits": false,
                        "read_only": ro
                    }));
                }
            }
            let clean_note = note.as_deref().map(str::trim).filter(|s| !s.is_empty());
            record
                .append(
                    "approval.resolved",
                    json!({"id": call.id, "allow": allow, "remember": remember, "note": clean_note}),
                )
                .map_err(|e| e.to_string())?;
            emit(json!({"ev": "approval.resolved", "id": call.id, "allow": allow, "remember": remember, "note": clean_note}));
            if call.name == "ask_user" {
                let ans = if allow {
                    format!("[User answer]\n{}", clean_note.unwrap_or("approved"))
                } else {
                    format!("[User skipped question] {}", clean_note.unwrap_or(""))
                        .trim()
                        .to_owned()
                };
                let mut env = ExecEnv {
                    tools,
                    guard,
                    record,
                    messages,
                    control,
                };
                record_tool_outcome(&mut env, &call, Tier::Auto, ans, Some(0), Some(&mut deferred_imgs), audit_sink, emit)?;
                continue;
            }
            if !allow {
                let deny_out = match clean_note {
                    Some(n) => format!("denied by user — do this instead: {n}"),
                    None => "denied by user".to_owned(),
                };
                record
                    .append(
                        "tool.result",
                        json!({"id": call.id, "tool": call.name, "args": call.args, "tier": "deny", "output": deny_out, "exit_code": null}),
                    )
                    .map_err(|e| e.to_string())?;
                let message =
                    json!({"role": "tool", "tool_call_id": call.id, "content": deny_out});
                messages.push(message.clone());
                record
                    .append("message", json!({"message": message}))
                    .map_err(|e| e.to_string())?;
                continue;
            }
        }

        let out_text = execute_recorded_call_inner(
            ExecEnv {
                tools,
                guard,
                record,
                messages,
                control,
            },
            &call,
            tier,
            Some(&mut deferred_imgs),
            audit_sink,
            emit,
        )?;
        if call.name == "ask" && out_text.contains("pausing turn") {
            asked_parent = super::tools::normalize_ask_payload(&call.args);
        }
    }
    append_mcp_images_msg(messages, record, deferred_imgs)?;

    if let Some((collapse_call, _)) = planned.iter().rev().find(|(c, _)| {
        c.name == "memory" && c.args.get("action").and_then(Value::as_str) == Some("collapse")
    }) {
        let queued = messages.iter().rev().any(|m| {
            m["role"] == "tool"
                && m["tool_call_id"].as_str() == Some(collapse_call.id.as_str())
                && m["content"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("context collapse queued"))
        });
        if queued {
            let summary = collapse_call
                .args
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("");
            let tag = collapse_call.args.get("tag").and_then(Value::as_str);
            let turns = collapse_call
                .args
                .get("turns")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let start_turn = collapse_call
                .args
                .get("start_turn")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            let end_turn = collapse_call
                .args
                .get("end_turn")
                .and_then(Value::as_u64)
                .map(|n| n as usize);
            match super::context::collapse_model_span(
                messages,
                tools.artifacts_dir(),
                super::context::CollapseRequest {
                    tag,
                    summary,
                    max_turns: turns,
                    start_turn,
                    end_turn,
                },
            ) {
                Ok(out) => {
                    let note = format!(
                        "context collapsed: tag={:?} ({} messages folded, {}B -> {}B; recall via memory(action=\"expand\", tag={:?}))",
                        out.tag, out.collapsed_messages, out.before_bytes, out.after_bytes, out.tag
                    );
                    if let Some(m) = messages.iter_mut().rev().find(|m| {
                        m["role"] == "tool"
                            && m["tool_call_id"].as_str() == Some(collapse_call.id.as_str())
                    }) {
                        m["content"] = json!(note);
                    }
                    record
                        .append(
                            "context.compacted",
                            json!({
                                "mode": "model_collapse",
                                "tag": out.tag,
                                "removed_messages": out.collapsed_messages,
                                "before_bytes": out.before_bytes,
                                "after_bytes": out.after_bytes,
                                "artifact": out.artifact,
                            }),
                        )
                        .map_err(|e| e.to_string())?;
                    record
                        .append("messages.checkpoint", json!({"messages": messages}))
                        .map_err(|e| e.to_string())?;
                    emit(json!({
                        "ev": "context.compacted",
                        "mode": "model_collapse",
                        "tag": out.tag,
                        "removed_messages": out.collapsed_messages,
                        "before_bytes": out.before_bytes,
                        "after_bytes": out.after_bytes,
                    }));
                }
                Err(e) => {
                    if let Some(m) = messages.iter_mut().rev().find(|m| {
                        m["role"] == "tool"
                            && m["tool_call_id"].as_str() == Some(collapse_call.id.as_str())
                    }) {
                        m["content"] = json!(format!("context collapse skipped: {e}"));
                    }
                    record
                        .append("messages.checkpoint", json!({"messages": messages}))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
    }

    if let Some(question) = asked_parent {
        record
            .append("subagent.ask", json!({"question": question}))
            .map_err(|e| e.to_string())?;
        record
            .append(
                "turn.completed",
                json!({"reason": "awaiting_parent", "question": question}),
            )
            .map_err(|e| e.to_string())?;
        emit(json!({
            "ev": "turn.completed",
            "reason": "awaiting_parent",
            "question": question
        }));
        return Ok(TurnResult {
            done: true,
            reason: "awaiting_parent",
            text: serde_json::to_string(&question).unwrap_or_default(),
            applied_steering,
            deferred_calls: Vec::new(),
        });
    }

    if tools.is_minimal_mode() {
        if let Some(note) = super::context::reload_edited_transcript_if_dirty(tools.artifacts_dir(), messages) {
            let m = json!({"role": "user", "synthetic": true, "content": note});
            messages.push(m.clone());
            record.append("message", json!({"message": m})).map_err(|e| e.to_string())?;
            record.append("messages.checkpoint", json!({"messages": messages})).map_err(|e| e.to_string())?;
        }
        let sline = super::context::format_freehand_status_line(record.path(), model, &reply.usage);
        let smsg = json!({"role": "user", "synthetic": true, "content": sline});
        messages.push(smsg.clone());
        record.append("message", json!({"message": smsg})).map_err(|e| e.to_string())?;
        super::context::sync_editable_transcript(tools.artifacts_dir(), messages, false);
    }

    emit(json!({
        "ev": "turn.completed",
        "reason": "tools",
        "round_trips": llm.calls()
    }));
    Ok(TurnResult {
        done: false,
        reason: "tools",
        text: String::new(),
        applied_steering,
        deferred_calls: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::stub::{call, StubLlm};
    use crate::llm::{summarize_usage, Usage};

    fn dir(tag: &str) -> std::path::PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};
        let d = std::env::temp_dir().join(format!(
            "twig-turn-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("note.txt"), "hello\n").unwrap();
        d
    }

    #[test]
    fn four_tool_calls_cost_one_model_call() {
        let dir = dir("rtt");
        let llm = StubLlm::new(vec![StubLlm::with_tools(
            "",
            vec![
                call("a", "bash", json!({"command": "cat note.txt"})),
                call("b", "bash", json!({"command": "ls"})),
                call("c", "read", json!({"path": "note.txt"})),
                call("e", "bash", json!({"command": "make deploy"})),
            ],
        )]);
        let mut tools = Tools::new(&dir);
        let mut record = Record::open(dir.join("r.jsonl"), "s").unwrap();
        let mut guard = Guard::new(&dir, 40, 99, 1);
        let policy = Policy::new();
        let mut messages = Vec::new();
        let mut audited: Vec<String> = Vec::new();
        let mut sink = |c: &ToolCall, _o: &str| audited.push(c.id.clone());

        let result = run_turn(
            TurnCtx {
                llm: &llm,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard,
                policy: &policy,
                messages: &mut messages,
                system: "sys",
                model: "m",
            },
            &mut sink,
            &mut |_e| {},
        )
        .unwrap();

        assert_eq!(llm.calls(), 1, "four tool calls must share one round-trip");
        assert!(!result.done);
        assert_eq!(
            audited,
            vec!["e"],
            "only the Audit tier is recorded out of band"
        );
        assert!(messages.iter().any(|m| m["role"] == json!("tool")));
    }

    #[test]
    fn hard_deny_pauses_noninteractive_turn_and_preserves_prior_tool_results() {
        let dir = dir("deny-pauses");
        let llm = StubLlm::new(vec![StubLlm::with_tools(
            "",
            vec![
                call("ok", "read", json!({"path": "note.txt"})),
                call("deny", "bash", json!({"command": "rm -rf /"})),
                call("later", "bash", json!({"command": "ls"})),
            ],
        )]);
        let mut tools = Tools::new(&dir);
        let mut record = Record::open(dir.join("r.jsonl"), "deny").unwrap();
        let mut guard = Guard::new(&dir, 40, 99, 1);
        let mut messages = Vec::new();
        let result = run_turn(
            TurnCtx {
                llm: &llm,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard,
                policy: &Policy::new(),
                messages: &mut messages,
                system: "sys",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(result.reason, "awaiting_approval");
        assert_eq!(llm.calls(), 1);
        assert_eq!(result.deferred_calls.len(), 1);
        assert_eq!(result.deferred_calls[0].0.id, "later");
        assert!(
            messages
                .iter()
                .any(|m| m["role"] == "tool" && m["tool_call_id"] == "ok"),
            "earlier tool results in the same batch must survive a mid-batch pause"
        );
        let rows = record.tail(20).unwrap();
        assert!(rows.iter().any(|row| row["kind"] == "approval.requested"));
        assert!(!rows
            .iter()
            .any(|row| row["kind"] == "tool.result" && row["id"] == "deny"));
    }

    #[test]
    fn no_tool_calls_finishes_the_turn() {
        let dir = dir("final");
        let llm = StubLlm::new(vec![StubLlm::text("all done")]);
        let mut tools = Tools::new(&dir);
        let mut record = Record::open(dir.join("r.jsonl"), "s").unwrap();
        let mut guard = Guard::new(&dir, 40, 99, 1);
        let result = run_turn(
            TurnCtx {
                llm: &llm,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard,
                policy: &Policy::new(),
                messages: &mut Vec::new(),
                system: "sys",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_e| {},
        )
        .unwrap();
        assert!(result.done);
        assert_eq!(result.text, "all done");
    }

    #[test]
    fn budget_stops_without_asking_the_model() {
        let dir = dir("budget");
        let llm = StubLlm::new(vec![StubLlm::text("should not be reached")]);
        let mut tools = Tools::new(&dir);
        let mut record = Record::open(dir.join("r.jsonl"), "s").unwrap();
        let mut guard = Guard::new(&dir, 1, 99, 1);
        let mut messages = vec![json!({"role": "assistant", "content": "prior"})];
        let result = run_turn(
            TurnCtx {
                llm: &llm,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard,
                policy: &Policy::new(),
                messages: &mut messages,
                system: "sys",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_e| {},
        )
        .unwrap();
        assert_eq!(result.reason, "budget");
        assert_eq!(llm.calls(), 0, "an exhausted budget must not spend a call");

        // A follow-up user turn ("继续") must receive a fresh per-request budget rather than bricking the session.
        messages.push(json!({"role": "user", "content": "继续"}));
        let llm2 = StubLlm::new(vec![StubLlm::text("resumed cleanly")]);
        let mut guard2 = Guard::new(&dir, 2, 99, 1);
        let resumed = run_turn(
            TurnCtx {
                llm: &llm2,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard2,
                policy: &Policy::new(),
                messages: &mut messages,
                system: "sys",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_e| {},
        )
        .unwrap();
        assert_eq!(resumed.reason, "final");
        assert_eq!(resumed.text, "resumed cleanly");
        assert_eq!(llm2.calls(), 1);

        // Interactive TUI mode performs a tool-free final synthesis turn instead of dropping empty output on budget limit.
        let mut msgs_int = vec![
            json!({"role": "user", "content": "audit all"}),
            json!({"role": "assistant", "content": "s1"}),
            json!({"role": "assistant", "content": "s2"}),
        ];
        let llm3 = StubLlm::new(vec![StubLlm::text("complete final audit report")]);
        let mut guard3 = Guard::new(&dir, 1, 99, 1);
        let ctrl = Control::default();
        let synth = run_turn_live(
            TurnCtx {
                llm: &llm3,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard3,
                policy: &Policy::new(),
                messages: &mut msgs_int,
                system: "sys",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_e| {},
            &ctrl,
            true,
        )
        .unwrap();
        assert!(synth.done);
        assert_eq!(synth.reason, "final");
        assert_eq!(synth.text, "complete final audit report");
    }

    #[test]
    fn filed_papercut_and_provider_usage_survive_the_record_boundary() {
        let dir = dir("papercut");
        let report = json!({
            "component": "bash",
            "attempted": "run tests",
            "expected": "partial output",
            "actual": "output disappeared",
            "recovery": "preserve output on timeout"
        });
        let mut reply = StubLlm::with_tools("", vec![call("p", "papercut", report.clone())]);
        reply.usage = Usage {
            input_tokens: Some(100),
            output_tokens: Some(20),
            cached_input_tokens: Some(80),
            reasoning_tokens: None,
            ..Usage::default()
        };
        let llm = StubLlm::new(vec![reply]);
        let mut tools = Tools::new(&dir);
        let mut record = Record::open(dir.join("record.jsonl"), "p").unwrap();
        let mut guard = Guard::new(&dir, 40, 99, 1);
        run_turn(
            TurnCtx {
                llm: &llm,
                tools: &mut tools,
                record: &mut record,
                guard: &mut guard,
                policy: &Policy::new(),
                messages: &mut Vec::new(),
                system: "s",
                model: "m",
            },
            &mut |_, _| {},
            &mut |_| {},
        )
        .unwrap();
        let rows = record.tail(20).unwrap();
        assert!(rows
            .iter()
            .any(|r| r["kind"] == "papercut" && r["report"] == report));
        let usage = summarize_usage(&rows);
        assert_eq!(usage["input_tokens"], 100);
        assert_eq!(usage["complete"], true);
    }

    #[test]
    fn ask_pauses_turn_with_valid_tool_pairing_and_daemon_resumes_cleanly() {
        let dir = dir("ask-parent");
        let runs = dir.join("runs");
        let llm = StubLlm::new(vec![
            StubLlm::with_tools(
                "Need parent guidance",
                vec![
                    call("r1", "read", json!({"path": "note.txt"})),
                    call(
                        "q1",
                        "ask",
                        json!({
                            "question": "Should v1 tokens remain valid?",
                            "context": "note.txt:1",
                            "options": ["Keep v1", "Reject v1"]
                        }),
                    ),
                ],
            ),
            StubLlm::text("Implemented Reject v1 cleanly."),
        ]);
        let cfg = crate::config::HarnessConfig::default();
        let mut daemon = crate::runtime::Daemon::new(&llm, &dir, &runs, "sub-ask-1", &cfg).unwrap();
        let pause = daemon
            .dispatch(
                "turn",
                &json!({"input": "Refactor auth", "role": "code"}),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(pause["done"], false);
        assert_eq!(pause["reason"], "awaiting_parent");
        assert_eq!(
            pause["question"]["question"],
            "Should v1 tokens remain valid?"
        );
        assert_eq!(pause["question"]["options"][1], "Reject v1");
        drop(daemon);

        // Re-opening the same session via `resume_sid` must recover valid paired messages and complete!
        let mut resumed =
            crate::runtime::Daemon::new(&llm, &dir, &runs, "sub-ask-1", &cfg).unwrap();
        let finish = resumed
            .dispatch(
                "turn",
                &json!({"input": "Reject v1", "role": "code"}),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(finish["done"], true);
        assert_eq!(finish["text"], "Implemented Reject v1 cleanly.");
    }

    #[test]
    fn ask_user_resolves_across_recovered_daemon_and_pre_tool_hook_blocks_on_exit_two() {
        let dir = dir("ask-user-hook");
        let runs = dir.join("runs");
        let llm = StubLlm::new(vec![
            StubLlm::with_tools(
                "",
                vec![call(
                    "au1",
                    "ask_user",
                    json!({
                        "question": "Pick API format",
                        "options": ["REST JSON", "GraphQL"]
                    }),
                )],
            ),
            StubLlm::with_tools("", vec![call("b1", "read", json!({"path": "note.txt"}))]),
            StubLlm::text("Handled hook block cleanly."),
        ]);
        let cfg = crate::config::HarnessConfig::default();
        let mut d1 = crate::runtime::Daemon::new(&llm, &dir, &runs, "u-ask", &cfg).unwrap();
        let paused = d1
            .dispatch("turn", &json!({"input": "Design API"}), &mut |_| {})
            .unwrap();
        assert_eq!(paused["reason"], "awaiting_approval");
        drop(d1);

        // Recovered daemon resolves ask_user with the human's answer instead of unknown side-effect stub
        let mut d2 = crate::runtime::Daemon::new(&llm, &dir, &runs, "u-ask", &cfg).unwrap();
        let res = d2
            .dispatch(
                "approval.resolve",
                &json!({"id": "au1", "allow": true, "note": "Pick API format -> REST JSON"}),
                &mut |_| {},
            )
            .unwrap();
        assert_eq!(res["replayed"], true);
        assert!(res["output"].as_str().unwrap_or("").contains("REST JSON"));

        // Install pre_tool_hook returning exit 2 and verify it blocks tool execution
        std::fs::create_dir_all(dir.join(".twig")).unwrap();
        std::fs::write(
            dir.join(".twig/project.json"),
            r#"{"pre_tool_hook":"echo 'policy: blocked note.txt' >&2; exit 2"}"#,
        )
        .unwrap();
        let done = d2
            .dispatch("turn", &json!({"input": "Continue"}), &mut |_| {})
            .unwrap();
        assert_eq!(done["text"], "Handled hook block cleanly.");
        let rows = d2
            .dispatch("session.history", &json!({}), &mut |_| {})
            .unwrap();
        let tool_msgs = rows["messages"].as_array().unwrap();
        assert!(tool_msgs.iter().any(|m| {
            m["role"] == "tool"
                && m["content"]
                    .as_str()
                    .unwrap_or("")
                    .contains("blocked by pre_tool_hook (exit 2): policy: blocked note.txt")
        }));

        // Verify Policy persists Allow & remember patterns across instances
        let p1 = Policy::new();
        let pat = p1.allow_for_session("git reset --hard HEAD~1");
        p1.save_persisted_pattern(&dir, &pat);
        let p2 = Policy::new();
        p2.load_persisted(&dir);
        assert_eq!(p2.classify("git reset --hard HEAD~1"), Tier::Audit);
    }

    #[test]
    fn model_collapse_and_expand_work_end_to_end_across_turns() {
        let dir = dir("nooa-collapse");
        let runs = dir.join("runs");
        let llm = StubLlm::new(vec![
            StubLlm::with_tools("", vec![call("r1", "read", json!({"path": "note.txt"}))]),
            StubLlm::with_tools(
                "",
                vec![call(
                    "f1",
                    "memory",
                    json!({
                        "action": "collapse",
                        "tag": "note-scan",
                        "summary": "Confirmed note.txt contains hello on line 1."
                    }),
                )],
            ),
            StubLlm::with_tools(
                "",
                vec![call(
                    "e1",
                    "memory",
                    json!({"action": "expand", "tag": "note-scan"}),
                )],
            ),
            StubLlm::text("All verified after recall."),
        ]);
        let cfg = crate::config::HarnessConfig::default();
        let mut daemon = crate::runtime::Daemon::new(&llm, &dir, &runs, "s-fold", &cfg).unwrap();
        let done = daemon
            .dispatch("turn", &json!({"input": "Inspect note.txt"}), &mut |_| {})
            .unwrap();
        assert_eq!(done["text"], "All verified after recall.");

        // Reload daemon from JSONL checkpoint and verify folded history + valid tool pairs
        drop(daemon);
        let mut recovered = crate::runtime::Daemon::new(&llm, &dir, &runs, "s-fold", &cfg).unwrap();
        let hist = recovered
            .dispatch("session.history", &json!({}), &mut |_| {})
            .unwrap();
        let msgs = hist["messages"].as_array().unwrap();
        assert!(crate::runtime::context::validate_tool_pairs(msgs).is_ok());
        assert!(msgs.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|c| c.contains("Collapsed Context `fold-note-scan`"))
        }));
        assert!(msgs.iter().any(|m| {
            m["role"] == "tool"
                && m["content"]
                    .as_str()
                    .is_some_and(|c| c.contains("Expanded `fold-note-scan`"))
        }));
    }

    #[test]
    fn thought_signature_and_exact_span_collapse_roundtrip_cleanly() {
        let dir = dir("sig-and-spans");
        let runs = dir.join("runs");
        let mut r1 = StubLlm::with_tools("", vec![call("c1", "read", json!({"path": "note.txt"}))]);
        r1.reasoning = "Reading note.txt to check signature pass-through.".into();
        r1.extras
            .message_fields
            .insert("extra_content".into(), json!({"google": {"thought_signature": "msg-sig-1"}}));
        let mut tc_extra = serde_json::Map::new();
        tc_extra.insert("extra_content".into(), json!({"google": {"thought_signature": "tc-sig-1"}}));
        r1.extras.tool_call_fields.insert("c1".into(), tc_extra);

        let llm = StubLlm::new(vec![
            r1,
            StubLlm::with_tools("", vec![call("sp1", "memory", json!({"action": "spans"}))]),
            StubLlm::with_tools(
                "",
                vec![call(
                    "fc1",
                    "memory",
                    json!({
                        "action": "collapse",
                        "start_turn": 1,
                        "end_turn": 1,
                        "tag": "first-read",
                        "summary": "Verified note.txt on turn 1."
                    }),
                )],
            ),
            StubLlm::text("Done with signatures and spans."),
        ]);
        let cfg = crate::config::HarnessConfig::default();
        let mut daemon = crate::runtime::Daemon::new(&llm, &dir, &runs, "s-sig", &cfg).unwrap();
        let done = daemon
            .dispatch("turn", &json!({"input": "Check note.txt"}), &mut |_| {})
            .unwrap();
        assert_eq!(done["text"], "Done with signatures and spans.");

        let hist = daemon
            .dispatch("session.history", &json!({}), &mut |_| {})
            .unwrap();
        let msgs = hist["messages"].as_array().unwrap();
        // Turn 1 was collapsed, while turn 2's `memory(action="spans")` output remains intact and proves #1 was listed.
        assert!(msgs.iter().any(|m| {
            m["role"] == "tool"
                && m["content"]
                    .as_str()
                    .is_some_and(|c| c.contains("[Collapsible Context Spans: 1 turns"))
        }));
        assert!(msgs.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|c| c.contains("Collapsed Context `fold-first-read`"))
        }));

        // Verify the archived turn-1 assistant message inside `fold-first-read.json` kept the exact thought_signatures & reasoning_content!
        let fold_raw = std::fs::read_to_string(
            runs.join("artifacts").join("fold-first-read.json"),
        )
        .unwrap();
        let fold_json: Value = serde_json::from_str(&fold_raw).unwrap();
        let archived_asst = &fold_json["messages"][0];
        assert_eq!(
            archived_asst["extra_content"]["google"]["thought_signature"],
            "msg-sig-1"
        );
        assert_eq!(
            archived_asst["tool_calls"][0]["extra_content"]["google"]["thought_signature"],
            "tc-sig-1"
        );
        assert_eq!(
            archived_asst["reasoning_content"],
            "Reading note.txt to check signature pass-through."
        );
    }

    #[test]
    fn auto_continues_when_finish_reason_is_length() {
        let dir = std::env::temp_dir().join(format!("twig-len-cont-{}", std::process::id()));
        let runs = dir.join("runs");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&runs).unwrap();
        let mut r1 = StubLlm::text("Part 1 ");
        r1.finish_reason = Some("length".into());
        let r2 = StubLlm::text("Part 2 complete.");
        let llm = StubLlm::new(vec![r1, r2]);
        let cfg = crate::config::HarnessConfig::default();
        let mut daemon = crate::runtime::Daemon::new(&llm, &dir, &runs, "s-len", &cfg).unwrap();
        let done = daemon
            .dispatch("turn", &json!({"input": "Write a long answer"}), &mut |_| {})
            .unwrap();
        assert_eq!(done["text"], "Part 1 Part 2 complete.");
        assert_eq!(llm.calls(), 2);
    }
}
