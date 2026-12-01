//! Repo-defined named subagents (`.twig/agents/<name>.md`, with `.claude/agents/<name>.md`
//! fallback compatibility). Fuses cleanly into the single `subagent(role="<name>")` entrypoint
//! without adding parallel tools or bypassing worktree confinement.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::Role;

const MAX_AGENT_FILE_BYTES: u64 = 16_384;
const MAX_AGENT_INSTRUCTIONS_CHARS: usize = 4_096;
const MAX_CUSTOM_AGENTS: usize = 32;
const MAX_AGENT_PROMPT_LIST_BYTES: usize = 1_024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomAgentDef {
    pub name: String,
    pub description: String,
    pub base_role: Role,
    pub read_only: bool,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub allowed_paths: Vec<String>,
    pub instructions: String,
    pub source: String,
}

fn valid_agent_slug(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 48 {
        return false;
    }
    if !bytes[0].is_ascii_lowercase() && !bytes[0].is_ascii_digit() {
        return false;
    }
    if matches!(name, "code" | "test" | "scout" | "advisor" | "reviewer") {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'_')
}

fn normalize_rel_path(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .replace('\\', "/");
    let norm = cleaned
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_owned();
    if norm.is_empty() || norm.starts_with('/') || norm.contains("..") {
        return None;
    }
    Some(norm)
}

