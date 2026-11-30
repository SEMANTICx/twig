//! First-class persistent Artifacts engine (`html`, `markdown`, `plan`, `svg`, `mermaid`):
//! multi-version storage, surgical `patch` updates, Plan approval & user comments,
//! standalone `/artifacts/<id>` full-page host shell, and sandboxed `window.twig.db` KV bridge.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;

const MAX_VERSIONS: usize = 25;
const MAX_CONTENT_BYTES: usize = 512 * 1024;
const MAX_KV_KEYS: usize = 64;
const MAX_KV_BYTES: usize = 128 * 1024;
const MAX_COMMENTS: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtifactVersion {
    version: u32,
    label: String,
    content: String,
    created_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtifactComment {
    id: String,
    version: u32,
    #[serde(default)]
    target: String,
    text: String,
    #[serde(default)]
    resolved: bool,
    created_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtifactDoc {
    id: String,
    title: String,
    kind: String,
    #[serde(default)]
    sid: String,
    #[serde(default)]
    worktree: String,
    #[serde(default)]
    request_feedback: bool,
    #[serde(default)]
    approved_version: Option<u32>,
    created_ms: u64,
    updated_ms: u64,
    versions: Vec<ArtifactVersion>,
    #[serde(default)]
    kv: BTreeMap<String, Value>,
    #[serde(default)]
    comments: Vec<ArtifactComment>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn default_items_dir(artifacts_dir: Option<&Path>) -> PathBuf {
    match artifacts_dir {
        Some(dir) => dir.join("items"),
        None => paths::state_dir().join("sessions/artifacts/items"),
    }
}

fn sanitize_id(raw: &str) -> Option<String> {
    let s: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .split('-')
        .filter(|seg| !seg.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let clipped: String = s.chars().take(48).collect();
    let clean = clipped.trim_matches(['-', '_']).to_owned();
    if clean.is_empty() || !clean.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        None
    } else {
        Some(clean)
    }
}

fn normalize_kind(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "html" | "htm" | "app" | "widget" => "html",
        "plan" | "implementation_plan" => "plan",
        "svg" => "svg",
        "mermaid" | "mmd" | "diagram" => "mermaid",
        _ => "markdown",
    }
}

fn item_path(items_dir: &Path, id: &str) -> Result<PathBuf, String> {
    let clean = sanitize_id(id).ok_or_else(|| format!("invalid artifact id {id:?}"))?;
    if clean != id.trim() && raw_has_traversal(id) {
        return Err(format!("refused artifact id {id:?}"));
    }
    Ok(items_dir.join(format!("{clean}.json")))
}

fn raw_has_traversal(raw: &str) -> bool {
    raw.contains('/') || raw.contains('\\') || raw.contains("..")
}

fn load_doc(items_dir: &Path, id: &str) -> Result<ArtifactDoc, String> {
    let path = item_path(items_dir, id)?;
    let text = std::fs::read_to_string(&path).map_err(|_| format!("artifact {id:?} not found"))?;
    serde_json::from_str(&text).map_err(|e| format!("corrupt artifact {id:?}: {e}"))
}

fn save_doc_atomic(items_dir: &Path, doc: &ArtifactDoc) -> Result<(), String> {
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::fs::create_dir_all(items_dir).map_err(|e| format!("create artifacts dir: {e}"))?;
    let dst = items_dir.join(format!("{}.json", doc.id));
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = items_dir.join(format!(".{}.{}-{seq}.tmp", doc.id, std::process::id()));
    let payload = serde_json::to_vec_pretty(doc).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, payload).map_err(|e| format!("write artifact tmp: {e}"))?;
    std::fs::rename(&tmp, &dst).map_err(|e| format!("commit artifact: {e}"))
}

fn apply_string_patch(
    src: &str,
    old_str: &str,
    new_str: &str,
    replace_all: bool,
) -> Result<(String, usize), String> {
    if old_str.is_empty() {
        return Err("patch requires non-empty `old_string`".into());
    }
    let matches = src.matches(old_str).count();
    if matches == 0 {
        return Err("`old_string` not found in latest artifact version; call artifact(action=\"read\") to verify exact lines".into());
    }
    if matches > 1 && !replace_all {
        return Err(format!(
            "`old_string` matched {matches} locations; provide more surrounding lines or set `replace_all: true`"
        ));
    }
    if replace_all {
        Ok((src.replace(old_str, new_str), matches))
    } else {
        Ok((src.replacen(old_str, new_str, 1), 1))
    }
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn safe_json_for_script(val: &Value) -> String {
    val.to_string().replace("</", "<\\/")
}

fn inject_twig_bridge(html: &str, id: &str, kv: &BTreeMap<String, Value>) -> String {
    let init_kv = safe_json_for_script(&serde_json::to_value(kv).unwrap_or_else(|_| json!({})));
    let id_json = safe_json_for_script(&json!(id));
    let bridge = format!(
        r#"<script>(function(){{const ID={id_json},cache={init_kv},pend=new Map();let seq=1;window.addEventListener("message",e=>{{const d=e.data;if(!d||!d.__twig_art_res||!pend.has(d.reqId))return;const p=pend.get(d.reqId);pend.delete(d.reqId);d.error?p.rej(new Error(d.error)):p.res(d.value);}});const ask=(op,pl)=>new Promise((res,rej)=>{{const reqId=seq++;pend.set(reqId,{{res,rej}});parent.postMessage(Object.assign({{__twig_art:true,id:ID,reqId,op}},pl||{{}}),"*");setTimeout(()=>{{if(pend.has(reqId)){{pend.delete(reqId);res(undefined);}}}},4000);}});window.twig={{id:ID,db:{{snapshot:()=>JSON.parse(JSON.stringify(cache)),get:async(k,fb)=>{{const s=String(k);if(Object.prototype.hasOwnProperty.call(cache,s))return cache[s];const v=await ask("db_get",{{key:s}});if(v!==undefined)cache[s]=v;return v===undefined?fb:v;}},set:async(k,v)=>{{const s=String(k);cache[s]=v;return ask("db_set",{{key:s,value:v}});}},delete:async(k)=>{{const s=String(k);delete cache[s];return ask("db_del",{{key:s}});}},all:async()=>{{const a=await ask("db_all");if(a&&typeof a==="object")Object.assign(cache,a);return JSON.parse(JSON.stringify(cache));}}}},comment:(text,target)=>ask("comment",{{text:String(text||""),target:String(target||"")}})}};}})();</script>"#
    );
    let lower = html.to_ascii_lowercase();
    if let Some(pos) = lower.find("<head>") {
        let split = pos + "<head>".len();
        format!("{}{bridge}{}", &html[..split], &html[split..])
    } else if let Some(pos) = lower.find("<html>") {
        let split = pos + "<html>".len();
        format!("{}<head>{bridge}</head>{}", &html[..split], &html[split..])
    } else {
        format!("{bridge}\n{html}")
    }
}

fn summarize_doc(doc: &ArtifactDoc) -> Value {
    let latest = doc.versions.last();
    let unresolved = doc.comments.iter().filter(|c| !c.resolved).count();
    json!({
        "id": doc.id,
        "title": doc.title,
        "kind": doc.kind,
        "sid": doc.sid,
        "worktree": doc.worktree,
        "version": latest.map(|v| v.version).unwrap_or(1),
        "total_versions": doc.versions.len(),
        "label": latest.map(|v| v.label.as_str()).unwrap_or(""),
        "request_feedback": doc.request_feedback,
        "approved_version": doc.approved_version,
        "comment_count": unresolved,
        "kv_keys": doc.kv.len(),
        "updated_ms": doc.updated_ms,
        "url": format!("/artifacts/{}", doc.id),
    })
}

fn detail_doc(doc: &ArtifactDoc, req_ver: Option<u32>) -> Value {
    let ver_entry = req_ver
        .and_then(|v| doc.versions.iter().find(|x| x.version == v))
        .or_else(|| doc.versions.last());
    let content = ver_entry.map(|v| v.content.as_str()).unwrap_or("");
    let ver_num = ver_entry.map(|v| v.version).unwrap_or(1);
    let injected = if doc.kind == "html" {
        Some(inject_twig_bridge(content, &doc.id, &doc.kv))
    } else {
        None
    };
    let versions_meta: Vec<Value> = doc
        .versions
        .iter()
        .map(|v| json!({"version": v.version, "label": v.label, "created_ms": v.created_ms}))
        .collect();
    json!({
        "id": doc.id,
        "title": doc.title,
        "kind": doc.kind,
        "sid": doc.sid,
        "worktree": doc.worktree,
        "version": ver_num,
        "total_versions": doc.versions.len(),
        "label": ver_entry.map(|v| v.label.as_str()).unwrap_or(""),
        "content": content,
        "injected_html": injected,
        "request_feedback": doc.request_feedback,
        "approved_version": doc.approved_version,
        "versions": versions_meta,
        "kv": doc.kv,
        "comments": doc.comments,
        "updated_ms": doc.updated_ms,
        "url": format!("/artifacts/{}", doc.id),
    })
}

fn scan_docs(items_dir: &Path, filter_sid: Option<&str>) -> Vec<ArtifactDoc> {
    let Ok(rd) = std::fs::read_dir(items_dir) else {
        return Vec::new();
    };
    let mut docs = Vec::new();
    for entry in rd.filter_map(Result::ok) {
        let p = entry.path();
        if p.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(txt) = std::fs::read_to_string(&p) else {
            continue;
        };
        let Ok(doc) = serde_json::from_str::<ArtifactDoc>(&txt) else {
            continue;
        };
        if let Some(s) = filter_sid.filter(|s| !s.is_empty()) {
            if doc.sid != s {
                continue;
            }
        }
        docs.push(doc);
    }
    docs.sort_by_key(|d| std::cmp::Reverse(d.updated_ms));
    docs
}

/// Agent `artifact` tool entry point (`create` / `update` / `patch` / `read` / `list` / `delete`).
pub fn invoke_tool(
    args: &Value,
    artifacts_dir: Option<&Path>,
    sid: Option<&str>,
    worktree: &Path,
    emit: &mut dyn FnMut(Value),
) -> (String, i32) {
    let items_dir = default_items_dir(artifacts_dir);
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_else(|| {
            if args.get("old_string").is_some() {
                "patch"
            } else if args.get("content").is_some() {
                "create"
            } else if args.get("id").is_some() {
                "read"
            } else {
                "list"
            }
        });

    match action {
        "create" | "update" => {
            let content = match args.get("content").and_then(Value::as_str) {
                Some(c) if !c.trim().is_empty() => c,
                _ => return ("artifact error: `content` is required for create/update".into(), 1),
            };
            if content.len() > MAX_CONTENT_BYTES {
                return (
                    format!("artifact error: content exceeds {} KB limit", MAX_CONTENT_BYTES / 1024),
                    1,
                );
            }
            let raw_title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let id = match args.get("id").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                Some(raw_id) => {
                    if raw_has_traversal(raw_id) {
                        return (format!("artifact error: invalid id {raw_id:?}"), 1);
                    }
                    match sanitize_id(raw_id) {
                        Some(clean) => clean,
                        None => return (format!("artifact error: invalid id {raw_id:?}"), 1),
                    }
                }
                None => raw_title
                    .and_then(sanitize_id)
                    .unwrap_or_else(|| format!("art-{}", now_ms() % 1_000_000)),
            };
            let ts = now_ms();
            let existing = load_doc(&items_dir, &id).ok();
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .map(normalize_kind)
                .or_else(|| existing.as_ref().map(|d| d.kind.as_str()).map(normalize_kind))
                .unwrap_or("markdown");
            let req_fb = args
                .get("request_feedback")
                .and_then(Value::as_bool)
                .unwrap_or(kind == "plan");
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(60).collect::<String>());

            let mut doc = match existing {
                Some(mut d) => {
                    if let Some(t) = raw_title {
                        d.title = t.chars().take(80).collect();
                    }
                    d.kind = kind.to_owned();
                    d.request_feedback = req_fb;
                    if let Some(s) = sid.filter(|s| !s.is_empty()) {
                        d.sid = s.to_owned();
                    }
                    d.updated_ms = ts;
                    for c in &mut d.comments {
                        c.resolved = true;
                    }
                    let next_ver = d.versions.last().map(|v| v.version + 1).unwrap_or(1);
                    d.versions.push(ArtifactVersion {
                        version: next_ver,
                        label: label.unwrap_or_else(|| format!("v{next_ver}")),
                        content: content.to_owned(),
                        created_ms: ts,
                    });
                    if d.versions.len() > MAX_VERSIONS {
                        let drop_n = d.versions.len() - MAX_VERSIONS;
                        d.versions.drain(0..drop_n);
                    }
                    d
                }
                None => {
                    let title = raw_title
                        .map(|t| t.chars().take(80).collect())
                        .unwrap_or_else(|| id.replace('-', " "));
                    ArtifactDoc {
                        id: id.clone(),
                        title,
                        kind: kind.to_owned(),
                        sid: sid.unwrap_or("").to_owned(),
                        worktree: worktree.display().to_string(),
                        request_feedback: req_fb,
                        approved_version: None,
                        created_ms: ts,
                        updated_ms: ts,
                        versions: vec![ArtifactVersion {
                            version: 1,
                            label: label.unwrap_or_else(|| "Initial version".into()),
                            content: content.to_owned(),
                            created_ms: ts,
                        }],
                        kv: BTreeMap::new(),
                        comments: Vec::new(),
                    }
                }
            };
            if doc.approved_version.is_some() && doc.request_feedback {
                doc.approved_version = None;
            }
            if let Err(e) = save_doc_atomic(&items_dir, &doc) {
                return (format!("artifact error: {e}"), 1);
            }
            let summary = summarize_doc(&doc);
            emit(json!({
                "ev": "artifact.updated",
                "artifact": summary,
            }));
            (summary.to_string(), 0)
        }
        "patch" => {
            let Some(raw_id) = args.get("id").and_then(Value::as_str) else {
                return ("artifact error: `id` is required for patch".into(), 1);
            };
            let mut doc = match load_doc(&items_dir, raw_id) {
                Ok(d) => d,
                Err(e) => return (format!("artifact error: {e}"), 1),
            };
            let old_s = args.get("old_string").and_then(Value::as_str).unwrap_or("");
            let new_s = args.get("new_string").and_then(Value::as_str).unwrap_or("");
            let replace_all = args
                .get("replace_all")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let prev = doc.versions.last().map(|v| v.content.as_str()).unwrap_or("");
            let (patched, count) = match apply_string_patch(prev, old_s, new_s, replace_all) {
                Ok(r) => r,
                Err(e) => return (format!("artifact patch error: {e}"), 1),
            };
            if patched.len() > MAX_CONTENT_BYTES {
                return ("artifact patch error: patched content exceeds 512 KB".into(), 1);
            }
            let ts = now_ms();
            let next_ver = doc.versions.last().map(|v| v.version + 1).unwrap_or(1);
            let label = args
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(60).collect())
                .unwrap_or_else(|| format!("Patched ({count} edit{})", if count == 1 { "" } else { "s" }));
            if let Some(t) = args.get("title").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                doc.title = t.chars().take(80).collect();
            }
            if let Some(rf) = args.get("request_feedback").and_then(Value::as_bool) {
                doc.request_feedback = rf;
            }
            doc.updated_ms = ts;
            for c in &mut doc.comments {
                c.resolved = true;
            }
            doc.versions.push(ArtifactVersion {
                version: next_ver,
                label,
                content: patched,
                created_ms: ts,
            });
            if doc.versions.len() > MAX_VERSIONS {
                let drop_n = doc.versions.len() - MAX_VERSIONS;
                doc.versions.drain(0..drop_n);
            }
            if let Err(e) = save_doc_atomic(&items_dir, &doc) {
                return (format!("artifact error: {e}"), 1);
            }
            let mut summary = summarize_doc(&doc);
            summary["patched_occurrences"] = json!(count);
            emit(json!({
                "ev": "artifact.updated",
                "artifact": summary,
            }));
            (summary.to_string(), 0)
        }
        "read" => {
            let Some(raw_id) = args.get("id").and_then(Value::as_str) else {
                return ("artifact error: `id` is required for read".into(), 1);
            };
            let req_v = args.get("version").and_then(Value::as_u64).map(|v| v as u32);
            match load_doc(&items_dir, raw_id) {
                Ok(doc) => {
                    let mut det = detail_doc(&doc, req_v);
                    if let Some(obj) = det.as_object_mut() {
                        obj.remove("injected_html");
                    }
                    (det.to_string(), 0)
                }
                Err(e) => (format!("artifact error: {e}"), 1),
            }
        }
        "list" => {
            let only_session = args.get("all").and_then(Value::as_bool) != Some(true);
            let docs = scan_docs(&items_dir, if only_session { sid } else { None });
            let items: Vec<Value> = docs.iter().take(50).map(summarize_doc).collect();
            (json!({"artifacts": items}).to_string(), 0)
        }
        "delete" => {
            let Some(raw_id) = args.get("id").and_then(Value::as_str) else {
                return ("artifact error: `id` is required for delete".into(), 1);
            };
            let path = match item_path(&items_dir, raw_id) {
                Ok(p) => p,
                Err(e) => return (format!("artifact error: {e}"), 1),
            };
            match std::fs::remove_file(path) {
                Ok(()) => (json!({"deleted": raw_id}).to_string(), 0),
                Err(_) => (format!("artifact {raw_id:?} not found"), 1),
            }
        }
        other => (
            format!("unknown artifact action {other:?}; expected create, update, patch, read, list, or delete"),
            1,
        ),
    }
}

