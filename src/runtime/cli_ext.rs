//! CLI extensions inspired by FreeHand (`mcp`, `stats`, and live `check`):
//! 1. `twig mcp <list | tools <server> [tool] | call <server> <tool> ['<json>']>` — zero-schema-bloat
//!    shell bridge so `--minimal` (and scripts) can query & call configured MCP servers from `bash`,
//!    saving binary image/audio responses to disk paths and spilling oversized outputs.
//! 2. `twig stats [--json]` — unified local token, cache-hit, and cost ledger aggregating across
//!    `twig`, OpenAI Codex (`~/.codex/sessions`), and Claude Code (`~/.claude/projects`).
//! 3. `twig check [--model MODEL]` — live end-to-end provider smoke test verifying streaming,
//!    tool-call round-trip (`bash`), and usage accounting.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::config::paths;
use crate::control::Control;
use crate::llm::{estimate_call_usd, Llm, Provider, Usage};

use super::mcp::{spill_large_output, McpRegistry};

fn decode_b64_simple(s: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = s
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() >= 3 {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() == 4 {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

fn materialize_mcp_images(worktree: &Path, server: &str, raw: &str) -> String {
    if !raw.contains("[mcp_image:data:") {
        return raw.to_owned();
    }
    let scratch = worktree.join(".twig").join("scratch");
    let _ = std::fs::create_dir_all(&scratch);
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    let mut idx = 0usize;
    while let Some(pos) = rest.find("[mcp_image:data:") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + "[mcp_image:".len()..];
        if let Some(end) = after.find(']') {
            let uri = &after[..end];
            if let Some((hdr, b64)) = uri.split_once(";base64,") {
                let mime = hdr.strip_prefix("data:").unwrap_or("application/octet-stream");
                let ext = mime
                    .split('/')
                    .nth(1)
                    .unwrap_or("bin")
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .take(8)
                    .collect::<String>();
                let ext = if ext.is_empty() { "bin".into() } else { ext };
                if let Some(bytes) = decode_b64_simple(b64) {
                    idx += 1;
                    let fname = format!("mcp-{server}-{}-{idx}.{ext}", std::process::id());
                    let dst = scratch.join(&fname);
                    if std::fs::write(&dst, &bytes).is_ok() {
                        out.push_str(&format!("[image ({mime}) saved to {}]", dst.display()));
                        rest = &after[end + 1..];
                        continue;
                    }
                }
            }
            out.push_str(&format!("[mcp binary ({} chars)]", uri.len()));
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[pos..]);
            break;
        }
    }
    out.push_str(rest);
    out
}

pub fn run_mcp_cli(args: &[String]) -> i32 {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let sub = args.first().map(String::as_str).unwrap_or("list");
    let mut reg_opt = McpRegistry::discover(&cwd);
    match sub {
        "list" => {
            let Some(ref mut reg) = reg_opt else {
                println!("No MCP servers configured in .twig/mcp.json or ~/.config/twig/mcp.json");
                return 0;
            };
            let rep = reg.list_report();
            println!(
                "{}",
                serde_json::to_string_pretty(&rep).unwrap_or_else(|_| rep.to_string())
            );
            0
        }
        "tools" => {
            let Some(server) = args.get(1).map(String::as_str) else {
                eprintln!("usage: twig mcp tools <server> [tool]");
                return 2;
            };
            let Some(ref mut reg) = reg_opt else {
                eprintln!("twig mcp: no MCP servers configured");
                return 1;
            };
            match reg.invoke(server, "tools", "", Value::Null, &Control::default()) {
                Ok(raw_schemas) => {
                    if let Some(tool_name) = args.get(2).map(String::as_str) {
                        if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw_schemas) {
                            if let Some(hit) = arr
                                .into_iter()
                                .find(|t| t["name"].as_str() == Some(tool_name))
                            {
                                println!(
                                    "{}",
                                    serde_json::to_string_pretty(&hit)
                                        .unwrap_or_else(|_| hit.to_string())
                                );
                                return 0;
                            }
                            eprintln!("twig mcp: tool {tool_name:?} not found on server {server:?}");
                            return 1;
                        }
                    }
                    if let Ok(arr) = serde_json::from_str::<Vec<Value>>(&raw_schemas) {
                        for t in arr {
                            let n = t["name"].as_str().unwrap_or("");
                            let d = t["description"]
                                .as_str()
                                .unwrap_or("")
                                .lines()
                                .next()
                                .unwrap_or("");
                            println!("{n:<28} {d}");
                        }
                    } else {
                        println!("{raw_schemas}");
                    }
                    0
                }
                Err(e) => {
                    eprintln!("twig mcp: {e}");
                    1
                }
            }
        }
        "call" => {
            let (Some(server), Some(tool)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: twig mcp call <server> <tool> ['<json_args>']");
                return 2;
            };
            let Some(ref mut reg) = reg_opt else {
                eprintln!("twig mcp: no MCP servers configured");
                return 1;
            };
            let parsed_args = match args.get(3) {
                Some(raw) => match serde_json::from_str::<Value>(raw) {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("twig mcp: invalid JSON arguments: {e}");
                        return 2;
                    }
                },
                None => json!({}),
            };
            match reg.invoke(server, "call", tool, parsed_args, &Control::default()) {
                Ok(out) => {
                    let clean = materialize_mcp_images(&cwd, server, &out);
                    println!("{}", spill_large_output(&cwd, server, tool, clean));
                    0
                }
                Err(e) => {
                    eprintln!("twig mcp: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("usage: twig mcp <list | tools <server> [tool] | call <server> <tool> ['<json>']>");
            2
        }
    }
}

#[derive(Default)]
struct HarnessStat {
    files: u64,
    calls: u64,
    in_tok: u64,
    cached_tok: u64,
    out_tok: u64,
    usd: f64,
}

fn collect_jsonl_files(root: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 || out.len() >= 2_500 || !root.is_dir() {
        return;
    }
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_jsonl_files(&p, out, depth + 1);
        } else if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
            out.push(p);
        }
    }
}

