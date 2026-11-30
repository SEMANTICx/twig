//! Bounded web I/O (`web_fetch`, `web_search`) with SSRF protection and `ask_user` normalization.
//!
//! Keeps only two public entrypoints (`execute_web_tool`, `normalize_ask_user_args`) while hiding
//! URL parsing, private/loopback/metadata IP filtering, manual redirect re-validation, bounded
//! body reading, HTML-to-Markdown cleaning, and zero-key search extraction.

use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::time::Duration;

use serde_json::{json, Value};

const MAX_FETCH_BYTES: u64 = 1_048_576;
const DEFAULT_MAX_CHARS: usize = 24_000;
const HARD_MAX_CHARS: usize = 80_000;
const MAX_REDIRECTS: usize = 4;
const USER_AGENT: &str = "twig-harness/0.4 (+https://github.com/SEMANTICx/twig)";

/// Execute `web_fetch` or `web_search`, returning `(formatted_output, exit_code)`.
pub fn execute_web_tool(name: &str, args: &Value, allow_network: bool) -> (String, i32) {
    if !allow_network {
        return (
            format!("refused: {name} is disabled because network access is off in harness config"),
            1,
        );
    }
    match name {
        "web_fetch" => fetch_url(args),
        "web_search" => search_web_lite(args),
        other => (format!("unknown web tool {other:?}"), 1),
    }
}

/// Normalize `ask_user` arguments into `{ "questions": [ { "question", "options", "multi_select" } ] }`.
/// Accepts either `{ "questions": [...] }` (1..=4 items) or shorthand `{ "question", "options", "multi_select" }`.
pub fn normalize_ask_user_args(args: &Value) -> Result<Value, String> {
    let raw_items: Vec<Value> = if let Some(arr) = args.get("questions").and_then(Value::as_array) {
        arr.clone()
    } else if args.get("question").is_some() {
        vec![args.clone()]
    } else {
        return Err("invalid ask_user: provide `questions` array or `question` + `options`".into());
    };
    if raw_items.is_empty() || raw_items.len() > 4 {
        return Err("invalid ask_user: expected 1..=4 questions".into());
    }
    let mut normalized = Vec::with_capacity(raw_items.len());
    for item in raw_items {
        let q = item
            .get("question")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 1_000)
            .ok_or("invalid ask_user: each item needs a non-empty `question` (<=1000 chars)")?;
        let opts: Vec<String> = item
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(6)
            .map(|s| s.chars().take(160).collect())
            .collect();
        if opts.len() < 2 {
            return Err("invalid ask_user: each question needs 2..=6 non-empty `options`".into());
        }
        let multi = item
            .get("multi_select")
            .or_else(|| item.get("is_multi_select"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        normalized.push(json!({
            "question": q,
            "options": opts,
            "multi_select": multi
        }));
    }
    Ok(json!({ "questions": normalized }))
}

fn fetch_url(args: &Value) -> (String, i32) {
    let Some(raw_url) = args
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return ("invalid web_fetch: `url` is required".into(), 1);
    };
    let max_chars = args
        .get("max_chars")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(500, HARD_MAX_CHARS))
        .unwrap_or(DEFAULT_MAX_CHARS);

    let allow_local = std::env::var("TWIG_ALLOW_LOCAL_FETCH").ok().as_deref() == Some("1");
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .build();

    let mut current = raw_url.to_owned();
    for hop in 0..=MAX_REDIRECTS {
        let (_, host, port) = match parse_http_url(&current) {
            Ok(parts) => parts,
            Err(e) => return (format!("web_fetch blocked: {e}"), 1),
        };
        if !allow_local {
            if let Err(e) = validate_public_endpoint(&host, port) {
                return (format!("web_fetch blocked: {e}"), 1);
            }
        }
        let resp = agent
            .get(&current)
            .set("User-Agent", USER_AGENT)
            .set("Accept", "text/markdown, text/html;q=0.9, application/json;q=0.8, text/plain;q=0.7")
            .call();
        match resp {
            Ok(r) => {
                let status = r.status();
                if matches!(status, 301 | 302 | 303 | 307 | 308) {
                    if hop == MAX_REDIRECTS {
                        return ("web_fetch error: too many redirects".into(), 1);
                    }
                    let Some(loc) = r.header("Location") else {
                        return (format!("web_fetch HTTP {status} missing Location header"), 1);
                    };
                    let Some(next) = resolve_redirect(&current, loc) else {
                        return (format!("web_fetch invalid redirect Location {loc:?}"), 1);
                    };
                    current = next;
                    continue;
                }
                let ctype = r.content_type().to_ascii_lowercase();
                let mut buf = Vec::new();
                if let Err(e) = r.into_reader().take(MAX_FETCH_BYTES).read_to_end(&mut buf) {
                    return (format!("web_fetch read error: {e}"), 1);
                }
                let raw_text = String::from_utf8_lossy(&buf);
                let body = if ctype.contains("html") || looks_like_html(&raw_text) {
                    html_to_markdown(&raw_text)
                } else {
                    raw_text.into_owned()
                };
                let mut rendered: String = body.chars().take(max_chars).collect();
                if body.chars().count() > max_chars {
                    rendered.push_str(&format!("\n\n[truncated at {max_chars} chars]"));
                }
                return (
                    format!("[URL: {current} | status {status} | {ctype}]\n\n{}", rendered.trim()),
                    0,
                );
            }
            Err(ureq::Error::Status(code, r)) => {
                if matches!(code, 301 | 302 | 303 | 307 | 308) {
                    if hop == MAX_REDIRECTS {
                        return ("web_fetch error: too many redirects".into(), 1);
                    }
                    if let Some(loc) = r.header("Location") {
                        if let Some(next) = resolve_redirect(&current, loc) {
                            current = next;
                            continue;
                        }
                    }
                }
                let mut buf = Vec::new();
                let _ = r.into_reader().take(4096).read_to_end(&mut buf);
                let snippet = String::from_utf8_lossy(&buf);
                return (
                    format!(
                        "web_fetch HTTP {code} from {current}: {}",
                        snippet.trim().chars().take(400).collect::<String>()
                    ),
                    1,
                );
            }
            Err(e) => return (format!("web_fetch network error for {current}: {e}"), 1),
        }
    }
    ("web_fetch error: redirect limit exceeded".into(), 1)
}

