//! Agent session runtime: JSON-RPC daemon, turn execution, policy, guard,
//! context compaction, playbooks/skills, subagents, and terminal client.

pub mod blackboard;
pub mod bot;
pub mod cli_ext;
pub mod context;
pub mod freehand;
pub(crate) mod git_ops;
pub mod guard;
pub mod guidance;
pub mod mcp;
pub mod policy;
pub(crate) mod repo_map;
mod rpc;
pub mod schema;
pub mod session;
pub(crate) mod steward;
pub mod subagent;
pub mod tasks;
pub mod tools;
pub mod turn;
pub mod workflows;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};

use self::context::Context;
use self::git_ops::capture_worktree_snapshot;
use self::guard::Guard;
use self::guidance::{inject_playbook, route, Playbook, SkillStore};
use self::policy::{Policy, Tier};
use self::session::{
    append_repo_instructions, detect_model_family, load_child_threads, load_session_patch,
    notify_herdr, recover_session, RESOLVED_UNKNOWN_MSG,
};
use self::tools::Tools;
use self::turn::{execute_recorded_call, run_turn_live, ExecEnv, TurnCtx};
use crate::config::HarnessConfig;
use crate::control::Control;
use crate::exec::{run_check, Check};
use crate::llm::{Llm, ToolCall};
use crate::record::{Lease, Record};
use crate::verify::{gate, Candidate};

fn strip_transient_reminders(messages: &mut Vec<Value>) {
    messages.retain(|m| {
        !(m["role"] == "system"
            && m["content"]
                .as_str()
                .is_some_and(|s| s.trim_start().starts_with("<system-reminder>")))
    });
}

pub struct Daemon<'a> {
    llm: &'a dyn Llm,
    worktree: PathBuf,
    runs_dir: PathBuf,
    record: Record,
    guard: Guard,
    system: String,
    tools: Tools,
    policy: Policy,
    messages: Vec<Value>,
    audit: Vec<Value>,
    /// T2 calls waiting on a human. The only place the harness ever waits.
    pending: Vec<Value>,
    /// Unstarted tool calls remaining after a non-interactive mid-batch pause.
    deferred_calls: Vec<(ToolCall, Tier)>,
    journal: Option<PathBuf>,
    candidate: Option<Candidate>,
    min_branch: f64,
    branch_coverage: Option<f64>,
    max_verify_rounds: u32,
    playbooks: Vec<Playbook>,
    control: Arc<Control>,
    interactive: bool,
    _lease: Lease,
    context: Context,
    check: Option<Check>,
    check_on_change: Option<Check>,
    stop_hook: Option<Check>,
    model_override: Option<String>,
    effort: Option<String>,
    title: Option<String>,
    plan_mode: bool,
    operator_mode: bool,
    study_mode: bool,
    adaptive_minimal: bool,
    had_checkpoint: bool,
    snapshots: Vec<String>,
    frozen_system: Option<(String, String)>,
    cache_warm_state: Option<(std::time::Instant, std::time::Instant, String)>,
    todos: Vec<Value>,
    spent_usd: f64,
    max_budget_usd: Option<f64>,
}

impl<'a> Daemon<'a> {
    pub fn new(
        llm: &'a dyn Llm,
        worktree: impl Into<PathBuf>,
        runs_dir: impl Into<PathBuf>,
        sid: impl Into<String>,
        cfg: &HarnessConfig,
    ) -> Result<Self, String> {
        let worktree: PathBuf = worktree.into();
        let runs_dir: PathBuf = runs_dir.into();
        let sid = sid.into();
        if !crate::config::paths::valid_session(&sid) {
            return Err(format!("invalid session id {sid:?}"));
        }
        let lease = Lease::acquire(&runs_dir.join(format!("{sid}.lock"))).map_err(|e| e.to_string())?;
        let task_file = worktree.join(".twig/project.json");
        let project: Value = if task_file.exists() {
            serde_json::from_str(&std::fs::read_to_string(&task_file).map_err(|e| e.to_string())?)
                .map_err(|e| format!("project config: {e}"))?
        } else {
            json!({})
        };
        let default_check = match project.get("check") {
            Some(Value::String(cmd)) if !cmd.trim().is_empty() => Some(Check { command: cmd.trim().to_owned(), timeout_ms: 120_000, max_output_bytes: 1_048_576 }),
            Some(c) if c.is_object() => Some(serde_json::from_value(c.clone()).map_err(|e| format!("project check: {e}"))?),
            _ => None,
        };
        let check_on_change = match project.get("check_on_change") {
            Some(Value::String(cmd)) if !cmd.trim().is_empty() => Some(Check {
                command: cmd.trim().to_owned(),
                timeout_ms: 120_000,
                max_output_bytes: 1_048_576,
            }),
            Some(obj) if obj.is_object() => Some(serde_json::from_value(obj.clone()).map_err(|e| format!("project check_on_change: {e}"))?),
            _ => None,
        };
        let stop_hook = match project.get("stop_hook") {
            Some(Value::String(cmd)) if !cmd.trim().is_empty() => Some(Check {
                command: cmd.trim().to_owned(),
                timeout_ms: 30_000,
                max_output_bytes: 32_768,
            }),
            Some(obj) if obj.is_object() => Some(serde_json::from_value(obj.clone()).map_err(|e| format!("project stop_hook: {e}"))?),
            _ => None,
        };
        let max_budget_usd = std::env::var("TWIG_MAX_BUDGET_USD")
            .ok()
            .and_then(|s| s.trim().parse::<f64>().ok())
            .or_else(|| project.get("max_budget_usd").and_then(Value::as_f64))
            .filter(|&v| v > 0.0 && v.is_finite());
        let (record, rows) =
            Record::open_with_rows(runs_dir.join(format!("{sid}.jsonl")), sid.clone())
                .map_err(|e| e.to_string())?;
        let spent_usd: f64 = rows
            .iter()
            .filter(|r| r["kind"] == "model.reply")
            .map(|r| crate::llm::estimate_call_usd(r["model"].as_str().unwrap_or(""), &crate::llm::Usage::parse(&r["usage"])))
            .sum();
        let recovered = recover_session(&rows, default_check);
        let guard =
            Guard::new(&worktree, cfg.max_turns, cfg.stall_turns, 3).ignoring([runs_dir.clone()]);
        let mut context = Context::new(cfg.context_max_bytes, runs_dir.join("artifacts")).with_microcompact(cfg.microcompact_recent_tools, cfg.microcompact_min_bytes, cfg.microcompact_target_pct);
        for c in recovered.constraints {
            context.add_constraint(c);
        }
        let policy = Policy::new();
        policy.load_persisted(&worktree);
        for pat in &recovered.allowed_patterns {
            policy.allow_for_session(pat);
        }
        let mut tools =
            Tools::with_config(&worktree, cfg).with_session_context(runs_dir.join("artifacts"), &sid);
        tools.restore_read_stamps(&rows);
        if let Some(pins) = rows.iter().rev().find(|r| r["kind"] == "context.pins").and_then(|r| r["files"].as_array()) {
            tools.set_pinned_files(pins.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect());
        }
        let _ = tools.configure_mode(recovered.plan_mode, recovered.gate_edits);
        llm.set_workdir(&worktree);
        if std::env::var_os("TWIG_MAX_TOKENS").is_none() { llm.set_max_tokens(cfg.max_tokens); }
        let initial_effort = std::env::var("TWIG_EFFORT")
            .ok()
            .and_then(|v| crate::llm::normalize_effort(&v).ok())
            .unwrap_or_else(|| {
                if recovered.has_saved_effort {
                    recovered.saved_effort.clone()
                } else {
                    llm.effort()
                }
            });
        if initial_effort != llm.effort() {
            llm.set_effort(initial_effort.as_deref());
        }

        Ok(Self {
            llm,
            _lease: lease,
            context,
            check: recovered.check,
            check_on_change,
            stop_hook,
            model_override: None,
            effort: initial_effort,
            title: recovered.title,
            plan_mode: recovered.plan_mode,
            operator_mode: recovered.operator_mode,
            study_mode: recovered.study_mode,
            adaptive_minimal: std::env::var("TWIG_ADAPTIVE_HARNESS").ok().as_deref() == Some("1"),
            had_checkpoint: recovered.had_checkpoint,
            snapshots: recovered.snapshots,
            frozen_system: None,
            cache_warm_state: None,
            todos: recovered.todos,
            spent_usd,
            max_budget_usd,
            tools,
            system: cfg.system.clone(),
            worktree,
            runs_dir,
            record,
            guard,
            policy,
            messages: recovered.messages,
            audit: Vec::new(),
            pending: recovered.pending,
            deferred_calls: Vec::new(),
            journal: None,
            candidate: None,
            min_branch: 0.0,
            branch_coverage: None,
            max_verify_rounds: 2,
            playbooks: Playbook::builtin(),
            control: Default::default(),
            interactive: false,
        })
    }