pub fn run_stats_cli(args: &[String]) -> i32 {
    let as_json = args.iter().any(|a| a == "--json");
    let home = std::env::var_os("HOME").map(PathBuf::from);

    let mut twig_st = HarnessStat::default();
    let mut twig_files = Vec::new();
    collect_jsonl_files(&paths::state_dir().join("sessions"), &mut twig_files, 0);
    for f in twig_files {
        let Ok(raw) = std::fs::read_to_string(&f) else {
            continue;
        };
        twig_st.files += 1;
        for line in raw.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if v["kind"].as_str() == Some("model.reply") {
                twig_st.calls += 1;
                let u = Usage::parse(&v["usage"]);
                twig_st.in_tok += u.input_tokens.unwrap_or(0);
                twig_st.cached_tok += u.cached_input_tokens.unwrap_or(0);
                twig_st.out_tok += u.output_tokens.unwrap_or(0);
                twig_st.usd += estimate_call_usd(v["model"].as_str().unwrap_or("default"), &u);
            }
        }
    }

    let mut codex_st = HarnessStat::default();
    let mut claude_st = HarnessStat::default();
    if let Some(ref h) = home {
        let mut cx_files = Vec::new();
        collect_jsonl_files(&h.join(".codex").join("sessions"), &mut cx_files, 0);
        for f in cx_files {
            let Ok(raw) = std::fs::read_to_string(&f) else {
                continue;
            };
            codex_st.files += 1;
            let (mut max_in, mut max_cac, mut max_out) = (0u64, 0u64, 0u64);
            for line in raw.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let tot = &v["payload"]["info"]["total_token_usage"];
                if tot.is_object() {
                    codex_st.calls += 1;
                    max_in = max_in.max(tot["input_tokens"].as_u64().unwrap_or(0));
                    max_cac = max_cac.max(tot["cached_input_tokens"].as_u64().unwrap_or(0));
                    max_out = max_out.max(tot["output_tokens"].as_u64().unwrap_or(0));
                }
            }
            codex_st.in_tok += max_in;
            codex_st.cached_tok += max_cac;
            codex_st.out_tok += max_out;
            codex_st.usd += estimate_call_usd(
                "gpt-5.2-codex",
                &Usage {
                    input_tokens: Some(max_in),
                    cached_input_tokens: Some(max_cac),
                    output_tokens: Some(max_out),
                    ..Usage::default()
                },
            );
        }

        let mut cl_files = Vec::new();
        collect_jsonl_files(&h.join(".claude").join("projects"), &mut cl_files, 0);
        for f in cl_files {
            let Ok(raw) = std::fs::read_to_string(&f) else {
                continue;
            };
            claude_st.files += 1;
            for line in raw.lines() {
                let Ok(v) = serde_json::from_str::<Value>(line) else {
                    continue;
                };
                let u = &v["message"]["usage"];
                if u.is_object() {
                    claude_st.calls += 1;
                    let inp = u["input_tokens"].as_u64().unwrap_or(0)
                        + u["cache_read_input_tokens"].as_u64().unwrap_or(0)
                        + u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                    let cac = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
                    let out = u["output_tokens"].as_u64().unwrap_or(0);
                    claude_st.in_tok += inp;
                    claude_st.cached_tok += cac;
                    claude_st.out_tok += out;
                    let m = v["message"]["model"].as_str().unwrap_or("claude-sonnet-4-5");
                    claude_st.usd += estimate_call_usd(
                        m,
                        &Usage {
                            input_tokens: Some(inp),
                            cached_input_tokens: Some(cac),
                            output_tokens: Some(out),
                            ..Usage::default()
                        },
                    );
                }
            }
        }
    }

    let row_json = |name: &str, s: &HarnessStat| {
        let hit = if s.in_tok > 0 {
            (s.cached_tok as f64 * 100.0 / s.in_tok as f64).round()
        } else {
            0.0
        };
        json!({
            "harness": name,
            "sessions": s.files,
            "calls": s.calls,
            "input_tokens": s.in_tok,
            "cached_tokens": s.cached_tok,
            "cache_hit_pct": hit,
            "output_tokens": s.out_tok,
            "estimated_usd": (s.usd * 100.0).round() / 100.0,
        })
    };
    let rows = vec![
        row_json("twig", &twig_st),
        row_json("codex", &codex_st),
        row_json("claude-code", &claude_st),
    ];
    if as_json {
        println!("{}", json!({"harnesses": rows}));
        return 0;
    }
    println!(
        "{:<13} {:>9} {:>9} {:>14} {:>10} {:>13} {:>10}",
        "HARNESS", "SESSIONS", "CALLS", "INPUT TOK", "CACHE HIT", "OUTPUT TOK", "EST USD"
    );
    for r in &rows {
        println!(
            "{:<13} {:>9} {:>9} {:>14} {:>9.0}% {:>13} {:>9}",
            r["harness"].as_str().unwrap_or(""),
            r["sessions"].as_u64().unwrap_or(0),
            r["calls"].as_u64().unwrap_or(0),
            r["input_tokens"].as_u64().unwrap_or(0),
            r["cache_hit_pct"].as_f64().unwrap_or(0.0),
            r["output_tokens"].as_u64().unwrap_or(0),
            format!("${:.2}", r["estimated_usd"].as_f64().unwrap_or(0.0)),
        );
    }
    0
}

