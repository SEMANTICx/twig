//! Runtime RCI blackboard primitives: role protocol card loading, anti-overfit
//! validation, generation status, and decisive `path:line` fact extraction.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::config::paths;

pub const MAX_ROLE_NOTE_CHARS: usize = 1_200;
pub const ROLES: &[&str] = &["scout", "code", "test", "advisor", "reviewer"];
const MAX_BOARD_FACTS: usize = 48;

#[derive(Debug, Clone)]
pub struct PeerClaim {
    pub id: String,
    pub role: String,
    pub slice: Option<String>,
    pub paths: Vec<String>,
}

#[derive(Debug, Default)]
struct PeerBoardInner {
    claims: Vec<PeerClaim>,
    facts: Vec<String>,
}

/// Live peer-swarm coordination blackboard (`s³`-inspired):
/// Concurrent foreground waves and background subagents register active slice/path claims
/// before execution and stream verified `path:line` facts immediately on completion so
/// sibling peers avoid duplicate exploration across overlapping scopes.
#[derive(Clone, Default)]
pub struct LivePeerBoard(Arc<Mutex<PeerBoardInner>>);

impl LivePeerBoard {
    pub fn claim(&self, id: &str, role: &str, slice: Option<&str>, paths: &[String]) {
        let Ok(mut inner) = self.0.lock() else {
            return;
        };
        inner.claims.retain(|c| c.id != id);
        inner.claims.push(PeerClaim {
            id: id.to_owned(),
            role: role.to_owned(),
            slice: slice.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
            paths: paths.to_vec(),
        });
    }

    pub fn release(&self, id: &str) {
        if let Ok(mut inner) = self.0.lock() {
            inner.claims.retain(|c| c.id != id);
        }
    }

    pub fn ingest_facts(&self, facts: Vec<String>) {
        let Ok(mut inner) = self.0.lock() else {
            return;
        };
        for fact in facts {
            if !inner.facts.contains(&fact) {
                if inner.facts.len() >= MAX_BOARD_FACTS {
                    inner.facts.remove(0);
                }
                inner.facts.push(fact);
            }
        }
    }

    pub fn add_manual(&self, raw: &str) {
        let clean: String = raw.trim().chars().take(280).collect();
        if !clean.is_empty() {
            self.ingest_facts(vec![format!("[manual] {clean}")]);
        }
    }

    pub fn clear_facts(&self) -> usize {
        let Ok(mut inner) = self.0.lock() else {
            return 0;
        };
        let n = inner.facts.len();
        inner.facts.clear();
        n
    }

    pub fn facts_snapshot(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|g| g.facts.clone())
            .unwrap_or_default()
    }

    pub fn claims_snapshot(&self) -> Vec<Value> {
        let Ok(inner) = self.0.lock() else {
            return Vec::new();
        };
        inner
            .claims
            .iter()
            .map(|c| {
                json!({
                    "id": c.id,
                    "role": c.role,
                    "slice": c.slice,
                    "paths": c.paths,
                })
            })
            .collect()
    }

    /// Format active sibling claims (excluding `exclude_id`) plus verified peer facts.
    pub fn render_for_peer(&self, exclude_id: &str) -> Option<String> {
        let Ok(inner) = self.0.lock() else {
            return None;
        };
        let peer_claims: Vec<String> = inner
            .claims
            .iter()
            .filter(|c| c.id != exclude_id && (c.slice.is_some() || !c.paths.is_empty()))
            .map(|c| {
                let sl = c
                    .slice
                    .as_deref()
                    .map(|s| format!(" @ `{s}`"))
                    .unwrap_or_default();
                let ps = if c.paths.is_empty() {
                    String::new()
                } else {
                    format!(" [paths: {}]", c.paths.join(", "))
                };
                format!("- {}{sl}{ps}", c.role)
            })
            .collect();
        if peer_claims.is_empty() && inner.facts.is_empty() {
            return None;
        }
        let mut sections = Vec::new();
        if !peer_claims.is_empty() {
            sections.push(format!(
                "[Active Peer Swarm Claims — sibling agents are concurrently handling these scopes; do NOT duplicate their work]\n{}",
                peer_claims.join("\n")
            ));
        }
        if !inner.facts.is_empty() {
            sections.push(format!(
                "[Shared Fact Blackboard — verified facts from peer slices; cite `path:line` facts under `Facts:` at the end of your reply]\n{}",
                inner.facts.join("\n")
            ));
        }
        Some(sections.join("\n\n"))
    }
}

