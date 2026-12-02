//! Single-entrypoint subagent orchestration: role-tiered parallel fan-out,
//! lightweight multi-wave `step_id` / `depends_on` DAG scheduling, non-blocking
//! `background: true` workers integrated with `task(status|wait|list)`, hard
//! `allowed_paths` write-boundary propagation, and atomic 3-way patch landing.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::Tools;
use crate::control::Control;
use crate::llm::ToolCall;
use crate::runtime::blackboard::{
    extract_decisive_facts, extract_midflight_fact_line, resolve_tier_effort, LivePeerBoard,
};
use crate::runtime::subagent::{
    inspect_or_apply_subagent_patch, path_within_bounds, resolve_custom_agent, Role, SubagentPool,
    SubagentResult, SubagentRunOpts,
};

struct BgSubagentState {
    incarnation: u64,
    finished: bool,
    finished_at: Option<Instant>,
    ok: bool,
    status: &'static str,
    summary_json: Option<Value>,
    error: Option<String>,
    raw_reply: String,
    elapsed_secs: u64,
}

struct BgSubagentEntry {
    id: String,
    incarnation: u64,
    role: String,
    slice: Option<String>,
    use_blackboard: bool,
    board: LivePeerBoard,
    started: Instant,
    control: Arc<Control>,
    shared: Arc<(Mutex<BgSubagentState>, Condvar)>,
    worker: Option<std::thread::JoinHandle<()>>,
    harvested: bool,
    notified: bool,
}

#[derive(Default)]
pub(super) struct BgSubagentRegistry {
    next_id: u64,
    entries: BTreeMap<String, BgSubagentEntry>,
}

impl Drop for BgSubagentRegistry {
    fn drop(&mut self) {
        for entry in self.entries.values_mut() {
            entry.control.cancel();
            entry.board.release(&entry.id);
            if let Some(h) = entry.worker.take() {
                let _ = h.join();
            }
        }
    }
}

impl BgSubagentRegistry {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn(
        &mut self,
        pool: SubagentPool,
        role: Role,
        role_name: String,
        composed_task: String,
        slice: Option<String>,
        use_blackboard: bool,
        board: LivePeerBoard,
        board_journal: Option<PathBuf>,
        board_seq: u64,
        model: Option<String>,
        effort: Option<String>,
        resume_sid: Option<String>,
        parent_artifacts: Option<PathBuf>,
        fork_msgs: Option<Vec<Value>>,
        fork_cache_safe: bool,
        target_repo: Option<PathBuf>,
        allowed_paths: Option<Vec<String>>,
    ) -> Value {
        self.next_id += 1;
        let inc = self.next_id;
        let id = format!("subbg-{inc}");
        if use_blackboard {
            board.claim(
                &id,
                &role_name,
                slice.as_deref(),
                allowed_paths.as_deref().unwrap_or(&[]),
            );
        }
        let shared = Arc::new((
            Mutex::new(BgSubagentState {
                incarnation: inc,
                finished: false,
                finished_at: None,
                ok: false,
                status: "running",
                summary_json: None,
                error: None,
                raw_reply: String::new(),
                elapsed_secs: 0,
            }),
            Condvar::new(),
        ));
        let shared_bg = shared.clone();
        let slice_bg = slice.clone();
        let role_bg = role_name.clone();
        let id_bg = id.clone();
        let board_bg = board.clone();
        let ctrl = Arc::new(Control::default());
        let ctrl_bg = ctrl.clone();
        let worker = std::thread::spawn(move || {
            let started = Instant::now();
            let opts = SubagentRunOpts {
                allowed_paths: allowed_paths.as_deref(),
                upstream_patches: &[],
                control: Some(&ctrl_bg),
                blackboard_file: use_blackboard.then_some(board_journal.as_deref()).flatten(),
                blackboard_peer: use_blackboard.then_some(id_bg.as_str()),
                blackboard_seq: board_seq,
                fork_cache_safe,
                target_repo: target_repo.as_deref(),
            };
            let run = pool.run_resumable_live_opts(
                role,
                &composed_task,
                model.as_deref(),
                effort.as_deref(),
                resume_sid.as_deref(),
                parent_artifacts.as_deref(),
                fork_msgs.as_deref(),
                &opts,
                None,
            );
            board_bg.release(&id_bg);
            let elapsed_secs = started.elapsed().as_secs();
            let (lock, cvar) = &*shared_bg;
            if let Ok(mut st) = lock.lock() {
                if st.incarnation != inc {
                    return;
                }
                st.finished = true;
                st.finished_at = Some(Instant::now());
                st.elapsed_secs = elapsed_secs;
                if ctrl_bg.cancelled() {
                    st.ok = false;
                    st.status = "cancelled";
                    st.error = Some("cancelled".into());
                } else {
                    match run {
                        Ok(r) => {
                            let (status, ok, raw_reply, summary) =
                                format_subagent_summary(&r, slice_bg.as_deref());
                            if ok && use_blackboard {
                                board_bg.ingest_facts_from(
                                    &id_bg,
                                    &role_bg,
                                    slice_bg.as_deref(),
                                    extract_decisive_facts(
                                        &role_bg,
                                        slice_bg.as_deref(),
                                        &raw_reply,
                                    ),
                                );
                            }
                            st.ok = ok;
                            st.status = status;
                            st.raw_reply = raw_reply;
                            st.summary_json = Some(summary);
                        }
                        Err(e) => {
                            st.ok = false;
                            st.status = "failed";
                            st.error = Some(format!("subagent error ({role_bg}): {e}"));
                        }
                    }
                }
                cvar.notify_all();
            }
        });
        let resp = json!({
            "task_id": id,
            "id": id,
            "kind": "subagent",
            "role": role_name,
            "slice": slice,
            "status": "running",
            "hint": format!("Background subagent dispatched. Inspect via task(action=\"status\", id={id:?}) or wait via task(action=\"wait\", id={id:?})."),
        });
        self.entries.insert(
            id.clone(),
            BgSubagentEntry {
                id,
                incarnation: inc,
                role: role_name,
                slice,
                use_blackboard,
                board,
                started: Instant::now(),
                control: ctrl,
                shared,
                worker: Some(worker),
                harvested: false,
                notified: false,
            },
        );
        resp
    }

