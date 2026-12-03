//! Worktree-confined tool execution with a narrow external interface.
//!
//! Access restrictions (`read_only_mask` combining permanent guard narrowing and
//! user-toggled `/plan` mode) stay private behind behavioral methods, and skill
//! metadata is queried via `SkillIndex::summary_json()`, avoiding field leaks.

pub mod artifact;
mod code_intel;
pub(crate) mod dap;
mod fs;
mod inspect;
mod lsp;
pub mod memory;
mod orchestrate;
pub(crate) mod undo;
pub mod web_io;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use self::code_intel::outline_stateless;
use self::fs::{glob_stateless, grep_stateless, read_stateless, FileSnapshot};
pub(crate) use self::inspect::{normalize_ask_payload, normalize_todo_items};
use super::guidance::{SkillIndex, SkillStore};
use super::mcp::McpRegistry;
use super::policy::Tier;
use super::subagent::{SubagentConfig, SubagentPool};
use super::tasks::TaskManager;
use crate::config::HarnessConfig;
use crate::control::Control;
use crate::exec::{isolation, run_live_with_env as exec_run_live_with_env, Owner};
use crate::llm::ToolCall;

const GUARD_RO: u8 = 0b00001;
const PLAN_RO: u8 = 0b00010;
const GATE_EDITS: u8 = 0b00100;
const EXEC_RO: u8 = 0b01000;
const NO_TOOLS: u8 = 0b10000;
const MINIMAL_MODE: u8 = 0b10_0000;

pub struct Tools {
    worktree: PathBuf,
    read_only_mask: u8,
    timeout: Duration,
    max_output: usize,
    read_max_lines: usize,
    bash_description: String,
    read_description: String,
    groups: Vec<Owner>,
    last_exit_code: Option<i32>,
    isolation: bool,
    network: bool,
    skills: Option<SkillIndex>,
    mcp: Option<McpRegistry>,
    agent_pool: Option<SubagentPool>,
    agent_concurrency: usize,
    artifacts_dir: Option<PathBuf>,
    parent_sid: Option<String>,
    active_model: Option<String>,
    subagent_mode: bool,
    fork_cache_safe: bool,
    tasks: TaskManager,
    bg_subagents: orchestrate::BgSubagentRegistry,
    blackboard: super::blackboard::LivePeerBoard,
    blackboard_cursor: Option<super::blackboard::BlackboardCursor>,
    bot_tracker: Option<super::bot::BotTurnTracker>,
    undo_stack: Vec<FileSnapshot>,
    read_stamps: HashMap<PathBuf, (u128, u64)>,
    seen_subdir_docs: HashSet<PathBuf>,
    pinned_files: Vec<String>,
    enforce_read_guard: bool,
    auto_approve: bool,
}

impl Tools {
    pub fn new(worktree: impl Into<PathBuf>) -> Self {
        Self::with_config(worktree, &HarnessConfig::default())
    }

    pub fn with_config(worktree: impl Into<PathBuf>, cfg: &HarnessConfig) -> Self {
        let worktree: PathBuf = worktree.into();
        let skills = SkillIndex::discover_default(&worktree);
        let mcp = McpRegistry::discover(&worktree);
        let tasks = TaskManager::new(worktree.clone(), cfg.isolation, cfg.network);
        let bot_tracker = super::bot::BotTurnTracker::from_worktree(&worktree);
        let init_mask = if std::env::var("TWIG_MINIMAL_HARNESS").ok().as_deref() == Some("1") { MINIMAL_MODE } else { 0 };
        Self {
            worktree,
            read_only_mask: init_mask,
            timeout: Duration::from_secs(cfg.bash_timeout_secs),
            max_output: cfg.max_output,
            read_max_lines: cfg.read_max_lines,
            bash_description: cfg.bash_description.clone(),
            read_description: cfg.read_description.clone(),
            groups: Vec::new(),
            last_exit_code: None,
            isolation: cfg.isolation,
            network: cfg.network,
            skills,
            mcp,
            agent_pool: None,
            agent_concurrency: cfg.subagent_concurrency,
            artifacts_dir: None,
            parent_sid: None,
            active_model: None,
            subagent_mode: std::env::var_os("TWIG_SUBAGENT").is_some(),
            fork_cache_safe: std::env::var_os("TWIG_FORK_CACHE_SAFE").is_some(),
            tasks,
            bg_subagents: orchestrate::BgSubagentRegistry::default(),
            blackboard: super::blackboard::LivePeerBoard::default(),
            blackboard_cursor: super::blackboard::BlackboardCursor::from_env(),
            bot_tracker,
            undo_stack: Vec::new(),
            read_stamps: HashMap::new(),
            seen_subdir_docs: HashSet::new(),
            pinned_files: Vec::new(),
            enforce_read_guard: true,
            auto_approve: false,
        }
    }

    pub fn set_auto_approve(&mut self, enabled: bool) {
        self.auto_approve = enabled;
    }

    pub fn pinned_files(&self) -> &[String] {
        &self.pinned_files
    }

    pub fn set_pinned_files(&mut self, files: Vec<String>) {
        self.pinned_files = files;
    }

    pub fn handle_pin_command(&mut self, input: &str) -> Option<Result<String, String>> {
        crate::runtime::repo_map::handle_pin_command(&self.worktree, &mut self.pinned_files, input)
    }

    pub fn with_artifacts_dir(mut self, dir: PathBuf) -> Self {
        self.artifacts_dir = Some(dir);
        self
    }

    pub fn artifacts_dir(&self) -> Option<&Path> {
        self.artifacts_dir.as_deref()
    }

    pub fn transcript_dir(&self) -> Option<PathBuf> {
        self.artifacts_dir.as_ref().map(|d| match &self.parent_sid { Some(s) => d.join(s), None => d.clone() })
    }

    pub fn with_session_context(
        mut self,
        artifacts_dir: PathBuf,
        parent_sid: impl Into<String>,
    ) -> Self {
        self.artifacts_dir = Some(artifacts_dir);
        let p = parent_sid.into();
        if !p.trim().is_empty() {
            self.parent_sid = Some(p);
        }
        self
    }

    pub fn with_read_guard(mut self, enabled: bool) -> Self {
        self.enforce_read_guard = enabled;
        self
    }

    /// Re-scan project & global skills on disk (e.g. after `/skills enable` or `/evolve`).
    pub fn reload_skills(&mut self) {
        self.skills = SkillIndex::discover_default(&self.worktree);
    }

    pub fn worktree(&self) -> &Path {
        &self.worktree
    }

    pub fn is_subagent(&self) -> bool {
        self.subagent_mode
    }

    pub fn set_active_model(&mut self, model: &str) {
        let trimmed = model.trim();
        if !trimmed.is_empty() {
            self.active_model = Some(trimmed.to_owned());
        }
    }

    /// Pull unsynced mid-flight blackboard facts AND coalesced background subagent
    /// completion / unanswered-question notices appended since the last model call.
    pub fn poll_blackboard_delta(&mut self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(delta) = self.blackboard_cursor.as_mut().and_then(|c| c.poll_delta()) {
            parts.push(delta);
        }
        if let Some(bg) = self.bg_subagents.poll_coalesced_completions() {
            parts.push(bg);
        }
        (!parts.is_empty()).then(|| parts.join("\n\n"))
    }

    /// Pull initial or changed Bot Home context (`SOUL.md`, `MEMORY.md`, workshops, items).
    pub fn poll_bot_delta(&mut self, messages: &[Value]) -> Option<String> {
        let has_prior = messages.iter().any(|m| {
            m["content"]
                .as_str()
                .is_some_and(|s| s.contains("[Bot Home Context —"))
        });
        let sid = self.parent_sid.clone();
        self.bot_tracker
            .as_mut()?
            .poll_turn_context(sid.as_deref(), has_prior)
    }

    /// Degrade the toolset to read-only mode permanently (e.g. when the progress guard narrows).
    pub fn restrict_read_only(&mut self) {
        self.read_only_mask |= GUARD_RO;
    }

    /// Clear transient guard narrowing on a fresh user turn while preserving `/plan` read-only.
    pub fn clear_guard_narrow(&mut self) {
        self.read_only_mask &= !GUARD_RO;
    }

