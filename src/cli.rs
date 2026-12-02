//! CLI command handlers for headless execution (`twig exec`), session lifecycle
//! (`twig session`), environment diagnostics (`twig doctor`), and clean-room
//! differential replay (`twig verify`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::config::{paths, HarnessConfig};
use crate::llm::{summarize_usage, ConfigOp, Llm, Provider};
use crate::runtime::guidance::SkillStore;
use crate::runtime::session::{
    apply_session_patch, archive_session, format_session_transcript, gc_sessions_and_subagents,
    load_session_patch, scan_sessions, search_sessions, session_worktree,
};
use crate::runtime::Daemon;
use crate::verify::{derive_edges, gate, record_oracle, Candidate};

struct ExecFlags {
    repo: String,
    role: String,
    model: Option<String>,
    fallback_models: Vec<String>,
    context_files: Vec<String>,
    max_budget_usd: Option<f64>,
    effort: Option<String>,
    resume_sid: Option<String>,
    check_cmd: Option<String>,
    read_only: bool,
    plan_mode: bool,
    no_tools: bool,
    cache: bool,
    output_schema: Option<String>,
    json_out: bool,
    events_out: bool,
    prompt: String,
}

fn parse_exec_flags(args: &[String]) -> Result<ExecFlags, String> {
    let mut repo = String::from(".");
    let mut role = String::from("code");
    let mut model: Option<String> = None;
    let mut fallback_models: Vec<String> = Vec::new();
    let mut context_files: Vec<String> = Vec::new();
    let mut max_budget_usd: Option<f64> = None;
    let mut effort: Option<String> = None;
    let mut resume_sid: Option<String> = None;
    let mut check_cmd: Option<String> = None;
    let mut read_only = false;
    let mut plan_mode = false;
    let mut no_tools = false;
    let mut cache = false;
    let mut output_schema: Option<String> = None;
    let mut json_out = false;
    let mut events_out = false;
    let mut prompt_parts: Vec<String> = Vec::new();

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--repo" | "-C" => {
                i += 1;
                repo = args.get(i).cloned().ok_or("--repo requires a path")?;
            }
            "--role" => {
                i += 1;
                role = args.get(i).cloned().ok_or("--role requires a role name")?;
            }
            "--model" | "-m" => {
                i += 1;
                model = Some(args.get(i).cloned().ok_or("--model requires a model id")?);
            }
            "--fallback-model" | "--fallback-models" => {
                i += 1;
                let raw = args.get(i).ok_or("--fallback-model requires model id(s)")?;
                for m in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                    fallback_models.push(m.to_owned());
                }
            }
            "--context-file" | "-f" => {
                i += 1;
                let spec = args
                    .get(i)
                    .cloned()
                    .ok_or("--context-file requires path[:L1[-L2]]")?;
                context_files.push(spec);
            }
            "--max-budget-usd" => {
                i += 1;
                let raw = args.get(i).ok_or("--max-budget-usd requires a USD amount")?;
                let usd: f64 = raw
                    .parse()
                    .map_err(|_| format!("invalid --max-budget-usd {raw:?}"))?;
                if usd <= 0.0 || !usd.is_finite() {
                    return Err("--max-budget-usd must be > 0".into());
                }
                max_budget_usd = Some(usd);
            }
            "--effort" => {
                i += 1;
                effort = Some(args.get(i).cloned().ok_or("--effort requires a level")?);
            }
            "--resume" | "-r" => {
                i += 1;
                resume_sid = Some(args.get(i).cloned().ok_or("--resume requires a sid")?);
            }
            "--check" => {
                i += 1;
                check_cmd = Some(args.get(i).cloned().ok_or("--check requires a command")?);
            }
            "--read-only" => read_only = true,
            "--plan" => plan_mode = true,
            "--no-tools" => {
                no_tools = true;
                read_only = true;
            }
            "--cache" => cache = true,
            "--output-schema" => {
                i += 1;
                output_schema = Some(
                    args.get(i)
                        .cloned()
                        .ok_or("--output-schema requires a JSON schema string or file path")?,
                );
            }
            "--json" => json_out = true,
            "--events" | "--stream-json" => events_out = true,
            "--" => {
                prompt_parts.extend(args[i + 1..].iter().cloned());
                break;
            }
            other if other.starts_with('-') && other != "-" => {
                return Err(format!("unknown twig exec flag {other:?}"));
            }
            word => prompt_parts.push(word.to_owned()),
        }
        i += 1;
    }

    let mut prompt = prompt_parts.join(" ");
    if prompt.trim().is_empty() || prompt.trim() == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("read stdin: {e}"))?;
        prompt = buf;
    }
    if prompt.trim().is_empty() {
        return Err(
            "usage: twig exec [--repo DIR] [--role ROLE] [--context-file PATH[:L1[-L2]]] [--model M] [--fallback-model M1,M2] [--max-budget-usd USD] [--effort E] [--resume SID] [--read-only] [--no-tools] [--cache] [--output-schema SCHEMA] [--check CMD] [--events|--json] <PROMPT>"
                .into(),
        );
    }
    Ok(ExecFlags {
        repo,
        role,
        model,
        fallback_models,
        context_files,
        max_budget_usd,
        effort,
        resume_sid,
        check_cmd,
        read_only,
        plan_mode,
        no_tools,
        cache,
        output_schema,
        json_out,
        events_out,
        prompt,
    })
}

