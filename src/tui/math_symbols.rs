//! Unicode math symbol, font, script, extensible delimiter, Typst transpiler, and
//! Incipit-style streaming auto-balancing helpers for `twig chat`'s 2D math engine.

/// Check whether a line opens a standalone LaTeX math environment (outside `$$...$$`).
pub(super) fn standalone_math_env_name(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix("\\begin{")?;
    let end = rest.find('}')?;
    let name = rest[..end].trim();
    if matches!(
        name,
        "equation"
            | "equation*"
            | "align"
            | "align*"
            | "aligned"
            | "gather"
            | "gather*"
            | "gathered"
            | "multline"
            | "multline*"
            | "split"
            | "eqnarray"
            | "eqnarray*"
            | "cases"
            | "dcases"
            | "rcases"
            | "pmatrix"
            | "bmatrix"
            | "Bmatrix"
            | "vmatrix"
            | "Vmatrix"
            | "matrix"
    ) {
        Some(name)
    } else {
        None
    }
}

pub(super) fn find_balanced_pair(
    s: &str,
    open_byte: usize,
    open: char,
    close: char,
) -> Option<(usize, &str)> {
    if !s[open_byte..].starts_with(open) {
        return None;
    }
    let mut depth = 0usize;
    let mut escaped = false;
    for (rel, ch) in s[open_byte..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == open {
            depth += 1;
        } else if ch == close {
            depth -= 1;
            if depth == 0 {
                return Some((
                    open_byte + rel + close.len_utf8(),
                    &s[open_byte + open.len_utf8()..open_byte + rel],
                ));
            }
        }
    }
    None
}

fn split_top_level(s: &str, delim: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' | '{' | '[' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | '}' | ']' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            c if c == delim && depth == 0 => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    parts.push(cur);
    parts
}

fn looks_like_typst_math(src: &str) -> bool {
    if src.contains('\\') {
        return false;
    }
    [
        "frac(", "cases(", "mat(", "vec(", "sqrt(", "bb(", "cal(", "sum_", "prod_", "integral",
        "infinity", "=>", "->", "<=", ">=", "!=",
    ]
    .iter()
    .any(|kw| src.contains(kw))
}

pub(super) fn normalize_math_input(src: &str, force_typst: bool) -> String {
    if force_typst || looks_like_typst_math(src) {
        typst_to_tex(src)
    } else {
        src.to_owned()
    }
}

fn typst_to_tex(src: &str) -> String {
    let mut s = src.to_owned();
    for _ in 0..4 {
        let prev = s.clone();
        s = replace_typst_call(&s, "frac", |args| {
            let parts = split_top_level(args, ',');
            if parts.len() == 2 {
                format!("\\frac{{{}}}{{{}}}", parts[0].trim(), parts[1].trim())
            } else {
                format!("({args})")
            }
        });
        s = replace_typst_call(&s, "sqrt", |args| format!("\\sqrt{{{}}}", args.trim()));
        s = replace_typst_call(&s, "bb", |args| format!("\\mathbb{{{}}}", args.trim()));
        s = replace_typst_call(&s, "cal", |args| format!("\\mathcal{{{}}}", args.trim()));
        s = replace_typst_call(&s, "bold", |args| format!("\\mathbf{{{}}}", args.trim()));
        s = replace_typst_call(&s, "cases", |args| {
            let rows: Vec<String> = split_top_level(args, ',')
                .into_iter()
                .map(|r| r.trim().to_owned())
                .filter(|r| !r.is_empty())
                .collect();
            format!("\\begin{{cases}}{}\\end{{cases}}", rows.join(" \\\\ "))
        });
        s = replace_typst_call(&s, "mat", |args| {
            let rows: Vec<String> = split_top_level(args, ';')
                .into_iter()
                .map(|r| {
                    split_top_level(&r, ',')
                        .into_iter()
                        .map(|c| c.trim().to_owned())
                        .collect::<Vec<_>>()
                        .join(" & ")
                })
                .collect();
            format!("\\begin{{pmatrix}}{}\\end{{pmatrix}}", rows.join(" \\\\ "))
        });
        if s == prev {
            break;
        }
    }
    s = convert_typst_script_parens(&s);
    for (pat, rep) in [
        ("<=>", " \\Leftrightarrow "),
        ("=>", " \\Rightarrow "),
        ("->", " \\to "),
        ("<-", " \\leftarrow "),
        ("<=", " \\le "),
        (">=", " \\ge "),
        ("!=", " \\ne "),
    ] {
        s = s.replace(pat, rep);
    }
    for (word, tex) in [
        ("integral", "\\int"),
        ("infinity", "\\infty"),
        ("sum", "\\sum"),
        ("prod", "\\prod"),
        ("alpha", "\\alpha"),
        ("beta", "\\beta"),
        ("gamma", "\\gamma"),
        ("delta", "\\delta"),
        ("epsilon", "\\epsilon"),
        ("theta", "\\theta"),
        ("lambda", "\\lambda"),
        ("mu", "\\mu"),
        ("pi", "\\pi"),
        ("rho", "\\rho"),
        ("sigma", "\\sigma"),
        ("tau", "\\tau"),
        ("phi", "\\phi"),
        ("omega", "\\omega"),
        ("Delta", "\\Delta"),
        ("Sigma", "\\Sigma"),
        ("Omega", "\\Omega"),
        ("partial", "\\partial"),
        ("nabla", "\\nabla"),
        ("forall", "\\forall"),
        ("exists", "\\exists"),
        ("in", "\\in"),
    ] {
        s = replace_bare_word(&s, word, tex);
    }
    s
}