    /// Toggle user-controlled read-only planning mode without ever weakening a guard latch.
    /// Returns whether the toolset is effectively read-only afterward.
    pub fn apply_plan_mode(&mut self, enabled: bool) -> bool {
        if enabled {
            self.read_only_mask |= PLAN_RO;
            self.read_only_mask &= !GATE_EDITS;
        } else {
            self.read_only_mask &= !PLAN_RO;
        }
        self.is_read_only()
    }

    /// Configure interactive permission mode (`plan` read-only vs `gate_edits` review-before-edit)
    /// inside the unified bitmask without weakening any active guard latch.
    pub fn configure_mode(&mut self, plan: bool, gate_edits: bool) -> (bool, bool) {
        if plan {
            self.read_only_mask |= PLAN_RO;
            self.read_only_mask &= !GATE_EDITS;
        } else {
            self.read_only_mask &= !PLAN_RO;
            if gate_edits {
                self.read_only_mask |= GATE_EDITS;
            } else {
                self.read_only_mask &= !GATE_EDITS;
            }
        }
        (self.is_read_only(), self.gates_edits())
    }

    /// Configure pure permission read-only mode (`--read-only` / read-only subagents)
    /// without activating the interactive `/plan` artifact approval workflow.
    pub fn set_exec_read_only(&mut self, enabled: bool) -> bool {
        if enabled {
            self.read_only_mask |= EXEC_RO;
            self.read_only_mask &= !GATE_EDITS;
        } else {
            self.read_only_mask &= !EXEC_RO;
        }
        self.is_read_only()
    }

    /// Toggle pure-reasoning mode (`--no-tools`): omits tool schemas and tool addenda.
    pub fn set_no_tools(&mut self, enabled: bool) {
        if enabled {
            self.read_only_mask |= NO_TOOLS | EXEC_RO;
        } else {
            self.read_only_mask &= !NO_TOOLS;
        }
    }

    pub fn is_no_tools(&self) -> bool {
        (self.read_only_mask & NO_TOOLS) != 0
    }

    pub fn set_minimal_mode(&mut self, enabled: bool) {
        if enabled { self.read_only_mask |= MINIMAL_MODE; } else { self.read_only_mask &= !MINIMAL_MODE; }
    }

    pub fn is_minimal_mode(&self) -> bool {
        (self.read_only_mask & MINIMAL_MODE) != 0
    }

    pub fn is_read_only(&self) -> bool {
        (self.read_only_mask & (GUARD_RO | PLAN_RO | EXEC_RO)) != 0
    }

    pub fn gates_edits(&self) -> bool {
        (self.read_only_mask & GATE_EDITS) != 0
    }

    /// Frozen system prompt instructions owned by the toolset (never varies per turn,
    /// keeping the KV prompt cache prefix 100% stable across a session).
    pub fn static_system_addendum(&self) -> String {
        if self.is_no_tools() {
            return String::new();
        }
        if self.is_minimal_mode() {
            return String::from("\nYou operate inside a minimal loop via `bash(command, timeout_secs?, description?)`. Nothing else is decided for you. Your editable context is stored in `$TWIG_TRANSCRIPT_PATH` (`{\"items\": [...]}`), written after every turn; you may edit it via bash to remove, shorten, or reorganize stale items, or insert `{\"type\": \"image_url\", \"image_url\": {\"url\": \"path/to/img.png\"}}` to visually inspect local images, and your edited version is loaded automatically (rolling back to `transcript.last_good.json` if malformed). After each turn one `[harness]` line reports turn count, context tokens, cumulative in/cached/out tokens, cost, and elapsed time.");
        }
        let mut out = String::from(
            "\nYou run inside the twig harness. Prefer outline/read/edit/write/apply_patch/grep/glob over shell cat/sed/grep; \
             use outline(path=...) to map large files or directories before paginating with read(start_line=..., limit=...); \
             always read an existing file before editing or overwriting it; \
             inspect clipped outputs via read(path=\"artifact:<file>\") or past sessions via read(path=\"session:<sid>\"); \
             use task for long/interactive background commands, web_search/web_fetch for live external docs, memory(action=\"search\"|\"save\") for durable cross-session facts (wrapped as reference_only) or memory(action=\"collapse\"|\"expand\") to proactively fold noisy completed exploration turns into a tagged summary while keeping the prompt-cache prefix intact, ask_user for structured human multiple-choice decisions, parallel subagent batches (including repo-defined `.twig/agents/<name>.md` specialists via `agent=\"...\"` and DAG `depends_on` patch propagation) for exploration/coding/review, and papercut for harness defects; \
             when using todo for multi-step work, update it as steps finish and mark all completed steps `completed` before sending your final reply. \
             Skills use 3 tiers (.twig/skills > ~/.config/twig/skills, cold vault ~/.local/share/twig-skills-vault); \
             manage via `twig skill <list|enable|disable|add|doctor>`, call `skill(name=\"twig\")` anytime for the full CLI/ACP/Web/hook/RCI reference, and load `skill-creator` when authoring skills. \
             User controls: /pin <file>, /unpin, /pins, /plan (Shift+Tab), /roles, /operator, /dual-plan, /btw, /walkthrough, /rewind (Esc×2), /undo, /skills, $skill-name, /evolve, /verify, !cmd, @file.",
        );
        if self.subagent_mode && !self.fork_cache_safe {
            out.push_str(
                " You run as a delegated subagent: your tool trajectory is visible to the parent agent. \
                  If blocked on a genuine requirement ambiguity or cross-slice decision that only the parent agent can resolve, \
                  call `ask(question=..., context=..., options=[...])` instead of guessing; your turn pauses cleanly until the parent replies.",
            );
        } else {
            out.push_str(
                " Subagent results include inline `trajectory` steps, `trajectory_artifact` (`read(path=\"artifact:...\")`), and `session_ref` (`read(path=\"session:<sid>\")`); \
                  if a subagent pauses with `status: \"awaiting_parent\"`, inspect `pending_question` and answer via `subagent(role=..., resume_sid=..., task=\"...\")`.",
            );
        }
        if let Some(skills) = &self.skills {
            out.push_str(&skills.static_prompt_block());
        }
        if let Some(mcp) = &self.mcp {
            let names = mcp.server_names_summary();
            if !names.is_empty() {
                out.push_str(&format!(
                    "\nConfigured MCP servers (use mcp tool for tools, prompts/skills, and resources): {names}"
                ));
            }
        }
        out
    }

    pub fn mcp_server_names(&self) -> Option<String> {
        self.mcp.as_ref().map(|m| m.server_names_summary()).filter(|s| !s.is_empty())
    }

    pub fn dynamic_turn_reminders(&self, input: &str) -> Vec<String> {
        if self.is_no_tools() || self.is_minimal_mode() {
            return Vec::new();
        }
        let mut items = Vec::new();
        if let Some(skills) = &self.skills {
            if let Some(shortlist) = skills.dynamic_turn_matches(input) {
                items.push(shortlist);
            }
        }
        if let Some(pin_ctx) =
            crate::runtime::repo_map::format_pinned_files_context(&self.worktree, &self.pinned_files)
        {
            items.push(pin_ctx);
        }
        if (self.read_only_mask & PLAN_RO) != 0 {
            items.push(
                "Plan mode is active (read-only). Explore the codebase, analyze requirements, and publish a concrete step-by-step plan via `artifact(action=\"create\", kind=\"plan\", request_feedback=true, title=..., content=...)` so the user can review, comment, or click Approve & Proceed. Do not modify repo files or run mutating commands.".into(),
            );
        } else if (self.read_only_mask & EXEC_RO) != 0 {
            items.push(
                "Read-only mode is active: inspect files and answer directly without modifying repository files or running mutating commands.".into(),
            );
        }
        items
    }

    /// System prompt instructions owned by the active tool configuration
    /// (retained for compatibility; combines static + dynamic parts).
    pub fn system_addendum_for(&self, input: &str) -> String {
        let mut out = self.static_system_addendum();
        for rem in self.dynamic_turn_reminders(input) {
            out.push('\n');
            out.push_str(&rem);
        }
        out
    }