/// Parse an IDE selection reference (`path`, `path:10`, `path:10-45`, `file:///abs#L10-L45`,
/// or `vscode://file/abs:10:1`) and read a strictly repo-confined, secret-checked snippet.
fn resolve_context_file_snippet(repo: &Path, raw_spec: &str) -> Result<String, String> {
    let mut s = raw_spec.trim();
    for prefix in ["vscode://file/", "cursor://file/", "zed://file/", "file://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    let (path_part, range_part) = if let Some((p, frag)) = s.split_once("#L") {
        (p, Some(frag))
    } else if let Some((p, frag)) = s.split_once(':') {
        let first_seg = frag.split(['-', ':']).next().unwrap_or("");
        if !first_seg.is_empty() && first_seg.chars().all(|c| c.is_ascii_digit()) {
            (p, Some(frag))
        } else {
            (s, None)
        }
    } else {
        (s, None)
    };

    let (start_line, end_line): (Option<usize>, Option<usize>) = if let Some(r) = range_part {
        let mut nums = r
            .split(['-', ':', 'L'])
            .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()));
        let a = nums.next().and_then(|n| n.parse::<usize>().ok());
        let b = nums.next().and_then(|n| n.parse::<usize>().ok());
        match (a, b) {
            (Some(s1), Some(e1)) if e1 >= s1 => (Some(s1), Some(e1)),
            (Some(s1), _) => (Some(s1), Some(s1)),
            _ => (None, None),
        }
    } else {
        (None, None)
    };

    let canon_root = repo
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize repo {}: {e}", repo.display()))?;
    let candidate = if Path::new(path_part).is_absolute() {
        PathBuf::from(path_part)
    } else {
        canon_root.join(path_part)
    };
    let canon = candidate
        .canonicalize()
        .map_err(|e| format!("--context-file {raw_spec:?} not found: {e}"))?;
    if !canon.starts_with(&canon_root) || !canon.is_file() {
        return Err(format!(
            "refused: --context-file {raw_spec:?} escapes repository root"
        ));
    }
    let rel = canon
        .strip_prefix(&canon_root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path_part.to_owned());
    if crate::runtime::policy::is_sensitive_secret_path(&rel) {
        return Err(format!(
            "refused: --context-file {rel:?} matches sensitive secret denylist"
        ));
    }
    let body = std::fs::read_to_string(&canon)
        .map_err(|e| format!("failed to read --context-file {rel}: {e}"))?;
    let all_lines: Vec<&str> = body.lines().collect();
    let total = all_lines.len();
    let s1 = start_line.unwrap_or(1).max(1);
    let e1 = end_line
        .unwrap_or(total.min(s1.saturating_add(399)))
        .min(total)
        .min(s1.saturating_add(399));
    let slice = if total == 0 || s1 > total {
        String::new()
    } else {
        all_lines[(s1 - 1)..e1]
            .iter()
            .enumerate()
            .map(|(idx, line)| format!("{:>4} | {line}", s1 + idx))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let clipped: String = slice.chars().take(16_384).collect();
    let ext = canon.extension().and_then(|e| e.to_str()).unwrap_or("");
    let header = if start_line.is_some() {
        format!("[IDE Selection: {rel}:L{s1}-L{e1}]")
    } else {
        format!("[IDE Context File: {rel} (L1-L{e1})]")
    };
    Ok(format!("{header}\n```{ext}\n{clipped}\n```"))
}