    /// 2-second sliding window coalescer + unanswered child question reconciler:
    /// batches burst background subagent completions into one parent notice while
    /// surfacing `awaiting_parent` questions immediately so no child hangs orphaned.
    pub(super) fn poll_coalesced_completions(&mut self) -> Option<String> {
        let now = Instant::now();
        let any_running = self.running_count() > 0;
        let mut ready_ids = Vec::new();
        let mut has_urgent_question = false;
        let mut earliest_done: Option<Instant> = None;
        for (id, entry) in &self.entries {
            if entry.notified {
                continue;
            }
            let Ok(st) = entry.shared.0.lock() else { continue };
            if !st.finished || st.incarnation != entry.incarnation {
                continue;
            }
            if st.status == "awaiting_parent" {
                has_urgent_question = true;
            }
            if let Some(t) = st.finished_at {
                earliest_done = Some(earliest_done.map_or(t, |e| e.min(t)));
            }
            ready_ids.push(id.clone());
        }
        if ready_ids.is_empty() {
            return None;
        }
        let window_elapsed = earliest_done.is_some_and(|t| now.duration_since(t) >= Duration::from_secs(2));
        if any_running && !has_urgent_question && !window_elapsed {
            return None;
        }
        let mut lines = Vec::new();
        for id in ready_ids {
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.notified = true;
                if let Ok(st) = entry.shared.0.lock() {
                    let q_note = st
                        .summary_json
                        .as_ref()
                        .and_then(|v| v.get("pending_question"))
                        .filter(|v| !v.is_null())
                        .map(|q| format!(" | NEEDS PARENT ANSWER: {}", q["question"].as_str().unwrap_or("")))
                        .unwrap_or_default();
                    let sid = st
                        .summary_json
                        .as_ref()
                        .and_then(|v| v["sid"].as_str())
                        .unwrap_or("");
                    lines.push(format!(
                        "- `{}` (role={}, sid={}) -> {}{} [inspect via task(action=\"status\", id={:?})]",
                        entry.id, entry.role, sid, st.status, q_note, entry.id
                    ));
                }
            }
        }
        (!lines.is_empty()).then(|| {
            format!(
                "[Coalesced Background Subagent Updates ({})]\n{}",
                lines.len(),
                lines.join("\n")
            )
        })
    }

    pub(super) fn cancel(&mut self, id: &str) -> Result<Value, String> {
        let entry = self
            .entries
            .get_mut(id)
            .ok_or_else(|| format!("unknown background subagent {id:?}"))?;
        entry.control.cancel();
        entry.board.release(&entry.id);
        if let Some(h) = entry.worker.take() {
            let _ = h.join();
        }
        Ok(snapshot_bg_entry(entry, true))
    }

    pub(super) fn contains(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }

    pub(super) fn running_count(&self) -> usize {
        self.entries
            .values()
            .filter(|e| {
                e.shared
                    .0
                    .lock()
                    .map(|s| !s.finished)
                    .unwrap_or(false)
            })
            .count()
    }

    pub(super) fn list_snapshots(&self) -> Vec<Value> {
        self.entries
            .values()
            .map(|e| snapshot_bg_entry(e, false))
            .collect()
    }

    pub(super) fn status(&mut self, id: &str) -> Result<(Value, Vec<String>), String> {
        let entry = self
            .entries
            .get_mut(id)
            .ok_or_else(|| format!("unknown background subagent {id:?}"))?;
        let snap = snapshot_bg_entry(entry, true);
        if snap["finished"] == true {
            entry.notified = true;
        }
        let facts = take_harvest_facts(entry);
        Ok((snap, facts))
    }

    pub(super) fn wait(
        &mut self,
        id: &str,
        secs: u64,
        control: &Control,
    ) -> Result<(Value, Vec<String>), String> {
        let shared = self
            .entries
            .get(id)
            .ok_or_else(|| format!("unknown background subagent {id:?}"))?
            .shared
            .clone();
        let deadline = Instant::now() + Duration::from_secs(secs.clamp(1, 300));
        let (lock, cvar) = &*shared;
        let mut guard = lock
            .lock()
            .map_err(|_| "background subagent lock poisoned".to_owned())?;
        while !guard.finished && !control.cancelled() {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let slice = deadline
                .saturating_duration_since(now)
                .min(Duration::from_millis(200));
            let (next, _) = cvar
                .wait_timeout(guard, slice)
                .map_err(|_| "background subagent lock poisoned".to_owned())?;
            guard = next;
        }
        drop(guard);
        self.status(id)
    }
}

fn snapshot_bg_entry(entry: &BgSubagentEntry, full: bool) -> Value {
    let Ok(st) = entry.shared.0.lock() else {
        return json!({"id": entry.id, "kind": "subagent", "status": "failed"});
    };
    let elapsed = if st.finished {
        st.elapsed_secs
    } else {
        entry.started.elapsed().as_secs()
    };
    if full && st.finished {
        if let Some(ref sum) = st.summary_json {
            let mut v = sum.clone();
            if let Some(obj) = v.as_object_mut() {
                obj.insert("id".into(), json!(entry.id));
                obj.insert("kind".into(), json!("subagent"));
                obj.insert("elapsed_secs".into(), json!(elapsed));
            }
            return v;
        }
        return json!({
            "id": entry.id,
            "kind": "subagent",
            "role": entry.role,
            "slice": entry.slice,
            "status": st.status,
            "elapsed_secs": elapsed,
            "error": st.error,
        });
    }
    json!({
        "id": entry.id,
        "kind": "subagent",
        "command": format!("subagent({}{})", entry.role, entry.slice.as_deref().map(|s| format!(" @ {s}")).unwrap_or_default()),
        "role": entry.role,
        "slice": entry.slice,
        "status": st.status,
        "elapsed_secs": elapsed,
        "exit_code": if st.finished { Some(if st.ok { 0 } else { 1 }) } else { None },
    })
}

fn take_harvest_facts(entry: &mut BgSubagentEntry) -> Vec<String> {
    if entry.harvested || !entry.use_blackboard {
        return Vec::new();
    }
    let Ok(st) = entry.shared.0.lock() else {
        return Vec::new();
    };
    if !st.finished || !st.ok {
        return Vec::new();
    }
    entry.harvested = true;
    extract_decisive_facts(&entry.role, entry.slice.as_deref(), &st.raw_reply)
}

