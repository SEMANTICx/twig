//! Specialist Bots (`~/.config/twig/bots/<name>`) HTTP API for `twig web`:
//! lists/creates/imports Orca bots, serves & edits `SOUL.md`, `MEMORY.md`, and `items.json`,
//! manages workshop `takeover`/`release` (including isolated Git worktree provisioning),
//! and rotates or switches persistent Bot Home chat sessions (`home_sid`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::{broadcast_sse, url_decode_simple, workspace, WebState};
use crate::config::paths;
use crate::runtime::bot;
use crate::runtime::session::scan_sessions;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Allow Bot Home directories (`~/.config/twig/bots/<name>`) and any Bot-owned
/// workshop repositories (plus their `.twig-worktrees` siblings) inside Web workspace checks.
pub(super) fn is_allowed_bot_path(cand: &Path) -> bool {
    let bots_dir = bot::bots_root();
    let canon_bots = bots_dir.canonicalize().unwrap_or(bots_dir);
    if cand == canon_bots || cand.starts_with(&canon_bots) {
        return true;
    }
    let Ok(entries) = fs::read_dir(&canon_bots) else {
        return false;
    };
    for ent in entries.flatten() {
        let home = ent.path();
        let Ok(rec) = bot::load_bot_record(&home) else {
            continue;
        };
        for ws in rec.workspaces {
            let Ok(cp) = PathBuf::from(&ws.path).canonicalize() else {
                continue;
            };
            if cand == cp || cand.starts_with(&cp) {
                return true;
            }
            if let Some(par) = cp.parent() {
                let wt_dir = par.join(".twig-worktrees");
                if cand == wt_dir || cand.starts_with(&wt_dir) {
                    return true;
                }
            }
        }
    }
    false
}

fn discover_unimported_orca_bots() -> Vec<String> {
    let orca_root = paths::home().join(".orca").join("bots");
    let Ok(rd) = fs::read_dir(&orca_root) else {
        return Vec::new();
    };
    let existing: HashSet<String> = bot::list_bots_json()
        .into_iter()
        .filter_map(|b| b["name"].as_str().map(str::to_owned))
        .collect();
    let mut out = Vec::new();
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_dir() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') || existing.contains(name) {
            continue;
        }
        if p.join("SOUL.md").is_file() || p.join("bot.json").is_file() || p.join("MEMORY.md").is_file() {
            out.push(name.to_owned());
        }
    }
    out.sort();
    out
}