fn parse_list_items(raw: &str) -> Vec<String> {
    let trimmed = raw.trim().trim_start_matches('[').trim_end_matches(']');
    trimmed
        .split(',')
        .map(|s| s.trim().trim_matches(|c| matches!(c, '"' | '\'' | '`')))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn tools_imply_read_only(tools: &[String]) -> bool {
    if tools.is_empty() {
        return false;
    }
    tools.iter().all(|t| {
        matches!(
            t.trim().to_ascii_lowercase().as_str(),
            "read" | "read_file" | "grep" | "glob" | "find" | "ls" | "outline" | "web_fetch" | "web_search" | "search"
        )
    })
}

fn parse_agent_markdown(text: &str, fallback_slug: &str, source: String) -> Option<CustomAgentDef> {
    let mut name = fallback_slug.trim().to_ascii_lowercase();
    let mut description = String::new();
    let mut base_role: Option<Role> = None;
    let mut explicit_read_only: Option<bool> = None;
    let mut model: Option<String> = None;
    let mut effort: Option<String> = None;
    let mut allowed_paths: Vec<String> = Vec::new();
    let mut declared_tools: Vec<String> = Vec::new();

    let mut lines = text.lines().peekable();
    let mut body_lines: Vec<&str> = Vec::new();

    if lines.peek().is_some_and(|l| l.trim() == "---") {
        let _ = lines.next();
        let mut active_list_key: Option<&str> = None;
        for line in lines.by_ref() {
            let trimmed = line.trim();
            if trimmed == "---" {
                break;
            }
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some(item) = trimmed.strip_prefix("- ") {
                match active_list_key {
                    Some("allowed_paths") => {
                        if let Some(p) = normalize_rel_path(item) {
                            allowed_paths.push(p);
                        }
                    }
                    Some("tools") => {
                        let t = item.trim().trim_matches(|c| matches!(c, '"' | '\''));
                        if !t.is_empty() {
                            declared_tools.push(t.to_owned());
                        }
                    }
                    _ => {}
                }
                continue;
            }
            active_list_key = None;
            let Some((raw_k, raw_v)) = trimmed.split_once(':') else {
                continue;
            };
            let key = raw_k.trim().to_ascii_lowercase();
            let val = raw_v.trim().trim_matches(|c| matches!(c, '"' | '\''));
            match key.as_str() {
                "name" if !val.is_empty() => name = val.to_ascii_lowercase(),
                "description" if !val.is_empty() => description = val.to_owned(),
                "base_role" | "role" => {
                    if let Ok(r) = val.to_ascii_lowercase().parse::<Role>() {
                        base_role = Some(r);
                    }
                }
                "read_only" | "readonly" => match val.to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => explicit_read_only = Some(true),
                    "false" | "no" | "0" => explicit_read_only = Some(false),
                    _ => {}
                },
                "model" if !val.is_empty() && !val.eq_ignore_ascii_case("inherit") => {
                    model = Some(val.to_owned());
                }
                "effort" if !val.is_empty() => effort = Some(val.to_ascii_lowercase()),
                "allowed_paths" | "paths" => {
                    if val.is_empty() {
                        active_list_key = Some("allowed_paths");
                    } else {
                        for item in parse_list_items(val) {
                            if let Some(p) = normalize_rel_path(&item) {
                                allowed_paths.push(p);
                            }
                        }
                    }
                }
                "tools" => {
                    if val.is_empty() {
                        active_list_key = Some("tools");
                    } else {
                        declared_tools.extend(parse_list_items(val));
                    }
                }
                _ => {}
            }
        }
        body_lines.extend(lines);
    } else {
        body_lines.extend(lines);
    }

    if !valid_agent_slug(&name) {
        return None;
    }

    let inferred_ro = explicit_read_only
        .unwrap_or_else(|| base_role.is_some_and(Role::read_only) || tools_imply_read_only(&declared_tools));
    let resolved_base = match base_role {
        Some(r) if inferred_ro && !r.read_only() => Role::Scout,
        Some(r) => r,
        None if inferred_ro => Role::Scout,
        None => Role::Code,
    };
    let read_only = inferred_ro || resolved_base.read_only();
    let instructions: String = body_lines
        .join("\n")
        .trim()
        .chars()
        .take(MAX_AGENT_INSTRUCTIONS_CHARS)
        .collect();
    if description.is_empty() {
        description = instructions
            .lines()
            .find(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
            .map(|l| l.trim().chars().take(120).collect())
            .unwrap_or_else(|| format!("Custom {} agent", resolved_base.as_str()));
    }
    allowed_paths.truncate(16);

    Some(CustomAgentDef {
        name,
        description,
        base_role: resolved_base,
        read_only,
        model,
        effort,
        allowed_paths,
        instructions,
        source,
    })
}

fn scan_agents_dir(
    canon_root: &Path,
    rel_dir: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<CustomAgentDef>,
) {
    let dir = canon_root.join(rel_dir);
    let Ok(canon_dir) = dir.canonicalize() else {
        return;
    };
    if !canon_dir.starts_with(canon_root) || !canon_dir.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&canon_dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "md"))
        .collect();
    paths.sort();

    for raw in paths {
        if out.len() >= MAX_CUSTOM_AGENTS {
            break;
        }
        let Ok(canon) = raw.canonicalize() else {
            continue;
        };
        if !canon.starts_with(canon_root) || !canon.is_file() {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&canon) else {
            continue;
        };
        if meta.len() > MAX_AGENT_FILE_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&canon) else {
            continue;
        };
        let fallback_slug = canon
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let source = canon
            .strip_prefix(canon_root)
            .ok()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| format!("{rel_dir}/{fallback_slug}.md"));
        if let Some(def) = parse_agent_markdown(&text, &fallback_slug, source) {
            if seen.insert(def.name.clone()) {
                out.push(def);
            }
        }
    }
}