/// Non-interactive single-shot execution (`twig exec [flags] "<prompt>"`).
pub fn run_headless_exec(args: &[String]) -> Result<i32, String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("usage: twig exec [--repo DIR] [--role ROLE] [--context-file PATH[:L1[-L2]]] [--model M] [--fallback-model M1,M2] [--max-budget-usd USD] [--effort E] [--resume SID] [--read-only] [--plan] [--no-tools] [--cache] [--output-schema SCHEMA] [--check CMD] [--events|--json] <PROMPT>");
        return Ok(0);
    }
    let mut flags = parse_exec_flags(args)?;
    let is_fresh_run = flags.resume_sid.is_none();
    let sid = flags.resume_sid.unwrap_or_else(paths::session_id);
    if !paths::valid_session(&sid) {
        return Err(format!("invalid session id {sid:?}"));
    }
    if flags.repo == "." {
        if let Some(saved_wt) = session_worktree(&sid) {
            if Path::new(&saved_wt).is_dir() {
                flags.repo = saved_wt;
            }
        }
    }

    let mut prompt_prefix = Vec::new();
    for spec in &flags.context_files {
        prompt_prefix.push(resolve_context_file_snippet(Path::new(&flags.repo), spec)?);
    }
    let mut eff_role = flags.role.clone();
    if !matches!(
        flags.role.as_str(),
        "code" | "test" | "scout" | "advisor" | "reviewer" | "plan"
    ) {
        if let Some(def) =
            crate::runtime::subagent::resolve_custom_agent(Path::new(&flags.repo), &flags.role)
        {
            eff_role = def.base_role.as_str().to_owned();
            if def.read_only {
                flags.read_only = true;
            }
            if flags.model.is_none() {
                flags.model = def.model;
            }
            if flags.effort.is_none() {
                flags.effort = def.effort;
            }
            if !def.instructions.is_empty() {
                prompt_prefix.push(format!(
                    "[Custom Repo Agent `{}` from `{}`]\n{}",
                    def.name, def.source, def.instructions
                ));
            }
        }
    }
    if !prompt_prefix.is_empty() {
        prompt_prefix.push(flags.prompt);
        flags.prompt = prompt_prefix.join("\n\n");
    }

    let (cfg, _) = HarnessConfig::resolve()?;
    let provider = Provider::new();
    if !flags.fallback_models.is_empty() {
        provider.set_fallbacks(&flags.fallback_models);
    }
    let parsed_schema = match flags.output_schema.as_deref() {
        Some(raw) => Some(crate::runtime::schema::load_schema(raw)?),
        None => None,
    };
    let schema_canon = parsed_schema
        .as_ref()
        .map(|s| serde_json::to_string(s).unwrap_or_default())
        .unwrap_or_default();
    if let Some(ref sch) = parsed_schema {
        flags.prompt.push_str(&format!(
            "\n\n[Output Contract: reply ONLY with valid JSON conforming to this JSON Schema]\n```json\n{}\n```",
            serde_json::to_string_pretty(sch).unwrap_or_else(|_| sch.to_string())
        ));
    }
    let eff_ro = flags.no_tools
        || flags.plan_mode
        || flags.read_only
        || matches!(eff_role.as_str(), "plan" | "advisor" | "scout" | "reviewer");
    let eff_model_id = flags
        .model
        .clone()
        .unwrap_or_else(|| provider.roles().get(&eff_role).to_owned());
    let pre_tree_oid = if flags.cache && is_fresh_run && flags.check_cmd.is_none() {
        crate::runtime::schema::capture_causal_tree_oid(Path::new(&flags.repo))
    } else {
        None
    };
    let causal_key = pre_tree_oid.as_deref().map(|tree| {
        crate::runtime::schema::compute_causal_key(&crate::runtime::schema::CausalSpec {
            tree_oid: tree,
            role: &eff_role,
            model: &eff_model_id,
            effort: flags.effort.as_deref().unwrap_or(""),
            read_only: eff_ro,
            no_tools: flags.no_tools,
            schema_json: &schema_canon,
            prompt: &flags.prompt,
        })
    });
    if let Some(ref key) = causal_key {
        if let Some(hit) = crate::runtime::schema::lookup_causal_cache(key) {
            let text = hit["text"].as_str().unwrap_or("");
            let schema_valid = hit.get("schema_valid").and_then(Value::as_bool);
            if flags.events_out {
                println!(
                    "{}",
                    json!({
                        "ev": "exec.completed",
                        "sid": sid,
                        "done": true,
                        "reason": "final",
                        "cached": true,
                        "text": text,
                        "verified": Value::Null,
                        "verification": Value::Null,
                        "diff_stat": Value::Null,
                        "usage": {"calls": 0, "input_tokens": 0, "output_tokens": 0},
                        "schema_valid": schema_valid,
                        "schema_errors": [],
                    })
                );
            } else if flags.json_out {
                println!(
                    "{}",
                    json!({
                        "sid": sid,
                        "done": true,
                        "reason": "final",
                        "cached": true,
                        "text": text,
                        "verified": Value::Null,
                        "verification": Value::Null,
                        "diff_stat": Value::Null,
                        "usage": {"calls": 0, "input_tokens": 0, "output_tokens": 0},
                        "schema_valid": schema_valid,
                        "schema_errors": [],
                    })
                );
            } else if !text.is_empty() {
                println!("{text}");
            }
            return Ok(0);
        }
    }

    let runs_dir = paths::state_dir().join("sessions");
    let mut daemon = Daemon::new(&provider, &flags.repo, &runs_dir, &sid, &cfg)?;
    if let Some(m) = flags.model {
        daemon.dispatch("model.set", &json!({"model": m}), &mut |_| {})?;
    }
    if let Some(e) = flags.effort {
        daemon.dispatch("effort.set", &json!({"effort": e}), &mut |_| {})?;
    }
    if flags.no_tools {
        daemon.dispatch("mode.set", &json!({"no_tools": true, "read_only": true}), &mut |_| {})?;
    } else if flags.plan_mode || eff_role == "plan" {
        daemon.dispatch("mode.set", &json!({"plan": true}), &mut |_| {})?;
    } else if flags.read_only || matches!(eff_role.as_str(), "advisor" | "scout" | "reviewer") {
        daemon.dispatch("mode.set", &json!({"read_only": true}), &mut |_| {})?;
    }
    let mut turn_params = json!({"input": flags.prompt, "role": eff_role});
    if let Some(cmd) = flags.check_cmd {
        turn_params["check"] = json!({"command": cmd});
    }
    if let Some(usd) = flags.max_budget_usd {
        turn_params["max_budget_usd"] = json!(usd);
    }

    let mut run_turn_dispatch = |p: &Value| -> Result<Value, String> {
        if flags.events_out {
            daemon.dispatch("turn", p, &mut |ev| {
                let mut stdout = std::io::stdout().lock();
                let _ = writeln!(stdout, "{ev}");
                let _ = stdout.flush();
            })
        } else {
            daemon.dispatch("turn", p, &mut |_| {})
        }
    };
    let mut out = run_turn_dispatch(&turn_params)?;
    let mut schema_valid: Option<bool> = None;
    let mut schema_errors: Vec<String> = Vec::new();
    let mut canonical_json: Option<String> = None;
    if let Some(ref sch) = parsed_schema {
        let mut attempts = 0usize;
        loop {
            let txt = out["text"].as_str().unwrap_or("");
            let errs = match crate::runtime::schema::extract_json_value(txt) {
                Ok(val) => {
                    let v_errs = crate::runtime::schema::validate(sch, &val);
                    if v_errs.is_empty() {
                        canonical_json = serde_json::to_string(&val).ok();
                    }
                    v_errs
                }
                Err(e) => vec![e],
            };
            if errs.is_empty() {
                schema_valid = Some(true);
                schema_errors.clear();
                break;
            }
            if attempts >= crate::runtime::schema::MAX_REPAIR_ATTEMPTS
                || out["done"] != true
                || out["reason"].as_str() != Some("final")
            {
                schema_valid = Some(false);
                schema_errors = errs;
                break;
            }
            attempts += 1;
            let mut repair = turn_params.clone();
            repair["input"] = json!(crate::runtime::schema::build_repair_prompt(sch, &errs));
            out = run_turn_dispatch(&repair)?;
        }
    }
    let done = out["done"] == true && schema_valid != Some(false);
    let reason = if schema_valid == Some(false) {
        "schema_invalid"
    } else {
        out["reason"].as_str().unwrap_or("unknown")
    };
    let text = canonical_json
        .as_deref()
        .unwrap_or_else(|| out["text"].as_str().unwrap_or(""));
    if let Some(ref key) = causal_key {
        if done && reason == "final" {
            let post_tree = crate::runtime::schema::capture_causal_tree_oid(Path::new(&flags.repo));
            if post_tree == pre_tree_oid {
                crate::runtime::schema::store_causal_cache(
                    key,
                    &json!({"text": text, "schema_valid": schema_valid}),
                );
            }
        }
    }
    let diff_stat = Command::new("git")
        .args(["-C", &flags.repo, "diff", "HEAD", "--shortstat"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());

    let rows: Vec<Value> = std::fs::read_to_string(daemon.record_path())
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect();
    let usage = summarize_usage(&rows);

    if flags.events_out {
        println!(
            "{}",
            json!({
                "ev": "exec.completed",
                "sid": sid,
                "done": done,
                "reason": reason,
                "text": text,
                "verified": out.get("verified").cloned().unwrap_or(Value::Null),
                "verification": out.get("verification").cloned().unwrap_or(Value::Null),
                "diff_stat": diff_stat,
                "usage": usage,
                "schema_valid": schema_valid,
                "schema_errors": schema_errors,
            })
        );
    } else if flags.json_out {
        println!(
            "{}",
            json!({
                "sid": sid,
                "done": done,
                "reason": reason,
                "text": text,
                "verified": out.get("verified").cloned().unwrap_or(Value::Null),
                "verification": out.get("verification").cloned().unwrap_or(Value::Null),
                "diff_stat": diff_stat,
                "usage": usage,
                "schema_valid": schema_valid,
                "schema_errors": schema_errors,
            })
        );
    } else if !text.is_empty() {
        println!("{text}");
    } else if reason != "final" {
        eprintln!("twig exec [{sid}]: ended with reason={reason}");
    }

    Ok(if done && reason == "final" {
        0
    } else if reason == "awaiting_approval" {
        2
    } else {
        1
    })
}

