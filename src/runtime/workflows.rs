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

/// Build `/evolve [papercut_id]` prompt enriched with recorded `.twig/memories.jsonl` papercuts.
pub fn build_evolve_prompt(worktree: &Path, focus_id: Option<&str>) -> String {
    let items = super::tools::memory::list_papercuts_for_evolve(worktree, focus_id);
    if items.is_empty() {
        return EVOLVE_PROMPT.to_owned();
    }
    let bullets: Vec<String> = items
        .into_iter()
        .map(|(id, c)| format!("- (`{id}`) {c}"))
        .collect();
    format!(
        "{EVOLVE_PROMPT}\n\n[Recorded Session Papercuts to Eliminate]\n{}\n\
         Anti-Bloat Guardrails (GUARD / EfficientSkill):\n\
         - Prefer tightening/merging an existing rule or mechanical test over adding a new rule file.\n\
         - Include one concrete positive trigger and one negative-control boundary so rules never over-fire.\n\
         - Note resolved papercut IDs so they can be retired via `memory(action=\"forget\", id=\"...\")` (or superseded via `supersedes`).",
        bullets.join("\n")
    )
}

fn sanitize_topic_slug(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() { "study-notes".into() } else { s }
}

/// Build the autonomous closed-loop execution prompt for `/goal <objective>`.
pub fn build_goal_prompt(goal: &str) -> String {
    format!(
        "[Autonomous Closed-Loop Goal Execution]\n\
         Objective: {goal}\n\n\
         Execution Contract:\n\
         1. Ground in Reality First: inspect real modules, callers, and tests (`outline`, `grep`, `read`) before editing.\n\
         2. Live Checklist & Verifiable Features: maintain a concise `todo` plan (`3..=8` waves); for multi-feature work, initialize `.twig/features.json` entries with `\"passed\": false` and concrete `verify_cmd` commands (twig flips `passed` to `true` automatically when `verify_cmd` exits 0).\n\
         3. Entropy-Reducing Implementation: preserve Single Source of Truth, Canonical Implementation, and Deep Modules; when introducing a replacement, migrate existing callers and delete superseded dead code in the same wave.\n\
         4. Prove Sensitivity & Verify: run the project's lint/test checks after each wave, and ensure new guards/tests fail on the buggy/violating state.\n\
         5. No Premature Pauses: continue autonomously through all safe, unambiguous steps until the objective converges; pause ONLY if blocked on a destructive operation, missing credential, or genuine product/contract decision."
    )
}

