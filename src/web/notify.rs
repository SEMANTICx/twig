//! Mobile lock-screen push bridge (`ntfy.sh` / `Bark` / `Slack` / `Discord` / generic JSON),
//! installable standalone PWA manifest (`/manifest.webmanifest`), and live LLM gateway probe.
//!
//! Keeps code/prompt contents strictly off third-party push relays by default (`include_body: false`)
//! while persisting hot-reloadable configuration in `~/.config/twig/webhook.json` (`0600`).

#[cfg(unix)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;
use crate::llm::Provider;
use crate::runtime::mcp::McpRegistry;

use super::WebState;

pub(super) const PWA_MANIFEST_JSON: &str = r##"{
  "name": "Twig Cockpit",
  "short_name": "twig",
  "description": "Local-first coding agent cockpit, terminal, and review studio",
  "start_url": "/",
  "scope": "/",
  "display": "standalone",
  "background_color": "#0d0f13",
  "theme_color": "#111318",
  "icons": [
    {
      "src": "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 192 192' fill='none'%3E%3Crect width='192' height='192' rx='42' fill='%23111318'/%3E%3Crect x='20' y='20' width='152' height='152' rx='32' fill='%2318181b' stroke='%23ece9e2' stroke-width='10'/%3E%3Cpath d='M66 126L126 66M126 66H80M126 66v46' stroke='%23ece9e2' stroke-width='14' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E",
      "sizes": "192x192 512x512",
      "type": "image/svg+xml",
      "purpose": "any maskable"
    }
  ]
}"##;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct WebhookConfig {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default)]
    pub include_body: bool,
}

fn default_provider() -> String {
    "auto".into()
}

impl Default for WebhookConfig {
    fn default() -> Self {
        Self {
            url: None,
            provider: default_provider(),
            include_body: false,
        }
    }
}

pub(super) struct WebhookStore {
    inner: Mutex<WebhookConfig>,
}

impl Default for WebhookStore {
    fn default() -> Self {
        Self::new(load_persisted_webhook())
    }
}

fn webhook_config_path() -> PathBuf {
    paths::config_dir().join("webhook.json")
}

fn load_persisted_webhook() -> WebhookConfig {
    let Ok(raw) = std::fs::read_to_string(webhook_config_path()) else {
        return WebhookConfig::default();
    };
    serde_json::from_str::<WebhookConfig>(&raw).unwrap_or_default()
}

fn save_persisted_webhook(cfg: &WebhookConfig) -> Result<(), String> {
    let path = webhook_config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = format!(
        "{}\n",
        serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?
    );
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| f.write_all(body.as_bytes()).and_then(|()| f.flush()))
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(&tmp, body.as_bytes()).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

pub(super) fn validate_http_endpoint(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let Some((scheme, after)) = trimmed.split_once("://") else {
        return Err("URL must start with https:// or http://".into());
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return Err("only http:// and https:// URLs are permitted".into());
    }
    let host_port = after.split('/').next().unwrap_or("").trim();
    if host_port.is_empty() {
        return Err("URL host is empty".into());
    }
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    }
    .to_ascii_lowercase();
    if matches!(
        host.as_str(),
        "169.254.169.254" | "100.100.100.200" | "metadata.google.internal" | "metadata"
    ) || host.starts_with("169.254.")
        || host.starts_with("fe80:")
    {
        return Err("cloud metadata / link-local endpoints are refused".into());
    }
    Ok(Some(trimmed.to_owned()))
}

pub(super) fn detect_push_provider<'a>(configured: &'a str, url: &str) -> &'a str {
    match configured {
        "ntfy" | "bark" | "slack" | "generic" => configured,
        _ => {
            let low = url.to_ascii_lowercase();
            if low.contains("ntfy.sh/") || low.contains("/ntfy/") {
                "ntfy"
            } else if low.contains("api.day.app") || low.contains("/bark/") {
                "bark"
            } else if low.contains("hooks.slack.com/") || low.contains("discord.com/api/webhooks/") {
                "slack"
            } else {
                "generic"
            }
        }
    }
}