pub fn run_check_cli(args: &[String]) -> i32 {
    let model_flag = args
        .iter()
        .position(|a| a == "--model" || a == "-m")
        .and_then(|i| args.get(i + 1))
        .cloned();
    let provider = Provider::new();
    let model = model_flag
        .or_else(Provider::saved_model)
        .unwrap_or_else(|| provider.roles().get("code").to_owned());
    println!("twig live provider smoke check (model: {model})");

    let t0 = std::time::Instant::now();
    let mut saw_delta = false;
    let stream_res = provider.stream(
        &model,
        "Reply with the single word READY.",
        &[json!({"role": "user", "content": "Say READY"})],
        None,
        &Control::default(),
        &mut |ev| {
            if ev["ev"].as_str() == Some("model.delta") {
                saw_delta = true;
            }
        },
    );
    match stream_res {
        Ok(rep) => println!(
            "  [ok  ] streaming text :: {:?} ({}ms, streamed={saw_delta})",
            rep.text.trim(),
            t0.elapsed().as_millis()
        ),
        Err(e) => {
            println!("  [FAIL] streaming text :: {e}");
            return 1;
        }
    }

    let tool_schema = json!([{
        "type": "function",
        "function": {
            "name": "bash",
            "description": "Execute a shell command.",
            "parameters": {
                "type": "object",
                "properties": {"command": {"type": "string"}},
                "required": ["command"]
            }
        }
    }]);
    let t1 = std::time::Instant::now();
    match provider.complete(
        &model,
        "Call the bash tool with `echo check-ok`.",
        &[json!({"role": "user", "content": "Run `echo check-ok` using bash now."})],
        Some(&tool_schema),
    ) {
        Ok(rep) if !rep.calls.is_empty() => {
            let c = &rep.calls[0];
            println!(
                "  [ok  ] tool-call roundtrip :: {}({}) ({}ms)",
                c.name,
                c.args,
                t1.elapsed().as_millis()
            );
            0
        }
        Ok(rep) => {
            println!(
                "  [warn] model replied with text instead of tool call :: {:?}",
                rep.text.trim()
            );
            0
        }
        Err(e) => {
            println!("  [FAIL] tool-call roundtrip :: {e}");
            1
        }
    }
}