pub(super) fn handle_get(query: &str, state: &Arc<WebState>) -> Result<Value, String> {
    let running: HashSet<String> = state
        .runs
        .lock()
        .map(|g| g.keys().cloned().collect())
        .unwrap_or_default();

    let name_opt = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("name="))
        .map(url_decode_simple)
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    if let Some(name) = name_opt {
        let home = bot::bot_home_dir(&name)?;
        let rec = bot::load_bot_record(&home)?;
        let soul = fs::read_to_string(home.join("SOUL.md")).unwrap_or_default();
        let memory = fs::read_to_string(home.join("MEMORY.md")).unwrap_or_default();
        let items = bot::load_bot_items(&home);

        let enriched_ws: Vec<Value> = rec
            .workspaces
            .iter()
            .map(|w| {
                let p = Path::new(&w.path);
                let exists = p.is_dir();
                let branch = if exists && w.is_git {
                    Command::new("git")
                        .arg("-C")
                        .arg(p)
                        .args(["rev-parse", "--abbrev-ref", "HEAD"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let dirty = exists
                    && w.is_git
                    && Command::new("git")
                        .arg("-C")
                        .arg(p)
                        .args(["status", "--porcelain"])
                        .output()
                        .is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
                json!({
                    "path": w.path,
                    "label": w.label,
                    "goal": w.goal,
                    "is_git": w.is_git,
                    "exists": exists,
                    "branch": branch,
                    "dirty": dirty,
                    "added_ms": w.added_ms,
                })
            })
            .collect();

        let scanned = scan_sessions(Some(&home), 30);
        let mut seen_sids = HashSet::new();
        let mut threads = Vec::new();
        let mut ordered_sids = vec![rec.home_sid.clone()];
        for h in rec.chat_history.iter().rev() {
            if !ordered_sids.contains(h) {
                ordered_sids.push(h.clone());
            }
        }
        for s in &scanned {
            if !ordered_sids.contains(&s.sid) {
                ordered_sids.push(s.sid.clone());
            }
        }
        for (idx, sid) in ordered_sids.into_iter().enumerate() {
            if !seen_sids.insert(sid.clone()) {
                continue;
            }
            let found = scanned.iter().find(|x| x.sid == sid);
            threads.push(json!({
                "sid": sid,
                "active": sid == rec.home_sid,
                "running": running.contains(&sid),
                "label": found.map(|f| f.label.clone()).unwrap_or_else(|| format!("Home Chat #{}", idx + 1)),
                "age": found.map(|f| f.age.clone()).unwrap_or_else(|| "ready".into()),
                "status": found.map(|f| f.status.clone()).unwrap_or_else(|| "settled".into()),
            }));
        }

        return Ok(json!({
            "home": home.display().to_string(),
            "bot": rec,
            "soul": soul,
            "memory": memory,
            "memory_lines": memory.lines().count(),
            "memory_cap": bot::BOT_MEMORY_LINE_CAP,
            "items": items,
            "workspaces": enriched_ws,
            "threads": threads,
            "running": running.contains(&rec.home_sid),
        }));
    }

    let mut bots = bot::list_bots_json();
    for b in &mut bots {
        let is_run = b["home_sid"]
            .as_str()
            .is_some_and(|sid| running.contains(sid));
        if let Some(obj) = b.as_object_mut() {
            obj.insert("running".into(), json!(is_run));
        }
    }
    Ok(json!({
        "bots": bots,
        "bots_root": bot::bots_root().display().to_string(),
        "orca_bots": discover_unimported_orca_bots(),
    }))
}

pub(super) fn handle_post(req: &Value, state: &Arc<WebState>) -> Result<Value, String> {
    let action = req["action"].as_str().unwrap_or("list");
    let notify_bot = |bot_name: &str| {
        broadcast_sse(state, &json!({"ev": "bot.updated", "bot": bot_name}));
    };

    match action {
        "create" => {
            let name = req["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("bot name required")?;
            let purpose = req["purpose"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let template = req["template"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let model = req["model"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let repos: Vec<String> = req["repos"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let (home, rec) = bot::create_bot(name, purpose, template, model, &repos)?;
            notify_bot(&rec.name);
            Ok(json!({"ok": true, "home": home.display().to_string(), "bot": rec}))
        }
        "import_orca" => {
            let src_raw = req["source"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Orca bot name or path required")?;
            let direct = PathBuf::from(src_raw);
            let src_dir = if direct.is_dir() {
                direct
            } else {
                paths::home().join(".orca").join("bots").join(src_raw)
            };
            let custom = req["name"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let (home, rec) = bot::import_orca_bot(&src_dir, custom)?;
            notify_bot(&rec.name);
            Ok(json!({"ok": true, "home": home.display().to_string(), "bot": rec}))
        }
        "update" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let home = bot::bot_home_dir(name)?;
            let mut rec = bot::load_bot_record(&home)?;
            if let Some(p) = req.get("purpose").and_then(Value::as_str) {
                if !p.trim().is_empty() {
                    rec.purpose = p.trim().to_owned();
                }
            }
            if let Some(m) = req.get("model").and_then(Value::as_str) {
                rec.model = (!m.trim().is_empty()).then(|| m.trim().to_owned());
            }
            bot::save_bot_record(&home, &rec)?;
            notify_bot(&rec.name);
            Ok(json!({"ok": true, "bot": rec}))
        }
        "soul_save" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let content = req["content"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("SOUL.md content cannot be empty")?;
            let home = bot::bot_home_dir(name)?;
            let mut rec = bot::load_bot_record(&home)?;
            let clean = bot::scrub_bot_doc(content);
            fs::write(home.join("SOUL.md"), format!("{}\n", clean.trim_end()))
                .map_err(|e| e.to_string())?;
            if let Some(desc) = bot::soul_description(&clean) {
                rec.purpose = desc;
                let _ = bot::save_bot_record(&home, &rec);
            }
            notify_bot(&rec.name);
            Ok(json!({"ok": true, "purpose": rec.purpose}))
        }
        "memory_save" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let content = req["content"].as_str().unwrap_or("");
            let home = bot::bot_home_dir(name)?;
            let _ = bot::load_bot_record(&home)?;
            let clean = bot::scrub_bot_doc(content);
            let normalized = if clean.trim().is_empty() {
                "# Memory\n".to_owned()
            } else {
                format!("{}\n", clean.trim_end())
            };
            fs::write(home.join("MEMORY.md"), normalized).map_err(|e| e.to_string())?;
            notify_bot(name.trim());
            Ok(json!({"ok": true}))
        }
        "memory_add" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let fact = req["fact"].as_str().unwrap_or("");
            let home = bot::bot_home_dir(name)?;
            let line = bot::add_bot_memory(&home, fact)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "line": line}))
        }
        "memory_forget" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let q = req["query"].as_str().unwrap_or("");
            let home = bot::bot_home_dir(name)?;
            let removed = bot::forget_bot_memory(&home, q)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "removed": removed}))
        }
        "item_add" | "item_set" | "item_done" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let home = bot::bot_home_dir(name)?;
            let (out, code) = bot::invoke_bot_tool(&home, None, req);
            if code != 0 {
                return Err(out);
            }
            notify_bot(name.trim());
            Ok(json!({"ok": true, "item": serde_json::from_str::<Value>(&out).unwrap_or(json!(out))}))
        }
        "item_delete" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let id = req["id"].as_u64().ok_or("item id required")?;
            let home = bot::bot_home_dir(name)?;
            let mut items = bot::load_bot_items(&home);
            let before = items.len();
            items.retain(|i| i.id != id);
            bot::save_bot_items(&home, &items)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "removed": items.len() < before}))
        }
        "new_chat" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let home = bot::bot_home_dir(name)?;
            if let Some(sw) = req["switch_sid"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let mut rec = bot::load_bot_record(&home)?;
                if !rec.chat_history.iter().any(|x| x == sw) {
                    rec.chat_history.push(sw.to_owned());
                }
                rec.home_sid = sw.to_owned();
                bot::save_bot_record(&home, &rec)?;
                notify_bot(&rec.name);
                return Ok(json!({"ok": true, "sid": sw}));
            }
            let new_sid = bot::rotate_home_chat(name)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "sid": new_sid}))
        }
        "takeover" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let raw_repo = req["repo"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("repo path required")?;
            let goal = req["goal"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let target_repo = if let Some(slug) = req["new_worktree_slug"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let wt = workspace::provision_isolated_worktree(
                    Path::new(raw_repo),
                    slug,
                    req["branch_prefix"].as_str(),
                )?;
                wt.display().to_string()
            } else {
                raw_repo.to_owned()
            };
            let ws = bot::takeover_workspace(name, &target_repo, goal)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "workspace": ws}))
        }
        "release" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let sel = req["repo"].as_str().ok_or("workspace selector required")?;
            let removed = bot::release_workspace(name, sel)?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "removed": removed}))
        }
        "archive" => {
            let name = req["name"].as_str().ok_or("bot name required")?;
            let home = bot::bot_home_dir(name)?;
            if !home.exists() {
                return Err("bot not found".into());
            }
            let dst_dir = bot::bots_root().join(".archive");
            fs::create_dir_all(&dst_dir).map_err(|e| e.to_string())?;
            let dst = dst_dir.join(format!("{}-{}", name.trim(), now_secs()));
            fs::rename(&home, &dst).map_err(|e| e.to_string())?;
            notify_bot(name.trim());
            Ok(json!({"ok": true, "archived_to": dst.display().to_string()}))
        }
        other => Err(format!("unknown bot action {other:?}")),
    }
}