fn search_web_lite(args: &Value) -> (String, i32) {
    let Some(query) = args
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return ("invalid web_search: `query` is required".into(), 1);
    };
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| (n as usize).clamp(1, 15))
        .unwrap_or(8);

    let base = std::env::var("TWIG_SEARCH_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://html.duckduckgo.com/html/".to_owned());
    let sep = if base.contains('?') { '&' } else { '?' };
    let target_url = format!("{base}{sep}q={}", percent_encode(query));
    let allow_local = std::env::var("TWIG_ALLOW_LOCAL_FETCH").ok().as_deref() == Some("1");
    if !allow_local {
        let (_, host, port) = match parse_http_url(&target_url) {
            Ok(v) => v,
            Err(e) => return (format!("web_search invalid endpoint: {e}"), 1),
        };
        if let Err(e) = validate_public_endpoint(&host, port) {
            return (format!("web_search blocked: {e}"), 1);
        }
    }

    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(15))
        .build();
    let resp = agent
        .get(&target_url)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/json, text/html;q=0.9")
        .call();
    let r = match resp {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => {
            return (format!("web_search HTTP {code} for {query:?}"), 1)
        }
        Err(e) => return (format!("web_search error: {e}"), 1),
    };
    let ctype = r.content_type().to_ascii_lowercase();
    let mut buf = Vec::new();
    if let Err(e) = r.into_reader().take(MAX_FETCH_BYTES).read_to_end(&mut buf) {
        return (format!("web_search read error: {e}"), 1);
    }
    let text = String::from_utf8_lossy(&buf);
    if ctype.contains("json") {
        if let Ok(val) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = val
                .get("results")
                .or_else(|| val.get("web").and_then(|w| w.get("results")))
                .and_then(Value::as_array)
            {
                let mut out = Vec::new();
                for (i, item) in arr.iter().take(limit).enumerate() {
                    let title = item["title"].as_str().unwrap_or("(untitled)");
                    let url = item["url"].as_str().unwrap_or("");
                    let snip = item["snippet"]
                        .as_str()
                        .or_else(|| item["description"].as_str())
                        .unwrap_or("");
                    out.push(format!("{}. {title}\n   {url}\n   {snip}", i + 1));
                }
                if !out.is_empty() {
                    return (out.join("\n\n"), 0);
                }
            }
        }
    }
    let hits = extract_ddg_results(&text, limit);
    if hits.is_empty() {
        return (format!("no search results found for {query:?}"), 0);
    }
    let lines: Vec<String> = hits
        .into_iter()
        .enumerate()
        .map(|(i, (title, url, snippet))| {
            if snippet.is_empty() {
                format!("{}. {title}\n   {url}", i + 1)
            } else {
                format!("{}. {title}\n   {url}\n   {snippet}", i + 1)
            }
        })
        .collect();
    (lines.join("\n\n"), 0)
}

