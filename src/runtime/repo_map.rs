//! Frozen initial lightweight Repo Map (`<= 2 KiB`) injected once at session init
//! alongside `AGENTS.md` so large repositories get immediate file + symbol orientation
//! without breaking KV prompt caching across turns.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use super::policy::is_sensitive_secret_path;

const MAX_SCAN_FILES: usize = 600;
const MAX_LARGE_REPO_READS: usize = 180;
const MAX_FILE_BYTES: u64 = 96 * 1024;
const MAX_REPO_MAP_FILES: usize = 22;
const MAX_REPO_MAP_BYTES: usize = 2_048;

fn is_bulk_noise_rel(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    for seg in low.split('/') {
        if matches!(
            seg,
            "locale"
                | "locales"
                | "migrations"
                | "fixtures"
                | "vendor"
                | "third_party"
                | "node_modules"
                | "testdata"
                | "snapshots"
                | "docs"
        ) {
            return true;
        }
    }
    false
}

fn is_test_rel(rel: &str) -> bool {
    let low = rel.to_ascii_lowercase();
    low.starts_with("tests/")
        || low.starts_with("test/")
        || low.contains("/tests/")
        || low.contains("/__tests__/")
        || low.ends_with("_test.py")
        || low.ends_with("_test.rs")
        || low.ends_with("_test.go")
        || low.ends_with(".test.ts")
        || low.ends_with(".spec.ts")
}

fn is_code_ext(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "ts"
            | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "py"
            | "go"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "java"
            | "kt"
            | "swift"
    )
}

fn is_ignored_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "target"
            | "node_modules"
            | "dist"
            | "build"
            | ".venv"
            | "venv"
            | "vendor"
            | ".next"
            | "out"
            | "coverage"
            | "__pycache__"
            | ".twig"
    )
}

fn collect_code_files(canon_root: &Path, churn: &HashMap<String, usize>) -> Vec<(String, PathBuf)> {
    // Prefer `git ls-files` for tracked repo files (fast, respects .gitignore).
    if let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(canon_root)
        .args(["ls-files", "-z"])
        .output()
    {
        if out.status.success() && !out.stdout.is_empty() {
            let mut rels: Vec<String> = Vec::new();
            for raw in out.stdout.split(|b| *b == 0) {
                let rel = String::from_utf8_lossy(raw).replace('\\', "/");
                if rel.is_empty() || rel.contains("..") || is_sensitive_secret_path(&rel) {
                    continue;
                }
                let ext = Path::new(&rel)
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if is_code_ext(ext) {
                    rels.push(rel);
                }
            }
            let is_large = rels.len() > 240;
            if is_large {
                rels.retain(|r| churn.contains_key(r) || !is_bulk_noise_rel(r));
                rels.sort_by(|a, b| {
                    let ca = churn.get(a).copied().unwrap_or(0);
                    let cb = churn.get(b).copied().unwrap_or(0);
                    let ta = usize::from(is_test_rel(a));
                    let tb = usize::from(is_test_rel(b));
                    let da = a.bytes().filter(|&c| c == b'/').count();
                    let db = b.bytes().filter(|&c| c == b'/').count();
                    cb.cmp(&ca)
                        .then_with(|| ta.cmp(&tb))
                        .then_with(|| da.cmp(&db))
                        .then_with(|| a.cmp(b))
                });
            }
            let cap = if is_large {
                MAX_LARGE_REPO_READS
            } else {
                MAX_SCAN_FILES
            };
            let mut files = Vec::new();
            for rel in rels {
                if files.len() >= cap {
                    break;
                }
                let abs = canon_root.join(&rel);
                let Ok(smeta) = std::fs::symlink_metadata(&abs) else {
                    continue;
                };
                if smeta.file_type().is_symlink() {
                    if let Ok(canon) = abs.canonicalize() {
                        if canon.starts_with(canon_root) && canon.is_file() {
                            files.push((rel, canon));
                        }
                    }
                } else if smeta.is_file() {
                    files.push((rel, abs));
                }
            }
            if !files.is_empty() {
                return files;
            }
        }
    }

    // Fallback bounded walk for non-git workspaces.
    let mut files = Vec::new();
    let mut stack = vec![canon_root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if files.len() >= MAX_SCAN_FILES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if files.len() >= MAX_SCAN_FILES {
                break;
            }
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if p.is_dir() {
                if !is_ignored_dir(name) && !p.is_symlink() {
                    stack.push(p);
                }
                continue;
            }
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
            if !is_code_ext(ext) {
                continue;
            }
            let Ok(canon) = p.canonicalize() else {
                continue;
            };
            if !canon.starts_with(canon_root) || !canon.is_file() {
                continue;
            }
            let Ok(rel_p) = canon.strip_prefix(canon_root) else {
                continue;
            };
            let rel = rel_p.to_string_lossy().replace('\\', "/");
            if !is_sensitive_secret_path(&rel) {
                files.push((rel, canon));
            }
        }
    }
    files
}