    /// Compact one-line summary of the active harness environment for the TUI welcome header.
    pub fn env_summary(&self) -> String {
        let (active, vault) = SkillStore::default_for(Some(&self.worktree)).counts();
        let skills_part = if vault > 0 {
            format!("skills {active} (+{vault} vault)")
        } else {
            format!("skills {active}")
        };
        let loaded_docs: Vec<&str> = ["AGENTS.md", "CLAUDE.md", ".twig/preferences.md"]
            .into_iter()
            .filter(|rel| {
                std::fs::metadata(self.worktree.join(rel))
                    .is_ok_and(|m| m.is_file() && m.len() > 0)
            })
            .collect();
        let docs_part = if loaded_docs.is_empty() {
            "prefs /init".to_owned()
        } else {
            format!("docs {}", loaded_docs.join(", "))
        };
        let mcp_part = match &self.mcp {
            Some(reg) => {
                let names = reg.server_names_summary();
                if names.is_empty() {
                    "mcp 0 (paused)".to_owned()
                } else {
                    format!("mcp {names}")
                }
            }
            None => "mcp 0".to_owned(),
        };
        let is_iso_wt = self.worktree.join(".git").is_file();
        let iso = crate::exec::isolation::describe_isolation(self.isolation, is_iso_wt);
        let (is_proj, non_proj_reason) = crate::runtime::repo_map::is_project_workspace(&self.worktree);
        let ws_warn = if is_proj {
            String::new()
        } else {
            format!(
                " | ! {} (switch project via --repo)",
                non_proj_reason.unwrap_or("non-project dir")
            )
        };
        let pins_part = if self.pinned_files.is_empty() {
            String::new()
        } else {
            format!(" | pins {}", self.pinned_files.len())
        };
        format!("{skills_part} | {docs_part} | {mcp_part}{pins_part} | {}{ws_warn}", iso.label)
    }

