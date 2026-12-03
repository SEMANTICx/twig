//! Studio Configuration, Multi-Project Workspace Registry, Scheduled Routines,
//! Curated Customize/Plugin Packs, and GitHub Automation Queue handlers for `twig web`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::{broadcast_sse, dispatch_background_turn, url_decode_simple, WebState};
use crate::automation::{Automation, AutomationConfig, SourceKind, WorkItem};
use crate::config::{paths, HarnessConfig};
use crate::llm::{cli, ConfigOp, Llm, Provider};
use crate::runtime::guidance::SkillStore;
use crate::runtime::mcp::McpRegistry;
use crate::runtime::policy::is_sensitive_secret_path;
use crate::runtime::keepalive_idle_session_readonly;
use crate::runtime::session::scan_sessions;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn workspace_trust_meta(repo_dir: &Path, default_repo: &Path) -> Value {
    let bot_name = crate::runtime::bot::is_bot_home(repo_dir);
    let (is_project, warning_reason) = crate::runtime::repo_map::is_project_workspace(repo_dir);
    let iso_enabled = HarnessConfig::resolve().map(|(c, _)| c.isolation).unwrap_or(false);
    let is_iso_wt = repo_dir != default_repo || repo_dir.join(".git").is_file();
    let iso = crate::exec::isolation::describe_isolation(iso_enabled, is_iso_wt);
    json!({
        "is_project": is_project || bot_name.is_some(),
        "is_bot_home": bot_name.is_some(),
        "bot_name": bot_name,
        "warning_reason": if bot_name.is_some() { None } else { warning_reason },
        "isolation": {
            "tier": iso.tier,
            "label": iso.label,
            "detail": iso.detail,
            "os_sandboxed": iso.os_sandboxed,
            "cgroups_v2": iso.cgroups_v2,
        }
    })
}

fn expand_home(raw: &str) -> PathBuf {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(t)
}

/* ─── 1. Multi-Project Workspace Registry (Claude Projects + Codex Projects) ─── */

fn projects_path() -> PathBuf {
    paths::config_dir().join("projects.json")
}

fn load_saved_project_paths() -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(projects_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|v| v["projects"].as_array().cloned())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn save_project_paths(list: &[String]) -> Result<(), String> {
    let p = projects_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(&json!({"projects": list})).map_err(|e| e.to_string())?;
    std::fs::write(&p, format!("{body}\n")).map_err(|e| e.to_string())
}

pub(super) fn collect_projects(state: &Arc<WebState>) -> Value {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    let saved_list = load_saved_project_paths();
    let saved_set: BTreeSet<String> = saved_list.iter().cloned().collect();
    let def = state.default_repo.display().to_string();
    if seen.insert(def.clone()) {
        ordered.push(def.clone());
    }
    for saved in saved_list {
        if Path::new(&saved).is_dir() && seen.insert(saved.clone()) {
            ordered.push(saved);
        }
    }
    for s in scan_sessions(None, 30) {
        if let Some(wt) = s.worktree {
            if !wt.contains(".twig-worktrees") && Path::new(&wt).is_dir() && seen.insert(wt.clone()) {
                ordered.push(wt);
            }
        }
    }
    let items: Vec<Value> = ordered
        .into_iter()
        .map(|p| {
            let path = Path::new(&p);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.clone());
            let branch = Command::new("git")
                .arg("-C")
                .arg(path)
                .args(["rev-parse", "--abbrev-ref", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                .unwrap_or_default();
            let is_default = p == def;
            let is_saved = saved_set.contains(&p);
            json!({
                "path": p,
                "name": name,
                "branch": branch,
                "is_default": is_default,
                "is_saved": is_saved,
                "has_agents_md": path.join("AGENTS.md").is_file() || path.join("CLAUDE.md").is_file(),
                "has_prefs": path.join(".twig/preferences.md").is_file(),
            })
        })
        .collect();
    json!({ "projects": items })
}

pub(super) fn apply_projects(req: &Value, _state: &Arc<WebState>) -> Result<Value, String> {
    let action = req["action"].as_str().unwrap_or("add");
    let raw = req["path"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("project path required")?;
    let mut list = load_saved_project_paths();
    match action {
        "add" => {
            let expanded = expand_home(raw);
            let canon = expanded
                .canonicalize()
                .map_err(|_| format!("directory not found: {}", expanded.display()))?;
            if !canon.is_dir() {
                return Err("path is not a directory".into());
            }
            let s = canon.display().to_string();
            if !list.contains(&s) {
                list.push(s.clone());
                save_project_paths(&list)?;
            }
            Ok(json!({"ok": true, "path": s}))
        }
        "remove" => {
            list.retain(|x| x != raw);
            save_project_paths(&list)?;
            Ok(json!({"ok": true}))
        }
        other => Err(format!("unknown project action {other:?}")),
    }
}

/* ─── 2. Local Recurring Scheduled Routines (Claude Scheduled + Codex Automations) ─── */

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScheduleItem {
    id: String,
    name: String,
    worktree: String,
    interval_mins: u64,
    prompt: String,
    role: String,
    enabled: bool,
    #[serde(default)]
    last_run: u64,
    #[serde(default)]
    last_sid: Option<String>,
    #[serde(default)]
    delta_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_status: Option<String>,
}

static SCHEDULE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static SCHEDULE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Verify that a client-supplied Web workspace path stays within the allowed set:
/// `default_repo`, saved `projects.json` roots, `.twig-worktrees` children, or Bot Homes/workshops.
pub(super) fn resolve_allowed_web_workspace(raw: Option<&str>, default_repo: &Path) -> Result<PathBuf, String> {
    let def_canon = default_repo
        .canonicalize()
        .unwrap_or_else(|_| default_repo.to_path_buf());
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(def_canon);
    };
    let cand = expand_home(s)
        .canonicalize()
        .map_err(|_| format!("workspace not found: {s}"))?;
    if !cand.is_dir() {
        return Err(format!("workspace is not a directory: {s}"));
    }
    if super::bots::is_allowed_bot_path(&cand) {
        return Ok(cand);
    }
    let mut allowed = vec![def_canon.clone(), paths::state_dir().join("subagents")];
    if let Some(p) = def_canon.parent() {
        allowed.push(p.join(".twig-worktrees"));
    }
    for ps in load_saved_project_paths() {
        if let Ok(cp) = PathBuf::from(&ps).canonicalize() {
            if let Some(par) = cp.parent() {
                allowed.push(par.join(".twig-worktrees"));
            }
            allowed.push(cp);
        }
    }
    if allowed.iter().any(|root| cand == *root || cand.starts_with(root)) {
        Ok(cand)
    } else {
        Err(format!("refused: workspace {s:?} is not a registered project or worktree"))
    }
}

/// Compact HEAD + working-tree diff + untracked status fingerprint so `delta_only`
/// routines skip LLM runs when a repository has zero new commits or edits.
fn repo_delta_fingerprint(wt: &str) -> Option<String> {
    let dir = Path::new(wt);
    if !dir.is_dir() {
        return None;
    }
    let head = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())?;
    let diff = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["diff", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
        .unwrap_or_default();
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| o.stdout)
        .unwrap_or_default();
    let mut hasher = blake3::Hasher::new();
    hasher.update(head.as_bytes());
    hasher.update(b"\n");
    hasher.update(&status);
    hasher.update(b"\n");
    hasher.update(&diff);
    Some(hasher.finalize().to_hex()[..16].to_owned())
}