    pub fn with_control(mut self, control: Arc<Control>) -> Self {
        self.control = control;
        self
    }

    pub fn record_path(&self) -> &std::path::Path {
        self.record.path()
    }

    pub fn sid(&self) -> String {
        self.record.path().file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }

    fn ensure_session_meta(&mut self, role: &str, model: &str) -> Result<(), String> {
        if !self.record.is_empty() {
            return Ok(());
        }
        let canon = self
            .worktree
            .canonicalize()
            .unwrap_or_else(|_| self.worktree.clone());
        let branch = std::process::Command::new("git")
            .arg("-C")
            .arg(&canon)
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|s| !s.is_empty());
        let parent_sid = std::env::var("TWIG_PARENT_SID").ok().filter(|s| !s.is_empty());
        self.record
            .append(
                "session.meta",
                json!({
                    "worktree": canon.display().to_string(),
                    "branch": branch,
                    "parent_sid": parent_sid,
                    "role": role,
                    "model": model,
                }),
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn frozen_system_for(&mut self, model: &str) -> String {
        let min = self.tools.is_minimal_mode();
        let fam_key = format!("{}:{min}", detect_model_family(model).unwrap_or("default"));
        if let Some((ref cached_key, ref prompt)) = self.frozen_system {
            if cached_key == &fam_key {
                return prompt.clone();
            }
        }
        let system = if min {
            let td = self.tools.transcript_dir();
            freehand::build_pure_freehand_system_prompt(&self.worktree, model, td.as_deref(), self.tools.mcp_server_names().as_deref())
        } else {
            let mut s = self.system.clone();
            append_repo_instructions(&self.worktree, model, &mut s);
            s.push_str(&self.tools.static_system_addendum());
            s
        };
        self.frozen_system = Some((fam_key, system.clone()));
        system
    }

    fn drain_deferred_calls(&mut self, emit: &mut dyn FnMut(Value)) -> Result<(), String> {
        let remaining = std::mem::take(&mut self.deferred_calls);
        let mut iter = remaining.into_iter();
        while let Some((call, tier)) = iter.next() {
            if tier == Tier::Deny {
                self.record
                    .append(
                        "approval.requested",
                        json!({"id": call.id, "name": call.name, "args": call.args, "paused": !self.interactive}),
                    )
                    .map_err(|e| e.to_string())?;
                let ev = json!({
                    "ev": "approval.requested",
                    "id": call.id,
                    "name": call.name,
                    "args": call.args
                });
                self.pending.push(ev.clone());
                emit(ev);
                self.deferred_calls = iter.collect();
                break;
            }
            let audit = &mut self.audit;
            let mut sink = |c: &ToolCall, out: &str| {
                audit.push(json!({"id": c.id, "args": c.args, "bytes": out.len()}));
            };
            execute_recorded_call(
                ExecEnv {
                    tools: &mut self.tools,
                    guard: &mut self.guard,
                    record: &mut self.record,
                    messages: &mut self.messages,
                    control: &self.control,
                },
                &call,
                tier,
                &mut sink,
                emit,
            )?;
        }
        Ok(())
    }

    pub fn dispatch(
        &mut self,
        method: &str,
        params: &Value,
        emit: &mut dyn FnMut(Value),
    ) -> Result<Value, String> {
        match method {
            "ping" => {
                let model = self
                    .model_override
                    .clone()
                    .unwrap_or_else(|| self.llm.roles().get("code").to_string());
                Ok(json!({
                    "pong": true,
                    "sid": self.sid(),
                    "model": model,
                    "effort": self.effort,
                    "title": self.title,
                    "plan": self.plan_mode,
                    "gate_edits": self.tools.gates_edits(),
                    "operator": self.operator_mode,
                    "read_only": self.tools.is_read_only(),
                    "context_bytes": self.context.used_bytes(&self.messages),
                    "context_max": self.context.max_bytes(),
                    "running_tasks": self.tools.running_tasks_count(),
                    "env_summary": self.tools.env_summary(),
                }))
            }

            "session.history" => {
                let model = self
                    .model_override
                    .clone()
                    .unwrap_or_else(|| self.llm.roles().get("code").to_string());
                let turns = self
                    .messages
                    .iter()
                    .filter(|m| m["role"] == "assistant")
                    .count();
                let playbooks: Vec<Value> = self
                    .playbooks
                    .iter()
                    .map(|p| json!({"name": p.name, "when": p.when, "steps": p.steps}))
                    .collect();
                Ok(json!({
                    "sid": self.sid(),
                    "title": self.title,
                    "model": model,
                    "effort": self.effort,
                    "plan": self.plan_mode,
                    "gate_edits": self.tools.gates_edits(),
                    "operator": self.operator_mode,
                    "study": self.study_mode,
                    "read_only": self.tools.is_read_only(),
                    "turns": turns,
                    "messages": self.messages,
                    "todos": self.todos,
                    "child_threads": load_child_threads(&self.sid(), Some(&self.runs_dir.join("subagents"))),
                    "pending": self.pending,
                    "context_bytes": self.context.used_bytes(&self.messages),
                    "context_max": self.context.max_bytes(),
                    "playbooks": playbooks,
                    "skills": self.tools.skill_metadata(),
                    "env_summary": self.tools.env_summary(),
                }))
            }

            "session.rename" => {
                let title = params
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("session.rename requires nonempty title")?
                    .to_owned();
                self.title = Some(title.clone());
                self.record
                    .append("session.renamed", json!({"title": title}))
                    .map_err(|e| e.to_string())?;
                Ok(json!({"title": title}))
            }

            "session.compact" => {
                let model = self
                    .model_override
                    .clone()
                    .unwrap_or_else(|| self.llm.roles().get("code").to_string());
                let (sys, ts) = (self.frozen_system_for(&model), self.tools.schema());
                match self.context.compact_with_prefix(&mut self.messages, self.llm, &model, Some(&sys), Some(&ts), true)? {
                    Some(compaction) => {
                        self.record
                            .append("context.compacted", json!({"compaction": compaction}))
                            .map_err(|e| e.to_string())?;
                        self.record
                            .append("messages.checkpoint", json!({"messages": self.messages}))
                            .map_err(|e| e.to_string())?;
                        emit(json!({"ev": "context.compacted", "compaction": compaction}));
                        Ok(json!({
                            "compacted": true,
                            "compaction": compaction,
                            "context_bytes": self.context.used_bytes(&self.messages),
                            "context_max": self.context.max_bytes(),
                        }))
                    }
                    None => Ok(json!({
                        "compacted": false,
                        "context_bytes": self.context.used_bytes(&self.messages),
                        "context_max": self.context.max_bytes(),
                    })),
                }
            }

            "model.set" => {
                let requested = params.get("model").and_then(Value::as_str).map(str::trim).unwrap_or("");
                self.model_override = (!requested.is_empty() && requested != "reset" && requested != "default").then(|| requested.to_owned());
                let _ = crate::llm::Provider::apply_config(crate::llm::ConfigOp::SaveModel(
                    self.model_override.as_deref(),
                ));
                let active = self.model_override.clone().unwrap_or_else(|| self.llm.roles().get("code").to_string());
                let env_override = std::env::var_os("TWIG_MODEL").is_some() || std::env::var_os("TWIG_ROLES").is_some();
                self.frozen_system = None;
                Ok(json!({"model": active, "env_override": env_override}))
            }

            "roles.get" => crate::llm::Provider::apply_config(crate::llm::ConfigOp::RolesReport),

            "roles.set" => {
                let action = params.get("action").and_then(Value::as_str).unwrap_or("set");
                let res = if action == "reset" {
                    crate::llm::Provider::apply_config(crate::llm::ConfigOp::ResetRoles)?
                } else {
                    let role = params
                        .get("role")
                        .and_then(Value::as_str)
                        .ok_or("roles.set requires `role`")?;
                    crate::llm::Provider::apply_config(crate::llm::ConfigOp::SetRole {
                        role,
                        model: params.get("model").and_then(Value::as_str),
                        effort: params.get("effort").and_then(Value::as_str),
                    })?
                };
                self.frozen_system = None;
                Ok(res)
            }

            "mode.operator" => {
                let next = params
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.operator_mode);
                self.operator_mode = next;
                strip_transient_reminders(&mut self.messages);
                self.record
                    .append("operator.changed", json!({"enabled": next}))
                    .map_err(|e| e.to_string())?;
                emit(json!({"ev": "operator.changed", "enabled": next}));
                Ok(json!({"operator": next}))
            }

            "mode.study" => {
                let next = params
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(!self.study_mode);
                self.study_mode = next;
                strip_transient_reminders(&mut self.messages);
                self.record
                    .append("study.changed", json!({"enabled": next}))
                    .map_err(|e| e.to_string())?;
                emit(json!({"ev": "study.changed", "enabled": next}));
                Ok(json!({"study": next}))
            }

            "session.btw" => {
                let question = params
                    .get("question")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("session.btw requires a non-empty question")?;
                let default_role = if self.plan_mode { "plan" } else { "code" };
                let model = self
                    .model_override
                    .clone()
                    .unwrap_or_else(|| self.llm.roles().get(default_role).to_string());
                let system = self.frozen_system_for(&model);
                let mut ephemeral = self.messages.clone();
                ephemeral.push(json!({
                    "role": "user",
                    "content": format!(
                        "[Ephemeral side question (/btw) — answer concisely using current session context. Do NOT propose unrequested edits; this Q&A will not be saved to history.]\n{question}"
                    )
                }));
                let reply = self.llm.complete(&model, &system, &ephemeral, None)?;
                Ok(json!({
                    "question": question,
                    "answer": reply.text,
                    "model": model,
                    "usage": reply.usage,
                }))
            }

            "session.apply" => {
                let sid = params
                    .get("sid")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("session.apply requires a non-empty `sid`")?;
                let artifacts = self.runs_dir.join("artifacts");
                let patch = load_session_patch(sid, Some(&artifacts))?;
                let summary = self
                    .tools
                    .apply_git_patch(&patch, &format!("session:{sid}"))?;
                self.record
                    .append("session.applied", json!({"sid": sid, "summary": summary}))
                    .map_err(|e| e.to_string())?;
                Ok(json!({"sid": sid, "summary": summary}))
            }

            "effort.set" => {
                let raw = params.get("effort").and_then(Value::as_str).unwrap_or("");
                let next = crate::llm::normalize_effort(raw)?;
                self.effort = next.clone();
                self.llm.set_effort(next.as_deref());
                let _ = crate::llm::Provider::apply_config(crate::llm::ConfigOp::SaveEffort(
                    next.as_deref(),
                ));
                self.record
                    .append("effort.changed", json!({"effort": next}))
                    .map_err(|e| e.to_string())?;
                Ok(json!({"effort": self.effort}))
            }

            "session.fork" => {
                let new_sid = crate::config::paths::session_id();
                let mut forked =
                    Record::open(self.runs_dir.join(format!("{new_sid}.jsonl")), new_sid.clone())
                        .map_err(|e| e.to_string())?;
                let canon = self
                    .worktree
                    .canonicalize()
                    .unwrap_or_else(|_| self.worktree.clone());
                let model = self
                    .model_override
                    .clone()
                    .unwrap_or_else(|| self.llm.roles().get("code").to_string());
                let fork_slice: &[Value] = if let Some(upto) =
                    params.get("upto_user_turn").and_then(Value::as_u64)
                {
                    let u_idxs: Vec<usize> = self
                        .messages
                        .iter()
                        .enumerate()
                        .filter_map(|(i, m)| (m["role"] == "user" && !session::is_synthetic_user_msg(m)).then_some(i))
                        .collect();
                    let cut = u_idxs
                        .get(upto as usize + 1)
                        .copied()
                        .unwrap_or(self.messages.len());
                    &self.messages[..cut]
                } else {
                    &self.messages
                };
                forked
                    .append(
                        "session.meta",
                        json!({
                            "worktree": canon.display().to_string(),
                            "parent_sid": self.sid(),
                            "role": "code",
                            "model": model,
                        }),
                    )
                    .map_err(|e| e.to_string())?;
                forked
                    .append("session.forked", json!({"from": self.sid()}))
                    .map_err(|e| e.to_string())?;
                if let Some(title) = &self.title {
                    forked
                        .append("session.renamed", json!({"title": format!("{title} (fork)")}))
                        .map_err(|e| e.to_string())?;
                }
                if self.plan_mode || self.tools.gates_edits() {
                    forked
                        .append(
                            "mode.changed",
                            json!({"plan": self.plan_mode, "gate_edits": self.tools.gates_edits()}),
                        )
                        .map_err(|e| e.to_string())?;
                }
                if self.effort.is_some() {
                    forked
                        .append("effort.changed", json!({"effort": self.effort}))
                        .map_err(|e| e.to_string())?;
                }
                if !self.todos.is_empty() {
                    forked
                        .append("todo.updated", json!({"items": self.todos}))
                        .map_err(|e| e.to_string())?;
                }
                forked
                    .append("messages.checkpoint", json!({"messages": fork_slice}))
                    .map_err(|e| e.to_string())?;
                Ok(json!({"sid": new_sid, "messages": fork_slice.len()}))
            }

            "cache.keepalive" => {
                let Some((user_at, touch_at, model)) = self.cache_warm_state.clone() else {
                    return Ok(json!({"warmed": false, "reason": "disarmed"}));
                };
                let force = params["force"].as_bool().unwrap_or(false);
                if !force && user_at.elapsed() > std::time::Duration::from_secs(1_800) {
                    self.cache_warm_state = None;
                    return Ok(json!({"warmed": false, "reason": "idle_cutoff"}));
                }
                if !force && touch_at.elapsed() < std::time::Duration::from_secs(240) {
                    return Ok(json!({"warmed": false, "reason": "fresh"}));
                }
                if !self.pending.is_empty() || self.messages.is_empty() {
                    return Ok(json!({"warmed": false, "reason": "busy_or_empty"}));
                }
                let system = self.frozen_system_for(&model);
                let schema = self.tools.schema();
                match self
                    .llm
                    .keepalive_cache(&model, &system, &self.messages, Some(&schema))?
                {
                    Some((usage, zero_token)) => {
                        if usage.cached_input_tokens == Some(0) {
                            self.cache_warm_state = None;
                            return Ok(json!({"warmed": false, "reason": "cache_cold"}));
                        }
                        let now = std::time::Instant::now();
                        self.cache_warm_state = Some((user_at, now, model.clone()));
                        let ev = json!({
                            "model": model,
                            "cached_input_tokens": usage.cached_input_tokens,
                            "output_tokens": usage.output_tokens,
                            "zero_token": zero_token,
                        });
                        let _ = self.record.append("cache.keepalive", ev.clone());
                        emit(json!({
                            "ev": "cache.keepalive",
                            "model": model,
                            "cached_input_tokens": usage.cached_input_tokens,
                            "zero_token": zero_token,
                        }));
                        Ok(json!({"warmed": true, "usage": ev}))
                    }
                    None => {
                        self.cache_warm_state = None;
                        Ok(json!({"warmed": false, "reason": "not_claude"}))
                    }
                }
            }

            "session.rewind" => {
                let sid = self.sid();
                freehand::handle_session_rewind(
                    freehand::RewindState {
                        worktree: &self.worktree,
                        runs_dir: &self.runs_dir,
                        sid: &sid,
                        messages: &mut self.messages,
                        snapshots: &mut self.snapshots,
                        pending: &mut self.pending,
                        deferred_calls: &mut self.deferred_calls,
                        guard: &mut self.guard,
                        todos: &mut self.todos,
                        had_checkpoint: &mut self.had_checkpoint,
                        record: &mut self.record,
                        context: &self.context,
                        tools: &self.tools,
                    },
                    params,
                )
            }
            "session.suggest" => Ok(freehand::predict_next_prompt(
                &self.messages,
                self.tools.artifacts_dir(),
                self.llm,
            )),
            "git.flow" => git_ops::handle_gitflow_rpc(&self.worktree, self.llm, params),

            "mcp.list" => {
                let res = self.tools.list_mcp(params)?;
                if params.get("action").and_then(Value::as_str).unwrap_or("list") != "list" {
                    self.frozen_system = None;
                }
                Ok(res)
            }
            "tasks.list" => Ok(self.tools.list_tasks()),
            "tasks.cancel" => self.tools.cancel_task(params),
            "blackboard" => Ok(self.tools.blackboard_rpc(params)),
            "skill.manage" => {
                let store = SkillStore::default_for(Some(&self.worktree));
                let action = params["action"].as_str().unwrap_or("list");
                let project = params["project"].as_bool().unwrap_or(false);
                match action {
                    "list" => Ok(json!({"action": "list", "ok": true, "report": store.list_report()})),
                    "doctor" => {
                        let (ok, report) = store.doctor_report();
                        Ok(json!({"action": "doctor", "ok": ok, "report": report}))
                    }
                    "enable" => {
                        let name = params["name"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .ok_or("enable requires a skill name")?;
                        let msg = store.enable(name, project)?;
                        self.tools.reload_skills();
                        self.frozen_system = None;
                        Ok(json!({"action": "enable", "ok": true, "report": msg, "env_summary": self.tools.env_summary()}))
                    }
                    "disable" => {
                        let name = params["name"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .ok_or("disable requires a skill name")?;
                        let msg = store.disable(name, project)?;
                        self.tools.reload_skills();
                        self.frozen_system = None;
                        Ok(json!({"action": "disable", "ok": true, "report": msg, "env_summary": self.tools.env_summary()}))
                    }
                    other => Err(format!("unknown skill action: {other}")),
                }
            }

            "context.transcript" => {
                let (sid, td) = (self.sid(), self.tools.transcript_dir());
                freehand::handle_context_transcript_rpc(td.as_deref(), &self.runs_dir, &sid, &mut self.messages, &mut self.record, params)
            }
            "mode.set" => {
                if let Some(aa) = params.get("auto_approve").and_then(Value::as_bool) { self.policy.set_auto_approve(aa); self.tools.set_auto_approve(aa); }
                if let Some(ro) = params.get("read_only").and_then(Value::as_bool) { self.tools.set_exec_read_only(ro); }
                if let Some(nt) = params.get("no_tools").and_then(Value::as_bool) { self.tools.set_no_tools(nt); self.frozen_system = None; }
                if let Some(ad) = params.get("adaptive").and_then(Value::as_bool) { self.adaptive_minimal = ad; self.frozen_system = None; }
                if let Some(mh) = params.get("minimal").and_then(Value::as_bool) { self.tools.set_minimal_mode(mh); if mh { self.adaptive_minimal = false; } self.frozen_system = None; }
                let has_aux = params.get("read_only").is_some() || params.get("no_tools").is_some() || params.get("minimal").is_some() || params.get("adaptive").is_some() || params.get("auto_approve").is_some();
                let next = params.get("plan").and_then(Value::as_bool).unwrap_or(if has_aux { self.plan_mode } else { !self.plan_mode });
                let gate = params.get("gate_edits").and_then(Value::as_bool).unwrap_or_else(|| self.tools.gates_edits());
                self.plan_mode = next;
                strip_transient_reminders(&mut self.messages);
                let (read_only, gate_edits) = self.tools.configure_mode(next, gate);
                let out = json!({"plan": next, "gate_edits": gate_edits, "read_only": read_only, "no_tools": self.tools.is_no_tools(), "minimal": self.tools.is_minimal_mode(), "adaptive": self.adaptive_minimal});
                self.record.append("mode.changed", out.clone()).map_err(|e| e.to_string())?;
                emit(json!({"ev": "mode.changed", "plan": next, "gate_edits": gate_edits, "read_only": read_only, "no_tools": self.tools.is_no_tools(), "minimal": self.tools.is_minimal_mode(), "adaptive": self.adaptive_minimal}));
                Ok(out)
            }

            "git.commit" => {
                let res = git_ops::run_smart_commit(&self.worktree, self.llm, params.get("hint").and_then(Value::as_str))?;
                self.record.append("git.committed", res.clone()).map_err(|e| e.to_string())?;
                Ok(res)
            }

            "git.pr" => {
                let arg = params.get("arg").and_then(Value::as_str);
                let res = git_ops::ship_pull_request(&self.worktree, self.llm, arg)?;
                self.record
                    .append("git.pr_created", res.clone())
                    .map_err(|e| e.to_string())?;
                Ok(res)
            }

            "git.steward" => {
                let arg = params.get("arg").and_then(Value::as_str);
                let res = steward::inspect_pr_steward(&self.worktree, arg)?;
                let _ = self.record.append("git.steward", res.clone());
                Ok(res)
            }

            "git.worktree" => {
                let arg = params.get("arg").and_then(Value::as_str);
                let mut res = git_ops::handoff_worktree(&self.worktree, arg)?;
                if res["action"] == "switched" {
                    if let Some(wt_str) = res["worktree"].as_str() {
                        let next_wt = PathBuf::from(wt_str);
                        let (cfg, _) = HarnessConfig::resolve().unwrap_or_default();
                        let mut next_tools = Tools::with_config(&next_wt, &cfg)
                            .with_session_context(self.runs_dir.join("artifacts"), self.sid());
                        let _ = next_tools.apply_plan_mode(self.plan_mode);
                        self.worktree = next_wt;
                        self.tools = next_tools;
                        self.frozen_system = None;
                        let model = self
                            .model_override
                            .clone()
                            .unwrap_or_else(|| self.llm.roles().get("code").to_string());
                        let _ = self.record.append(
                            "session.meta",
                            json!({
                                "worktree": wt_str,
                                "branch": res["branch"],
                                "role": if self.plan_mode { "plan" } else { "code" },
                                "model": model,
                            }),
                        );
                        res["env_summary"] = json!(self.tools.env_summary());
                    }
                }
                Ok(res)
            }

            "steer" => {
                let text = params["input"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .ok_or("steer requires nonempty input")?;
                self.context.add_constraint(text);
                self.record
                    .append("steering.queued", json!({"text": text}))
                    .map_err(|e| e.to_string())?;
                self.control.steer(text.to_owned());
                Ok(json!({"queued": true}))
            }

            "playbooks.route" => {
                let goal = params.get("goal").and_then(Value::as_str).unwrap_or("");
                match route(goal, &self.playbooks) {
                    Some(book) => Ok(json!({
                        "playbook": book.name,
                        "steps": book.steps,
                        "keyword_hits": book.when.iter()
                            .filter(|k| goal.to_lowercase().contains(k.as_str()))
                            .collect::<Vec<_>>()
                    })),
                    None => Ok(json!({
                        "playbook": Value::Null,
                        "why": "no playbook matched; ask instead of guessing"
                    })),
                }
            }

            "turn" => {
                if let Some(j) = params.get("journal").and_then(Value::as_str) {
                    self.journal = Some(PathBuf::from(j));
                }
                if let Some(c) = params.get("candidate") {
                    if let Some(program) = c.get("program").and_then(Value::as_str) {
                        let args = c
                            .get("args")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(Value::as_str)
                                    .map(str::to_string)
                                    .collect()
                            })
                            .unwrap_or_default();
                        self.candidate = Some(Candidate::new(program, args));
                    }
                }
                if let Some(b) = params.get("min_branch") {
                    let v = b
                        .as_f64()
                        .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                        .ok_or("min_branch must be a finite number in 0.0..=1.0")?;
                    self.min_branch = v;
                }
                if let Some(bc) = params.get("branch_coverage") {
                    if bc.is_null() {
                        self.branch_coverage = None;
                    } else {
                        let v = bc
                            .as_f64()
                            .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                            .ok_or("branch_coverage must be a finite number in 0.0..=1.0")?;
                        self.branch_coverage = Some(v);
                    }
                }

                let input = params.get("input").and_then(Value::as_str).unwrap_or("");
                if let Some(pin_res) = self.tools.handle_pin_command(input) {
                    let text = pin_res?;
                    let pins = self.tools.pinned_files().to_vec();
                    let u_msg = json!({"role": "user", "content": input});
                    let a_msg = json!({"role": "assistant", "content": text});
                    self.messages.push(u_msg.clone());
                    self.messages.push(a_msg.clone());
                    let _ = self.record.append("message", json!({"message": u_msg}));
                    let _ = self.record.append("message", json!({"message": a_msg}));
                    self.record.append("context.pins", json!({"files": pins})).map_err(|e| e.to_string())?;
                    return Ok(json!({"done": true, "reason": "final", "text": text, "pins": pins}));
                }
                let default_role = if self.plan_mode { "plan" } else { "code" };
                let role = params
                    .get("role")
                    .and_then(Value::as_str)
                    .unwrap_or(default_role);
                let resolved_role = crate::llm::Provider::apply_config(
                    crate::llm::ConfigOp::ResolveRole(role),
                )
                .unwrap_or_else(|_| json!({}));
                let model = self.model_override.clone().unwrap_or_else(|| {
                    if std::env::var_os("TWIG_MODEL").is_none()
                        && std::env::var_os("TWIG_ROLES").is_none()
                    {
                        if let Some(m) = resolved_role.get("model").and_then(Value::as_str) {
                            return m.to_owned();
                        }
                    }
                    self.llm.roles().get(role).to_string()
                });
                if self.effort.is_none() {
                    let role_eff = resolved_role
                        .get("effort")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                        .or_else(|| self.llm.role_effort(role));
                    self.llm.set_effort(role_eff.as_deref());
                }
                if !self.pending.is_empty() {
                    return Err("pending tool approval must be resolved first; explicitly /approve ID or /deny ID".into());
                }
                let expanded_cmd = freehand::expand_user_command(&self.worktree, input)?;
                let input = expanded_cmd.as_deref().unwrap_or(input);
                if self.adaptive_minimal {
                    let want = freehand::is_frontier_minimal_eligible(&model);
                    if self.tools.is_minimal_mode() != want { self.tools.set_minimal_mode(want); self.frozen_system = None; }
                }

                notify_herdr("running", input);
                let _keep_awake = git_ops::KeepAwakeGuard::acquire();
                self.ensure_session_meta(role, &model)?;
                let snap_slot = self.snapshots.len();
                self.snapshots.push(String::new());
                let (snap_tx, snap_rx_raw) = std::sync::mpsc::channel();
                let mut snap_rx = Some(snap_rx_raw);
                {
                    let wt = self.worktree.clone();
                    let gate = self.control.arm_tools_gate();
                    std::thread::spawn(move || {
                        let oid = capture_worktree_snapshot(&wt);
                        Control::release_tools_gate(&gate);
                        let _ = snap_tx.send(oid);
                    });
                }

                let images = params
                    .get("images")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let user_msg = if images.is_empty() {
                    json!({"role": "user", "content": input})
                } else {
                    let mut parts = vec![json!({"type": "text", "text": input})];
                    for img in images {
                        if let Some(url) = img["url"].as_str() {
                            parts.push(json!({"type": "image_url", "image_url": {"url": url}}));
                        }
                    }
                    json!({"role": "user", "content": parts})
                };
                strip_transient_reminders(&mut self.messages);
                self.guard.reset_transient();
                self.tools.clear_guard_narrow();
                self.messages.push(user_msg.clone());
                self.record
                    .append("message", json!({"message": user_msg}))
                    .map_err(|e| e.to_string())?;
                self.context.sync_constraints(&mut self.messages);

                if let Some(check) = params.get("check") {
                    self.check = Some(
                        serde_json::from_value(check.clone())
                            .map_err(|e| format!("check config: {e}"))?,
                    );
                }
                if let Some(check) = &self.check {
                    self.record
                        .append("acceptance.configured", json!({"check": check}))
                        .map_err(|e| e.to_string())?;
                }

                let system = self.frozen_system_for(&model);
                let mut reminders: Vec<String> = Vec::new();
                if !self.tools.is_minimal_mode() {
                    if let Some(book) = route(input, &self.playbooks) {
                        let mut pb = String::new();
                        inject_playbook(&mut pb, book, "");
                        if !pb.trim().is_empty() {
                            reminders.push(pb.trim().to_owned());
                        }
                        emit(json!({"ev": "playbook.selected", "name": book.name, "steps": book.steps}));
                    }
                    reminders.extend(self.tools.dynamic_turn_reminders(input));
                }
                if self.operator_mode {
                    reminders.push(
                        "Operator mode is active (RCI Split-Fact Collective Discipline): handle small (<50-line) edits directly; never run shared-information debate across identical subagents (stays <= equal-budget majority vote). Partition disjoint `slice`s across parallel subagents (`scout`/`code`/`test`), forward verbatim `path:line` facts via the session Blackboard, and synthesize/gate with `advisor` or `reviewer`.".into(),
                    );
                }
                if self.study_mode {
                    reminders.push(
                        "REA Study Mode is active (Dynamic + Static Clean-Room Comprehension & Epistemic Provenance): \
                         combine structural inspection (`read` binary/Wasm/Hex/.har summaries, `outline` xrefs/deps/LSP) with active probing (test vectors, `twig verify record`, tracing) to turn hypotheses into verified facts. \
                         Tag claims with four epistemic tiers: `[Observed]` (measured fact with `file:line`, header, or I/O sample), `[Derived]` (logical consequence), `[Inferred]` (unproven hypothesis), `[Unknown / Limitation]` (never fabricate unseen behavior). \
                         For learning/own-code or clean-room reconstruction, explain modification rationale clearly and use `SPEC.md` + `journal.jsonl` + `twig verify` to drive closed-loop reconstruction on `/go`.".into(),
                    );
                }
                let skill_store = SkillStore::default_for(Some(&self.worktree));
                for (name, scope, body) in skill_store.resolve_explicit_invocations(input) {
                    reminders.push(format!("## Explicitly invoked skill: ${name} ({scope})\n{body}"));
                    emit(json!({"ev": "skill.loaded", "name": name, "scope": scope}));
                }
                if !reminders.is_empty() {
                    let rem_msg = json!({
                        "role": "system",
                        "content": format!("<system-reminder>\n{}\n</system-reminder>", reminders.join("\n\n"))
                    });
                    self.messages.push(rem_msg.clone());
                    self.record
                        .append("message", json!({"message": rem_msg}))
                        .map_err(|e| e.to_string())?;
                }

                let turn_start_digest = self
                    .check_on_change
                    .is_some()
                    .then(|| self.guard.digest());
                let budget_cap = params
                    .get("max_budget_usd")
                    .and_then(Value::as_f64)
                    .filter(|&v| v > 0.0 && v.is_finite())
                    .or(self.max_budget_usd);
                let mut verify_rounds = 0u32;
                loop {
                    if let Some(cap) = budget_cap.filter(|&c| self.spent_usd >= c) {
                        let msg = format!("Stopped: session estimated cost (${:.4}) reached max_budget_usd (${:.4}).", self.spent_usd, cap);
                        let _ = self.record.append("guard.tripped", json!({"level": "budget_usd", "spent_usd": self.spent_usd, "max_budget_usd": cap}));
                        let _ = self.record.append("turn.completed", json!({"reason": "budget"}));
                        emit(json!({"ev": "guard.tripped", "level": "budget_usd", "spent_usd": self.spent_usd, "max_budget_usd": cap}));
                        notify_herdr("idle", "budget");
                        return Ok(json!({"done": true, "reason": "budget", "text": msg}));
                    }
                    let ts = self.tools.schema();
                    let allow_auto_compact = !self.tools.is_minimal_mode() || self.context.used_bytes(&self.messages) >= self.context.max_bytes() * 95 / 100;
                    if allow_auto_compact {
                        if let Some(compaction) = self.context.compact_with_prefix(&mut self.messages, self.llm, &model, Some(&system), Some(&ts), false)? {
                            self.had_checkpoint = true;
                            self.record.append("context.compacted", json!({"compaction": compaction})).map_err(|e| e.to_string())?;
                            self.record.append("messages.checkpoint", json!({"messages": self.messages})).map_err(|e| e.to_string())?;
                            emit(json!({"ev": "context.compacted", "compaction": compaction}));
                        }
                    }
                    let pre_turn_bytes = self.context.used_bytes(&self.messages)
                        + system.len()
                        + self.tools.schema().to_string().len();
                    let result = {
                        let audit = &mut self.audit;
                        let pending = &mut self.pending;
                        let todos = &mut self.todos;
                        let spent_usd = &mut self.spent_usd;
                        let ctx_ref = &self.context;
                        let mut sink = |call: &ToolCall, out: &str| {
                            audit.push(json!({"id": call.id, "args": call.args, "bytes": out.len()}));
                        };
                        let mut capture = |ev: Value| {
                            if ev["ev"] == "approval.requested" {
                                pending.push(ev.clone());
                            }
                            if ev["ev"] == "approval.resolved" {
                                pending.retain(|p| p["id"] != ev["id"]);
                            }
                            if ev["ev"] == "todo.updated" {
                                if let Some(items) = ev["items"].as_array() {
                                    *todos = items.clone();
                                }
                            }
                            if ev["ev"] == "model.usage" {
                                let usage = crate::llm::Usage::parse(&ev["usage"]);
                                let used_model = ev["model"].as_str().unwrap_or(&model);
                                *spent_usd += crate::llm::estimate_call_usd(used_model, &usage);
                                if !crate::llm::cli::is_cli_model(used_model) && ev["continuations"].as_u64().unwrap_or(0) == 0 {
                                    if let Some(in_tok) = usage.input_tokens {
                                        ctx_ref.calibrate_token_ratio(pre_turn_bytes, in_tok);
                                    }
                                }
                            }
                            emit(ev);
                        };
                        let res = run_turn_live(
                            TurnCtx {
                                llm: self.llm,
                                tools: &mut self.tools,
                                record: &mut self.record,
                                guard: &mut self.guard,
                                policy: &self.policy,
                                messages: &mut self.messages,
                                system: &system,
                                model: &model,
                            },
                            &mut sink,
                            &mut capture,
                            &self.control,
                            self.interactive,
                        );
                        if let Some(rx) = snap_rx.take() {
                            if let Ok(Some(oid)) = rx.recv() {
                                if let Some(slot) = self.snapshots.get_mut(snap_slot) { *slot = oid.clone(); }
                                let _ = self.record.append("turn.snapshot", json!({"tree": oid}));
                            }
                        }
                        res?
                    };

                    for steering in result.applied_steering {
                        self.context.add_constraint(steering);
                    }
                    if !result.deferred_calls.is_empty() {
                        self.deferred_calls = result.deferred_calls;
                    }
                    let used_ctx = self.context.used_bytes(&self.messages);
                    if crate::llm::is_claude_cacheable_model(&model) && used_ctx >= 4_096 {
                        let now = std::time::Instant::now();
                        self.cache_warm_state = Some((now, now, model.clone()));
                    } else {
                        self.cache_warm_state = None;
                    }
                    emit(json!({
                        "ev": "context.usage",
                        "bytes": used_ctx,
                        "max_bytes": self.context.max_bytes()
                    }));

                    if !result.done {
                        continue;
                    }
                    if self.had_checkpoint {
                        self.record
                            .append("messages.checkpoint", json!({"messages": self.messages}))
                            .map_err(|e| e.to_string())?;
                    }
                    if result.reason == "awaiting_parent" {
                        self.had_checkpoint = true;
                        self.record
                            .append("messages.checkpoint", json!({"messages": self.messages}))
                            .map_err(|e| e.to_string())?;
                        notify_herdr("waiting_input", "awaiting parent agent reply");
                        let question: Value = serde_json::from_str(&result.text)
                            .unwrap_or_else(|_| json!({"question": result.text}));
                        return Ok(json!({
                            "done": false,
                            "reason": "awaiting_parent",
                            "question": question,
                        }));
                    }
                    if ["budget", "cancelled", "awaiting_approval"].contains(&result.reason) {
                        if result.reason == "awaiting_approval" {
                            self.had_checkpoint = true;
                            notify_herdr("waiting_input", "awaiting tool approval");
                        } else {
                            let _ = self.record.append("turn.completed", json!({"reason": result.reason}));
                            notify_herdr("idle", result.reason);
                        }
                        return Ok(json!({"done": true, "reason": result.reason}));
                    }
                    if !self.plan_mode {
                        if let Some(hook) = &self.stop_hook {
                            let h_verdict =
                                run_check(&self.worktree, hook).map_err(|e| e.to_string())?;
                            if h_verdict.exit_code == Some(2) {
                                self.record
                                    .append("hook.blocked", json!({"verdict": h_verdict}))
                                    .map_err(|e| e.to_string())?;
                                emit(json!({"ev": "hook.blocked", "command": hook.command, "output": h_verdict.output}));
                                if verify_rounds >= self.max_verify_rounds {
                                    return Ok(json!({
                                        "done": false,
                                        "reason": "stop_hook_blocked",
                                        "verdict": h_verdict,
                                    }));
                                }
                                verify_rounds += 1;
                                let msg = json!({
                                    "role": "user",
                                    "content": format!(
                                        "Stop hook blocked completion (exit 2 from `{}`):\n{}\nResolve this before finishing.",
                                        hook.command,
                                        h_verdict.output.trim()
                                    )
                                });
                                self.messages.push(msg.clone());
                                self.had_checkpoint = true;
                                self.record
                                    .append("message", json!({"message": msg}))
                                    .map_err(|e| e.to_string())?;
                                self.record
                                    .append("messages.checkpoint", json!({"messages": self.messages}))
                                    .map_err(|e| e.to_string())?;
                                continue;
                            } else if !h_verdict.passed {
                                emit(json!({"ev": "hook.warn", "command": hook.command, "exit_code": h_verdict.exit_code}));
                            }
                        }
                    }
                    let effective_check = self.check.as_ref().or_else(|| {
                        let changed = turn_start_digest
                            .as_deref()
                            .is_some_and(|start| start != self.guard.digest());
                        (changed && !self.plan_mode)
                            .then_some(self.check_on_change.as_ref())
                            .flatten()
                    });
                    if let Some(check) = effective_check {
                        let verdict =
                            run_check(&self.worktree, check).map_err(|e| e.to_string())?;
                        self.record
                            .append("verify.completed", json!({"verdict": verdict}))
                            .map_err(|e| e.to_string())?;
                        emit(json!({"ev": "verify.completed", "verdict": verdict}));
                        if !verdict.passed {
                            if verify_rounds >= self.max_verify_rounds {
                                return Ok(json!({
                                    "done": false, "reason": "verify_failed", "verified": false, "verdict": verdict,
                                    "verification": repo_map::build_verification_receipt(&self.worktree, Some(&check.command), verdict.exit_code, Some(false))
                                }));
                            }
                            verify_rounds += 1;
                            let msg = json!({
                                "role": "user",
                                "content": format!(
                                    "External acceptance check failed. Fix the implementation, not the check.\n{}",
                                    verdict.output
                                )
                            });
                            self.messages.push(msg.clone());
                            self.had_checkpoint = true;
                            self.record
                                .append("message", json!({"message": msg}))
                                .map_err(|e| e.to_string())?;
                            self.record
                                .append("messages.checkpoint", json!({"messages": self.messages}))
                                .map_err(|e| e.to_string())?;
                            continue;
                        }
                        if self.journal.is_none() && self.candidate.is_none() {
                            notify_herdr("idle", "verified");
                            return Ok(json!({
                                "done": true, "reason": "final", "text": result.text, "verified": true,
                                "verification": repo_map::build_verification_receipt(&self.worktree, Some(&check.command), verdict.exit_code, Some(true))
                            }));
                        }
                    }

                    if self.journal.is_some() != self.candidate.is_some() {
                        return Err(
                            "differential verification requires both journal and candidate".into(),
                        );
                    }
                    let (Some(journal), Some(candidate)) = (&self.journal, &self.candidate) else {
                        notify_herdr("idle", "done");
                        return Ok(json!({
                            "done": true, "reason": "final", "text": result.text, "verified": Value::Null,
                            "verification": repo_map::build_verification_receipt(&self.worktree, None, None, None),
                            "why": "no journal supplied; unverified result"
                        }));
                    };

                    let verdict = gate(
                        journal,
                        candidate,
                        1,
                        self.branch_coverage,
                        self.min_branch,
                        None,
                    );
                    let kind = if verdict.ok {
                        "verify.passed"
                    } else {
                        "verify.failed"
                    };
                    self.record
                        .append(kind, json!({"verdict": verdict}))
                        .map_err(|e| e.to_string())?;
                    emit(json!({"ev": kind, "verdict": verdict}));

                    if verdict.ok {
                        return Ok(json!({
                            "done": true,
                            "reason": "final",
                            "text": result.text,
                            "verified": true
                        }));
                    }
                    if verify_rounds >= self.max_verify_rounds {
                        return Ok(json!({
                            "done": false,
                            "reason": "verify_failed",
                            "verdict": verdict
                        }));
                    }
                    verify_rounds += 1;
                    let msg = json!({
                        "role": "user",
                        "content": format!(
                            "Replay disagrees with the recorded oracle. Fix the code, not the journal:\n{}",
                            serde_json::to_string_pretty(&verdict).unwrap_or_default()
                        )
                    });
                    self.messages.push(msg.clone());
                    self.had_checkpoint = true;
                    self.record
                        .append("message", json!({"message": msg}))
                        .map_err(|e| e.to_string())?;
                    self.record
                        .append("messages.checkpoint", json!({"messages": self.messages}))
                        .map_err(|e| e.to_string())?;
                }
            }

            "approval.list" => Ok(json!({"pending": self.pending})),

            "approval.resolve" => {
                let id = params
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or("approval.resolve needs id")?;
                let allow = params
                    .get("allow")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let remember = params
                    .get("remember")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let at = self
                    .pending
                    .iter()
                    .position(|p| p["id"] == id)
                    .ok_or_else(|| format!("no pending approval {id:?}"))?;
                let pending = self.pending.remove(at);
                if pending["name"] == "ask_user" {
                    let note = params.get("note").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
                    let ans = if allow { format!("[User answer]\n{}", note.unwrap_or("approved")) } else { format!("[User skipped question] {}", note.unwrap_or("")).trim().to_owned() };
                    self.record.append("approval.resolved", json!({"id": id, "allow": allow, "note": note})).map_err(|e| e.to_string())?;
                    emit(json!({"ev": "approval.resolved", "id": id, "allow": allow, "note": note}));
                    self.record.append("tool.result", json!({"id": id, "tool": "ask_user", "args": pending["args"], "tier": "auto", "output": ans, "exit_code": 0})).map_err(|e| e.to_string())?;
                    let msg = json!({"role": "tool", "tool_call_id": id, "content": ans});
                    if let Some(ex) = self.messages.iter_mut().find(|m| m["role"] == "tool" && m["tool_call_id"] == id) { *ex = msg; } else { self.messages.push(msg.clone()); self.record.append("message", json!({"message": msg})).map_err(|e| e.to_string())?; }
                    if pending["recovered"] != true { self.drain_deferred_calls(emit)?; }
                    self.record.append("messages.checkpoint", json!({"messages": self.messages})).map_err(|e| e.to_string())?;
                    return Ok(json!({"id": id, "allow": allow, "recovered": pending["recovered"] == true, "replayed": true, "output": ans}));
                }

                if pending["recovered"] == true {
                    let history = self.record.tail(usize::MAX).map_err(|e| e.to_string())?;
                    let unresolved = history.iter().any(|r| {
                        ["approval.requested", "tool.started"]
                            .contains(&r["kind"].as_str().unwrap_or(""))
                            && r["id"] == id
                    }) && !history
                        .iter()
                        .any(|r| r["kind"] == "tool.result" && r["id"] == id);
                    if !unresolved {
                        return Err("approval outcome is already recorded".into());
                    }
                    let clipped = self.tools.clip(RESOLVED_UNKNOWN_MSG);
                    let message =
                        json!({"role": "tool", "tool_call_id": id, "content": clipped});
                    if let Some(existing) = self
                        .messages
                        .iter_mut()
                        .find(|m| m["role"] == "tool" && m["tool_call_id"] == id)
                    {
                        *existing = message;
                    } else {
                        self.messages.push(message);
                    }
                    self.record
                        .append("messages.checkpoint", json!({"messages": self.messages}))
                        .map_err(|e| e.to_string())?;
                    self.record
                        .append(
                            "approval.resolved",
                            json!({"id": id, "allow": allow, "recovered": true, "replayed": false, "output": RESOLVED_UNKNOWN_MSG}),
                        )
                        .map_err(|e| e.to_string())?;
                    emit(json!({"ev": "approval.resolved", "id": id, "allow": allow, "recovered": true, "replayed": false}));
                    return Ok(
                        json!({"id": id, "allow": allow, "recovered": true, "replayed": false, "output": clipped}),
                    );
                }

                // Same-session active approval paused in non-interactive mode:
                // the command never started, so execute once on allow or record denial.
                let name = pending["name"].as_str().unwrap_or("bash").to_owned();
                let args = pending["args"].clone();
                let note = params.get("note").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
                if allow && remember {
                    if matches!(name.as_str(), "bash" | "task") {
                        let cmd = args.get("command").and_then(Value::as_str).unwrap_or("");
                        let pattern = self.policy.allow_for_session(cmd);
                        self.policy.save_persisted_pattern(&self.worktree, &pattern);
                        self.record.append("policy.allowed", json!({"pattern": pattern})).map_err(|e| e.to_string())?;
                        emit(json!({"ev": "policy.allowed", "pattern": pattern}));
                    } else if matches!(name.as_str(), "edit" | "write" | "apply_patch") {
                        let (ro, _) = self.tools.configure_mode(self.plan_mode, false);
                        emit(json!({"ev": "mode.changed", "plan": self.plan_mode, "gate_edits": false, "read_only": ro}));
                    }
                }
                self.record.append("approval.resolved", json!({"id": id, "allow": allow, "remember": remember, "note": note})).map_err(|e| e.to_string())?;
                emit(json!({"ev": "approval.resolved", "id": id, "allow": allow, "remember": remember, "note": note}));

                let output = if !allow {
                    let deny_msg = note.map_or_else(|| "denied by user".to_owned(), |n| format!("denied by user — do this instead: {n}"));
                    self.record.append("tool.result", json!({"id": id, "tool": name, "args": args, "tier": "deny", "output": deny_msg, "exit_code": null})).map_err(|e| e.to_string())?;
                    let message = json!({"role": "tool", "tool_call_id": id, "content": deny_msg});
                    self.messages.push(message.clone());
                    self.record.append("message", json!({"message": message})).map_err(|e| e.to_string())?;
                    deny_msg
                } else {
                    let call = ToolCall {
                        id: id.to_owned(),
                        name,
                        args,
                    };
                    let audit = &mut self.audit;
                    let mut sink = |c: &ToolCall, out: &str| {
                        audit.push(json!({"id": c.id, "args": c.args, "bytes": out.len()}));
                    };
                    execute_recorded_call(
                        ExecEnv {
                            tools: &mut self.tools,
                            guard: &mut self.guard,
                            record: &mut self.record,
                            messages: &mut self.messages,
                            control: &self.control,
                        },
                        &call,
                        Tier::Deny,
                        &mut sink,
                        emit,
                    )?
                };
                self.drain_deferred_calls(emit)?;
                self.record
                    .append("messages.checkpoint", json!({"messages": self.messages}))
                    .map_err(|e| e.to_string())?;
                Ok(json!({
                    "id": id,
                    "allow": allow,
                    "recovered": false,
                    "replayed": false,
                    "output": output
                }))
            }

            "record.verify" => match self.record.verify() {
                Ok(entries) => Ok(json!({"ok": true, "entries": entries})),
                Err((index, why)) => Ok(json!({"ok": false, "bad_index": index, "why": why})),
            },

            "session.verify" => {
                let chain = match self.record.verify() {
                    Ok(entries) => json!({"ok": true, "entries": entries}),
                    Err((index, why)) => json!({"ok": false, "bad_index": index, "why": why}),
                };
                let (samples, stall, digest) = self.guard.report();
                let (hits, misses, size) = self.policy.stats();
                Ok(json!({
                    "chain": chain,
                    "guard": {"samples": samples, "stall": stall, "digest": digest},
                    "policy": {"hits": hits, "misses": misses, "size": size},
                    "plan": self.plan_mode,
                    "gate_edits": self.tools.gates_edits(),
                    "operator": self.operator_mode,
                    "study": self.study_mode,
                    "read_only": self.tools.is_read_only(),
                }))
            }

            "record.tail" => {
                let n = params.get("n").and_then(Value::as_u64).unwrap_or(20) as usize;
                Ok(json!({"rows": self.record.tail(n).map_err(|e| e.to_string())?}))
            }
            "policy.stats" => {
                let (hits, misses, size) = self.policy.stats();
                Ok(json!({"hits": hits, "misses": misses, "size": size}))
            }
            "guard.report" => {
                let (samples, stall, digest) = self.guard.report();
                Ok(json!({"samples": samples, "stall": stall, "digest": digest, "worktree": self.worktree.to_string_lossy()}))
            }
            "audit.drain" => Ok(json!({"rows": std::mem::take(&mut self.audit)})),
            "edit.undo" => {
                let summary = self.tools.undo_last_edit()?;
                self.record.append("edit.undone", json!({"summary": summary})).map_err(|e| e.to_string())?;
                Ok(json!({"ok": true, "summary": summary}))
            }
            other => Err(format!("unknown method {other:?}")),
        }
    }

    pub fn serve(&mut self, input: impl BufRead + Send, out: impl Write + Send) -> std::io::Result<()> {
        self.interactive = true;
        let control = self.control.clone();
        let outcome = rpc::serve_stdio_loop(control, input, out, |m, p, e| self.dispatch(m, p, e));
        self.interactive = false;
        outcome
    }
}

/// Lock-free read-only OMP-style Claude 5-minute prompt cache keep-alive for idle Web sessions.
pub fn keepalive_idle_session_readonly(
    sid: &str,
    default_repo: &std::path::Path,
    llm: &dyn Llm,
) -> Result<Option<Value>, String> {
    let Some(snap) = session::load_idle_session_snapshot(sid)? else { return Ok(None) };
    let model = snap.model.unwrap_or_else(|| llm.roles().get("code").to_owned());
    let ctx_bytes: usize = snap.messages.iter().map(|m| m.to_string().len()).sum();
    if !crate::llm::is_claude_cacheable_model(&model) || ctx_bytes < 4_096 {
        return Ok(None);
    }
    let wt_pb = snap.worktree.map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(|| default_repo.to_path_buf());
    let (cfg, _) = HarnessConfig::resolve().unwrap_or_default();
    let mut tools = Tools::with_config(&wt_pb, &cfg);
    let _ = tools.configure_mode(snap.plan_mode, snap.gate_edits);
    let mut system = cfg.system.clone();
    append_repo_instructions(&wt_pb, &model, &mut system);
    system.push_str(&tools.static_system_addendum());
    let Some((usage, zero_token)) = llm.keepalive_cache(&model, &system, &snap.messages, Some(&tools.schema()))? else {
        return Ok(None);
    };
    Ok(Some(json!({"sid": sid, "model": model, "cached_input_tokens": usage.cached_input_tokens, "output_tokens": usage.output_tokens, "zero_token": zero_token})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::stub::StubLlm;

    #[test]
    fn mode_set_plan_toggles_read_only_persists_and_session_verify_reports_integrity() {
        let dir = std::env::temp_dir().join(format!("twig-daemon-plan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runs = dir.join("runs");
        let llm = StubLlm::new(vec![]);
        let mut daemon =
            Daemon::new(&llm, &dir, &runs, "plan-test", &HarnessConfig::default()).unwrap();

        let on = daemon.dispatch("mode.set", &json!({"plan": true}), &mut |_| {}).unwrap();
        assert_eq!((on["plan"].as_bool(), on["read_only"].as_bool()), (Some(true), Some(true)));
        let verify = daemon.dispatch("session.verify", &json!({}), &mut |_| {}).unwrap();
        assert_eq!((verify["chain"]["ok"].as_bool(), verify["plan"].as_bool()), (Some(true), Some(true)));
        assert!(verify["guard"]["digest"].is_string());

        drop(daemon);
        let mut resumed = Daemon::new(&llm, &dir, &runs, "plan-test", &HarnessConfig::default()).unwrap();
        let ping = resumed.dispatch("ping", &json!({}), &mut |_| {}).unwrap();
        assert_eq!((ping["plan"].as_bool(), ping["read_only"].as_bool()), (Some(true), Some(true)));

        resumed.tools.restrict_read_only();
        let off = resumed.dispatch("mode.set", &json!({"plan": false}), &mut |_| {}).unwrap();
        assert_eq!((off["plan"].as_bool(), off["read_only"].as_bool()), (Some(false), Some(true)));
        assert_eq!(resumed.dispatch("effort.set", &json!({"effort": "high"}), &mut |_| {}).unwrap()["effort"], "high");

        let pat = resumed.policy.allow_for_session("git reset --hard HEAD");
        assert_eq!(pat, "git reset --hard *");
        assert_eq!(resumed.policy.classify("git reset --hard origin/main"), Tier::Audit);

        resumed.messages.push(json!({"role": "user", "content": "one"}));
        resumed.messages.push(json!({"role": "assistant", "content": "a1"}));
        resumed.messages.push(json!({"role": "user", "content": "two"}));
        resumed.messages.push(json!({"role": "assistant", "content": "a2"}));

        let forked = resumed
            .dispatch("session.fork", &json!({}), &mut |_| {})
            .unwrap();
        let fork_sid = forked["sid"].as_str().unwrap();
        assert!(Record::verify_chain(&runs.join(format!("{fork_sid}.jsonl"))).is_ok());

        let rewound = resumed
            .dispatch("session.rewind", &json!({"turns": 1}), &mut |_| {})
            .unwrap();
        assert_eq!(rewound["rewound_turns"], 1);
        assert_eq!(resumed.messages.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