/// CLI management for first-class sessions (`twig session <list|search|show|spawn|send|diff|apply|archive|gc>`).
pub fn run_session_cli(args: &[String]) -> Result<i32, String> {
    let sub = args.first().map(String::as_str).unwrap_or("list");
    let has_flag = |f: &str| args.iter().any(|a| a == f);
    let flag_val = |f: &str| -> Option<String> {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    match sub {
        "--help" | "-h" | "help" => {
            println!("usage: twig session <list|search|show|spawn|send|wait|diff|apply|archive|gc>");
            Ok(0)
        }
        "list" | "ls" => {
            let all = has_flag("--all") || has_flag("-a");
            let repo = flag_val("--repo").unwrap_or_else(|| ".".into());
            let filter = (!all).then(|| Path::new(repo.as_str()));
            let items = scan_sessions(filter, 40);
            if has_flag("--json") {
                println!("{}", serde_json::to_string_pretty(&items).unwrap_or_default());
            } else if items.is_empty() {
                println!("no sessions found (pass `--all` to list across all repositories)");
            } else {
                for s in items {
                    let role = s.role.as_deref().unwrap_or("code");
                    let wt = s.worktree.as_deref().unwrap_or("-");
                    let badge = match s.status.as_str() {
                        "approval" => "[▲ wait]  ",
                        "running" => "[● run]   ",
                        "dirty" => "[● diff]  ",
                        _ => "[✓ ok]    ",
                    };
                    println!(
                        "{badge}{:<24} {:<8} {:>3}t {:>7}  {}  ({})",
                        s.sid, role, s.turns, s.age, s.label, wt
                    );
                }
            }
            Ok(0)
        }
        "search" => {
            let query = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .ok_or("usage: twig session search <QUERY> [--all] [--json]")?;
            let all = has_flag("--all") || has_flag("-a");
            let repo = flag_val("--repo").unwrap_or_else(|| ".".into());
            let filter = (!all).then(|| Path::new(repo.as_str()));
            let hits = search_sessions(query, filter, 25);
            if has_flag("--json") {
                println!("{}", serde_json::to_string_pretty(&hits).unwrap_or_default());
            } else if hits.is_empty() {
                println!("no session matches for {query:?}");
            } else {
                for h in hits {
                    println!(
                        "session {} ({})",
                        h["sid"].as_str().unwrap_or("?"),
                        h["worktree"].as_str().unwrap_or("-")
                    );
                    for m in h["matches"].as_array().into_iter().flatten() {
                        if let Some(line) = m.as_str() {
                            println!("  {line}");
                        }
                    }
                }
            }
            Ok(0)
        }
        "show" | "inspect" => {
            let sid = args.get(1).ok_or("usage: twig session show <SID>")?;
            let text = format_session_transcript(sid)?;
            print!("{text}");
            Ok(0)
        }
        "spawn" => {
            let mut exec_args = vec!["--json".to_owned()];
            exec_args.extend(args[1..].iter().cloned());
            run_headless_exec(&exec_args)
        }
        "send" => {
            let sid = args.get(1).ok_or("usage: twig session send <SID> <PROMPT...>")?;
            if args.len() < 3 {
                return Err("usage: twig session send <SID> <PROMPT...>".into());
            }
            let mut exec_args = vec![
                "--resume".to_owned(),
                sid.clone(),
                "--json".to_owned(),
            ];
            exec_args.extend(args[2..].iter().cloned());
            run_headless_exec(&exec_args)
        }
        "diff" => {
            let sid = args.get(1).ok_or("usage: twig session diff <SID>")?;
            let patch = load_session_patch(sid, None)?;
            print!("{patch}");
            Ok(0)
        }
        "apply" => {
            let sid = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .ok_or("usage: twig session apply <SID> [--repo DIR]")?;
            let repo = flag_val("--repo").unwrap_or_else(|| ".".into());
            let msg = apply_session_patch(Path::new(&repo), sid)?;
            println!("{msg}");
            Ok(0)
        }
        "gc" => {
            let (wt, empty) = gc_sessions_and_subagents()?;
            println!(
                "gc: removed {wt} clean subagent worktree(s) and {empty} empty session file(s)"
            );
            Ok(0)
        }
        "archive" => {
            let sid = args.get(1).ok_or("usage: twig session archive <SID>")?;
            let dst = archive_session(sid)?;
            println!("{dst}");
            Ok(0)
        }
        "wait" => {
            if has_flag("--help") || has_flag("-h") {
                println!("usage: twig session wait <SID> [--recursive|-r] [--timeout SECS] [--json]");
                return Ok(0);
            }
            let sid = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .ok_or("usage: twig session wait <SID> [--recursive] [--timeout SECS] [--json]")?;
            let recursive = has_flag("--recursive") || has_flag("-r");
            let secs: u64 = flag_val("--timeout")
                .and_then(|s| s.parse().ok())
                .unwrap_or(120)
                .clamp(1, 3_600);
            let res = crate::runtime::schema::wait_session_tree(
                sid,
                recursive,
                std::time::Duration::from_secs(secs),
            )?;
            if has_flag("--json") {
                println!("{}", serde_json::to_string_pretty(&res).unwrap_or_default());
            } else {
                println!(
                    "session {} -> {} ({} node(s))",
                    sid,
                    res["reason"].as_str().unwrap_or("?"),
                    res["nodes"].as_array().map_or(0, Vec::len)
                );
            }
            Ok(if res["settled"] == true {
                0
            } else if res["blocked"] == true {
                2
            } else {
                1
            })
        }
        other => Err(format!(
            "unknown session subcommand {other:?}; expected list, search, show, spawn, send, wait, diff, apply, archive, or gc"
        )),
    }
}

fn audit_instruction_docs() -> (bool, Vec<String>) {
    let mut doc_notes = Vec::new();
    let mut doc_warn = false;
    let has_agents = Path::new("AGENTS.md").is_file();
    let has_claude = Path::new("CLAUDE.md").is_file();
    if has_agents && has_claude {
        doc_warn = true;
        doc_notes.push(
            "WARN duplicate root AGENTS.md + CLAUDE.md (twig prioritizes AGENTS.md; consolidate to avoid drift)"
                .to_owned(),
        );
    }
    for (doc, max_lines, max_chars) in [
        ("AGENTS.md", 200usize, 8_000usize),
        ("CLAUDE.md", 200usize, 8_000usize),
        (".twig/preferences.md", 80usize, 2_400usize),
    ] {
        if let Ok(body) = std::fs::read_to_string(doc) {
            let lines = body.lines().count();
            let chars = body.chars().count();
            if lines > max_lines || chars > max_chars {
                doc_warn = true;
                doc_notes.push(format!(
                    "WARN {doc}: {lines} lines / {chars} chars exceeds {max_lines}L/{max_chars}c budget — move style rules to deterministic linters"
                ));
            } else {
                doc_notes.push(format!("ok   {doc}: {lines} lines ({chars} chars)"));
            }
        }
    }
    (doc_warn, doc_notes)
}

/// Environment & configuration diagnostic (`twig doctor`); returns `true` when healthy.
pub fn run_doctor() -> bool {
    let mut failed = false;
    println!(
        "config_path: {}\nstate_dir:   {}",
        paths::config_path().display(),
        paths::state_dir().display()
    );
    match HarnessConfig::resolve() {
        Ok((_, src)) => println!("config:      ok ({src})"),
        Err(e) => {
            println!("config:      FAIL ({e})");
            failed = true;
        }
    }
    let provider = Provider::new();
    let env_model = std::env::var_os("TWIG_MODEL").is_some();
    let env_roles = std::env::var_os("TWIG_ROLES").is_some();
    let saved_model = Provider::saved_model();
    let model_src = if env_model {
        "env TWIG_MODEL"
    } else if env_roles {
        "env TWIG_ROLES"
    } else if saved_model.is_some() {
        "saved model.txt"
    } else {
        "default"
    };
    println!(
        "model:       {} ({model_src}) · effort: {}",
        provider.roles().get("code"),
        provider.effort().as_deref().unwrap_or("off")
    );
    if let Ok(roles_val) = Provider::apply_config(ConfigOp::RolesReport) {
        if let Some(roles_text) = roles_val["report"].as_str() {
            for line in roles_text.lines().skip(1) {
                println!("{line}");
            }
        }
    }
    if (env_model || env_roles) && saved_model.is_some() {
        println!(
            "  warn: saved model ({}) is overridden by shell env (TWIG_MODEL/TWIG_ROLES)",
            saved_model.as_deref().unwrap_or("")
        );
    }
    let tools_to_check: &[&str] = if cfg!(target_os = "linux") {
        &["git", "gh", "bwrap"]
    } else {
        &["git", "gh"]
    };
    for exe in tools_to_check {
        let ok = Command::new(exe)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        println!("{exe:<12} {}", if ok { "available" } else { "missing" });
        if *exe == "git" && !ok {
            failed = true;
        }
    }
    #[cfg(target_os = "linux")]
    {
        println!(
            "bwrap_ns:    {}",
            if crate::exec::isolation::bwrap_userns_usable() {
                "ok (user namespaces enabled)"
            } else {
                "unavailable (sandbox/subagent bwrap restricted in this environment)"
            }
        );
    }
    #[cfg(not(target_os = "linux"))]
    println!("sandbox:     worktree-only (bwrap OS isolation is Linux-only)");
    match provider.list_models() {
        Ok(models) => println!(
            "magpie:      ok ({} models at {})",
            models.len(),
            provider.base()
        ),
        Err(e) => println!("magpie:      unreachable ({e})"),
    }
    let repo_opt = Path::new(".twig/skills").is_dir().then(|| PathBuf::from("."));
    let store = SkillStore::default_for(repo_opt.as_deref());
    let (skills_ok, skills_report) = store.doctor_report();
    println!("skills:      {}", if skills_ok { "ok" } else { "WARN" });
    for line in skills_report.lines() {
        println!("  {line}");
    }
    let (doc_warn, doc_notes) = audit_instruction_docs();
    println!(
        "prompt_audit:{}",
        if doc_warn {
            " WARN"
        } else if doc_notes.is_empty() {
            " ok (no repo instruction files)"
        } else {
            " ok"
        }
    );
    for note in doc_notes {
        println!("  {note}");
    }
    !failed
}

fn run_verify_record(args: &[String]) -> i32 {
    let mut raw_cli = false;
    let mut inputs_file: Option<String> = None;
    let mut inline_cases: Vec<Value> = Vec::new();
    let mut pos: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--raw" => raw_cli = true,
            "--inputs" => {
                i += 1;
                inputs_file = args.get(i).cloned();
            }
            "--stdin" => {
                i += 1;
                if let Some(s) = args.get(i) {
                    raw_cli = true;
                    inline_cases.push(json!({"_cli": {"args": [], "stdin": s}}));
                }
            }
            "--arg-case" => {
                i += 1;
                if let Some(s) = args.get(i) {
                    raw_cli = true;
                    let split: Vec<String> = s.split_whitespace().map(str::to_owned).collect();
                    inline_cases.push(json!({"_cli": {"args": split, "stdin": ""}}));
                }
            }
            "--" => {
                pos.extend(args[i + 1..].iter().cloned());
                break;
            }
            other => pos.push(other.to_owned()),
        }
        i += 1;
    }
    if pos.len() < 2 {
        eprintln!(
            "usage: twig verify record <journal.jsonl> <oracle_program> [args...] [--raw] [--inputs seeds.jsonl] [--stdin TEXT] [--arg-case \"FLAGS\"]"
        );
        return 2;
    }
    if let Some(path) = inputs_file {
        let body = match std::fs::read_to_string(&path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("read {path}: {e}");
                return 1;
            }
        };
        for line in body.lines().filter(|l| !l.trim().is_empty()) {
            let v = serde_json::from_str::<Value>(line)
                .unwrap_or_else(|_| Value::String(format!("{line}\n")));
            inline_cases.push(v);
        }
    }
    if inline_cases.is_empty() {
        inline_cases = if raw_cli {
            vec![json!({"_cli": {"args": [], "stdin": ""}})]
        } else {
            derive_edges(&[json!({"ping": 1})])
        };
    }
    let journal = Path::new(&pos[0]);
    let oracle = Candidate::new(pos[1].clone(), pos[2..].to_vec()).with_raw_cli(raw_cli);
    match record_oracle(journal, &oracle, &inline_cases) {
        Ok(n) => {
            println!("recorded {n} oracle case(s) into {}", journal.display());
            0
        }
        Err(e) => {
            eprintln!("verify record failed: {e}");
            1
        }
    }
}