fn format_subagent_summary(
    r: &SubagentResult,
    slice: Option<&str>,
) -> (&'static str, bool, String, Value) {
    let raw_reply = r
        .result
        .as_ref()
        .and_then(|v| v["text"].as_str())
        .unwrap_or(&r.output)
        .to_owned();
    let ok = r.exit_code == Some(0) && !r.timed_out;
    let status = if r.pending_question.is_some() {
        "awaiting_parent"
    } else if ok {
        "completed"
    } else {
        "failed"
    };
    let mut summary = json!({
        "sid": r.sid,
        "status": status,
        "role": r.role,
        "session_ref": format!("session:{}", r.sid),
        "worktree": r.worktree,
        "exit_code": r.exit_code,
        "timed_out": r.timed_out,
        "trajectory": r.trajectory,
        "trajectory_artifact": r.trajectory_artifact,
        "result": r.result,
    });
    if let Some(obj) = summary.as_object_mut() {
        if let Some(sl) = slice {
            obj.insert("slice".into(), json!(sl));
        }
        if let Some(tid) = &r.cli_thread_id {
            obj.insert("cli_thread_id".into(), json!(tid));
        }
        if let Some(q) = &r.pending_question {
            obj.insert("pending_question".into(), q.clone());
            obj.insert(
                "resume_hint".into(),
                json!(format!(
                    "Subagent paused via `ask`. Answer and continue it by calling subagent(role={:?}, resume_sid={:?}, task=\"<your answer>\").",
                    r.role, r.sid
                )),
            );
        }
        if let Some(ds) = &r.diff_stat {
            obj.insert("diff_stat".into(), json!(ds));
        }
        if let Some(pa) = &r.patch_artifact {
            obj.insert("patch_artifact".into(), json!(pa));
            obj.insert(
                "apply_hint".into(),
                json!(format!(
                    "Preview or apply patch via subagent(action=\"check\"|\"apply\", resume_sid={:?}).",
                    r.sid
                )),
            );
        }
        if let Some(app) = r.approved {
            obj.insert("approved".into(), json!(app));
        }
        if let Some(rs) = &r.review_summary {
            obj.insert("review_summary".into(), json!(rs));
        }
        if !r.blockers.is_empty() {
            obj.insert("blockers".into(), json!(r.blockers));
        }
        if !r.suggestions.is_empty() {
            obj.insert("suggestions".into(), json!(r.suggestions));
        }
    }
    (status, ok, raw_reply, summary)
}

enum SubagentAction {
    Run,
    CheckPatch,
    ApplyPatch,
}

struct SubagentSpec<'a> {
    action: SubagentAction,
    target_repo: Option<PathBuf>,
    role: Role,
    role_name: &'a str,
    task: &'a str,
    slice: Option<&'a str>,
    use_blackboard: bool,
    resume_sid: Option<&'a str>,
    fork_context: bool,
    model: Option<String>,
    effort: Option<String>,
    custom_prompt: Option<String>,
    allowed_paths: Vec<String>,
    background: bool,
    step_id: Option<String>,
    depends_on: Vec<String>,
}

struct SubagentOutcome<'a> {
    idx: usize,
    id: String,
    child_sid: Option<String>,
    model: Option<String>,
    status: &'static str,
    text: String,
    raw_reply: String,
    slice: Option<&'a str>,
    use_blackboard: bool,
    ok: bool,
    elapsed_secs: u64,
    role_name: &'a str,
    step_id: Option<String>,
}

/// Topologically layer valid call indices into parallel execution waves based on
/// optional `step_id` and `depends_on` references. Returns `(waves, errors)`.
fn plan_dag_waves(
    items: &[(usize, Option<String>, Vec<String>)],
) -> (Vec<Vec<usize>>, Vec<(usize, String)>) {
    let mut id_to_idx: HashMap<&str, usize> = HashMap::new();
    let mut dup_indices: HashSet<usize> = HashSet::new();
    let mut errors = Vec::new();
    for (idx, sid, _) in items {
        if let Some(s) = sid.as_deref() {
            if id_to_idx.insert(s, *idx).is_some() {
                dup_indices.insert(*idx);
                errors.push((*idx, format!("subagent DAG error: duplicate step_id {s:?}")));
            }
        }
    }
    let mut pending: Vec<(usize, Vec<usize>)> = Vec::new();
    for (idx, _, deps) in items {
        if dup_indices.contains(idx) {
            continue;
        }
        let mut dep_indices = Vec::new();
        let mut bad = None;
        for d in deps {
            match id_to_idx.get(d.as_str()) {
                Some(&di) if di == *idx => {
                    bad = Some(format!("subagent DAG cycle: step {d:?} depends on itself"));
                    break;
                }
                Some(&di) => dep_indices.push(di),
                None => {
                    bad = Some(format!(
                        "subagent DAG error: unknown depends_on step_id {d:?} in this batch"
                    ));
                    break;
                }
            }
        }
        if let Some(msg) = bad {
            errors.push((*idx, msg));
        } else {
            pending.push((*idx, dep_indices));
        }
    }
    let mut done: HashSet<usize> = HashSet::new();
    let mut waves = Vec::new();
    while !pending.is_empty() {
        let mut ready = Vec::new();
        let mut rest = Vec::new();
        for (idx, deps) in pending {
            if deps.iter().all(|d| done.contains(d)) {
                ready.push(idx);
            } else {
                rest.push((idx, deps));
            }
        }
        if ready.is_empty() {
            for (idx, _) in rest {
                errors.push((
                    idx,
                    "subagent DAG cycle or unsatisfied dependency detected".into(),
                ));
            }
            break;
        }
        for &idx in &ready {
            done.insert(idx);
        }
        waves.push(ready);
        pending = rest;
    }
    (waves, errors)
}

/// Compute topological-order transitive ancestor `step_id`s for each DAG node
/// (`A -> B -> C` yields `["A", "B"]` for `C`, deduplicated earliest-first) so
/// intermediate read-only or 0-edit hops never drop ancestor patches or receipts.
fn compute_dag_ancestors(
    items: &[(usize, Option<String>, Vec<String>)],
    waves: &[Vec<usize>],
) -> HashMap<usize, Vec<String>> {
    let mut by_idx: HashMap<usize, &[String]> = HashMap::new();
    let mut id_to_idx: HashMap<&str, usize> = HashMap::new();
    for (idx, step_id, deps) in items {
        by_idx.insert(*idx, deps.as_slice());
        if let Some(ref sid) = step_id {
            id_to_idx.insert(sid.as_str(), *idx);
        }
    }
    let mut out: HashMap<usize, Vec<String>> = HashMap::new();
    for wave in waves {
        for &idx in wave {
            let Some(direct_deps) = by_idx.get(&idx) else {
                continue;
            };
            let mut closure: Vec<String> = Vec::new();
            let mut seen: HashSet<String> = HashSet::new();
            for dep in *direct_deps {
                if let Some(&dep_idx) = id_to_idx.get(dep.as_str()) {
                    if let Some(ancestors) = out.get(&dep_idx) {
                        for anc in ancestors {
                            if seen.insert(anc.clone()) {
                                closure.push(anc.clone());
                            }
                        }
                    }
                }
                if seen.insert(dep.clone()) {
                    closure.push(dep.clone());
                }
            }
            out.insert(idx, closure);
        }
    }
    out
}