/// Map optional fast/deep routing `tier` presets (Neon planner / Hydrogen worker style)
/// into normalized subagent `effort` levels when `effort` is not explicitly provided.
pub fn resolve_tier_effort(tier: Option<&str>, role: &str) -> Option<&'static str> {
    match tier?.trim().to_ascii_lowercase().as_str() {
        "fast" | "hydrogen" => Some("low"),
        "balanced" => Some("medium"),
        "deep" | "neon" => Some("xhigh"),
        "auto" => Some(match role {
            "scout" => "low",
            "advisor" | "reviewer" => "high",
            _ => "medium",
        }),
        _ => None,
    }
}

/// Extract concise `file:line` / `[Observed]` / `Fact:` bullets from a subagent output.
pub fn extract_decisive_facts(role: &str, slice: Option<&str>, text: &str) -> Vec<String> {
    let tag = match slice.filter(|s| !s.trim().is_empty()) {
        Some(sl) => format!("[{role} @ {sl}]"),
        None => format!("[{role}]"),
    };
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let trimmed = raw_line
            .trim()
            .trim_start_matches(['-', '*', '•'])
            .trim();
        if trimmed.len() < 12 || trimmed.len() > 280 {
            continue;
        }
        let has_fact_prefix = trimmed.starts_with("[Fact]")
            || trimmed.starts_with("Fact:")
            || trimmed.starts_with("[Observed]");
        let has_file_line = (trimmed.contains(".rs:")
            || trimmed.contains(".py:")
            || trimmed.contains(".ts:")
            || trimmed.contains(".go:")
            || trimmed.contains(".js:")
            || trimmed.contains(".md:"))
            && trimmed.chars().any(|c| c.is_ascii_digit());
        if has_fact_prefix || has_file_line {
            let clean = trimmed
                .strip_prefix("[Fact]")
                .or_else(|| trimmed.strip_prefix("Fact:"))
                .unwrap_or(trimmed)
                .trim();
            let entry = format!("{tag} {clean}");
            if !out.contains(&entry) {
                out.push(entry);
            }
            if out.len() >= 6 {
                break;
            }
        }
    }
    out
}

/// Default compact protocol cards distilled from RCI findings: split decisive slices,
/// forward verbatim `file:line` evidence, and avoid redundant shared-context debate.
pub fn baseline_role_note(role: &str) -> &'static str {
    match role {
        "scout" => "\
- Inspect ONLY your assigned `slice` (never re-scan unrelated directories).
- Prefer `outline` -> targeted `read(start_line, limit)` / `grep` over broad shell dumps.
- End your response with `Facts:` bullets citing exact `path:line` and observed invariants (no ungrounded speculation).",
        "code" => "\
- Stay strictly within your assigned module `slice` and interface contract.
- Read every target file before editing; reuse `[Shared Fact Blackboard]` locations instead of re-exploring from scratch.
- Run fast targeted unit/check commands and end with `Facts:` listing modified `path:line` and test exit status.",
        "test" => "\
- Construct minimal deterministic reproducers and edge-case assertions covering your assigned `slice`.
- Report exact failing/passing test names and `path:line` assertions under `Facts:`.",
        "advisor" => "\
- Synthesize disjoint `[Shared Fact Blackboard]` evidence across slices; call out cross-module contradictions and simpler designs.
- Cite concrete `path:line` facts rather than repeating generic advice.",
        "reviewer" => "\
- Verify proposed diffs against `[Shared Fact Blackboard]` invariants and security/sandbox boundaries.
- Report `blockers` ONLY when backed by a concrete `file` and reproducible `trigger` path.",
        _ => "- Forward concise `path:line` facts; avoid redundant exploration.",
    }
}