fn schedules_path() -> PathBuf {
    paths::config_dir().join("schedules.json")
}

fn load_schedules() -> Vec<ScheduleItem> {
    let Ok(raw) = std::fs::read_to_string(schedules_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ScheduleItem>>(&raw).unwrap_or_default()
}

fn save_schedules(items: &[ScheduleItem]) -> Result<(), String> {
    let p = schedules_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
    let tmp = p.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, format!("{body}\n")).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

pub(super) fn collect_schedules(_state: &Arc<WebState>) -> Value {
    let _g = SCHEDULE_LOCK.lock();
    json!({ "schedules": load_schedules() })
}

pub(super) fn apply_schedules(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let _g = SCHEDULE_LOCK.lock().map_err(|_| "schedule lock poisoned")?;
    let action = req["action"].as_str().ok_or("action required")?;
    let mut items = load_schedules();
    match action {
        "add" => {
            let name = req["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("routine name required")?;
            let prompt = req["prompt"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("routine prompt required")?;
            let interval_mins = req["interval_mins"].as_u64().unwrap_or(60).clamp(5, 10_080);
            let worktree = req["worktree"]
                .as_str()
                .filter(|s| !s.is_empty() && Path::new(s).is_dir())
                .map(str::to_owned)
                .unwrap_or_else(|| state.default_repo.display().to_string());
            let role = req["role"]
                .as_str()
                .filter(|s| matches!(*s, "code" | "plan"))
                .unwrap_or("plan")
                .to_owned();
            let seq = SCHEDULE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let id = format!("sch-{:x}-{seq}", now_secs());
            let delta_only = req["delta_only"].as_bool().unwrap_or(false);
            let fp = delta_only.then(|| repo_delta_fingerprint(&worktree)).flatten();
            items.push(ScheduleItem {
                id: id.clone(),
                name: name.to_owned(),
                worktree,
                interval_mins,
                prompt: prompt.to_owned(),
                role,
                enabled: true,
                last_run: now_secs(),
                last_sid: None,
                delta_only,
                last_fingerprint: fp,
                last_status: None,
            });
            save_schedules(&items)?;
            broadcast_sse(state, &json!({"ev": "schedule.updated"}));
            Ok(json!({"ok": true, "id": id}))
        }
        "toggle" => {
            let id = req["id"].as_str().ok_or("id required")?;
            let it = items.iter_mut().find(|x| x.id == id).ok_or("schedule not found")?;
            it.enabled = !it.enabled;
            if it.enabled && it.last_run == 0 {
                it.last_run = now_secs();
            }
            save_schedules(&items)?;
            broadcast_sse(state, &json!({"ev": "schedule.updated"}));
            Ok(json!({"ok": true}))
        }
        "remove" => {
            let id = req["id"].as_str().ok_or("id required")?;
            items.retain(|x| x.id != id);
            save_schedules(&items)?;
            broadcast_sse(state, &json!({"ev": "schedule.updated"}));
            Ok(json!({"ok": true}))
        }
        "run_now" => {
            let id = req["id"].as_str().ok_or("id required")?;
            let idx = items.iter().position(|x| x.id == id).ok_or("schedule not found")?;
            let dispatch_req = json!({
                "worktree": items[idx].worktree,
                "role": items[idx].role,
                "prompt": format!("[Scheduled - {}] {}", items[idx].name, items[idx].prompt),
            });
            let res = dispatch_background_turn(&dispatch_req, state)?;
            let sid = res["sid"].as_str().map(str::to_owned);
            items[idx].last_run = now_secs();
            items[idx].last_sid = sid.clone();
            items[idx].last_fingerprint = repo_delta_fingerprint(&items[idx].worktree);
            items[idx].last_status = Some("dispatched".into());
            save_schedules(&items)?;
            broadcast_sse(state, &json!({"ev": "schedule.updated", "sid": sid}));
            Ok(json!({"ok": true, "sid": sid}))
        }
        other => Err(format!("unknown schedule action {other:?}")),
    }
}

pub(super) fn spawn_scheduler_loop(state: Arc<WebState>) {
    std::thread::spawn(move || {
        let mut keepalive_meta: std::collections::HashMap<String, (u64, bool)> =
            std::collections::HashMap::new();
        let provider = Provider::new();
        loop {
            std::thread::sleep(Duration::from_secs(30));
            let now = now_secs();

            // 1. OMP-style Claude 5-minute prompt cache keep-alive for open Web sessions.
            let has_sse = state
                .sse_clients
                .lock()
                .map(|c| !c.is_empty())
                .unwrap_or(false);
            if has_sse {
                let active_runs: std::collections::HashSet<String> = state
                    .runs
                    .lock()
                    .map(|r| r.keys().cloned().collect())
                    .unwrap_or_default();
                for s in scan_sessions(None, 10) {
                    if active_runs.contains(&s.sid) || s.status != "settled" {
                        keepalive_meta.remove(&s.sid);
                        continue;
                    }
                    let sessions_file = paths::state_dir()
                        .join("sessions")
                        .join(format!("{}.jsonl", s.sid));
                    let Ok(mtime) = std::fs::metadata(&sessions_file).and_then(|m| m.modified()) else {
                        continue;
                    };
                    let user_idle = SystemTime::now()
                        .duration_since(mtime)
                        .unwrap_or_default()
                        .as_secs();
                    if user_idle > 1_800 {
                        keepalive_meta.remove(&s.sid);
                        continue;
                    }
                    let (last_touch, disarmed) = keepalive_meta
                        .get(&s.sid)
                        .copied()
                        .unwrap_or((now.saturating_sub(user_idle), false));
                    if disarmed || now.saturating_sub(last_touch) < 235 {
                        continue;
                    }
                    let sess_wt = s.worktree.as_deref().map(Path::new).filter(|p| p.is_dir()).unwrap_or(&state.default_repo);
                    match keepalive_idle_session_readonly(&s.sid, sess_wt, &provider) {
                        Ok(Some(res)) => {
                            let cold = res["cached_input_tokens"].as_u64() == Some(0);
                            keepalive_meta.insert(s.sid.clone(), (now, cold));
                            if !cold {
                                let ts_ms = now.saturating_mul(1_000);
                                broadcast_sse(
                                    &state,
                                    &json!({
                                        "ev": "cache.keepalive",
                                        "sid": s.sid,
                                        "model": res["model"],
                                        "cached_input_tokens": res["cached_input_tokens"],
                                        "zero_token": res["zero_token"],
                                        "ts": ts_ms,
                                    }),
                                );
                            }
                        }
                        _ => {
                            keepalive_meta.insert(s.sid.clone(), (now, true));
                        }
                    }
                }
            }

            // 2. Scheduled Recurring Routines.
            let Ok(_sg) = SCHEDULE_LOCK.lock() else {
                continue;
            };
            let mut items = load_schedules();
            if items.is_empty() {
                continue;
            }
            let mut changed = false;
            for it in &mut items {
                if !it.enabled {
                    continue;
                }
                let due_at = it.last_run.saturating_add(it.interval_mins.max(5) * 60);
                if now >= due_at {
                    let fp = repo_delta_fingerprint(&it.worktree);
                    if it.delta_only && fp.is_some() && fp == it.last_fingerprint {
                        it.last_run = now;
                        it.last_status = Some("unchanged (skipped)".into());
                        changed = true;
                        continue;
                    }
                    let req = json!({
                        "worktree": it.worktree,
                        "role": it.role,
                        "prompt": format!("[Scheduled] {} — {}", it.name, it.prompt),
                    });
                    match dispatch_background_turn(&req, &state) {
                        Ok(res) => {
                            it.last_sid = res["sid"].as_str().map(str::to_owned);
                            it.last_fingerprint = fp;
                            it.last_status = Some("dispatched".into());
                        }
                        Err(_) => {
                            it.last_status = Some("dispatch failed (will retry)".into());
                        }
                    }
                    it.last_run = now;
                    changed = true;
                }
            }
            if changed {
                let _ = save_schedules(&items);
                broadcast_sse(&state, &json!({"ev": "schedule.updated"}));
            }
        }
    });
}

/* ─── 3. Studio Settings, Customize Presets & Curated Plugin Packs ─── */

pub(super) fn read_mcp_entries(wt: &Path) -> Vec<Value> {
    let mut merged: std::collections::BTreeMap<String, (Value, &'static str)> =
        std::collections::BTreeMap::new();
    for (p, scope) in [
        (paths::config_dir().join("mcp.json"), "global"),
        (wt.join(".twig/mcp.json"), "project"),
    ] {
        let Ok(raw) = std::fs::read_to_string(p) else { continue };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else { continue };
        if let Some(obj) = val.get("mcpServers").and_then(Value::as_object) {
            for (k, v) in obj {
                merged.insert(k.clone(), (v.clone(), scope));
            }
        }
    }
    merged
        .into_iter()
        .map(|(name, (v, scope))| {
            let args: Vec<String> = v
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default();
            json!({
                "name": name,
                "command": v.get("command").and_then(Value::as_str).unwrap_or(""),
                "args": args,
                "url": v.get("url").and_then(Value::as_str).unwrap_or(""),
                "headers": v.get("headers").cloned().unwrap_or_else(|| json!({})),
                "disabled": v.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                "scope": scope,
            })
        })
        .collect()
}

pub(super) fn collect_settings(query: &str, state: &WebState) -> Result<Value, String> {
    let default_repo = &state.default_repo;
    let wt = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("wt="))
        .map(url_decode_simple)
        .filter(|s| !s.is_empty() && Path::new(s).is_dir())
        .map(PathBuf::from)
        .unwrap_or_else(|| default_repo.to_path_buf());
    let provider = Provider::new();
    let roles_rep = Provider::apply_config(ConfigOp::RolesReport)?;
    let (harness, harness_src) = HarnessConfig::resolve()?;
    let store = SkillStore::default_for(Some(&wt));
    let (active_cnt, vault_cnt) = store.counts();
    let (skills_ok, _) = store.doctor_report();
    let mut skills: Vec<Value> = store
        .catalog_for_autocomplete()
        .into_iter()
        .map(|(name, scope, desc)| json!({"name": name, "scope": scope, "desc": desc}))
        .collect();
    super::workspace::enrich_skill_items(&wt, &mut skills);

    let proj_cfg_raw = std::fs::read_to_string(wt.join(".twig/project.json")).unwrap_or_default();
    let proj_cfg: Value = serde_json::from_str(&proj_cfg_raw).unwrap_or_else(|_| json!({}));
    let check_cmd = proj_cfg
        .get("check")
        .and_then(|c| c.as_str().or_else(|| c.get("command").and_then(Value::as_str)))
        .unwrap_or("")
        .to_owned();
    let post_edit_cmd = proj_cfg
        .get("post_edit_check")
        .and_then(|c| c.as_str().or_else(|| c.get("command").and_then(Value::as_str)))
        .unwrap_or("")
        .to_owned();
    let pre_tool_cmd = proj_cfg
        .get("pre_tool_hook")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let sess_start_cmd = proj_cfg
        .get("session_start_hook")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    let global_mem =
        std::fs::read_to_string(paths::config_dir().join("preferences.md")).unwrap_or_default();
    let proj_mem = std::fs::read_to_string(wt.join(".twig/preferences.md")).unwrap_or_default();
    let agents_doc = std::fs::read_to_string(wt.join("AGENTS.md"))
        .or_else(|_| std::fs::read_to_string(wt.join("CLAUDE.md")))
        .unwrap_or_default();

    Ok(json!({
        "gateway_base": provider.base(),
        "cli_runners": cli::detected_runners(),
        "roles": roles_rep.get("roles").cloned().unwrap_or_else(|| json!([])),
        "harness": harness,
        "harness_source": harness_src,
        "hooks": {
            "check": check_cmd,
            "post_edit_check": post_edit_cmd,
            "pre_tool_hook": pre_tool_cmd,
            "session_start_hook": sess_start_cmd,
            "fallback_models": proj_cfg.get("fallback_models").cloned().unwrap_or(Value::Null),
            "max_budget_usd": proj_cfg.get("max_budget_usd").cloned().unwrap_or(Value::Null),
            "worktree_symlinks": proj_cfg.get("worktree_symlinks").cloned().unwrap_or(Value::Null),
        },
        "skills": {
            "active_count": active_cnt,
            "vault_count": vault_cnt,
            "healthy": skills_ok,
            "items": skills,
        },
        "mcp": read_mcp_entries(&wt),
        "webhook": state.control.webhook.to_json(),
        "memory": {
            "global": global_mem,
            "project": proj_mem,
            "agents_md": agents_doc,
        }
    }))
}

fn detect_repo_checks(wt: &Path) -> (&'static str, &'static str) {
    if wt.join("Cargo.toml").is_file() {
        ("cargo check --quiet", "cargo test --quiet")
    } else if wt.join("package.json").is_file() {
        ("npm run build --if-present", "npm test")
    } else if wt.join("pyproject.toml").is_file() {
        ("python3 -m py_compile", "pytest -q")
    } else if wt.join("go.mod").is_file() {
        ("go vet ./...", "go test ./...")
    } else {
        ("", "git diff --check")
    }
}

pub(super) fn apply_settings(req: &Value, state: &WebState) -> Result<Value, String> {
    let default_repo = &state.default_repo;
    let section = req["section"].as_str().ok_or("section required")?;
    let wt = resolve_allowed_web_workspace(req["worktree"].as_str(), default_repo)?;

    match section {
        "roles" => {
            if req["action"].as_str() == Some("reset") {
                return Provider::apply_config(ConfigOp::ResetRoles);
            }
            if let Some(items) = req["items"].as_array() {
                for it in items {
                    let Some(role) = it["role"].as_str() else { continue };
                    Provider::apply_config(ConfigOp::SetRole {
                        role,
                        model: it["model"].as_str(),
                        effort: it["effort"].as_str(),
                    })?;
                }
                return Provider::apply_config(ConfigOp::RolesReport);
            }
            let role = req["role"].as_str().ok_or("role required")?;
            Provider::apply_config(ConfigOp::SetRole {
                role,
                model: req.get("model").and_then(Value::as_str),
                effort: req.get("effort").and_then(Value::as_str),
            })
        }
        "harness" => {
            let (cur, _) = HarnessConfig::resolve()?;
            let next = cur.merged(req.get("patch").unwrap_or(&json!({})))?;
            let cfg_path = paths::config_path();
            if let Some(p) = cfg_path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            next.save(&cfg_path).map_err(|e| e.to_string())?;

            if let Some(hooks) = req.get("hooks").and_then(Value::as_object) {
                let pj_path = wt.join(".twig/project.json");
                let mut pj: Value = std::fs::read_to_string(&pj_path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(|| json!({}));
                if let Some(obj) = pj.as_object_mut() {
                    for k in ["check", "post_edit_check", "pre_tool_hook", "session_start_hook", "fallback_models"] {
                        if let Some(v) = hooks.get(k) {
                            if let Some(s) = v.as_str() {
                                let t = s.trim();
                                if t.is_empty() {
                                    obj.remove(k);
                                } else if k == "check" {
                                    obj.insert(k.to_owned(), json!({"command": t, "timeout_ms": 120_000, "max_output_bytes": 1_048_576}));
                                } else {
                                    obj.insert(k.to_owned(), Value::String(t.to_owned()));
                                }
                            } else if v.is_array() || v.is_object() {
                                obj.insert(k.to_owned(), v.clone());
                            }
                        }
                    }
                    if let Some(b) = hooks.get("max_budget_usd") {
                        if let Some(n) = b.as_f64().filter(|&x| x > 0.0) {
                            obj.insert("max_budget_usd".into(), json!(n));
                        } else if b.is_null() || b.as_str().is_some_and(|s| s.trim().is_empty()) {
                            obj.remove("max_budget_usd");
                        }
                    }
                    if let Some(sym) = hooks.get("worktree_symlinks") {
                        if sym.is_array() {
                            obj.insert("worktree_symlinks".into(), sym.clone());
                        } else if let Some(s) = sym.as_str() {
                            let arr: Vec<String> = s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned).collect();
                            if arr.is_empty() {
                                obj.remove("worktree_symlinks");
                            } else {
                                obj.insert("worktree_symlinks".into(), json!(arr));
                            }
                        }
                    }
                }
                if let Some(parent) = pj_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let body = serde_json::to_string_pretty(&pj).map_err(|e| e.to_string())?;
                std::fs::write(&pj_path, format!("{body}\n")).map_err(|e| e.to_string())?;
            }
            Ok(json!({"saved": true}))
        }
        "skill" => {
            let name = req["name"].as_str().ok_or("skill name required")?;
            let enable = req["enable"].as_bool().unwrap_or(true);
            let project = req["project"].as_bool().unwrap_or(false);
            let store = SkillStore::default_for(Some(&wt));
            let msg = if enable {
                store.enable(name, project)?
            } else {
                store.disable(name, project)?
            };
            Ok(json!({"ok": true, "summary": msg}))
        }
        "mcp" => {
            let action = req["action"].as_str().unwrap_or("enable");
            if matches!(action, "enable" | "disable" | "init_rea") {
                let msg = McpRegistry::configure_project_file(&wt, req)?;
                return Ok(json!({"ok": true, "summary": msg}));
            }
            let path = wt.join(".twig/mcp.json");
            let mut root: Value = std::fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({"mcpServers": {}}));
            if !root.get("mcpServers").is_some_and(Value::is_object) {
                root["mcpServers"] = json!({});
            }
            let servers = root["mcpServers"].as_object_mut().ok_or("invalid mcp.json")?;
            if action == "add" {
                let name = req["server"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("server name required")?;
                if let Some(url) = req["url"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    let mut entry = json!({"url": url});
                    if let Some(hdrs) = req.get("headers").filter(|h| h.is_object()) {
                        entry["headers"] = hdrs.clone();
                    } else if let Some(raw_hdrs) = req["headers"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        let mut map = serde_json::Map::new();
                        for line in raw_hdrs.lines() {
                            if let Some((k, v)) = line.split_once(':') {
                                map.insert(k.trim().to_owned(), Value::String(v.trim().to_owned()));
                            }
                        }
                        if !map.is_empty() {
                            entry["headers"] = Value::Object(map);
                        }
                    }
                    servers.insert(name.to_owned(), entry);
                } else {
                    let cmd = req["command"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("command or url required")?;
                    let args: Vec<String> = req["args"]
                        .as_str()
                        .unwrap_or("")
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect();
                    servers.insert(name.to_owned(), json!({"command": cmd, "args": args}));
                }
            } else if action == "remove" {
                let name = req["server"].as_str().ok_or("server name required")?;
                servers.remove(name);
            } else {
                return Err(format!("unknown mcp action {action:?}"));
            }
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(&path, format!("{}\n", serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?))
                .map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "summary": "Saved .twig/mcp.json"}))
        }
        "memory" => {
            if let Some(g) = req.get("global").and_then(Value::as_str) {
                let gp = paths::config_dir().join("preferences.md");
                if let Some(p) = gp.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                std::fs::write(&gp, g).map_err(|e| e.to_string())?;
            }
            if let Some(pr) = req.get("project").and_then(Value::as_str) {
                let pp = wt.join(".twig/preferences.md");
                if let Some(p) = pp.parent() {
                    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                std::fs::write(&pp, pr).map_err(|e| e.to_string())?;
            }
            Ok(json!({"saved": true}))
        }
        "bundle" => {
            let pack = req["pack"].as_str().ok_or("pack required")?;
            match pack {
                "verify_hooks" => {
                    let (post_cmd, check_cmd) = detect_repo_checks(&wt);
                    let pj_path = wt.join(".twig/project.json");
                    let mut pj: Value = std::fs::read_to_string(&pj_path)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_else(|| json!({}));
                    if let Some(obj) = pj.as_object_mut() {
                        if !post_cmd.is_empty() {
                            obj.insert("post_edit_check".into(), json!(post_cmd));
                        }
                        obj.insert("check".into(), json!({"command": check_cmd, "timeout_ms": 120_000, "max_output_bytes": 1_048_576}));
                    }
                    if let Some(parent) = pj_path.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(&pj_path, format!("{}\n", serde_json::to_string_pretty(&pj).map_err(|e| e.to_string())?))
                        .map_err(|e| e.to_string())?;
                    Ok(json!({"ok": true, "summary": format!("Configured auto-detected hooks ({check_cmd})")}))
                }
                "rea_pack" => {
                    let msg = McpRegistry::configure_project_file(&wt, &json!({"action": "init_rea"}))?;
                    Ok(json!({"ok": true, "summary": msg}))
                }
                "cross_review" => {
                    let runners = cli::detected_runners();
                    let target = runners
                        .iter()
                        .find(|r| r.contains("codex") || r.contains("claude"))
                        .cloned()
                        .unwrap_or_else(|| Provider::new().roles().get("code").to_owned());
                    Provider::apply_config(ConfigOp::SetRole {
                        role: "reviewer",
                        model: Some(&target),
                        effort: Some("high"),
                    })?;
                    Ok(json!({"ok": true, "summary": format!("Routed `reviewer` role to {target} (high effort)")}))
                }
                "browser_gui" => super::notify::apply_notify_or_gateway_settings(
                    "bundle_browser_gui",
                    req,
                    state,
                    &wt,
                ),
                other => Err(format!("unknown bundle pack {other:?}")),
            }
        }
        "webhook" | "gateway_probe" => {
            super::notify::apply_notify_or_gateway_settings(section, req, state, &wt)
        }
        other => Err(format!("unknown settings section {other:?}")),
    }
}

/* ─── 4. Durable GitHub Queue Automation ─── */

fn infer_github_repo(wt: &Path) -> String {
    let raw = Command::new("git")
        .arg("-C")
        .arg(wt)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    let tail = raw
        .split("github.com")
        .nth(1)
        .unwrap_or("")
        .trim_start_matches([':', '/'])
        .trim_end_matches(".git");
    if tail.split('/').filter(|s| !s.is_empty()).count() == 2 {
        tail.to_owned()
    } else {
        String::new()
    }
}

fn resolve_automation_cfg_path(wt: &Path) -> PathBuf {
    let dot_path = wt.join(".twig/automation.json");
    if dot_path.exists() {
        dot_path
    } else {
        let root_path = wt.join("automation.json");
        if root_path.exists() {
            root_path
        } else {
            dot_path
        }
    }
}

fn load_normalized_auto_cfg(cfg_path: &Path, wt: &Path) -> Result<AutomationConfig, String> {
    let raw = std::fs::read_to_string(cfg_path).map_err(|_| "configure automation first".to_owned())?;
    let mut cfg: AutomationConfig = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    if cfg.repository_path == Path::new(".") || cfg.repository_path.as_os_str().is_empty() {
        cfg.repository_path = wt.to_path_buf();
    } else if cfg.repository_path.is_relative() {
        cfg.repository_path = wt.join(&cfg.repository_path);
    }
    if cfg.state_dir.is_relative() {
        cfg.state_dir = wt.join(&cfg.state_dir);
    }
    Ok(cfg)
}

pub(super) fn collect_automations(query: &str, state: &Arc<WebState>) -> Value {
    let wt_raw = query.split('&').find_map(|kv| kv.strip_prefix("wt=")).map(url_decode_simple);
    let wt = resolve_allowed_web_workspace(wt_raw.as_deref(), &state.default_repo)
        .unwrap_or_else(|_| state.default_repo.clone());
    let cfg_path = resolve_automation_cfg_path(&wt);
    let suggested_repo = infer_github_repo(&wt);
    let running = state.automation_running.load(Ordering::Relaxed);
    if !cfg_path.exists() {
        return json!({
            "configured": false,
            "suggested_repo": suggested_repo,
            "running": running,
            "config_path": cfg_path.display().to_string(),
            "items": [],
        });
    }
    let cfg = match load_normalized_auto_cfg(&cfg_path, &wt) {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "configured": false,
                "suggested_repo": suggested_repo,
                "running": running,
                "error": e,
                "items": [],
            });
        }
    };
    let mut items = Automation::open(cfg.clone())
        .and_then(|a| a.queue_snapshot())
        .unwrap_or_default();
    let all_sessions = scan_sessions(None, 60);
    for it in &mut items {
        if let Some(wt_str) = it.get("worktree").and_then(Value::as_str) {
            if let Some(matched) = all_sessions
                .iter()
                .find(|s| s.worktree.as_deref() == Some(wt_str))
            {
                if let Some(obj) = it.as_object_mut() {
                    obj.insert("last_sid".into(), json!(matched.sid));
                }
            }
        }
    }
    json!({
        "configured": true,
        "suggested_repo": suggested_repo,
        "running": running,
        "config_path": cfg_path.display().to_string(),
        "config": cfg,
        "items": items,
    })
}