/// Format an upstream DAG receipt preserving both opening context and ending
/// conclusions/`Facts:` (never blindly chopping off the tail of a subagent report).
fn format_upstream_receipt(
    status: &str,
    role_name: &str,
    child_sid: Option<&str>,
    raw_reply: &str,
    facts: &[String],
) -> String {
    let csid_note = child_sid.map(|s| format!(" sid={s}")).unwrap_or_default();
    let trimmed = raw_reply.trim();
    let total_chars = trimmed.chars().count();
    let mut body = if total_chars <= 900 {
        trimmed.to_owned()
    } else {
        let head: String = trimmed.chars().take(420).collect();
        let tail: String = trimmed
            .chars()
            .skip(total_chars.saturating_sub(420))
            .collect();
        format!("{head}\n... [middle omitted] ...\n{tail}")
    };
    let missing_facts: Vec<&str> = facts
        .iter()
        .map(String::as_str)
        .filter(|f| {
            let core = f
                .split_once("] ")
                .map(|(_, rest)| rest)
                .unwrap_or(f);
            !body.contains(core)
        })
        .take(6)
        .collect();
    if !missing_facts.is_empty() {
        body.push_str("\nFacts:\n");
        for f in missing_facts {
            body.push_str("- ");
            body.push_str(f);
            body.push('\n');
        }
    }
    format!("status={status} role={role_name}{csid_note}\n{body}")
}

#[derive(Default)]
struct MidflightHarvester {
    delta_buf: String,
    pending_edits: HashMap<String, String>,
}