/// Clean-room differential verification CLI (`twig verify [record] ...`); returns exit code.
pub fn run_verify_cli(args: &[String]) -> i32 {
    if args.first().map(String::as_str) == Some("record") {
        return run_verify_record(&args[1..]);
    }

    let mut min_cases = 1usize;
    let mut min_branch: Option<f64> = None;
    let mut branch_cov: Option<f64> = None;
    let mut json_out = false;
    let mut raw_cli = false;
    let mut ignore_fields: Vec<String> = Vec::new();
    let mut pos: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--min-cases" => {
                i += 1;
                match args.get(i).and_then(|s| s.parse::<usize>().ok()) {
                    Some(n) if n >= 1 => min_cases = n,
                    _ => {
                        eprintln!("twig verify: --min-cases must be an integer >= 1");
                        return 2;
                    }
                }
            }
            "--min-branch" => {
                i += 1;
                match args.get(i).and_then(|s| s.parse::<f64>().ok()) {
                    Some(v) if v.is_finite() && (0.0..=1.0).contains(&v) => min_branch = Some(v),
                    _ => {
                        eprintln!("twig verify: --min-branch must be a finite number in 0.0..=1.0");
                        return 2;
                    }
                }
            }
            "--branch-coverage" => {
                i += 1;
                match args.get(i).and_then(|s| s.parse::<f64>().ok()) {
                    Some(v) if v.is_finite() && (0.0..=1.0).contains(&v) => branch_cov = Some(v),
                    _ => {
                        eprintln!("twig verify: --branch-coverage must be a finite number in 0.0..=1.0");
                        return 2;
                    }
                }
            }
            "--ignore" => {
                i += 1;
                let Some(s) = args.get(i).filter(|s| !s.trim().is_empty()) else {
                    eprintln!("twig verify: --ignore requires comma-separated field names");
                    return 2;
                };
                ignore_fields.extend(
                    s.split(',')
                        .map(str::trim)
                        .filter(|x| !x.is_empty())
                        .map(str::to_owned),
                );
            }
            "--raw" => raw_cli = true,
            "--json" => json_out = true,
            "--" => {
                pos.extend(args[i + 1..].iter().cloned());
                break;
            }
            other => pos.push(other.to_owned()),
        }
        i += 1;
    }
    if pos.len() < 2 {
        eprintln!(
            "usage: twig verify [record] <journal.jsonl> <program> [args...] [--raw] [--ignore k1,k2] [--min-cases N] [--min-branch 0..1 --branch-coverage 0..1] [--json]"
        );
        return 2;
    }
    let threshold = min_branch.unwrap_or(0.0);
    if threshold > 0.0 && branch_cov.is_none() {
        eprintln!(
            "twig verify: --min-branch {threshold} requires --branch-coverage <0..1> (external coverage measurement must be supplied)"
        );
        return 2;
    }
    let journal = Path::new(&pos[0]);
    let candidate = Candidate::new(pos[1].clone(), pos[2..].to_vec())
        .with_raw_cli(raw_cli)
        .with_ignore_fields(ignore_fields);
    let verdict = gate(journal, &candidate, min_cases, branch_cov, threshold, None);
    if json_out {
        println!("{}", serde_json::to_string_pretty(&verdict).unwrap_or_default());
    } else if verdict.ok {
        println!(
            "verify ok: {}/{} case(s) matched oracle ({})",
            verdict.covered,
            verdict.total,
            journal.display()
        );
    } else {
        eprintln!(
            "verify FAILED ({}/{} matched): {}",
            verdict.covered,
            verdict.total,
            verdict.why.as_deref().unwrap_or("mismatch")
        );
        for fail in verdict.fails.iter().take(10) {
            eprintln!(
                "  input={} want={} got={}",
                fail.input, fail.want, fail.got
            );
        }
    }
    if verdict.ok { 0 } else { 1 }
}