fn parse_http_url(raw: &str) -> Result<(String, String, u16), String> {
    let trimmed = raw.trim();
    let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        ("http", r)
    } else {
        return Err("only http:// and https:// URLs are allowed".into());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("invalid or credentialed URL host".into());
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some((v6, rem)) = after_bracket.split_once(']') else {
            return Err("unclosed IPv6 host bracket".into());
        };
        let p = if let Some(ps) = rem.strip_prefix(':') {
            ps.parse::<u16>().map_err(|_| "invalid URL port")?
        } else {
            default_port
        };
        (v6.to_owned(), p)
    } else if let Some((h, ps)) = authority.rsplit_once(':') {
        let p = ps.parse::<u16>().map_err(|_| "invalid URL port")?;
        (h.to_owned(), p)
    } else {
        (authority.to_owned(), default_port)
    };
    if host.is_empty() {
        return Err("empty URL host".into());
    }
    let low = host.to_ascii_lowercase();
    if low == "localhost" || low.ends_with(".localhost") || low.ends_with(".local") || low.ends_with(".internal") {
        return Err(format!("local hostname {host:?} is not allowed"));
    }
    Ok((scheme.to_owned(), host, port))
}

fn validate_public_endpoint(host: &str, port: u16) -> Result<(), String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_blocked_ip(ip) {
            return Err(format!("non-public IP address {ip} is not allowed"));
        }
        return Ok(());
    }
    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for {host}: {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("DNS returned no addresses for {host}"));
    }
    for sa in addrs {
        if is_blocked_ip(sa.ip()) {
            return Err(format!(
                "host {host} resolved to non-public address {}",
                sa.ip()
            ));
        }
    }
    Ok(())
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_v4(v4),
        IpAddr::V6(v6) => is_blocked_v6(v6),
    }
}

fn is_blocked_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || o[0] == 0
        || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT 100.64.0.0/10
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // benchmark 198.18.0.0/15
        || o[0] >= 240
}

fn is_blocked_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_blocked_v4(v4);
    }
    let seg0 = ip.segments()[0];
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xfe00) == 0xfc00 // unique-local fc00::/7
        || (seg0 & 0xffc0) == 0xfe80 // link-local fe80::/10
}