    pub fn schema(&self) -> Value {
        let bash_tool = json!({"type": "function", "function": {
            "name": "bash",
            "description": self.bash_description,
            "parameters": {"type": "object",
                           "properties": {
                               "command": {"type": "string"},
                               "timeout_secs": {"type": "integer", "description": "Optional command timeout in seconds (1..86400)."},
                               "description": {"type": "string", "description": "Optional concise human-readable summary of what this command does."}
                           },
                           "required": ["command"]}}});
        if self.is_minimal_mode() {
            return json!([bash_tool]);
        }
        let mut list = vec![
            bash_tool,
            json!({"type": "function", "function": {
                "name": "read",
                "description": format!("{} Returns at most {} lines. Optional 1-based start_line and limit paginate large files, `artifact:<file>` outputs, or `session:<sid>` transcripts.",
                                       self.read_description, self.read_max_lines),
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "start_line": {"type": "integer"},
                                   "limit": {"type": "integer"}
                               },
                               "required": ["path"]}}}),
            json!({"type": "function", "function": {
                "name": "edit",
                "description": "Edit an existing file in the worktree via exact old_string->new_string (unique unless replace_all=true) OR hash-verified line anchors from read() (start_anchor=\"42:a3\", optional end_anchor=\"58:f1\") to replace lines without echoing old_string. Returns a unified diff.",
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "old_string": {"type": "string"},
                                   "new_string": {"type": "string"},
                                   "replace_all": {"type": "boolean"},
                                   "start_anchor": {"type": "string"},
                                   "end_anchor": {"type": "string"}
                               },
                               "required": ["path", "new_string"]}}}),
            json!({"type": "function", "function": {
                "name": "write",
                "description": "Create or overwrite a file inside the worktree (existing files must be read first). Prefer edit or apply_patch for surgical changes.",
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "content": {"type": "string"}
                               },
                               "required": ["path", "content"]}}}),
            json!({"type": "function", "function": {
                "name": "apply_patch",
                "description": "Apply a multi-file patch (`*** Begin Patch` ... `*** End Patch` with `*** Add File: <path>`, `*** Update File: <path>` + `@@` hunks, or `*** Delete File: <path>`). Existing files must be read first.",
                "parameters": {"type": "object",
                               "properties": {
                                   "patch": {"type": "string"}
                               },
                               "required": ["patch"]}}}),
            json!({"type": "function", "function": {
                "name": "grep",
                "description": "Search text across files in the worktree (skips .git, target, node_modules). Returns path:line: text matches.",
                "parameters": {"type": "object",
                               "properties": {
                                   "pattern": {"type": "string"},
                                   "path": {"type": "string"},
                                   "glob": {"type": "string"},
                                   "ignore_case": {"type": "boolean"}
                               },
                               "required": ["pattern"]}}}),
            json!({"type": "function", "function": {
                "name": "glob",
                "description": "Find files matching a glob pattern (*, **, ?) inside the worktree.",
                "parameters": {"type": "object",
                               "properties": {
                                   "pattern": {"type": "string"},
                                   "path": {"type": "string"}
                               },
                               "required": ["pattern"]}}}),
            json!({"type": "function", "function": {
                "name": "outline",
                "description": "Codebase structural map: (1) list definitions with line numbers; (2) pass `symbol` for `[def]` & caller xrefs; (3) `mode=\"hierarchy\"` (+ optional `symbol`) traces cross-file inheritance, subclasses & overridden methods; (4) `deps=true` maps imports; (5) `lsp=true` queries compiler LSP.",
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "symbol": {"type": "string"},
                                   "mode": {"type": "string", "enum": ["symbols", "xrefs", "deps", "hierarchy"]},
                                   "deps": {"type": "boolean"},
                                   "lsp": {"type": "boolean"}
                               }}}}),
            json!({"type": "function", "function": {
                "name": "todo",
                "description": "Create or update the live multi-step task progress checklist shown to the user. Always send the full ordered list: mark the active step `in_progress`, mark finished steps `completed` as each step finishes, and BEFORE writing your final reply call `todo` one last time to mark all finished steps `completed`.",
                "parameters": {"type": "object",
                               "properties": {
                                   "items": {
                                       "type": "array",
                                       "items": {
                                           "type": "object",
                                           "properties": {
                                               "content": {"type": "string"},
                                               "status": {"type": "string", "enum": ["pending", "in_progress", "completed"]}
                                           },
                                           "required": ["content", "status"]
                                       }
                                   }
                               },
                               "required": ["items"]}}}),
            json!({"type": "function", "function": {
                "name": "papercut",
                "description": "Report a concrete tool, skill or harness defect you encountered. Give what you tried, expected, observed, and a recovery or proposed fix. Report once per issue, then continue working.",
                "parameters": {"type":"object", "additionalProperties": false,
                    "properties": {
                        "component":{"type":"string"}, "attempted":{"type":"string"},
                        "expected":{"type":"string"}, "actual":{"type":"string"},
                        "recovery":{"type":"string"}},
                    "required":["component","attempted","expected","actual","recovery"]}}}),
            json!({"type":"function","function":{"name":"skill","description":"List/search project & global skill metadata (optional query), load one named skill body (`name`), or read a bundled Layer-3 reference file inside that skill (`name` + `file`, e.g. `file=\"references/guide.md\"`). Pass `name=\"twig\"` anytime to load twig's complete built-in CLI, subagent, hook, verify, web, and RCI reference guide.",
                "parameters":{"type":"object","properties":{"name":{"type":"string"},"file":{"type":"string"},"query":{"type":"string"}}}}}),
            json!({"type":"function","function":{"name":"task","description":"Manage asynchronous background shell tasks (start a long-running build/test/server, send stdin input, poll status, wait for completion, cancel, or list active tasks).",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["start","send","status","wait","cancel","list"]},"command":{"type":"string"},"id":{"type":"string"},"input":{"type":"string"},"timeout_secs":{"type":"integer"}},"required":["action"]}}}),
            dap::schema(),
            json!({"type":"function","function":{"name":"artifact","description":"Create, surgically patch, read, list, or delete persistent versioned artifacts (`html`, `markdown`, `plan`, `svg`, `mermaid`) served at `/artifacts/<id>` and in the Web Preview Dock. Prefer `artifact` over raw chat code fences for interactive HTML apps/dashboards (`await window.twig.db.get/set(key, val)` persists JSON state across reloads; `window.twig.comment(text, target)` sends user feedback), diagrams (`mermaid`/`svg`), walkthroughs (`markdown`), and executable plans (`kind=\"plan\"`, `request_feedback=true`). Use `action=\"patch\"` (`old_string` -> `new_string`) for incremental updates.",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["create","update","patch","read","list","delete"]},"id":{"type":"string"},"title":{"type":"string"},"kind":{"type":"string","enum":["html","markdown","plan","svg","mermaid"]},"content":{"type":"string"},"old_string":{"type":"string"},"new_string":{"type":"string"},"replace_all":{"type":"boolean"},"label":{"type":"string"},"request_feedback":{"type":"boolean"},"version":{"type":"integer"},"all":{"type":"boolean"}}}}}),
            json!({"type":"function","function":{"name":"web_fetch","description":"Fetch a public HTTP/HTTPS URL (SSRF-guarded, redirects validated, HTML converted cleanly to Markdown) when inspecting live docs, changelogs, or web pages.",
                "parameters":{"type":"object","properties":{"url":{"type":"string"},"max_chars":{"type":"integer"}},"required":["url"]}}}),
            json!({"type":"function","function":{"name":"web_search","description":"Search the public web (zero API key required; honors TWIG_SEARCH_URL if set) and return top titles, URLs, and snippets.",
                "parameters":{"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer"}},"required":["query"]}}}),
            json!({"type":"function","function":{"name":"memory","description":"Unified long-term & working-context memory: (1) cross-session L1/L0 memory (`search` via BM25+time-decay, `save` with secret scrubbing & `supersedes`, `list`, `forget` tombstone, `dream` consolidation into `.twig/preferences.md`); (2) model-driven context folding (`spans` lists numbered collapsible turns with byte sizes; `collapse` folds completed intermediate turns or an exact contiguous `start_turn`..=`end_turn` range into `summary` and archives raw turns to `artifact:fold-<tag>.json` while keeping prefix KV-cache hot; `expand` recalls raw archived messages by `tag`).",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["search","save","list","forget","dream","spans","collapse","expand"]},"query":{"type":"string"},"content":{"type":"string"},"summary":{"type":"string","description":"Distilled summary (>= 8 chars) of completed intermediate turns when action=\"collapse\"."},"tag":{"type":"string","description":"Short archive tag for action=\"collapse\" or action=\"expand\" (e.g. \"auth-scan\")."},"turns":{"type":"integer","description":"Optional max number of completed intermediate assistant/tool turns to fold when action=\"collapse\"."},"start_turn":{"type":"integer","description":"Optional 1-based start turn index from action=\"spans\" for exact-range action=\"collapse\"."},"end_turn":{"type":"integer","description":"Optional 1-based inclusive end turn index from action=\"spans\" for exact-range action=\"collapse\"."},"scope":{"type":"string","enum":["project","global","all"]},"kind":{"type":"string","enum":["explicit","observed","candidate"]},"tags":{"type":"array","items":{"type":"string"}},"supersedes":{"type":"string"},"id":{"type":"string"},"limit":{"type":"integer"}}}}}),
        ];
        if self.subagent_mode && !self.fork_cache_safe {
            list.push(json!({
                "type": "function",
                "function": {
                    "name": "ask",
                    "description": "Ask the parent/coordinator agent a clarifying question, architectural decision, or cross-slice fact when blocked on genuine ambiguity. Pauses your turn cleanly and yields your question + trajectory to the parent agent, which will reply and resume your session.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "question": {"type": "string", "description": "Clear, specific question for the parent agent."},
                            "context": {"type": "string", "description": "Relevant file:line evidence or trade-offs discovered so far."},
                            "options": {"type": "array", "items": {"type": "string"}, "description": "Optional concrete options for the parent agent to choose from."}
                        },
                        "required": ["question"]
                    }
                }
            }));
        } else {
            let custom_names: Vec<String> =
                crate::runtime::subagent::discover_custom_agents(&self.worktree)
                    .into_iter()
                    .map(|a| a.name)
                    .collect();
            let role_desc = if custom_names.is_empty() {
                "Built-in role (`code`, `test`, `scout`, `advisor`, `reviewer`) or repo-defined custom agent from `.twig/agents/<name>.md` / `.claude/agents/<name>.md`.".to_owned()
            } else {
                format!(
                    "Built-in role (`code`, `test`, `scout`, `advisor`, `reviewer`) or repo-defined custom agent ({}).",
                    custom_names.join(", ")
                )
            };
            list.push(json!({"type":"function","function":{"name":"subagent","description":"Delegate a bounded task in an isolated Git worktree (scout/advisor/reviewer are OS read-only, 6 concurrent; code/test are 2 concurrent; custom repo agents from `.twig/agents/*.md` / `.claude/agents/*.md` inherit their declared role, paths, and model), or inspect/apply a finished subagent's patch (`action=\"check\"|\"apply\"` + `resume_sid`). From a Bot Home, pass `repo` (path or owned workspace label) to dispatch isolated worktree workers into any workshop repository without touching your Home Desk. Concurrent peers share a live swarm blackboard, `tier` (`fast`|`balanced`|`deep`|`auto`) controls reasoning budget, `background: true` runs asynchronously, and `step_id` + `depends_on` executes multi-wave DAGs.",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["run","check","apply"]},"repo":{"type":"string","description":"Target workshop repository path or owned workspace label when dispatching/applying from a Bot Home."},"role":{"type":"string","description":role_desc},"task":{"type":"string"},"slice":{"type":"string"},"allowed_paths":{"type":"array","items":{"type":"string"}},"background":{"type":"boolean"},"step_id":{"type":"string"},"depends_on":{"type":"array","items":{"type":"string"}},"use_blackboard":{"type":"boolean"},"resume_sid":{"type":"string"},"fork_context":{"type":"boolean"},"model":{"type":"string","description":"Optional model ID or local CLI bridge (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, or `cli:<runner>:<submodel>`)."},"tier":{"type":"string","enum":["fast","balanced","deep","auto"],"description":"Optional reasoning-budget tier preset (`fast` -> low for bounded scout/worker execution, `balanced` -> medium, `deep` -> xhigh for planning/review, `auto` -> role-adaptive) when `effort` is omitted."},"effort":{"type":"string","enum":["off","low","medium","high","xhigh","max","ultra"]}},"required":[]}}}));
            list.push(json!({"type":"function","function":{"name":"ask_user","description":"Present 1..4 structured single- or multi-select multiple-choice questions to the human user when genuine product/architecture trade-offs need user choice. Pauses the turn cleanly and resumes with the user's selected answer(s).",
                "parameters":{"type":"object","properties":{"questions":{"type":"array","items":{"type":"object","properties":{"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"multi_select":{"type":"boolean"}},"required":["question","options"]}},"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"multi_select":{"type":"boolean"}}}}}));
            if self.bot_tracker.is_some() && !self.subagent_mode {
                list.push(json!({"type":"function","function":{"name":"bot","description":"Manage this Bot Home's durable memory (`remember`, `forget`), `SOUL.md` (`soul_update`), active deliverables & owner questions (`item_list`, `item_add`, `item_set`, `item_done`), owned workshop repositories (`workspaces`, `takeover`, `release_workspace`), or sibling bots (`list_bots`).",
                    "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["status","remember","forget","soul_update","item_list","item_add","item_set","item_done","workspaces","takeover","release_workspace","list_bots"]},"fact":{"type":"string"},"content":{"type":"string"},"id":{"type":"integer"},"title":{"type":"string"},"done_means":{"type":"string"},"status":{"type":"string","enum":["in_progress","needs_you","waiting","done","cancelled"]},"repo":{"type":"string"},"goal":{"type":"string"},"worker_sid":{"type":"string"},"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"note":{"type":"string"},"all":{"type":"boolean"}},"required":["action"]}}}));
            }
        }
        if self
            .mcp
            .as_ref()
            .is_some_and(|reg| !reg.server_names_summary().is_empty())
        {
            list.push(json!({
                "type": "function",
                "function": {
                    "name": "mcp",
                    "description": "Interact with a configured MCP server: call a tool, or list/load prompts (skills over MCP) and resources via action=tools|call|prompts|get_prompt|resources|read_resource.",
                    "parameters": {
                        "type": "object",
                        "properties": {
                            "server": {"type": "string"},
                            "action": {"type": "string", "enum": ["call", "tools", "prompts", "get_prompt", "resources", "read_resource"]},
                            "tool": {"type": "string"},
                            "prompt": {"type": "string"},
                            "uri": {"type": "string"},
                            "arguments": {"type": "object"}
                        },
                        "required": ["server"]
                    }
                }
            }));
        }
        Value::Array(list)
    }

    pub fn list_mcp(&mut self, params: &Value) -> Result<Value, String> {
        let action = params.get("action").and_then(Value::as_str).unwrap_or("list");
        if action != "list" {
            let msg = McpRegistry::configure_project_file(&self.worktree, params)?;
            self.mcp = McpRegistry::discover(&self.worktree);
            let mut report = match &mut self.mcp {
                Some(reg) => reg.list_report(),
                None => json!({"servers": []}),
            };
            report["notice"] = json!(msg);
            return Ok(report);
        }
        Ok(match &mut self.mcp {
            Some(reg) => reg.list_report(),
            None => json!({"servers": []}),
        })
    }

    pub fn list_tasks(&self) -> Value {
        let mut base = self.tasks.list();
        let bg = self.bg_subagents.list_snapshots();
        if !bg.is_empty() {
            if let Some(arr) = base.get_mut("tasks").and_then(Value::as_array_mut) {
                arr.extend(bg);
            }
            base["running"] = json!(self.running_tasks_count());
        }
        base
    }

    /// Behavioral RPC façade for the RCI Split-Fact Blackboard (`list` / `add` / `clear`)
    /// paired with the repository's active `.twig/notes/` role-card generation status.
    pub fn blackboard_rpc(&mut self, params: &Value) -> Value {
        let rci_status = super::blackboard::status_report(&self.worktree);
        match params["action"].as_str().unwrap_or("list") {
            "clear" => {
                let n = self.blackboard.clear_facts();
                json!({
                    "cleared": n,
                    "facts": [],
                    "active_claims": self.blackboard.claims_snapshot(),
                    "rci_status": rci_status
                })
            }
            "add" => {
                if let Some(fact) = params["fact"].as_str() {
                    self.blackboard.add_manual(fact);
                }
                json!({
                    "facts": self.blackboard.facts_snapshot(),
                    "active_claims": self.blackboard.claims_snapshot(),
                    "rci_status": rci_status
                })
            }
            _ => json!({
                "facts": self.blackboard.facts_snapshot(),
                "active_claims": self.blackboard.claims_snapshot(),
                "rci_status": rci_status
            }),
        }
    }

    pub fn cancel_task(&mut self, params: &Value) -> Result<Value, String> {
        let id = params["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("tasks.cancel requires task id")?;
        let snap = if self.bg_subagents.contains(id) {
            self.bg_subagents.cancel(id)?
        } else {
            self.tasks.cancel(id)?
        };
        Ok(json!({
            "cancelled": snap,
            "running": self.running_tasks_count(),
            "tasks": self.list_tasks()["tasks"],
        }))
    }

    pub fn running_tasks_count(&self) -> usize {
        self.tasks.running_count() + self.bg_subagents.running_count()
    }

    /// Clip at the tool boundary: head and tail survive, the middle is elided.
    pub fn clip(&self, text: &str) -> String {
        self.clip_for_call("", text)
    }

    fn save_output_artifact(&self, call_id: &str, text: &str) -> String {
        if call_id.is_empty() {
            return String::new();
        }
        let Some(dir) = &self.artifacts_dir else {
            return String::new();
        };
        let safe_id: String = call_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .take(48)
            .collect();
        let fname = format!("tool-{safe_id}.txt");
        let full_path = dir.join(&fname);
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&full_path, text).is_ok() {
            let total_lines = text.lines().count();
            if self.is_minimal_mode() {
                format!("; full output ({total_lines} lines) saved to {}", full_path.display())
            } else {
                format!("; full output ({total_lines} lines) saved to artifact:{fname} - inspect via read(path=\"artifact:{fname}\", start_line=...)")
            }
        } else {
            String::new()
        }
    }

    /// Clip oversized tool output while saving the full text to an artifact side-channel
    /// readable via `read(path="artifact:<file>", start_line=...)`.
    pub fn clip_for_call(&self, call_id: &str, text: &str) -> String {
        if text.len() <= self.max_output {
            return text.to_string();
        }
        let saved_hint = self.save_output_artifact(call_id, text);
        slice_head_tail(text, self.max_output / 2, self.max_output / 2, &saved_hint)
    }

    /// Tool-aware output clipper: folds verbose test/build runner chatter aggressively
    /// (preserving full failure tracebacks on non-zero exit) while spilling full logs to `artifact:`.
    pub fn clip_tool_output(
        &self,
        tool_name: &str,
        call_id: &str,
        text: &str,
        exit_code: Option<i32>,
    ) -> String {
        if tool_name == "bash" && text.len() > 3_200 && looks_like_test_or_build_log(text) {
            let saved_hint = self.save_output_artifact(call_id, text);
            if exit_code == Some(0) {
                let cap = self.max_output.min(1_500);
                return slice_head_tail(text, cap / 3, cap.saturating_sub(cap / 3), &saved_hint);
            }
            let digest = extract_failure_digest(text, 2_200);
            if !digest.is_empty() {
                let head = slice_prefix_utf8(text, 420);
                let tail = slice_suffix_utf8(text, 850);
                return format!(
                    "{head}\n... [verbose test/build log folded{saved_hint}] ...\n[Failure & Traceback Digest]\n{digest}\n...\n{tail}"
                );
            }
        }
        self.clip_for_call(call_id, text)
    }

    pub fn skill_metadata(&self) -> String {
        self.skills
            .as_ref()
            .map(SkillIndex::summary_json)
            .unwrap_or_default()
    }

    pub fn last_exit_code(&self) -> Option<i32> {
        self.last_exit_code
    }

    /// Errors are data: the model gets text back either way.
    pub fn run(&mut self, call: &ToolCall) -> String {
        self.run_live(call, &Control::default(), &mut |_| {})
    }

    pub fn run_live(&mut self, call: &ToolCall, control: &Control, emit: &mut dyn FnMut(Value)) -> String {
        control.wait_tools_gate();
        self.last_exit_code = None;
        match call.name.as_str() {
            "bash" => {
                let cmd = call.args.get("command").and_then(Value::as_str).unwrap_or("");
                let to = call.args.get("timeout_secs").and_then(Value::as_u64);
                self.run_bash(&call.id, cmd, to, control, emit)
            }
            "read" => self.read(
                call.args.get("path").and_then(Value::as_str).unwrap_or(""),
                call.args
                    .get("start_line")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
                call.args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize),
            ),
            "edit" => self.edit(
                call.args.get("path").and_then(Value::as_str).unwrap_or(""),
                call.args.get("old_string").and_then(Value::as_str).unwrap_or(""),
                call.args.get("new_string").and_then(Value::as_str).unwrap_or(""),
                call.args.get("replace_all").and_then(Value::as_bool).unwrap_or(false),
                call.args.get("start_anchor").and_then(Value::as_str),
                call.args.get("end_anchor").and_then(Value::as_str),
            ),
            "write" => self.write_file(
                call.args.get("path").and_then(Value::as_str).unwrap_or(""),
                call.args
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            ),
            "apply_patch" => self.apply_patch(
                call.args.get("patch").and_then(Value::as_str).unwrap_or(""),
            ),
            "grep" => self.grep(
                call.args
                    .get("pattern")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                call.args.get("path").and_then(Value::as_str),
                call.args.get("glob").and_then(Value::as_str),
                call.args
                    .get("ignore_case")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            ),
            "glob" => self.glob(
                call.args
                    .get("pattern")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                call.args.get("path").and_then(Value::as_str),
            ),
            "outline" => {
                let (out, code) = outline_stateless(
                    &self.worktree,
                    call.args.get("path").and_then(Value::as_str),
                    call.args.get("symbol").and_then(Value::as_str),
                    call.args.get("deps").and_then(Value::as_bool).unwrap_or(false),
                    call.args.get("lsp").and_then(Value::as_bool).unwrap_or(false),
                    call.args.get("mode").and_then(Value::as_str),
                );
                self.last_exit_code = code;
                out
            }
            "papercut" => {
                match memory::record_papercut(&self.worktree, &call.args, self.parent_sid.as_deref())
                {
                    Ok(msg) => {
                        self.last_exit_code = Some(0);
                        msg
                    }
                    Err(e) => e,
                }
            }
            "skill" => resolve_skill_call(&self.worktree, self.skills.as_ref(), &call.args),
            "todo" => self.update_todo(&call.args, emit),
            "mcp" => {
                let action = call.args["action"].as_str().unwrap_or("call");
                if self.is_read_only() && matches!(action, "call" | "") {
                    return self.read_only_refusal();
                }
                match &mut self.mcp {
                    Some(reg) => {
                        let server = call.args["server"].as_str().unwrap_or("");
                        let target = match action {
                            "get_prompt" => call.args["prompt"]
                                .as_str()
                                .or_else(|| call.args["tool"].as_str())
                                .unwrap_or(""),
                            "read_resource" => call.args["uri"]
                                .as_str()
                                .or_else(|| call.args["tool"].as_str())
                                .unwrap_or(""),
                            _ => call.args["tool"].as_str().unwrap_or(""),
                        };
                        let args = call
                            .args
                            .get("arguments")
                            .cloned()
                            .unwrap_or_else(|| json!({}));
                        match reg.invoke(server, action, target, args, control) {
                            Ok(out) => {
                                self.last_exit_code = Some(0);
                                if matches!(action, "call" | "read_resource" | "")
                                    && !target.trim().is_empty()
                                {
                                    crate::runtime::mcp::spill_large_output(
                                        &self.worktree,
                                        server,
                                        target,
                                        out,
                                    )
                                } else {
                                    out
                                }
                            }
                            Err(e) => format!("mcp error: {e}"),
                        }
                    }
                    None => {
                        "no MCP servers configured in .twig/mcp.json or ~/.config/twig/mcp.json"
                            .into()
                    }
                }
            }
            "subagent" => self.delegate(&call.args, Some(control), emit),
            "ask" => {
                let Some(payload) = normalize_ask_payload(&call.args) else {
                    return "invalid ask: `question` must contain 1..4000 bytes".into();
                };
                self.last_exit_code = Some(0);
                emit(json!({
                    "ev": "subagent.ask",
                    "id": call.id,
                    "question": payload
                }));
                "[Question sent to parent agent — pausing turn until parent replies]".into()
            }
            "task" => self.run_task(&call.args, control, emit),
            "dap" => {
                if self.is_read_only() && !dap::is_read_only_action(&call.args) {
                    return self.read_only_refusal();
                }
                let (out, code) = dap::invoke_tool(&call.args, &self.worktree);
                self.last_exit_code = Some(code);
                out
            }
            "artifact" => {
                let (out, code) = artifact::invoke_tool(
                    &call.args,
                    self.artifacts_dir.as_deref(),
                    self.parent_sid.as_deref(),
                    &self.worktree,
                    emit,
                );
                self.last_exit_code = Some(code);
                out
            }
            "web_fetch" | "web_search" => {
                let (out, code) = web_io::execute_web_tool(&call.name, &call.args, self.network);
                self.last_exit_code = Some(code);
                out
            }
            "memory" => {
                let act = call.args.get("action").and_then(Value::as_str).unwrap_or("search");
                if self.is_read_only() && matches!(act, "save" | "forget" | "dream") {
                    return self.read_only_refusal();
                }
                match act {
                    "spans" => {
                        self.last_exit_code = Some(0);
                        "0 collapsible spans available outside active turn context.".into()
                    }
                    "collapse" => {
                        let ok_sum = call
                            .args
                            .get("summary")
                            .and_then(Value::as_str)
                            .is_some_and(|s| s.trim().chars().count() >= 8);
                        if !ok_sum {
                            self.last_exit_code = Some(1);
                            "memory collapse error: `summary` (>= 8 chars) is required".into()
                        } else {
                            self.last_exit_code = Some(0);
                            "context collapse queued for end of turn batch".into()
                        }
                    }
                    "expand" => {
                        let tag = call.args.get("tag").and_then(Value::as_str).unwrap_or("");
                        match crate::runtime::context::expand_model_span(
                            self.artifacts_dir.as_deref(),
                            tag,
                        ) {
                            Ok(text) => {
                                self.last_exit_code = Some(0);
                                text
                            }
                            Err(e) => {
                                self.last_exit_code = Some(1);
                                format!("memory expand error: {e}")
                            }
                        }
                    }
                    _ => {
                        let (out, code) = memory::invoke_tool(
                            &call.args,
                            &self.worktree,
                            self.parent_sid.as_deref(),
                        );
                        self.last_exit_code = Some(code);
                        out
                    }
                }
            }
            "ask_user" => {
                if self.subagent_mode {
                    self.last_exit_code = Some(1);
                    "refused: delegated subagents cannot prompt the human directly; return your question or blockers to the parent agent".into()
                } else if self.auto_approve {
                    self.last_exit_code = Some(0);
                    "[Unattended --auto-approve mode: no human is attached. Choose the safest reasonable engineering default and proceed.]".into()
                } else {
                    match web_io::normalize_ask_user_args(&call.args) {
                        Ok(norm) => {
                            self.last_exit_code = Some(0);
                            serde_json::to_string(&norm).unwrap_or_default()
                        }
                        Err(e) => {
                            self.last_exit_code = Some(1);
                            e
                        }
                    }
                }
            }
            "bot" => {
                let (out, code) =
                    super::bot::invoke_bot_tool(&self.worktree, self.bot_tracker.as_mut(), &call.args);
                self.last_exit_code = Some(code);
                out
            }
            other => format!("no such tool {other:?}"),
        }
    }

    fn run_bash(
        &mut self,
        call_id: &str,
        raw: &str,
        timeout_secs: Option<u64>,
        control: &Control,
        emit: &mut dyn FnMut(Value),
    ) -> String {
        if raw.trim().is_empty() {
            return "refused: empty command".into();
        }
        if self.is_read_only() && !self.isolation {
            return self.read_only_refusal();
        }
        let eff_timeout = timeout_secs
            .map(|s| Duration::from_secs(s.clamp(1, 86_400)))
            .unwrap_or(self.timeout);
        let t0 = std::time::Instant::now();
        let isolated = if self.isolation {
            match isolation::shell(&self.worktree, raw, self.network, self.is_read_only()) {
                Ok(s) => Some(s),
                Err(e) => return format!("isolation error: {e}"),
            }
        } else {
            None
        };
        let pre_stamps: Vec<(PathBuf, (u128, u64))> = self
            .read_stamps
            .iter()
            .map(|(p, &s)| (p.clone(), s))
            .collect();
        let command = isolated.as_deref().unwrap_or(raw);
        let id = call_id.to_owned();
        let wt_env = self.worktree.display().to_string();
        let tr_env = self.transcript_dir().map(|d| d.join("transcript.json").display().to_string());
        let mut env_pairs: Vec<(&str, &str)> = vec![("TWIG_WORKTREE", wt_env.as_str())];
        if let Some(ref tp) = tr_env { env_pairs.push(("TWIG_TRANSCRIPT_PATH", tp.as_str())); }
        if let Some(ref sid) = self.parent_sid {
            env_pairs.push(("TWIG_SESSION_ID", sid.as_str()));
        }
        match exec_run_live_with_env(
            &self.worktree,
            command,
            &env_pairs,
            eff_timeout,
            control,
            &mut |text| emit(json!({"ev": "tool.output", "id": id, "text": text})),
        ) {
            Ok(out) => {
                self.last_exit_code = out.exit_code;
                if let Some(owner) = out.owner {
                    self.groups.push(owner);
                }
                let mut base = if out.text.trim().is_empty() {
                    format!("(exit {}, no output)", out.exit_code.unwrap_or(-1))
                } else if out.exit_code != Some(0) && !out.timed_out {
                    format!("{}\n[exit {}]", out.text, out.exit_code.unwrap_or(-1))
                } else {
                    out.text
                };
                if out.exit_code == Some(0) {
                    let verified =
                        crate::runtime::steward::mark_verified_features_on_bash_ok(&self.worktree, raw);
                    if !verified.is_empty() {
                        base.push_str(&format!(
                            "\n[verified .twig/features.json: {} -> passed: true]",
                            verified.join(", ")
                        ));
                    }
                } else if let Some(h) = crate::runtime::steward::remediation_hint_for_error(
                    "bash",
                    &base,
                    out.exit_code,
                ) {
                    base.push('\n');
                    base.push_str(h);
                }
                if !pre_stamps.is_empty() {
                    let canon_root = self
                        .worktree
                        .canonicalize()
                        .unwrap_or_else(|_| self.worktree.clone());
                    let mut changed_rels = Vec::new();
                    for (path, old_stamp) in pre_stamps {
                        if fs::file_stamp(&path) != Some(old_stamp) {
                            let rel = path
                                .strip_prefix(&canon_root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .into_owned();
                            changed_rels.push(rel);
                        }
                    }
                    changed_rels.sort();
                    if !changed_rels.is_empty() {
                        let shown: Vec<&str> = changed_rels.iter().take(6).map(String::as_str).collect();
                        base.push_str(&format!(
                            "\n[note: this command modified previously read file(s): {} — call read() again before editing]",
                            shown.join(", ")
                        ));
                    }
                }
                if self.is_minimal_mode() {
                    base.push_str(&format!("\n[resource: {}ms, exit {}]", t0.elapsed().as_millis(), out.exit_code.unwrap_or(-1)));
                }
                base
            }
            Err(e) => format!("spawn: {e}"),
        }
    }

    fn update_todo(&mut self, args: &Value, emit: &mut dyn FnMut(Value)) -> String {
        let Some(items) = args.get("items").and_then(Value::as_array) else {
            return "invalid todo: expected items array".into();
        };
        let (normalized, completed) = normalize_todo_items(items);
        emit(json!({"ev": "todo.updated", "items": normalized}));
        self.last_exit_code = Some(0);
        if completed < normalized.len() {
            format!(
                "todo updated ({completed}/{} completed — call `todo` as steps finish and mark all completed steps `completed` before your final reply)",
                normalized.len()
            )
        } else {
            format!("todo updated ({completed}/{} completed)", normalized.len())
        }
    }

    fn run_task(&mut self, args: &Value, control: &Control, emit: &mut dyn FnMut(Value)) -> String {
        let action = args["action"].as_str().unwrap_or("list");
        let res = match action {
            "start" => {
                let cmd = args["command"].as_str().unwrap_or("");
                let r = self.tasks.start(cmd, self.is_read_only());
                if let Ok(ref snap) = r {
                    emit(json!({
                        "ev": "task.started",
                        "id": snap["id"],
                        "command": snap["command"],
                        "running": self.running_tasks_count()
                    }));
                }
                r
            }
            "status" => {
                let id = args["id"].as_str().unwrap_or("");
                if self.bg_subagents.contains(id) {
                    self.bg_subagents.status(id).map(|(snap, facts)| {
                        self.ingest_blackboard_facts(facts);
                        snap
                    })
                } else {
                    self.tasks.status(id)
                }
            }
            "send" => {
                let id = args["id"].as_str().unwrap_or("");
                let input = args["input"].as_str().unwrap_or("");
                self.tasks.send_input(id, input, self.is_read_only())
            }
            "wait" => {
                let id = args["id"].as_str().unwrap_or("");
                let secs = args["timeout_secs"].as_u64().unwrap_or(30);
                let r = if self.bg_subagents.contains(id) {
                    self.bg_subagents.wait(id, secs, control).map(|(snap, facts)| {
                        self.ingest_blackboard_facts(facts);
                        snap
                    })
                } else {
                    self.tasks.wait(id, secs, control)
                };
                if let Ok(ref snap) = r {
                    if snap["status"] != "running" {
                        emit(json!({
                            "ev": "task.completed",
                            "id": snap["id"],
                            "status": snap["status"],
                            "exit_code": snap["exit_code"],
                            "elapsed_secs": snap["elapsed_secs"],
                            "running": self.running_tasks_count()
                        }));
                    }
                }
                r
            }
            "cancel" => {
                let id = args["id"].as_str().unwrap_or("");
                let r = if self.bg_subagents.contains(id) {
                    self.bg_subagents.cancel(id)
                } else {
                    self.tasks.cancel(id)
                };
                if let Ok(ref snap) = r {
                    emit(json!({
                        "ev": "task.completed",
                        "id": snap["id"],
                        "status": "cancelled",
                        "exit_code": snap["exit_code"],
                        "elapsed_secs": snap["elapsed_secs"],
                        "running": self.running_tasks_count()
                    }));
                }
                r
            }
            "list" => Ok(self.list_tasks()),
            other => Err(format!(
                "invalid task action {other:?}; expected start, send, status, wait, cancel, or list"
            )),
        };
        match res {
            Ok(val) => {
                self.last_exit_code = Some(0);
                serde_json::to_string_pretty(&val).unwrap_or_default()
            }
            Err(e) => {
                self.last_exit_code = Some(1);
                format!("task error: {e}")
            }
        }
    }

    pub(super) fn ensure_agent_pool(&mut self) -> Result<SubagentPool, String> {
        if self.agent_pool.is_none() {
            let cfg = SubagentConfig {
                concurrency: self.agent_concurrency,
                timeout: self.timeout.max(Duration::from_secs(300)),
                max_output_bytes: 64_000,
                network: self.network,
                ..SubagentConfig::for_repo(&self.worktree).map_err(|e| e.to_string())?
            };
            self.agent_pool = Some(
                SubagentPool::new_for_parent(cfg, self.parent_sid.clone())
                    .map_err(|e| format!("subagent setup: {e}"))?,
            );
        }
        Ok(self.agent_pool.as_ref().unwrap().clone())
    }
}