fn current_release_target() -> Result<(&'static str, &'static str), String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok(("x86_64-unknown-linux-musl", "tar.gz")),
        ("linux", "aarch64") => Ok(("aarch64-unknown-linux-gnu", "tar.gz")),
        ("macos", "aarch64") => Ok(("aarch64-apple-darwin", "tar.gz")),
        ("macos", "x86_64") => Ok(("x86_64-apple-darwin", "tar.gz")),
        ("windows", "x86_64") => Ok(("x86_64-pc-windows-msvc", "zip")),
        (os, arch) => Err(format!("precompiled self-update is not available for {os}/{arch}; build via `cargo install --git https://github.com/SEMANTICx/twig`")),
    }
}

fn fetch_latest_dist_tag(dist_repo: &str) -> Result<String, String> {
    let url = format!("https://api.github.com/repos/{dist_repo}/releases/latest");
    let resp = ureq::get(&url)
        .set("User-Agent", concat!("twig/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| format!("query {url}: {e}"))?;
    let raw = resp
        .into_string()
        .map_err(|e| format!("read release JSON: {e}"))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("parse release JSON: {e}"))?;
    val["tag_name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("no latest release tag found on {dist_repo}"))
}

fn verify_file_sha256(archive: &Path, sha_file: &Path) -> Result<(), String> {
    let expected = std::fs::read_to_string(sha_file)
        .map_err(|e| format!("read {}: {e}", sha_file.display()))?
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("invalid SHA-256 digest in {}", sha_file.display()));
    }
    let computed = if let Ok(o) = Command::new("sha256sum").arg(archive).output() {
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_ascii_lowercase())
    } else {
        None
    }
    .or_else(|| {
        Command::new("shasum")
            .args(["-a", "256"])
            .arg(archive)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_ascii_lowercase())
    })
    .or_else(|| {
        Command::new("openssl")
            .args(["dgst", "-sha256"])
            .arg(archive)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().last().unwrap_or("").to_ascii_lowercase())
    })
    .ok_or("no SHA-256 verifier found (install sha256sum, shasum, or openssl)")?;

    if computed != expected {
        return Err(format!(
            "SHA-256 checksum mismatch (expected {expected}, got {computed})"
        ));
    }
    Ok(())
}

