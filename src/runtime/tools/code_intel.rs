//! Structural code intelligence (`outline` tool): symbol maps, caller/definition
//! cross-reference tracing (`symbol`), module dependency extraction (`deps`),
//! and optional Language Server (`lsp`) delegation.

use std::path::Path;

use super::fs::{collect_files, resolve_existing_under, MAX_GREP_FILE_BYTES};

const MAX_OUTLINE_SYMBOLS_FILE: usize = 200;
const MAX_OUTLINE_SYMBOLS_DIR: usize = 180;

/// Zero-dependency structural symbol map, caller/definition cross-reference tracer (`symbol`),
/// and module import/dependency extractor (`deps`) for codebase reverse-comprehension.
pub(super) fn outline_stateless(
    worktree: &Path,
    subpath: Option<&str>,
    symbol: Option<&str>,
    deps: bool,
    use_lsp: bool,
    mode: Option<&str>,
) -> (String, Option<i32>) {
    let target_arg = subpath.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(".");
    let (root, base) = match resolve_existing_under(worktree, target_arg) {
        Ok(v) => v,
        Err(e) => return (e, None),
    };
    let mode_norm = mode
        .map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| !m.is_empty());
    match mode_norm.as_deref() {
        Some("hierarchy") => return trace_type_hierarchy(&root, &base, target_arg, symbol),
        Some("xrefs") => {
            let Some(sym) = symbol.map(str::trim).filter(|s| !s.is_empty()) else {
                return ("outline error: mode=\"xrefs\" requires `symbol`".into(), Some(1));
            };
            return trace_symbol_xrefs(&root, &base, sym);
        }
        Some("deps") => {
            return outline_heuristic(&root, &base, target_arg, None, true);
        }
        Some("symbols") => {
            let mut lsp_fallback_note: Option<String> = None;
            if use_lsp {
                match super::lsp::query_lsp(&root, &base, None) {
                    Ok(lsp_out) => return (lsp_out, Some(0)),
                    Err(reason) => lsp_fallback_note = Some(format!("[LSP fallback: {reason}]\n\n")),
                }
            }
            let (body, code) = outline_heuristic(&root, &base, target_arg, None, deps);
            return match lsp_fallback_note {
                Some(prefix) => (format!("{prefix}{body}"), code),
                None => (body, code),
            };
        }
        Some(other) => {
            return (
                format!("outline error: unknown mode {other:?}; expected symbols, xrefs, deps, or hierarchy"),
                Some(1),
            );
        }
        None => {}
    }
    let mut lsp_fallback_note: Option<String> = None;
    if use_lsp && !deps {
        match super::lsp::query_lsp(&root, &base, symbol) {
            Ok(lsp_out) => return (lsp_out, Some(0)),
            Err(reason) => lsp_fallback_note = Some(format!("[LSP fallback: {reason}]\n\n")),
        }
    }
    let (body, code) = outline_heuristic(&root, &base, target_arg, symbol, deps);
    match lsp_fallback_note {
        Some(prefix) => (format!("{prefix}{body}"), code),
        None => (body, code),
    }
}

