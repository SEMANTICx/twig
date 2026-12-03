//! 2D Unicode mathematical typesetting engine for `twig chat` TUI.
//!
//! Inspired by `caelyreth/incipit` (dual-syntax TeX + Typst auto-balancing pipeline so live
//! streaming formulas never collapse) and 2D baseline-aligned terminal box layout (`MathBox`):
//! - Tall extensible braces/brackets for `\begin{cases}`, `pmatrix`/`bmatrix`/`Bmatrix`/`vmatrix`,
//!   `array`, and `\left...\right` groups
//! - Multi-column `&` alignment for `aligned`/`align`/`split`/`gather`/`eqnarray` with clean
//!   `\\[4pt]` row-spacing stripping
//! - 2D stacked fractions (`\frac`, `\dfrac`) aligned on the `─` vinculum baseline, 2D radicals,
//!   stacked big-operator limits (`\sum`, `\prod`, `\lim`, `\int`), full Unicode scripts/fonts,
//!   and Typst math dual-syntax normalization.

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

use super::math_symbols::{
    balance_streaming_tex, build_delim_column, delim_single, find_balanced_pair,
    lookup_big_operator, lookup_latex_symbol, map_blackboard, map_calligraphic, map_fraktur,
    map_math_bold, map_to_subscript, map_to_superscript, normalize_math_input,
};
pub(super) use super::math_symbols::standalone_math_env_name;
use super::theme::{wrap_plain, AMBER, HAIRLINE};

/// 2D character canvas aligned on a horizontal mathematical `baseline` row.
#[derive(Clone, Debug)]
struct MathBox {
    lines: Vec<String>,
    width: usize,
    baseline: usize,
}

impl MathBox {
    fn empty() -> Self {
        Self {
            lines: vec![String::new()],
            width: 0,
            baseline: 0,
        }
    }

    fn atom(s: impl Into<String>) -> Self {
        let text = s.into();
        let width = UnicodeWidthStr::width(text.as_str());
        Self {
            lines: vec![text],
            width,
            baseline: 0,
        }
    }

    fn height(&self) -> usize {
        self.lines.len().max(1)
    }

    fn is_empty(&self) -> bool {
        self.width == 0 && self.height() == 1
    }

    fn pad_row(s: &str, target: usize, align: ColAlign) -> String {
        let w = UnicodeWidthStr::width(s);
        if w >= target {
            return s.to_owned();
        }
        let gap = target - w;
        match align {
            ColAlign::Left => format!("{s}{}", " ".repeat(gap)),
            ColAlign::Right => format!("{}{s}", " ".repeat(gap)),
            ColAlign::Center => {
                let left = gap / 2;
                let right = gap - left;
                format!("{}{s}{}", " ".repeat(left), " ".repeat(right))
            }
        }
    }

    fn aligned_to(&self, target_width: usize, align: ColAlign) -> Self {
        if target_width <= self.width {
            return self.clone();
        }
        Self {
            lines: self
                .lines
                .iter()
                .map(|r| Self::pad_row(r, target_width, align))
                .collect(),
            width: target_width,
            baseline: self.baseline,
        }
    }

    fn concat_h(parts: &[MathBox]) -> Self {
        let non_empty: Vec<&MathBox> = parts.iter().filter(|b| !b.is_empty()).collect();
        if non_empty.is_empty() {
            return Self::empty();
        }
        if non_empty.len() == 1 {
            return non_empty[0].clone();
        }
        let max_above = non_empty.iter().map(|b| b.baseline).max().unwrap_or(0);
        let max_below = non_empty
            .iter()
            .map(|b| b.height().saturating_sub(1 + b.baseline))
            .max()
            .unwrap_or(0);
        let total_h = max_above + 1 + max_below;
        let total_w: usize = non_empty.iter().map(|b| b.width).sum();
        let mut lines = vec![String::new(); total_h];
        for b in non_empty {
            let top = max_above - b.baseline;
            let blank = " ".repeat(b.width);
            for (r, out_row) in lines.iter_mut().enumerate() {
                if r >= top && r < top + b.height() {
                    out_row.push_str(&Self::pad_row(&b.lines[r - top], b.width, ColAlign::Left));
                } else {
                    out_row.push_str(&blank);
                }
            }
        }
        Self {
            lines,
            width: total_w,
            baseline: max_above,
        }
    }

    fn stack_v(rows: Vec<MathBox>, align: ColAlign, baseline: usize) -> Self {
        if rows.is_empty() {
            return Self::empty();
        }
        let max_w = rows.iter().map(|r| r.width).max().unwrap_or(0);
        let mut lines = Vec::new();
        for row in rows {
            for line in row.lines {
                lines.push(Self::pad_row(&line, max_w, align));
            }
        }
        let h = lines.len().max(1);
        Self {
            lines,
            width: max_w,
            baseline: baseline.min(h - 1),
        }
    }

    fn fraction(num: MathBox, den: MathBox) -> Self {
        let bar_w = num.width.max(den.width).max(1);
        let top = num.aligned_to(bar_w, ColAlign::Center);
        let bot = den.aligned_to(bar_w, ColAlign::Center);
        let mut lines = Vec::with_capacity(top.height() + 1 + bot.height());
        lines.extend(top.lines);
        let baseline = lines.len();
        lines.push("─".repeat(bar_w));
        lines.extend(bot.lines);
        Self {
            lines,
            width: bar_w,
            baseline,
        }
    }