fn download_to_file(url: &str, dest: &Path) -> Result<(), String> {
    let resp = ureq::get(url)
        .set("User-Agent", concat!("twig/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("download {url}: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = std::fs::File::create(dest).map_err(|e| format!("create {}: {e}", dest.display()))?;
    std::io::copy(&mut reader, &mut file).map_err(|e| format!("write {}: {e}", dest.display()))?;
    file.flush().map_err(|e| e.to_string())
}

/// Self-update `twig` binary in-place from `SEMANTICx/twig-dist` (`twig update [--check] [--force] [--version vX.Y.Z]`).
pub fn run_self_update(args: &[String]) -> Result<i32, String> {
    let check_only = args.iter().any(|a| a == "--check" || a == "-c");
    let force = args.iter().any(|a| a == "--force" || a == "-f");
    let pinned = args
        .iter()
        .position(|a| a == "--version" || a == "-v")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .or_else(|| std::env::var("TWIG_VERSION").ok().filter(|s| !s.is_empty()));
    let dist_repo = std::env::var("TWIG_REPO").unwrap_or_else(|_| "SEMANTICx/twig-dist".into());
    let cur_tag = concat!("v", env!("CARGO_PKG_VERSION"));
    let target_tag = match pinned {
        Some(t) if t.starts_with('v') => t,
        Some(t) => format!("v{t}"),
        None => fetch_latest_dist_tag(&dist_repo)?,
    };

    if check_only {
        if target_tag == cur_tag {
            println!("twig is up to date ({cur_tag})");
        } else {
            println!("update available: {cur_tag} -> {target_tag} (run `twig update` to install)");
        }
        return Ok(0);
    }
    if target_tag == cur_tag && !force {
        println!("twig is already at {cur_tag} (pass `--force` to reinstall)");
        return Ok(0);
    }

    let (target, ext) = current_release_target()?;
    let pkg = format!("twig-{target_tag}-{target}");
    let base_url = format!("https://github.com/{dist_repo}/releases/download/{target_tag}");
    let tmp_dir = std::env::temp_dir().join(format!("twig-selfupdate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).map_err(|e| format!("tempdir: {e}"))?;

    let res = (|| -> Result<(), String> {
        let archive_path = tmp_dir.join(format!("{pkg}.{ext}"));
        let sha_path = tmp_dir.join(format!("{pkg}.{ext}.sha256"));
        println!("Downloading {pkg}.{ext} from {dist_repo}...");
        download_to_file(&format!("{base_url}/{pkg}.{ext}"), &archive_path)?;
        download_to_file(&format!("{base_url}/{pkg}.{ext}.sha256"), &sha_path)?;
        verify_file_sha256(&archive_path, &sha_path)?;

        let bin_name = if cfg!(windows) { "twig.exe" } else { "twig" };
        if ext == "zip" {
            let status = Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-Command",
                    &format!(
                        "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                        archive_path.display(),
                        tmp_dir.display()
                    ),
                ])
                .status()
                .map_err(|e| format!("Expand-Archive: {e}"))?;
            if !status.success() {
                return Err("Expand-Archive failed".into());
            }
        } else {
            let status = Command::new("tar")
                .arg("-C")
                .arg(&tmp_dir)
                .arg("-xzf")
                .arg(&archive_path)
                .status()
                .map_err(|e| format!("tar extract: {e}"))?;
            if !status.success() {
                return Err("tar extract failed".into());
            }
        }

        let unpacked = tmp_dir.join(&pkg).join(bin_name);
        if !unpacked.is_file() {
            return Err(format!("unpacked binary missing at {}", unpacked.display()));
        }
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let exe_dir = exe.parent().ok_or("cannot resolve binary parent directory")?;
        let staged = exe_dir.join(format!(".{bin_name}.update-{}", std::process::id()));
        std::fs::copy(&unpacked, &staged)
            .map_err(|e| format!("stage update in {}: {e}", exe_dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755));
        }
        #[cfg(windows)]
        {
            let old = exe.with_extension("old.exe");
            let _ = std::fs::remove_file(&old);
            let _ = std::fs::rename(&exe, &old);
        }
        std::fs::rename(&staged, &exe).map_err(|e| {
            let _ = std::fs::remove_file(&staged);
            format!("activate {}: {e}", exe.display())
        })?;
        println!("Updated twig {cur_tag} -> {target_tag} ({})", exe.display());
        Ok(())
    })();

    let _ = std::fs::remove_dir_all(&tmp_dir);
    res.map(|()| 0)
}

pub fn run_bot_cli(args: &[String]) -> Result<i32, String> {
    use crate::runtime::bot;

    let sub = args.first().map(String::as_str).unwrap_or("list");
    let has_flag = |f: &str| args.iter().any(|a| a == f);
    let flag_val = |f: &str| -> Option<String> {
        args.iter()
            .position(|a| a == f)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };

    match sub {
        "--help" | "-h" | "help" => {
            println!("usage: twig bot <list|create|show|chat|ask|takeover|detach|memory|item|import-orca>");
            Ok(0)
        }
        "list" | "ls" => {
            let bots = bot::list_bots_json();
            if has_flag("--json") {
                println!("{}", serde_json::to_string_pretty(&bots).unwrap_or_default());
            } else if bots.is_empty() {
                println!(
                    "0 bots configured in {} (create one via `twig bot create <name> --purpose \"...\"`)",
                    bot::bots_root().display()
                );
            } else {
                for b in &bots {
                    let name = b["name"].as_str().unwrap_or("?");
                    let purpose = b["purpose"].as_str().unwrap_or("");
                    let ws_n = b["workspaces"].as_array().map(Vec::len).unwrap_or(0);
                    let open_n = b["open_items"].as_u64().unwrap_or(0);
                    let needs_n = b["needs_you"].as_u64().unwrap_or(0);
                    let needs_tag = if needs_n > 0 {
                        format!(", {needs_n} needs-you")
                    } else {
                        String::new()
                    };
                    println!(
                        "  {name:<16} [repos: {ws_n}, items: {open_n}{needs_tag}] — {purpose}"
                    );
                }
            }
            Ok(0)
        }
        "create" | "new" => {
            let name = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .cloned()
                .or_else(|| flag_val("--name"))
                .ok_or("usage: twig bot create <name> [--purpose \"...\"] [--template steward|pr-review|release|research] [--model M] [--repo PATH]...")?;
            let purpose = flag_val("--purpose");
            let template = flag_val("--template");
            let model = flag_val("--model");
            let mut repos = Vec::new();
            for (idx, tok) in args.iter().enumerate() {
                if (tok == "--repo" || tok == "--worktree") && idx + 1 < args.len() {
                    repos.push(args[idx + 1].clone());
                }
            }
            let (home, rec) = bot::create_bot(
                &name,
                purpose.as_deref(),
                template.as_deref(),
                model.as_deref(),
                &repos,
            )?;
            if has_flag("--json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"home": home, "bot": rec})).unwrap_or_default()
                );
            } else {
                println!(
                    "created bot `{}` at {} (home chat sid: {})",
                    rec.name,
                    home.display(),
                    rec.home_sid
                );
            }
            Ok(0)
        }
        "show" | "info" => {
            let name = args.get(1).ok_or("usage: twig bot show <name> [--json]")?;
            let home = bot::bot_home_dir(name)?;
            let rec = bot::load_bot_record(&home)?;
            let soul = std::fs::read_to_string(home.join("SOUL.md")).unwrap_or_default();
            let mem = std::fs::read_to_string(home.join("MEMORY.md")).unwrap_or_default();
            let items = bot::load_bot_items(&home);
            if has_flag("--json") {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "home": home,
                        "bot": rec,
                        "soul": soul,
                        "memory": mem,
                        "items": items,
                    }))
                    .unwrap_or_default()
                );
            } else {
                println!("Bot: {} ({})", rec.name, home.display());
                println!("Home Chat SID: {} ({} total chats)", rec.home_sid, rec.chat_history.len());
                println!("\n--- SOUL.md ---\n{}", soul.trim());
                println!("\n--- MEMORY.md ---\n{}", mem.trim());
                println!(
                    "\n--- Owned Workshops ({}) ---",
                    rec.workspaces.len()
                );
                for ws in &rec.workspaces {
                    println!("  - {} -> {}", ws.label, ws.path);
                }
                println!("\n--- Items ({}) ---", items.len());
                for it in &items {
                    println!("  - #{} [{}] {}", it.id, it.status, it.title);
                }
            }
            Ok(0)
        }
        "chat" => {
            let name = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .ok_or("usage: twig bot chat <name> [--new] [--plain]")?;
            let home = bot::bot_home_dir(name)?;
            if !home.join("bot.json").is_file() {
                return Err(format!("unknown bot {name:?} (create via `twig bot create {name}`)"));
            }
            let sid = if has_flag("--new") {
                bot::rotate_home_chat(name)?
            } else {
                bot::load_bot_record(&home)?.home_sid
            };
            let rec = bot::load_bot_record(&home)?;
            if let Some(ref m) = rec.model {
                if std::env::var_os("TWIG_MODEL").is_none() {
                    std::env::set_var("TWIG_MODEL", m);
                }
            }
            crate::tui::chat(
                &home.display().to_string(),
                Some(&sid),
                has_flag("--plain"),
            )
            .map(|()| 0)
            .map_err(|e| e.to_string())
        }
        "ask" | "send" => {
            let name = args
                .get(1)
                .filter(|s| !s.starts_with('-'))
                .ok_or("usage: twig bot ask <name> \"<prompt>\" [--json]")?;
            let home = bot::bot_home_dir(name)?;
            let rec = bot::load_bot_record(&home)?;
            let prompt_tokens: Vec<String> = args
                .iter()
                .skip(2)
                .filter(|a| *a != "--json" && *a != "--events")
                .cloned()
                .collect();
            if prompt_tokens.is_empty() {
                return Err("usage: twig bot ask <name> \"<prompt>\" [--json]".into());
            }
            let mut exec_args = vec![
                "--repo".to_owned(),
                home.display().to_string(),
                "--resume".to_owned(),
                rec.home_sid,
            ];
            if let Some(m) = rec.model {
                exec_args.push("--model".to_owned());
                exec_args.push(m);
            }
            if has_flag("--json") {
                exec_args.push("--json".to_owned());
            }
            if has_flag("--events") {
                exec_args.push("--events".to_owned());
            }
            exec_args.push("--".to_owned());
            exec_args.extend(prompt_tokens);
            run_headless_exec(&exec_args)
        }
        "new-chat" => {
            let name = args.get(1).ok_or("usage: twig bot new-chat <name>")?;
            let sid = bot::rotate_home_chat(name)?;
            println!("started new Home Chat for `{name}`: {sid} (SOUL.md and MEMORY.md preserved)");
            Ok(0)
        }
        "takeover" | "attach" => {
            let name = args.get(1).ok_or("usage: twig bot takeover <bot> <repo_path> [--goal \"...\"]")?;
            let repo = args.get(2).ok_or("usage: twig bot takeover <bot> <repo_path> [--goal \"...\"]")?;
            let goal = flag_val("--goal");
            let ws = bot::takeover_workspace(name, repo, goal.as_deref())?;
            println!("attached `{}` ({}) to bot `{name}`", ws.label, ws.path);
            Ok(0)
        }
        "release" | "detach" => {
            let name = args.get(1).ok_or("usage: twig bot release <bot> <label_or_path>")?;
            let sel = args.get(2).ok_or("usage: twig bot release <bot> <label_or_path>")?;
            let removed = bot::release_workspace(name, sel)?;
            println!("released={removed} ({sel}) from bot `{name}`");
            Ok(0)
        }
        "memory" => {
            let name = args.get(1).ok_or("usage: twig bot memory <bot> <list|add|forget> [text]")?;
            let home = bot::bot_home_dir(name)?;
            let op = args.get(2).map(String::as_str).unwrap_or("list");
            match op {
                "list" => {
                    print!("{}", std::fs::read_to_string(home.join("MEMORY.md")).unwrap_or_default());
                    Ok(0)
                }
                "add" => {
                    let fact = args[3..].join(" ");
                    let line = bot::add_bot_memory(&home, &fact)?;
                    println!("{line}");
                    Ok(0)
                }
                "forget" => {
                    let q = args[3..].join(" ");
                    let n = bot::forget_bot_memory(&home, &q)?;
                    println!("removed {n} line(s) from MEMORY.md (archived to memory/archive.md)");
                    Ok(0)
                }
                _ => Err("usage: twig bot memory <bot> <list|add|forget> [text]".into()),
            }
        }
        "item" | "items" => {
            let name = args.get(1).ok_or("usage: twig bot item <bot> <list|add|done> ...")?;
            let home = bot::bot_home_dir(name)?;
            let op = args.get(2).map(String::as_str).unwrap_or("list");
            match op {
                "list" => {
                    let (out, _) = bot::invoke_bot_tool(
                        &home,
                        None,
                        &json!({"action": "item_list", "all": has_flag("--all")}),
                    );
                    println!("{out}");
                    Ok(0)
                }
                "add" => {
                    let title = flag_val("--title").unwrap_or_else(|| args[3..].join(" "));
                    let (out, code) = bot::invoke_bot_tool(
                        &home,
                        None,
                        &json!({
                            "action": "item_add",
                            "title": title,
                            "done_means": flag_val("--done-means").unwrap_or_default(),
                            "repo": flag_val("--repo"),
                        }),
                    );
                    println!("{out}");
                    Ok(code)
                }
                "done" => {
                    let id: u64 = args
                        .get(3)
                        .and_then(|s| s.trim_start_matches('#').parse().ok())
                        .ok_or("usage: twig bot item <bot> done <id>")?;
                    let (out, code) =
                        bot::invoke_bot_tool(&home, None, &json!({"action": "item_done", "id": id}));
                    println!("{out}");
                    Ok(code)
                }
                _ => Err("usage: twig bot item <bot> <list|add|done>".into()),
            }
        }
        "import-orca" => {
            let src_arg = args
                .get(1)
                .ok_or("usage: twig bot import-orca <orca_bot_name_or_dir> [--name <target_name>]")?;
            let direct = PathBuf::from(src_arg);
            let src_dir = if direct.is_dir() {
                direct
            } else {
                paths::home().join(".orca").join("bots").join(src_arg)
            };
            let custom = flag_val("--name");
            let (home, rec) = bot::import_orca_bot(&src_dir, custom.as_deref())?;
            println!(
                "imported Orca bot `{}` into {} (SOUL.md + secret-scrubbed MEMORY.md)",
                rec.name,
                home.display()
            );
            Ok(0)
        }
        _ => Err(
            "usage: twig bot <list|create|show|chat|ask|new-chat|takeover|release|memory|item|import-orca>"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verify::{record, Case};

    #[test]
    fn verify_cli_rejects_malformed_or_unmeasured_min_branch_and_enforces_supplied_coverage() {
        let jpath = std::env::temp_dir().join(format!(
            "twig-cli-verify-{}-{}.jsonl",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        record(
            &jpath,
            &[Case {
                input: json!({"a": 1}),
                output: Some(json!({"a": 1})),
                error: None,
            }],
        )
        .unwrap();
        let j = jpath.display().to_string();
        let vec_args = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();

        assert_eq!(run_verify_cli(&vec_args(&["--min-branch", "nonsense", &j, "cat"])), 2);
        assert_eq!(run_verify_cli(&vec_args(&["--min-branch", "1.5", &j, "cat"])), 2);
        assert_eq!(run_verify_cli(&vec_args(&["--min-branch", &j, "cat"])), 2);
        assert_eq!(
            run_verify_cli(&vec_args(&["--min-branch", "0.9", &j, "cat"])),
            2,
            "--min-branch > 0 without --branch-coverage must fail closed"
        );
        assert_eq!(
            run_verify_cli(&vec_args(&[
                "--min-branch",
                "0.9",
                "--branch-coverage",
                "0.75",
                &j,
                "cat"
            ])),
            1
        );
        assert_eq!(
            run_verify_cli(&vec_args(&[
                "--min-branch",
                "0.9",
                "--branch-coverage",
                "0.95",
                &j,
                "cat"
            ])),
            0
        );
        let _ = std::fs::remove_file(jpath);
    }

    #[test]
    fn context_file_bridge_extracts_line_slices_and_enforces_confinement() {
        let base = std::env::temp_dir().join(format!(
            "twig-ctxfile-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/demo.rs"), "line1\nline2\nline3\nline4\n").unwrap();
        std::fs::write(repo.join(".env"), "SECRET=1\n").unwrap();
        std::fs::write(base.join("outside.txt"), "nope\n").unwrap();

        let s1 = resolve_context_file_snippet(&repo, "src/demo.rs:2-3").expect("slice");
        assert!(s1.contains("[IDE Selection: src/demo.rs:L2-L3]"));
        assert!(s1.contains("2 | line2"));
        assert!(s1.contains("3 | line3"));
        assert!(!s1.contains("line4"));

        let abs_uri = format!("file://{}#L2-L2", repo.join("src/demo.rs").display());
        let s2 = resolve_context_file_snippet(&repo, &abs_uri).expect("file uri");
        assert!(s2.contains("2 | line2"));

        assert!(resolve_context_file_snippet(&repo, "../outside.txt").is_err());
        assert!(resolve_context_file_snippet(&repo, ".env").is_err());

        let _ = std::fs::remove_dir_all(&base);
    }
}
