//! Multi-agent engineering workflows built on `Daemon`, `SubagentPool`, and `Provider`:
//! - `/goal` autonomous closed-loop execution with `todo` tracking & blocker-gated review
//! - `/diff` & `/review [--fix]` independent fresh-context two-tier review (`blockers` vs `suggestions`)
//! - `/walkthrough` intent-grouped diff explanation
//! - `/dual-plan` blind parallel `plan` × `advisor` investigation and synthesis
//! - `/evolve` negative-control guard-first ratchet prompt

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use super::subagent::{diff_touches_sensitive_paths, Role, SubagentConfig, SubagentPool};
use super::Daemon;
use crate::config::HarnessConfig;
use crate::llm::{cli, Llm, Provider};

/// Prompt sent by `/evolve` for negative-control guard-first ratchet + bounded memory distillation.
pub const EVOLVE_PROMPT: &str = "\
Reflect on this session's friction, repeated errors, tool papercuts, or repo-specific conventions you discovered. \
Apply a strict Guard-First Ratchet with Negative-Control Sensitivity: \
(1) First check whether the lesson can be enforced mechanically via a unit test, architectural test, lint, or `post_edit_check` in `.twig/project.json` — prefer executable guards over prose! \
(2) Prove Sensitivity (Negative Control): any proposed guard or regression test MUST demonstrably fail against the known/planted violation and pass on the clean state (never propose tautological always-green checks). \
(3) Only distill non-automatable conventions into `.twig/preferences.md` (strictly keep total `.twig/preferences.md` <= 2,400 chars by merging/pruning stale bullets rather than appending endlessly) or a focused skill under `.twig/skills/<name>/SKILL.md` (<500 lines). \
Do NOT modify files yet — present ONE concise unified diff proposal with rationale and negative-control proof for human review.";

/// Build the autonomous closed-loop execution prompt for `/goal <objective>`.
pub fn build_goal_prompt(goal: &str) -> String {
    format!(
        "[Autonomous Closed-Loop Goal Execution]\n\
         Objective: {goal}\n\n\
         Execution Contract:\n\
         1. Ground in Reality First: inspect real modules, callers, and tests (`outline`, `grep`, `read`) before editing.\n\
         2. Live Checklist: maintain a concise `todo` plan (`3..=8` verifiable waves/steps) and update status as each step completes.\n\
         3. Entropy-Reducing Implementation: preserve Single Source of Truth, Canonical Implementation, and Deep Modules; when introducing a replacement, migrate existing callers and delete superseded dead code in the same wave.\n\
         4. Prove Sensitivity & Verify: run the project's lint/test checks after each wave, and ensure new guards/tests fail on the buggy/violating state.\n\
         5. No Premature Pauses: continue autonomously through all safe, unambiguous steps until the objective converges; pause ONLY if blocked on a destructive operation, missing credential, or genuine product/contract decision."
    )
}

/// Build the epistemic clean-room specification prompt for `/study <target>`.
pub fn build_study_prompt(goal: &str) -> String {
    format!(
        "[Clean-Room Study & SPEC Extraction]\n\
         Target: {goal}\n\
         Inspect observable behavior, structure (`read` headers/hexdump/.har, `outline` xrefs/deps), or run safe black-box probes without fabricating unseen internals. \
         Produce a structured specification separating `[Observed]`, `[Derived]`, `[Inferred]`, and `[Unknown / Limitation]`, followed by concrete acceptance test cases ready for `/go`."
    )
}