fn replace_typst_call(s: &str, name: &str, f: impl Fn(&str) -> String) -> String {
    let needle = format!("{name}(");
    let mut out = String::with_capacity(s.len());
    let mut pos = 0usize;
    while let Some(rel) = s[pos..].find(&needle) {
        let start = pos + rel;
        let prev_alpha = start > 0
            && s[..start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '\\' || c == '_');
        if prev_alpha {
            out.push_str(&s[pos..start + needle.len()]);
            pos = start + needle.len();
            continue;
        }
        let open = start + name.len();
        if let Some((end, inner)) = find_balanced_pair(s, open, '(', ')') {
            out.push_str(&s[pos..start]);
            out.push_str(&f(inner));
            pos = end;
        } else {
            out.push_str(&s[pos..start + needle.len()]);
            pos = start + needle.len();
        }
    }
    out.push_str(&s[pos..]);
    out
}

fn convert_typst_script_parens(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0usize;
    while pos < s.len() {
        let ch = s[pos..].chars().next().unwrap();
        if (ch == '_' || ch == '^') && s.as_bytes().get(pos + 1) == Some(&b'(') {
            if let Some((end, inner)) = find_balanced_pair(s, pos + 1, '(', ')') {
                out.push(ch);
                out.push('{');
                out.push_str(inner);
                out.push('}');
                pos = end;
                continue;
            }
        }
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn replace_bare_word(s: &str, word: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pos = 0usize;
    while let Some(rel) = s[pos..].find(word) {
        let start = pos + rel;
        let end = start + word.len();
        let before_ok = start == 0
            || s[..start]
                .chars()
                .next_back()
                .is_some_and(|c| !c.is_ascii_alphabetic() && c != '\\');
        let after_ok = end == s.len()
            || s[end..]
                .chars()
                .next()
                .is_some_and(|c| !c.is_ascii_alphabetic());
        if before_ok && after_ok {
            out.push_str(&s[pos..start]);
            out.push_str(replacement);
            pos = end;
        } else {
            out.push_str(&s[pos..end]);
            pos = end;
        }
    }
    out.push_str(&s[pos..]);
    out
}

/// Auto-balance incomplete TeX during live streaming (Incipit `lastGood`/anti-collapse).
pub(super) fn balance_streaming_tex(src: &str) -> String {
    let mut s = src.trim().to_owned();
    if s.ends_with('\\') && !s.ends_with("\\\\") {
        s.pop();
    }
    let mut depth = 0i32;
    let mut prev_esc = false;
    for ch in s.chars() {
        if prev_esc {
            prev_esc = false;
            continue;
        }
        if ch == '\\' {
            prev_esc = true;
            continue;
        }
        match ch {
            '{' => depth += 1,
            '}' => depth = (depth - 1).max(0),
            _ => {}
        }
    }
    for _ in 0..depth {
        s.push('}');
    }
    let mut envs: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < s.len() {
        if let Some(rest) = s[i..].strip_prefix("\\begin{") {
            if let Some(end) = rest.find('}') {
                envs.push(rest[..end].trim().to_owned());
                i += 7 + end + 1;
                continue;
            }
        } else if let Some(rest) = s[i..].strip_prefix("\\end{") {
            if let Some(end) = rest.find('}') {
                let name = rest[..end].trim();
                if let Some(pos) = envs.iter().rposition(|e| e == name) {
                    envs.remove(pos);
                }
                i += 5 + end + 1;
                continue;
            }
        }
        i += s[i..].chars().next().map_or(1, char::len_utf8);
    }
    while let Some(env) = envs.pop() {
        s.push_str(&format!("\\end{{{env}}}"));
    }
    s
}

pub(super) fn delim_single(d: &str) -> &'static str {
    match d {
        "(" => "(",
        ")" => ")",
        "[" => "[",
        "]" => "]",
        "{" | "\\{" => "{",
        "}" | "\\}" => "}",
        "|" | "\\vert" => "|",
        "\\|" | "\\Vert" => "‖",
        "\\langle" => "⟨",
        "\\rangle" => "⟩",
        "\\lceil" => "⌈",
        "\\rceil" => "⌉",
        "\\lfloor" => "⌊",
        "\\rfloor" => "⌋",
        _ => "",
    }
}

pub(super) fn build_delim_column(delim: &str, h: usize, is_left: bool) -> Option<Vec<String>> {
    if delim.is_empty() || delim == "." {
        return None;
    }
    let pad_r = if is_left && h > 1 { " " } else { "" };
    let pad_l = if !is_left && h > 1 { " " } else { "" };
    if h <= 1 {
        let s = delim_single(delim);
        return (!s.is_empty()).then(|| vec![s.to_owned()]);
    }
    let mid = h / 2;
    let rows: Vec<String> = (0..h)
        .map(|r| {
            let glyph = match delim {
                "{" | "\\{" => {
                    if h == 2 {
                        if r == 0 { "⎧" } else { "⎩" }
                    } else if r == 0 {
                        "⎧"
                    } else if r == mid {
                        "⎨"
                    } else if r + 1 == h {
                        "⎩"
                    } else {
                        "⎪"
                    }
                }
                "}" | "\\}" => {
                    if h == 2 {
                        if r == 0 { "⎫" } else { "⎭" }
                    } else if r == 0 {
                        "⎫"
                    } else if r == mid {
                        "⎬"
                    } else if r + 1 == h {
                        "⎭"
                    } else {
                        "⎪"
                    }
                }
                "(" => {
                    if r == 0 { "⎛" } else if r + 1 == h { "⎝" } else { "⎜" }
                }
                ")" => {
                    if r == 0 { "⎞" } else if r + 1 == h { "⎠" } else { "⎟" }
                }
                "[" => {
                    if r == 0 { "⎡" } else if r + 1 == h { "⎣" } else { "⎢" }
                }
                "]" => {
                    if r == 0 { "⎤" } else if r + 1 == h { "⎦" } else { "⎥" }
                }
                "|" | "\\vert" => "│",
                "\\|" | "\\Vert" => "║",
                "\\lceil" => if r == 0 { "⎡" } else { "⎢" },
                "\\rceil" => if r == 0 { "⎤" } else { "⎥" },
                "\\lfloor" => if r + 1 == h { "⎣" } else { "⎢" },
                "\\rfloor" => if r + 1 == h { "⎦" } else { "⎥" },
                "\\langle" => if r == mid { "⟨" } else { " " },
                "\\rangle" => if r == mid { "⟩" } else { " " },
                _ => "│",
            };
            format!("{pad_l}{glyph}{pad_r}")
        })
        .collect();
    Some(rows)
}

pub(super) fn lookup_big_operator(cmd: &str) -> Option<(&'static str, bool)> {
    Some(match cmd {
        "sum" => ("∑", true),
        "prod" => ("∏", true),
        "coprod" => ("∐", true),
        "bigcup" => ("⋃", true),
        "bigcap" => ("⋂", true),
        "bigoplus" => ("⨁", true),
        "bigotimes" => ("⨂", true),
        "int" => ("∫", true),
        "iint" => ("∬", true),
        "iiint" => ("∭", true),
        "oint" => ("∮", true),
        "lim" => ("lim", true),
        "limsup" => ("lim sup", true),
        "liminf" => ("lim inf", true),
        "sup" => ("sup", true),
        "inf" => ("inf", true),
        "max" => ("max", true),
        "min" => ("min", true),
        "argmax" => ("arg max", true),
        "argmin" => ("arg min", true),
        _ => return None,
    })
}

pub(super) fn lookup_latex_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" | "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" | "vartheta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" | "varpi" => "π",
        "rho" | "varrho" => "ρ",
        "sigma" | "varsigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" | "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        "partial" => "∂",
        "nabla" => "∇",
        "infty" => "∞",
        "aleph" => "ℵ",
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "wp" => "℘",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "cdot" | "cdotp" => "⋅",
        "div" => "÷",
        "ast" | "star" => "∗",
        "circ" => "∘",
        "bullet" => "•",
        "oplus" => "⊕",
        "otimes" => "⊗",
        "odot" => "⊙",
        "setminus" => "∖",
        "leq" | "le" | "leqslant" => "≤",
        "geq" | "ge" | "geqslant" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "cong" => "≅",
        "sim" => "∼",
        "simeq" => "≃",
        "propto" => "∝",
        "ll" => "≪",
        "gg" => "≫",
        "prec" => "≺",
        "succ" => "≻",
        "preceq" => "≼",
        "succeq" => "≽",
        "mid" => "∣",
        "to" | "rightarrow" | "longrightarrow" => "→",
        "leftarrow" | "longleftarrow" | "gets" => "←",
        "leftrightarrow" | "longleftrightarrow" => "↔",
        "Rightarrow" | "implies" | "Longrightarrow" => "⇒",
        "Leftarrow" | "Longleftarrow" => "⇐",
        "Leftrightarrow" | "iff" | "Longleftrightarrow" => "⇔",
        "mapsto" | "longmapsto" => "↦",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "updownarrow" => "↕",
        "forall" => "∀",
        "exists" => "∃",
        "nexists" => "∄",
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "subset" => "⊂",
        "supset" => "⊃",
        "subseteq" => "⊆",
        "supseteq" => "⊇",
        "subsetneq" => "⊊",
        "supsetneq" => "⊋",
        "cup" => "∪",
        "cap" => "∩",
        "emptyset" | "varnothing" => "∅",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "neg" | "lnot" => "¬",
        "top" => "⊤",
        "bot" | "perp" => "⊥",
        "parallel" => "∥",
        "angle" => "∠",
        "triangle" => "△",
        "square" | "qed" | "blacksquare" => "□",
        "therefore" => "∴",
        "because" => "∵",
        "dots" | "ldots" | "cdots" | "dotsb" | "dotsc" => "…",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "vert" => "|",
        "Vert" => "‖",
        "prime" => "′",
        "Pr" => "Pr",
        "Var" => "Var",
        "Cov" => "Cov",
        "Corr" => "Corr",
        "Bias" => "Bias",
        "MSE" => "MSE",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "cot" => "cot",
        "sec" => "sec",
        "csc" => "csc",
        "arcsin" => "arcsin",
        "arccos" => "arccos",
        "arctan" => "arctan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "log" => "log",
        "ln" => "ln",
        "exp" => "exp",
        "arg" => "arg",
        "det" => "det",
        "dim" => "dim",
        "ker" => "ker",
        "rank" => "rank",
        "tr" => "tr",
        "diag" => "diag",
        "sgn" => "sgn",
        "gcd" => "gcd",
        "lcm" => "lcm",
        "mod" | "bmod" | "pmod" => "mod",
        "deg" => "°",
        "E" => "𝔼",
        _ => return None,
    })
}

