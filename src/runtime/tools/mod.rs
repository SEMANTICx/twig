//! Worktree-confined tool execution with a narrow external interface.
//!
//! Access restrictions (`read_only_mask` combining permanent guard narrowing and
//! user-toggled `/plan` mode) stay private behind behavioral methods, and skill
//! metadata is queried via `SkillIndex::summary_json()`, avoiding field leaks.

pub mod artifact;
mod code_intel;
mod fs;
mod inspect;
mod lsp;
pub mod memory;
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
use super::subagent::{Role, SubagentConfig, SubagentPool};
use super::tasks::TaskManager;
use crate::config::HarnessConfig;
use crate::control::Control;
use crate::exec::{isolation, run_live as exec_run_live, Owner};
use crate::llm::ToolCall;

const GUARD_RO: u8 = 0b001;
const PLAN_RO: u8 = 0b010;
const GATE_EDITS: u8 = 0b100;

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
    subagent_mode: bool,
    tasks: TaskManager,
    blackboard: Vec<String>,
    undo_stack: Vec<FileSnapshot>,
    read_stamps: HashMap<PathBuf, (u128, u64)>,
    seen_subdir_docs: HashSet<PathBuf>,
    enforce_read_guard: bool,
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
        Self {
            worktree,
            read_only_mask: 0,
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
            subagent_mode: std::env::var_os("TWIG_SUBAGENT").is_some(),
            tasks,
            blackboard: Vec::new(),
            undo_stack: Vec::new(),
            read_stamps: HashMap::new(),
            seen_subdir_docs: HashSet::new(),
            enforce_read_guard: true,
        }
    }

    pub fn with_artifacts_dir(mut self, dir: PathBuf) -> Self {
        self.artifacts_dir = Some(dir);
        self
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

    pub fn is_read_only(&self) -> bool {
        (self.read_only_mask & (GUARD_RO | PLAN_RO)) != 0
    }

    pub fn gates_edits(&self) -> bool {
        (self.read_only_mask & GATE_EDITS) != 0
    }

    /// Frozen system prompt instructions owned by the toolset (never varies per turn,
    /// keeping the KV prompt cache prefix 100% stable across a session).
    pub fn static_system_addendum(&self) -> String {
        let mut out = String::from(
            "\nYou run inside the twig harness. Prefer outline/read/edit/write/apply_patch/grep/glob over shell cat/sed/grep; \
             use outline(path=...) to map large files or directories before paginating with read(start_line=..., limit=...); \
             always read an existing file before editing or overwriting it; \
             inspect clipped outputs via read(path=\"artifact:<file>\") or past sessions via read(path=\"session:<sid>\"); \
             use task for long/interactive background commands, web_search/web_fetch for live external docs, memory(action=\"search\"|\"save\") for durable cross-session facts (wrapped as reference_only), ask_user for structured human multiple-choice decisions, parallel subagent batches for exploration/review, and papercut for harness defects; \
             when using todo for multi-step work, update it as steps finish and mark all completed steps `completed` before sending your final reply. \
             Skills use 3 tiers (.twig/skills > ~/.config/twig/skills, cold vault ~/.local/share/twig-skills-vault); \
             manage via `twig skill <list|enable|disable|add|doctor>`, and load `skill-creator` when authoring skills. \
             User TUI controls: /plan (Shift+Tab), /roles, /operator, /dual-plan, /btw, /walkthrough, /rewind (Esc×2), /undo, /skills, $skill-name, /evolve, /verify, !cmd, @file.",
        );
        if self.subagent_mode {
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

    /// Dynamic per-turn reminders appended at the tail of `messages` rather than mutating `system[0]`.
    pub fn dynamic_turn_reminders(&self, input: &str) -> Vec<String> {
        let mut items = Vec::new();
        if let Some(skills) = &self.skills {
            if let Some(shortlist) = skills.dynamic_turn_matches(input) {
                items.push(shortlist);
            }
        }
        if (self.read_only_mask & PLAN_RO) != 0 {
            items.push(
                "Plan mode is active (read-only). Explore the codebase, analyze requirements, and publish a concrete step-by-step plan via `artifact(action=\"create\", kind=\"plan\", request_feedback=true, title=..., content=...)` so the user can review, comment, or click Approve & Proceed. Do not modify repo files or run mutating commands.".into(),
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
        let sandbox_part = if self.isolation {
            "sandbox bwrap"
        } else {
            "sandbox off"
        };
        format!("{skills_part}  ·  {docs_part}  ·  {mcp_part}  ·  {sandbox_part}")
    }

    pub fn schema(&self) -> Value {
        let mut list = vec![
            json!({"type": "function", "function": {
                "name": "bash",
                "description": self.bash_description,
                "parameters": {"type": "object",
                               "properties": {"command": {"type": "string"}},
                               "required": ["command"]}}}),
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
                "description": "Replace an exact substring inside an existing file in the worktree. Fails unless old_string matches uniquely (or replace_all is true). Returns a unified diff.",
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "old_string": {"type": "string"},
                                   "new_string": {"type": "string"},
                                   "replace_all": {"type": "boolean"}
                               },
                               "required": ["path", "old_string", "new_string"]}}}),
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
                "description": "Codebase structural map & reverse-comprehension tool: (1) list definitions with line numbers for a file/directory; (2) pass `symbol` to trace exact `[def]` site(s) and all incoming `[in <caller>]` call/reference sites; (3) set `deps=true` to map module imports/dependencies; (4) set `lsp=true` to query an installed compiler LSP (`rust-analyzer`/`gopls`/`pyright`/`tsserver`/`clangd`) on demand.",
                "parameters": {"type": "object",
                               "properties": {
                                   "path": {"type": "string"},
                                   "symbol": {"type": "string"},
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
            json!({"type":"function","function":{"name":"artifact","description":"Create, surgically patch, read, list, or delete persistent versioned artifacts (`html`, `markdown`, `plan`, `svg`, `mermaid`) served at `/artifacts/<id>` and in the Web Preview Dock. Prefer `artifact` over raw chat code fences for interactive HTML apps/dashboards (`await window.twig.db.get/set(key, val)` persists JSON state across reloads; `window.twig.comment(text, target)` sends user feedback), diagrams (`mermaid`/`svg`), walkthroughs (`markdown`), and executable plans (`kind=\"plan\"`, `request_feedback=true`). Use `action=\"patch\"` (`old_string` -> `new_string`) for incremental updates.",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["create","update","patch","read","list","delete"]},"id":{"type":"string"},"title":{"type":"string"},"kind":{"type":"string","enum":["html","markdown","plan","svg","mermaid"]},"content":{"type":"string"},"old_string":{"type":"string"},"new_string":{"type":"string"},"replace_all":{"type":"boolean"},"label":{"type":"string"},"request_feedback":{"type":"boolean"},"version":{"type":"integer"},"all":{"type":"boolean"}}}}}),
            json!({"type":"function","function":{"name":"web_fetch","description":"Fetch a public HTTP/HTTPS URL (SSRF-guarded, redirects validated, HTML converted cleanly to Markdown) when inspecting live docs, changelogs, or web pages.",
                "parameters":{"type":"object","properties":{"url":{"type":"string"},"max_chars":{"type":"integer"}},"required":["url"]}}}),
            json!({"type":"function","function":{"name":"web_search","description":"Search the public web (zero API key required; honors TWIG_SEARCH_URL if set) and return top titles, URLs, and snippets.",
                "parameters":{"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer"}},"required":["query"]}}}),
            json!({"type":"function","function":{"name":"memory","description":"Manage two-tier cross-session L1/L0 memory (`search` via BM25+time-decay, `save` with secret scrubbing & `supersedes`, `list`, `forget` tombstone, or `dream` anti-feedback-loop consolidation into `.twig/preferences.md`). Never mutates the active system prompt mid-session.",
                "parameters":{"type":"object","properties":{"action":{"type":"string","enum":["search","save","list","forget","dream"]},"query":{"type":"string"},"content":{"type":"string"},"scope":{"type":"string","enum":["project","global","all"]},"kind":{"type":"string","enum":["explicit","observed","candidate"]},"tags":{"type":"array","items":{"type":"string"}},"supersedes":{"type":"string"},"id":{"type":"string"},"limit":{"type":"integer"}}}}}),
        ];
        if self.subagent_mode {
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
            list.push(json!({"type":"function","function":{"name":"subagent","description":"Delegate a bounded task in an isolated Git worktree; scout/advisor/reviewer are OS read-only. Returns structured `trajectory` steps + `trajectory_artifact` + `session_ref` so you can inspect everything the subagent did, or `status: \"awaiting_parent\"` with `pending_question` if the subagent called `ask` (answer and continue it by passing `resume_sid`). Pass disjoint `slice` scopes across parallel subagents (RCI split-information discipline) so each agent forwards verbatim `path:line` facts via the shared Blackboard (`use_blackboard=true` by default).",
                "parameters":{"type":"object","properties":{"role":{"type":"string","enum":["code","test","scout","advisor","reviewer"]},"task":{"type":"string"},"slice":{"type":"string"},"use_blackboard":{"type":"boolean"},"resume_sid":{"type":"string"},"fork_context":{"type":"boolean"},"model":{"type":"string","description":"Optional model ID or local CLI bridge (`cli:codex`, `cli:agy`, `cli:claude`, `cli:gemini`, or `cli:<runner>:<submodel>`)."},"effort":{"type":"string","enum":["off","low","medium","high","xhigh","max","ultra"]}},"required":["role","task"]}}}));
            list.push(json!({"type":"function","function":{"name":"ask_user","description":"Present 1..4 structured single- or multi-select multiple-choice questions to the human user when genuine product/architecture trade-offs need user choice. Pauses the turn cleanly and resumes with the user's selected answer(s).",
                "parameters":{"type":"object","properties":{"questions":{"type":"array","items":{"type":"object","properties":{"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"multi_select":{"type":"boolean"}},"required":["question","options"]}},"question":{"type":"string"},"options":{"type":"array","items":{"type":"string"}},"multi_select":{"type":"boolean"}}}}}));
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
        self.tasks.list()
    }

    /// Behavioral RPC façade for the RCI Split-Fact Blackboard (`list` / `add` / `clear`)
    /// paired with the repository's active `.twig/notes/` role-card generation status.
    pub fn blackboard_rpc(&mut self, params: &Value) -> Value {
        let rci_status = super::blackboard::status_report(&self.worktree);
        match params["action"].as_str().unwrap_or("list") {
            "clear" => {
                let n = self.blackboard.len();
                self.blackboard.clear();
                json!({"cleared": n, "facts": [], "rci_status": rci_status})
            }
            "add" => {
                if let Some(fact) = params["fact"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    let entry = format!("[manual] {}", fact.chars().take(280).collect::<String>());
                    if !self.blackboard.contains(&entry) {
                        if self.blackboard.len() >= 32 {
                            self.blackboard.remove(0);
                        }
                        self.blackboard.push(entry);
                    }
                }
                json!({"facts": self.blackboard, "rci_status": rci_status})
            }
            _ => json!({"facts": self.blackboard, "rci_status": rci_status}),
        }
    }

    pub fn cancel_task(&mut self, params: &Value) -> Result<Value, String> {
        let id = params["id"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("tasks.cancel requires task id")?;
        let snap = self.tasks.cancel(id)?;
        Ok(json!({
            "cancelled": snap,
            "running": self.tasks.running_count(),
            "tasks": self.tasks.list()["tasks"],
        }))
    }

    pub fn running_tasks_count(&self) -> usize {
        self.tasks.running_count()
    }

    /// Clip at the tool boundary: head and tail survive, the middle is elided.
    pub fn clip(&self, text: &str) -> String {
        self.clip_for_call("", text)
    }

    /// Clip oversized tool output while saving the full text to an artifact side-channel
    /// readable via `read(path="artifact:<file>", start_line=...)`.
    pub fn clip_for_call(&self, call_id: &str, text: &str) -> String {
        if text.len() <= self.max_output {
            return text.to_string();
        }
        let saved_hint = if !call_id.is_empty() {
            if let Some(dir) = &self.artifacts_dir {
                let safe_id: String = call_id
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .take(48)
                    .collect();
                let fname = format!("tool-{safe_id}.txt");
                if std::fs::create_dir_all(dir).is_ok()
                    && std::fs::write(dir.join(&fname), text).is_ok()
                {
                    let total_lines = text.lines().count();
                    format!(
                        "; full output ({total_lines} lines) saved to artifact:{fname} — inspect via read(path=\"artifact:{fname}\", start_line=...)"
                    )
                } else {
                    String::new()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        }
        ;
        let half = self.max_output / 2;
        let mut head_end = half.min(text.len());
        while !text.is_char_boundary(head_end) {
            head_end -= 1;
        }
        let mut tail_start = text.len().saturating_sub(half).max(head_end);
        while !text.is_char_boundary(tail_start) {
            tail_start += 1;
        }
        let head = &text[..head_end];
        let tail = &text[tail_start..];
        let clipped_bytes = tail_start.saturating_sub(head_end);
        format!("{head}\n... [{clipped_bytes} bytes clipped{saved_hint}] ...\n{tail}")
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

    pub fn run_live(
        &mut self,
        call: &ToolCall,
        control: &Control,
        emit: &mut dyn FnMut(Value),
    ) -> String {
        self.last_exit_code = None;
        match call.name.as_str() {
            "bash" => {
                let cmd = call
                    .args
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                self.run_bash(&call.id, cmd, control, emit)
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
                call.args
                    .get("old_string")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                call.args
                    .get("new_string")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                call.args
                    .get("replace_all")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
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
                    call.args
                        .get("deps")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    call.args
                        .get("lsp")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                );
                self.last_exit_code = code;
                out
            }
            "papercut" => {
                let fields = ["component", "attempted", "expected", "actual", "recovery"];
                if fields.iter().all(|f| {
                    call.args[*f]
                        .as_str()
                        .is_some_and(|s| !s.trim().is_empty() && s.len() <= 4000)
                }) {
                    "papercut recorded".into()
                } else {
                    "invalid papercut: each required field must contain 1..4000 bytes".into()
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
                                out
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
            "subagent" => self.delegate(&call.args, emit),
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
                let (out, code) =
                    memory::invoke_tool(&call.args, &self.worktree, self.parent_sid.as_deref());
                self.last_exit_code = Some(code);
                out
            }
            "ask_user" => match web_io::normalize_ask_user_args(&call.args) {
                Ok(norm) => {
                    self.last_exit_code = Some(0);
                    serde_json::to_string(&norm).unwrap_or_default()
                }
                Err(e) => {
                    self.last_exit_code = Some(1);
                    e
                }
            },
            other => format!("no such tool {other:?}"),
        }
    }

    fn run_bash(
        &mut self,
        call_id: &str,
        raw: &str,
        control: &Control,
        emit: &mut dyn FnMut(Value),
    ) -> String {
        if raw.trim().is_empty() {
            return "refused: empty command".into();
        }
        if self.is_read_only() && !self.isolation {
            return self.read_only_refusal();
        }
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
        match exec_run_live(
            &self.worktree,
            command,
            self.timeout,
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
                        "running": self.tasks.running_count()
                    }));
                }
                r
            }
            "status" => {
                let id = args["id"].as_str().unwrap_or("");
                self.tasks.status(id)
            }
            "send" => {
                let id = args["id"].as_str().unwrap_or("");
                let input = args["input"].as_str().unwrap_or("");
                self.tasks.send_input(id, input, self.is_read_only())
            }
            "wait" => {
                let id = args["id"].as_str().unwrap_or("");
                let secs = args["timeout_secs"].as_u64().unwrap_or(30);
                let r = self.tasks.wait(id, secs, control);
                if let Ok(ref snap) = r {
                    if snap["status"] != "running" {
                        emit(json!({
                            "ev": "task.completed",
                            "id": snap["id"],
                            "status": snap["status"],
                            "exit_code": snap["exit_code"],
                            "elapsed_secs": snap["elapsed_secs"],
                            "running": self.tasks.running_count()
                        }));
                    }
                }
                r
            }
            "cancel" => {
                let id = args["id"].as_str().unwrap_or("");
                let r = self.tasks.cancel(id);
                if let Ok(ref snap) = r {
                    emit(json!({
                        "ev": "task.completed",
                        "id": snap["id"],
                        "status": "cancelled",
                        "exit_code": snap["exit_code"],
                        "elapsed_secs": snap["elapsed_secs"],
                        "running": self.tasks.running_count()
                    }));
                }
                r
            }
            "list" => Ok(self.tasks.list()),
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

    fn ensure_agent_pool(&mut self) -> Result<SubagentPool, String> {
        if self.agent_pool.is_none() {
            let cfg = SubagentConfig {
                concurrency: self.agent_concurrency.max(4),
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

struct SubagentSpec<'a> {
    role: Role,
    role_name: &'a str,
    task: &'a str,
    slice: Option<&'a str>,
    use_blackboard: bool,
    resume_sid: Option<&'a str>,
    fork_context: bool,
    model: Option<&'a str>,
    effort: Option<&'a str>,
}

struct SubagentOutcome<'a> {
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
}

impl Tools {
    fn parse_subagent_args<'a>(&self, args: &'a Value) -> Result<SubagentSpec<'a>, String> {
        if std::env::var_os("TWIG_SUBAGENT").is_some() {
            return Err("subagent recursion is disabled; return a result to the parent".into());
        }
        let role_name = args["role"].as_str().unwrap_or("code");
        let role: Role = role_name.parse()?;
        if self.is_read_only() && !role.read_only() {
            return Err("refused: read-only mode only permits scout, advisor, or reviewer subagents".into());
        }
        Ok(SubagentSpec {
            role,
            role_name,
            task: args["task"].as_str().unwrap_or(""),
            slice: args.get("slice").and_then(Value::as_str).filter(|s| !s.trim().is_empty()),
            use_blackboard: args
                .get("use_blackboard")
                .and_then(Value::as_bool)
                .unwrap_or(true),
            resume_sid: args.get("resume_sid").and_then(Value::as_str),
            fork_context: args
                .get("fork_context")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            model: args.get("model").and_then(Value::as_str),
            effort: args.get("effort").and_then(Value::as_str),
        })
    }

    /// Execute a batch of `subagent` tool calls concurrently via `SubagentPool`
    /// while preserving original call order and streaming out-of-band UI lifecycle events
    /// (zero tokens injected into parent LLM messages).
    pub fn run_subagents_batch(
        &mut self,
        calls: &[&ToolCall],
        parent_messages: Option<&[Value]>,
        emit: &mut dyn FnMut(Value),
    ) -> Vec<(String, Option<i32>)> {
        let mut parsed = Vec::with_capacity(calls.len());
        let mut call_ids = Vec::with_capacity(calls.len());
        let mut any_valid = false;
        for (idx, call) in calls.iter().enumerate() {
            let cid = if call.id.is_empty() {
                format!("sub-{idx}")
            } else {
                call.id.clone()
            };
            let p = self.parse_subagent_args(&call.args);
            if let Ok(spec) = &p {
                any_valid = true;
                emit(json!({
                    "ev": "subagent.started",
                    "id": cid,
                    "role": spec.role_name,
                    "task": spec.task,
                    "model": spec.model,
                    "effort": spec.effort,
                    "parallel": calls.len() > 1
                }));
            }
            call_ids.push(cid);
            parsed.push(p);
        }
        if !any_valid {
            return parsed
                .into_iter()
                .map(|r| (r.err().unwrap_or_default(), None))
                .collect();
        }
        let pool = match self.ensure_agent_pool() {
            Ok(p) => p,
            Err(e) => {
                return calls.iter().map(|_| (e.clone(), None)).collect();
            }
        };

        let parent_artifacts = self.artifacts_dir.as_deref();
        let board_snapshot = (!self.blackboard.is_empty()).then(|| {
            format!(
                "[Shared Fact Blackboard — verified facts from peer slices; cite `path:line` facts under `Facts:` at the end of your reply]\n{}",
                self.blackboard.join("\n")
            )
        });
        let (tx, rx) = std::sync::mpsc::channel::<Value>();
        let results: Vec<Result<SubagentOutcome<'_>, String>> = std::thread::scope(|s| {
            let board_ref = board_snapshot.as_deref();
            let handles: Vec<_> = parsed
                .into_iter()
                .zip(call_ids)
                .map(|(item, cid)| {
                    let pool = pool.clone();
                    let tx = tx.clone();
                    s.spawn(move || {
                        let spec = item?;
                        let started = std::time::Instant::now();
                        let mut composed_task = String::new();
                        if let Some(sl) = spec.slice {
                            composed_task.push_str(&format!(
                                "[Assigned Disjoint Slice: `{sl}` — focus strictly on this scope and end with `Facts:` bullets citing `path:line`]\n"
                            ));
                        }
                        if spec.use_blackboard {
                            if let Some(board) = board_ref {
                                composed_task.push_str(board);
                                composed_task.push_str("\n\n");
                            }
                        }
                        composed_task.push_str(spec.task);
                        let event_cb = |mut ev: Value| {
                            if let Some(obj) = ev.as_object_mut() {
                                obj.insert("id".into(), Value::String(cid.clone()));
                                obj.insert("role".into(), Value::String(spec.role_name.to_owned()));
                            }
                            let _ = tx.send(ev);
                        };
                        let run = pool.run_resumable_live(
                            spec.role,
                            &composed_task,
                            spec.model,
                            spec.effort,
                            spec.resume_sid,
                            parent_artifacts,
                            spec.fork_context.then_some(parent_messages).flatten(),
                            Some(&event_cb),
                        );
                        let elapsed_secs = started.elapsed().as_secs();
                        match run {
                            Ok(r) => {
                                let raw_reply = r
                                    .result
                                    .as_ref()
                                    .and_then(|v| v["text"].as_str())
                                    .unwrap_or(&r.output)
                                    .to_owned();
                                let child_sid = r.sid.clone();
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
                                    if let Some(sl) = spec.slice {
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
                                Ok(SubagentOutcome {
                                    id: cid,
                                    child_sid: Some(child_sid),
                                    model: spec.model.map(str::to_owned),
                                    status,
                                    text: serde_json::to_string_pretty(&summary).unwrap_or_default(),
                                    raw_reply,
                                    slice: spec.slice,
                                    use_blackboard: spec.use_blackboard,
                                    ok,
                                    elapsed_secs,
                                    role_name: spec.role_name,
                                })
                            }
                            Err(e) => Ok(SubagentOutcome {
                                id: cid,
                                child_sid: spec.resume_sid.map(str::to_owned),
                                model: spec.model.map(str::to_owned),
                                status: "failed",
                                text: format!("subagent error: {e}"),
                                raw_reply: String::new(),
                                slice: spec.slice,
                                use_blackboard: false,
                                ok: false,
                                elapsed_secs,
                                role_name: spec.role_name,
                            }),
                        }
                    })
                })
                .collect();
            drop(tx);
            for ev in rx {
                emit(ev);
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("subagent worker panicked".into()))
                })
                .collect()
        });

        let mut out = Vec::with_capacity(results.len());
        for res in results {
            match res {
                Ok(done) => {
                    if done.ok && done.use_blackboard {
                        for fact in super::blackboard::extract_decisive_facts(
                            done.role_name,
                            done.slice,
                            &done.raw_reply,
                        ) {
                            if !self.blackboard.contains(&fact) {
                                if self.blackboard.len() >= 32 {
                                    self.blackboard.remove(0);
                                }
                                self.blackboard.push(fact);
                            }
                        }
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
                    out.push((done.text, done.ok.then_some(0)));
                }
                Err(msg) => out.push((msg, None)),
            }
        }
        if let Some((_, code)) = out.last() {
            self.last_exit_code = *code;
        }
        out
    }

    fn delegate(&mut self, args: &Value, emit: &mut dyn FnMut(Value)) -> String {
        let dummy = ToolCall {
            id: String::new(),
            name: "subagent".into(),
            args: args.clone(),
        };
        let mut results = self.run_subagents_batch(&[&dummy], None, emit);
        let (text, code) = results
            .pop()
            .unwrap_or_else(|| ("subagent failed".into(), None));
        self.last_exit_code = code;
        text
    }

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
    pub fn run_readonly_batch(
        &mut self,
        calls: &[&ToolCall],
        control: &Control,
    ) -> Vec<(String, Option<i32>)> {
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
        let plan_ro = self.read_only_mask == PLAN_RO;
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
                                    call.args
                                        .get("deps")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false),
                                    call.args
                                        .get("lsp")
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
                                    let msg = if plan_ro {
                                        "refused: plan mode is active, toolset is read-only"
                                    } else {
                                        "refused: guard is narrow, toolset is read-only"
                                    };
                                    return RoItem {
                                        text: msg.into(),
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
                                match exec_run_live(worktree, command, timeout, control, &mut |_| {})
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

#[cfg(test)]
mod tests;