/// Collect working-tree diff (or staged diff if unstaged is empty) for `/diff`, `/review`, and `/walkthrough`.
pub fn run_git_diff(repo: &str) -> Result<String, String> {
    let out = Command::new("git")
        .args(["-C", repo, "diff"])
        .output()
        .map_err(|e| format!("git diff: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !text.trim().is_empty() {
        return Ok(text);
    }
    let staged = Command::new("git")
        .args(["-C", repo, "diff", "--cached"])
        .output()
        .map_err(|e| format!("git diff --cached: {e}"))?;
    Ok(String::from_utf8_lossy(&staged.stdout).into_owned())
}

/// Invoke `twig review <repo> <diff>` as an independent fresh read-only reviewer for `/review [--fix]`.
/// Returns `(formatted_markdown, blocker_repair_prompt)` where `blocker_repair_prompt` is `Some(...)`
/// ONLY when concrete `blockers` exist (`suggestions` never trigger a repair turn).
pub fn run_independent_review(repo: &str) -> Result<(String, Option<String>), String> {
    let diff = run_git_diff(repo)?;
    if diff.trim().is_empty() {
        return Err("no unstaged or staged git changes to review".into());
    }
    let sensitive = diff_touches_sensitive_paths(&diff);
    let raw = invoke_review_subprocess(repo, &diff)?;
    Ok(parse_review_output(&raw, sensitive))
}

fn invoke_review_subprocess(repo: &str, diff: &str) -> Result<String, String> {
    let diff_path = std::env::temp_dir().join(format!("twig-review-{}.diff", std::process::id()));
    std::fs::write(&diff_path, diff).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = Command::new(exe)
        .arg("review")
        .arg(repo)
        .arg(&diff_path)
        .output()
        .map_err(|e| format!("spawn twig review: {e}"))?;
    let _ = std::fs::remove_file(&diff_path);
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        return Err(if !err.is_empty() { err } else { stdout });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn format_blocker_bullets(blockers: &[Value]) -> Vec<String> {
    blockers
        .iter()
        .filter_map(|b| {
            let file = b["file"].as_str().unwrap_or("?").trim();
            let trigger = b["trigger"].as_str().unwrap_or("-").trim();
            let issue = b["issue"]
                .as_str()
                .or_else(|| b["note"].as_str())
                .unwrap_or("")
                .trim();
            (!issue.is_empty()).then(|| format!("- **`{file}`** (trigger: `{trigger}`): {issue}"))
        })
        .collect()
}

fn format_suggestion_bullets(suggestions: &[Value]) -> Vec<String> {
    suggestions
        .iter()
        .filter_map(|s| {
            let file = s["file"].as_str().unwrap_or("?").trim();
            let note = s["note"]
                .as_str()
                .or_else(|| s["issue"].as_str())
                .unwrap_or("")
                .trim();
            (!note.is_empty()).then(|| format!("- `{file}`: {note}"))
        })
        .collect()
}

fn build_blocker_repair_prompt(blocker_lines: &[String]) -> Option<String> {
    if blocker_lines.is_empty() {
        return None;
    }
    Some(format!(
        "[Evidence-Gated Review Repair]\n\
         Independent review reported {} concrete blocker(s) in the current diff (non-blocking suggestions were intentionally excluded):\n\
         {}\n\n\
         Fix ONLY these reproducible blockers with minimal root-cause edits, run the relevant test/lint suite to verify, and avoid speculative style churn.",
        blocker_lines.len(),
        blocker_lines.join("\n")
    ))
}

fn parse_review_output(raw: &str, sensitive: bool) -> (String, Option<String>) {
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return (raw.to_owned(), None);
    };
    let approved = v.get("approved").and_then(Value::as_bool);
    let summary = v
        .get("review_summary")
        .and_then(Value::as_str)
        .or_else(|| v.pointer("/result/text").and_then(Value::as_str))
        .unwrap_or("review completed");
    let blockers = v
        .get("blockers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let suggestions = v
        .get("suggestions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let blocker_lines = format_blocker_bullets(blockers);
    let suggestion_lines = format_suggestion_bullets(suggestions);
    let verdict = match (approved, blocker_lines.is_empty()) {
        (Some(true), true) | (None, true) => "**APPROVED** (0 blockers)",
        _ if !blocker_lines.is_empty() => "**CHANGES REQUESTED**",
        _ => "**REVIEW COMPLETED**",
    };
    let effort_tag = if sensitive {
        " · effort escalated to `xhigh` (sensitive paths touched)"
    } else {
        " · effort `high`"
    };
    let mut md = format!("### Independent Review: {verdict}{effort_tag}\n\n{summary}\n");
    if !blocker_lines.is_empty() {
        md.push_str("\n#### Blockers (must fix)\n");
        md.push_str(&blocker_lines.join("\n"));
        md.push('\n');
    }
    if !suggestion_lines.is_empty() {
        md.push_str("\n#### Suggestions (non-blocking)\n");
        md.push_str(&suggestion_lines.join("\n"));
        md.push('\n');
    }
    let repair_prompt = build_blocker_repair_prompt(&blocker_lines);
    (md, repair_prompt)
}

fn collect_repo_brief_context(repo: &str) -> String {
    let mut ctx = String::new();
    for doc in ["AGENTS.md", "CLAUDE.md", ".twig/preferences.md"] {
        let p = Path::new(repo).join(doc);
        if let Ok(body) = std::fs::read_to_string(p) {
            let clipped: String = body.chars().take(4_000).collect();
            ctx.push_str(&format!("## {doc}\n{clipped}\n\n"));
            if doc == "AGENTS.md" {
                break;
            }
        }
    }
    if let Ok(out) = Command::new("git").args(["-C", repo, "ls-files"]).output() {
        if out.status.success() {
            let files: Vec<&str> = std::str::from_utf8(&out.stdout)
                .unwrap_or("")
                .lines()
                .take(180)
                .collect();
            ctx.push_str(&format!("## Tracked files (sample)\n{}\n", files.join("\n")));
        }
    }
    ctx
}

/// Build the interactive design-alignment interview prompt for `/grill <idea>`.
pub fn build_grill_prompt(idea: &str) -> String {
    format!(
        "[Interactive Design Grill & Plan Alignment]\n\
         Raw Idea: {idea}\n\n\
         Workflow:\n\
         1. Restate what you understand the goal and boundaries to be in 2-3 plain sentences.\n\
         2. Use `outline`, `grep`, and `read` (read-only) to inspect real files, types, and existing patterns.\n\
         3. Call `ask_user` with 1..3 focused multiple-choice questions covering the highest-leverage product or architectural trade-offs (do NOT edit code yet).\n\
         4. Once the user answers, publish a concrete executable plan via `artifact(action=\"create\", kind=\"plan\", request_feedback=true, title=..., content=...)`."
    )
}

/// Build the parallel isolated-worktree prototype comparison prompt for `/prototype <goal>`.
pub fn build_prototype_prompt(goal: &str) -> String {
    format!(
        "[Parallel Isolated-Worktree Prototypes]\n\
         Goal: {goal}\n\n\
         Workflow:\n\
         1. Briefly inspect the target module (`outline` / `read`) to identify two genuinely distinct, minimal implementation approaches (Approach A: simplest/stdlib-first vs Approach B: alternative trade-off).\n\
         2. In ONE single turn, launch TWO parallel `subagent(role=\"code\", slice=..., task=...)` calls so each builds and tests its prototype inside its own isolated Git worktree without touching the main checkout.\n\
         3. Compare diff size, test results, latency/complexity trade-offs, and `patch_artifact` refs in a concise table, then call `ask_user` so the user can pick which prototype to apply."
    )
}

/// Rewrite a rough user draft into a concrete 4-element `pstack` prompt (`✦ Sharpen`)
/// grounded in real repository paths, domain vocabulary, and verifiable pass/fail criteria.
pub fn sharpen_draft(repo: &str, draft: &str) -> Result<String, String> {
    let trimmed = draft.trim();
    if trimmed.is_empty() {
        return Err("enter a rough prompt draft first".into());
    }
    let context = collect_repo_brief_context(repo);
    let provider = Provider::new();
    let model = provider.roles().get("plan").to_owned();
    let reply = provider.complete(
        &model,
        "You are a prompt sharpener for a coding agent. Rewrite the user's rough draft into a crisp, high-signal engineering prompt (under 180 words, same human language as the user's draft) containing four concrete elements: (1) Exact Objective & Domain Terms, (2) Real Candidate Files/Modules from the repo overview, (3) Scope Boundaries / Non-Goals, and (4) Concrete Verification Command / Pass Criteria. Output ONLY the rewritten prompt text with no surrounding commentary or fences.",
        &[json!({
            "role": "user",
            "content": format!("Repository context:\n{context}\n\nRough draft:\n{trimmed}")
        })],
        None,
    )?;
    let out = reply.text.trim().to_owned();
    if out.is_empty() {
        Err("model returned an empty rewrite".into())
    } else {
        Ok(out)
    }
}

/// Generate a concise, logical human-readable walkthrough of the current `git diff` (`/walkthrough`),
/// surfacing hidden micro-decisions, invariant blind spots, and comprehension self-check questions.
pub fn run_walkthrough(repo: &str) -> Result<String, String> {
    let diff = run_git_diff(repo)?;
    if diff.trim().is_empty() {
        return Err("working tree clean — no diff to explain".into());
    }
    let clipped_diff: String = diff.chars().take(36_000).collect();
    let provider = Provider::new();
    let model = provider.roles().get("plan").to_owned();
    let reply = provider.complete(
        &model,
        "You are a senior staff engineer producing an anti-cognitive-debt change walkthrough. Structure Markdown into four sections: (1) Logical Intent Walkthrough (grouped by intent, not file alphabet), (2) Hidden Micro-Decisions & Default Assumptions, (3) Invariant Counterexamples & Test Blind Spots, and (4) 3 Comprehension Check Questions (with answers inside `<details>`).",
        &[json!({
            "role": "user",
            "content": format!("Produce a clear Markdown walkthrough of this git diff:\n\n```diff\n{clipped_diff}\n```")
        })],
        None,
    )?;
    Ok(reply.text)
}

/// Generate and persist an interactive HTML Walkthrough + 3-Question Comprehension Quiz Artifact
/// (`Verify & Quiz` in the Web Diff Dock / `/walkthrough`), returning the saved artifact metadata.
pub fn run_walkthrough_artifact(repo: &str, sid: Option<&str>) -> Result<Value, String> {
    let diff = run_git_diff(repo)?;
    if diff.trim().is_empty() {
        return Err("working tree clean — no diff to verify or explain".into());
    }
    let clipped_diff: String = diff.chars().take(36_000).collect();
    let provider = Provider::new();
    let model = provider.roles().get("plan").to_owned();
    let reply = provider.complete(
        &model,
        "Analyze the git diff in a fresh context and return ONLY valid JSON (no markdown fences) with exact keys: \
         {\"title\": string, \"summary\": string, \
          \"intents\": [{\"heading\": string, \"files\": [string], \"explanation\": string}], \
          \"decisions\": [{\"decision\": string, \"assumption\": string, \"risk\": string}], \
          \"blind_spots\": [{\"invariant\": string, \"counterexample\": string}], \
          \"quiz\": [{\"q\": string, \"options\": [string, string, string], \"answer\": 0|1|2, \"why\": string}]}. \
         Match the human language of comments/commits if obvious, otherwise concise English.",
        &[json!({
            "role": "user",
            "content": format!("Git diff to analyze:\n\n{clipped_diff}")
        })],
        None,
    )?;
    let parsed = extract_json_object(&reply.text);
    let title = parsed
        .as_ref()
        .and_then(|v| v["title"].as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Diff Verification & Comprehension Quiz")
        .to_owned();
    let html = render_walkthrough_quiz_html(&title, parsed.as_ref(), &reply.text);
    super::tools::artifact::web_dispatch(
        "save",
        &json!({
            "title": title,
            "kind": "html",
            "label": "walkthrough-quiz",
            "content": html,
            "sid": sid,
            "worktree": repo,
        }),
        None,
    )
}

fn extract_json_object(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.is_object() {
            return Some(v);
        }
    }
    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;
    if end < start {
        return None;
    }
    serde_json::from_str::<Value>(&trimmed[start..=end])
        .ok()
        .filter(Value::is_object)
}

fn esc_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn render_walkthrough_quiz_html(title: &str, data: Option<&Value>, fallback_md: &str) -> String {
    let payload_json = data
        .cloned()
        .unwrap_or_else(|| json!({"summary": fallback_md, "intents": [], "decisions": [], "blind_spots": [], "quiz": []}))
        .to_string()
        .replace("</", "<\\/");
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{}</title>
<style>
:root{{color-scheme:dark light;--bg:#111318;--card:#181b22;--bd:rgba(255,255,255,.1);--fg:#e6e8ee;--mu:#949bb0;--ac:#10b981;--am:#f59e0b;--er:#ef4444;font-family:system-ui,-apple-system,sans-serif}}
@media(prefers-color-scheme:light){{:root{{--bg:#f8f9fb;--card:#fff;--bd:rgba(0,0,0,.1);--fg:#16181d;--mu:#5c6478}}}}
body{{margin:0;padding:22px;background:var(--bg);color:var(--fg);line-height:1.55;font-size:13.5px}}
h1{{font-size:18px;margin:0 0 6px}}h2{{font-size:13px;text-transform:uppercase;letter-spacing:.06em;color:var(--mu);margin:20px 0 8px}}
.sub{{color:var(--mu);margin-bottom:16px}}.card{{background:var(--card);border:1px solid var(--bd);border-radius:10px;padding:12px 14px;margin-bottom:10px}}
.pill{{display:inline-block;font-family:ui-monospace,monospace;font-size:11px;padding:1px 6px;border-radius:5px;border:1px solid var(--bd);margin:2px 4px 2px 0;color:var(--mu)}}
.opt{{display:block;width:100%;text-align:left;margin-top:6px;padding:8px 10px;border-radius:7px;border:1px solid var(--bd);background:transparent;color:var(--fg);cursor:pointer;font-size:13px}}
.opt:hover{{border-color:var(--ac)}}.opt.ok{{border-color:var(--ac);background:rgba(16,185,129,.14)}}.opt.bad{{border-color:var(--er);background:rgba(239,68,68,.14)}}
.why{{margin-top:7px;font-size:12px;color:var(--mu);display:none}}.btn{{padding:5px 10px;border-radius:6px;border:1px solid var(--bd);background:transparent;color:var(--fg);cursor:pointer;font-size:11.5px;float:right}}
pre{{white-space:pre-wrap;font-family:ui-monospace,monospace;font-size:12px}}
</style></head><body>
<h1>{}</h1><div id="root"></div>
<script>
const D = {payload_json};
const esc = s => String(s||'').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
const root = document.getElementById('root');
let h = `<div class="sub">${{esc(D.summary||'')}}</div>`;
if ((D.intents||[]).length) {{
  h += `<h2>1. Logical Intent Walkthrough</h2>` + D.intents.map(x => `<div class="card"><b>${{esc(x.heading)}}</b><div>${{(x.files||[]).map(f=>`<span class="pill">${{esc(f)}}</span>`).join('')}}</div><div style="margin-top:6px">${{esc(x.explanation)}}</div></div>`).join('');
}}
if ((D.decisions||[]).length) {{
  h += `<h2>2. Hidden Micro-Decisions & Assumptions</h2>` + D.decisions.map((x,i) => `<div class="card"><button class="btn" onclick="flag(${{i}})">Ask Agent</button><b>${{esc(x.decision)}}</b><div style="margin-top:4px;color:var(--mu)">Assumption: ${{esc(x.assumption)}} | Risk: ${{esc(x.risk)}}</div></div>`).join('');
}}
if ((D.blind_spots||[]).length) {{
  h += `<h2>3. Invariant Counterexamples & Blind Spots</h2>` + D.blind_spots.map(x => `<div class="card"><b>${{esc(x.invariant)}}</b><div style="margin-top:4px;color:var(--am)">Counterexample: ${{esc(x.counterexample)}}</div></div>`).join('');
}}
if ((D.quiz||[]).length) {{
  h += `<h2>4. Comprehension Check (<span id="sc">0</span>/${{D.quiz.length}})</h2>` + D.quiz.map((q,qi) => `<div class="card" id="q${{qi}}"><b>Q${{qi+1}}. ${{esc(q.q)}}</b>` + (q.options||[]).map((o,oi) => `<button class="opt" onclick="ans(${{qi}},${{oi}})">${{esc(o)}}</button>`).join('') + `<div class="why" id="w${{qi}}">${{esc(q.why)}}</div></div>`).join('');
}} else if (!D.intents || !D.intents.length) {{
  h += `<div class="card"><pre>${{esc(D.summary||'')}}</pre></div>`;
}}
root.innerHTML = h;
const solved = new Set();
window.ans = (qi, oi) => {{
  const q = D.quiz[qi]; if (!q) return;
  const btns = document.querySelectorAll(`#q${{qi}} .opt`);
  btns.forEach((b, idx) => {{ b.classList.toggle('ok', idx === q.answer); if (idx === oi && oi !== q.answer) b.classList.add('bad'); }});
  document.getElementById(`w${{qi}}`).style.display = 'block';
  if (oi === q.answer) solved.add(qi);
  const sc = document.getElementById('sc'); if (sc) sc.textContent = solved.size;
}};
window.flag = (i) => {{
  const d = (D.decisions||[])[i];
  if (d && window.twig && window.twig.comment) window.twig.comment(`Verify this micro-decision & assumption: ${{d.decision}} (${{d.assumption}})`, d.decision);
}};
</script></body></html>"#,
        esc_html(title),
        esc_html(title)
    )
}

fn run_readonly_planning_agent(
    repo: &str,
    role: &str,
    model: &str,
    prompt: &str,
) -> Result<String, String> {
    if cli::is_cli_model(model) {
        let cfg = SubagentConfig {
            concurrency: 2,
            timeout: Duration::from_secs(180),
            ..SubagentConfig::for_repo(repo).map_err(|e| e.to_string())?
        };
        let pool = SubagentPool::new(cfg).map_err(|e| e.to_string())?;
        let res = pool
            .run_with_options(Role::Advisor, prompt, Some(model), Some("high"))
            .map_err(|e| e.to_string())?;
        let text = res
            .result
            .as_ref()
            .and_then(|r| r["text"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or(res.output);
        return Ok(text);
    }

    let (mut cfg, _) = HarnessConfig::resolve()?;
    cfg.max_turns = 8;
    let provider = Provider::new();
    let scratch = std::env::temp_dir().join(format!(
        "twig-dualplan-{}-{}-{}",
        role,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let res = (|| -> Result<String, String> {
        let mut daemon = Daemon::new(&provider, repo, &scratch, "plan", &cfg)?;
        daemon.dispatch("mode.set", &json!({"plan": true}), &mut |_| {})?;
        daemon.dispatch("model.set", &json!({"model": model}), &mut |_| {})?;
        let out = daemon.dispatch("turn", &json!({"input": prompt, "role": role}), &mut |_| {})?;
        Ok(out["text"].as_str().unwrap_or("").to_owned())
    })();
    let _ = std::fs::remove_dir_all(&scratch);
    res
}

fn synthesize_dual_plans(
    provider: &Provider,
    goal: &str,
    plan_model: &str,
    advisor_model: &str,
    plan_a: &str,
    plan_b: &str,
) -> Result<String, String> {
    if cli::is_cli_model(plan_model) {
        return Ok(format!(
            "*Dual-Plan (`plan`: `{plan_model}` × `advisor`: `{advisor_model}`)*\n\n### Plan A (`{plan_model}`)\n{plan_a}\n\n### Plan B (`{advisor_model}`)\n{plan_b}"
        ));
    }
    let synth = provider.complete(
        plan_model,
        "Synthesize two independent blind code-verified engineering plans into one actionable brief using four sections: 1) Shared Consensus, 2) Adopted Advisor Insights, 3) Filtered Over-engineering / Hallucinations, 4) Open Decisions & Step-by-Step Plan.",
        &[json!({
            "role": "user",
            "content": format!(
                "Original Goal: {goal}\n\n--- Plan A (`{plan_model}`) ---\n{plan_a}\n\n--- Plan B (`{advisor_model}`) ---\n{plan_b}"
            )
        })],
        None,
    )?;
    Ok(format!(
        "*Dual-Plan (`plan`: `{plan_model}` × `advisor`: `{advisor_model}`)*\n\n{}",
        synth.text
    ))
}

/// Run blind independent tool-driven dual-model planning (`plan` + `advisor`) on the raw user goal,
/// then synthesize a concrete comparison & decision brief (`/dual-plan`).
pub fn run_dual_plan(repo: &str, goal: &str) -> Result<String, String> {
    let context = collect_repo_brief_context(repo);
    let provider = Provider::new();
    let plan_model = provider.roles().get("plan").to_owned();
    let advisor_model = provider.roles().get("advisor").to_owned();

    let prompt_a = format!(
        "[Primary Planner — Read-Only Investigation]\n\
         Use `outline`, `grep`, `glob`, and `read` to verify real file paths, structs, and signatures before writing your plan.\n\
         Repository overview:\n{context}\n\nGoal:\n{goal}\n\n\
         Produce a grounded implementation plan: exact files/functions to modify, invariants, edge cases, and verification steps."
    );
    let prompt_b = format!(
        "[Independent Oracle/Advisor — Blind Read-Only Investigation]\n\
         Independently inspect relevant files with `outline`, `grep`, `glob`, and `read`. Call out architectural traps, security/concurrency hazards, and simpler alternatives.\n\
         Repository overview:\n{context}\n\nGoal:\n{goal}\n\n\
         Produce a grounded independent design and risk analysis."
    );

    let (res_a, res_b) = std::thread::scope(|s| {
        let pm = plan_model.as_str();
        let am = advisor_model.as_str();
        let pa = prompt_a.as_str();
        let pb = prompt_b.as_str();
        let ha = s.spawn(move || run_readonly_planning_agent(repo, "plan", pm, pa));
        let hb = s.spawn(move || run_readonly_planning_agent(repo, "advisor", am, pb));
        (
            ha.join().unwrap_or_else(|_| Err("planner panicked".into())),
            hb.join().unwrap_or_else(|_| Err("advisor panicked".into())),
        )
    });
    let plan_a = res_a?;
    let plan_b = res_b?;
    synthesize_dual_plans(&provider, goal, &plan_model, &advisor_model, &plan_a, &plan_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_parser_gates_repair_strictly_on_blockers_ignoring_suggestions() {
        let clean_with_nits = json!({
            "approved": true,
            "review_summary": "Solid fix.",
            "blockers": [],
            "suggestions": [{"file": "src/lib.rs", "note": "Consider renaming x to count"}]
        })
        .to_string();
        let (md_ok, repair_ok) = parse_review_output(&clean_with_nits, false);
        assert!(md_ok.contains("**APPROVED** (0 blockers)"));
        assert!(md_ok.contains("Consider renaming x to count"));
        assert!(
            repair_ok.is_none(),
            "non-blocking suggestions must never trigger a repair loop"
        );

        let with_blocker = json!({
            "approved": false,
            "review_summary": "Panic on empty slice.",
            "blockers": [{
                "file": "src/parser.rs",
                "trigger": "parse(\"\")",
                "issue": "index 0 out of bounds"
            }],
            "suggestions": [{"file": "src/parser.rs", "note": "Nit: add doc comment"}]
        })
        .to_string();
        let (md_fail, repair_fail) = parse_review_output(&with_blocker, true);
        assert!(md_fail.contains("**CHANGES REQUESTED**"));
        assert!(md_fail.contains("`xhigh`"));
        let prompt = repair_fail.expect("concrete blocker must produce repair prompt");
        assert!(prompt.contains("src/parser.rs") && prompt.contains("parse(\"\")"));
        assert!(
            !prompt.contains("Nit: add doc comment"),
            "repair prompt must exclude non-blocking suggestions"
        );

        let goal = build_goal_prompt("Eliminate duplicate session parsers");
        assert!(goal.contains("todo") && goal.contains("Single Source of Truth"));
        assert!(EVOLVE_PROMPT.contains("Negative-Control Sensitivity"));
    }
}
