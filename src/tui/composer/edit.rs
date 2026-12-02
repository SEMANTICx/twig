//! Clean-room inline editing invariants for TUI `Composer`:
//! - Atomic paste-pill boundaries + two-stage `Armed` (`UntilNextIntent`) pill deletion
//! - `750ms` contiguous-offset typing coalescer + bounded Undo/Redo (`Ctrl+Z` / `Ctrl+Y`)
//! - Sticky display-width `GoalCol` across multiline `Up`/`Down` navigation
//! - Identifier / path / CJK subword motion & deletion (`Alt/Ctrl+Left/Right`, `Alt+Backspace`)
//! - Context-aware delimiter pairing & cross-width closer overtype (`)` skips `)` or `）`).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::super::theme::display_width;
use super::Composer;

const UNDO_CAP: usize = 64;
const TYPING_COALESCE_WINDOW: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EditOrigin {
    TypingInsert,
    TypingDelete,
    Discrete,
}

#[derive(Clone)]
pub(super) struct UndoEntry {
    pub text: String,
    pub cursor: usize,
    pub pastes: HashMap<String, String>,
    pub origin: EditOrigin,
    pub at: Instant,
    pub post_cursor: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Space,
    Ident,
    Cjk,
    Punct,
}

fn is_cjk_char(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF66..=0xFF9F
            | 0x20000..=0x2EBFF
    )
}

fn char_class(c: char) -> CharClass {
    if c.is_whitespace() {
        CharClass::Space
    } else if is_cjk_char(c) {
        CharClass::Cjk
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::Ident
    } else {
        CharClass::Punct
    }
}

fn is_word_or_cjk(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_cjk_char(c)
}

fn pair_closer_for(ch: char) -> Option<(char, bool)> {
    match ch {
        '(' => Some((')', false)),
        '[' => Some((']', false)),
        '{' => Some(('}', false)),
        '（' => Some(('）', false)),
        '“' => Some(('”', false)),
        '`' => Some(('`', true)),
        '"' => Some(('"', true)),
        _ => None,
    }
}

fn is_matching_closer_ahead(typed: char, ahead: char) -> bool {
    match typed {
        ')' => ahead == ')' || ahead == '）',
        ']' | '}' | '`' | '"' | '）' | '”' => ahead == typed,
        _ => false,
    }
}

fn is_empty_pair(left: char, right: char) -> bool {
    matches!(
        (left, right),
        ('(', ')')
            | ('[', ']')
            | ('{', '}')
            | ('`', '`')
            | ('"', '"')
            | ('（', '）')
            | ('“', '”')
    )
}

impl Composer {
    /// Clear transient `UntilNextIntent` state (`armed_pill`) and vertical `goal_col` unless kept.
    pub(super) fn settle_transient(&mut self, keep_armed: bool, keep_goal: bool) {
        if !keep_armed {
            self.armed_pill = None;
        }
        if !keep_goal {
            self.goal_col = None;
        }
    }