fn recent_git_churn(canon_root: &Path) -> HashMap<String, usize> {
    let mut churn = HashMap::new();
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(canon_root)
        .args(["log", "-n", "40", "--name-only", "--pretty=format:"])
        .output()
    else {
        return churn;
    };
    if !out.status.success() {
        return churn;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let rel = line.trim().replace('\\', "/");
        if !rel.is_empty() {
            *churn.entry(rel).or_insert(0) += 1;
        }
    }
    churn
}

fn take_ident(s: &str) -> Option<&str> {
    let trimmed = s.trim_start();
    let end = trimmed
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(trimmed.len());
    let ident = &trimmed[..end];
    (!ident.is_empty() && !ident.starts_with(char::is_numeric)).then_some(ident)
}

fn extract_top_symbols_and_imports(text: &str, ext: &str) -> (Vec<String>, Vec<String>) {
    let mut syms = Vec::new();
    let mut import_tokens = Vec::new();
    for raw in text.lines().take(600) {
        let t = raw.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with('#') {
            continue;
        }
        // Collect lightweight import references for dependency-centrality scoring.
        if t.starts_with("use ")
            || t.starts_with("mod ")
            || t.starts_with("import ")
            || t.starts_with("from ")
            || t.contains("require(")
        {
            for tok in t.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                if tok.len() >= 3
                    && !matches!(
                        tok,
                        "use" | "mod" | "pub" | "crate" | "super" | "self" | "std" | "import" | "from" | "require" | "export" | "default" | "const" | "let"
                    )
                {
                    import_tokens.push(tok.to_owned());
                }
            }
        }
        if syms.len() >= 6 {
            continue;
        }
        let candidate = match ext {
            "rs" => {
                let s = t
                    .strip_prefix("pub(crate) ")
                    .or_else(|| t.strip_prefix("pub(super) "))
                    .or_else(|| t.strip_prefix("pub "))
                    .unwrap_or(t);
                let s = s.strip_prefix("async ").unwrap_or(s);
                s.strip_prefix("fn ")
                    .or_else(|| s.strip_prefix("struct "))
                    .or_else(|| s.strip_prefix("enum "))
                    .or_else(|| s.strip_prefix("trait "))
                    .and_then(take_ident)
            }
            "ts" | "tsx" | "js" | "jsx" | "mjs" => {
                let s = t.strip_prefix("export default ")
                    .or_else(|| t.strip_prefix("export "))
                    .unwrap_or(t);
                let s = s.strip_prefix("async ").unwrap_or(s);
                s.strip_prefix("function ")
                    .or_else(|| s.strip_prefix("class "))
                    .or_else(|| s.strip_prefix("interface "))
                    .or_else(|| s.strip_prefix("type "))
                    .and_then(take_ident)
            }
            "py" => {
                if raw.starts_with(' ') || raw.starts_with('\t') {
                    None
                } else {
                    let s = t.strip_prefix("async ").unwrap_or(t);
                    s.strip_prefix("def ")
                        .or_else(|| s.strip_prefix("class "))
                        .and_then(take_ident)
                }
            }
            "go" => t
                .strip_prefix("func ")
                .and_then(|rest| {
                    if let Some(after_recv) = rest.strip_prefix('(') {
                        after_recv.split_once(')').map(|(_, r)| r.trim_start())
                    } else {
                        Some(rest)
                    }
                })
                .or_else(|| t.strip_prefix("type "))
                .and_then(take_ident),
            _ => t
                .strip_prefix("class ")
                .or_else(|| t.strip_prefix("struct "))
                .or_else(|| t.strip_prefix("interface "))
                .and_then(take_ident),
        };
        if let Some(name) = candidate {
            if !matches!(name, "tests" | "test" | "new" | "default")
                && !syms.iter().any(|existing| existing == name)
            {
                syms.push(name.to_owned());
            }
        }
    }
    (syms, import_tokens)
}