pub(super) fn map_blackboard(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A' => '𝔸', 'B' => '𝔹', 'C' => 'ℂ', 'D' => '𝔻', 'E' => '𝔼', 'F' => '𝔽',
            'G' => '𝔾', 'H' => 'ℍ', 'I' => '𝕀', 'J' => '𝕁', 'K' => '𝕂', 'L' => '𝕃',
            'M' => '𝕄', 'N' => 'ℕ', 'O' => '𝕆', 'P' => 'ℙ', 'Q' => 'ℚ', 'R' => 'ℝ',
            'S' => '𝕊', 'T' => '𝕋', 'U' => '𝕌', 'V' => '𝕍', 'W' => '𝕎', 'X' => '𝕏',
            'Y' => '𝕐', 'Z' => 'ℤ', '1' => '𝟙', '0' => '𝟘', other => other,
        })
        .collect()
}

pub(super) fn map_calligraphic(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A' => '𝒜', 'B' => 'ℬ', 'C' => '𝒞', 'D' => '𝒟', 'E' => 'ℰ', 'F' => 'ℱ',
            'G' => '𝒢', 'H' => 'ℋ', 'I' => 'ℐ', 'J' => '𝒥', 'K' => '𝒦', 'L' => 'ℒ',
            'M' => 'ℳ', 'N' => '𝒩', 'O' => '𝒪', 'P' => '𝒫', 'Q' => '𝒬', 'R' => 'ℛ',
            'S' => '𝒮', 'T' => '𝒯', 'U' => '𝒰', 'V' => '𝒱', 'W' => '𝒲', 'X' => '𝒳',
            'Y' => '𝒴', 'Z' => '𝒵', other => other,
        })
        .collect()
}