pub(super) fn build_webhook_payload(
    state_kind: &str,
    sid: &str,
    repo_label: &str,
    ev: &Value,
    include_body: bool,
) -> Value {
    let short_sid: String = sid.chars().take(10).collect();
    let title = match state_kind {
        "blocked" => format!("Twig approval needed in {repo_label}"),
        "error" => format!("Twig turn error in {repo_label}"),
        "test" => format!("Twig push connected ({repo_label})"),
        _ => format!("Twig finished in {repo_label}"),
    };
    let mut msg = format!("{title} ({short_sid})");
    let mut payload = json!({
        "app": "twig",
        "state": state_kind,
        "repo": repo_label,
        "sid": short_sid,
        "title": title,
        "message": msg,
        "ts_ms": now_ms(),
    });
    if include_body {
        if let Some(name) = ev
            .get("name")
            .or_else(|| ev.get("tool"))
            .and_then(Value::as_str)
        {
            payload["tool"] = json!(name);
            msg.push_str(&format!(" - tool: {name}"));
        }
        if let Some(err) = ev.get("error").and_then(Value::as_str) {
            let clipped: String = err.chars().take(240).collect();
            payload["detail"] = json!(clipped);
            msg.push_str(&format!(" - {clipped}"));
        }
        payload["message"] = json!(msg);
    }
    payload
}

/// Build `(content_type, headers, body_string, resolved_provider)` for native mobile push bridges.
pub(super) fn format_push_request(
    cfg: &WebhookConfig,
    state_kind: &str,
    payload: &Value,
) -> (&'static str, Vec<(&'static str, String)>, String, &'static str) {
    let url = cfg.url.as_deref().unwrap_or("");
    let provider = detect_push_provider(&cfg.provider, url);
    let title = payload["title"].as_str().unwrap_or("Twig notification");
    let message = payload["message"].as_str().unwrap_or(title);
    let urgent = matches!(state_kind, "blocked" | "error");

    match provider {
        "ntfy" => {
            let prio = if urgent { "high" } else { "default" };
            let tag = match state_kind {
                "blocked" => "warning",
                "error" => "x",
                _ => "white_check_mark",
            };
            (
                "text/plain; charset=utf-8",
                vec![
                    ("Title", title.to_owned()),
                    ("Priority", prio.to_owned()),
                    ("Tags", tag.to_owned()),
                ],
                message.to_owned(),
                "ntfy",
            )
        }
        "bark" => {
            let bark_body = json!({
                "title": title,
                "body": message,
                "group": "twig",
                "level": if urgent { "timeSensitive" } else { "active" },
            });
            (
                "application/json",
                Vec::new(),
                bark_body.to_string(),
                "bark",
            )
        }
        "slack" => {
            let slk = json!({
                "text": format!("*{title}*\n{message}"),
                "content": format!("**{title}**\n{message}"),
            });
            ("application/json", Vec::new(), slk.to_string(), "slack")
        }
        _ => (
            "application/json",
            vec![
                ("Title", title.to_owned()),
                (
                    "Priority",
                    (if urgent { "high" } else { "default" }).to_owned(),
                ),
            ],
            payload.to_string(),
            "generic",
        ),
    }
}

fn deliver_push_sync(cfg: &WebhookConfig, state_kind: &str, payload: &Value) -> Result<(u16, &'static str), String> {
    let Some(ref url) = cfg.url else {
        return Err("no push webhook URL configured".into());
    };
    let (ctype, headers, body, prov) = format_push_request(cfg, state_kind, payload);
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .redirects(2)
        .build();
    let mut req = agent.post(url).set("Content-Type", ctype);
    for (k, v) in headers {
        req = req.set(k, &v);
    }
    match req.send_string(&body) {
        Ok(resp) => Ok((resp.status(), prov)),
        Err(ureq::Error::Status(code, _)) => Err(format!("push endpoint returned HTTP {code}")),
        Err(e) => Err(format!("push delivery failed: {e}")),
    }
}