fn resolve_skill_call(worktree: &Path, skills: Option<&SkillIndex>, args: &Value) -> String {
    if let Some(name) = args["name"].as_str() {
        let sub_file = args["file"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if sub_file.is_none() && !name.contains('/') {
            if let Some(index) = skills {
                if let Ok(body) = index.load(name) {
                    return body;
                }
            }
        }
        let spec = match sub_file {
            Some(rel) => format!("{name}/{}", rel.trim_start_matches('/')),
            None => name.to_owned(),
        };
        SkillStore::default_for(Some(worktree))
            .load_any(&spec)
            .map(|(body, _)| body)
            .unwrap_or_else(|e| format!("skill error: {e}"))
    } else if let Some(index) = skills {
        match args["query"].as_str() {
            Some(q) if !q.trim().is_empty() => index.search_json(q),
            _ => index.summary_json(),
        }
    } else {
        "No project or global skills enabled; check `twig skill list` for cold-vault skills.".into()
    }
}

impl Tools {
    pub fn is_parallel_readonly(call: &ToolCall, tier: Tier) -> bool {
        tier == Tier::Auto
            && matches!(
                call.name.as_str(),
                "read" | "grep" | "glob" | "outline" | "skill" | "bash" | "web_fetch" | "web_search"
            )
    }

    /// Execute consecutive `Tier::Auto` read-only tool calls concurrently while
    /// preserving exact deterministic output ordering and updating `read_stamps` /
    /// subdirectory instruction latches afterward.
    pub fn run_readonly_batch(&mut self, calls: &[&ToolCall], control: &Control) -> Vec<(String, Option<i32>)> {
        control.wait_tools_gate();
        struct RoItem {
            text: String,
            exit_code: Option<i32>,
            touched: Option<(PathBuf, PathBuf)>,
            owner: Option<Owner>,
        }

        let worktree = &self.worktree;
        let artifacts = self.artifacts_dir.as_deref();
        let read_max = self.read_max_lines;
        let skills = self.skills.as_ref();
        let is_ro = self.is_read_only();
        let ro_refusal = if is_ro {
            if (self.read_only_mask & PLAN_RO) != 0 {
                "refused: plan mode is active, toolset is read-only"
            } else if (self.read_only_mask & GUARD_RO) != 0 {
                "refused: guard is narrow, toolset is read-only"
            } else {
                "refused: read-only mode is active, toolset cannot mutate or execute"
            }
        } else {
            ""
        };
        let wt_env_owned = self.worktree.display().to_string();
        let wt_env = wt_env_owned.as_str();
        let parent_sid = self.parent_sid.as_deref();
        let use_isolation = self.isolation;
        let network = self.network;
        let timeout = self.timeout;

        let items: Vec<RoItem> = std::thread::scope(|s| {
            let handles: Vec<_> = calls
                .iter()
                .map(|&call| {
                    s.spawn(move || {
                        if control.cancelled() {
                            return RoItem {
                                text: "cancelled before execution".into(),
                                exit_code: None,
                                touched: None,
                                owner: None,
                            };
                        }
                        match call.name.as_str() {
                            "read" => {
                                let (text, code, touched) = read_stateless(
                                    worktree,
                                    artifacts,
                                    read_max,
                                    call.args.get("path").and_then(Value::as_str).unwrap_or(""),
                                    call.args
                                        .get("start_line")
                                        .and_then(Value::as_u64)
                                        .map(|n| n as usize),
                                    call.args
                                        .get("limit")
                                        .and_then(Value::as_u64)
                                        .map(|n| n as usize),
                                );
                                RoItem {
                                    text,
                                    exit_code: code,
                                    touched,
                                    owner: None,
                                }
                            }
                            "grep" => {
                                let (text, code) = grep_stateless(
                                    worktree,
                                    call.args
                                        .get("pattern")
                                        .and_then(Value::as_str)
                                        .unwrap_or(""),
                                    call.args.get("path").and_then(Value::as_str),
                                    call.args.get("glob").and_then(Value::as_str),
                                    call.args
                                        .get("ignore_case")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                );
                                RoItem {
                                    text,
                                    exit_code: code,
                                    touched: None,
                                    owner: None,
                                }
                            }
                            "glob" => {
                                let (text, code) = glob_stateless(
                                    worktree,
                                    call.args
                                        .get("pattern")
                                        .and_then(Value::as_str)
                                        .unwrap_or(""),
                                    call.args.get("path").and_then(Value::as_str),
                                );
                                RoItem {
                                    text,
                                    exit_code: code,
                                    touched: None,
                                    owner: None,
                                }
                            }
                            "outline" => {
                                let (text, code) = outline_stateless(
                                    worktree,
                                    call.args.get("path").and_then(Value::as_str),
                                    call.args.get("symbol").and_then(Value::as_str),
                                    call.args.get("deps").and_then(Value::as_bool).unwrap_or(false),
                                    call.args.get("lsp").and_then(Value::as_bool).unwrap_or(false),
                                    call.args.get("mode").and_then(Value::as_str),
                                );
                                RoItem {
                                    text,
                                    exit_code: code,
                                    touched: None,
                                    owner: None,
                                }
                            }
                            "skill" => RoItem {
                                text: resolve_skill_call(worktree, skills, &call.args),
                                exit_code: None,
                                touched: None,
                                owner: None,
                            },
                            "web_fetch" | "web_search" => {
                                let (text, code) =
                                    web_io::execute_web_tool(&call.name, &call.args, network);
                                RoItem {
                                    text,
                                    exit_code: Some(code),
                                    touched: None,
                                    owner: None,
                                }
                            }
                            "bash" => {
                                let raw = call
                                    .args
                                    .get("command")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                if raw.trim().is_empty() {
                                    return RoItem {
                                        text: "refused: empty command".into(),
                                        exit_code: None,
                                        touched: None,
                                        owner: None,
                                    };
                                }
                                if is_ro && !use_isolation {
                                    return RoItem {
                                        text: ro_refusal.into(),
                                        exit_code: None,
                                        touched: None,
                                        owner: None,
                                    };
                                }
                                let isolated = if use_isolation {
                                    match isolation::shell(worktree, raw, network, is_ro) {
                                        Ok(s) => Some(s),
                                        Err(e) => {
                                            return RoItem {
                                                text: format!("isolation error: {e}"),
                                                exit_code: None,
                                                touched: None,
                                                owner: None,
                                            }
                                        }
                                    }
                                } else {
                                    None
                                };
                                let command = isolated.as_deref().unwrap_or(raw);
                                let mut env_pairs: Vec<(&str, &str)> =
                                    vec![("TWIG_WORKTREE", wt_env)];
                                if let Some(sid) = parent_sid {
                                    env_pairs.push(("TWIG_SESSION_ID", sid));
                                }
                                match exec_run_live_with_env(
                                    worktree,
                                    command,
                                    &env_pairs,
                                    timeout,
                                    control,
                                    &mut |_| {},
                                )
                                {
                                    Ok(out) => {
                                        let text = if out.text.trim().is_empty() {
                                            format!("(exit {}, no output)", out.exit_code.unwrap_or(-1))
                                        } else if out.exit_code != Some(0) && !out.timed_out {
                                            format!(
                                                "{}\n[exit {}]",
                                                out.text,
                                                out.exit_code.unwrap_or(-1)
                                            )
                                        } else {
                                            out.text
                                        };
                                        RoItem {
                                            text,
                                            exit_code: out.exit_code,
                                            touched: None,
                                            owner: out.owner,
                                        }
                                    }
                                    Err(e) => RoItem {
                                        text: format!("spawn: {e}"),
                                        exit_code: None,
                                        touched: None,
                                        owner: None,
                                    },
                                }
                            }
                            other => RoItem {
                                text: format!("no such tool {other:?}"),
                                exit_code: None,
                                touched: None,
                                owner: None,
                            },
                        }
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join().unwrap_or(RoItem {
                        text: "readonly worker panicked".into(),
                        exit_code: None,
                        touched: None,
                        owner: None,
                    })
                })
                .collect()
        });

        let mut out = Vec::with_capacity(items.len());
        for mut item in items {
            if let Some((root, target)) = item.touched {
                self.record_file_stamp(&target);
                let extra = self.discover_subdir_instructions(&root, &target);
                item.text.push_str(&extra);
            }
            if let Some(owner) = item.owner {
                self.groups.push(owner);
            }
            self.last_exit_code = item.exit_code;
            out.push((item.text, item.exit_code));
        }
        out
    }
}

fn slice_prefix_utf8(s: &str, max_bytes: usize) -> &str {
    let mut end = max_bytes.min(s.len());
    while !s.is_char_boundary(end) { end -= 1; }
    &s[..end]
}

fn slice_suffix_utf8(s: &str, max_bytes: usize) -> &str {
    let mut start = s.len().saturating_sub(max_bytes);
    while !s.is_char_boundary(start) { start += 1; }
    &s[start..]
}

fn slice_head_tail(text: &str, head_cap: usize, tail_cap: usize, saved_hint: &str) -> String {
    let head = slice_prefix_utf8(text, head_cap);
    let mut tail_start = text.len().saturating_sub(tail_cap).max(head.len());
    while !text.is_char_boundary(tail_start) { tail_start += 1; }
    let clipped_bytes = tail_start.saturating_sub(head.len());
    format!("{head}\n... [{clipped_bytes} bytes clipped{saved_hint}] ...\n{}", &text[tail_start..])
}

fn looks_like_test_or_build_log(text: &str) -> bool {
    ["Traceback (most recent call last):", "\nFAIL: ", "\nERROR: ", "=== FAILURES ===", "\nRan ", "test result: ", "\nerror[E", "Creating test database"]
        .iter()
        .any(|m| text.contains(m))
}

fn extract_failure_digest(text: &str, max_bytes: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut keep = vec![false; lines.len()];
    for (i, ln) in lines.iter().enumerate() {
        let hit = ln.starts_with("FAIL:") || ln.starts_with("ERROR:") || ln.starts_with("FAILED ")
            || ln.contains("Traceback (most recent call last):") || ln.contains("AssertionError")
            || ln.starts_with("E   ") || ln.starts_with("error[") || ln.contains("panicked at");
        if hit {
            keep[i.saturating_sub(1)..(i + 18).min(lines.len())].fill(true);
        }
    }
    let mut out = String::new();
    let mut in_gap = false;
    for (i, &k) in keep.iter().enumerate() {
        if !k { in_gap = true; continue; }
        if in_gap && !out.is_empty() { out.push_str("  ...\n"); }
        in_gap = false;
        let next = format!("{}\n", lines[i]);
        if out.len() + next.len() > max_bytes { break; }
        out.push_str(&next);
    }
    out.trim_end().to_owned()
}

pub(super) fn reveal_edit_anchor(before: &str, old_string: &str, path: &str) -> String {
    lsp::reveal_edit_anchor(before, old_string, path)
}

pub(super) fn diagnostics_after_edit(root: &Path, target: &Path, rel: &str) -> Option<String> {
    lsp::diagnostics_after_edit(root, target, rel)
}

#[cfg(test)]
mod tests;