/// Determine whether `worktree` looks like an actual software project workspace rather than
/// `$HOME`, a filesystem root, or a miscellaneous non-project directory.
pub fn is_project_workspace(worktree: &Path) -> (bool, Option<&'static str>) {
    let Ok(canon) = worktree.canonicalize() else {
        return (false, Some("missing_path"));
    };
    if canon.parent().is_none() {
        return (false, Some("filesystem_root"));
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if let Ok(canon_home) = home.canonicalize() {
            if canon == canon_home {
                return (false, Some("home_directory"));
            }
        }
    }
    if let Ok(canon_tmp) = std::env::temp_dir().canonicalize() {
        if canon == canon_tmp {
            return (false, Some("temp_directory"));
        }
    }
    const MARKERS: &[&str] = &[
        ".git",
        ".twig",
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "go.mod",
        "Makefile",
        "CMakeLists.txt",
        "pom.xml",
        "build.gradle",
        "Gemfile",
        "composer.json",
        "mix.exs",
        "deno.json",
        "bot.json",
    ];
    if MARKERS.iter().any(|m| canon.join(m).exists()) {
        return (true, None);
    }
    (false, Some("no_project_marker"))
}

/// Build a compact (`<= 2 KiB`), deterministic initial Repo Map ranked by recent git
/// churn, dependency-import centrality, and exported symbol density.
pub fn build_frozen_repo_map(worktree: &Path) -> Option<String> {
    if std::env::var_os("TWIG_NO_REPO_MAP").is_some() {
        return None;
    }
    if !is_project_workspace(worktree).0 {
        return None;
    }
    let canon_root = worktree.canonicalize().ok()?;
    let churn = recent_git_churn(&canon_root);
    let files = collect_code_files(&canon_root, &churn);
    if files.is_empty() {
        return None;
    }

    struct Entry {
        rel: String,
        stem: String,
        syms: Vec<String>,
        base_score: usize,
    }

    let mut entries = Vec::new();
    let mut mention_counts: HashMap<String, usize> = HashMap::new();

    for (rel, abs) in files {
        let Ok(meta) = std::fs::metadata(&abs) else {
            continue;
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let ext = abs.extension().and_then(|s| s.to_str()).unwrap_or("");
        let (syms, imports) = extract_top_symbols_and_imports(&text, ext);
        for tok in imports {
            *mention_counts.entry(tok).or_insert(0) += 1;
        }
        if syms.is_empty() {
            continue;
        }
        let stem = abs
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        let entry_bonus = if matches!(
            stem.as_str(),
            "main" | "lib" | "mod" | "index" | "app" | "server" | "cli" | "router"
        ) {
            4
        } else {
            0
        };
        let churn_score = churn.get(&rel).copied().unwrap_or(0).min(6) * 3;
        let sym_score = syms.len().min(6);
        entries.push(Entry {
            rel,
            stem,
            syms,
            base_score: entry_bonus + churn_score + sym_score,
        });
    }

    if entries.is_empty() {
        return None;
    }

    let mut ranked: Vec<(usize, Entry)> = entries
        .into_iter()
        .map(|e| {
            let ref_bonus = if e.stem.len() >= 3 && e.stem != "mod" && e.stem != "index" {
                mention_counts.get(&e.stem).copied().unwrap_or(0).min(8) * 2
            } else {
                0
            };
            (e.base_score + ref_bonus, e)
        })
        .collect();

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.rel.cmp(&b.1.rel)));

    let mut out = String::from(
        "Frozen initial repo map (top files by dependency centrality and recent churn; use `outline` / `grep` for full detail):\n",
    );
    let mut included = 0usize;
    for (_, e) in ranked {
        if included >= MAX_REPO_MAP_FILES {
            break;
        }
        let line = format!("- {}: {}\n", e.rel, e.syms.join(", "));
        if out.len() + line.len() > MAX_REPO_MAP_BYTES {
            break;
        }
        out.push_str(&line);
        included += 1;
    }
    (included > 0).then(|| out.trim_end().to_owned())
}