impl WebhookStore {
    pub(super) fn new(cfg: WebhookConfig) -> Self {
        Self {
            inner: Mutex::new(cfg),
        }
    }

    pub(super) fn override_from_cli(&self, url: Option<String>, include_body: bool) {
        let Ok(mut g) = self.inner.lock() else { return };
        if let Some(u) = url {
            g.url = Some(u);
        }
        if include_body {
            g.include_body = true;
        }
    }

    pub(super) fn snapshot(&self) -> WebhookConfig {
        self.inner.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub(super) fn to_json(&self) -> Value {
        let snap = self.snapshot();
        let resolved = snap
            .url
            .as_deref()
            .map(|u| detect_push_provider(&snap.provider, u))
            .unwrap_or(snap.provider.as_str());
        json!({
            "url": snap.url.clone().unwrap_or_default(),
            "provider": snap.provider,
            "resolved_provider": resolved,
            "include_body": snap.include_body,
        })
    }

    pub(super) fn update(&self, next: WebhookConfig) -> Result<(), String> {
        save_persisted_webhook(&next)?;
        if let Ok(mut g) = self.inner.lock() {
            *g = next;
        }
        Ok(())
    }

    pub(super) fn spawn_notify(&self, state_kind: &str, sid: &str, repo_label: &str, ev: &Value) {
        let cfg = self.snapshot();
        if cfg.url.as_deref().unwrap_or("").trim().is_empty() {
            return;
        }
        let payload = build_webhook_payload(state_kind, sid, repo_label, ev, cfg.include_body);
        let kind_owned = state_kind.to_owned();
        std::thread::spawn(move || {
            let _ = deliver_push_sync(&cfg, &kind_owned, &payload);
        });
    }
}

fn probe_gateway_endpoint(custom_base: Option<&str>) -> Result<Value, String> {
    let provider = Provider::new();
    let raw_base = custom_base
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| provider.base().to_owned());
    let checked = validate_http_endpoint(&raw_base)?
        .ok_or("gateway base URL is empty")?;
    let models_url = format!("{}/models", checked.trim_end_matches('/'));
    let t0 = Instant::now();
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .redirects(2)
        .build();
    let mut req = agent.get(&models_url);
    if let Ok(key) = std::env::var("TWIG_API_KEY").or_else(|_| std::env::var("OPENAI_API_KEY")) {
        if !key.trim().is_empty() {
            req = req.set("Authorization", &format!("Bearer {}", key.trim()));
        }
    }
    match req.call() {
        Ok(resp) => {
            let status = resp.status();
            let latency_ms = t0.elapsed().as_millis() as u64;
            let body: Value = resp
                .into_string()
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}));
            let arr = body
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let sample: Vec<String> = arr
                .iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str))
                .take(6)
                .map(str::to_owned)
                .collect();
            Ok(json!({
                "ok": true,
                "base": checked,
                "status": status,
                "latency_ms": latency_ms,
                "model_count": arr.len(),
                "sample_models": sample,
            }))
        }
        Err(ureq::Error::Status(code, _)) => Ok(json!({
            "ok": false,
            "base": checked,
            "status": code,
            "latency_ms": t0.elapsed().as_millis() as u64,
            "error": format!("HTTP {code} from {models_url}"),
        })),
        Err(e) => Ok(json!({
            "ok": false,
            "base": checked,
            "latency_ms": t0.elapsed().as_millis() as u64,
            "error": format!("{e}"),
        })),
    }
}