/// Build the epistemic clean-room specification & verified `.twig/wiki/` compiler prompt for `/study <target>`.
pub fn build_study_prompt(goal: &str) -> String {
    let slug = sanitize_topic_slug(goal);
    format!(
        "[Clean-Room Study & Citation-Verified Wiki Compilation]\n\
         Target: {goal}\n\
         1. Inspect observable behavior and structure (`outline`, `grep`, `read`) without fabricating unseen internals.\n\
         2. Persist a reusable topic reference to `.twig/wiki/{slug}.md` citing exact `[path](path#Lstart-Lend)` or `` `path:start-end` `` anchors (twig deterministically verifies every citation on write and protects any existing `## Human Notes` section).\n\
         3. Separate `[Observed]`, `[Derived]`, `[Inferred]`, and `[Unknown / Limitation]`, followed by concrete acceptance test cases ready for `/go`."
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
    let risk = super::steward::classify_diff_risk(&diff);
    let repo_path = Path::new(repo);
    let (round, cap_exceeded, conv_ctx) =
        super::steward::prepare_review_convergence_context(repo_path, &diff);
    let raw = if risk.tier == "high" {
        let sec_ctx = format!(
            "{conv_ctx}\n[Dual-Hunter Security & Confinement Pass]: Focus strictly on auth, secret exposure, path traversal, sandbox/isolation boundaries, injection, and supply-chain risks."
        );
        let (r_logic, r_sec) = std::thread::scope(|s| {
            let h1 = s.spawn(|| invoke_review_subprocess(repo, &diff, &conv_ctx));
            let h2 = s.spawn(|| invoke_review_subprocess(repo, &diff, &sec_ctx));
            (
                h1.join().unwrap_or_else(|_| Err("logic hunter panicked".into())),
                h2.join().unwrap_or_else(|_| Err("security hunter panicked".into())),
            )
        });
        match (r_logic, r_sec) {
            (Ok(a), Ok(b)) => merge_dual_hunter_json(&a, &b, &diff),
            (Ok(a), Err(_)) | (Err(_), Ok(a)) => a,
            (Err(e), Err(_)) => return Err(e),
        }
    } else {
        invoke_review_subprocess(repo, &diff, &conv_ctx)?
    };
    let (mut md, mut repair_prompt, blocker_lines) = parse_review_output_ext(&raw, sensitive);
    let mode_tag = if risk.tier == "high" { " + Dual-Hunter" } else { "" };
    let risk_badge = format!(
        "\nRisk Tier: **{}**{mode_tag} ({} human approval{} recommended)",
        risk.tier.to_ascii_uppercase(),
        risk.required_approvals,
        if risk.required_approvals == 1 { "" } else { "s" }
    );
    let round_badge = if round > 1 {
        format!(" - Round {}/3", round.min(3))
    } else {
        String::new()
    };
    if let Some(nl) = md.find('\n') {
        md.insert_str(nl, &format!("{round_badge}{risk_badge}"));
    }
    super::steward::save_review_round_outcome(
        repo_path,
        &diff,
        &blocker_lines,
        blocker_lines.is_empty(),
    );
    if cap_exceeded && !blocker_lines.is_empty() {
        md.push_str("\n> [!WARNING]\n> **Convergence Cap Reached (3/3 rounds)**: Automated repair halted to prevent oscillation. Rethink the approach or ask the user for architectural direction.\n");
        repair_prompt = None;
    }
    Ok((md, repair_prompt))
}

fn invoke_review_subprocess(repo: &str, diff: &str, evidence: &str) -> Result<String, String> {
    let diff_path = std::env::temp_dir().join(format!("twig-review-{}.diff", std::process::id()));
    std::fs::write(&diff_path, diff).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.arg("review").arg(repo).arg(&diff_path);
    if !evidence.trim().is_empty() {
        cmd.arg(evidence);
    }
    let out = cmd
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

#[cfg(test)]
fn parse_review_output(raw: &str, sensitive: bool) -> (String, Option<String>) {
    let (md, repair, _) = parse_review_output_ext(raw, sensitive);
    (md, repair)
}

fn parse_review_output_ext(raw: &str, sensitive: bool) -> (String, Option<String>, Vec<String>) {
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return (raw.to_owned(), None, Vec::new());
    };
    let approved = v.get("approved").and_then(Value::as_bool);
    let summary = v
        .get("review_summary")
        .and_then(Value::as_str)
        .or_else(|| v.get("summary").and_then(Value::as_str))
        .or_else(|| v.pointer("/result/text").and_then(Value::as_str))
        .unwrap_or("review completed");
    let blockers = v
        .get("blockers")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let pre_existing = v
        .get("pre_existing")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let suggestions = v
        .get("suggestions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let blocker_lines = format_blocker_bullets(blockers);
    let pre_lines = format_suggestion_bullets(pre_existing);
    let suggestion_lines = format_suggestion_bullets(suggestions);
    let verdict = match (approved, blocker_lines.is_empty()) {
        (Some(true), true) | (None, true) => "**APPROVED** (0 blockers)",
        _ if !blocker_lines.is_empty() => "**CHANGES REQUESTED**",
        _ => "**REVIEW COMPLETED**",
    };
    let effort_tag = if sensitive {
        " - effort escalated to `xhigh` (sensitive paths touched)"
    } else {
        " - effort `high`"
    };
    let mut md = format!("### Independent Review: {verdict}{effort_tag}\n\n{summary}\n");
    if !blocker_lines.is_empty() {
        md.push_str("\n#### Blockers (must fix)\n");
        md.push_str(&blocker_lines.join("\n"));
        md.push('\n');
    }
    if !pre_lines.is_empty() {
        md.push_str("\n#### Pre-existing Tech Debt (excluded from auto-fix)\n");
        md.push_str(&pre_lines.join("\n"));
        md.push('\n');
    }
    if !suggestion_lines.is_empty() {
        md.push_str("\n#### Suggestions (non-blocking)\n");
        md.push_str(&suggestion_lines.join("\n"));
        md.push('\n');
    }
    let repair_prompt = build_blocker_repair_prompt(&blocker_lines);
    (md, repair_prompt, blocker_lines)
}

fn merge_dual_hunter_json(raw_a: &str, raw_b: &str, diff: &str) -> String {
    let Ok(va) = serde_json::from_str::<Value>(raw_a.trim()) else {
        return raw_b.to_owned();
    };
    let Ok(vb) = serde_json::from_str::<Value>(raw_b.trim()) else {
        return raw_a.to_owned();
    };
    let diff_low = diff.to_ascii_lowercase();
    let has_diff_headers = diff_low.contains("+++ b/");
    let mut blockers = Vec::new();
    let mut seen_b = std::collections::HashSet::new();
    for src in [&va, &vb] {
        for item in src["blockers"].as_array().into_iter().flatten() {
            let file = item["file"].as_str().unwrap_or("").trim();
            let issue = item["issue"].as_str().or_else(|| item["note"].as_str()).unwrap_or("").trim();
            if issue.is_empty() {
                continue;
            }
            // False-positive voter filter: drop ungrounded blockers naming files absent from the diff.
            let base = file.rsplit('/').next().unwrap_or(file).to_ascii_lowercase();
            if has_diff_headers && !base.is_empty() && base != "?" && !diff_low.contains(&base) {
                continue;
            }
            let key = format!("{}:{}", file.to_ascii_lowercase(), issue.to_ascii_lowercase());
            if seen_b.insert(key) {
                blockers.push(item.clone());
            }
        }
    }
    let merge_notes = |field: &str| -> Vec<Value> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for src in [&va, &vb] {
            for item in src[field].as_array().into_iter().flatten() {
                let sig = item.to_string().to_ascii_lowercase();
                if seen.insert(sig) {
                    out.push(item.clone());
                }
            }
        }
        out
    };
    let sum_a = va["review_summary"].as_str().or_else(|| va["summary"].as_str()).unwrap_or("");
    let sum_b = vb["review_summary"].as_str().or_else(|| vb["summary"].as_str()).unwrap_or("");
    let merged_summary = if sum_b.is_empty() || sum_a == sum_b {
        sum_a.to_owned()
    } else if sum_a.is_empty() {
        sum_b.to_owned()
    } else {
        format!("**Logic Hunter**: {sum_a}\n\n**Security Hunter**: {sum_b}")
    };
    json!({
        "approved": blockers.is_empty(),
        "review_summary": merged_summary,
        "blockers": blockers,
        "pre_existing": merge_notes("pre_existing"),
        "suggestions": merge_notes("suggestions"),
    })
    .to_string()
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

/// Generate a concise, logical human-readable walkthrough of `git diff` (when `target` is `None`)
/// or of an existing module/file slice (`/walkthrough <path>`).
pub fn run_walkthrough(repo: &str) -> Result<String, String> {
    run_walkthrough_target(repo, None)
}

pub fn run_walkthrough_target(repo: &str, target: Option<&str>) -> Result<String, String> {
    if let Some(tgt) = target.map(str::trim).filter(|s| !s.is_empty()) {
        let slice_ctx = collect_module_slice_context(Path::new(repo), tgt)?;
        let provider = Provider::new();
        let model = provider.roles().get("plan").to_owned();
        let reply = provider.complete(
            &model,
            "You are a principal systems architect producing a concise on-demand module explainer. Structure Markdown into four sections: (1) Module Purpose & Public Boundary, (2) Call & Dataflow Topology, (3) Core Invariants & Failure Modes (citing exact `path:line`), and (4) 3 Quick Comprehension Check Questions (with answers inside `<details>`).",
            &[json!({
                "role": "user",
                "content": format!("Target module/path: `{tgt}`\n\nExtracted repository slice:\n{slice_ctx}")
            })],
            None,
        )?;
        return Ok(reply.text);
    }
    let diff = run_git_diff(repo)?;
    if diff.trim().is_empty() {
        return Err("working tree clean — pass a module path (`/walkthrough src/...`) or make edits first".into());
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

/// Generate and persist an interactive HTML Walkthrough + Editorial SVG Architecture/Diff Quiz Artifact
/// (`/walkthrough [target]`), supporting both uncommitted diffs and on-demand module slices.
pub fn run_walkthrough_artifact(
    repo: &str,
    target: Option<&str>,
    sid: Option<&str>,
) -> Result<Value, String> {
    if let Some(tgt) = target.map(str::trim).filter(|s| !s.is_empty()) {
        let slice_ctx = collect_module_slice_context(Path::new(repo), tgt)?;
        let provider = Provider::new();
        let model = provider.roles().get("plan").to_owned();
        let reply = provider.complete(
            &model,
            "Analyze the repository module slice and return ONLY valid JSON (no markdown fences) with exact keys: \
             {\"title\": string, \"summary\": string, \
              \"layers\": [{\"name\": string, \"nodes\": [{\"id\": string, \"label\": string, \"file\": string, \"role\": string}]}], \
              \"edges\": [{\"from\": string, \"to\": string, \"label\": string}], \
              \"invariants\": [{\"rule\": string, \"why\": string}], \
              \"quiz\": [{\"q\": string, \"options\": [string, string, string], \"answer\": 0|1|2, \"why\": string}]}. \
             Keep 2..=4 layers and <= 10 total nodes so the SVG topology diagram is crisp and readable.",
            &[json!({
                "role": "user",
                "content": format!("Module target: `{tgt}`\n\n{slice_ctx}")
            })],
            None,
        )?;
        let parsed = extract_json_object(&reply.text);
        let fallback_ttl = format!("Architecture Map: {tgt}");
        let title = parsed
            .as_ref()
            .and_then(|v| v["title"].as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&fallback_ttl)
            .to_owned();
        let html = render_module_architecture_html(&title, parsed.as_ref(), &reply.text);
        return super::tools::artifact::web_dispatch(
            "save",
            &json!({
                "title": title,
                "kind": "html",
                "label": "module-architecture",
                "content": html,
                "sid": sid,
                "worktree": repo,
            }),
            None,
        );
    }
    let diff = run_git_diff(repo)?;
    if diff.trim().is_empty() {
        return Err("working tree clean — pass `/walkthrough <path>` to map a module or make edits first".into());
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

fn collect_module_slice_context(repo: &Path, target: &str) -> Result<String, String> {
    let clean = target.trim().trim_start_matches("./").trim_end_matches('/');
    if clean.is_empty() || clean.contains("..") {
        return Err("invalid walkthrough target path".into());
    }
    let canon_root = repo.canonicalize().map_err(|e| e.to_string())?;
    let cand = repo.join(clean);
    if !cand.exists() {
        return Err(format!("target `{clean}` not found in repository"));
    }
    let canon_cand = cand.canonicalize().map_err(|e| e.to_string())?;
    if !canon_cand.starts_with(&canon_root) {
        return Err("refused: target resolves outside repository".into());
    }
    let mut files = Vec::new();
    if canon_cand.is_file() {
        files.push(canon_cand);
    } else {
        let mut stack = vec![canon_cand];
        while let Some(d) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(d) {
                let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
                entries.sort();
                for p in entries {
                    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if name.starts_with('.') || matches!(name, "target" | "node_modules" | "dist") {
                        continue;
                    }
                    if p.is_dir() {
                        stack.push(p);
                    } else if matches!(
                        p.extension().and_then(|s| s.to_str()),
                        Some("rs" | "ts" | "tsx" | "js" | "py" | "go" | "md")
                    ) {
                        files.push(p);
                    }
                }
            }
        }
    }
    files.sort();
    let mut out = String::new();
    for f in files.into_iter().take(18) {
        let Ok(body) = std::fs::read_to_string(&f) else { continue };
        let rel = f.strip_prefix(&canon_root).unwrap_or(&f).display().to_string();
        let total = body.lines().count();
        out.push_str(&format!("### {rel} ({total} lines)\n"));
        let mut kept = 0usize;
        for (idx, line) in body.lines().enumerate() {
            let tr = line.trim();
            let is_sig = idx < 18
                || tr.starts_with("pub ")
                || tr.starts_with("fn ")
                || tr.starts_with("struct ")
                || tr.starts_with("enum ")
                || tr.starts_with("trait ")
                || tr.starts_with("export ")
                || tr.starts_with("function ")
                || tr.starts_with("class ")
                || tr.starts_with("def ");
            if is_sig && kept < 45 {
                out.push_str(&format!("L{}: {}\n", idx + 1, line));
                kept += 1;
            }
        }
        out.push('\n');
        if out.len() >= 28_000 {
            break;
        }
    }
    if out.is_empty() {
        Err(format!("no readable source files found under `{clean}`"))
    } else {
        Ok(out)
    }
}

fn render_module_architecture_html(title: &str, data: Option<&Value>, fallback: &str) -> String {
    let payload_json = data
        .cloned()
        .unwrap_or_else(|| json!({"summary": fallback, "layers": [], "edges": [], "invariants": [], "quiz": []}))
        .to_string()
        .replace("</", "<\\/");
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>{}</title>
<style>
:root{{color-scheme:dark light;--bg:#0f1116;--card:#171a22;--bd:rgba(255,255,255,.11);--fg:#eceef4;--mu:#8e95a8;--ac:#6875f5;--ok:#10b981;--er:#ef4444;font-family:"Geist","Satoshi",system-ui,-apple-system,sans-serif}}
@media(prefers-color-scheme:light){{:root{{--bg:#fafaf9;--card:#ffffff;--bd:rgba(15,17,21,.10);--fg:#12141a;--mu:#646b7d;--ac:#4f5bd5}}}}
body{{margin:0;padding:22px;background:var(--bg);color:var(--fg);line-height:1.55;font-size:13.5px}}
h1{{font-size:18px;font-weight:600;letter-spacing:-.02em;margin:0 0 6px}}
h2{{font:600 11px/1.2 ui-monospace,monospace;text-transform:uppercase;letter-spacing:.07em;color:var(--mu);margin:20px 0 8px}}
.sub{{color:var(--mu);margin-bottom:14px;max-width:74ch}}
.bar{{display:flex;gap:6px;flex-wrap:wrap;margin-bottom:10px}}
.pill{{height:24px;padding:0 9px;border-radius:6px;border:1px solid var(--bd);background:transparent;color:var(--mu);font:500 11.5px/22px ui-monospace,monospace;cursor:pointer}}
.pill.on,.pill:hover{{color:var(--fg);border-color:var(--fg);background:var(--card)}}
.stage{{background:var(--card);border:1px solid var(--bd);border-radius:12px;padding:14px;overflow-x:auto}}
.card{{background:var(--card);border:1px solid var(--bd);border-radius:10px;padding:11px 14px;margin-bottom:8px}}
.opt{{display:block;width:100%;text-align:left;margin-top:6px;padding:7px 10px;border-radius:7px;border:1px solid var(--bd);background:transparent;color:var(--fg);cursor:pointer;font-size:12.5px}}
.opt.ok{{border-color:var(--ok);background:rgba(16,185,129,.12)}}.opt.bad{{border-color:var(--er);background:rgba(239,68,68,.12)}}
.why{{margin-top:6px;font-size:12px;color:var(--mu);display:none}}
</style></head><body>
<h1>{}</h1><div id="app"></div>
<script>
const D={payload_json};
const esc=s=>String(s||'').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
let activeLayer=-1,selNode=null;
function render(){{
  const layers=D.layers||[],edges=D.edges||[];
  let h=`<div class="sub">${{esc(D.summary||'')}}</div>`;
  if(layers.length){{
    h+=`<div class="bar"><button class="pill ${{activeLayer<0?'on':''}}" onclick="setL(-1)">All layers (${{layers.length}})</button>`+layers.map((l,i)=>`<button class="pill ${{activeLayer===i?'on':''}}" onclick="setL(${{i}})">${{esc(l.name||'Layer '+(i+1))}}</button>`).join('')+`</div>`;
    const W=760,rowH=96,H=Math.max(150,layers.length*rowH+28),pos={{}};
    let svg=`<svg viewBox="0 0 ${{W}} ${{H}}" style="width:100%;height:auto;display:block"><defs><marker id="arr" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse"><path d="M 0 1 L 9 5 L 0 9 z" fill="var(--mu)"/></marker></defs>`;
    layers.forEach((l,li)=>{{
      const dim=activeLayer>=0&&activeLayer!==li,y=18+li*rowH,ns=l.nodes||[];
      svg+=`<text x="10" y="${{y+14}}" fill="var(--mu)" font-size="10" font-family="ui-monospace,monospace" opacity="${{dim?.3:1}}">${{esc((l.name||'').toUpperCase())}}</text>`;
      const nw=Math.min(188,Math.floor((W-130)/Math.max(1,ns.length))-12);
      ns.forEach((n,ni)=>{{
        const x=122+ni*(nw+12),ny=y+4;
        pos[n.id]=({{x:x+nw/2,y:ny+26,ny,h:52}});
        const isSel=selNode&&selNode.id===n.id;
        svg+=`<g style="cursor:pointer" opacity="${{dim?.28:1}}" onclick="pickN('${{esc(n.id)}}')"><rect x="${{x}}" y="${{ny}}" width="${{nw}}" height="52" rx="8" fill="var(--bg)" stroke="${{isSel?'var(--ac)':'var(--bd)'}}" stroke-width="${{isSel?1.8:1}}"/><text x="${{x+10}}" y="${{ny+21}}" fill="var(--fg)" font-size="12" font-weight="500">${{esc(String(n.label||n.id).slice(0,22))}}</text><text x="${{x+10}}" y="${{ny+38}}" fill="var(--mu)" font-size="10" font-family="ui-monospace,monospace">${{esc(String(n.file||'').slice(-24))}}</text></g>`;
      }});
    }});
    edges.forEach(e=>{{
      const a=pos[e.from],b=pos[e.to];if(!a||!b)return;
      const y1=a.y<b.y?a.ny+52:a.ny,y2=a.y<b.y?b.ny:b.ny+52,ym=(y1+y2)/2;
      svg+=`<path d="M ${{a.x}} ${{y1}} C ${{a.x}} ${{ym}}, ${{b.x}} ${{ym}}, ${{b.x}} ${{y2}}" fill="none" stroke="var(--bd)" stroke-width="1.35" marker-end="url(#arr)"/>`;
    }});
    svg+=`</svg>`;
    h+=`<div class="stage">${{svg}}</div>`;
    if(selNode)h+=`<div class="card" style="margin-top:8px;border-color:var(--ac)"><b>${{esc(selNode.label||selNode.id)}}</b> <span style="font:11px ui-monospace,monospace;color:var(--mu)">${{esc(selNode.file||'')}}</span><div style="margin-top:4px;color:var(--mu)">${{esc(selNode.role||'')}}</div></div>`;
  }}
  if((D.invariants||[]).length)h+=`<h2>Core Invariants</h2>`+D.invariants.map(x=>`<div class="card"><b>${{esc(x.rule)}}</b><div style="margin-top:3px;color:var(--mu)">${{esc(x.why)}}</div></div>`).join('');
  if((D.quiz||[]).length)h+=`<h2>Self-Check</h2>`+D.quiz.map((q,qi)=>`<div class="card" id="mq${{qi}}"><b>Q${{qi+1}}. ${{esc(q.q)}}</b>`+(q.options||[]).map((o,oi)=>`<button class="opt" onclick="ans(${{qi}},${{oi}})">${{esc(o)}}</button>`).join('')+`<div class="why" id="mw${{qi}}">${{esc(q.why)}}</div></div>`).join('');
  document.getElementById('app').innerHTML=h;
}}
window.setL=i=>{{activeLayer=i;render();}};
window.pickN=id=>{{for(const l of (D.layers||[]))for(const n of (l.nodes||[]))if(n.id===id)selNode=n;render();}};
window.ans=(qi,oi)=>{{const q=D.quiz[qi];if(!q)return;document.querySelectorAll(`#mq${{qi}} .opt`).forEach((b,idx)=>{{b.classList.toggle('ok',idx===q.answer);if(idx===oi&&oi!==q.answer)b.classList.add('bad');}});document.getElementById(`mw${{qi}}`).style.display='block';}};
render();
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

    #[test]
    fn dual_hunter_merges_filters_ungrounded_blockers_and_isolates_pre_existing_debt() {
        let diff = "diff --git a/src/auth.rs b/src/auth.rs\n+++ b/src/auth.rs\n@@ -1 +1,2 @@\n+pub fn verify() {}\n";
        let hunter_a = json!({
            "approved": false,
            "summary": "Logic check.",
            "blockers": [
                {"file": "src/auth.rs", "trigger": "verify()", "issue": "empty token accepted"},
                {"file": "src/hallucinated.rs", "trigger": "x()", "issue": "fake file not in diff"}
            ],
            "pre_existing": [{"file": "src/auth.rs", "note": "legacy SHA1 helper"}],
            "suggestions": []
        })
        .to_string();
        let hunter_b = json!({
            "approved": false,
            "summary": "Security check.",
            "blockers": [
                {"file": "src/auth.rs", "trigger": "verify()", "issue": "empty token accepted"}
            ],
            "pre_existing": [],
            "suggestions": [{"file": "src/auth.rs", "note": "constant-time compare"}]
        })
        .to_string();
        let merged = merge_dual_hunter_json(&hunter_a, &hunter_b, diff);
        let (md, repair) = parse_review_output(&merged, true);
        assert!(md.contains("Pre-existing Tech Debt"));
        assert!(!md.contains("hallucinated.rs"));
        let rep = repair.expect("grounded blocker must produce repair prompt");
        assert!(rep.contains("empty token accepted"));
        assert!(!rep.contains("legacy SHA1 helper"));

        let study = build_study_prompt("Auth Token Flow");
        assert!(study.contains(".twig/wiki/auth-token-flow.md"));
    }
}
