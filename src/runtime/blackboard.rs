//! Runtime RCI blackboard primitives: role protocol card loading, anti-overfit
//! validation, generation status, and decisive `path:line` fact extraction.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::paths;

pub const MAX_ROLE_NOTE_CHARS: usize = 1_200;
pub const ROLES: &[&str] = &["scout", "code", "test", "advisor", "reviewer"];
const MAX_BOARD_FACTS: usize = 96;
const MAX_EXTRACTED_FACTS: usize = 10;

pub const BLACKBOARD_FILE_ENV: &str = "TWIG_BLACKBOARD_FILE";
pub const BLACKBOARD_PEER_ENV: &str = "TWIG_BLACKBOARD_PEER";
pub const BLACKBOARD_SEQ_ENV: &str = "TWIG_BLACKBOARD_SEQ";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BoardDelta {
    pub seq: u64,
    pub source: String,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<String>,
    pub facts: Vec<String>,
}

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
    seq: u64,
    journal_path: Option<PathBuf>,
}

/// Live peer-swarm coordination blackboard (`s³`-inspired):
/// Concurrent foreground waves and background subagents register active slice/path claims
/// before execution and stream verified facts into an append-only JSONL journal so
/// still-running sibling peers can pull mid-flight deltas without breaking KV-cache prefixes.
#[derive(Clone, Default)]
pub struct LivePeerBoard(Arc<Mutex<PeerBoardInner>>);

fn append_delta_line(path: &Path, delta: &BoardDelta) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(line) = serde_json::to_string(delta) {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
            let _ = file.flush();
        }
    }
}

impl LivePeerBoard {
    /// Attach an append-only JSONL journal file for mid-flight cross-process delta sync.
    /// Pre-creates the file in-place so Linux `bwrap --ro-bind` sees every subsequent append.
    pub fn ensure_journal(&self, path: PathBuf) -> PathBuf {
        let Ok(mut inner) = self.0.lock() else {
            return path;
        };
        if let Some(ref existing) = inner.journal_path {
            if existing.is_file() {
                return existing.clone();
            }
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = OpenOptions::new().create(true).append(true).open(&path);
        if !inner.facts.is_empty() && inner.seq == 0 {
            inner.seq = 1;
            let seed = BoardDelta {
                seq: inner.seq,
                source: "parent".to_owned(),
                role: "coordinator".to_owned(),
                slice: None,
                facts: inner.facts.clone(),
            };
            append_delta_line(&path, &seed);
        }
        inner.journal_path = Some(path.clone());
        path
    }

    pub fn journal_path(&self) -> Option<PathBuf> {
        self.0
            .lock()
            .ok()
            .and_then(|g| g.journal_path.clone())
    }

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
        self.ingest_facts_from("parent", "coordinator", None, facts);
    }

    /// Ingest new facts from `source` and immediately append a monotonic `BoardDelta`
    /// to the shared JSONL journal so concurrent subagents can pull mid-flight updates.
    pub fn ingest_facts_from(
        &self,
        source: &str,
        role: &str,
        slice: Option<&str>,
        facts: Vec<String>,
    ) -> u64 {
        let Ok(mut inner) = self.0.lock() else {
            return 0;
        };
        let mut added = Vec::new();
        for fact in facts {
            let trimmed = fact.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !inner.facts.iter().any(|existing| existing == trimmed) {
                if inner.facts.len() >= MAX_BOARD_FACTS {
                    inner.facts.remove(0);
                }
                let owned = trimmed.to_owned();
                inner.facts.push(owned.clone());
                added.push(owned);
            }
        }
        if !added.is_empty() {
            inner.seq = inner.seq.saturating_add(1);
            if let Some(ref jpath) = inner.journal_path {
                let delta = BoardDelta {
                    seq: inner.seq,
                    source: source.to_owned(),
                    role: role.to_owned(),
                    slice: slice.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
                    facts: added,
                };
                append_delta_line(jpath, &delta);
            }
        }
        inner.seq
    }