/// Load `<repo>/.twig/notes/<role>.md` (falling back to `~/.config/twig/notes/<role>.md`),
/// strictly bounded to `MAX_ROLE_NOTE_CHARS` so role cards never bloat subagent prompts.
pub fn load_role_note(repo: &Path, role: &str) -> Option<String> {
    if !ROLES.contains(&role) {
        return None;
    }
    let project_card = repo.join(".twig").join("notes").join(format!("{role}.md"));
    let global_card = paths::config_dir()
        .join("notes")
        .join(format!("{role}.md"));
    let raw = std::fs::read_to_string(&project_card)
        .ok()
        .or_else(|| std::fs::read_to_string(&global_card).ok())?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_ROLE_NOTE_CHARS).collect())
}

/// Anti-overfitting guard for candidate role cards: rejects oversized notes or notes
/// leaking repository-specific file stems from `banned_tokens`.
pub fn validate_role_note(body: &str, banned_tokens: &[String]) -> Result<(), String> {
    let chars = body.chars().count();
    if chars == 0 {
        return Err("role note is empty".into());
    }
    if chars > MAX_ROLE_NOTE_CHARS {
        return Err(format!(
            "role note exceeds {MAX_ROLE_NOTE_CHARS}-char budget ({chars} chars)"
        ));
    }
    let low = body.to_lowercase();
    if let Some(hit) = banned_tokens
        .iter()
        .find(|tok| tok.len() >= 4 && low.contains(tok.as_str()))
    {
        return Err(format!("role note leaks task/repo-specific token {hit:?}"));
    }
    Ok(())
}

/// Format current `.twig/notes/` RCI generation status for CLI, RPC, and TUI `/rci`.
pub fn status_report(repo: &Path) -> String {
    let notes_dir = repo.join(".twig").join("notes");
    let state_val = std::fs::read_to_string(notes_dir.join("state.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let gen_n = state_val
        .as_ref()
        .and_then(|v| v["generation"].as_u64())
        .unwrap_or(0);
    let active_cards: Vec<(&str, usize)> = ROLES
        .iter()
        .filter_map(|&r| load_role_note(repo, r).map(|body| (r, body.chars().count())))
        .collect();
    if active_cards.is_empty() {
        return format!(
            "RCI status: generation {gen_n} · 0 active role cards (run `/rci distill` or `twig rci distill` to initialize `.twig/notes/`)"
        );
    }
    let summary: Vec<String> = active_cards
        .into_iter()
        .map(|(r, c)| format!("{r} ({c}c)"))
        .collect();
    format!(
        "RCI status: generation {gen_n} · active role protocol cards: {}",
        summary.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_peer_board_excludes_self_claim_and_shares_sibling_claims_and_facts() {
        let board = LivePeerBoard::default();
        board.claim("sub-1", "scout", Some("src/auth"), &[]);
        board.claim(
            "sub-2",
            "code",
            Some("src/billing"),
            &["src/billing/mod.rs".to_owned()],
        );
        board.ingest_facts(extract_decisive_facts(
            "scout",
            Some("src/db"),
            "- [Fact] Connection pool initialized at src/db/pool.rs:48",
        ));

        let view_for_1 = board.render_for_peer("sub-1").expect("peer context");
        assert!(view_for_1.contains("code @ `src/billing` [paths: src/billing/mod.rs]"));
        assert!(!view_for_1.contains("scout @ `src/auth`"));
        assert!(view_for_1.contains("[scout @ src/db] Connection pool initialized at src/db/pool.rs:48"));

        board.release("sub-2");
        let after_release = board.render_for_peer("sub-1").expect("facts remain");
        assert!(!after_release.contains("src/billing"));
        assert_eq!(resolve_tier_effort(Some("fast"), "code"), Some("low"));
        assert_eq!(resolve_tier_effort(Some("deep"), "scout"), Some("xhigh"));
        assert_eq!(resolve_tier_effort(Some("auto"), "scout"), Some("low"));
        assert_eq!(resolve_tier_effort(Some("auto"), "reviewer"), Some("high"));
    }
}