pub(super) fn apply_notify_or_gateway_settings(
    section: &str,
    req: &Value,
    state: &WebState,
    wt: &Path,
) -> Result<Value, String> {
    match section {
        "webhook" => {
            let raw_url = req.get("url").and_then(Value::as_str).unwrap_or("");
            let url = validate_http_endpoint(raw_url)?;
            let provider = match req.get("provider").and_then(Value::as_str).unwrap_or("auto") {
                p @ ("auto" | "ntfy" | "bark" | "slack" | "generic") => p.to_owned(),
                _ => "auto".into(),
            };
            let include_body = req.get("include_body").and_then(Value::as_bool).unwrap_or(false);
            let next = WebhookConfig {
                url,
                provider,
                include_body,
            };
            if req.get("action").and_then(Value::as_str) == Some("test") {
                let repo_lbl = wt
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "twig".into());
                let payload = build_webhook_payload(
                    "test",
                    "test-push",
                    &repo_lbl,
                    &json!({"name": "verify"}),
                    next.include_body,
                );
                let (code, prov) = deliver_push_sync(&next, "test", &payload)?;
                return Ok(json!({"ok": true, "status": code, "provider": prov}));
            }
            state.control.webhook.update(next)?;
            Ok(json!({"ok": true, "webhook": state.control.webhook.to_json()}))
        }
        "gateway_probe" => probe_gateway_endpoint(req.get("base").and_then(Value::as_str)),
        "bundle_browser_gui" => {
            let path = wt.join(".twig/mcp.json");
            let mut root: Value = std::fs::read_to_string(&path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({"mcpServers": {}}));
            if !root.get("mcpServers").is_some_and(Value::is_object) {
                root["mcpServers"] = json!({});
            }
            if let Some(servers) = root["mcpServers"].as_object_mut() {
                servers
                    .entry("playwright".to_owned())
                    .or_insert_with(|| json!({"command": "npx", "args": ["-y", "@playwright/mcp@latest"]}));
                servers
                    .entry("chrome-devtools".to_owned())
                    .or_insert_with(|| json!({"command": "npx", "args": ["-y", "chrome-devtools-mcp@latest"]}));
            }
            if let Some(p) = path.parent() {
                std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
            }
            std::fs::write(
                &path,
                format!(
                    "{}\n",
                    serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?
                ),
            )
            .map_err(|e| e.to_string())?;
            let _ = McpRegistry::discover(wt);
            Ok(json!({"ok": true, "summary": "Configured Playwright + Chrome DevTools browser verification bridges in .twig/mcp.json"}))
        }
        other => Err(format!("unknown settings section `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ntfy_bark_slack_and_ssrf_guard_behave_cleanly() {
        assert!(validate_http_endpoint("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_http_endpoint("file:///etc/passwd").is_err());
        assert_eq!(
            validate_http_endpoint("https://ntfy.sh/twig-alerts").unwrap(),
            Some("https://ntfy.sh/twig-alerts".into())
        );

        let ev = json!({"ev": "approval.requested", "tool": "bash", "error": "secret"});
        let payload = build_webhook_payload("blocked", "abcdef123456", "twig", &ev, false);
        assert!(payload.get("tool").is_none());

        let ntfy_cfg = WebhookConfig {
            url: Some("https://ntfy.sh/my-topic".into()),
            provider: "auto".into(),
            include_body: false,
        };
        let (ct, hdrs, body, prov) = format_push_request(&ntfy_cfg, "blocked", &payload);
        assert_eq!(prov, "ntfy");
        assert!(ct.starts_with("text/plain"));
        assert!(!body.starts_with('{'), "ntfy body must be human-readable plain text: {body}");
        assert!(hdrs.iter().any(|(k, v)| *k == "Priority" && v == "high"));

        let bark_cfg = WebhookConfig {
            url: Some("https://api.day.app/KEY123".into()),
            provider: "auto".into(),
            include_body: false,
        };
        let (b_ct, _, b_body, b_prov) = format_push_request(&bark_cfg, "blocked", &payload);
        assert_eq!(b_prov, "bark");
        assert_eq!(b_ct, "application/json");
        let parsed: Value = serde_json::from_str(&b_body).unwrap();
        assert_eq!(parsed["group"], "twig");
        assert_eq!(parsed["level"], "timeSensitive");
    }
}