impl MidflightHarvester {
    fn observe(
        &mut self,
        ev: &Value,
        cid: &str,
        role: &str,
        slice: Option<&str>,
        board: &LivePeerBoard,
    ) {
        if ev.get("ev").and_then(Value::as_str) != Some("subagent.stream") {
            return;
        }
        let Some(child) = ev.get("child") else {
            return;
        };
        let kind = child.get("ev").and_then(Value::as_str).unwrap_or("");
        match kind {
            "tool.started" => {
                let tool = child.get("tool").and_then(Value::as_str).unwrap_or("");
                if matches!(tool, "edit" | "write" | "apply_patch") {
                    if let (Some(tid), Some(path)) = (
                        child.get("id").and_then(Value::as_str),
                        child
                            .get("args")
                            .and_then(|a| a.get("path"))
                            .and_then(Value::as_str),
                    ) {
                        self.pending_edits.insert(tid.to_owned(), path.to_owned());
                    }
                }
            }
            "tool.completed" => {
                if child.get("exit_code").and_then(Value::as_i64) == Some(0) {
                    if let Some(tid) = child.get("id").and_then(Value::as_str) {
                        if let Some(path) = self.pending_edits.remove(tid) {
                            let tag = match slice.filter(|s| !s.trim().is_empty()) {
                                Some(sl) => format!("[{role} @ {sl}]"),
                                None => format!("[{role}]"),
                            };
                            board.ingest_facts_from(
                                cid,
                                role,
                                slice,
                                vec![format!("{tag} [mid-flight edit] modified `{path}`")],
                            );
                        }
                    }
                }
            }
            "model.delta" => {
                if let Some(chunk) = child.get("text").and_then(Value::as_str) {
                    self.delta_buf.push_str(chunk);
                    while let Some(pos) = self.delta_buf.find('\n') {
                        let line = self.delta_buf[..pos].to_owned();
                        self.delta_buf.drain(..=pos);
                        if let Some(fact) = extract_midflight_fact_line(role, slice, &line) {
                            board.ingest_facts_from(cid, role, slice, vec![fact]);
                        }
                    }
                    if self.delta_buf.len() > 4096 {
                        self.delta_buf.clear();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Tools {
    fn ensure_blackboard_journal(&self, pool: &SubagentPool) -> PathBuf {
        if let Some(existing) = self.blackboard.journal_path() {
            if existing.is_file() {
                return existing;
            }
        }
        let path = match self.artifacts_dir.as_deref() {
            Some(dir) => dir.join("swarm-blackboard.jsonl"),
            None => pool
                .runs_root()
                .join(format!("swarm-blackboard-{}.jsonl", std::process::id())),
        };
        self.blackboard.ensure_journal(path)
    }

    pub(super) fn ingest_blackboard_facts(&mut self, facts: Vec<String>) {
        self.blackboard.ingest_facts(facts);
    }

    fn parse_subagent_args<'a>(&self, args: &'a Value) -> Result<SubagentSpec<'a>, String> {
        let action = match args.get("action").and_then(Value::as_str).unwrap_or("run") {
            "run" | "" => SubagentAction::Run,
            "check" => SubagentAction::CheckPatch,
            "apply" => SubagentAction::ApplyPatch,
            other => {
                return Err(format!(
                    "invalid subagent action {other:?}; expected run, check, or apply"
                ));
            }
        };
        if matches!(action, SubagentAction::ApplyPatch) && self.is_read_only() {
            return Err("refused: read-only mode cannot apply subagent patches".into());
        }
        if self.subagent_mode || std::env::var_os("TWIG_SUBAGENT").is_some() {
            return Err("subagent recursion is disabled; return a result to the parent".into());
        }
        let target_repo = match args
            .get("repo")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(r) => Some(crate::runtime::bot::resolve_workshop_repo(&self.worktree, r)?),
            None => None,
        };
        let agent_lookup_root = target_repo.as_deref().unwrap_or(&self.worktree);
        let role_name = args["role"].as_str().unwrap_or("code").trim();
        let (role, custom_def) = if matches!(action, SubagentAction::Run) {
            if let Ok(builtin) = role_name.parse::<Role>() {
                (builtin, None)
            } else if let Some(def) = resolve_custom_agent(agent_lookup_root, role_name) {
                let eff_role = if def.read_only && !def.base_role.read_only() {
                    Role::Scout
                } else {
                    def.base_role
                };
                (eff_role, Some(def))
            } else {
                return Err(format!(
                    "invalid subagent role {role_name:?} (expected code/test/scout/advisor/reviewer or a repo agent in .twig/agents/<name>.md)"
                ));
            }
        } else {
            (Role::Code, None)
        };
        if matches!(action, SubagentAction::Run) && self.is_read_only() && !role.read_only() {
            return Err(
                "refused: read-only mode only permits read-only subagents (scout, advisor, reviewer, or read_only repo agents)".into(),
            );
        }
        let mut allowed_paths = Vec::new();
        if let Some(arr) = args.get("allowed_paths").and_then(Value::as_array) {
            for item in arr.iter().take(16) {
                let Some(raw) = item.as_str() else {
                    return Err("invalid allowed_paths: entries must be non-empty relative path strings".into());
                };
                let norm = raw
                    .trim()
                    .replace('\\', "/")
                    .trim_start_matches("./")
                    .trim_end_matches('/')
                    .to_owned();
                if norm.is_empty() || norm.starts_with('/') || norm.contains("..") {
                    return Err(format!(
                        "refused: invalid allowed_paths entry {raw:?} (must stay inside worktree without `..`)"
                    ));
                }
                allowed_paths.push(norm);
            }
        }
        if let Some(ref def) = custom_def {
            if !def.allowed_paths.is_empty() {
                if allowed_paths.is_empty() {
                    allowed_paths = def.allowed_paths.clone();
                } else if let Some(outside) = allowed_paths
                    .iter()
                    .find(|p| !path_within_bounds(p, &def.allowed_paths))
                {
                    return Err(format!(
                        "refused: allowed_paths entry {outside:?} exceeds custom agent `{}` bounds ({})",
                        def.name,
                        def.allowed_paths.join(", ")
                    ));
                }
            }
        }
        let step_id = args
            .get("step_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let depends_on: Vec<String> = args
            .get("depends_on")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let background = args
            .get("background")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if background && (!depends_on.is_empty() || step_id.is_some()) {
            return Err("refused: `background: true` cannot be combined with DAG `step_id` or `depends_on`".into());
        }
        let model = args
            .get("model")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| custom_def.as_ref().and_then(|d| d.model.clone()));
        let effort = args
            .get("effort")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| custom_def.as_ref().and_then(|d| d.effort.clone()))
            .or_else(|| {
                resolve_tier_effort(
                    args.get("tier").and_then(Value::as_str),
                    role.as_str(),
                )
                .map(str::to_owned)
            });
        let custom_prompt = custom_def.as_ref().and_then(|d| {
            (!d.instructions.is_empty()).then(|| {
                format!(
                    "[Custom Repo Agent `{}` from `{}`]\n{}",
                    d.name, d.source, d.instructions
                )
            })
        });
        Ok(SubagentSpec {
            action,
            target_repo,
            role,
            role_name,
            task: args["task"].as_str().unwrap_or(""),
            slice: args
                .get("slice")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty()),
            use_blackboard: args
                .get("use_blackboard")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            resume_sid: args.get("resume_sid").and_then(Value::as_str),
            fork_context: args
                .get("fork_context")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            model,
            effort,
            custom_prompt,
            allowed_paths,
            background,
            step_id,
            depends_on,
        })
    }

    fn compose_subagent_task(
        spec: &SubagentSpec<'_>,
        board_ref: Option<&str>,
        ancestor_steps: &[String],
        upstream_notes: &HashMap<String, String>,
    ) -> String {
        let mut out = String::new();
        if let Some(cp) = spec.custom_prompt.as_deref() {
            out.push_str(cp);
            out.push_str("\n\n");
        }
        if let Some(sl) = spec.slice {
            out.push_str(&format!(
                "[Assigned Disjoint Slice: `{sl}` — focus strictly on this scope and end with `Facts:` bullets citing `path:line`]\n"
            ));
        }
        if !spec.allowed_paths.is_empty() {
            out.push_str(&format!(
                "[Hard Write Boundary — edits outside `{}` are refused by the runtime]\n",
                spec.allowed_paths.join(", ")
            ));
        }
        let steps_to_inject: Vec<&str> = if ancestor_steps.is_empty() {
            spec.depends_on.iter().map(String::as_str).collect()
        } else {
            ancestor_steps.iter().map(String::as_str).collect()
        };
        for dep in steps_to_inject {
            if let Some(note) = upstream_notes.get(dep) {
                let direct = spec.depends_on.iter().any(|d| d == dep);
                let header = if direct {
                    format!("[Upstream DAG step `{dep}` receipt]")
                } else {
                    format!("[Upstream DAG ancestor `{dep}` receipt (transitive)]")
                };
                out.push_str(&format!("{header}\n{note}\n\n"));
            }
        }
        if spec.use_blackboard {
            if let Some(board) = board_ref {
                out.push_str(board);
                out.push_str("\n\n");
            }
        }
        out.push_str(spec.task);
        out
    }

    /// Execute a batch of `subagent` tool calls with automatic DAG wave layering,
    /// transitive ancestor patch & receipt propagation, mid-flight blackboard journal
    /// sync, non-blocking `background: true` dispatch, `check`/`apply` patch landing,
    /// and out-of-band UI lifecycle streaming.
    pub fn run_subagents_batch(
        &mut self,
        calls: &[&ToolCall],
        parent_messages: Option<&[Value]>,
        control: Option<&Control>,
        emit: &mut dyn FnMut(Value),
    ) -> Vec<(String, Option<i32>)> {
        let mut parsed = Vec::with_capacity(calls.len());
        let mut call_ids = Vec::with_capacity(calls.len());
        for (idx, call) in calls.iter().enumerate() {
            let cid = if call.id.is_empty() {
                format!("sub-{idx}")
            } else {
                call.id.clone()
            };
            call_ids.push(cid);
            parsed.push(self.parse_subagent_args(&call.args));
        }

        let mut final_out: Vec<Option<(String, Option<i32>)>> = vec![None; calls.len()];
        let pool = match self.ensure_agent_pool() {
            Ok(p) => p,
            Err(e) => {
                return calls.iter().map(|_| (e.clone(), None)).collect();
            }
        };
        let board_journal = self.ensure_blackboard_journal(&pool);

        // Handle errors, patch check/apply actions, and immediate background dispatches first.
        let mut sync_items: Vec<(usize, Option<String>, Vec<String>)> = Vec::new();
        for idx in 0..parsed.len() {
            match &parsed[idx] {
                Err(e) => final_out[idx] = Some((e.clone(), None)),
                Ok(spec) => match spec.action {
                    SubagentAction::CheckPatch | SubagentAction::ApplyPatch => {
                        let apply = matches!(spec.action, SubagentAction::ApplyPatch);
                        let Some(sid) = spec.resume_sid.filter(|s| !s.trim().is_empty()) else {
                            final_out[idx] = Some((
                                "subagent check/apply requires `resume_sid` of the subagent".into(),
                                None,
                            ));
                            continue;
                        };
                        match inspect_or_apply_subagent_patch(
                            spec.target_repo.as_deref().unwrap_or(&self.worktree),
                            pool.runs_root(),
                            sid,
                            apply,
                        ) {
                            Ok(val) => {
                                final_out[idx] = Some((
                                    serde_json::to_string_pretty(&val).unwrap_or_default(),
                                    Some(0),
                                ));
                            }
                            Err(e) => final_out[idx] = Some((e, Some(1))),
                        }
                    }
                    SubagentAction::Run if spec.background && spec.depends_on.is_empty() => {
                        let (board_snap, board_seq) = if spec.use_blackboard {
                            self.blackboard.render_for_peer_with_seq(&call_ids[idx])
                        } else {
                            (None, 0)
                        };
                        let composed = Self::compose_subagent_task(
                            spec,
                            board_snap.as_deref(),
                            &[],
                            &HashMap::new(),
                        );
                        let eff_model = if spec.fork_context && spec.model.is_none() {
                            self.active_model.clone()
                        } else {
                            spec.model.clone()
                        };
                        let fork_cache_safe = spec.fork_context
                            && spec.target_repo.is_none()
                            && self.bot_tracker.is_none()
                            && parent_messages.is_some_and(|m| !m.is_empty())
                            && (spec.model.is_none() || eff_model == self.active_model);
                        let resp = self.bg_subagents.spawn(
                            pool.clone(),
                            spec.role,
                            spec.role_name.to_owned(),
                            composed,
                            spec.slice.map(str::to_owned),
                            spec.use_blackboard,
                            self.blackboard.clone(),
                            spec.use_blackboard.then(|| board_journal.clone()),
                            board_seq,
                            eff_model,
                            spec.effort.clone(),
                            spec.resume_sid.map(str::to_owned),
                            self.artifacts_dir.clone(),
                            spec.fork_context
                                .then_some(parent_messages)
                                .flatten()
                                .map(|m| m.to_vec()),
                            fork_cache_safe,
                            spec.target_repo.clone(),
                            (!spec.allowed_paths.is_empty())
                                .then(|| spec.allowed_paths.clone()),
                        );
                        emit(json!({
                            "ev": "task.started",
                            "id": resp["id"],
                            "command": format!("subagent({})", spec.role_name),
                            "running": self.running_tasks_count()
                        }));
                        final_out[idx] = Some((
                            serde_json::to_string_pretty(&resp).unwrap_or_default(),
                            Some(0),
                        ));
                    }
                    SubagentAction::Run => {
                        sync_items.push((idx, spec.step_id.clone(), spec.depends_on.clone()));
                    }
                },
            }
        }

        let (waves, dag_errors) = plan_dag_waves(&sync_items);
        let dag_ancestors = compute_dag_ancestors(&sync_items, &waves);
        for (idx, msg) in dag_errors {
            final_out[idx] = Some((msg, Some(1)));
        }

        let mut upstream_notes: HashMap<String, String> = HashMap::new();
        let mut upstream_patches: HashMap<String, PathBuf> = HashMap::new();
        let mut failed_steps: HashSet<String> = HashSet::new();
        for wave in waves {
            let mut active_wave = Vec::with_capacity(wave.len());
            for &idx in &wave {
                if let Ok(spec) = &parsed[idx] {
                    let failed_deps: Vec<&str> = spec
                        .depends_on
                        .iter()
                        .filter(|d| failed_steps.contains(d.as_str()))
                        .map(String::as_str)
                        .collect();
                    if !failed_deps.is_empty() {
                        if let Some(ref sid_key) = spec.step_id {
                            failed_steps.insert(sid_key.clone());
                        }
                        final_out[idx] = Some((
                            format!(
                                "subagent DAG step skipped: upstream dependency failed ({})",
                                failed_deps.join(", ")
                            ),
                            Some(1),
                        ));
                        continue;
                    }
                    active_wave.push(idx);
                    emit(json!({
                        "ev": "subagent.started",
                        "id": call_ids[idx],
                        "role": spec.role_name,
                        "task": spec.task,
                        "slice": spec.slice,
                        "model": spec.model,
                        "effort": spec.effort,
                        "parallel": wave.len() > 1
                    }));
                }
            }
            if active_wave.is_empty() {
                continue;
            }
            for &idx in &active_wave {
                if let Ok(spec) = &parsed[idx] {
                    if spec.use_blackboard {
                        self.blackboard.claim(
                            &call_ids[idx],
                            spec.role_name,
                            spec.slice,
                            &spec.allowed_paths,
                        );
                    }
                }
            }
            let live_board = &self.blackboard;
            let parent_artifacts = self.artifacts_dir.as_deref();
            let parent_model = self.active_model.as_deref();
            let is_bot_parent = self.bot_tracker.is_some();
            let journal_ref = board_journal.as_path();
            let (tx, rx) = std::sync::mpsc::channel::<Value>();
            let wave_results: Vec<(usize, Result<SubagentOutcome<'_>, String>)> =
                std::thread::scope(|s| {
                    let up_ref = &upstream_notes;
                    let up_patch_ref = &upstream_patches;
                    let anc_ref = &dag_ancestors;
                    let handles: Vec<_> = active_wave
                        .iter()
                        .map(|&idx| {
                            let spec = parsed[idx].as_ref().expect("validated");
                            let cid = call_ids[idx].clone();
                            let pool = pool.clone();
                            let tx = tx.clone();
                            let eff_model: Option<String> = if spec.fork_context && spec.model.is_none() {
                                parent_model.map(str::to_owned)
                            } else {
                                spec.model.clone()
                            };
                            let fork_cache_safe = spec.fork_context
                                && spec.target_repo.is_none()
                                && !is_bot_parent
                                && parent_messages.is_some_and(|m| !m.is_empty())
                                && (spec.model.is_none() || eff_model.as_deref() == parent_model);
                            let ancestors: Vec<String> = anc_ref
                                .get(&idx)
                                .cloned()
                                .unwrap_or_else(|| spec.depends_on.clone());
                            let dep_patches: Vec<PathBuf> = ancestors
                                .iter()
                                .filter_map(|d| up_patch_ref.get(d).cloned())
                                .collect();
                            let handle = s.spawn(move || {
                                let started = Instant::now();
                                let (peer_board, board_seq) = if spec.use_blackboard {
                                    live_board.render_for_peer_with_seq(&cid)
                                } else {
                                    (None, 0)
                                };
                                let composed_task = Self::compose_subagent_task(
                                    spec,
                                    peer_board.as_deref(),
                                    &ancestors,
                                    up_ref,
                                );
                                let harvester = Mutex::new(MidflightHarvester::default());
                                let event_cb = |mut ev: Value| {
                                    if spec.use_blackboard {
                                        if let Ok(mut h) = harvester.lock() {
                                            h.observe(
                                                &ev,
                                                &cid,
                                                spec.role_name,
                                                spec.slice,
                                                live_board,
                                            );
                                        }
                                    }
                                    if let Some(obj) = ev.as_object_mut() {
                                        obj.insert("id".into(), Value::String(cid.clone()));
                                        obj.insert(
                                            "role".into(),
                                            Value::String(spec.role_name.to_owned()),
                                        );
                                    }
                                    let _ = tx.send(ev);
                                };
                                let opts = SubagentRunOpts {
                                    allowed_paths: (!spec.allowed_paths.is_empty())
                                        .then_some(spec.allowed_paths.as_slice()),
                                    upstream_patches: &dep_patches,
                                    control,
                                    blackboard_file: spec.use_blackboard.then_some(journal_ref),
                                    blackboard_peer: spec.use_blackboard.then_some(cid.as_str()),
                                    blackboard_seq: board_seq,
                                    fork_cache_safe,
                                    target_repo: spec.target_repo.as_deref(),
                                };
                                let run = pool.run_resumable_live_opts(
                                    spec.role,
                                    &composed_task,
                                    eff_model.as_deref(),
                                    spec.effort.as_deref(),
                                    spec.resume_sid,
                                    parent_artifacts,
                                    spec.fork_context.then_some(parent_messages).flatten(),
                                    &opts,
                                    Some(&event_cb),
                                );
                                live_board.release(&cid);
                                let elapsed_secs = started.elapsed().as_secs();
                                match run {
                                    Ok(r) => {
                                        let child_sid = r.sid.clone();
                                        let (status, ok, raw_reply, summary) =
                                            format_subagent_summary(&r, spec.slice);
                                        if ok && spec.use_blackboard {
                                            live_board.ingest_facts_from(
                                                &cid,
                                                spec.role_name,
                                                spec.slice,
                                                extract_decisive_facts(
                                                    spec.role_name,
                                                    spec.slice,
                                                    &raw_reply,
                                                ),
                                            );
                                        }
                                        Ok(SubagentOutcome {
                                            idx,
                                            id: cid,
                                            child_sid: Some(child_sid),
                                            model: eff_model.clone(),
                                            status,
                                            text: serde_json::to_string_pretty(&summary)
                                                .unwrap_or_default(),
                                            raw_reply,
                                            slice: spec.slice,
                                            use_blackboard: spec.use_blackboard,
                                            ok,
                                            elapsed_secs,
                                            role_name: spec.role_name,
                                            step_id: spec.step_id.clone(),
                                        })
                                    }
                                    Err(e) => Ok(SubagentOutcome {
                                        idx,
                                        id: cid,
                                        child_sid: spec.resume_sid.map(str::to_owned),
                                        model: eff_model,
                                        status: "failed",
                                        text: format!("subagent error: {e}"),
                                        raw_reply: String::new(),
                                        slice: spec.slice,
                                        use_blackboard: false,
                                        ok: false,
                                        elapsed_secs,
                                        role_name: spec.role_name,
                                        step_id: spec.step_id.clone(),
                                    }),
                                }
                            });
                            (idx, handle)
                        })
                        .collect();
                    drop(tx);
                    for ev in rx {
                        emit(ev);
                    }
                    handles
                        .into_iter()
                        .map(|(idx, h)| {
                            (
                                idx,
                                h.join()
                                    .unwrap_or_else(|_| Err("subagent worker panicked".into())),
                            )
                        })
                        .collect()
                });

            for &idx in &active_wave {
                self.blackboard.release(&call_ids[idx]);
            }
            for (idx, res) in wave_results {
                match res {
                    Ok(done) => {
                        let facts = if done.ok {
                            extract_decisive_facts(done.role_name, done.slice, &done.raw_reply)
                        } else {
                            Vec::new()
                        };
                        if done.ok && done.use_blackboard && !facts.is_empty() {
                            self.blackboard.ingest_facts_from(
                                &done.id,
                                done.role_name,
                                done.slice,
                                facts.clone(),
                            );
                        }
                        if let Some(ref sid_key) = done.step_id {
                            if !done.ok {
                                failed_steps.insert(sid_key.clone());
                            } else if let Some(ref csid) = done.child_sid {
                                let pfile = pool
                                    .runs_root()
                                    .join(format!("{csid}-runs"))
                                    .join(format!("subagent-{csid}.patch"));
                                if pfile.is_file() {
                                    upstream_patches.insert(sid_key.clone(), pfile);
                                }
                            }
                            upstream_notes.insert(
                                sid_key.clone(),
                                format_upstream_receipt(
                                    done.status,
                                    done.role_name,
                                    done.child_sid.as_deref(),
                                    &done.raw_reply,
                                    &facts,
                                ),
                            );
                        }
                        let err_note = (!done.ok).then(|| {
                            done.text
                                .strip_prefix("subagent error:")
                                .unwrap_or(&done.text)
                                .trim()
                                .lines()
                                .next()
                                .unwrap_or("failed")
                                .chars()
                                .take(48)
                                .collect::<String>()
                        });
                        emit(json!({
                            "ev": "subagent.completed",
                            "id": done.id,
                            "sid": done.child_sid,
                            "model": done.model,
                            "role": done.role_name,
                            "status": done.status,
                            "ok": done.ok,
                            "elapsed_secs": done.elapsed_secs,
                            "error": err_note
                        }));
                        final_out[done.idx] = Some((done.text, done.ok.then_some(0)));
                    }
                    Err(msg) => {
                        if let Ok(spec) = &parsed[idx] {
                            if let Some(ref sid_key) = spec.step_id {
                                failed_steps.insert(sid_key.clone());
                            }
                        }
                        final_out[idx] = Some((msg, Some(1)));
                    }
                }
            }
        }

        let out: Vec<(String, Option<i32>)> = final_out
            .into_iter()
            .map(|o| o.unwrap_or_else(|| ("subagent skipped".into(), None)))
            .collect();
        if let Some((_, code)) = out.last() {
            self.last_exit_code = *code;
        }
        out
    }

    pub(super) fn delegate(
        &mut self,
        args: &Value,
        control: Option<&Control>,
        emit: &mut dyn FnMut(Value),
    ) -> String {
        let dummy = ToolCall {
            id: String::new(),
            name: "subagent".into(),
            args: args.clone(),
        };
        let mut results = self.run_subagents_batch(&[&dummy], None, control, emit);
        let (text, code) = results
            .pop()
            .unwrap_or_else(|| ("subagent failed".into(), None));
        self.last_exit_code = code;
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dag_waves_layer_scout_before_code_and_detect_cycles() {
        let items = vec![
            (0, Some("s1".into()), vec![]),
            (1, Some("s2".into()), vec![]),
            (2, Some("c1".into()), vec!["s1".into(), "s2".into()]),
            (3, Some("r1".into()), vec!["c1".into()]),
        ];
        let (waves, errs) = plan_dag_waves(&items);
        assert!(errs.is_empty(), "unexpected errors: {errs:?}");
        assert_eq!(waves, vec![vec![0, 1], vec![2], vec![3]]);

        let cyclic = vec![
            (0, Some("a".into()), vec!["b".into()]),
            (1, Some("b".into()), vec!["a".into()]),
            (2, Some("c".into()), vec!["missing".into()]),
        ];
        let (cwaves, cerrs) = plan_dag_waves(&cyclic);
        assert!(cwaves.is_empty());
        assert_eq!(cerrs.len(), 3);
    }

    #[test]
    fn subagent_patch_check_and_apply_is_atomic_and_fail_closed() {
        let dir = std::env::temp_dir().join(format!(
            "twig-patch-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let repo = dir.join("repo");
        let runs = dir.join("runs");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(runs.join("sub-1-runs")).unwrap();
        let git = |args: &[&str]| {
            let st = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .status()
                .unwrap();
            assert!(st.success(), "git {args:?} failed");
        };
        git(&["init", "-q"]);
        git(&["config", "user.name", "twig"]);
        git(&["config", "user.email", "twig@localhost"]);
        std::fs::write(repo.join("hello.txt"), "hello\n").unwrap();
        git(&["add", "hello.txt"]);
        git(&["commit", "-qm", "init"]);

        let patch = "diff --git a/hello.txt b/hello.txt\n--- a/hello.txt\n+++ b/hello.txt\n@@ -1 +1,2 @@\n hello\n+world\n";
        std::fs::write(runs.join("sub-1-runs").join("subagent-sub-1.patch"), patch).unwrap();

        let checked = inspect_or_apply_subagent_patch(&repo, &runs, "sub-1", false).unwrap();
        assert_eq!(checked["has_patch"], true);
        assert_eq!(checked["clean"], true);
        assert_eq!(checked["applied"], false);

        let applied = inspect_or_apply_subagent_patch(&repo, &runs, "sub-1", true).unwrap();
        assert_eq!(applied["applied"], true);
        assert_eq!(
            std::fs::read_to_string(repo.join("hello.txt")).unwrap(),
            "hello\nworld\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dag_transitive_ancestors_receipt_tail_and_midflight_harvest_work() {
        // Chain A -> B -> C and diamond A -> B, A -> C, B+C -> D
        let items = vec![
            (0, Some("a".into()), vec![]),
            (1, Some("b".into()), vec!["a".into()]),
            (2, Some("c".into()), vec!["a".into()]),
            (3, Some("d".into()), vec!["b".into(), "c".into()]),
            (4, Some("e".into()), vec!["d".into()]),
        ];
        let (waves, errs) = plan_dag_waves(&items);
        assert!(errs.is_empty());
        let ancestors = compute_dag_ancestors(&items, &waves);
        assert_eq!(ancestors[&0], Vec::<String>::new());
        assert_eq!(ancestors[&1], vec!["a"]);
        assert_eq!(ancestors[&3], vec!["a", "b", "c"]);
        assert_eq!(ancestors[&4], vec!["a", "b", "c", "d"]);

        // Long receipt preserves both opening context and tail Facts/conclusion
        let long_reply = format!(
            "OPENING_SUMMARY: changed parser.\n{}\nFacts:\n- src/parser.rs:210 handles nested quotes.\nFINAL_VERDICT: READY",
            "x".repeat(1_400)
        );
        let facts = extract_decisive_facts("code", Some("parser"), &long_reply);
        let receipt = format_upstream_receipt("ok", "code", Some("sid-a"), &long_reply, &facts);
        assert!(receipt.contains("OPENING_SUMMARY"));
        assert!(receipt.contains("FINAL_VERDICT: READY"));
        assert!(receipt.contains("src/parser.rs:210"));

        // MidflightHarvester publishes streamed [Fact] lines and completed file edits live
        let board = LivePeerBoard::default();
        let mut h = MidflightHarvester::default();
        h.observe(
            &json!({
                "ev": "subagent.stream",
                "child": {"ev": "tool.started", "id": "t1", "tool": "edit", "args": {"path": "src/auth.rs"}}
            }),
            "sub-1",
            "code",
            Some("auth"),
            &board,
        );
        h.observe(
            &json!({
                "ev": "subagent.stream",
                "child": {"ev": "tool.completed", "id": "t1", "exit_code": 0}
            }),
            "sub-1",
            "code",
            Some("auth"),
            &board,
        );
        h.observe(
            &json!({
                "ev": "subagent.stream",
                "child": {"ev": "model.delta", "text": "[Fact] Token verifier moved to src/auth.rs:55\n"}
            }),
            "sub-1",
            "code",
            Some("auth"),
            &board,
        );
        let snap = board.facts_snapshot();
        assert!(snap.iter().any(|f| f.contains("[mid-flight edit] modified `src/auth.rs`")));
        assert!(snap.iter().any(|f| f.contains("Token verifier moved to src/auth.rs:55")));
    }

    #[test]
    fn cache_safe_fork_matches_parent_schema_and_system_byte_for_byte() {
        let dir = std::env::temp_dir().join(format!(
            "twig-fork-prefix-{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (parent, mut normal_child, mut forked_child) = (Tools::new(&dir), Tools::new(&dir), Tools::new(&dir));
        normal_child.subagent_mode = true;
        forked_child.subagent_mode = true;
        forked_child.fork_cache_safe = true;
        // Normal subagent uses subagent-only `ask` schema; cache-safe fork preserves byte-identical prefix.
        assert_ne!(parent.schema(), normal_child.schema());
        assert_ne!(parent.static_system_addendum(), normal_child.static_system_addendum());
        assert_eq!(parent.schema(), forked_child.schema());
        assert_eq!(parent.static_system_addendum(), forked_child.static_system_addendum());
        // Runtime still refuses `ask_user` inside a cache-safe forked subagent.
        let refusal = forked_child.run_live(
            &ToolCall { id: "call-ask".into(), name: "ask_user".into(), args: json!({"question": "Pick one", "options": ["A", "B"]}) },
            &Control::default(),
            &mut |_| {},
        );
        assert!(refusal.contains("refused: delegated subagents cannot prompt the human"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