/// Web & `read(path="artifact:<id>")` façade over the persistent artifact store.
pub fn web_dispatch(
    action: &str,
    params: &Value,
    artifacts_dir: Option<&Path>,
) -> Result<Value, String> {
    let items_dir = default_items_dir(artifacts_dir);
    match action {
        "list" => {
            let sid = params.get("sid").and_then(Value::as_str).filter(|s| !s.is_empty());
            let items: Vec<Value> = scan_docs(&items_dir, sid)
                .iter()
                .take(100)
                .map(summarize_doc)
                .collect();
            Ok(json!({ "items": items }))
        }
        "get" => {
            let id = params
                .get("id")
                .and_then(Value::as_str)
                .ok_or("artifact id required")?;
            let ver = params.get("version").and_then(Value::as_u64).map(|v| v as u32);
            let doc = load_doc(&items_dir, id)?;
            Ok(detail_doc(&doc, ver))
        }
        "kv_get" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let key = params.get("key").and_then(Value::as_str).ok_or("key required")?;
            let doc = load_doc(&items_dir, id)?;
            Ok(json!({ "value": doc.kv.get(key).cloned().unwrap_or(Value::Null), "found": doc.kv.contains_key(key) }))
        }
        "kv_all" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let doc = load_doc(&items_dir, id)?;
            Ok(json!({ "kv": doc.kv }))
        }
        "kv_set" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let key = params
                .get("key")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|k| !k.is_empty() && k.len() <= 128)
                .ok_or("valid key (1..128 chars) required")?;
            let val = params.get("value").cloned().unwrap_or(Value::Null);
            let mut doc = load_doc(&items_dir, id)?;
            if !doc.kv.contains_key(key) && doc.kv.len() >= MAX_KV_KEYS {
                return Err(format!("artifact kv limit reached ({MAX_KV_KEYS} keys)"));
            }
            doc.kv.insert(key.to_owned(), val);
            let kv_bytes = serde_json::to_vec(&doc.kv).map(|b| b.len()).unwrap_or(0);
            if kv_bytes > MAX_KV_BYTES {
                return Err("artifact kv storage limit exceeded (128 KB)".into());
            }
            save_doc_atomic(&items_dir, &doc)?;
            Ok(json!({ "ok": true }))
        }
        "kv_del" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let key = params.get("key").and_then(Value::as_str).ok_or("key required")?;
            let mut doc = load_doc(&items_dir, id)?;
            doc.kv.remove(key);
            save_doc_atomic(&items_dir, &doc)?;
            Ok(json!({ "ok": true }))
        }
        "comment" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let text = params
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty() && t.len() <= 4_000)
                .ok_or("comment text (1..4000 chars) required")?;
            let target = params
                .get("target")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .chars()
                .take(160)
                .collect::<String>();
            let mut doc = load_doc(&items_dir, id)?;
            let ver = params
                .get("version")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .or_else(|| doc.versions.last().map(|v| v.version))
                .unwrap_or(1);
            let ts = now_ms();
            doc.comments.push(ArtifactComment {
                id: format!("c-{ts}"),
                version: ver,
                target: target.clone(),
                text: text.to_owned(),
                resolved: false,
                created_ms: ts,
            });
            if doc.comments.len() > MAX_COMMENTS {
                let drop_n = doc.comments.len() - MAX_COMMENTS;
                doc.comments.drain(0..drop_n);
            }
            doc.updated_ms = ts;
            save_doc_atomic(&items_dir, &doc)?;
            let loc = if target.is_empty() {
                format!("artifact:{} (v{ver})", doc.id)
            } else {
                format!("artifact:{} (v{ver} - {target})", doc.id)
            };
            let prompt = format!(
                "Update artifact `{}` (use `artifact` tool with `action: \"patch\"`, `id: \"{}\"`):\n- `{loc}`: {text}",
                doc.title, doc.id
            );
            Ok(json!({
                "ok": true,
                "sid": doc.sid,
                "worktree": doc.worktree,
                "prompt": prompt,
                "artifact": summarize_doc(&doc),
            }))
        }
        "approve" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let mut doc = load_doc(&items_dir, id)?;
            let ver = params
                .get("version")
                .and_then(Value::as_u64)
                .map(|v| v as u32)
                .or_else(|| doc.versions.last().map(|v| v.version))
                .unwrap_or(1);
            doc.approved_version = Some(ver);
            doc.updated_ms = now_ms();
            save_doc_atomic(&items_dir, &doc)?;
            let prompt = format!(
                "Approved plan `{}` (`artifact:{}` v{ver}). Proceed to execute the plan step by step.",
                doc.title, doc.id
            );
            Ok(json!({
                "ok": true,
                "sid": doc.sid,
                "worktree": doc.worktree,
                "approved_version": ver,
                "prompt": prompt,
                "artifact": summarize_doc(&doc),
            }))
        }
        "save" | "create" | "update" => {
            let sid = params.get("sid").and_then(Value::as_str);
            let wt = params
                .get("worktree")
                .and_then(Value::as_str)
                .map(Path::new)
                .unwrap_or_else(|| Path::new("."));
            let mut req = params.clone();
            req["action"] = json!("create");
            let (out, code) = invoke_tool(&req, artifacts_dir, sid, wt, &mut |_| {});
            if code != 0 {
                return Err(out);
            }
            serde_json::from_str::<Value>(&out).map_err(|e| e.to_string())
        }
        "delete" => {
            let id = params.get("id").and_then(Value::as_str).ok_or("id required")?;
            let path = item_path(&items_dir, id)?;
            std::fs::remove_file(path).map_err(|_| format!("artifact {id:?} not found"))?;
            Ok(json!({ "ok": true, "id": id }))
        }
        other => Err(format!("unknown artifact web action {other:?}")),
    }
}