    fn radical(deg: Option<MathBox>, inner: MathBox, display: bool) -> Self {
        let deg_prefix = deg.as_ref().map(|d| {
            let flat = d.flatten();
            if flat == "3" {
                "∛".to_owned()
            } else if flat == "4" {
                "∜".to_owned()
            } else {
                let sup = map_to_superscript(&flat).unwrap_or_else(|| flat.clone());
                format!("{sup}√")
            }
        });
        if !display || (inner.height() == 1 && inner.width <= 2) {
            let lead = deg_prefix.unwrap_or_else(|| "√".to_owned());
            let flat = inner.flatten();
            let body = if flat.chars().count() <= 2
                && flat.chars().all(|c| c.is_alphanumeric() || c == '₀' || c == '₁' || c == '₂')
            {
                format!("{lead}{flat}")
            } else {
                format!("{lead}({flat})")
            };
            return Self::atom(body);
        }
        let lead = deg_prefix.unwrap_or_else(|| "√".to_owned());
        let lead_w = UnicodeWidthStr::width(lead.as_str());
        let roof = format!("{}┌{}", " ".repeat(lead_w), "─".repeat(inner.width));
        let mut lines = Vec::with_capacity(inner.height() + 1);
        lines.push(roof);
        for (idx, row) in inner.lines.iter().enumerate() {
            let prefix = if idx + 1 == inner.height() {
                format!("{lead} ")
            } else {
                format!("{}│", " ".repeat(lead_w))
            };
            lines.push(format!("{prefix}{row}"));
        }
        Self {
            width: lead_w + 1 + inner.width,
            baseline: inner.baseline + 1,
            lines,
        }
    }

    fn flatten(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ColAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
struct RenderCtx {
    display: bool,
    stacked_fracs: bool,
    frac_depth: u8,
}

/// Public display-math renderer for `$$ ... $$`, `\[ ... \]`, fenced math/typst blocks,
/// and standalone `\begin{align|equation|cases|gather}...` environments.
pub(super) fn render_display_math(raw_math: &str, max_width: usize) -> Vec<Line<'static>> {
    render_display_math_with_lang(raw_math, max_width, false)
}

pub(super) fn render_display_math_with_lang(
    raw_math: &str,
    max_width: usize,
    force_typst: bool,
) -> Vec<Line<'static>> {
    let trimmed = raw_math.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let normalized = normalize_math_input(trimmed, force_typst);
    let balanced = balance_streaming_tex(&normalized);
    let inner_max = max_width.saturating_sub(4).max(12);

    // Split top-level display lines only when there are no environments and no `\\` breaks.
    let has_env = balanced.contains("\\begin{");
    let has_row_break = contains_tex_row_break(&balanced);
    let blocks: Vec<String> = if !has_env && !has_row_break {
        let ls: Vec<String> = balanced
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        if ls.is_empty() {
            vec![balanced]
        } else {
            ls
        }
    } else {
        vec![balanced]
    };

    let math_style = Style::default().fg(AMBER);
    let rail_style = Style::default().fg(HAIRLINE);
    let mut out = Vec::new();

    for (b_idx, block) in blocks.iter().enumerate() {
        if b_idx > 0 {
            out.push(Line::from(Span::styled("  ▏ ", rail_style)));
        }
        let ctx_2d = RenderCtx {
            display: true,
            stacked_fracs: true,
            frac_depth: 0,
        };
        let mut rendered = render_tex_to_box(block, ctx_2d);
        if rendered.width > inner_max {
            let ctx_compact = RenderCtx {
                display: true,
                stacked_fracs: false,
                frac_depth: 0,
            };
            let compact = render_tex_to_box(block, ctx_compact);
            if compact.width <= rendered.width {
                rendered = compact;
            }
        }
        for row in rendered.lines {
            let clean = row.trim_end();
            if clean.is_empty() {
                continue;
            }
            if UnicodeWidthStr::width(clean) <= inner_max {
                out.push(Line::from(vec![
                    Span::styled("  ▏ ", rail_style),
                    Span::styled(clean.to_owned(), math_style),
                ]));
            } else {
                for (w_idx, wrapped) in wrap_plain(clean, inner_max).into_iter().enumerate() {
                    let prefix = if w_idx == 0 { "  ▏ " } else { "  ▏   " };
                    out.push(Line::from(vec![
                        Span::styled(prefix, rail_style),
                        Span::styled(wrapped, math_style),
                    ]));
                }
            }
        }
    }
    out
}

/// Convert single-line inline LaTeX or Typst math into clean Unicode notation.
pub fn format_latex_math(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let normalized = normalize_math_input(trimmed, false);
    let balanced = balance_streaming_tex(&normalized);
    let ctx = RenderCtx {
        display: false,
        stacked_fracs: false,
        frac_depth: 0,
    };
    let bx = render_tex_to_box(&balanced, ctx);
    bx.flatten()
}