fn resolve_redirect(base: &str, loc: &str) -> Option<String> {
    let loc = loc.trim();
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Some(loc.to_owned());
    }
    let (scheme, host, port) = parse_http_url(base).ok()?;
    let default_port = if scheme == "https" { 443 } else { 80 };
    let host_fmt = if host.contains(':') {
        format!("[{host}]")
    } else {
        host
    };
    let origin = if port == default_port {
        format!("{scheme}://{host_fmt}")
    } else {
        format!("{scheme}://{host_fmt}:{port}")
    };
    if loc.starts_with('/') {
        Some(format!("{origin}{loc}"))
    } else {
        Some(format!("{origin}/{loc}"))
    }
}

fn looks_like_html(text: &str) -> bool {
    let head: String = text.chars().take(512).collect::<String>().to_ascii_lowercase();
    head.contains("<!doctype html") || head.contains("<html") || head.contains("<body")
}

fn html_to_markdown(html: &str) -> String {
    let mut cleaned = html.to_owned();
    for tag in ["script", "style", "svg", "noscript", "template", "head"] {
        cleaned = strip_block_tags(&cleaned, tag);
    }
    let mut out = String::with_capacity(cleaned.len() / 2);
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let Some(rel_end) = cleaned[i..].find('>') else {
                break;
            };
            let tag_inner = cleaned[i + 1..i + rel_end].trim();
            let low = tag_inner.to_ascii_lowercase();
            let name = low
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            let closing = low.starts_with('/');
            match (closing, name) {
                (false, "h1") => out.push_str("\n\n# "),
                (false, "h2") => out.push_str("\n\n## "),
                (false, "h3") => out.push_str("\n\n### "),
                (false, "h4" | "h5" | "h6") => out.push_str("\n\n#### "),
                (true, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") => out.push('\n'),
                (false, "li") => out.push_str("\n- "),
                (false, "br") => out.push('\n'),
                (false, "hr") => out.push_str("\n---\n"),
                (false, "pre") => out.push_str("\n```\n"),
                (true, "pre") => out.push_str("\n```\n"),
                (false, "code") => out.push('`'),
                (true, "code") => out.push('`'),
                (_, "p" | "div" | "section" | "article" | "tr" | "blockquote" | "ul" | "ol") => {
                    out.push('\n')
                }
                (_, "td" | "th") => out.push('\t'),
                _ => {}
            }
            i += rel_end + 1;
        } else {
            let next_tag = cleaned[i..].find('<').unwrap_or(cleaned.len() - i);
            out.push_str(&decode_html_entities(&cleaned[i..i + next_tag]));
            i += next_tag;
        }
    }
    collapse_blank_lines(&out)
}

fn strip_block_tags(html: &str, tag: &str) -> String {
    let low = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0;
    while let Some(rel) = low[cursor..].find(&open_pat) {
        let start = cursor + rel;
        let after = low.as_bytes().get(start + open_pat.len()).copied();
        if !matches!(after, Some(b'>' | b' ' | b'\t' | b'\n' | b'\r' | b'/')) {
            out.push_str(&html[cursor..start + open_pat.len()]);
            cursor = start + open_pat.len();
            continue;
        }
        out.push_str(&html[cursor..start]);
        if let Some(close_rel) = low[start..].find(&close_pat) {
            cursor = start + close_rel + close_pat.len();
        } else {
            return out;
        }
    }
    out.push_str(&html[cursor..]);
    out
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
}

fn collapse_blank_lines(s: &str) -> String {
    let mut lines = Vec::new();
    let mut blank_run = 0usize;
    for raw in s.lines() {
        let trimmed = raw.trim_end();
        if trimmed.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !lines.is_empty() {
                lines.push(String::new());
            }
        } else {
            blank_run = 0;
            lines.push(trimmed.to_owned());
        }
    }
    lines.join("\n").trim().to_owned()
}