pub(super) fn apply_automations(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let action = req["action"].as_str().ok_or("action required")?;
    let wt = resolve_allowed_web_workspace(req["worktree"].as_str(), &state.default_repo)?;
    let cfg_path = resolve_automation_cfg_path(&wt);

    match action {
        "save_config" => {
            let create_pr = req["create_pr"].as_bool().unwrap_or(false);
            let mut cfg = load_normalized_auto_cfg(&cfg_path, &wt).unwrap_or_else(|_| AutomationConfig {
                state_dir: wt.join(".twig/automation-queue"),
                check_timeout_secs: 600,
                lease_secs: 3600,
                ..AutomationConfig::default()
            });
            cfg.repository = req["repository"].as_str().map(str::trim).unwrap_or("").to_owned();
            cfg.repository_path = wt.clone();
            cfg.label = req["label"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("twig").to_owned();
            cfg.poll_interval_secs = req["poll_interval_secs"].as_u64().unwrap_or(cfg.poll_interval_secs.max(300)).max(30);
            cfg.include_pull_requests = req["include_pull_requests"].as_bool().unwrap_or(false);
            cfg.check_command = req["check_command"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("cargo test --quiet").to_owned();
            cfg.permissions.push = create_pr;
            cfg.permissions.create_pr = create_pr;
            cfg.create_pr = create_pr;
            cfg.validate()?;
            let _ = Automation::open(cfg.clone())?;
            if let Some(p) = cfg_path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            let body = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
            std::fs::write(&cfg_path, format!("{body}\n")).map_err(|e| e.to_string())?;
            Ok(json!({"saved": true}))
        }
        "enqueue" => {
            let cfg = load_normalized_auto_cfg(&cfg_path, &wt)?;
            let number = req["number"].as_u64().filter(|&n| n > 0).unwrap_or_else(|| now_secs() % 100_000);
            let title = req["title"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("task title required")?;
            let body = req["body"].as_str().unwrap_or("");
            let kind = if req["kind"].as_str() == Some("pr") {
                SourceKind::PullRequest
            } else {
                SourceKind::Issue
            };
            let url = req["url"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| format!("https://github.com/{}/issues/{number}", cfg.repository));
            let item = WorkItem::new(&cfg.repository, kind, number, title, body, url);
            let mut auto = Automation::open(cfg)?;
            let added = auto.ingest(vec![item])?;
            broadcast_sse(state, &json!({"ev": "automation.updated"}));
            Ok(json!({"added": added}))
        }
        "poll_once" | "run_local" => {
            if state
                .automation_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return Err("automation poll/run is already active".into());
            }
            let cfg = load_normalized_auto_cfg(&cfg_path, &wt).inspect_err(|_| {
                state.automation_running.store(false, Ordering::SeqCst);
            })?;
            let exe = std::env::current_exe().map_err(|e| {
                state.automation_running.store(false, Ordering::SeqCst);
                e.to_string()
            })?;
            let local_only = action == "run_local";
            let st = state.clone();
            std::thread::spawn(move || {
                let runs = paths::state_dir().join("automation-sessions");
                let timeout = Duration::from_secs(cfg.check_timeout_secs.min(3600));
                let mut exec = crate::automation::TwigExecutor::new(
                    exe,
                    runs,
                    cfg.check_command.clone(),
                    timeout,
                    timeout,
                );
                let res = Automation::open(cfg).and_then(|mut a| {
                    if local_only {
                        a.run_once(&mut exec)
                    } else {
                        a.poll_once(&mut exec)
                    }
                });
                st.automation_running.store(false, Ordering::SeqCst);
                let err = res.err();
                broadcast_sse(&st, &json!({"ev": "automation.updated", "error": err}));
            });
            Ok(json!({"started": true}))
        }
        "resolve_shipping" => {
            let id = req["id"].as_str().ok_or("item id required")?;
            let ship_act = req["shipping_action"].as_str().unwrap_or("create_pr");
            let completed = req["completed"].as_bool().unwrap_or(true);
            let cfg = load_normalized_auto_cfg(&cfg_path, &wt)?;
            Automation::open(cfg)?.resolve_shipping(id, ship_act, completed)?;
            broadcast_sse(state, &json!({"ev": "automation.updated"}));
            Ok(json!({"resolved": true}))
        }
        other => Err(format!("unknown automation action {other:?}")),
    }
}

/* ─── 5. Local Usage, Cost, 53-Week Heatmap & Cache-Drop Anomaly Dashboard ─── */

fn estimate_model_usd(model: &str, input_tok: u64, cached_tok: u64, output_tok: u64) -> f64 {
    let m = model.to_ascii_lowercase();
    let (in_per_m, out_per_m) = if m.contains("opus") {
        (15.0, 75.0)
    } else if m.contains("haiku") {
        (0.80, 4.0)
    } else if m.contains("claude") || m.contains("sonnet") {
        (3.0, 15.0)
    } else if m.contains("o3") || m.contains("pro") {
        (2.0, 8.0)
    } else if m.contains("mini") || m.contains("flash") || m.contains("deepseek") {
        (0.30, 1.20)
    } else {
        (2.50, 10.0)
    };
    let uncached = input_tok.saturating_sub(cached_tok) as f64;
    let cached = cached_tok.min(input_tok) as f64;
    let out = output_tok as f64;
    (uncached * in_per_m + cached * (in_per_m * 0.1) + out * out_per_m) / 1_000_000.0
}

fn collect_ledger_paths() -> Vec<PathBuf> {
    let mut files = Vec::new();
    let state = paths::state_dir();
    let sess_dir = state.join("sessions");
    for d in [&sess_dir, &sess_dir.join("archive")] {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    files.push(p);
                }
            }
        }
    }
    for sub_name in ["subagents", "automation-sessions"] {
        if let Ok(rd) = std::fs::read_dir(state.join(sub_name)) {
            for dir_e in rd.flatten() {
                if dir_e.path().is_dir() {
                    if let Ok(inner) = std::fs::read_dir(dir_e.path()) {
                        for e in inner.flatten() {
                            let p = e.path();
                            if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                                files.push(p);
                            }
                        }
                    }
                }
            }
        }
    }
    files
}