fn contains_tex_row_break(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'\\' && bytes[i + 1] == b'\\' {
            return true;
        }
        i += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Recursive-descent TeX -> 2D MathBox compiler
// ---------------------------------------------------------------------------

fn render_tex_to_box(src: &str, ctx: RenderCtx) -> MathBox {
    // Handle bare top-level `\\` rows (outside any `\begin{...}` environment).
    if ctx.display && !src.contains("\\begin{") && contains_tex_row_break(src) {
        let rows = split_tex_rows(src);
        if rows.len() > 1 {
            let rendered: Vec<MathBox> = rows
                .into_iter()
                .filter(|r| !r.trim().is_empty())
                .map(|r| render_tex_sequence(&r, ctx))
                .collect();
            let mid = rendered.len() / 2;
            return MathBox::stack_v(rendered, ColAlign::Left, mid);
        }
    }
    render_tex_sequence(src, ctx)
}

#[derive(Clone)]
enum SeqItem {
    Box(MathBox),
    Text(String),
    Space,
}

fn render_tex_sequence(src: &str, ctx: RenderCtx) -> MathBox {
    let mut items: Vec<SeqItem> = Vec::new();
    let mut i = 0usize;
    let bytes = src.as_bytes();

    while i < src.len() {
        let ch = src[i..].chars().next().unwrap();

        // Whitespace
        if ch.is_whitespace() {
            while i < src.len() && src[i..].chars().next().is_some_and(char::is_whitespace) {
                i += src[i..].chars().next().unwrap().len_utf8();
            }
            items.push(SeqItem::Space);
            continue;
        }

        // Grouping `{ ... }`
        if ch == '{' {
            if let Some((end, inner)) = find_balanced_pair(src, i, '{', '}') {
                let b = render_tex_sequence(inner, ctx);
                let (next_i, b2) = attach_scripts(src, end, b, ctx, false);
                items.push(SeqItem::Box(b2));
                i = next_i;
                continue;
            }
            i += 1;
            continue;
        }

        // Backslash commands, environments, escaped delimiters, spacing
        if ch == '\\' {
            // Row break `\\` (with optional `*` and `[4pt]`): ignored cleanly if stray in inline
            if bytes.get(i + 1) == Some(&b'\\') {
                i = consume_row_break(src, i);
                if !ctx.display {
                    items.push(SeqItem::Text("; ".to_owned()));
                }
                continue;
            }
            // Escaped symbol commands
            if let Some(next_ch) = src[i + 1..].chars().next() {
                if !next_ch.is_ascii_alphabetic() {
                    i += 1 + next_ch.len_utf8();
                    match next_ch {
                        '!' => {}
                        ',' | ';' | ':' | ' ' => items.push(SeqItem::Space),
                        '{' | '}' | '%' | '#' | '$' | '&' | '_' => {
                            items.push(SeqItem::Text(next_ch.to_string()));
                        }
                        '|' => items.push(SeqItem::Text("‖".to_owned())),
                        _ => items.push(SeqItem::Text(next_ch.to_string())),
                    }
                    continue;
                }
            }
            let cmd_start = i + 1;
            let mut cmd_end = cmd_start;
            while cmd_end < src.len() && bytes[cmd_end].is_ascii_alphabetic() {
                cmd_end += 1;
            }
            let cmd = &src[cmd_start..cmd_end];
            i = cmd_end;

            // Environment `\begin{env} ... \end{env}`
            if cmd == "begin" {
                let ws = skip_ws(src, i);
                if let Some((after_name, env_raw)) = find_balanced_pair(src, ws, '{', '}') {
                    let env = env_raw.trim();
                    if let Some((body, after_end)) = find_matching_end(src, after_name, env) {
                        let b = render_environment(env, body, ctx);
                        let (next_i, b2) = attach_scripts(src, after_end, b, ctx, false);
                        items.push(SeqItem::Box(b2));
                        i = next_i;
                        continue;
                    }
                }
                continue;
            }
            if cmd == "end" {
                let ws = skip_ws(src, i);
                if let Some((after_name, _)) = find_balanced_pair(src, ws, '{', '}') {
                    i = after_name;
                }
                continue;
            }

            // Extensible `\left<delim> ... \right<delim>`
            if cmd == "left" {
                let (after_l, ldelim) = parse_delim_token(src, i);
                if let Some((body, rdelim, after_r)) = find_matching_right(src, after_l) {
                    let inner_box = render_tex_sequence(body, ctx);
                    let wrapped = wrap_delimiters(inner_box, &ldelim, &rdelim);
                    let (next_i, b2) = attach_scripts(src, after_r, wrapped, ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = next_i;
                    continue;
                }
                i = after_l;
                if ldelim != "." {
                    items.push(SeqItem::Text(delim_single(&ldelim).to_owned()));
                }
                continue;
            }
            if matches!(
                cmd,
                "right"
                    | "bigl"
                    | "bigr"
                    | "Bigl"
                    | "Bigr"
                    | "biggl"
                    | "biggr"
                    | "Biggl"
                    | "Biggr"
                    | "big"
                    | "Big"
                    | "displaystyle"
                    | "textstyle"
                    | "scriptstyle"
                    | "limits"
                    | "nolimits"
                    | "notag"
                    | "nonumber"
            ) {
                continue;
            }
            if cmd == "quad" {
                items.push(SeqItem::Text("  ".to_owned()));
                continue;
            }
            if cmd == "qquad" {
                items.push(SeqItem::Text("    ".to_owned()));
                continue;
            }
            if matches!(cmd, "hspace" | "vspace" | "phantom" | "hphantom" | "tag" | "label") {
                let ws = skip_ws(src, i);
                if let Some((end, arg)) = find_balanced_pair(src, ws, '{', '}') {
                    if cmd == "tag" {
                        items.push(SeqItem::Text(format!("  ({})", arg.trim())));
                    }
                    i = end;
                }
                continue;
            }

            // Fractions: `\frac`, `\dfrac`, `\tfrac`, `\cfrac`
            if matches!(cmd, "frac" | "dfrac" | "tfrac" | "cfrac") {
                if let Some((a, b, next_i)) = parse_two_args(src, i) {
                    let use_2d = ctx.display
                        && ctx.stacked_fracs
                        && cmd != "tfrac"
                        && ctx.frac_depth < 2;
                    let sub_ctx = RenderCtx {
                        display: ctx.display && cmd != "tfrac",
                        stacked_fracs: ctx.stacked_fracs && ctx.frac_depth < 1,
                        frac_depth: ctx.frac_depth + 1,
                    };
                    let frac_box = if use_2d {
                        let nb = render_tex_sequence(&a, sub_ctx);
                        let db = render_tex_sequence(&b, sub_ctx);
                        MathBox::fraction(nb, db)
                    } else {
                        let na = render_tex_sequence(&a, sub_ctx).flatten();
                        let nb = render_tex_sequence(&b, sub_ctx).flatten();
                        MathBox::atom(format!("{}/{}", wrap_compound(&na), wrap_compound(&nb)))
                    };
                    let (end_i, b2) = attach_scripts(src, next_i, frac_box, ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }

            // Binomial `\binom{n}{k}`
            if matches!(cmd, "binom" | "dbinom" | "tbinom") {
                if let Some((n, k, next_i)) = parse_two_args(src, i) {
                    let bx = if ctx.display && ctx.stacked_fracs && cmd != "tbinom" {
                        let nb = render_tex_sequence(&n, ctx);
                        let kb = render_tex_sequence(&k, ctx);
                        let stacked = MathBox::stack_v(vec![nb, kb], ColAlign::Center, 0);
                        wrap_delimiters(stacked, "(", ")")
                    } else {
                        let nf = render_tex_sequence(&n, ctx).flatten();
                        let kf = render_tex_sequence(&k, ctx).flatten();
                        MathBox::atom(format!("C({nf}, {kf})"))
                    };
                    let (end_i, b2) = attach_scripts(src, next_i, bx, ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }

            // Radical `\sqrt[deg]{expr}`
            if cmd == "sqrt" {
                let mut cur = skip_ws(src, i);
                let deg = if src.as_bytes().get(cur) == Some(&b'[') {
                    if let Some((after_b, d_inner)) = find_balanced_pair(src, cur, '[', ']') {
                        cur = skip_ws(src, after_b);
                        Some(render_tex_sequence(
                            d_inner,
                            RenderCtx {
                                display: false,
                                stacked_fracs: false,
                                frac_depth: ctx.frac_depth + 1,
                            },
                        ))
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some((arg, next_i)) = parse_one_arg(src, cur) {
                    let inner = render_tex_sequence(&arg, ctx);
                    let rad = MathBox::radical(deg, inner, ctx.display && ctx.stacked_fracs);
                    let (end_i, b2) = attach_scripts(src, next_i, rad, ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }

            // Font & text wrappers
            if matches!(
                cmd,
                "text"
                    | "textbf"
                    | "textit"
                    | "textrm"
                    | "mathrm"
                    | "mathit"
                    | "mathsf"
                    | "mathtt"
                    | "operatorname"
                    | "mbox"
                    | "hbox"
            ) {
                if cmd == "operatorname" && src.as_bytes().get(i) == Some(&b'*') {
                    i += 1;
                }
                if let Some((arg, next_i)) = parse_one_arg(src, i) {
                    let txt = if matches!(cmd, "text" | "textbf" | "textit" | "textrm" | "mbox") {
                        arg.trim().to_owned()
                    } else {
                        render_tex_sequence(
                            &arg,
                            RenderCtx {
                                display: false,
                                stacked_fracs: false,
                                frac_depth: ctx.frac_depth + 1,
                            },
                        )
                        .flatten()
                    };
                    let (end_i, b2) =
                        attach_scripts(src, next_i, MathBox::atom(txt), ctx, cmd == "operatorname");
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }
            if matches!(cmd, "mathbb" | "mathcal" | "mathbf" | "boldsymbol" | "mathfrak") {
                if let Some((arg, next_i)) = parse_one_arg(src, i) {
                    let mapped = match cmd {
                        "mathbb" => map_blackboard(arg.trim()),
                        "mathcal" => map_calligraphic(arg.trim()),
                        "mathbf" | "boldsymbol" => map_math_bold(arg.trim()),
                        "mathfrak" => map_fraktur(arg.trim()),
                        _ => arg.trim().to_owned(),
                    };
                    let (end_i, b2) =
                        attach_scripts(src, next_i, MathBox::atom(mapped), ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }

            // Accents: `\hat`, `\bar`, `\overline`, `\tilde`, `\widetilde`, `\vec`, `\dot`, `\ddot`, `\underline`
            if matches!(
                cmd,
                "hat"
                    | "widehat"
                    | "bar"
                    | "overline"
                    | "tilde"
                    | "widetilde"
                    | "vec"
                    | "dot"
                    | "ddot"
                    | "underline"
            ) {
                if let Some((arg, next_i)) = parse_one_arg(src, i) {
                    let inner = render_tex_sequence(
                        &arg,
                        RenderCtx {
                            display: false,
                            stacked_fracs: false,
                            frac_depth: ctx.frac_depth + 1,
                        },
                    )
                    .flatten();
                    let comb = match cmd {
                        "hat" | "widehat" => '\u{0302}',
                        "bar" | "overline" => '\u{0304}',
                        "tilde" | "widetilde" => '\u{0303}',
                        "vec" => '\u{20D7}',
                        "dot" => '\u{0307}',
                        "ddot" => '\u{0308}',
                        _ => '\u{0332}',
                    };
                    let decorated = if inner.chars().count() == 1 {
                        format!("{inner}{comb}")
                    } else {
                        inner
                            .chars()
                            .map(|c| {
                                if c.is_whitespace() {
                                    c.to_string()
                                } else {
                                    format!("{c}{comb}")
                                }
                            })
                            .collect()
                    };
                    let (end_i, b2) =
                        attach_scripts(src, next_i, MathBox::atom(decorated), ctx, false);
                    items.push(SeqItem::Box(b2));
                    i = end_i;
                    continue;
                }
            }

            // Big operators (support stacked limits in display mode)
            if let Some((sym, stack_limits)) = lookup_big_operator(cmd) {
                let (end_i, b2) =
                    attach_scripts(src, i, MathBox::atom(sym), ctx, stack_limits);
                items.push(SeqItem::Box(b2));
                i = end_i;
                continue;
            }

            // Named symbols & functions
            if let Some(sym) = lookup_latex_symbol(cmd) {
                let (end_i, b2) = attach_scripts(src, i, MathBox::atom(sym), ctx, false);
                items.push(SeqItem::Box(b2));
                i = end_i;
                continue;
            }

            // Unknown command: strip leading `\` if it looks like a math operator name (`\Var`, `\Cov`),
            // otherwise render bare command cleanly without crashing.
            let (end_i, b2) = attach_scripts(src, i, MathBox::atom(cmd), ctx, false);
            items.push(SeqItem::Box(b2));
            i = end_i;
            continue;
        }

        // Prime shorthand `'` / `''`
        if ch == '\'' {
            let mut count = 0usize;
            while src[i..].starts_with('\'') {
                count += 1;
                i += 1;
            }
            let p = match count {
                1 => "′".to_owned(),
                2 => "″".to_owned(),
                3 => "‴".to_owned(),
                _ => "′".repeat(count),
            };
            items.push(SeqItem::Text(p));
            continue;
        }

        // Bare superscript / subscript attached to previous item
        if ch == '^' || ch == '_' {
            let base = pop_last_item_as_box(&mut items);
            let (end_i, b2) = attach_scripts(src, i, base, ctx, false);
            items.push(SeqItem::Box(b2));
            i = end_i;
            continue;
        }

        // Ordinary characters
        i += ch.len_utf8();
        let next_b = MathBox::atom(ch.to_string());
        let (end_i, b2) = attach_scripts(src, i, next_b, ctx, false);
        items.push(SeqItem::Box(b2));
        i = end_i;
    }

    assemble_sequence(items, ctx)
}

fn pop_last_item_as_box(items: &mut Vec<SeqItem>) -> MathBox {
    while matches!(items.last(), Some(SeqItem::Space)) {
        items.pop();
    }
    match items.pop() {
        Some(SeqItem::Box(b)) => b,
        Some(SeqItem::Text(t)) => MathBox::atom(t),
        _ => MathBox::empty(),
    }
}

/// Assemble sequence items into one baseline-aligned `MathBox`, normalizing TeX operator spacing
/// cleanly without injecting extra spaces inside tight inline expressions like `a+b`.
fn assemble_sequence(items: Vec<SeqItem>, ctx: RenderCtx) -> MathBox {
    let mut boxes: Vec<MathBox> = Vec::new();
    let mut prev_kind = TokenKind::Start;
    let mut pending_space = false;

    for item in items {
        match item {
            SeqItem::Space => {
                if prev_kind != TokenKind::Start {
                    pending_space = true;
                }
            }
            SeqItem::Text(t) => {
                push_spaced_box(&mut boxes, MathBox::atom(t), &mut prev_kind, &mut pending_space, ctx);
            }
            SeqItem::Box(b) => {
                if !b.is_empty() {
                    push_spaced_box(&mut boxes, b, &mut prev_kind, &mut pending_space, ctx);
                }
            }
        }
    }

    MathBox::concat_h(&boxes)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TokenKind {
    Start,
    Open,
    Close,
    Punct,
    Relation,
    Binary,
    Atom,
    Tall,
}

fn classify_box(b: &MathBox) -> TokenKind {
    if b.height() > 1 {
        return TokenKind::Tall;
    }
    let s = b.lines.first().map(String::as_str).unwrap_or("");
    match s {
        "(" | "[" | "{" | "⟨" | "⌈" | "⌊" => TokenKind::Open,
        ")" | "]" | "}" | "⟩" | "⌉" | "⌋" => TokenKind::Close,
        "," | "." | ";" | ":" => TokenKind::Punct,
        "=" | "≤" | "≥" | "<" | ">" | "≠" | "≈" | "≡" | "≅" | "∼" | "≃" | "∝" | "≪" | "≫"
        | "→" | "←" | "↔" | "⇒" | "⇐" | "⇔" | "↦" | "∈" | "∉" | "∋" | "⊂" | "⊃" | "⊆" | "⊇" => {
            TokenKind::Relation
        }
        "+" | "-" | "−" | "±" | "∓" | "×" | "÷" | "⋅" | "⊕" | "⊗" | "∪" | "∩" | "∧" | "∨" => {
            TokenKind::Binary
        }
        _ => TokenKind::Atom,
    }
}

fn push_spaced_box(
    out: &mut Vec<MathBox>,
    mut bx: MathBox,
    prev: &mut TokenKind,
    pending_space: &mut bool,
    ctx: RenderCtx,
) {
    let mut kind = classify_box(&bx);
    // Convert ASCII binary minus `-` to true Unicode minus `−` in display math.
    if ctx.display && bx.height() == 1 && bx.lines[0] == "-" {
        bx = MathBox::atom("−");
        kind = TokenKind::Binary;
    }

    let is_unary_sign = matches!(kind, TokenKind::Binary)
        && bx.height() == 1
        && matches!(bx.lines[0].as_str(), "+" | "-" | "−" | "±" | "∓")
        && matches!(
            *prev,
            TokenKind::Start | TokenKind::Open | TokenKind::Relation | TokenKind::Punct
        );

    let need_space = if matches!(
        (*prev, kind),
        (TokenKind::Start | TokenKind::Open, _) | (_, TokenKind::Punct | TokenKind::Close)
    ) {
        false
    } else if kind == TokenKind::Relation
        || *prev == TokenKind::Relation
        || kind == TokenKind::Tall
        || *prev == TokenKind::Tall
        || (ctx.display
            && !is_unary_sign
            && (kind == TokenKind::Binary || *prev == TokenKind::Binary))
        || *prev == TokenKind::Punct
    {
        true
    } else if *pending_space {
        // Keep explicit TeX spaces between atoms, functions, and differential `dx`.
        let prev_text = out.last().and_then(|b| b.lines.first()).map(String::as_str).unwrap_or("");
        let cur_text = bx.lines.first().map(String::as_str).unwrap_or("");
        let prev_greek_or_sym = prev_text.chars().all(|c| !c.is_ascii_alphanumeric())
            && !matches!(prev_text, ")" | "]" | "}");
        let is_single_greek_before_var = matches!(prev_text, "Δ" | "∇" | "∂");
        !(is_single_greek_before_var && cur_text.chars().all(char::is_alphabetic))
            && !(prev_greek_or_sym && matches!(prev_text, "√"))
    } else {
        false
    };

    if need_space {
        out.push(MathBox::atom(" "));
    }
    *prev = if is_unary_sign { TokenKind::Open } else { kind };
    *pending_space = false;
    out.push(bx);
}

// ---------------------------------------------------------------------------
// Scripts (`_`, `^`) & Big Operator Limits
// ---------------------------------------------------------------------------

fn attach_scripts(
    src: &str,
    mut pos: usize,
    base: MathBox,
    ctx: RenderCtx,
    allow_stacked_limits: bool,
) -> (usize, MathBox) {
    let mut sub: Option<String> = None;
    let mut sup: Option<String> = None;

    loop {
        let ws = skip_ws(src, pos);
        let Some(ch) = src[ws..].chars().next() else {
            break;
        };
        if ch == '_' && sub.is_none() {
            if let Some((arg, next_pos)) = parse_one_arg(src, ws + 1) {
                sub = Some(arg);
                pos = next_pos;
                continue;
            }
        } else if ch == '^' && sup.is_none() {
            if let Some((arg, next_pos)) = parse_one_arg(src, ws + 1) {
                sup = Some(arg);
                pos = next_pos;
                continue;
            }
        }
        break;
    }

    if sub.is_none() && sup.is_none() {
        return (pos, base);
    }

    let script_ctx = RenderCtx {
        display: false,
        stacked_fracs: false,
        frac_depth: ctx.frac_depth + 1,
    };
    let sub_str = sub.as_deref().map(|s| render_tex_sequence(s, script_ctx).flatten());
    let sup_str = sup.as_deref().map(|s| render_tex_sequence(s, script_ctx).flatten());

    // Stacked limits for big operators in display mode (`\sum`, `\prod`, `\lim`, tall `\int`).
    if allow_stacked_limits && ctx.display && ctx.stacked_fracs && base.height() == 1 {
        let is_integral = matches!(base.lines[0].as_str(), "∫" | "∬" | "∭" | "∮");
        let compact_int = is_integral
            && sub_str.as_deref().is_none_or(|s| map_to_subscript(s).is_some())
            && sup_str.as_deref().is_none_or(|s| map_to_superscript(s).is_some());
        if !compact_int {
            let mut rows = Vec::new();
            let mut base_row = 0usize;
            if let Some(ref u) = sup_str {
                rows.push(MathBox::atom(u.clone()));
                base_row = 1;
            }
            rows.push(base);
            if let Some(ref d) = sub_str {
                rows.push(MathBox::atom(d.clone()));
            }
            return (pos, MathBox::stack_v(rows, ColAlign::Center, base_row));
        }
    }

    let formatted_sub = sub_str.as_deref().map(format_subscript_str);
    let formatted_sup = sup_str.as_deref().map(format_superscript_str);

    // Multi-line base (e.g. `\left(\frac{2}{3}\right)^2`): place superscript on top row,
    // subscript on bottom row!
    if base.height() > 1 {
        let mut out = base;
        let top_add = formatted_sup.unwrap_or_default();
        let bot_add = formatted_sub.unwrap_or_default();
        let extra_w = UnicodeWidthStr::width(top_add.as_str())
            .max(UnicodeWidthStr::width(bot_add.as_str()));
        if extra_w > 0 {
            let h = out.height();
            for (r, row) in out.lines.iter_mut().enumerate() {
                let add = if r == 0 {
                    top_add.as_str()
                } else if r + 1 == h {
                    bot_add.as_str()
                } else {
                    ""
                };
                row.push_str(&MathBox::pad_row(add, extra_w, ColAlign::Left));
            }
            out.width += extra_w;
        }
        return (pos, out);
    }

    let mut combined = base.lines.into_iter().next().unwrap_or_default();
    if let Some(s) = formatted_sub {
        combined.push_str(&s);
    }
    if let Some(u) = formatted_sup {
        combined.push_str(&u);
    }
    (pos, MathBox::atom(combined))
}

fn format_subscript_str(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if let Some(m) = map_to_subscript(t) {
        return m;
    }
    let is_simple = t.chars().all(|c| c.is_alphanumeric());
    if is_simple {
        format!("_{t}")
    } else {
        format!("_({t})")
    }
}

fn format_superscript_str(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    match t {
        "∘" | "°" => return "°".to_owned(),
        "⊤" => return "ᵀ".to_owned(),
        "′" => return "′".to_owned(),
        "*" | "∗" => return "*".to_owned(),
        _ => {}
    }
    if let Some(m) = map_to_superscript(t) {
        return m;
    }
    let is_simple = t.chars().count() == 1 && t.chars().all(|c| c.is_alphanumeric());
    if is_simple {
        format!("^{t}")
    } else {
        format!("^({t})")
    }
}

// ---------------------------------------------------------------------------
// LaTeX Environments (`cases`, `aligned`, `align`, `gather`, `*matrix`, `array`)
// ---------------------------------------------------------------------------

fn render_environment(env: &str, body: &str, ctx: RenderCtx) -> MathBox {
    let mut content = body.trim();
    let mut array_cols: Vec<ColAlign> = Vec::new();
    if env == "array" {
        if let Some((after_spec, spec)) = find_balanced_pair(content, 0, '{', '}') {
            for ch in spec.chars() {
                match ch {
                    'l' => array_cols.push(ColAlign::Left),
                    'c' => array_cols.push(ColAlign::Center),
                    'r' => array_cols.push(ColAlign::Right),
                    _ => {}
                }
            }
            content = content[after_spec..].trim();
        }
    }

    let raw_rows = split_tex_rows(content);
    let rows: Vec<Vec<String>> = raw_rows
        .into_iter()
        .filter(|r| !r.trim().is_empty())
        .map(|r| split_tex_cols(&r))
        .collect();
    if rows.is_empty() {
        return MathBox::empty();
    }

    let num_cols = rows.iter().map(Vec::len).max().unwrap_or(1);
    let cell_ctx = RenderCtx {
        display: ctx.display,
        stacked_fracs: ctx.stacked_fracs && !matches!(env, "smallmatrix"),
        frac_depth: ctx.frac_depth,
    };

    let grid: Vec<Vec<MathBox>> = rows
        .iter()
        .map(|r| {
            let mut boxes: Vec<MathBox> = r
                .iter()
                .map(|c| render_tex_sequence(c.trim(), cell_ctx))
                .collect();
            while boxes.len() < num_cols {
                boxes.push(MathBox::empty());
            }
            boxes
        })
        .collect();

    let mut col_widths = vec![0usize; num_cols];
    for row in &grid {
        for (c, b) in row.iter().enumerate() {
            col_widths[c] = col_widths[c].max(b.width);
        }
    }

    let is_aligned = matches!(
        env,
        "aligned" | "align" | "align*" | "alignedat" | "split" | "eqnarray" | "eqnarray*"
    );
    let is_cases = matches!(env, "cases" | "dcases" | "rcases");
    let is_gather = matches!(env, "gather" | "gather*" | "gathered" | "equation" | "equation*" | "multline" | "multline*");

    let mut assembled_rows = Vec::with_capacity(grid.len());
    for row in grid {
        let mut parts = Vec::new();
        for (c, cell) in row.into_iter().enumerate() {
            if c > 0 {
                let sep = if is_cases {
                    "   "
                } else if is_aligned {
                    if c % 2 == 1 { " " } else { "   " }
                } else {
                    "  "
                };
                parts.push(MathBox::atom(sep));
            }
            let align = if is_cases {
                ColAlign::Left
            } else if is_aligned {
                if c % 2 == 0 {
                    ColAlign::Right
                } else {
                    ColAlign::Left
                }
            } else if is_gather {
                ColAlign::Left
            } else if env == "array" {
                array_cols.get(c).copied().unwrap_or(ColAlign::Center)
            } else {
                ColAlign::Center
            };
            parts.push(cell.aligned_to(col_widths[c], align));
        }
        assembled_rows.push(MathBox::concat_h(&parts));
    }

    let total_lines: usize = assembled_rows.iter().map(MathBox::height).sum();
    let stacked = MathBox::stack_v(assembled_rows, ColAlign::Left, total_lines / 2);

    match env {
        "cases" | "dcases" => wrap_delimiters(stacked, "{", "."),
        "rcases" => wrap_delimiters(stacked, ".", "}"),
        "pmatrix" => wrap_delimiters(stacked, "(", ")"),
        "bmatrix" => wrap_delimiters(stacked, "[", "]"),
        "Bmatrix" => wrap_delimiters(stacked, "{", "}"),
        "vmatrix" => wrap_delimiters(stacked, "|", "|"),
        "Vmatrix" => wrap_delimiters(stacked, "\\|", "\\|"),
        _ => stacked,
    }
}

fn wrap_delimiters(inner: MathBox, left: &str, right: &str) -> MathBox {
    let h = inner.height();
    let baseline = inner.baseline;
    let lcol = build_delim_column(left, h, true);
    let rcol = build_delim_column(right, h, false);
    let mut lines = Vec::with_capacity(h);
    let lw = lcol.as_ref().map_or(0, |c| UnicodeWidthStr::width(c[0].as_str()));
    let rw = rcol.as_ref().map_or(0, |c| UnicodeWidthStr::width(c[0].as_str()));
    for r in 0..h {
        let mut row = String::new();
        if let Some(ref lc) = lcol {
            row.push_str(&lc[r]);
        }
        row.push_str(&inner.lines[r]);
        if let Some(ref rc) = rcol {
            row.push_str(&rc[r]);
        }
        lines.push(row);
    }
    MathBox {
        lines,
        width: lw + inner.width + rw,
        baseline,
    }
}

// ---------------------------------------------------------------------------
// Low-level TeX Scanner Helpers
// ---------------------------------------------------------------------------

fn skip_ws(s: &str, mut i: usize) -> usize {
    while i < s.len() {
        let ch = s[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    i
}

fn parse_one_arg(s: &str, pos: usize) -> Option<(String, usize)> {
    let cur = skip_ws(s, pos);
    if cur >= s.len() {
        return None;
    }
    if s.as_bytes()[cur] == b'{' {
        if let Some((end, inner)) = find_balanced_pair(s, cur, '{', '}') {
            return Some((inner.to_owned(), end));
        }
    }
    if s.as_bytes()[cur] == b'\\' {
        let mut end = cur + 1;
        if let Some(c) = s[end..].chars().next() {
            if c.is_ascii_alphabetic() {
                while end < s.len() && s.as_bytes()[end].is_ascii_alphabetic() {
                    end += 1;
                }
            } else {
                end += c.len_utf8();
            }
        }
        return Some((s[cur..end].to_owned(), end));
    }
    let ch = s[cur..].chars().next()?;
    Some((ch.to_string(), cur + ch.len_utf8()))
}

fn parse_two_args(s: &str, pos: usize) -> Option<(String, String, usize)> {
    let (a, mid) = parse_one_arg(s, pos)?;
    let (b, end) = parse_one_arg(s, mid)?;
    Some((a, b, end))
}

fn parse_delim_token(s: &str, pos: usize) -> (usize, String) {
    let cur = skip_ws(s, pos);
    if cur >= s.len() {
        return (cur, String::new());
    }
    if s.as_bytes()[cur] == b'\\' {
        let mut end = cur + 1;
        if let Some(c) = s[end..].chars().next() {
            if c.is_ascii_alphabetic() {
                while end < s.len() && s.as_bytes()[end].is_ascii_alphabetic() {
                    end += 1;
                }
            } else {
                end += c.len_utf8();
            }
        }
        return (end, s[cur..end].to_owned());
    }
    let ch = s[cur..].chars().next().unwrap();
    (cur + ch.len_utf8(), ch.to_string())
}

fn find_matching_right(s: &str, start: usize) -> Option<(&str, String, usize)> {
    let mut depth = 1usize;
    let mut i = start;
    while i < s.len() {
        if s[i..].starts_with("\\left")
            && !s[i + 5..].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        {
            depth += 1;
            let (next_i, _) = parse_delim_token(s, i + 5);
            i = next_i;
            continue;
        }
        if s[i..].starts_with("\\right")
            && !s[i + 6..].chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        {
            depth -= 1;
            let (next_i, rdelim) = parse_delim_token(s, i + 6);
            if depth == 0 {
                return Some((&s[start..i], rdelim, next_i));
            }
            i = next_i;
            continue;
        }
        i += s[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

fn find_matching_end<'a>(s: &'a str, start: usize, env: &str) -> Option<(&'a str, usize)> {
    let mut depth = 1usize;
    let mut i = start;
    while i < s.len() {
        if let Some(rest) = s[i..].strip_prefix("\\begin{") {
            if let Some(end) = rest.find('}') {
                if rest[..end].trim() == env {
                    depth += 1;
                }
                i += 7 + end + 1;
                continue;
            }
        } else if let Some(rest) = s[i..].strip_prefix("\\end{") {
            if let Some(end) = rest.find('}') {
                let name = rest[..end].trim();
                let after = i + 5 + end + 1;
                if name == env {
                    depth -= 1;
                    if depth == 0 {
                        return Some((&s[start..i], after));
                    }
                }
                i = after;
                continue;
            }
        }
        i += s[i..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Consume `\\`, optional `*`, and optional TeX dimension `[4pt]` / `[1.2em]` without eating
/// a bracketed expression like `[0, 1]` on the next row.
fn consume_row_break(s: &str, start: usize) -> usize {
    let mut i = start + 2;
    if s.as_bytes().get(i) == Some(&b'*') {
        i += 1;
    }
    let mut j = i;
    while j < s.len() && matches!(s.as_bytes()[j], b' ' | b'\t') {
        j += 1;
    }
    if s.as_bytes().get(j) == Some(&b'[') {
        if let Some((after_b, inner)) = find_balanced_pair(s, j, '[', ']') {
            if looks_like_tex_dimension(inner) {
                return after_b;
            }
        }
    }
    i
}

fn looks_like_tex_dimension(inner: &str) -> bool {
    let t = inner.trim().to_ascii_lowercase();
    if t.is_empty() || t.len() > 20 {
        return false;
    }
    if t.starts_with("\\jot") || t.starts_with("\\baselineskip") {
        return true;
    }
    for unit in ["pt", "pc", "in", "bp", "cm", "mm", "dd", "cc", "sp", "em", "ex", "mu"] {
        if let Some(num) = t.strip_suffix(unit) {
            let num = num.trim();
            if !num.is_empty()
                && num
                    .chars()
                    .all(|c| c.is_ascii_digit() || matches!(c, '.' | '+' | '-'))
            {
                return true;
            }
        }
    }
    false
}

fn split_tex_rows(s: &str) -> Vec<String> {
    let mut rows = Vec::new();
    let mut cur = String::new();
    let mut brace_depth = 0usize;
    let mut env_depth = 0usize;
    let mut i = 0usize;
    let bytes = s.as_bytes();
    while i < s.len() {
        if s[i..].starts_with("\\begin{") {
            env_depth += 1;
            cur.push_str("\\begin{");
            i += 7;
            continue;
        }
        if s[i..].starts_with("\\end{") {
            env_depth = env_depth.saturating_sub(1);
            cur.push_str("\\end{");
            i += 5;
            continue;
        }
        if brace_depth == 0 && env_depth == 0 && bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'\\') {
            rows.push(std::mem::take(&mut cur));
            i = consume_row_break(s, i);
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        if ch == '\\' {
            cur.push(ch);
            i += 1;
            if let Some(nc) = s[i..].chars().next() {
                cur.push(nc);
                i += nc.len_utf8();
            }
            continue;
        }
        match ch {
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            _ => {}
        }
        cur.push(ch);
        i += ch.len_utf8();
    }
    rows.push(cur);
    rows
}

fn split_tex_cols(s: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut brace_depth = 0usize;
    let mut env_depth = 0usize;
    let mut i = 0usize;
    while i < s.len() {
        if s[i..].starts_with("\\begin{") {
            env_depth += 1;
            cur.push_str("\\begin{");
            i += 7;
            continue;
        }
        if s[i..].starts_with("\\end{") {
            env_depth = env_depth.saturating_sub(1);
            cur.push_str("\\end{");
            i += 5;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        if ch == '\\' {
            cur.push(ch);
            i += 1;
            if let Some(nc) = s[i..].chars().next() {
                cur.push(nc);
                i += nc.len_utf8();
            }
            continue;
        }
        if ch == '&' && brace_depth == 0 && env_depth == 0 {
            cols.push(std::mem::take(&mut cur));
            i += 1;
            continue;
        }
        match ch {
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            _ => {}
        }
        cur.push(ch);
        i += ch.len_utf8();
    }
    cols.push(cur);
    cols
}

fn wrap_compound(expr: &str) -> String {
    let is_simple = !expr.is_empty()
        && expr
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '^' | '.' | '√' | '′'));
    if is_simple {
        expr.to_owned()
    } else {
        format!("({expr})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_screenshot4_cases_and_aligned_without_artifacts() {
        let cases = r"
F_X(x)=\Pr(X\le x)=
\begin{cases}
0, & x<0,\\
x^2, & 0\le x\le 1,\\
1, & x>1.
\end{cases}
";
        let out: String = render_display_math(cases, 80)
            .into_iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(out.contains('⎧') && out.contains('⎨') && out.contains('⎩'), "tall brace:\n{out}");
        assert!(out.contains("Pr(X ≤ x)"), "Pr operator:\n{out}");
        assert!(!out.contains("\\begin"), "no raw begin:\n{out}");
        assert!(!out.contains("\\Pr"), "no raw Pr:\n{out}");
        assert!(!out.contains("∫ "), "no fake integral rail:\n{out}");
        assert!(!out.contains(';'), "no broken semicolon:\n{out}");

        let aligned = r"
\begin{aligned}
\mathbb{E}[X]
&= \int_0^1 x\,(2x)\,dx
= 2/3,\\[4pt]
\mathbb{E}[X^2]
&= \int_0^1 x^2\,(2x)\,dx
= 1/2,\\[4pt]
\operatorname{Var}(X)
&= \mathbb{E}[X^2]-(\mathbb{E}[X])^2
= 1/2-(2/3)^2
= 1/18.
\end{aligned}
";
        let aligned_lines: Vec<String> = render_display_math(aligned, 96)
            .into_iter()
            .map(|l| l.to_string())
            .collect();
        let aligned_txt = aligned_lines.join("\n");
        assert_eq!(aligned_lines.len(), 3, "3 aligned rows:\n{aligned_txt}");
        assert!(!aligned_txt.contains("[4pt]"), "no raw [4pt]:\n{aligned_txt}");
        assert!(!aligned_txt.contains("aligned"), "no raw env:\n{aligned_txt}");
        assert!(aligned_txt.contains("Var(X)"), "Var operator:\n{aligned_txt}");
        // All three `=` signs must land on the exact same display column!
        let eq_cols: Vec<usize> = aligned_lines
            .iter()
            .map(|l| {
                let before = l.split('=').next().unwrap();
                UnicodeWidthStr::width(before)
            })
            .collect();
        assert_eq!(eq_cols[0], eq_cols[1], "eq col mismatch:\n{aligned_txt}");
        assert_eq!(eq_cols[1], eq_cols[2], "eq col mismatch:\n{aligned_txt}");
    }

    #[test]
    fn renders_2d_fractions_matrices_typst_and_streaming_partial() {
        let frac = render_display_math(r"\frac{1}{18} + \sqrt{x^2 + 1}", 60)
            .into_iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(frac.contains("──"), "2D fraction bar:\n{frac}");
        assert!(frac.contains("┌──"), "2D radical roof:\n{frac}");

        let mat = render_display_math(r"A = \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix}", 60)
            .into_iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(mat.contains('⎛') && mat.contains('⎝'), "tall matrix parens:\n{mat}");

        let typ = render_display_math_with_lang("bb(E)[X] = frac(2, 3) => x <= 1", 60, true)
            .into_iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(typ.contains("𝔼[X]") && typ.contains('─') && typ.contains('⇒'), "typst 2D:\n{typ}");

        // Streaming incomplete environment must not crash or flash raw `\begin`.
        let partial = render_display_math(r"\begin{cases} 0, & x < 0 \\ x^2", 60)
            .into_iter()
            .map(|l| l.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(partial.contains('⎧') && !partial.contains("\\begin"), "streaming safe:\n{partial}");
    }
}