/// Bind a turn's verification status to the exact workspace, Git HEAD, final diff summary,
/// and acceptance command exit code so "command ran" and "final diff verified" stay distinct.
pub fn build_verification_receipt(
    worktree: &Path,
    command: Option<&str>,
    exit_code: Option<i32>,
    passed: Option<bool>,
) -> Value {
    let wt = worktree
        .canonicalize()
        .unwrap_or_else(|_| worktree.to_path_buf());
    let head_sha = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());
    let diff_stat = Command::new("git")
        .arg("-C")
        .arg(&wt)
        .args(["diff", "HEAD", "--shortstat"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty());
    json!({
        "worktree": wt.display().to_string(),
        "head_sha": head_sha,
        "diff_stat": diff_stat,
        "command": command,
        "exit_code": exit_code,
        "passed": passed,
    })
}

const MAX_PINNED_FILES: usize = 6;
const MAX_PIN_FILE_CHARS: usize = 4_096;
const MAX_PIN_TOTAL_CHARS: usize = 16_384;

/// Resolve and confine a user-pinned focus file inside `worktree`, rejecting secrets and traversal.
pub fn normalize_pin_path(worktree: &Path, raw: &str) -> Result<String, String> {
    let cleaned = raw
        .trim()
        .trim_start_matches('@')
        .trim_matches(|c| matches!(c, '"' | '\'' | '`'))
        .replace('\\', "/");
    if cleaned.is_empty() {
        return Err("path cannot be empty".into());
    }
    let canon_root = worktree
        .canonicalize()
        .map_err(|e| format!("cannot canonicalize worktree: {e}"))?;
    let candidate = if Path::new(&cleaned).is_absolute() {
        PathBuf::from(&cleaned)
    } else {
        canon_root.join(&cleaned)
    };
    let canon = candidate
        .canonicalize()
        .map_err(|_| format!("pinned file not found: {cleaned}"))?;
    if !canon.starts_with(&canon_root) || !canon.is_file() {
        return Err(format!("refused: {cleaned} escapes repository root or is not a file"));
    }
    let rel = canon
        .strip_prefix(&canon_root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or(cleaned);
    if is_sensitive_secret_path(&rel) {
        return Err(format!("refused: {rel} matches sensitive secret denylist"));
    }
    Ok(rel)
}

/// Handle `/pin <path...>`, `/unpin <path|all>`, and `/pins` slash commands in-place.
pub fn handle_pin_command(
    worktree: &Path,
    pins: &mut Vec<String>,
    input: &str,
) -> Option<Result<String, String>> {
    let trimmed = input.trim();
    if trimmed == "/pins" {
        return Some(Ok(if pins.is_empty() {
            "No focus files pinned. Use `/pin <path>` to lock 1..6 files into session context."
                .into()
        } else {
            format!("Pinned focus files ({}/{}):\n- {}", pins.len(), MAX_PINNED_FILES, pins.join("\n- "))
        }));
    }
    if let Some(rest) = trimmed.strip_prefix("/pin ") {
        let mut added = Vec::new();
        for tok in rest.split_whitespace() {
            match normalize_pin_path(worktree, tok) {
                Ok(rel) => {
                    if !pins.contains(&rel) {
                        if pins.len() >= MAX_PINNED_FILES {
                            return Some(Err(format!(
                                "pin limit reached ({MAX_PINNED_FILES} files); unpin one first via `/unpin <path>`"
                            )));
                        }
                        pins.push(rel.clone());
                        added.push(rel);
                    }
                }
                Err(e) => return Some(Err(e)),
            }
        }
        return Some(Ok(format!(
            "Pinned {} ({}/{} active): {}",
            if added.is_empty() { "already present" } else { "focus file(s)" },
            pins.len(),
            MAX_PINNED_FILES,
            pins.join(", ")
        )));
    }
    if let Some(rest) = trimmed.strip_prefix("/unpin") {
        let arg = rest.trim();
        if arg.is_empty() || arg.eq_ignore_ascii_case("all") {
            let n = pins.len();
            pins.clear();
            return Some(Ok(format!("Cleared {n} pinned focus file(s).")));
        }
        let target = arg.trim_start_matches('@').replace('\\', "/");
        let before = pins.len();
        pins.retain(|p| p != &target && !p.ends_with(&format!("/{target}")));
        let removed = before - pins.len();
        return Some(Ok(if removed > 0 {
            format!("Unpinned {target} ({} remaining).", pins.len())
        } else {
            format!("{target} was not pinned.")
        }));
    }
    None
}

/// Format explicitly pinned session focus files as a bounded dynamic turn reminder
/// so frozen system prompt KV caching stays untouched.
pub fn format_pinned_files_context(worktree: &Path, pinned: &[String]) -> Option<String> {
    if pinned.is_empty() {
        return None;
    }
    let canon_root = worktree.canonicalize().ok()?;
    let mut out = String::from(
        "[Pinned Focus Files — explicit user context perimeter; prioritize these files before broad repo search]\n",
    );
    let mut included = 0usize;
    for rel in pinned.iter().take(MAX_PINNED_FILES) {
        if is_sensitive_secret_path(rel) {
            continue;
        }
        let Ok(canon) = canon_root.join(rel).canonicalize() else {
            continue;
        };
        if !canon.starts_with(&canon_root) || !canon.is_file() {
            continue;
        }
        let Ok(body) = std::fs::read_to_string(&canon) else {
            continue;
        };
        let ext = canon.extension().and_then(|e| e.to_str()).unwrap_or("");
        let clipped: String = body.chars().take(MAX_PIN_FILE_CHARS).collect();
        let trunc = if body.chars().count() > MAX_PIN_FILE_CHARS {
            "\n// [truncated]"
        } else {
            ""
        };
        let block = format!("\n### {rel}\n```{ext}\n{clipped}{trunc}\n```\n");
        if out.len() + block.len() > MAX_PIN_TOTAL_CHARS {
            break;
        }
        out.push_str(&block);
        included += 1;
    }
    (included > 0).then(|| out.trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_bounded_dependency_ranked_repo_map_and_skips_secrets() {
        let base = std::env::temp_dir().join(format!(
            "twig-repomap-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        std::fs::write(
            repo.join("src/engine.rs"),
            "pub struct Engine;\npub fn run_pipeline() {}\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("src/main.rs"),
            "mod engine;\nuse engine::Engine;\nfn main() { engine::run_pipeline(); }\n",
        )
        .unwrap();
        std::fs::write(
            repo.join("src/api.rs"),
            "use crate::engine::Engine;\npub fn serve_http() {}\n",
        )
        .unwrap();
        std::fs::write(repo.join(".env"), "API_KEY=secret\n").unwrap();

        let map = build_frozen_repo_map(&repo).expect("repo map");
        assert!(map.len() <= MAX_REPO_MAP_BYTES);
        assert!(map.contains("src/engine.rs: Engine, run_pipeline"));
        assert!(map.contains("src/main.rs: main"));
        assert!(!map.contains(".env"));
        // engine.rs is referenced by both main.rs and api.rs, so it ranks near the top
        let engine_pos = map.find("src/engine.rs").unwrap();
        let api_pos = map.find("src/api.rs").unwrap();
        assert!(engine_pos < api_pos, "expected engine.rs to outrank api.rs:\n{map}");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn skips_home_directory_and_non_project_folders() {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let (ok, reason) = is_project_workspace(&home);
            assert!(!ok);
            assert_eq!(reason, Some("home_directory"));
            assert!(build_frozen_repo_map(&home).is_none());
        }
        let bare = std::env::temp_dir().join(format!(
            "twig-bare-dir-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&bare).unwrap();
        std::fs::write(bare.join("random.rs"), "pub fn noise() {}\n").unwrap();
        assert_eq!(is_project_workspace(&bare), (false, Some("no_project_marker")));
        assert!(build_frozen_repo_map(&bare).is_none());
        let _ = std::fs::remove_dir_all(&bare);
    }

    #[test]
    fn pin_commands_confine_paths_block_secrets_and_format_context() {
        let base = std::env::temp_dir().join(format!(
            "twig-pins-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let repo = base.join("repo");
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/core.rs"), "pub fn core() -> i32 { 7 }\n").unwrap();
        std::fs::write(repo.join(".env"), "SECRET=1\n").unwrap();
        std::fs::write(base.join("out.txt"), "nope\n").unwrap();

        let mut pins = Vec::new();
        assert!(handle_pin_command(&repo, &mut pins, "/pin ../out.txt").unwrap().is_err());
        assert!(handle_pin_command(&repo, &mut pins, "/pin .env").unwrap().is_err());
        let ok = handle_pin_command(&repo, &mut pins, "/pin @src/core.rs").unwrap().unwrap();
        assert!(ok.contains("src/core.rs"));
        assert_eq!(pins, vec!["src/core.rs"]);

        let ctx = format_pinned_files_context(&repo, &pins).expect("pinned ctx");
        assert!(ctx.contains("Pinned Focus Files"));
        assert!(ctx.contains("pub fn core() -> i32 { 7 }"));

        let list = handle_pin_command(&repo, &mut pins, "/pins").unwrap().unwrap();
        assert!(list.contains("src/core.rs"));
        let _ = handle_pin_command(&repo, &mut pins, "/unpin all").unwrap().unwrap();
        assert!(pins.is_empty());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn large_git_repo_skips_bulk_locale_dirs_in_favor_of_core_modules() {
        let base = std::env::temp_dir().join(format!("twig-large-rmap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("a_pkg/locale")).unwrap();
        std::fs::create_dir_all(base.join("z_core")).unwrap();
        std::fs::write(base.join("pyproject.toml"), "[project]\nname = \"big\"\n").unwrap();
        for i in 0..250 {
            std::fs::write(
                base.join(format!("a_pkg/locale/lang_{i:03}.py")),
                format!("def tr_{i}() -> str:\n    return 'x'\n"),
            )
            .unwrap();
        }
        std::fs::write(
            base.join("z_core/router.py"),
            "class HttpRouter:\n    pass\ndef dispatch_request(req):\n    return req\n",
        )
        .unwrap();
        let _ = Command::new("git").arg("init").current_dir(&base).output();
        let _ = Command::new("git").args(["add", "."]).current_dir(&base).output();
        let map = build_frozen_repo_map(&base).expect("large repo map");
        assert!(map.contains("z_core/router.py"), "map missed core module:\n{map}");
        assert!(!map.contains("a_pkg/locale/"), "map leaked bulk locale noise:\n{map}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
