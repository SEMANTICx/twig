//! Zero-build embedded frontend asset registry for the Web Cockpit (`twig web`).
//! Serves the 6 modular JavaScript files under `/assets/<name>.js` with deterministic
//! BLAKE3 cache-busting versions and strict static-table lookup (zero filesystem access).

use std::io::Write;
use std::net::TcpStream;

pub const JS_MODULES: &[(&str, &str)] = &[
    ("state.js", include_str!("js/state.js")),
    ("motion.js", include_str!("js/motion.js")),
    ("math.js", include_str!("js/math.js")),
    ("markdown.js", include_str!("js/markdown.js")),
    ("timeline.js", include_str!("js/timeline.js")),
    ("orb.js", include_str!("js/orb.js")),
    ("settings.js", include_str!("js/settings.js")),
    ("bots.js", include_str!("js/bots.js")),
    ("editor.js", include_str!("js/editor.js")),
    ("composer.js", include_str!("js/composer.js")),
];

pub fn lookup_js_asset(name: &str) -> Option<&'static str> {
    JS_MODULES
        .iter()
        .find_map(|(k, body)| (*k == name).then_some(*body))
}

pub fn assets_version() -> String {
    let mut h = blake3::Hasher::new();
    for (name, body) in JS_MODULES {
        h.update(name.as_bytes());
        h.update(b":");
        h.update(body.as_bytes());
    }
    h.finalize().to_hex()[..12].to_owned()
}

pub fn asset_etag(name: &str, body: &str) -> String {
    let mut h = blake3::Hasher::new();
    h.update(name.as_bytes());
    h.update(b":");
    h.update(body.as_bytes());
    format!("\"{}\"", &h.finalize().to_hex()[..24])
}

pub fn write_js_asset(
    stream: &mut TcpStream,
    raw_name: &str,
    if_none_match: &str,
) -> std::io::Result<()> {
    let Some(body) = lookup_js_asset(raw_name) else {
        let msg = b"not found";
        write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; charset=utf-8\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            msg.len()
        )?;
        stream.write_all(msg)?;
        return stream.flush();
    };
    let etag = asset_etag(raw_name, body);
    let matched = !if_none_match.is_empty()
        && if_none_match
            .split(',')
            .any(|t| t.trim().trim_start_matches("W/") == etag);
    if matched {
        write!(
            stream,
            "HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nCache-Control: private, no-cache\r\nConnection: close\r\n\r\n"
        )?;
        return stream.flush();
    }
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/javascript; charset=utf-8\r\nETag: {etag}\r\nX-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Length: {}\r\nCache-Control: private, no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}