fn outline_heuristic(
    root: &Path,
    base: &Path,
    target_arg: &str,
    symbol: Option<&str>,
    deps: bool,
) -> (String, Option<i32>) {
    if let Some(sym) = symbol.map(str::trim).filter(|s| !s.is_empty()) {
        return trace_symbol_xrefs(root, base, sym);
    }
    if base.is_file() {
        let rel_file = base
            .strip_prefix(root)
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| target_arg.to_owned());
        if super::super::policy::is_sensitive_secret_path(&rel_file) {
            return (
                format!("refused: outline on secret file {target_arg} is blocked"),
                None,
            );
        }
        let Ok(text) = std::fs::read_to_string(base) else {
            return (format!("{target_arg}: unreadable or binary file"), None);
        };
        let ext = base.extension().and_then(|s| s.to_str()).unwrap_or("");
        let mut sections = Vec::new();
        if deps {
            let imports = extract_file_deps(&text, ext, 48);
            if !imports.is_empty() {
                sections.push(format!("### Imports / Dependencies\n{}", imports.join("\n")));
            }
        }
        let mut syms = extract_file_symbols(&text, ext, MAX_OUTLINE_SYMBOLS_FILE);
        if syms.len() >= MAX_OUTLINE_SYMBOLS_FILE {
            syms.push(format!("[capped at {MAX_OUTLINE_SYMBOLS_FILE} symbols]"));
        }
        if !syms.is_empty() {
            sections.push(syms.join("\n"));
        }
        if sections.is_empty() {
            return (format!("no structural symbols detected in {target_arg}"), Some(0));
        }
        return (sections.join("\n\n"), Some(0));
    }

    let mut files = Vec::new();
    collect_files(base, root, &mut files);
    files.sort();

    let mut out = Vec::new();
    let mut total_syms = 0usize;
    let mut capped = false;
    for (rel, abs) in files {
        if super::super::policy::is_sensitive_secret_path(&rel) {
            continue;
        }
        let ext = abs.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !matches!(
            ext,
            "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "py" | "go" | "c" | "h" | "cpp" | "hpp" | "java" | "kt" | "swift"
        ) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&abs) else {
            continue;
        };
        if meta.len() > MAX_GREP_FILE_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&abs) else {
            continue;
        };
        let rem = MAX_OUTLINE_SYMBOLS_DIR.saturating_sub(total_syms);
        if rem == 0 {
            capped = true;
            break;
        }
        let imports = if deps {
            extract_file_deps(&text, ext, 10)
        } else {
            Vec::new()
        };
        let syms = extract_file_symbols(&text, ext, rem.min(24));
        if syms.is_empty() && imports.is_empty() {
            continue;
        }
        total_syms += syms.len().max(1);
        let mut block = format!("## {rel}");
        if !imports.is_empty() {
            block.push_str(&format!("\n  deps: {}", imports.join(", ")));
        }
        if !syms.is_empty() {
            block.push_str(&format!("\n{}", syms.join("\n")));
        }
        out.push(block);
    }
    if out.is_empty() {
        return (format!("no source symbols found under {target_arg}"), Some(0));
    }
    if capped {
        out.push(format!(
            "[capped at {MAX_OUTLINE_SYMBOLS_DIR} symbols; pass a narrower `path` for full detail]"
        ));
    }
    (out.join("\n\n"), Some(0))
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn contains_ident(hay: &str, ident: &str) -> bool {
    let hb = hay.as_bytes();
    let nb = ident.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    let mut pos = 0usize;
    while let Some(rel) = hay[pos..].find(ident) {
        let idx = pos + rel;
        let end = idx + nb.len();
        let prev_ok = idx == 0 || !is_ident_byte(hb[idx - 1]);
        let next_ok = end == hb.len() || !is_ident_byte(hb[end]);
        if prev_ok && next_ok {
            return true;
        }
        pos = idx + hay[idx..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

fn is_symbol_def_of(trimmed: &str, sym: &str) -> bool {
    for kw in [
        "fn ",
        "struct ",
        "enum ",
        "trait ",
        "type ",
        "const ",
        "static ",
        "mod ",
        "def ",
        "class ",
        "function ",
        "interface ",
        "func ",
    ] {
        if let Some((_, after)) = trimmed.split_once(kw) {
            let rest = after.trim_start();
            let rest = if kw == "func " && rest.starts_with('(') {
                rest.split_once(')').map(|(_, r)| r.trim_start()).unwrap_or(rest)
            } else {
                rest
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name == sym {
                return true;
            }
        }
    }
    false
}

fn extract_scope_label(trimmed: &str, ext: &str) -> Option<String> {
    if extract_file_symbols(trimmed, ext, 1).is_empty() {
        return None;
    }
    for kw in [
        "fn ", "def ", "function ", "func ", "impl ", "impl<", "class ", "struct ", "trait ",
    ] {
        if let Some((_, after)) = trimmed.split_once(kw) {
            let clean: String = after
                .split(['(', '{', ':', ';'])
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .take(48)
                .collect();
            if !clean.is_empty() {
                let tag = kw.trim().trim_end_matches('<');
                return Some(format!("{tag} {clean}"));
            }
        }
    }
    None
}

fn sanitize_code_line(raw: &str, ext: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut in_str: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str("  ");
                i += 2;
                continue;
            }
            if b == q {
                in_str = None;
                out.push(q as char);
            } else {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            break;
        }
        if ext == "py" && b == b'#' {
            break;
        }
        if b == b'"' {
            in_str = Some(b'"');
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'\'' && ext != "rs" {
            in_str = Some(b'\'');
            out.push('\'');
            i += 1;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn trace_symbol_xrefs(root: &Path, base: &Path, sym: &str) -> (String, Option<i32>) {
    let mut files = Vec::new();
    collect_files(base, root, &mut files);
    files.sort();

    let mut defs = Vec::new();
    let mut refs = Vec::new();

    for (rel, abs) in files {
        if super::super::policy::is_sensitive_secret_path(&rel) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&abs) else {
            continue;
        };
        if meta.len() > MAX_GREP_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&abs) else {
            continue;
        };
        if bytes.iter().take(512).any(|&b| b == 0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let ext = abs.extension().and_then(|s| s.to_str()).unwrap_or("");
        let mut scope_stack: Vec<(String, usize)> = Vec::new();
        let mut brace_depth = 0usize;

        for (idx, raw_line) in text.lines().enumerate() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("//")
                || trimmed.starts_with("/*")
                || trimmed.starts_with('*')
                || (ext == "py" && trimmed.starts_with('#'))
            {
                continue;
            }
            let sanitized = sanitize_code_line(raw_line, ext);
            let clean_trim = sanitized.trim();
            let indent = raw_line.bytes().take_while(|&b| b == b' ' || b == b'\t').count();

            if ext == "py" {
                while scope_stack.last().is_some_and(|(_, d)| indent <= *d) {
                    scope_stack.pop();
                }
            } else {
                let leading_closes = clean_trim.bytes().take_while(|&b| b == b'}').count();
                let pre_depth = brace_depth.saturating_sub(leading_closes);
                while scope_stack.last().is_some_and(|(_, d)| pre_depth <= *d) {
                    scope_stack.pop();
                }
            }

            let active_ctx = if scope_stack.is_empty() {
                "top-level".to_owned()
            } else {
                scope_stack
                    .iter()
                    .map(|(s, _)| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" :: ")
            };

            let opens = clean_trim.bytes().filter(|&b| b == b'{').count();
            let closes = clean_trim.bytes().filter(|&b| b == b'}').count();
            let next_depth = (brace_depth + opens).saturating_sub(closes);

            if let Some(next_scope) = extract_scope_label(clean_trim, ext) {
                if ext == "py" {
                    scope_stack.push((next_scope, indent));
                } else if opens > closes {
                    scope_stack.push((next_scope, brace_depth));
                }
            }
            brace_depth = next_depth;

            if !contains_ident(clean_trim, sym) {
                continue;
            }
            let display_line = trimmed.split("//").next().unwrap_or(trimmed).trim_end();
            let snippet: String = display_line.chars().take(120).collect();
            if is_symbol_def_of(clean_trim, sym) {
                if defs.len() < 40 {
                    defs.push(format!("[def] {rel}:{}: {snippet}", idx + 1));
                }
            } else if refs.len() < 80 {
                refs.push(format!("[in {active_ctx}] {rel}:{}: {snippet}", idx + 1));
            }
        }
    }

    if defs.is_empty() && refs.is_empty() {
        return (
            format!("no definitions or references found for identifier {sym:?}"),
            Some(0),
        );
    }
    let mut sections = Vec::new();
    if !defs.is_empty() {
        sections.push(format!(
            "### Definitions of `{sym}` ({})\n{}",
            defs.len(),
            defs.join("\n")
        ));
    }
    if !refs.is_empty() {
        sections.push(format!(
            "### Callers & References to `{sym}` ({})\n{}",
            refs.len(),
            refs.join("\n")
        ));
    }
    (sections.join("\n\n"), Some(0))
}

fn extract_file_deps(text: &str, ext: &str, cap: usize) -> Vec<String> {
    let mut deps = Vec::new();
    for raw in text.lines() {
        if deps.len() >= cap {
            break;
        }
        let t = raw.trim();
        let matched = match ext {
            "rs" => {
                t.starts_with("use ")
                    || t.starts_with("pub use ")
                    || t.starts_with("mod ")
                    || t.starts_with("pub mod ")
            }
            "py" => t.starts_with("import ") || t.starts_with("from "),
            "ts" | "tsx" | "js" | "jsx" | "mjs" => {
                t.starts_with("import ")
                    || t.starts_with("export ") && t.contains(" from ")
                    || t.contains("require(")
            }
            "go" => t.starts_with("import "),
            "c" | "h" | "cpp" | "hpp" => t.starts_with("#include "),
            _ => false,
        };
        if matched {
            let clean: String = t.trim_end_matches(';').chars().take(96).collect();
            deps.push(clean);
        }
    }
    deps
}

fn extract_file_symbols(text: &str, ext: &str, cap: usize) -> Vec<String> {
    let mut out = Vec::new();
    for (idx, raw_line) in text.lines().enumerate() {
        if out.len() >= cap {
            break;
        }
        let indent = raw_line.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
        if indent > 8 {
            continue;
        }
        let trimmed = raw_line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with('#')
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            continue;
        }
        let is_sym = match ext {
            "rs" => {
                let s = trimmed
                    .strip_prefix("pub(crate) ")
                    .or_else(|| trimmed.strip_prefix("pub(super) "))
                    .or_else(|| trimmed.strip_prefix("pub "))
                    .unwrap_or(trimmed);
                let s = s.strip_prefix("async ").unwrap_or(s);
                let s = s.strip_prefix("unsafe ").unwrap_or(s);
                let s = s.strip_prefix("const ").unwrap_or(s);
                s.starts_with("fn ")
                    || s.starts_with("struct ")
                    || s.starts_with("enum ")
                    || s.starts_with("trait ")
                    || s.starts_with("type ")
                    || s.starts_with("mod ")
                    || trimmed.starts_with("impl ")
                    || trimmed.starts_with("impl<")
            }
            "py" => {
                trimmed.starts_with("def ")
                    || trimmed.starts_with("async def ")
                    || trimmed.starts_with("class ")
            }
            "ts" | "tsx" | "js" | "jsx" | "mjs" => {
                let s = trimmed.strip_prefix("export ").unwrap_or(trimmed);
                let s = s.strip_prefix("default ").unwrap_or(s);
                let s = s.strip_prefix("async ").unwrap_or(s);
                s.starts_with("function ")
                    || s.starts_with("class ")
                    || s.starts_with("interface ")
                    || s.starts_with("type ")
                    || s.starts_with("enum ")
                    || trimmed.starts_with("export const ")
            }
            "go" => trimmed.starts_with("func ") || trimmed.starts_with("type "),
            _ => {
                indent <= 4
                    && (trimmed.starts_with("class ")
                        || trimmed.starts_with("struct ")
                        || trimmed.starts_with("interface ")
                        || trimmed.starts_with("enum ")
                        || (trimmed.contains('(')
                            && trimmed.ends_with('{')
                            && !trimmed.starts_with("if ")
                            && !trimmed.starts_with("for ")
                            && !trimmed.starts_with("while ")
                            && !trimmed.starts_with("switch ")))
            }
        };
        if is_sym {
            let clean: String = raw_line
                .trim_end()
                .trim_end_matches('{')
                .trim_end()
                .chars()
                .take(120)
                .collect();
            out.push(format!("{:>4}: {clean}", idx + 1));
        }
    }
    out
}

#[derive(Debug, Clone)]
struct TypeNode {
    name: String,
    rel: String,
    line: usize,
    parents: Vec<String>,
    methods: Vec<(String, usize)>,
}

fn clean_type_ident(raw: &str) -> Option<String> {
    let stripped = raw
        .trim()
        .split(['<', '[', '(', '{', '='])
        .next()
        .unwrap_or("")
        .trim();
    let tail = stripped
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(stripped)
        .trim();
    let ident: String = tail
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if ident.is_empty()
        || matches!(
            ident.as_str(),
            "object" | "ABC" | "Generic" | "Protocol" | "Sized" | "Send" | "Sync" | "Clone" | "Debug" | "Default" | "Copy"
        )
    {
        None
    } else {
        Some(ident)
    }
}

fn split_top_level_commas(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (idx, ch) in raw.char_indices() {
        match ch {
            '<' | '[' | '(' => depth += 1,
            '>' | ']' | ')' => depth = (depth - 1).max(0),
            ',' if depth == 0 => {
                parts.push(raw[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = raw[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn strip_leading_generics(raw: &str) -> &str {
    let s = raw.trim_start();
    if !s.starts_with('<') {
        return s;
    }
    let mut depth = 0i32;
    for (idx, ch) in s.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return s[idx + 1..].trim_start();
                }
            }
            _ => {}
        }
    }
    s
}

fn extract_types_in_file(rel: &str, text: &str, ext: &str) -> Vec<TypeNode> {
    let mut nodes: Vec<TypeNode> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    match ext {
        "py" => {
            let mut active: Option<(usize, usize)> = None;
            let mut i = 0usize;
            while i < lines.len() {
                let raw = lines[i];
                let ln = i + 1;
                let trimmed = raw.trim();
                i += 1;
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let indent = raw.bytes().take_while(|&b| b == b' ' || b == b'\t').count();
                if let Some((_, c_ind)) = active {
                    if indent <= c_ind && !trimmed.starts_with('@') {
                        active = None;
                    }
                }
                if let Some(rest) = trimmed.strip_prefix("class ") {
                    // Join multi-line Python `class Foo(\n BaseA,\n BaseB,\n):` headers cleanly.
                    let mut hdr = rest.to_owned();
                    let mut paren_depth: i32 = hdr.bytes().map(|b| match b { b'(' => 1, b')' => -1, _ => 0 }).sum();
                    let mut joined = 0usize;
                    while paren_depth > 0 && i < lines.len() && joined < 12 {
                        let next_t = lines[i].trim().split('#').next().unwrap_or("").trim();
                        hdr.push(' ');
                        hdr.push_str(next_t);
                        paren_depth += next_t.bytes().map(|b| match b { b'(' => 1, b')' => -1, _ => 0 }).sum::<i32>();
                        i += 1;
                        joined += 1;
                    }
                    let name: String = hdr
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        let mut parents = Vec::new();
                        if let Some(after_nm) = hdr.strip_prefix(&name) {
                            let after_nm = after_nm.trim_start();
                            if let Some(inner) = after_nm.strip_prefix('(') {
                                let mut pdepth = 1i32;
                                let mut end_idx = inner.len();
                                for (k, ch) in inner.char_indices() {
                                    match ch {
                                        '(' => pdepth += 1,
                                        ')' => {
                                            pdepth -= 1;
                                            if pdepth == 0 {
                                                end_idx = k;
                                                break;
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                for part in split_top_level_commas(&inner[..end_idx]) {
                                    if part.contains('=') {
                                        continue;
                                    }
                                    if let Some(p) = clean_type_ident(part) {
                                        if p != name && !parents.contains(&p) {
                                            parents.push(p);
                                        }
                                    }
                                }
                            }
                        }
                        nodes.push(TypeNode {
                            name,
                            rel: rel.to_owned(),
                            line: ln,
                            parents,
                            methods: Vec::new(),
                        });
                        active = Some((nodes.len() - 1, indent));
                    }
                } else if let Some((idx, c_ind)) = active {
                    if indent > c_ind {
                        let m_rest = trimmed
                            .strip_prefix("def ")
                            .or_else(|| trimmed.strip_prefix("async def "));
                        if let Some(mr) = m_rest {
                            let mname: String = mr
                                .chars()
                                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                                .collect();
                            if !mname.is_empty() && nodes[idx].methods.len() < 80 {
                                nodes[idx].methods.push((mname, ln));
                            }
                        }
                    }
                }
            }
        }
        "rs" => {
            let mut active: Option<(usize, i32)> = None;
            let mut pending_body: Option<usize> = None;
            let mut depth: i32 = 0;
            for (i, raw) in lines.iter().enumerate() {
                let ln = i + 1;
                let san = sanitize_code_line(raw, "rs");
                let trimmed = san.trim();
                let open_b = trimmed.bytes().filter(|&b| b == b'{').count() as i32;
                let close_b = trimmed.bytes().filter(|&b| b == b'}').count() as i32;
                if let Some(pidx) = pending_body {
                    if open_b > 0 {
                        active = Some((pidx, depth));
                        pending_body = None;
                    } else if trimmed.ends_with(';') {
                        pending_body = None;
                    }
                }
                let s = trimmed
                    .strip_prefix("pub(crate) ")
                    .or_else(|| trimmed.strip_prefix("pub(super) "))
                    .or_else(|| trimmed.strip_prefix("pub "))
                    .unwrap_or(trimmed);
                let s = s.strip_prefix("unsafe ").unwrap_or(s);
                if let Some(rest) = s.strip_prefix("trait ") {
                    if let Some(name) = clean_type_ident(rest) {
                        let mut parents = Vec::new();
                        let after_name = rest.strip_prefix(&name).unwrap_or("");
                        let after_gen = strip_leading_generics(after_name);
                        if let Some((_, rhs)) = after_gen.split_once(':') {
                            let bounds = rhs.split(['{', ';']).next().unwrap_or("");
                            let bounds = bounds.split(" where ").next().unwrap_or(bounds);
                            for part in bounds.split('+') {
                                if let Some(p) = clean_type_ident(part) {
                                    if p != name && !parents.contains(&p) {
                                        parents.push(p);
                                    }
                                }
                            }
                        }
                        nodes.push(TypeNode {
                            name,
                            rel: rel.to_owned(),
                            line: ln,
                            parents,
                            methods: Vec::new(),
                        });
                        let idx = nodes.len() - 1;
                        if open_b > close_b {
                            active = Some((idx, depth));
                        } else if !trimmed.ends_with(';') {
                            pending_body = Some(idx);
                        }
                    }
                } else if let Some(rest) = s.strip_prefix("struct ").or_else(|| s.strip_prefix("enum ")) {
                    if let Some(name) = clean_type_ident(rest) {
                        if !nodes.iter().any(|n| n.name == name) {
                            nodes.push(TypeNode {
                                name,
                                rel: rel.to_owned(),
                                line: ln,
                                parents: Vec::new(),
                                methods: Vec::new(),
                            });
                        }
                    }
                } else if s.starts_with("impl ") || s.starts_with("impl<") {
                    let hdr = s.split(['{', ';']).next().unwrap_or(s);
                    let hdr = hdr.split(" where ").next().unwrap_or(hdr);
                    let after_impl = strip_leading_generics(hdr.trim_start_matches("impl"));
                    let target_idx = if let Some((lhs, rhs)) = after_impl.split_once(" for ") {
                        if let (Some(tr_name), Some(ty_name)) =
                            (clean_type_ident(lhs), clean_type_ident(rhs))
                        {
                            let idx = if let Some(pos) = nodes.iter().position(|n| n.name == ty_name) {
                                pos
                            } else {
                                nodes.push(TypeNode {
                                    name: ty_name.clone(),
                                    rel: rel.to_owned(),
                                    line: ln,
                                    parents: Vec::new(),
                                    methods: Vec::new(),
                                });
                                nodes.len() - 1
                            };
                            if !nodes[idx].parents.contains(&tr_name) {
                                nodes[idx].parents.push(tr_name);
                            }
                            Some(idx)
                        } else {
                            None
                        }
                    } else if let Some(ty_name) = clean_type_ident(after_impl) {
                        let idx = if let Some(pos) = nodes.iter().position(|n| n.name == ty_name) {
                            pos
                        } else {
                            nodes.push(TypeNode {
                                name: ty_name,
                                rel: rel.to_owned(),
                                line: ln,
                                parents: Vec::new(),
                                methods: Vec::new(),
                            });
                            nodes.len() - 1
                        };
                        Some(idx)
                    } else {
                        None
                    };
                    if let Some(idx) = target_idx {
                        if open_b > close_b {
                            active = Some((idx, depth));
                        } else if !trimmed.ends_with(';') {
                            pending_body = Some(idx);
                        }
                    }
                } else if let Some((idx, base_d)) = active {
                    if depth > base_d {
                        let fn_s = s.strip_prefix("async ").unwrap_or(s);
                        if let Some(rest) = fn_s.strip_prefix("fn ") {
                            if let Some(mname) = clean_type_ident(rest) {
                                if nodes[idx].methods.len() < 80 {
                                    nodes[idx].methods.push((mname, ln));
                                }
                            }
                        }
                    }
                }
                depth += open_b - close_b;
                if let Some((_, base_d)) = active {
                    if depth <= base_d {
                        active = None;
                    }
                }
            }
        }
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "java" | "kt" => {
            for (i, raw) in lines.iter().enumerate() {
                let ln = i + 1;
                let mut s = raw.trim();
                loop {
                    let next = [
                        "export ", "default ", "declare ", "abstract ", "public ", "private ",
                        "protected ", "final ", "sealed ", "open ", "data ", "internal ",
                    ]
                    .iter()
                    .find_map(|p| s.strip_prefix(p));
                    match next {
                        Some(n) => s = n.trim_start(),
                        None => break,
                    }
                }
                let rest = s
                    .strip_prefix("class ")
                    .or_else(|| s.strip_prefix("interface "));
                if let Some(rest) = rest {
                    if let Some(name) = clean_type_ident(rest) {
                        let hdr = rest.split('{').next().unwrap_or(rest);
                        let mut parents = Vec::new();
                        for kw in [" extends ", " implements "] {
                            if let Some((_, after)) = hdr.split_once(kw) {
                                let seg = after.split(" implements ").next().unwrap_or(after);
                                for part in split_top_level_commas(seg) {
                                    if let Some(p) = clean_type_ident(part) {
                                        if p != name && !parents.contains(&p) {
                                            parents.push(p);
                                        }
                                    }
                                }
                            }
                        }
                        nodes.push(TypeNode {
                            name,
                            rel: rel.to_owned(),
                            line: ln,
                            parents,
                            methods: Vec::new(),
                        });
                    }
                }
            }
        }
        _ => {}
    }
    nodes
}

fn trace_type_hierarchy(
    root: &Path,
    base: &Path,
    target_arg: &str,
    symbol: Option<&str>,
) -> (String, Option<i32>) {
    let scan_root = if base.is_file() { root } else { base };
    let mut files = Vec::new();
    collect_files(scan_root, root, &mut files);
    files.sort();

    let mut all_nodes: Vec<TypeNode> = Vec::new();
    for (rel, abs) in files {
        if super::super::policy::is_sensitive_secret_path(&rel) {
            continue;
        }
        let ext = abs.extension().and_then(|s| s.to_str()).unwrap_or("");
        if !matches!(ext, "py" | "rs" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "java" | "kt") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&abs) else {
            continue;
        };
        if meta.len() > MAX_GREP_FILE_BYTES {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&abs) else {
            continue;
        };
        all_nodes.extend(extract_types_in_file(&rel, &text, ext));
    }

    if all_nodes.is_empty() {
        return (format!("no class/trait hierarchy detected under {target_arg}"), Some(0));
    }

    let mut by_name: std::collections::BTreeMap<String, Vec<usize>> = std::collections::BTreeMap::new();
    let mut children: std::collections::BTreeMap<String, Vec<usize>> = std::collections::BTreeMap::new();
    for (idx, n) in all_nodes.iter().enumerate() {
        by_name.entry(n.name.clone()).or_default().push(idx);
        for p in &n.parents {
            children.entry(p.clone()).or_default().push(idx);
        }
    }

    if let Some(sym) = symbol.map(str::trim).filter(|s| !s.is_empty()) {
        let file_scope = base
            .is_file()
            .then(|| {
                base.strip_prefix(root)
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
            })
            .flatten();
        let mut matched: Vec<usize> = by_name
            .get(sym)
            .cloned()
            .unwrap_or_else(|| {
                let low = sym.to_ascii_lowercase();
                all_nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.name.to_ascii_lowercase() == low)
                    .map(|(i, _)| i)
                    .collect()
            });
        if let Some(ref fscope) = file_scope {
            let in_file: Vec<usize> = matched
                .iter()
                .copied()
                .filter(|&i| all_nodes[i].rel.replace('\\', "/") == *fscope)
                .collect();
            if !in_file.is_empty() {
                matched = in_file;
            }
        }
        if matched.is_empty() {
            return (format!("hierarchy: type `{sym}` not found under {target_arg}"), Some(0));
        }

        let mut sections = Vec::new();
        let mut target_methods: Vec<(String, String, usize)> = Vec::new();
        for &idx in &matched {
            let n = &all_nodes[idx];
            let p_str = if n.parents.is_empty() {
                "(root)".to_owned()
            } else {
                format!("({})", n.parents.join(", "))
            };
            let m_preview: Vec<String> = n
                .methods
                .iter()
                .take(18)
                .map(|(m, ln)| format!("{m}:L{ln}"))
                .collect();
            for (m, ln) in &n.methods {
                target_methods.push((m.clone(), n.rel.clone(), *ln));
            }
            let extra_m = if m_preview.is_empty() {
                String::new()
            } else {
                format!("\n  methods: {}", m_preview.join(", "))
            };
            sections.push(format!(
                "### Target `{}` — {}:L{} {p_str}{extra_m}",
                n.name, n.rel, n.line
            ));
        }

        // BFS ancestors up to depth 8
        let mut anc_lines = Vec::new();
        let mut anc_methods: std::collections::BTreeMap<String, Vec<String>> =
            std::collections::BTreeMap::new();
        let mut seen_anc = std::collections::BTreeSet::new();
        let mut q = std::collections::VecDeque::new();
        for &idx in &matched {
            seen_anc.insert(all_nodes[idx].name.clone());
            for p in &all_nodes[idx].parents {
                if seen_anc.insert(p.clone()) {
                    q.push_back((p.clone(), 1usize));
                }
            }
        }
        while let Some((pname, depth)) = q.pop_front() {
            if depth > 8 || anc_lines.len() >= 32 {
                break;
            }
            let indent = "  ".repeat(depth);
            if let Some(idxs) = by_name.get(&pname) {
                for &pidx in idxs.iter().take(3) {
                    let pn = &all_nodes[pidx];
                    let gp = if pn.parents.is_empty() {
                        String::new()
                    } else {
                        format!(" -> ({})", pn.parents.join(", "))
                    };
                    anc_lines.push(format!("{indent}^ {} ({}:L{}){gp}", pn.name, pn.rel, pn.line));
                    for (m, ln) in &pn.methods {
                        anc_methods
                            .entry(m.clone())
                            .or_default()
                            .push(format!("{} ({}:L{})", pn.name, pn.rel, ln));
                    }
                    for gp_name in &pn.parents {
                        if seen_anc.insert(gp_name.clone()) {
                            q.push_back((gp_name.clone(), depth + 1));
                        }
                    }
                }
            } else {
                anc_lines.push(format!("{indent}^ {pname} (external/unresolved)"));
            }
        }
        if !anc_lines.is_empty() {
            sections.push(format!("### Ancestors (Superclasses / Traits)\n{}", anc_lines.join("\n")));
        }

        // Overridden methods across ancestors
        let mut overrides = Vec::new();
        for (m, rel, ln) in &target_methods {
            if let Some(bases) = anc_methods.get(m) {
                overrides.push(format!("  - `{m}` ({rel}:L{ln}) overrides {}", bases.join(", ")));
                if overrides.len() >= 32 {
                    break;
                }
            }
        }
        if !overrides.is_empty() {
            sections.push(format!("### Overridden Methods\n{}", overrides.join("\n")));
        }

        // BFS descendants up to depth 6 (dedup by node index so same-named subclasses in different files are kept)
        let mut desc_lines = Vec::new();
        let mut seen_desc = std::collections::BTreeSet::<usize>::new();
        let mut dq = std::collections::VecDeque::new();
        for &midx in &matched {
            seen_desc.insert(midx);
            if let Some(kids) = children.get(&all_nodes[midx].name) {
                for &kidx in kids {
                    if seen_desc.insert(kidx) {
                        dq.push_back((kidx, 1usize));
                    }
                }
            }
        }
        while let Some((kidx, depth)) = dq.pop_front() {
            if depth > 6 || desc_lines.len() >= 40 {
                break;
            }
            let kn = &all_nodes[kidx];
            let indent = "  ".repeat(depth);
            desc_lines.push(format!("{indent}v {} ({}:L{})", kn.name, kn.rel, kn.line));
            if let Some(next_kids) = children.get(&kn.name) {
                for &nk in next_kids {
                    if seen_desc.insert(nk) {
                        dq.push_back((nk, depth + 1));
                    }
                }
            }
        }
        if !desc_lines.is_empty() {
            sections.push(format!(
                "### Descendants (Subclasses / Implementors)\n{}",
                desc_lines.join("\n")
            ));
        }

        return (sections.join("\n\n"), Some(0));
    }

    // No symbol filter: summarize inheritance edges (filtered to `base` if it's a single file).
    let file_filter = base
        .is_file()
        .then(|| {
            base.strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .flatten();
    let mut rows = Vec::new();
    for n in &all_nodes {
        if let Some(ref f) = file_filter {
            if n.rel.replace('\\', "/") != *f {
                continue;
            }
        } else if n.parents.is_empty() && !children.contains_key(&n.name) {
            continue;
        }
        let p_str = if n.parents.is_empty() {
            String::new()
        } else {
            format!(" < ({})", n.parents.join(", "))
        };
        let sub_cnt = children.get(&n.name).map_or(0, Vec::len);
        let s_str = if sub_cnt > 0 {
            format!(" [{sub_cnt} subclass(es)]")
        } else {
            String::new()
        };
        rows.push(format!("{}:L{}  {}{p_str}{s_str}", n.rel, n.line, n.name));
        if rows.len() >= 80 {
            rows.push("[capped at 80 types; pass `symbol` for full ancestor/override chain]".into());
            break;
        }
    }
    if rows.is_empty() {
        (format!("no inheritance edges detected under {target_arg}"), Some(0))
    } else {
        (format!("### Type Hierarchy ({target_arg})\n{}", rows.join("\n")), Some(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_hierarchy_traces_python_ancestors_descendants_and_overrides() {
        let dir = std::env::temp_dir().join(format!("twig-hier-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("writers")).unwrap();
        std::fs::write(
            dir.join("writers/base.py"),
            "class NodeVisitor:\n    def visit_title(self, node):\n        pass\n    def depart_title(self, node):\n        pass\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("writers/sphinx_base.py"),
            "class SphinxTranslator(base.NodeVisitor):\n    def visit_title(self, node):\n        return 1\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("writers/latex.py"),
            "class LaTeXTranslator(SphinxTranslator):\n    def visit_title(self, node):\n        return 2\n    def visit_table(self, node):\n        return 3\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("writers/custom.py"),
            "class CustomLaTeX(LaTeXTranslator):\n    pass\n",
        )
        .unwrap();

        let (out, code) = outline_stateless(
            &dir,
            Some("."),
            Some("LaTeXTranslator"),
            false,
            false,
            Some("hierarchy"),
        );
        assert_eq!(code, Some(0));
        assert!(out.contains("SphinxTranslator"), "{out}");
        assert!(out.contains("NodeVisitor"), "{out}");
        assert!(out.contains("CustomLaTeX"), "{out}");
        assert!(out.contains("`visit_title`") && out.contains("overrides"), "{out}");

        // Regression test: export class TS/JS & multi-line Python class headers + generic commas
        std::fs::write(
            dir.join("writers/multi.py"),
            "class MultiChild(\n    SphinxTranslator,\n    Generic[K, V],\n):\n    pass\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("writers/ui.ts"),
            "export class BasePanel {}\nexport default class DiffPanel extends BasePanel implements Disposable {}\n",
        )
        .unwrap();
        let (ts_out, ts_code) = outline_stateless(&dir, Some("."), Some("DiffPanel"), false, false, Some("hierarchy"));
        assert_eq!(ts_code, Some(0));
        assert!(ts_out.contains("BasePanel") && ts_out.contains("Disposable"), "{ts_out}");
        let (py_out, _) = outline_stateless(&dir, Some("."), Some("MultiChild"), false, false, Some("hierarchy"));
        assert!(py_out.contains("SphinxTranslator") && !py_out.contains("^ V "), "{py_out}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