/// Discover repo-defined custom subagents under `.twig/agents/*.md` (highest precedence)
/// and `.claude/agents/*.md` (compatibility fallback), strictly confined to `worktree`.
pub fn discover_custom_agents(worktree: &Path) -> Vec<CustomAgentDef> {
    let Ok(canon_root) = worktree.canonicalize() else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    scan_agents_dir(&canon_root, ".twig/agents", &mut seen, &mut out);
    scan_agents_dir(&canon_root, ".claude/agents", &mut seen, &mut out);
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn resolve_custom_agent(worktree: &Path, name: &str) -> Option<CustomAgentDef> {
    let key = name.trim().to_ascii_lowercase();
    if !valid_agent_slug(&key) {
        return None;
    }
    discover_custom_agents(worktree)
        .into_iter()
        .find(|a| a.name == key)
}

/// Render a compact, prompt-cache-friendly summary of repo-defined custom subagents
/// for the initial system prompt. Returns `None` when no custom agents exist.
pub fn format_custom_agents_prompt(worktree: &Path) -> Option<String> {
    let agents = discover_custom_agents(worktree);
    if agents.is_empty() {
        return None;
    }
    let mut out = String::from(
        "Repo-defined named subagents (invoke via `subagent(role=\"<name>\", task=...)`):\n",
    );
    for a in agents {
        let mode = if a.read_only { "read-only" } else { "write" };
        let scope = if a.allowed_paths.is_empty() {
            String::new()
        } else {
            format!(", paths: {}", a.allowed_paths.join(", "))
        };
        let line = format!(
            "- `{}` ({}, base={}{}): {}\n",
            a.name,
            mode,
            a.base_role.as_str(),
            scope,
            a.description.chars().take(96).collect::<String>()
        );
        if out.len() + line.len() > MAX_AGENT_PROMPT_LIST_BYTES {
            break;
        }
        out.push_str(&line);
    }
    Some(out.trim_end().to_owned())
}

/// Check whether `candidate` falls inside any prefix in `parent_bounds`.
pub fn path_within_bounds(candidate: &str, parent_bounds: &[String]) -> bool {
    parent_bounds.iter().any(|b| {
        candidate == b
            || candidate
                .strip_prefix(b.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_twig_and_claude_agents_with_precedence_and_confinement() {
        let base = std::env::temp_dir().join(format!(
            "twig-agents-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join(".twig/agents")).unwrap();
        std::fs::create_dir_all(repo.join(".claude/agents")).unwrap();

        std::fs::write(
            repo.join(".twig/agents/db-reviewer.md"),
            "---\nname: db-reviewer\ndescription: Read-only DB migration auditor\nbase_role: reviewer\nread_only: true\nallowed_paths: [migrations, src/db]\neffort: high\n---\nAudit SQL migrations for lock hazards and missing rollbacks.\n",
        )
        .unwrap();
        std::fs::write(
            repo.join(".claude/agents/db-reviewer.md"),
            "---\ndescription: Shadowed duplicate\n---\nShould be shadowed.\n",
        )
        .unwrap();
        std::fs::write(
            repo.join(".claude/agents/sec-auditor.md"),
            "---\ndescription: Security scanner\ntools: Read, Grep, Glob\n---\nCheck auth boundaries.\n",
        )
        .unwrap();
        // Built-in role collision must be ignored
        std::fs::write(
            repo.join(".twig/agents/code.md"),
            "---\nname: code\ndescription: Illegal override\n---\nNo.\n",
        )
        .unwrap();

        let agents = discover_custom_agents(&repo);
        assert_eq!(agents.len(), 2);
        let db = resolve_custom_agent(&repo, "db-reviewer").expect("db-reviewer");
        assert_eq!(db.base_role, Role::Reviewer);
        assert!(db.read_only);
        assert_eq!(db.allowed_paths, vec!["migrations", "src/db"]);
        assert_eq!(db.effort.as_deref(), Some("high"));
        assert!(db.source.ends_with(".twig/agents/db-reviewer.md"));

        let sec = resolve_custom_agent(&repo, "sec-auditor").expect("sec-auditor");
        assert_eq!(sec.base_role, Role::Scout);
        assert!(sec.read_only);
        assert!(path_within_bounds("src/db/pool.rs", &db.allowed_paths));
        assert!(!path_within_bounds("src/web/mod.rs", &db.allowed_paths));

        let prompt = format_custom_agents_prompt(&repo).expect("prompt");
        assert!(prompt.contains("`db-reviewer`"));
        assert!(prompt.contains("`sec-auditor`"));

        let _ = std::fs::remove_dir_all(&base);
    }
}