pub(super) fn collect_usage_dashboard() -> Value {
    use std::io::{BufRead, BufReader};
    #[derive(Default)]
    struct ModelAgg {
        requests: u64,
        input_tokens: u64,
        cached_input_tokens: u64,
        output_tokens: u64,
        reasoning_tokens: u64,
        usd: f64,
        cache_drops: u64,
        retries: u64,
        ttfts: Vec<u64>,
    }

    #[derive(Default)]
    struct ProjAgg {
        path: String,
        requests: u64,
        tokens: u64,
        usd: f64,
        days_28: [u64; 28],
    }

    let now_day = (now_secs() / 86_400) as i64;
    let start_day = now_day - 370;
    let start_28 = now_day - 27;
    let mut day_buckets: Vec<(u64, u64, f64)> = vec![(0, 0, 0.0); 371];
    let mut by_model: std::collections::HashMap<String, ModelAgg> = std::collections::HashMap::new();
    let mut by_proj: std::collections::HashMap<String, ProjAgg> = std::collections::HashMap::new();
    let mut recent: Vec<Value> = Vec::new();
    let mut errors: Vec<Value> = Vec::new();
    let mut total_reqs = 0u64;
    let mut total_in = 0u64;
    let mut total_cached = 0u64;
    let mut total_out = 0u64;
    let mut total_thinking = 0u64;
    let mut total_usd = 0.0f64;
    let mut total_compactions = 0u64;
    let mut total_keepalives = 0u64;
    let mut total_anomalies = 0u64;
    let mut total_retries = 0u64;
    let mut total_stalls = 0u64;
    let mut win_events: Vec<(u64, String, u64, f64)> = Vec::new();

    for path in collect_ledger_paths() {
        let sid = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        let Ok(f) = std::fs::File::open(&path) else {
            continue;
        };
        let mut title = String::new();
        let mut proj_name = String::from("workspace");
        let mut proj_path = String::new();
        let mut prev_ts = 0u64;
        let mut prev_had_cache = false;
        let mut saw_compaction = false;
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            let ts = v["ts"].as_u64().unwrap_or(0);
            match v["kind"].as_str().unwrap_or("") {
                "session.meta" => {
                    if let Some(wt) = v["worktree"].as_str().or_else(|| v["data"]["worktree"].as_str()) {
                        let base_wt = wt.split("/.twig-worktrees/").next().unwrap_or(wt);
                        proj_path = base_wt.to_owned();
                        proj_name = Path::new(base_wt)
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| base_wt.to_owned());
                    }
                }
                "session.renamed" => {
                    if let Some(t) = v["title"].as_str() {
                        title = t.to_owned();
                    }
                }
                "message" if title.is_empty() && v["message"]["role"] == "user" => {
                    if let Some(t) = v["message"]["content"].as_str() {
                        title = t.lines().next().unwrap_or("").chars().take(48).collect();
                    }
                }
                "context.compacted" => {
                    total_compactions += 1;
                    saw_compaction = true;
                }
                "cache.keepalive" => total_keepalives += 1,
                "model.reply" => {
                    let model = v["model"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("unknown")
                        .to_owned();
                    let inp = v["usage"]["input_tokens"].as_u64().unwrap_or(0);
                    let cac = v["usage"]["cached_input_tokens"].as_u64().unwrap_or(0);
                    let outp = v["usage"]["output_tokens"].as_u64().unwrap_or(0);
                    let rtok = v["usage"]["reasoning_tokens"].as_u64().unwrap_or(0);
                    let ttft_ms = v["ttft_ms"].as_u64().filter(|&x| x > 0 && x <= 180_000);
                    let dur_ms = v["duration_ms"].as_u64();
                    let streamed = v["streamed"].as_bool();
                    let req_retries = v["retries"].as_u64().unwrap_or(0);
                    total_retries += req_retries;
                    if let Some(arr) = v["retry_reasons"].as_array() {
                        for rr in arr.iter().filter_map(Value::as_str) {
                            let low = rr.to_ascii_lowercase();
                            if low.contains("stalled") || low.contains("idle timeout") || low.contains("empty sse") || low.contains("unexpected eof") {
                                total_stalls += 1;
                                errors.push(json!({
                                    "ts": ts,
                                    "sid": sid,
                                    "title": if title.is_empty() { sid.clone() } else { title.clone() },
                                    "kind": "stream.stall",
                                    "detail": rr,
                                }));
                            }
                        }
                    }
                    let usd = estimate_model_usd(&model, inp, cac, outp);
                    if ts > 0 {
                        win_events.push((ts, model.clone(), inp + outp, usd));
                    }
                    let cache_drop = prev_had_cache
                        && prev_ts > 0
                        && ts.saturating_sub(prev_ts) < 300_000
                        && inp > 2_048
                        && cac == 0;
                    if cache_drop {
                        total_anomalies += 1;
                    }
                    prev_ts = ts;
                    prev_had_cache = cac > 1_024;

                    total_reqs += 1;
                    total_in += inp;
                    total_cached += cac;
                    total_out += outp;
                    total_thinking += rtok;
                    total_usd += usd;

                    let entry = by_model.entry(model.clone()).or_default();
                    entry.requests += 1;
                    entry.input_tokens += inp;
                    entry.cached_input_tokens += cac;
                    entry.output_tokens += outp;
                    entry.reasoning_tokens += rtok;
                    entry.usd += usd;
                    entry.retries += req_retries;
                    if let Some(tf) = ttft_ms {
                        entry.ttfts.push(tf);
                    }
                    if cache_drop {
                        entry.cache_drops += 1;
                    }

                    let pa = by_proj.entry(proj_name.clone()).or_default();
                    if pa.path.is_empty() && !proj_path.is_empty() {
                        pa.path = proj_path.clone();
                    }
                    pa.requests += 1;
                    pa.tokens += inp + outp;
                    pa.usd += usd;
                    if ts > 0 {
                        let day = (ts / 86_400_000) as i64;
                        if day >= start_day && day <= now_day {
                            let idx = (day - start_day) as usize;
                            day_buckets[idx].0 += 1;
                            day_buckets[idx].1 += inp + outp;
                            day_buckets[idx].2 += usd;
                        }
                        if day >= start_28 && day <= now_day {
                            pa.days_28[(day - start_28) as usize] += inp + outp;
                        }
                    }

                    recent.push(json!({
                        "ts": ts,
                        "sid": sid,
                        "project": proj_name,
                        "title": if title.is_empty() { sid.clone() } else { title.clone() },
                        "model": model,
                        "input_tokens": inp,
                        "cached_input_tokens": cac,
                        "output_tokens": outp,
                        "reasoning_tokens": rtok,
                        "usd": usd,
                        "ttft_ms": ttft_ms,
                        "duration_ms": dur_ms,
                        "streamed": streamed,
                        "retries": req_retries,
                        "cache_drop": cache_drop,
                        "after_compaction": saw_compaction,
                    }));
                    saw_compaction = false;
                }
                "tool.result" => {
                    let code = v["exit_code"].as_i64().unwrap_or(0);
                    if code != 0 {
                        let tool_name = v["tool"].as_str().unwrap_or("tool");
                        let detail: String = v["output"]
                            .as_str()
                            .unwrap_or("")
                            .lines()
                            .next()
                            .unwrap_or("non-zero exit")
                            .chars()
                            .take(160)
                            .collect();
                        errors.push(json!({
                            "ts": ts,
                            "sid": sid,
                            "title": if title.is_empty() { sid.clone() } else { title.clone() },
                            "kind": format!("{tool_name} (exit {code})"),
                            "detail": detail,
                        }));
                    }
                }
                "guard.tripped" => {
                    let lvl = v["level"].as_str().unwrap_or("warn");
                    errors.push(json!({
                        "ts": ts,
                        "sid": sid,
                        "title": if title.is_empty() { sid.clone() } else { title.clone() },
                        "kind": format!("guard.{lvl}"),
                        "detail": format!("turns_used={}", v["turns_used"].as_u64().unwrap_or(0)),
                    }));
                }
                _ => {}
            }
        }
    }

    recent.sort_by_key(|r| std::cmp::Reverse(r["ts"].as_u64().unwrap_or(0)));
    recent.truncate(80);
    errors.sort_by_key(|r| std::cmp::Reverse(r["ts"].as_u64().unwrap_or(0)));
    let total_errors = errors.len() as u64;
    errors.truncate(60);

    let mut model_rows: Vec<Value> = by_model
        .into_iter()
        .map(|(m, mut a)| {
            let hit = if a.input_tokens > 0 {
                (a.cached_input_tokens as f64 * 100.0) / (a.input_tokens as f64)
            } else {
                0.0
            };
            a.ttfts.sort_unstable();
            let avg_ttft = (!a.ttfts.is_empty())
                .then(|| a.ttfts.iter().sum::<u64>() / (a.ttfts.len() as u64));
            let p50_ttft = (!a.ttfts.is_empty()).then(|| a.ttfts[a.ttfts.len() / 2]);
            let p90_ttft = (!a.ttfts.is_empty())
                .then(|| a.ttfts[((a.ttfts.len() * 9) / 10).min(a.ttfts.len() - 1)]);
            json!({
                "model": m,
                "requests": a.requests,
                "input_tokens": a.input_tokens,
                "cached_input_tokens": a.cached_input_tokens,
                "output_tokens": a.output_tokens,
                "reasoning_tokens": a.reasoning_tokens,
                "cache_hit_pct": (hit * 10.0).round() / 10.0,
                "usd": (a.usd * 10_000.0).round() / 10_000.0,
                "cache_drops": a.cache_drops,
                "retries": a.retries,
                "avg_ttft_ms": avg_ttft,
                "p50_ttft_ms": p50_ttft,
                "p90_ttft_ms": p90_ttft,
            })
        })
        .collect();
    model_rows.sort_by(|a, b| {
        b["usd"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["usd"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let daily: Vec<Value> = day_buckets
        .into_iter()
        .enumerate()
        .map(|(i, (reqs, toks, usd))| {
            json!({
                "day_offset": i,
                "epoch_day": start_day + i as i64,
                "requests": reqs,
                "tokens": toks,
                "usd": (usd * 10_000.0).round() / 10_000.0,
            })
        })
        .collect();

    let cache_hit_pct = if total_in > 0 {
        ((total_cached as f64 * 1000.0) / (total_in as f64)).round() / 10.0
    } else {
        0.0
    };

    let mut proj_rows: Vec<Value> = by_proj
        .into_iter()
        .map(|(name, p)| {
            json!({
                "name": name,
                "path": p.path,
                "requests": p.requests,
                "tokens": p.tokens,
                "usd": (p.usd * 10_000.0).round() / 10_000.0,
                "days_28": p.days_28,
            })
        })
        .collect();
    proj_rows.sort_by(|a, b| b["tokens"].as_u64().unwrap_or(0).cmp(&a["tokens"].as_u64().unwrap_or(0)));

    let windows = super::workspace::summarize_quota_windows(&win_events, now_secs().saturating_mul(1_000));
    json!({
        "totals": {
            "requests": total_reqs,
            "input_tokens": total_in,
            "cached_input_tokens": total_cached,
            "output_tokens": total_out,
            "reasoning_tokens": total_thinking,
            "cache_hit_pct": cache_hit_pct,
            "usd": (total_usd * 10_000.0).round() / 10_000.0,
            "compactions": total_compactions,
            "keepalives": total_keepalives,
            "cache_anomalies": total_anomalies,
            "retries": total_retries,
            "stream_stalls": total_stalls,
            "errors": total_errors,
        },
        "windows": windows,
        "models": model_rows,
        "projects": proj_rows,
        "daily": daily,
        "recent": recent,
        "errors": errors,
        "pricing": [
            {"family": "Claude Opus 4.6", "match": "opus", "in_m": 15.0, "cache_m": 1.50, "out_m": 75.0},
            {"family": "Claude Sonnet 4.6", "match": "sonnet", "in_m": 3.0, "cache_m": 0.30, "out_m": 15.0},
            {"family": "Claude Haiku 4.5", "match": "haiku", "in_m": 0.80, "cache_m": 0.08, "out_m": 4.0},
            {"family": "GPT-5.4 / Codex / o3", "match": "gpt-5 / o3", "in_m": 2.50, "cache_m": 0.25, "out_m": 10.0},
            {"family": "Gemini 2.5 Pro", "match": "gemini-pro", "in_m": 2.50, "cache_m": 0.25, "out_m": 10.0},
            {"family": "Gemini Flash / Mini / DeepSeek", "match": "flash / mini / deepseek", "in_m": 0.30, "cache_m": 0.03, "out_m": 1.20},
        ],
    })
}

pub(super) fn run_web_workflow(req: &Value, default_repo: &Path) -> Result<Value, String> {
    let repo_pb = resolve_allowed_web_workspace(
        req.get("repo").and_then(Value::as_str),
        default_repo,
    )?;
    let repo = repo_pb.display().to_string();
    let action = req.get("action").and_then(Value::as_str).unwrap_or("");
    match action {
        "sharpen" => {
            let draft = req.get("draft").and_then(Value::as_str).unwrap_or("");
            let rewritten = crate::runtime::workflows::sharpen_draft(&repo, draft)?;
            Ok(json!({ "sharpened": rewritten }))
        }
        "walkthrough_artifact" => {
            let sid = req
                .get("sid")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty());
            let target = req
                .get("target")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            crate::runtime::workflows::run_walkthrough_artifact(&repo, target, sid)
        }
        "grill_prompt" => {
            let idea = req.get("idea").and_then(Value::as_str).unwrap_or("");
            Ok(json!({ "prompt": crate::runtime::workflows::build_grill_prompt(idea) }))
        }
        "prototype_prompt" => {
            let goal = req.get("goal").and_then(Value::as_str).unwrap_or("");
            Ok(json!({ "prompt": crate::runtime::workflows::build_prototype_prompt(goal) }))
        }
        "review" => {
            let (md, repair_prompt) = crate::runtime::workflows::run_independent_review(&repo)?;
            let has_blockers = repair_prompt.is_some();
            Ok(json!({
                "markdown": md,
                "review": md,
                "has_blockers": has_blockers,
                "verdict": if has_blockers { "changes_requested" } else { "clean" },
                "repair_prompt": repair_prompt
            }))
        }
        "subagent_patch" => {
            let sid = req
                .get("sid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("sid required")?;
            let apply = req.get("apply").and_then(Value::as_bool).unwrap_or(false);
            let runs_root = paths::state_dir().join("subagents");
            crate::runtime::subagent::inspect_or_apply_subagent_patch(
                Path::new(&repo),
                &runs_root,
                sid,
                apply,
            )
        }
        other => Err(format!("unknown workflow action {other:?}")),
    }
}

/// Safely preview a worktree-confined source file around an optional 1-based `?line=` for
/// `File:Line` deep links and inline preview popovers.
pub(super) fn preview_repo_file(query: &str, default_repo: &Path) -> Result<Value, String> {
    let mut wt_raw = String::new();
    let mut rel_path = String::new();
    let mut center_line: usize = 1;
    for kv in query.split('&') {
        if let Some(v) = kv.strip_prefix("wt=") {
            wt_raw = url_decode_simple(v);
        } else if let Some(v) = kv.strip_prefix("path=") {
            rel_path = url_decode_simple(v);
        } else if let Some(v) = kv.strip_prefix("line=") {
            center_line = v.parse::<usize>().unwrap_or(1).max(1);
        }
    }
    let clean_rel = rel_path.trim().trim_start_matches("./");
    if clean_rel.is_empty() || is_sensitive_secret_path(clean_rel) {
        return Err("refused or invalid path".into());
    }
    let canon_root = resolve_allowed_web_workspace(
        (!wt_raw.is_empty()).then_some(wt_raw.as_str()),
        default_repo,
    )?;
    let candidate = if Path::new(clean_rel).is_absolute() {
        PathBuf::from(clean_rel)
    } else {
        canon_root.join(clean_rel)
    };
    let canon_file = candidate
        .canonicalize()
        .map_err(|_| format!("file not found: {clean_rel}"))?;
    if !canon_file.starts_with(&canon_root)
        || !canon_file.is_file()
        || is_sensitive_secret_path(&canon_file.to_string_lossy())
    {
        return Err("path outside worktree or sensitive".into());
    }
    let content = std::fs::read_to_string(&canon_file).map_err(|e| e.to_string())?;
    let all_lines: Vec<&str> = content.lines().collect();
    let total = all_lines.len();
    let start = center_line.saturating_sub(25).max(1);
    let end = (center_line + 35).min(total.max(1));
    let mut snippet = String::new();
    for idx in start..=end {
        if let Some(line_txt) = all_lines.get(idx - 1) {
            let mark = if idx == center_line { "▶" } else { " " };
            snippet.push_str(&format!("{mark}{idx:>4} │ {line_txt}\n"));
        }
    }
    let display_rel = canon_file
        .strip_prefix(&canon_root)
        .unwrap_or(&canon_file)
        .display()
        .to_string();
    let low_rel = display_rel.to_ascii_lowercase();
    let table = if content.len() <= 2_097_152 && (low_rel.ends_with(".csv") || low_rel.ends_with(".tsv")) {
        Some(crate::runtime::freehand::parse_delimited_table(&content, if low_rel.ends_with(".tsv") { '\t' } else { ',' }, 250, 60))
    } else { None };
    let capped_content: String = content.chars().take(65_536).collect();
    Ok(json!({
        "path": display_rel, "abs_path": canon_file.display().to_string(),
        "line": center_line, "lines": total, "start_line": start, "end_line": end,
        "total_lines": total, "snippet": snippet, "content": capped_content, "table": table,
    }))
}
