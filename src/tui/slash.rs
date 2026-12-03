//! TUI message ingestion, `PendingRpc` correlation, event rendering updates,
//! and slash-command execution for `App`.

use std::io;
use std::time::Instant;

use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use serde_json::{json, Value};

use super::client::{
    edit_file_in_external_editor, ensure_memory_file, format_config_report, format_init_report,
    format_mcp_report, format_rci_slash, format_tasks_report, format_verify_report,
    init_project_files, load_image_data_url, paste_clipboard_image, read_memory_preview,
    write_export_file, LocalMsg, LocalWorkers, ServeClient, ServerMsg, TerminalGuard,
};
use super::composer::{parse_slash, SlashCommand};
use super::overlays::OverlayPicker;
use super::strips::{
    apply_subagent_event, parse_todos, BtwCard, SubagentEntry, SubagentStatus, TodoEntry,
};
use super::theme::{format_status_notice, title_tool_name, FooterMode};
use super::transcript::NoticeKind;
use super::{Action, App, AutoReviewState, PendingRpc};
use crate::llm::Llm;
use crate::runtime::workflows::{
    build_evolve_prompt, build_goal_prompt, build_study_prompt, run_git_diff,
};

impl App {
    /// Process a message from `twig serve`. Returns `Some(new_sid)` when a `Fork` RPC completes.
    pub(super) fn apply_server_msg(&mut self, msg: ServerMsg) -> Option<String> {
        match msg {
            ServerMsg::Event(ev) => {
                self.apply_event(&ev);
                None
            }
            ServerMsg::Reply { id, result } => {
                let pending = self.pending_rpcs.remove(&id);
                if matches!(pending, Some(PendingRpc::Fork)) {
                    if let Some(new_sid) = result.get("sid").and_then(Value::as_str) {
                        return Some(new_sid.to_owned());
                    }
                }
                if let Some(sid) = result.get("sid").and_then(Value::as_str) {
                    self.sid = sid.to_owned();
                }
                if let Some(model) = result.get("model").and_then(Value::as_str) {
                    self.model = model.to_owned();
                }
                if result.get("env_override") == Some(&Value::Bool(true)) {
                    self.transcript.push_notice(
                        NoticeKind::Warn,
                        "model saved for this session; note: TWIG_MODEL/TWIG_ROLES in shell env overrides saved model on restart",
                    );
                }
                if let Some(val) = result.get("effort") {
                    self.effort = val.as_str().map(str::to_owned);
                }
                if let Some(title) = result.get("title").and_then(Value::as_str) {
                    self.title = Some(title.to_owned());
                }
                if let Some(plan) = result.get("plan").and_then(Value::as_bool) {
                    self.plan_mode = plan;
                }
                if let Some(ge) = result.get("gate_edits").and_then(Value::as_bool) {
                    self.gate_edits = ge;
                }
                if let Some(op) = result.get("operator").and_then(Value::as_bool) {
                    self.operator_mode = op;
                }
                if let Some(st) = result.get("study").and_then(Value::as_bool) {
                    self.study_mode = st;
                }
                if let Some(items) = result.get("todos").and_then(Value::as_array) {
                    self.todos = parse_todos(items);
                    self.todos_done_at = (!self.todos.is_empty()
                        && self.todos.iter().all(TodoEntry::is_completed))
                    .then(Instant::now);
                }
                if let Some(rt) = result.get("running_tasks").and_then(Value::as_u64) {
                    self.running_tasks = rt as usize;
                }
                if let Some(cb) = result.get("context_bytes").and_then(Value::as_u64) {
                    self.context_bytes = cb as usize;
                }
                if let Some(cm) = result.get("context_max").and_then(Value::as_u64) {
                    self.context_max = cm as usize;
                }
                if let Some(turns) = result.get("turns").and_then(Value::as_u64) {
                    self.turns_used = turns;
                }
                if let Some(env) = result.get("env_summary").and_then(Value::as_str) {
                    self.env_summary = env.to_owned();
                }
                if let Some(compacted) = result.get("compacted").and_then(Value::as_bool) {
                    if !compacted {
                        self.transcript.push_notice(
                            NoticeKind::Info,
                            "context is already compact; nothing archived",
                        );
                    }
                }
                if let Some(pending_apps) = result.get("pending").and_then(Value::as_array) {
                    for p in pending_apps {
                        let _ = self.approvals.push_from_value(p);
                    }
                }
                if let Some(kind) = pending {
                    self.apply_tracked_reply(kind, &result);
                }
                None
            }
            ServerMsg::Error { id, message } => {
                if let Some(kind) = id.and_then(|i| self.pending_rpcs.remove(&i)) {
                    match kind {
                        PendingRpc::Turn => {
                            self.osc7501.note_turn_error();
                            self.running = false;
                            self.run_started = None;
                            self.last_delta_at = None;
                            self.auto_review = AutoReviewState::Idle;
                        }
                        PendingRpc::Btw => {
                            self.btw_card = None;
                        }
                        _ => {}
                    }
                }
                self.transcript.push_notice(NoticeKind::Error, message);
                None
            }
            ServerMsg::Stderr(line) => {
                if let Some(rest) = line.strip_prefix("twig: ") {
                    if let Some(sid_part) =
                        rest.split_whitespace().find_map(|w| w.strip_prefix("sid="))
                    {
                        self.sid = sid_part.to_owned();
                    }
                } else {
                    self.transcript.push_notice(NoticeKind::Warn, line);
                }
                None
            }
            ServerMsg::Exited => {
                self.osc7501.note_turn_error();
                self.running = false;
                self.run_started = None;
                self.last_delta_at = None;
                self.pending_rpcs.clear();
                self.auto_review = AutoReviewState::Idle;
                self.btw_card = None;
                self.transcript
                    .push_notice(NoticeKind::Error, "twig serve process exited");
                None
            }
        }
    }