    pub fn add_manual(&self, raw: &str) {
        let clean: String = raw.trim().chars().take(280).collect();
        if !clean.is_empty() {
            self.ingest_facts_from("user", "manual", None, vec![format!("[manual] {clean}")]);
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
        self.render_for_peer_with_seq(exclude_id).0
    }

    /// Atomically render peer context and return the board `seq` covered by this snapshot
    /// so a spawned child's cursor pulls ONLY strictly newer deltas (`seq > snap_seq`).
    pub fn render_for_peer_with_seq(&self, exclude_id: &str) -> (Option<String>, u64) {
        let Ok(inner) = self.0.lock() else {
            return (None, 0);
        };
        let seq = inner.seq;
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
            return (None, seq);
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
        (Some(sections.join("\n\n")), seq)
    }
}

/// Child-process cursor for pulling unsynced mid-flight blackboard deltas from
/// `TWIG_BLACKBOARD_FILE` at each LLM turn boundary without mutating prior history.
#[derive(Debug, Clone)]
pub struct BlackboardCursor {
    path: PathBuf,
    self_peer: String,
    last_seq: u64,
}

impl BlackboardCursor {
    pub fn new(path: PathBuf, self_peer: impl Into<String>, initial_seq: u64) -> Self {
        Self {
            path,
            self_peer: self_peer.into(),
            last_seq: initial_seq,
        }
    }

    pub fn from_env() -> Option<Self> {
        let raw_path = std::env::var(BLACKBOARD_FILE_ENV).ok()?;
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        let self_peer = std::env::var(BLACKBOARD_PEER_ENV).unwrap_or_default();
        let initial_seq = std::env::var(BLACKBOARD_SEQ_ENV)
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(0);
        Some(Self::new(PathBuf::from(trimmed), self_peer, initial_seq))
    }