/// Render a standalone, full-viewport HTML host page for `GET /artifacts/<id>`.
/// Generated HTML runs inside an opaque `null`-origin `<iframe sandbox="allow-scripts">`
/// and communicates with the parent host strictly via structured `postMessage` (`window.twig`).
pub fn render_standalone_html(
    id: &str,
    req_ver: Option<u32>,
    csrf_token: &str,
    artifacts_dir: Option<&Path>,
) -> Result<String, String> {
    let items_dir = default_items_dir(artifacts_dir);
    let doc = load_doc(&items_dir, id)?;
    let det = detail_doc(&doc, req_ver);
    let ver = det["version"].as_u64().unwrap_or(1) as u32;
    let title_esc = escape_html(&doc.title);
    let kind_esc = escape_html(&doc.kind);
    let csrf_esc = escape_html(csrf_token);
    let state_json = safe_json_for_script(&det);

    let ver_opts: String = doc
        .versions
        .iter()
        .map(|v| {
            let sel = if v.version == ver { " selected" } else { "" };
            format!(
                "<option value=\"{}\"{sel}>v{} - {}</option>",
                v.version,
                v.version,
                escape_html(&v.label)
            )
        })
        .collect();

    Ok(format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="twig-csrf" content="{csrf_esc}">
<title>{title_esc} - twig artifact</title>
<style>
:root{{--bg:#131312;--bar:#1b1a18;--card:#21201d;--bd:#2e2d29;--fg:#ece9e2;--mut:#949087;--acc:#d97757;--ok:#34d399}}
@media(prefers-color-scheme:light){{:root{{--bg:#faf9f5;--bar:#f2f0e8;--card:#ffffff;--bd:#e2dfd5;--fg:#1c1b19;--mut:#6e6a61;--acc:#c96442;--ok:#15803d}}}}
*{{box-sizing:border-box}}body{{margin:0;height:100dvh;display:flex;flex-direction:column;background:var(--bg);color:var(--fg);font:13.5px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif}}
header{{height:44px;padding:0 14px;background:var(--bar);border-bottom:1px solid var(--bd);display:flex;align-items:center;justify-content:space-between;gap:10px;flex-shrink:0}}
.l,.r{{display:flex;align-items:center;gap:8px;min-width:0}}
.ttl{{font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}}
.pill,button,select,a.btn{{height:26px;padding:0 10px;border-radius:7px;border:1px solid var(--bd);background:var(--card);color:var(--fg);font-size:12px;cursor:pointer;text-decoration:none;display:inline-flex;align-items:center;gap:5px}}
button.pri{{background:var(--acc);border-color:var(--acc);color:#fff;font-weight:600}}
button.ok{{color:var(--ok);border-color:var(--ok)}}
#cmt-bar{{display:none;padding:8px 14px;background:var(--bar);border-bottom:1px solid var(--bd);gap:8px;align-items:center}}
#cmt-bar.open{{display:flex}}
#cmt-in{{flex:1;height:28px;padding:0 10px;border-radius:7px;border:1px solid var(--bd);background:var(--card);color:var(--fg);font-size:12.5px}}
main{{flex:1;min-height:0;overflow:auto;display:flex;flex-direction:column}}
iframe{{width:100%;height:100%;border:0;background:#fff}}
.doc{{max-width:820px;width:100%;margin:24px auto;padding:24px 28px;background:var(--card);border:1px solid var(--bd);border-radius:14px;white-space:pre-wrap;font-size:14px;line-height:1.65}}
.doc h1,.doc h2,.doc h3{{margin:16px 0 6px;line-height:1.3}}
.doc code{{padding:1px 5px;border-radius:5px;background:var(--bar);font-family:ui-monospace,monospace;font-size:12.5px}}
.doc pre{{padding:12px;border-radius:9px;background:var(--bar);overflow-x:auto}}
</style>
</head>
<body>
<header>
  <div class="l">
    <span style="color:var(--acc)">◈</span>
    <span class="ttl">{title_esc}</span>
    <span class="pill" style="color:var(--mut)">{kind_esc}</span>
    <select onchange="location.search='?v='+this.value">{ver_opts}</select>
  </div>
  <div class="r">
    <span id="plan-slot"></span>
    <button onclick="toggleCmt()">💬 Comment</button>
    <button onclick="dl()">⬇ Download</button>
    <a class="btn" href="/">Twig ↗</a>
  </div>
</header>
<div id="cmt-bar">
  <input id="cmt-in" placeholder="Describe revision or feedback for the agent…">
  <button class="pri" onclick="sendCmt()">Send to Session</button>
</div>
<main id="stage"></main>
<script>
const ART={state_json};
const CSRF=document.querySelector('meta[name="twig-csrf"]').content;
const api=(p,b)=>fetch(p,{{method:'POST',headers:{{'Content-Type':'application/json','X-Twig-Csrf':CSRF}},credentials:'same-origin',body:JSON.stringify(b)}}).then(r=>r.json());
function toggleCmt(prefill){{const b=document.getElementById('cmt-bar'),i=document.getElementById('cmt-in');b.classList.toggle('open');if(prefill)i.value=prefill;if(b.classList.contains('open'))i.focus();}}
async function sendCmt(target){{
  const i=document.getElementById('cmt-in'),txt=i.value.trim();if(!txt)return;
  const r=await api('/api/artifacts',{{action:'comment',id:ART.id,version:ART.version,target:target||'',text:txt,dispatch:true}});
  i.value='';document.getElementById('cmt-bar').classList.remove('open');
  alert(r.dispatched?'Sent revision request to active session!':'Saved comment on artifact.');
}}
async function approvePlan(){{
  const r=await api('/api/artifacts',{{action:'approve',id:ART.id,version:ART.version,dispatch:true}});
  if(!r.error){{ART.approved_version=ART.version;renderPlanBtn();}}
}}
function renderPlanBtn(){{
  const s=document.getElementById('plan-slot');
  if(!ART.request_feedback&&ART.kind!=='plan')return;
  if(ART.approved_version===ART.version)s.innerHTML='<button class="ok" disabled>✓ Approved v'+ART.version+'</button>';
  else s.innerHTML='<button class="pri" onclick="approvePlan()">✓ Approve &amp; Proceed</button>';
}}
function dl(){{
  const ext={{html:'html',svg:'svg',mermaid:'mmd'}}[ART.kind]||'md';
  const a=document.createElement('a');
  a.href=URL.createObjectURL(new Blob([ART.content||''],{{type:'text/plain;charset=utf-8'}}));
  a.download=ART.id+'-v'+ART.version+'.'+ext;a.click();
}}
renderPlanBtn();
const stg=document.getElementById('stage');
if(ART.kind==='html'){{
  const fr=document.createElement('iframe');
  fr.setAttribute('sandbox','allow-scripts');
  fr.srcdoc=ART.injected_html||ART.content||'';
  stg.appendChild(fr);
  window.addEventListener('message',async e=>{{
    if(e.source!==fr.contentWindow||!e.data||!e.data.__twig_art||e.data.id!==ART.id)return;
    const{{reqId,op,key,value,text,target}}=e.data;
    const reply=(val,err)=>fr.contentWindow?.postMessage({{__twig_art_res:true,reqId,value:val,error:err}},'*');
    try{{
      if(op==='db_get'){{const r=await api('/api/artifacts',{{action:'kv_get',id:ART.id,key}});reply(r.found?r.value:undefined,r.error);}}
      else if(op==='db_set'){{const r=await api('/api/artifacts',{{action:'kv_set',id:ART.id,key,value}});reply(true,r.error);}}
      else if(op==='db_del'){{const r=await api('/api/artifacts',{{action:'kv_del',id:ART.id,key}});reply(true,r.error);}}
      else if(op==='db_all'){{const r=await api('/api/artifacts',{{action:'kv_all',id:ART.id}});reply(r.kv||{{}},r.error);}}
      else if(op==='comment'){{toggleCmt((target?'['+target+'] ':'')+(text||''));reply(true);}}
    }}catch(err){{reply(undefined,String(err));}}
  }});
}}else if(ART.kind==='svg'){{
  const img=document.createElement('img');
  img.src='data:image/svg+xml;utf8,'+encodeURIComponent(ART.content||'');
  img.style.cssText='max-width:92%;max-height:88dvh;margin:auto;display:block';
  stg.appendChild(img);
}}else{{
  const d=document.createElement('div');d.className='doc';d.textContent=ART.content||'';stg.appendChild(d);
}}
</script>
</body>
</html>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_lifecycle_create_patch_kv_comment_approve_and_bridge_work() {
        let dir = std::env::temp_dir().join(format!("twig-art-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut events = Vec::new();
        let (out1, code1) = invoke_tool(
            &json!({
                "action": "create",
                "title": "Auth Refactor Plan",
                "kind": "plan",
                "content": "# Step 1\nAudit tokens\n# Step 2\nRotate keys\n"
            }),
            Some(&dir),
            Some("s-demo"),
            &dir,
            &mut |ev| events.push(ev),
        );
        assert_eq!(code1, 0);
        let v1: Value = serde_json::from_str(&out1).unwrap();
        assert_eq!(v1["id"], "auth-refactor-plan");
        assert_eq!(v1["version"], 1);
        assert_eq!(v1["request_feedback"], true);
        assert_eq!(events.len(), 1);

        // Surgical patch creates v2 without rewriting the whole document.
        let (out2, code2) = invoke_tool(
            &json!({
                "action": "patch",
                "id": "auth-refactor-plan",
                "old_string": "Rotate keys",
                "new_string": "Rotate Ed25519 keys with 24h grace window",
                "label": "Clarify key rotation"
            }),
            Some(&dir),
            Some("s-demo"),
            &dir,
            &mut |_| {},
        );
        assert_eq!(code2, 0);
        let v2: Value = serde_json::from_str(&out2).unwrap();
        assert_eq!(v2["version"], 2);
        assert_eq!(v2["patched_occurrences"], 1);

        // KV bridge & Plan approval & Comment round-trip.
        web_dispatch(
            "kv_set",
            &json!({"id": "auth-refactor-plan", "key": "checked", "value": [1, 2]}),
            Some(&dir),
        )
        .unwrap();
        let kv = web_dispatch(
            "kv_get",
            &json!({"id": "auth-refactor-plan", "key": "checked"}),
            Some(&dir),
        )
        .unwrap();
        assert_eq!(kv["value"], json!([1, 2]));

        let cmt = web_dispatch(
            "comment",
            &json!({"id": "auth-refactor-plan", "target": "Step 2", "text": "Also log key id"}),
            Some(&dir),
        )
        .unwrap();
        assert!(cmt["prompt"].as_str().unwrap().contains("Also log key id"));

        let app = web_dispatch(
            "approve",
            &json!({"id": "auth-refactor-plan", "version": 2}),
            Some(&dir),
        )
        .unwrap();
        assert_eq!(app["approved_version"], 2);

        // HTML bridge injection & path traversal rejection.
        let (_, hc) = invoke_tool(
            &json!({"action": "create", "id": "mini-app", "kind": "html", "content": "<html><head></head><body><h1>Hi</h1></body></html>"}),
            Some(&dir),
            Some("s-demo"),
            &dir,
            &mut |_| {},
        );
        assert_eq!(hc, 0);
        let page = render_standalone_html("mini-app", None, "csrf-xyz", Some(&dir)).unwrap();
        assert!(page.contains("setAttribute('sandbox','allow-scripts')"));
        assert!(page.contains("window.twig="));
        assert!(render_standalone_html("../etc/passwd", None, "csrf", Some(&dir)).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