    fn apply_tracked_reply(&mut self, kind: PendingRpc, result: &Value) {
        match kind {
            PendingRpc::History => {
                if let Some(messages) = result.get("messages").and_then(Value::as_array) {
                    self.transcript.replay_history(messages);
                }
                if let Some(children) = result.get("child_threads").and_then(Value::as_array) {
                    self.subagents.clear();
                    self.subagent_transcripts.clear();
                    for child in children {
                        let Some(entry) = SubagentEntry::from_history_json(child) else {
                            continue;
                        };
                        let mut tr = super::transcript::Transcript::new();
                        if let Some(msgs) = child.get("messages").and_then(Value::as_array) {
                            tr.replay_history(msgs);
                        } else if !entry.task.is_empty() {
                            tr.push_user(entry.task.clone());
                        }
                        self.subagent_transcripts.insert(entry.id.clone(), tr);
                        self.subagents.push(entry);
                    }
                }
            }
            PendingRpc::Verify => {
                let (chain_ok, report) = format_verify_report(result);
                self.transcript.push_notice(
                    if chain_ok {
                        NoticeKind::Success
                    } else {
                        NoticeKind::Error
                    },
                    report,
                );
            }
            PendingRpc::Undo => {
                self.git_stat_dirty = true;
                if let Some(summary) = result.get("summary").and_then(Value::as_str) {
                    self.flash(summary);
                    self.transcript
                        .push_notice(NoticeKind::Success, format!("undo: {summary}"));
                }
            }
            PendingRpc::Rewind { prefill } => {
                self.git_stat_dirty = true;
                let n = result["rewound_turns"].as_u64().unwrap_or(1);
                if let Some(messages) = result.get("messages").and_then(Value::as_array) {
                    self.transcript.clear();
                    self.transcript.replay_history(messages);
                }
                self.approvals.clear();
                if let Some(prompt) = prefill {
                    self.composer.set(&prompt);
                }
                let extra = result["code_restored"]
                    .as_str()
                    .map(|s| format!(" · {s}"))
                    .unwrap_or_default();
                self.flash(format!("Rewound {n} turn(s)"));
                self.transcript.push_notice(
                    NoticeKind::Success,
                    format!("rewound conversation by {n} turn(s){extra}"),
                );
            }
            PendingRpc::Mcp => {
                if let Some(notice) = result.get("notice").and_then(Value::as_str) {
                    self.flash(notice);
                    self.transcript
                        .push_notice(NoticeKind::Success, notice.to_owned());
                }
                let report = format_mcp_report(result);
                if report.starts_with("no MCP") {
                    self.transcript.push_notice(NoticeKind::Info, report);
                } else {
                    self.transcript
                        .push_notice(NoticeKind::Playbook, "configured MCP servers");
                    self.transcript.push_assistant(report);
                }
            }
            PendingRpc::Blackboard => {
                if let Some(cleared) = result.get("cleared").and_then(Value::as_u64) {
                    let msg = format!("Cleared {cleared} fact(s) from RCI blackboard");
                    self.flash(&msg);
                    self.transcript.push_notice(NoticeKind::Info, msg);
                } else {
                    let facts = result["facts"].as_array().cloned().unwrap_or_default();
                    if facts.is_empty() {
                        self.transcript.push_notice(
                            NoticeKind::Info,
                            "RCI split-fact blackboard is empty (parallel subagents populate `path:line` facts automatically)",
                        );
                    } else {
                        let body: Vec<String> = facts
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|f| format!("- {f}"))
                            .collect();
                        self.transcript.push_notice(
                            NoticeKind::Playbook,
                            format!("RCI split-fact blackboard ({} facts)", body.len()),
                        );
                        self.transcript.push_assistant(body.join("\n"));
                    }
                }
            }
            PendingRpc::Tasks { open_drawer } => {
                if let Some(r) = result.get("running").and_then(Value::as_u64) {
                    self.running_tasks = r as usize;
                }
                if let Some(arr) = result.get("tasks").and_then(Value::as_array) {
                    self.cached_tasks = arr.clone();
                }
                if open_drawer {
                    self.overlay_picker = Some(OverlayPicker::tasks(
                        self.subagents.clone(),
                        self.cached_tasks.clone(),
                    ));
                } else {
                    let report = format_tasks_report(result);
                    if report.starts_with("no background") {
                        self.transcript.push_notice(NoticeKind::Info, report);
                    } else {
                        self.transcript
                            .push_notice(NoticeKind::Playbook, "background tasks");
                        self.transcript.push_assistant(report);
                    }
                }
            }
            PendingRpc::Skills => {
                let action = result["action"].as_str().unwrap_or("list");
                let ok = result["ok"] != false;
                let report = result["report"].as_str().unwrap_or("").trim_end();
                if matches!(action, "enable" | "disable") {
                    self.composer.refresh_skills(&self.repo_raw);
                    self.flash(report);
                    self.transcript
                        .push_notice(NoticeKind::Success, report.to_owned());
                } else {
                    self.transcript.push_notice(
                        if ok {
                            NoticeKind::Playbook
                        } else {
                            NoticeKind::Warn
                        },
                        format!("skills · {action}"),
                    );
                    if !report.is_empty() {
                        self.transcript
                            .push_assistant(format!("```text\n{report}\n```"));
                    }
                }
            }
            PendingRpc::Roles => {
                let report = result["report"].as_str().unwrap_or("").trim_end();
                self.transcript
                    .push_notice(NoticeKind::Playbook, "multi-model role routing");
                if !report.is_empty() {
                    self.transcript
                        .push_assistant(format!("```text\n{report}\n```"));
                }
            }
            PendingRpc::Btw => {
                let q = result["question"].as_str().unwrap_or("btw").to_owned();
                let ans = result["answer"].as_str().unwrap_or("").to_owned();
                self.absorb_usage(&result["usage"]);
                self.btw_card = Some(BtwCard {
                    question: q,
                    answer: Some(ans),
                });
            }
            PendingRpc::Apply => {
                self.git_stat_dirty = true;
                let sum = result["summary"].as_str().unwrap_or("patch applied");
                self.flash(sum);
                self.transcript.push_notice(
                    NoticeKind::Success,
                    format!("{sum} (reversible via `/undo`)"),
                );
            }
            PendingRpc::Commit => {
                self.git_stat_dirty = true;
                let sum = result["summary"].as_str().unwrap_or("committed changes");
                let full_msg = result["message"].as_str().unwrap_or("");
                self.flash(sum);
                self.transcript.push_notice(NoticeKind::Success, sum.to_owned());
                if full_msg.contains('\n') {
                    self.transcript
                        .push_assistant(format!("```text\n{full_msg}\n```"));
                }
            }
            PendingRpc::Pr => {
                self.git_stat_dirty = true;
                let sum = result["summary"].as_str().unwrap_or("pull request ready");
                self.flash(sum);
                self.transcript.push_notice(NoticeKind::Success, sum.to_owned());
            }
            PendingRpc::Steward => {
                let sum = result["summary"].as_str().unwrap_or("PR steward complete");
                let esc = result["needs_human"].as_bool().unwrap_or(false);
                self.flash(sum);
                self.transcript.push_notice(if esc { NoticeKind::Warn } else { NoticeKind::Success }, sum.to_owned());
                if let Some(prompt) = result["action_prompt"].as_str() {
                    self.composer.set(prompt);
                    self.transcript.push_notice(NoticeKind::Playbook, "Steward prefilled bounded remediation prompt — press Enter to run");
                } else if let Some(rs) = result["escalation_reasons"].as_array().filter(|a| !a.is_empty()) {
                    let list = rs.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" | ");
                    self.transcript.push_notice(NoticeKind::Warn, format!("Escalated: {list}"));
                }
            }
            PendingRpc::Worktree => {
                if result["action"] == "switched" {
                    if let Some(wt) = result["worktree"].as_str() {
                        self.set_workspace_repo(wt, result["branch"].as_str().map(str::to_owned));
                    }
                    let sum = result["summary"].as_str().unwrap_or("switched worktree");
                    self.flash(sum);
                    self.transcript.push_notice(NoticeKind::Success, sum.to_owned());
                } else if let Some(rep) = result["report"].as_str() {
                    self.transcript
                        .push_notice(NoticeKind::Playbook, "git worktrees");
                    self.transcript
                        .push_assistant(format!("```text\n{rep}\n```"));
                }
            }
            PendingRpc::Turn => {
                self.running = false;
                self.run_started = None;
                self.last_delta_at = None;
                self.git_stat_dirty = true;
                if let Some(reason) = result.get("reason").and_then(Value::as_str) {
                    if reason != "final" {
                        self.transcript.push_notice(
                            if reason == "verify_failed" {
                                NoticeKind::Error
                            } else {
                                NoticeKind::Warn
                            },
                            format!("turn ended: {reason}"),
                        );
                    } else if result["verified"] == true {
                        self.transcript
                            .push_notice(NoticeKind::Success, "verification passed");
                    }
                    self.pending_notify = Some((
                        "twig".into(),
                        format!("{} · turn {reason}", self.repo_label),
                    ));
                    if reason == "final" && self.approvals.is_empty() {
                        if !self.todos_updated_in_turn && !self.todos.is_empty() {
                            self.todos.clear();
                            self.todos_done_at = None;
                        }
                        if let Some(next_q) = self.queued_turns.pop_front() {
                            self.auto_send_next = Some(next_q);
                        } else if let AutoReviewState::AwaitTurnEnd { fixes_left } =
                            self.auto_review
                        {
                            self.auto_review = AutoReviewState::ReadyToSpawn { fixes_left };
                        }
                    } else if reason != "awaiting_approval" {
                        self.auto_review = AutoReviewState::Idle;
                    }
                }
            }
            PendingRpc::Fork => {}
        }
    }

    pub(super) fn take_ready_auto_review(&mut self) -> bool {
        let AutoReviewState::ReadyToSpawn { fixes_left } = self.auto_review else {
            return false;
        };
        let has_diff = run_git_diff(&self.repo_raw)
            .map(|d| !d.trim().is_empty())
            .unwrap_or(false);
        if !has_diff {
            self.auto_review = AutoReviewState::Idle;
            return false;
        }
        self.auto_review = AutoReviewState::Reviewing { fixes_left };
        self.transcript.push_notice(
            NoticeKind::Playbook,
            "running blocker-gated independent review on changes…",
        );
        self.transcript.follow_tail();
        true
    }

    pub(super) fn apply_local_msg(&mut self, msg: LocalMsg) {
        match msg {
            LocalMsg::Shell {
                id,
                output,
                exit_code,
                elapsed,
            } => {
                let cmd = self
                    .last_shell_cmd
                    .clone()
                    .unwrap_or_else(|| "shell".into());
                self.last_shell = Some((cmd, output.clone(), exit_code));
                self.transcript
                    .finish_tool(&id, Some(output), exit_code, Some(elapsed));
                self.git_stat_dirty = true;
            }
            LocalMsg::Review { outcome, auto_fix } => match outcome {
                Ok((md, repair_opt)) => {
                    let fixes_left = match self.auto_review {
                        AutoReviewState::Reviewing { fixes_left } => fixes_left,
                        _ => 0,
                    };
                    if !auto_fix {
                        self.auto_review = AutoReviewState::Idle;
                        self.transcript
                            .push_notice(NoticeKind::Success, "independent review completed");
                        self.transcript.push_assistant(md);
                    } else if let Some(repair_prompt) = repair_opt {
                        if fixes_left > 0 {
                            let remaining = fixes_left - 1;
                            self.auto_review = AutoReviewState::AwaitTurnEnd {
                                fixes_left: remaining,
                            };
                            self.viewing_subagent = None;
                            self.transcript.push_notice(
                                NoticeKind::Warn,
                                format!(
                                    "review reported blocker(s) — auto-repairing ({}/2)…",
                                    2 - remaining
                                ),
                            );
                            self.transcript.push_assistant(md);
                            self.auto_send_next = Some(repair_prompt);
                        } else {
                            self.auto_review = AutoReviewState::Idle;
                            self.transcript.push_notice(
                                NoticeKind::Warn,
                                "review --fix stopped after max 2 repair rounds; remaining blockers require human review",
                            );
                            self.transcript.push_assistant(md);
                        }
                    } else {
                        self.auto_review = AutoReviewState::Idle;
                        self.transcript.push_notice(
                            NoticeKind::Success,
                            "review --fix converged: 0 blockers (suggestions left untouched)",
                        );
                        self.transcript.push_assistant(md);
                    }
                }
                Err(e) => {
                    self.auto_review = AutoReviewState::Idle;
                    self.transcript
                        .push_notice(NoticeKind::Error, format!("review: {e}"));
                }
            },
            LocalMsg::Walkthrough(Ok(text)) => {
                self.transcript
                    .push_notice(NoticeKind::Success, "change walkthrough ready");
                self.transcript.push_assistant(text);
            }
            LocalMsg::Walkthrough(Err(e)) => self
                .transcript
                .push_notice(NoticeKind::Error, format!("walkthrough: {e}")),
            LocalMsg::DualPlan(Ok(text)) => {
                self.transcript
                    .push_notice(NoticeKind::Success, "blind dual-model plan synthesized");
                self.transcript.push_assistant(text);
            }
            LocalMsg::DualPlan(Err(e)) => self
                .transcript
                .push_notice(NoticeKind::Error, format!("dual-plan: {e}")),
            LocalMsg::Doctor(Ok((output, ok))) => {
                self.transcript.push_notice(
                    if ok {
                        NoticeKind::Success
                    } else {
                        NoticeKind::Warn
                    },
                    if ok {
                        "twig doctor: all checks passed"
                    } else {
                        "twig doctor reported issues"
                    },
                );
                if !output.is_empty() {
                    self.transcript
                        .push_assistant(format!("```text\n{output}\n```"));
                }
            }
            LocalMsg::Doctor(Err(e)) => self
                .transcript
                .push_notice(NoticeKind::Error, format!("doctor: {e}")),
            LocalMsg::Models(Ok(models)) if !models.is_empty() => {
                self.overlay_picker = Some(OverlayPicker::model(models, self.model.clone()));
            }
            LocalMsg::Models(Ok(_)) => self.transcript.push_notice(
                NoticeKind::Info,
                format!("active model: {} (magpie returned no model list; use `/model <name>` or `/model reset`)", self.model),
            ),
            LocalMsg::Models(Err(e)) => self.transcript.push_notice(
                NoticeKind::Warn,
                format!("active model: {} (could not fetch magpie models: {e}; use `/model <name>`)", self.model),
            ),
            LocalMsg::GitStat(stat) => self.git_stat = stat,
            LocalMsg::SubagentEvent(ev) => self.apply_event(&ev),
        }
    }

    pub(super) fn apply_event(&mut self, ev: &Value) {
        match ev["ev"].as_str() {
            Some("turn.started") => {
                self.running = true;
                if self.run_started.is_none() {
                    self.run_started = Some(Instant::now());
                    self.guard_level = None;
                    self.update_status_header(String::from("Thinking"));
                }
                if let Some(m) = ev["model"].as_str() {
                    self.model = m.to_owned();
                }
                if let Some(t) = ev["turns_used"].as_u64() {
                    self.turns_used = t;
                }
            }
            Some("model.usage") => self.absorb_usage(&ev["usage"]),
            Some("context.usage") => {
                if let Some(b) = ev["bytes"].as_u64() {
                    self.context_bytes = b as usize;
                }
                if let Some(m) = ev["max_bytes"].as_u64() {
                    self.context_max = m as usize;
                }
            }
            Some(
                kind @ ("model.reasoning"
                | "model.delta"
                | "tool.started"
                | "tool.output"
                | "tool.completed"
                | "model.retry"),
            ) => {
                if matches!(kind, "model.reasoning" | "model.delta")
                    && ev["text"].as_str().is_some_and(|s| !s.is_empty())
                {
                    self.last_delta_at = Some(Instant::now());
                }
                if let Some(tool_name) = self.transcript.apply_stream_event(ev) {
                    self.update_status_header(format!("Running {}", title_tool_name(&tool_name)));
                }
            }
            Some("approval.requested") => {
                if let Some((name, summary)) = self.approvals.push_from_value(ev) {
                    self.pending_notify = Some((
                        "twig · approval needed".into(),
                        format!("{name}: {summary}"),
                    ));
                }
            }
            Some("approval.resolved") => {
                let id = ev["id"].as_str().unwrap_or("");
                let allow = ev["allow"] == true;
                self.approvals.resolve_id(id);
                self.transcript.push_notice(
                    if allow {
                        NoticeKind::Success
                    } else {
                        NoticeKind::Warn
                    },
                    format!(
                        "approval {id}: {}",
                        if allow { "approved" } else { "denied" }
                    ),
                );
            }
            Some("playbook.selected") => {
                if let Some(name) = ev["name"].as_str() {
                    self.playbook = Some(name.to_owned());
                    self.transcript
                        .push_notice(NoticeKind::Playbook, format!("playbook routed · {name}"));
                }
            }
            Some("skill.loaded") => {
                let name = ev["name"].as_str().unwrap_or("skill");
                let scope = ev["scope"].as_str().unwrap_or("global");
                self.transcript.push_notice(
                    NoticeKind::Playbook,
                    format!("skill loaded · ${name} ({scope})"),
                );
            }
            Some("guard.tripped") => {
                if let Some(level) = ev["level"].as_str() {
                    let changed = self.guard_level.as_deref() != Some(level);
                    self.guard_level = Some(level.to_owned());
                    if changed {
                        self.transcript
                            .push_notice(NoticeKind::Warn, format!("guard tripped · {level}"));
                    }
                }
            }
            Some("guard.repetition") => {
                let tool = ev["tool"].as_str().unwrap_or("tool");
                self.transcript.push_notice(
                    NoticeKind::Warn,
                    format!("loop-breaker: nudged agent after repeated failing `{tool}` call"),
                );
            }
            Some("mode.changed") => {
                if let Some(plan) = ev["plan"].as_bool() {
                    self.plan_mode = plan;
                }
                if let Some(ge) = ev["gate_edits"].as_bool() {
                    self.gate_edits = ge;
                }
            }
            Some("operator.changed") => {
                if let Some(op) = ev["enabled"].as_bool() {
                    self.operator_mode = op;
                }
            }
            Some("study.changed") => {
                if let Some(st) = ev["enabled"].as_bool() {
                    self.study_mode = st;
                }
            }
            Some("todo.updated") => {
                if let Some(items) = ev["items"].as_array() {
                    self.todos = parse_todos(items);
                    self.todos_updated_in_turn = true;
                    self.todos_done_at = (!self.todos.is_empty()
                        && self.todos.iter().all(TodoEntry::is_completed))
                    .then(Instant::now);
                }
            }
            Some("policy.allowed") => {
                if let Some(pat) = ev["pattern"].as_str() {
                    self.transcript.push_notice(
                        NoticeKind::Success,
                        format!("session rule added: always allow `{pat}`"),
                    );
                }
            }
            Some(
                "subagent.started"
                | "subagent.progress"
                | "subagent.stream"
                | "subagent.completed",
            ) => {
                let viewing = self.viewing_subagent.clone();
                let (hdr, has_patch, sync_ov) = apply_subagent_event(
                    &mut self.subagents,
                    &mut self.subagent_transcripts,
                    viewing.as_deref(),
                    ev,
                );
                if let Some(h) = hdr {
                    self.update_status_header(h);
                }
                if has_patch {
                    self.git_stat_dirty = true;
                }
                if sync_ov {
                    self.sync_tasks_overlay();
                }
            }
            Some("task.started") => {
                let id = ev["id"].as_str().unwrap_or("bg");
                let cmd = ev["command"].as_str().unwrap_or("");
                self.running_tasks = ev["running"].as_u64().unwrap_or(1) as usize;
                self.transcript.push_notice(
                    NoticeKind::Info,
                    format!("task {id} started - {}", cmd.chars().take(60).collect::<String>()),
                );
            }
            Some("task.completed") => {
                let id = ev["id"].as_str().unwrap_or("bg");
                let status = ev["status"].as_str().unwrap_or("done");
                self.running_tasks = ev["running"].as_u64().unwrap_or(0) as usize;
                self.transcript.push_notice(
                    if status == "completed" {
                        NoticeKind::Success
                    } else {
                        NoticeKind::Warn
                    },
                    format!("task {id} {status}"),
                );
            }
            Some("context.compacted") => {
                let removed = ev["compaction"]["removed_messages"].as_u64().unwrap_or(0);
                self.transcript.push_notice(
                    NoticeKind::Info,
                    format!("context compacted ({removed} older messages archived)"),
                );
            }
            Some("context.edited") => {
                if let Some(s) = ev["summary"].as_str().filter(|s| !s.is_empty()) {
                    self.transcript.push_notice(NoticeKind::Info, s.to_owned());
                }
            }
            Some("verify.completed") => {
                let passed = ev["verdict"]["passed"] == true;
                self.transcript.push_notice(
                    if passed {
                        NoticeKind::Success
                    } else {
                        NoticeKind::Error
                    },
                    if passed {
                        "external check passed"
                    } else {
                        "external check failed — returning evidence to agent"
                    },
                );
            }
            Some("verify.passed") => self
                .transcript
                .push_notice(NoticeKind::Success, "differential verification passed"),
            Some("verify.failed") => self
                .transcript
                .push_notice(NoticeKind::Error, "differential verification failed"),
            Some("hook.blocked") => {
                let cmd = ev["command"].as_str().unwrap_or("stop_hook");
                self.transcript.push_notice(
                    NoticeKind::Warn,
                    format!("stop_hook `{cmd}` returned exit 2 — returning diagnostics to agent"),
                );
            }
            Some("hook.warn") => {
                let cmd = ev["command"].as_str().unwrap_or("stop_hook");
                let code = ev["exit_code"].as_i64().unwrap_or(1);
                self.transcript.push_notice(
                    NoticeKind::Info,
                    format!("stop_hook `{cmd}` exited with {code} (non-blocking; exit 2 blocks)"),
                );
            }
            Some("papercut.filed") => {
                let comp = ev["report"]["component"].as_str().unwrap_or("harness");
                self.transcript
                    .push_notice(NoticeKind::Info, format!("papercut filed · {comp}"));
            }
            _ => {}
        }
    }

    fn sync_tasks_overlay(&mut self) {
        if let Some(OverlayPicker::Tasks { subagents, .. }) = &mut self.overlay_picker {
            *subagents = self.subagents.clone();
        }
    }

    pub(super) fn attach_image(&mut self, opt_path: Option<&str>) {
        let loaded = match opt_path {
            Some(p) => load_image_data_url(&self.repo_raw, p).map(Some),
            None => paste_clipboard_image(),
        };
        match loaded {
            Ok(Some((label, url))) => {
                self.pending_images.push((label.clone(), url));
                self.flash(format!("Attached image: {label}"));
                self.transcript.push_notice(
                    NoticeKind::Success,
                    format!("attached image `{label}` (will send with next message)"),
                );
            }
            Ok(None) => self.transcript.push_notice(
                NoticeKind::Info,
                "no image in clipboard — pass `/image path/to/file.png` or `@file.png`",
            ),
            Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
        }
    }

    pub(super) fn open_rewind_picker(&mut self) {
        let turns = self.transcript.user_turns();
        if turns.is_empty() {
            self.transcript
                .push_notice(NoticeKind::Info, "no user turns in this session to rewind");
        } else {
            self.overlay_picker = Some(OverlayPicker::rewind(turns));
        }
    }

    pub(super) fn open_resume_picker(&mut self, all_repos: bool) {
        let sessions = if all_repos {
            crate::runtime::session::scan_sessions(None, 25)
        } else {
            let scoped =
                crate::runtime::session::scan_sessions(Some(std::path::Path::new(&self.repo_raw)), 25);
            if scoped.is_empty() {
                let global = crate::runtime::session::scan_sessions(None, 25);
                if !global.is_empty() {
                    self.overlay_picker = Some(OverlayPicker::resume(global, true));
                    return;
                }
            }
            scoped
        };
        if sessions.is_empty() && all_repos {
            self.transcript
                .push_notice(NoticeKind::Info, "no saved sessions found");
        } else {
            self.overlay_picker = Some(OverlayPicker::resume(sessions, all_repos));
        }
    }

    pub(super) fn dispatch_input(&mut self, raw: &str) -> Action {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Action::None;
        }
        self.set_footer_mode(FooterMode::Contextual);

        if let Some(cmd) = trimmed.strip_prefix('!') {
            let cmd = cmd.trim();
            if !cmd.is_empty() {
                return Action::RunLocalShell(cmd.to_owned());
            }
            return Action::None;
        }

        if let Some(mem) = trimmed.strip_prefix('#') {
            if !trimmed.contains('\n') {
                let note = mem.trim();
                if !note.is_empty() {
                    self.overlay_picker = Some(OverlayPicker::memory_save(note.to_owned()));
                }
                return Action::None;
            }
        }

        if let Some(cmd) = parse_slash(trimmed, self.plan_mode) {
            return match cmd {
                SlashCommand::Quit => Action::Quit,
                SlashCommand::SetPlan(v) => Action::SetPlan(v),
                SlashCommand::SetEffort(level) => Action::SetEffort(level),
                SlashCommand::SetModel(m) => Action::SetModel(m),
                SlashCommand::SwitchSession(sid) => Action::SwitchSession(sid),
                SlashCommand::Cancel => Action::Cancel,
                SlashCommand::OpenEditor => Action::OpenEditor,
                SlashCommand::ToggleMouse => Action::ToggleMouse,
                SlashCommand::Steer(text) => {
                    self.transcript.push_steering(text.clone());
                    Action::SendSteer(text)
                }
                SlashCommand::ResolveApproval { id, allow } => Action::ResolveApproval {
                    id,
                    allow,
                    remember: false,
                    note: None,
                },
                SlashCommand::OpenEffortPicker => {
                    self.overlay_picker = Some(OverlayPicker::effort(self.effort.clone()));
                    Action::None
                }
                SlashCommand::OpenResume => {
                    self.open_resume_picker(false);
                    Action::None
                }
                SlashCommand::OpenRewindPicker => {
                    self.open_rewind_picker();
                    Action::None
                }
                SlashCommand::AttachImage(opt_path) => {
                    self.attach_image(opt_path.as_deref());
                    Action::None
                }
                SlashCommand::EvolveSession(focus) => {
                    if self.running {
                        self.flash("Wait for the active turn to finish before running /evolve");
                        Action::None
                    } else {
                        self.transcript.push_notice(NoticeKind::Playbook, "evolve: synthesizing guard/rule proposal from session & papercuts…");
                        let prompt = build_evolve_prompt(std::path::Path::new(&self.repo_raw), focus.as_deref());
                        self.begin_turn(prompt, "Reflecting", None, false)
                    }
                }
                SlashCommand::ClearImages => {
                    self.pending_images.clear();
                    self.flash("Cleared pending images");
                    Action::None
                }
                SlashCommand::ShowMemory => {
                    match read_memory_preview(&self.repo_raw) {
                        Ok(Some(body)) if !body.trim().is_empty() => {
                            self.transcript.push_notice(
                                NoticeKind::Info,
                                "project memory (.twig/preferences.md)",
                            );
                            self.transcript.push_assistant(body);
                        }
                        Ok(Some(_)) => self
                            .transcript
                            .push_notice(NoticeKind::Info, ".twig/preferences.md is empty"),
                        Ok(None) => self.transcript.push_notice(
                            NoticeKind::Info,
                            "no .twig/preferences.md yet — run /memory or /init",
                        ),
                        Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
                    }
                    Action::None
                }
                SlashCommand::ShowStatus => {
                    let msg = format_status_notice(
                        &self.footer_view(None, ""),
                        self.turns_used,
                        self.context_bytes,
                        self.context_max,
                    );
                    self.transcript.push_notice(NoticeKind::Info, msg);
                    Action::None
                }
                SlashCommand::ShowConfig => {
                    match format_config_report() {
                        Ok(msg) => self.transcript.push_notice(NoticeKind::Info, msg),
                        Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
                    }
                    Action::None
                }
                SlashCommand::ToggleExpand => {
                    self.transcript.toggle_expand();
                    Action::None
                }
                SlashCommand::OpenFind(q) => {
                    self.transcript.search_open_with(&q);
                    Action::None
                }
                SlashCommand::OpenLink(opt) => {
                    let resolved = match opt.as_deref() {
                        None => self.active_transcript_mut().resolve_link_ref(None),
                        Some(s) => {
                            let clean = s.trim_matches(['[', ']']);
                            if let Ok(n) = clean.parse::<usize>() {
                                self.active_transcript_mut().resolve_link_ref(Some(n))
                            } else {
                                Some(s.to_owned())
                            }
                        }
                    };
                    match resolved {
                        Some(target) => Action::OpenTarget(target),
                        None => {
                            self.flash("No links found in transcript — pass `/open <url|path:line>`");
                            Action::None
                        }
                    }
                }
                SlashCommand::CopyCode => match self.active_transcript_mut().copy_latest_code_block() {
                    Ok((text, msg)) => {
                        self.flash(msg);
                        Action::CopyCode(text)
                    }
                    Err(e) => {
                        self.flash(e);
                        Action::None
                    }
                },
                SlashCommand::ClearTranscript => {
                    self.active_transcript_mut().clear();
                    Action::None
                }
                SlashCommand::ShowHelp => {
                    self.set_footer_mode(FooterMode::ShortcutOverlay);
                    Action::None
                }
                other => Action::Slash(other),
            };
        }

        if let Some(sub_id) = self.viewing_subagent.clone() {
            if let Some(idx) = self.subagents.iter().position(|s| s.id == sub_id) {
                if self.subagents[idx].status == SubagentStatus::Running {
                    self.composer.set(trimmed);
                    self.flash("Subagent is still running — wait for it to finish or Esc ← main");
                    return Action::None;
                }
                let child_sid = self.subagents[idx]
                    .child_sid
                    .clone()
                    .unwrap_or_else(|| self.subagents[idx].id.clone());
                let role = self.subagents[idx].role.clone();
                let model = self.subagents[idx].model.clone();
                self.subagents[idx].status = SubagentStatus::Running;
                self.subagents[idx].active_turn = true;
                self.subagents[idx].started_at = Instant::now();
                self.subagents[idx].elapsed_secs = None;
                self.subagents[idx].error = None;
                self.subagents[idx].activity = Some("starting…".into());
                let text = trimmed.to_owned();
                if let Some(tr) = self.subagent_transcripts.get_mut(&sub_id) {
                    tr.push_user(text.clone());
                    tr.follow_tail();
                }
                self.flash(format!("Sent message to subagent [{role}]"));
                return Action::SendSubagentTurn {
                    id: sub_id,
                    child_sid,
                    role,
                    model,
                    input: text,
                };
            }
            self.viewing_subagent = None;
        }

        if self.running {
            let text = trimmed.to_owned();
            self.transcript.push_steering(text.clone());
            return Action::SendSteer(text);
        }

        self.begin_turn(trimmed.to_owned(), "Thinking", None, true)
    }

    pub(super) fn handle_slash_io(
        &mut self,
        cmd: SlashCommand,
        terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
        client: &mut ServeClient,
        workers: &LocalWorkers,
    ) -> Result<(), String> {
        match cmd {
            SlashCommand::NewSession => { if self.replace_client(client, None) { self.flash("Started new session"); } }
            SlashCommand::ForkSession => self.send_tracked_rpc(client, "session.fork", json!({}), "Forking session…", PendingRpc::Fork),
            SlashCommand::RewindSession { turns, restore_code, prefill } => {
                self.send_tracked_rpc(client, "session.rewind", json!({"turns": turns, "restore_code": restore_code}), &format!("Rewinding {turns} turn(s)…"), PendingRpc::Rewind { prefill });
            }
            SlashCommand::RenameSession(title) => {
                if self.send_rpc(client, "session.rename", json!({"title": title}), &format!("Renamed session → {title}")).is_some() {
                    self.title = Some(title);
                }
            }
            SlashCommand::SetMinimal(arg) => {
                let (params, label) = match arg.as_deref() {
                    Some("auto") => (json!({"adaptive": true, "minimal": false}), "FreeHand mode: Adaptive (frontier->minimal, mid-tier->structured)"),
                    Some("off") => (json!({"minimal": false, "adaptive": false}), "FreeHand minimal mode: OFF"),
                    _ => (json!({"minimal": true, "adaptive": false}), "FreeHand minimal mode: ON (single-bash + editable transcript.json)"),
                };
                if self.send_rpc(client, "mode.set", params, label).is_some() {
                    self.transcript.push_notice(NoticeKind::Info, label.to_owned());
                }
            }
            SlashCommand::EditContext => {
                let tr_dir = crate::config::paths::state_dir().join("sessions").join("artifacts").join(&self.sid);
                let _ = std::fs::create_dir_all(&tr_dir);
                let tr_path = tr_dir.join("transcript.json");
                if !tr_path.exists() {
                    let rec_path = crate::config::paths::state_dir().join("sessions").join(format!("{}.jsonl", self.sid));
                    crate::runtime::freehand::seed_transcript_from_record(&rec_path, &tr_dir);
                }
                TerminalGuard::suspend();
                let edited = edit_file_in_external_editor(&tr_path);
                TerminalGuard::resume(self.mouse_enabled)?;
                terminal.clear().map_err(|e| e.to_string())?;
                match edited {
                    Ok(lines) => {
                        let _ = self.send_rpc(client, "context.transcript", json!({"action": "set", "from_disk": true}), &format!("Saved transcript.json ({lines} lines)"));
                        self.transcript.push_notice(NoticeKind::Success, format!("updated live transcript.json ({lines} lines)"));
                    }
                    Err(e) => self.flash(format!("Editor failed: {e}")),
                }
            }
            SlashCommand::ArchiveSession => {
                let old_sid = self.sid.clone();
                if self.replace_client(client, None) {
                    match crate::runtime::session::archive_session(&old_sid) {
                        Ok(dst) => {
                            let short: String = old_sid.chars().take(10).collect();
                            self.flash(format!("Archived {short}"));
                            self.transcript.push_notice(
                                NoticeKind::Success,
                                format!("archived session → {dst}"),
                            );
                        }
                        Err(e) => self.transcript.push_notice(NoticeKind::Warn, e),
                    }
                }
            }
            SlashCommand::OpenModelPicker => { self.flash("Fetching models from magpie…"); workers.spawn_models(); }
            SlashCommand::UndoEdit => self.send_tracked_rpc(client, "edit.undo", json!({}), "Reverting last edit…", PendingRpc::Undo),
            SlashCommand::SwitchAgent(target) => match target.as_deref() {
                Some("main" | "parent" | "root") => {
                    self.viewing_subagent = None;
                    self.flash("Returned to main session");
                }
                Some(q) => {
                    let found = self
                        .subagents
                        .iter()
                        .rev()
                        .find(|s| {
                            s.id == q
                                || s.child_sid.as_deref() == Some(q)
                                || s.role.eq_ignore_ascii_case(q)
                        })
                        .map(|s| s.id.clone());
                    if let Some(id) = found {
                        self.viewing_subagent = Some(id);
                    } else {
                        self.flash(format!("No subagent matching `{q}`"));
                    }
                }
                None => {
                    if self.subagents.is_empty() {
                        self.transcript.push_notice(
                            NoticeKind::Info,
                            "no subagents in this session yet (press Ctrl+T for tasks)",
                        );
                    } else if self.subagents.len() == 1 {
                        if self.viewing_subagent.is_some() {
                            self.viewing_subagent = None;
                            self.flash("Returned to main session");
                        } else {
                            self.viewing_subagent = Some(self.subagents[0].id.clone());
                        }
                    } else {
                        self.overlay_picker = Some(OverlayPicker::tasks(
                            self.subagents.clone(),
                            self.cached_tasks.clone(),
                        ));
                    }
                }
            },
            SlashCommand::ListTasks { open_drawer } => {
                self.send_tracked_rpc(client, "tasks.list", json!({}), if open_drawer { "" } else { "Listing background tasks…" }, PendingRpc::Tasks { open_drawer });
            }
            SlashCommand::CancelTask(task_id) => {
                self.send_tracked_rpc(client, "tasks.cancel", json!({"id": task_id}), &format!("Cancelled background task {task_id}"), PendingRpc::Tasks { open_drawer: true });
            }
            SlashCommand::ManageSkills { action, name, project } => {
                self.send_tracked_rpc(client, "skill.manage", json!({"action": action, "name": name, "project": project}), &format!("Skills: {action}…"), PendingRpc::Skills);
            }
            SlashCommand::ManageMcp { action, server } => {
                let flash_msg = match action.as_str() {
                    "init_rea" => {
                        "Registering `rea` MCP in .twig/mcp.json (disabled by default)…".to_owned()
                    }
                    "enable" | "disable" => format!(
                        "{} MCP server `{}`…",
                        if action == "enable" {
                            "Enabling"
                        } else {
                            "Disabling"
                        },
                        server.as_deref().unwrap_or("")
                    ),
                    _ => "Checking MCP servers…".to_owned(),
                };
                self.send_tracked_rpc(
                    client,
                    "mcp.list",
                    json!({"action": action, "server": server}),
                    &flash_msg,
                    PendingRpc::Mcp,
                );
            }
            SlashCommand::Blackboard { action, fact } => {
                self.send_tracked_rpc(
                    client,
                    "blackboard",
                    json!({"action": action, "fact": fact}),
                    "",
                    PendingRpc::Blackboard,
                );
            }
            SlashCommand::RunRci(sub) => match format_rci_slash(&self.repo_raw, &sub) {
                Ok((distilled, notice, body)) => {
                    if distilled {
                        self.flash(&notice);
                        self.transcript.push_notice(NoticeKind::Success, notice);
                    } else if sub == "harvest" {
                        self.transcript.push_notice(NoticeKind::Playbook, notice);
                    } else {
                        self.transcript.push_notice(NoticeKind::Info, notice);
                    }
                    if let Some(md) = body {
                        self.transcript.push_assistant(md);
                    }
                }
                Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
            },
            SlashCommand::CompactNow => {
                self.send_rpc(client, "session.compact", json!({}), "Compacting context…");
            }
            SlashCommand::VerifySession => {
                self.send_tracked_rpc(
                    client,
                    "session.verify",
                    json!({}),
                    "Verifying session hash chain…",
                    PendingRpc::Verify,
                );
            }
            SlashCommand::EditMemory => match ensure_memory_file(&self.repo_raw) {
                Ok((path, created)) => {
                    TerminalGuard::suspend();
                    let edited = edit_file_in_external_editor(&path);
                    TerminalGuard::resume(self.mouse_enabled)?;
                    terminal.clear().map_err(|e| e.to_string())?;
                    match edited {
                        Ok(lines) => {
                            let verb = if created { "Created" } else { "Saved" };
                            let msg = format!(
                                "{verb} .twig/preferences.md ({lines} lines) — auto-loaded on next turn"
                            );
                            self.flash(&msg);
                            self.transcript.push_notice(NoticeKind::Success, msg);
                        }
                        Err(e) => self.flash(format!("Editor failed: {e}")),
                    }
                }
                Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
            },
            SlashCommand::InitProject => match init_project_files(&self.repo_raw) {
                Ok((created, existing)) => {
                    self.flash("Initialized .twig/");
                    self.transcript
                        .push_notice(NoticeKind::Success, format_init_report(&created, &existing));
                }
                Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
            },
            SlashCommand::RunDoctor => {
                self.flash("Running twig doctor…");
                workers.spawn_doctor(self.repo_raw.clone());
            }
            SlashCommand::ExportTranscript(custom) => {
                let md = self.transcript.export_markdown(
                    &self.sid,
                    self.title.as_deref(),
                    &self.model,
                    &self.repo_path,
                );
                match write_export_file(&self.repo_raw, &self.sid, custom.as_deref(), &md) {
                    Ok(pretty) => {
                        self.flash("Exported transcript to Markdown");
                        self.transcript.push_notice(
                            NoticeKind::Success,
                            format!("exported transcript ({} bytes) → {pretty}", md.len()),
                        );
                    }
                    Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
                }
            }
            SlashCommand::RunDiff => match run_git_diff(&self.repo_raw) {
                Ok(diff) if diff.trim().is_empty() => {
                    self.transcript
                        .push_notice(NoticeKind::Info, "working tree clean — no diff");
                }
                Ok(diff) => {
                    let id = format!("diff-{}", self.next_local_id);
                    self.next_local_id += 1;
                    self.transcript.push_tool_snapshot(
                        id,
                        "diff".into(),
                        "git diff".into(),
                        "local".into(),
                        diff,
                        Some(0),
                    );
                }
                Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
            },
            SlashCommand::RunReview { fix } => {
                if fix && self.running {
                    self.flash("Wait for the active turn to finish before running /review --fix");
                    return Ok(());
                }
                if fix {
                    let _ = self.exit_readonly_for_code(client);
                    self.auto_review = AutoReviewState::Reviewing { fixes_left: 2 };
                    self.transcript.push_notice(
                        NoticeKind::Playbook,
                        "starting blocker-gated review (--fix: max 2 repair rounds; suggestions ignored)…",
                    );
                } else {
                    self.auto_review = AutoReviewState::Idle;
                    self.transcript.push_notice(
                        NoticeKind::Playbook,
                        "starting independent read-only review on current git diff…",
                    );
                }
                self.transcript.follow_tail();
                workers.spawn_review(self.repo_raw.clone(), fix);
            }
            SlashCommand::RunGoal(goal) => {
                if goal.trim().is_empty() {
                    self.transcript.push_notice(
                        NoticeKind::Info,
                        "usage: `/goal <objective>` — runs autonomous closed-loop execution + blocker-gated review",
                    );
                    return Ok(());
                }
                if self.running {
                    self.flash("Wait for the active turn to finish before running /goal");
                    return Ok(());
                }
                let code_model = self.exit_readonly_for_code(client);
                self.auto_review = AutoReviewState::AwaitTurnEnd { fixes_left: 2 };
                self.transcript.push_notice(
                    NoticeKind::Playbook,
                    format!(
                        "goal started → autonomous convergence + blocker-gated review (`{code_model}`)"
                    ),
                );
                let act = self.begin_turn(build_goal_prompt(&goal), "Goal", Some("code"), true);
                let _ = self.handle_action(act, terminal, client, workers)?;
            }
            SlashCommand::RunWalkthrough(target) => {
                let msg = match target.as_deref() {
                    Some(t) => format!("generating architecture walkthrough for `{t}`…"),
                    None => "generating structured change walkthrough from git diff…".into(),
                };
                self.transcript.push_notice(NoticeKind::Playbook, msg);
                self.transcript.follow_tail();
                workers.spawn_walkthrough(self.repo_raw.clone(), target);
            }
            SlashCommand::DualPlan(goal) => {
                self.transcript.push_notice(
                    NoticeKind::Playbook,
                    format!("running blind dual-plan (`plan` x `advisor`) - {goal}"),
                );
                self.transcript.follow_tail();
                workers.spawn_dual_plan(self.repo_raw.clone(), goal);
            }
            SlashCommand::SideQuestion(q) => {
                self.btw_card = Some(BtwCard {
                    question: q.clone(),
                    answer: None,
                });
                self.send_tracked_rpc(
                    client,
                    "session.btw",
                    json!({"question": q}),
                    "",
                    PendingRpc::Btw,
                );
            }
            SlashCommand::ExecutePlan(extra) => {
                if self.running {
                    self.flash("Wait for the active turn to finish before running /go");
                    return Ok(());
                }
                let code_model = self.exit_readonly_for_code(client);
                let prompt = match extra {
                    Some(note) => format!(
                        "Proceed to implement the agreed plan above step-by-step, then run relevant tests/lints to verify.\nAdditional instructions: {note}"
                    ),
                    None => "Proceed to implement the agreed plan above step-by-step, then run relevant tests/lints to verify.".to_owned(),
                };
                self.transcript.push_notice(
                    NoticeKind::Playbook,
                    format!("handoff `/go` → write access enabled · executing with `{code_model}`"),
                );
                let act = self.begin_turn(prompt, "Implementing", Some("code"), true);
                let _ = self.handle_action(act, terminal, client, workers)?;
            }
            SlashCommand::CommitChanges(hint) => {
                self.send_tracked_rpc(
                    client,
                    "git.commit",
                    json!({"hint": hint}),
                    "Generating commit message & committing…",
                    PendingRpc::Commit,
                );
            }
            SlashCommand::CreatePr(arg) => {
                self.send_tracked_rpc(
                    client,
                    "git.pr",
                    json!({"arg": arg}),
                    "Committing, pushing & opening Pull Request…",
                    PendingRpc::Pr,
                );
            }
            SlashCommand::StewardPr(arg) => {
                self.send_tracked_rpc(
                    client,
                    "git.steward",
                    json!({"arg": arg}),
                    "Inspecting PR checks, comments & push budget…",
                    PendingRpc::Steward,
                );
            }
            SlashCommand::ManageWorktree(arg) => {
                let flash = match arg.as_deref() {
                    None | Some("list") => "Listing git worktrees…".to_owned(),
                    Some("back" | "main") => "Handing session back to primary checkout…".to_owned(),
                    Some(name) => format!("Live handoff to isolated worktree `{name}`…"),
                };
                self.send_tracked_rpc(
                    client,
                    "git.worktree",
                    json!({"arg": arg}),
                    &flash,
                    PendingRpc::Worktree,
                );
            }
            SlashCommand::QueueFollowUp(arg) => match arg.as_deref() {
                None | Some("list") => {
                    if self.queued_turns.is_empty() {
                        self.transcript.push_notice(
                            NoticeKind::Info,
                            "follow-up queue is empty — press Alt+Enter while running or `/queue <prompt>`",
                        );
                    } else {
                        let rows: Vec<String> = self
                            .queued_turns
                            .iter()
                            .enumerate()
                            .map(|(i, p)| format!("  {}. {p}", i + 1))
                            .collect();
                        self.transcript
                            .push_notice(NoticeKind::Playbook, "queued follow-up prompts");
                        self.transcript
                            .push_assistant(format!("```text\n{}\n```", rows.join("\n")));
                    }
                }
                Some("clear") => {
                    let n = self.queued_turns.len();
                    self.queued_turns.clear();
                    self.flash(format!("Cleared {n} queued follow-up(s)"));
                }
                Some(prompt) => {
                    if !self.running {
                        let act = self.dispatch_input(prompt);
                        let _ = self.handle_action(act, terminal, client, workers)?;
                    } else {
                        self.queued_turns.push_back(prompt.to_owned());
                        let n = self.queued_turns.len();
                        self.flash(format!("Queued follow-up #{n}"));
                        self.transcript.push_notice(
                            NoticeKind::Info,
                            format!("queued next #{n}: {prompt}"),
                        );
                    }
                }
            },
            SlashCommand::ApplySession(sid) => {
                self.send_tracked_rpc(
                    client,
                    "session.apply",
                    json!({"sid": sid}),
                    &format!("Applying patch from {sid}…"),
                    PendingRpc::Apply,
                );
            }
            SlashCommand::GcSessions => {
                match crate::runtime::session::gc_sessions_and_subagents() {
                    Ok((wt, empty)) => {
                        let msg = format!(
                            "gc: removed {wt} clean subagent worktree(s) and {empty} empty session file(s)"
                        );
                        self.flash(&msg);
                        self.transcript.push_notice(NoticeKind::Success, msg);
                    }
                    Err(e) => self.transcript.push_notice(NoticeKind::Error, e),
                }
            }
            SlashCommand::ShowRoles => {
                self.send_tracked_rpc(
                    client,
                    "roles.get",
                    json!({}),
                    "Checking role routing…",
                    PendingRpc::Roles,
                );
            }
            SlashCommand::ResetRoles => {
                self.send_tracked_rpc(
                    client,
                    "roles.set",
                    json!({"action": "reset"}),
                    "Resetting role routing…",
                    PendingRpc::Roles,
                );
            }
            SlashCommand::SetRole {
                role,
                model,
                effort,
            } => {
                self.send_tracked_rpc(
                    client,
                    "roles.set",
                    json!({"role": role, "model": model, "effort": effort}),
                    &format!("Updating role `{role}`…"),
                    PendingRpc::Roles,
                );
            }
            SlashCommand::SetOperator(opt) => {
                let next = opt.unwrap_or(!self.operator_mode);
                if self
                    .send_rpc(client, "mode.operator", json!({"enabled": next}), "")
                    .is_some()
                {
                    self.operator_mode = next;
                    let msg = if next {
                        "Operator mode ON (Agent-as-Memory orchestration active)"
                    } else {
                        "Operator mode OFF"
                    };
                    self.flash(msg);
                    self.transcript.push_notice(NoticeKind::Playbook, msg);
                }
            }
            SlashCommand::SetStudy { enabled, target } => {
                let next = enabled.unwrap_or(!self.study_mode);
                if self
                    .send_rpc(client, "mode.study", json!({"enabled": next}), "")
                    .is_some()
                {
                    self.study_mode = next;
                }
                if let Some(goal) = target {
                    if self.running {
                        self.flash("Wait for the active turn to finish before running /study");
                        return Ok(());
                    }
                    let role = if self.plan_mode { "plan" } else { "code" };
                    self.transcript.push_notice(
                        NoticeKind::Playbook,
                        format!("REA Study mode ON · studying `{goal}`"),
                    );
                    let act =
                        self.begin_turn(build_study_prompt(&goal), "Studying", Some(role), true);
                    let _ = self.handle_action(act, terminal, client, workers)?;
                } else {
                    let msg = if next {
                        "REA Study mode ON (Observed/Derived/Inferred/Unknown provenance active · `/study off` disables)"
                    } else {
                        "REA Study mode OFF (zero prompt overhead)"
                    };
                    self.flash(msg);
                    self.transcript.push_notice(NoticeKind::Playbook, msg);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn exit_readonly_for_code(&mut self, client: &mut ServeClient) -> String {
        if self.plan_mode {
            let _ = client.send("mode.set", json!({"plan": false}));
            self.plan_mode = false;
        }
        if self.study_mode {
            let _ = client.send("mode.study", json!({"enabled": false}));
            self.study_mode = false;
        }
        let code_model = crate::llm::Provider::new().roles().get("code").to_owned();
        self.model = code_model.clone();
        code_model
    }
}