    /// Poll `TWIG_BLACKBOARD_FILE` for any new facts with `seq > last_seq` from other peers.
    /// Returns a compact `<system-reminder>` block suitable for tail-appending to `messages`.
    pub fn poll_delta(&mut self) -> Option<String> {
        let raw = std::fs::read_to_string(&self.path).ok()?;
        let mut new_facts: Vec<String> = Vec::new();
        let mut min_seq = u64::MAX;
        let mut max_seq = self.last_seq;
        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(delta) = serde_json::from_str::<BoardDelta>(line) else {
                continue;
            };
            if delta.seq <= self.last_seq {
                continue;
            }
            if delta.seq > max_seq {
                max_seq = delta.seq;
            }
            if !self.self_peer.is_empty() && delta.source == self.self_peer {
                continue;
            }
            if delta.seq < min_seq {
                min_seq = delta.seq;
            }
            for fact in delta.facts {
                if !new_facts.contains(&fact) {
                    new_facts.push(fact);
                }
            }
        }
        self.last_seq = max_seq;
        if new_facts.is_empty() {
            return None;
        }
        let capped: Vec<String> = new_facts
            .into_iter()
            .take(16)
            .map(|f| format!("- {f}"))
            .collect();
        let range = if min_seq == max_seq {
            format!("seq {max_seq}")
        } else {
            format!("seq {min_seq}..{max_seq}")
        };
        Some(format!(
            "<system-reminder>\n[Live Swarm Blackboard Delta ({range}) — newly verified facts from concurrent peers]\n{}\nReuse these updates instead of repeating peer exploration or contradicting peer edits.\n</system-reminder>",
            capped.join("\n")
        ))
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

/// Extract concise `file:line`, `[Observed]`/`[Fact]`/`Fact:`, and explicit `Facts:` /
/// `Findings:` / `Conclusion:` section bullets from a subagent reply.
pub fn extract_decisive_facts(role: &str, slice: Option<&str>, text: &str) -> Vec<String> {
    let tag = match slice.filter(|s| !s.trim().is_empty()) {
        Some(sl) => format!("[{role} @ {sl}]"),
        None => format!("[{role}]"),
    };
    let mut out = Vec::new();
    let mut in_facts_section = false;
    for raw_line in text.lines() {
        let stripped = raw_line.trim();
        if stripped.is_empty() {
            in_facts_section = false;
            continue;
        }
        let low = stripped.trim_start_matches('#').trim().to_ascii_lowercase();
        if matches!(
            low.as_str(),
            "facts:" | "facts" | "findings:" | "findings" | "conclusion:" | "conclusion" | "key facts:"
        ) {
            in_facts_section = true;
            continue;
        }
        let is_bullet = stripped.starts_with("- ")
            || stripped.starts_with("* ")
            || stripped.starts_with("• ");
        if stripped.starts_with('#') && !is_bullet {
            in_facts_section = false;
            continue;
        }
        let trimmed = stripped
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
            || trimmed.contains(".tsx:")
            || trimmed.contains(".go:")
            || trimmed.contains(".js:")
            || trimmed.contains(".md:")
            || trimmed.contains(".toml:")
            || trimmed.contains(".json:"))
            && trimmed.chars().any(|c| c.is_ascii_digit());
        if has_fact_prefix || has_file_line || (in_facts_section && is_bullet) {
            let clean = trimmed
                .strip_prefix("[Fact]")
                .or_else(|| trimmed.strip_prefix("Fact:"))
                .unwrap_or(trimmed)
                .trim();
            let entry = format!("{tag} {clean}");
            if !out.contains(&entry) {
                out.push(entry);
            }
            if out.len() >= MAX_EXTRACTED_FACTS {
                break;
            }
        }
    }
    out
}

/// Extract a single explicit fact line (`[Fact]`, `Fact:`, `[Observed]`) streamed mid-flight.
pub fn extract_midflight_fact_line(role: &str, slice: Option<&str>, raw_line: &str) -> Option<String> {
    let trimmed = raw_line
        .trim()
        .trim_start_matches(['-', '*', '•'])
        .trim();
    if trimmed.len() < 12 || trimmed.len() > 280 {
        return None;
    }
    let clean = trimmed
        .strip_prefix("[Fact]")
        .or_else(|| trimmed.strip_prefix("Fact:"))
        .or_else(|| trimmed.strip_prefix("[Observed]"))?
        .trim();
    if clean.len() < 8 {
        return None;
    }
    let tag = match slice.filter(|s| !s.trim().is_empty()) {
        Some(sl) => format!("[{role} @ {sl}]"),
        None => format!("[{role}]"),
    };
    Some(format!("{tag} {clean}"))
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

    #[test]
    fn blackboard_journal_cursor_streams_midflight_deltas_without_duplicates_or_self_echo() {
        let dir = std::env::temp_dir().join(format!(
            "twig-bb-cursor-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let journal = dir.join("swarm-blackboard.jsonl");
        let board = LivePeerBoard::default();
        board.ensure_journal(journal.clone());

        // Seed initial fact before peer-2 spawns
        board.ingest_facts_from(
            "peer-0",
            "scout",
            Some("src/init"),
            vec!["[scout @ src/init] Boot config at src/config.rs:12".into()],
        );
        let (snap, snap_seq) = board.render_for_peer_with_seq("peer-2");
        assert!(snap.unwrap_or_default().contains("src/config.rs:12"));
        assert_eq!(snap_seq, 1);

        // Peer-2 starts with cursor at snap_seq=1: no duplicate delivery on turn 1
        let mut cursor = BlackboardCursor::new(journal.clone(), "peer-2", snap_seq);
        assert!(cursor.poll_delta().is_none());

        // Peer-1 emits mid-flight fact; peer-2 emits its own fact (must not self-echo)
        board.ingest_facts_from(
            "peer-1",
            "scout",
            Some("src/auth"),
            vec!["[scout @ src/auth] JWT expiry is checked at src/auth/jwt.rs:88".into()],
        );
        board.ingest_facts_from(
            "peer-2",
            "code",
            Some("src/api"),
            vec!["[code @ src/api] Own fact should not echo back".into()],
        );

        let delta = cursor.poll_delta().expect("mid-flight peer delta");
        assert!(delta.contains("src/auth/jwt.rs:88"));
        assert!(!delta.contains("Own fact should not echo back"));
        assert!(!delta.contains("src/config.rs:12"));
        assert!(cursor.poll_delta().is_none(), "cursor should advance past seen seq");

        // Facts: section bullets without `:line` and streamed mid-flight lines are extracted
        let extracted = extract_decisive_facts(
            "advisor",
            Some("arch"),
            "Overview text.\n\nFacts:\n- All auth middleware runs before rate limiting across routes.\n",
        );
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].contains("All auth middleware runs before rate limiting"));
        let streamed = extract_midflight_fact_line(
            "scout",
            Some("db"),
            "- [Fact] Pool max connections defaults to 16 in production.",
        )
        .expect("mid-flight fact line");
        assert!(streamed.contains("[scout @ db] Pool max connections defaults to 16"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