    pub(super) fn reset_edit_trackers(&mut self) {
        self.armed_pill = None;
        self.goal_col = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    #[cfg(test)]
    pub fn armed_pill(&self) -> Option<&str> {
        self.armed_pill.as_deref()
    }

    fn pill_ending_at(&self, pos: usize) -> Option<(usize, usize, String)> {
        let prefix = self.text.get(..pos)?;
        self.pastes
            .keys()
            .find(|k| prefix.ends_with(k.as_str()))
            .map(|k| (pos - k.len(), pos, k.clone()))
    }

    fn pill_starting_at(&self, pos: usize) -> Option<(usize, usize, String)> {
        let suffix = self.text.get(pos..)?;
        self.pastes
            .keys()
            .find(|k| suffix.starts_with(k.as_str()))
            .map(|k| (pos, pos + k.len(), k.clone()))
    }

    fn pill_containing(&self, pos: usize) -> Option<(usize, usize)> {
        for token in self.pastes.keys() {
            let mut search_from = 0;
            while let Some(rel) = self.text[search_from..].find(token.as_str()) {
                let start = search_from + rel;
                let end = start + token.len();
                if pos > start && pos < end {
                    return Some((start, end));
                }
                search_from = end;
            }
        }
        None
    }

    pub(super) fn record_undo_step(&mut self, origin: EditOrigin, now: Instant) {
        self.redo_stack.clear();
        let coalesce = if matches!(origin, EditOrigin::TypingInsert | EditOrigin::TypingDelete) {
            self.undo_stack.last().is_some_and(|prev| {
                prev.origin == origin
                    && now.saturating_duration_since(prev.at) <= TYPING_COALESCE_WINDOW
                    && prev.post_cursor == self.cursor
            })
        } else {
            false
        };
        if !coalesce {
            if self.undo_stack.len() >= UNDO_CAP {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(UndoEntry {
                text: self.text.clone(),
                cursor: self.cursor,
                pastes: self.pastes.clone(),
                origin,
                at: now,
                post_cursor: self.cursor,
            });
        }
    }

    pub(super) fn finish_undo_step(&mut self, now: Instant) {
        if let Some(last) = self.undo_stack.last_mut() {
            last.at = now;
            last.post_cursor = self.cursor;
        }
    }

    pub fn undo(&mut self) -> bool {
        self.settle_transient(false, false);
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(UndoEntry {
            text: std::mem::replace(&mut self.text, entry.text),
            cursor: std::mem::replace(&mut self.cursor, entry.cursor),
            pastes: std::mem::replace(&mut self.pastes, entry.pastes),
            origin: EditOrigin::Discrete,
            at: Instant::now(),
            post_cursor: entry.cursor,
        });
        self.history_idx = None;
        true
    }

    pub fn redo(&mut self) -> bool {
        self.settle_transient(false, false);
        let Some(entry) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(UndoEntry {
            text: std::mem::replace(&mut self.text, entry.text),
            cursor: std::mem::replace(&mut self.cursor, entry.cursor),
            pastes: std::mem::replace(&mut self.pastes, entry.pastes),
            origin: EditOrigin::Discrete,
            at: Instant::now(),
            post_cursor: entry.cursor,
        });
        self.history_idx = None;
        true
    }

    pub fn insert_char_at(&mut self, ch: char, now: Instant) {
        self.settle_transient(false, false);
        if let Some((_, end)) = self.pill_containing(self.cursor) {
            self.cursor = end;
        }
        let ahead = self.text[self.cursor..].chars().next();
        if ch != '\n' {
            if let Some(next_ch) = ahead {
                if is_matching_closer_ahead(ch, next_ch) {
                    self.cursor += next_ch.len_utf8();
                    self.history_idx = None;
                    self.popup_sel = 0;
                    return;
                }
            }
            if let Some((closer, symmetric)) = pair_closer_for(ch) {
                let prev = self.text[..self.cursor].chars().next_back();
                let suppress_ahead = ahead.is_some_and(is_word_or_cjk);
                let suppress_behind = symmetric && prev.is_some_and(is_word_or_cjk);
                if !suppress_ahead && !suppress_behind {
                    self.record_undo_step(EditOrigin::TypingInsert, now);
                    let mut pair = String::with_capacity(ch.len_utf8() + closer.len_utf8());
                    pair.push(ch);
                    pair.push(closer);
                    self.text.insert_str(self.cursor, &pair);
                    self.cursor += ch.len_utf8();
                    self.finish_undo_step(now);
                    self.history_idx = None;
                    self.popup_sel = 0;
                    return;
                }
            }
        }
        let origin = if ch == '\n' {
            EditOrigin::Discrete
        } else {
            EditOrigin::TypingInsert
        };
        self.record_undo_step(origin, now);
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
        self.finish_undo_step(now);
        self.history_idx = None;
        self.popup_sel = 0;
    }

    pub fn backspace_at(&mut self, now: Instant) {
        self.goal_col = None;
        if self.cursor == 0 {
            self.armed_pill = None;
            return;
        }
        if let Some((start, end, pill)) = self.pill_ending_at(self.cursor) {
            if self.armed_pill.as_deref() == Some(pill.as_str()) {
                self.armed_pill = None;
                self.record_undo_step(EditOrigin::Discrete, now);
                self.text.drain(start..end);
                self.cursor = start;
                self.pastes.remove(&pill);
                self.finish_undo_step(now);
                self.history_idx = None;
            } else {
                self.armed_pill = Some(pill);
            }
            return;
        }
        self.armed_pill = None;
        let prev_opt = self.text[..self.cursor].char_indices().next_back();
        let next_opt = self.text[self.cursor..].chars().next();
        if let (Some((prev_idx, prev_ch)), Some(next_ch)) = (prev_opt, next_opt) {
            if is_empty_pair(prev_ch, next_ch) {
                self.record_undo_step(EditOrigin::TypingDelete, now);
                self.text.drain(prev_idx..self.cursor + next_ch.len_utf8());
                self.cursor = prev_idx;
                self.finish_undo_step(now);
                self.history_idx = None;
                self.popup_sel = 0;
                return;
            }
        }
        let prev = prev_opt.map(|(i, _)| i).unwrap_or(0);
        self.record_undo_step(EditOrigin::TypingDelete, now);
        self.text.drain(prev..self.cursor);
        self.cursor = prev;
        self.finish_undo_step(now);
        self.history_idx = None;
        self.popup_sel = 0;
    }

    pub fn delete_forward_at(&mut self, now: Instant) {
        self.goal_col = None;
        if self.cursor >= self.text.len() {
            self.armed_pill = None;
            return;
        }
        if let Some((start, end, pill)) = self.pill_starting_at(self.cursor) {
            if self.armed_pill.as_deref() == Some(pill.as_str()) {
                self.armed_pill = None;
                self.record_undo_step(EditOrigin::Discrete, now);
                self.text.drain(start..end);
                self.pastes.remove(&pill);
                self.finish_undo_step(now);
                self.history_idx = None;
            } else {
                self.armed_pill = Some(pill);
            }
            return;
        }
        self.armed_pill = None;
        let next = self.text[self.cursor..]
            .chars()
            .next()
            .map(|c| self.cursor + c.len_utf8())
            .unwrap_or(self.cursor);
        self.record_undo_step(EditOrigin::TypingDelete, now);
        self.text.drain(self.cursor..next);
        self.finish_undo_step(now);
        self.history_idx = None;
    }

    pub fn step_cursor_left(&mut self) {
        self.settle_transient(false, false);
        if self.cursor == 0 {
            return;
        }
        if let Some((start, _, _)) = self.pill_ending_at(self.cursor) {
            self.cursor = start;
            return;
        }
        if let Some((start, _)) = self.pill_containing(self.cursor) {
            self.cursor = start;
            return;
        }
        self.cursor = self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
    }

    pub fn step_cursor_right(&mut self) {
        self.settle_transient(false, false);
        if self.cursor >= self.text.len() {
            return;
        }
        if let Some((_, end, _)) = self.pill_starting_at(self.cursor) {
            self.cursor = end;
            return;
        }
        if let Some((_, end)) = self.pill_containing(self.cursor) {
            self.cursor = end;
            return;
        }
        if let Some(ch) = self.text[self.cursor..].chars().next() {
            self.cursor += ch.len_utf8();
        }
    }

    fn prev_subword_boundary(&self, from: usize) -> usize {
        let mut pos = from;
        while pos > 0 {
            if let Some((start, _, _)) = self.pill_ending_at(pos) {
                return if pos == from { start } else { pos };
            }
            let Some((idx, ch)) = self.text[..pos].char_indices().next_back() else {
                break;
            };
            if !ch.is_whitespace() {
                break;
            }
            pos = idx;
        }
        if pos == 0 {
            return 0;
        }
        if let Some((start, _, _)) = self.pill_ending_at(pos) {
            return start;
        }
        let Some((first_idx, first_ch)) = self.text[..pos].char_indices().next_back() else {
            return 0;
        };
        let target_cls = char_class(first_ch);
        pos = first_idx;
        while pos > 0 {
            if self.pill_ending_at(pos).is_some() {
                break;
            }
            let Some((idx, ch)) = self.text[..pos].char_indices().next_back() else {
                break;
            };
            if char_class(ch) != target_cls {
                break;
            }
            pos = idx;
        }
        pos
    }

    fn next_subword_boundary(&self, from: usize) -> usize {
        let mut pos = from;
        let len = self.text.len();
        while pos < len {
            if let Some((_, end, _)) = self.pill_starting_at(pos) {
                return if pos == from { end } else { pos };
            }
            let Some(ch) = self.text[pos..].chars().next() else {
                break;
            };
            if !ch.is_whitespace() {
                break;
            }
            pos += ch.len_utf8();
        }
        if pos >= len {
            return len;
        }
        if let Some((_, end, _)) = self.pill_starting_at(pos) {
            return end;
        }
        let Some(first_ch) = self.text[pos..].chars().next() else {
            return len;
        };
        let target_cls = char_class(first_ch);
        pos += first_ch.len_utf8();
        while pos < len {
            if self.pill_starting_at(pos).is_some() {
                break;
            }
            let Some(ch) = self.text[pos..].chars().next() else {
                break;
            };
            if char_class(ch) != target_cls {
                break;
            }
            pos += ch.len_utf8();
        }
        pos
    }

    pub fn move_subword_left(&mut self) {
        self.settle_transient(false, false);
        self.cursor = self.prev_subword_boundary(self.cursor);
    }

    pub fn move_subword_right(&mut self) {
        self.settle_transient(false, false);
        self.cursor = self.next_subword_boundary(self.cursor);
    }

    pub fn delete_subword_back(&mut self) {
        self.settle_transient(false, false);
        if self.cursor == 0 {
            return;
        }
        if let Some((_, _, pill)) = self.pill_ending_at(self.cursor) {
            self.armed_pill = Some(pill);
            return;
        }
        let cut = self.prev_subword_boundary(self.cursor);
        if cut < self.cursor {
            let now = Instant::now();
            self.record_undo_step(EditOrigin::Discrete, now);
            self.text.drain(cut..self.cursor);
            self.cursor = cut;
            self.finish_undo_step(now);
            self.history_idx = None;
        }
    }

    pub fn delete_subword_forward(&mut self) {
        self.settle_transient(false, false);
        if self.cursor >= self.text.len() {
            return;
        }
        if let Some((_, _, pill)) = self.pill_starting_at(self.cursor) {
            self.armed_pill = Some(pill);
            return;
        }
        let end = self.next_subword_boundary(self.cursor);
        if end > self.cursor {
            let now = Instant::now();
            self.record_undo_step(EditOrigin::Discrete, now);
            self.text.drain(self.cursor..end);
            self.finish_undo_step(now);
            self.history_idx = None;
        }
    }

    /// Move vertically inside multiline text preserving sticky `goal_col` across short lines;
    /// returns `false` when already on the top/bottom line so caller can fall back to history.
    pub fn move_vertical_line(&mut self, dir: isize) -> bool {
        if !self.text.contains('\n') {
            return false;
        }
        self.armed_pill = None;
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let mut start = 0usize;
        for (idx, b) in self.text.bytes().enumerate() {
            if b == b'\n' {
                lines.push((start, idx));
                start = idx + 1;
            }
        }
        lines.push((start, self.text.len()));
        let cur_line = lines
            .iter()
            .position(|&(s, e)| self.cursor >= s && self.cursor <= e)
            .unwrap_or(0);
        let next_line = cur_line as isize + dir;
        if next_line < 0 || next_line >= lines.len() as isize {
            return false;
        }
        let (cur_s, _) = lines[cur_line];
        let cur_col = display_width(&self.text[cur_s..self.cursor]);
        let goal = *self.goal_col.get_or_insert(cur_col);
        let (dst_s, dst_e) = lines[next_line as usize];
        let dst_slice = &self.text[dst_s..dst_e];
        let mut acc_w = 0usize;
        let mut chosen = dst_s;
        for (rel_idx, ch) in dst_slice.char_indices() {
            let cw = display_width(&dst_slice[rel_idx..rel_idx + ch.len_utf8()]);
            if acc_w + cw > goal {
                break;
            }
            acc_w += cw;
            chosen = dst_s + rel_idx + ch.len_utf8();
        }
        if let Some((p_start, p_end)) = self.pill_containing(chosen) {
            chosen = if chosen - p_start <= p_end - chosen {
                p_start
            } else {
                p_end
            };
        }
        self.cursor = chosen;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_pill_steps_atomically_and_requires_two_stage_armed_delete() {
        let mut c = Composer::new(".");
        let big = "line1\nline2\nline3\nline4\nline5";
        let pill = c.handle_paste(big).expect("should fold into pill");
        assert_eq!(c.raw_text(), pill);

        // Left/Right jump across the entire pill in 1 step rather than corrupting its inner bytes
        c.move_left();
        assert_eq!(c.cursor, 0);
        c.move_right();
        assert_eq!(c.cursor, pill.len());

        // 1st Backspace arms the pill without deleting; typing any char cancels the armed state!
        c.backspace();
        assert_eq!(c.armed_pill(), Some(pill.as_str()));
        assert_eq!(c.raw_text(), pill);
        c.insert_char('!');
        assert_eq!(c.armed_pill(), None);
        c.backspace();
        assert_eq!(c.raw_text(), pill);

        // Two consecutive Backspaces arm then delete cleanly, and Undo restores both text & paste map!
        c.backspace();
        assert_eq!(c.armed_pill(), Some(pill.as_str()));
        c.backspace();
        assert_eq!(c.raw_text(), "");
        assert!(c.undo());
        assert_eq!(c.draft_expanded(), big);
    }

    #[test]
    fn coalescing_undo_sticky_goal_col_subwords_and_smart_pairs_work() {
        let mut c = Composer::new(".");
        let t0 = Instant::now();
        for (i, ch) in "hello".chars().enumerate() {
            c.insert_char_at(ch, t0 + Duration::from_millis(i as u64 * 80));
        }
        // Pause > 750ms starts a second undo group
        let t1 = t0 + Duration::from_millis(1200);
        for (i, ch) in " world".chars().enumerate() {
            c.insert_char_at(ch, t1 + Duration::from_millis(i as u64 * 60));
        }
        assert_eq!(c.raw_text(), "hello world");
        assert!(c.undo());
        assert_eq!(c.raw_text(), "hello");
        assert!(c.redo());
        assert_eq!(c.raw_text(), "hello world");

        // Subword navigation splits paths & CJK cleanly
        c.set("检查 src/tui/mod.rs");
        c.move_subword_left();
        assert_eq!(&c.raw_text()[c.cursor..], "rs");
        c.delete_subword_back(); // "."
        c.delete_subword_back(); // "mod"
        assert_eq!(c.raw_text(), "检查 src/tui/rs");

        // Sticky GoalCol across short middle line
        c.set("first_long_line\nx\nthird_long_line");
        c.cursor = 10; // column 10 on line 0
        assert!(c.move_vertical_line(1));
        assert_eq!(c.cursor, 17); // clamped to end of "x" on line 1
        assert!(c.move_vertical_line(1));
        assert_eq!(c.cursor, 28); // restored to column 10 on line 2!

        // Smart pairing & cross-width closer overtype
        c.set("");
        c.insert_char('（');
        assert_eq!(c.raw_text(), "（）");
        c.insert_char('测');
        c.insert_char(')'); // ASCII ')' overtypes fullwidth '）'!
        assert_eq!(c.raw_text(), "（测）");
        assert_eq!(c.cursor, c.raw_text().len());
    }
}