pub(super) fn map_math_bold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' => char::from_u32(0x1D400 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D41A + (c as u32 - 'a' as u32)).unwrap_or(c),
            '0'..='9' => char::from_u32(0x1D7CE + (c as u32 - '0' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

pub(super) fn map_fraktur(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'C' => 'ℭ',
            'H' => 'ℌ',
            'I' => 'ℑ',
            'R' => 'ℜ',
            'Z' => 'ℨ',
            'A'..='Z' => char::from_u32(0x1D504 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D51E + (c as u32 - 'a' as u32)).unwrap_or(c),
            other => other,
        })
        .collect()
}

fn to_superscript_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰', '1' => '¹', '2' => '²', '3' => '³', '4' => '⁴',
        '5' => '⁵', '6' => '⁶', '7' => '⁷', '8' => '⁸', '9' => '⁹',
        '+' => '⁺', '-' | '−' => '⁻', '=' => '⁼', '(' => '⁽', ')' => '⁾',
        'a' => 'ᵃ', 'b' => 'ᵇ', 'c' => 'ᶜ', 'd' => 'ᵈ', 'e' => 'ᵉ', 'f' => 'ᶠ',
        'g' => 'ᵍ', 'h' => 'ʰ', 'i' => 'ⁱ', 'j' => 'ʲ', 'k' => 'ᵏ', 'l' => 'ˡ',
        'm' => 'ᵐ', 'n' => 'ⁿ', 'o' => 'ᵒ', 'p' => 'ᵖ', 'r' => 'ʳ', 's' => 'ˢ',
        't' => 'ᵗ', 'u' => 'ᵘ', 'v' => 'ᵛ', 'w' => 'ʷ', 'x' => 'ˣ', 'y' => 'ʸ', 'z' => 'ᶻ',
        'A' => 'ᴬ', 'B' => 'ᴮ', 'D' => 'ᴰ', 'E' => 'ᴱ', 'G' => 'ᴳ', 'H' => 'ᴴ',
        'I' => 'ᴵ', 'J' => 'ᴶ', 'K' => 'ᴷ', 'L' => 'ᴸ', 'M' => 'ᴹ', 'N' => 'ᴺ',
        'O' => 'ᴼ', 'P' => 'ᴾ', 'R' => 'ᴿ', 'T' => 'ᵀ', 'U' => 'ᵁ', 'V' => 'ⱽ',
        'W' => 'ᵂ', '′' => '′',
        _ => return None,
    })
}