fn extract_ddg_results(html: &str, limit: usize) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    while out.len() < limit {
        let Some(idx) = rest.find("result__a") else {
            break;
        };
        let window_start = rest[..idx].rfind("<a").unwrap_or(idx);
        let after_a = &rest[window_start..];
        let Some(tag_end) = after_a.find('>') else {
            break;
        };
        let a_open = &after_a[..tag_end];
        let href = extract_attr(a_open, "href").unwrap_or_default();
        let after_open = &after_a[tag_end + 1..];
        let Some(close_a) = after_open.find("</a>") else {
            break;
        };
        let title = strip_inline_tags(&after_open[..close_a]);
        let tail = &after_open[close_a + 4..];
        let mut next_boundary = tail.find("result__a").unwrap_or_else(|| tail.len().min(2_400));
        while next_boundary > 0 && !tail.is_char_boundary(next_boundary) {
            next_boundary -= 1;
        }
        let snippet_zone = &tail[..next_boundary];
        let snippet = if let Some(sn_pos) = snippet_zone.find("result__snippet") {
            let sn_sub = &snippet_zone[sn_pos..];
            if let Some(gt) = sn_sub.find('>') {
                let inner = &sn_sub[gt + 1..];
                let mut end = inner
                    .find("</a>")
                    .or_else(|| inner.find("</div>"))
                    .or_else(|| inner.find("</span>"))
                    .unwrap_or_else(|| inner.len().min(400));
                while end > 0 && !inner.is_char_boundary(end) {
                    end -= 1;
                }
                strip_inline_tags(&inner[..end])
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        let url = unwrap_ddg_redirect(&href);
        if !title.is_empty() && (url.starts_with("http://") || url.starts_with("https://")) {
            out.push((title, url, snippet));
        }
        rest = tail;
    }
    out
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    if let Some(i) = tag.find(&pat) {
        let s = &tag[i + pat.len()..];
        let end = s.find('"')?;
        return Some(decode_html_entities(&s[..end]));
    }
    None
}

fn strip_inline_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn unwrap_ddg_redirect(href: &str) -> String {
    if let Some(idx) = href.find("uddg=") {
        let val = &href[idx + 5..];
        let raw = val.split('&').next().unwrap_or(val);
        return percent_decode(raw);
    }
    if let Some(rest) = href.strip_prefix("//") {
        return format!("https://{rest}");
    }
    href.to_owned()
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_blocker_rejects_loopback_private_metadata_and_mapped_ips() {
        for bad in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.4.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.1.2",
            "0.0.0.0",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            let ip: IpAddr = bad.parse().unwrap();
            assert!(is_blocked_ip(ip), "{bad} must be blocked");
        }
        let pub_ip: IpAddr = "93.184.216.34".parse().unwrap();
        assert!(!is_blocked_ip(pub_ip));
        assert!(parse_http_url("http://localhost:8080/api").is_err());
        assert!(parse_http_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn html_cleaner_and_ddg_parser_extract_structured_content() {
        let html = "<html><head><title>x</title><script>alert(1)</script></head><body><h1>Guide</h1><p>Hello &amp; welcome</p><ul><li>One</li><li>Two</li></ul></body></html>";
        let md = html_to_markdown(html);
        assert!(md.contains("# Guide"));
        assert!(md.contains("Hello & welcome"));
        assert!(md.contains("- One"));
        assert!(!md.contains("alert(1)"));

        let ddg = r#"<a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fdoc.rust-lang.org%2Fbook%2F&amp;rut=1">The Rust Book</a><a class="result__snippet">Official Rust guide.</a>"#;
        let hits = extract_ddg_results(ddg, 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "The Rust Book");
        assert_eq!(hits[0].1, "https://doc.rust-lang.org/book/");
        assert_eq!(hits[0].2, "Official Rust guide.");
    }

    #[test]
    fn ask_user_normalizer_accepts_single_and_batch_questions() {
        let ok = normalize_ask_user_args(&json!({
            "question": "Which storage backend?",
            "options": ["JSONL", "SQLite"],
            "multi_select": false
        }))
        .unwrap();
        assert_eq!(ok["questions"][0]["options"].as_array().unwrap().len(), 2);
        assert!(normalize_ask_user_args(&json!({"question": "Only one?", "options": ["A"]})).is_err());
    }
}