fn to_subscript_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀', '1' => '₁', '2' => '₂', '3' => '₃', '4' => '₄',
        '5' => '₅', '6' => '₆', '7' => '₇', '8' => '₈', '9' => '₉',
        '+' => '₊', '-' | '−' => '₋', '=' => '₌', '(' => '₍', ')' => '₎',
        'a' => 'ₐ', 'e' => 'ₑ', 'h' => 'ₕ', 'i' => 'ᵢ', 'j' => 'ⱼ', 'k' => 'ₖ',
        'l' => 'ₗ', 'm' => 'ₘ', 'n' => 'ₙ', 'o' => 'ₒ', 'p' => 'ₚ', 'r' => 'ᵣ',
        's' => 'ₛ', 't' => 'ₜ', 'u' => 'ᵤ', 'v' => 'ᵥ', 'x' => 'ₓ',
        'β' => 'ᵦ', 'γ' => 'ᵧ', 'ρ' => 'ᵨ', 'φ' => 'ᵩ', 'χ' => 'ᵪ',
        _ => return None,
    })
}

pub(super) fn map_to_superscript(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_whitespace() {
            continue;
        }
        out.push(to_superscript_char(ch)?);
    }
    (!out.is_empty()).then_some(out)
}

pub(super) fn map_to_subscript(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_whitespace() {
            continue;
        }
        out.push(to_subscript_char(ch)?);
    }
    (!out.is_empty()).then_some(out)
}
