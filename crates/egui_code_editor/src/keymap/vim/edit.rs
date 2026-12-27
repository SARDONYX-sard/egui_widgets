//! Text changes: operators (`d`, `c`, `y`, `>`, `<`, `gu`, `gU`, `g~`), paste, join,
//! `Ctrl+A` / `Ctrl+X`, and the Visual-mode versions of them.

use std::ops::Range;

use super::{Mode, VimState, buffer::Buffer, command::Operator, exec::Exec, keys::VimKey, registers::Register};

impl VimState {
    /// Applies `op` to `range`. For linewise ranges, `range` only marks the first/last line;
    /// whole lines are used.
    pub(super) fn operate(&mut self, op: Operator, range: Range<usize>, linewise: bool, exec: &mut Exec<'_, '_>) {
        let buf = exec.buf();
        let (start, end) = if linewise {
            (buf.line_start(range.start), buf.line_end(range.end))
        } else {
            (range.start, range.end.min(buf.len()))
        };
        if start == end && !linewise && op == Operator::Change {
            // Nothing to take out, but a place to type at: `cit` in `<a></a>`, `ci"` in `""`.
            self.cursor = start;
            self.mode = Mode::Insert;
            return;
        }
        if start > end || (start == end && !linewise) {
            return;
        }

        match op {
            Operator::Yank => {
                self.yank(buf.slice(start..end), linewise, true, exec);
                self.cursor = start;
            }
            Operator::Delete => {
                self.yank(buf.slice(start..end), linewise, false, exec);
                let delete = if linewise { with_line_break(buf, start, end) } else { start..end };
                exec.edit(delete.clone(), "");
                let at = delete.start.min(exec.buf().len());
                self.cursor = if linewise { exec.buf().first_non_blank(at) } else { exec.buf().clamp_normal(at) };
            }
            Operator::Change => {
                self.yank(buf.slice(start..end), linewise, false, exec);
                // `cc` keeps the (now empty) line to type into.
                exec.edit(start..end, "");
                self.cursor = start;
                self.mode = Mode::Insert;
            }
            Operator::Indent | Operator::Outdent => {
                let (first, last) = (buf.line_of(start), buf.line_of(end));
                self.shift_lines(first, last, op == Operator::Indent, exec);
                self.cursor = exec.buf().first_non_blank(exec.buf().nth_line_start(first));
            }
            Operator::Lower | Operator::Upper | Operator::ToggleCase => {
                let mut changed = String::with_capacity(end.saturating_sub(start));
                change_case(buf.slice(start..end), op, &mut changed);
                exec.edit(start..end, &changed);
                self.cursor = start;
            }
            Operator::Comment => {
                let (first, last) = (buf.line_of(start), buf.line_of(end.saturating_sub(1).max(start)));
                self.toggle_comment(first, last, exec);
            }
        }
        if op != Operator::Change && self.mode.is_visual() {
            self.mode = Mode::Normal;
        }
    }

    /// `gc` on lines `first..=last`, by the language's comment: see [`crate::editor::comment`]. The cursor
    /// goes to the first of them.
    fn toggle_comment(&mut self, first: usize, last: usize, exec: &mut Exec<'_, '_>) {
        let Some(comment) = self.options.comment else { return };
        let start = exec.buf().nth_line_start(first);
        let end = exec.buf().line_end(exec.buf().nth_line_start(last));
        let block = exec.buf().slice(start..end);
        let Some((toggled, _)) = crate::editor::comment::toggle(block, comment) else { return };
        exec.edit(start..end, &toggled);
        self.cursor = exec.buf().first_non_blank(exec.buf().nth_line_start(first));
    }

    fn yank(&mut self, text: &str, linewise: bool, is_yank: bool, exec: &Exec<'_, '_>) {
        let register = Register { text: text.to_owned(), linewise, block: false };
        self.registers.store(self.active_register, register, is_yank, &exec.ctx);
    }

    /// `>` (`right`) / `<` on lines `first..=last`, by one level of [`VimOptions::indent`]. `<` also
    /// takes what the other kind of indentation left.
    ///
    /// [`VimOptions::indent`]: super::VimOptions::indent
    pub(super) fn shift_lines(&self, first: usize, last: usize, right: bool, exec: &mut Exec<'_, '_>) {
        let (unit, width) = match self.options.indent {
            crate::Indent::Tab(width) => (std::borrow::Cow::Borrowed("\t"), width.max(1)),
            crate::Indent::Spaces(width) => (std::borrow::Cow::Owned(" ".repeat(width.max(1))), width.max(1)),
        };
        exec.rewrite_lines((first, last), |line, out| {
            if right {
                if !line.is_empty() {
                    out.push_str(&unit);
                }
                out.push_str(line);
            } else if let Some(rest) = line.strip_prefix('\t') {
                out.push_str(rest);
            } else {
                let spaces = line.bytes().take(width).take_while(|byte| *byte == b' ').count();
                out.push_str(&line[spaces..]);
            }
        });
    }

    /// `p` / `P`. Linewise text goes on its own line; charwise text after/before the cursor.
    pub(super) fn paste(&mut self, after: bool, count: usize, exec: &mut Exec<'_, '_>) {
        let register = self.registers.get(self.active_register).clone();
        self.paste_register(&register, after, count, exec);
    }

    fn paste_register(&mut self, register: &Register, after: bool, count: usize, exec: &mut Exec<'_, '_>) {
        if register.text.is_empty() && !register.linewise {
            return;
        }
        if register.block {
            for _ in 0..count {
                self.paste_block(&register.text, after, exec);
            }
            return;
        }
        let cur = self.cursor;

        if register.linewise {
            let lines = vec![register.text.as_str(); count].join("\n");
            if after {
                let at = exec.buf().line_end(cur);
                exec.edit(at..at, &format!("\n{lines}"));
                self.cursor = exec.buf().first_non_blank(at.saturating_add(1));
            } else {
                let at = exec.buf().line_start(cur);
                exec.edit(at..at, &format!("{lines}\n"));
                self.cursor = exec.buf().first_non_blank(at);
            }
        } else {
            let text = register.text.repeat(count);
            let line_empty = exec.buf().line_start(cur) == exec.buf().line_end(cur);
            let at = if after && !line_empty { cur.saturating_add(1) } else { cur };
            exec.edit(at..at, &text);
            self.cursor = at.saturating_add(text.chars().count().saturating_sub(1));
        }
    }

    /// `J` (`spaces`) / `gJ`: joins `count` lines (at least 2). The cursor goes to where the last of them
    /// was joined.
    pub(super) fn join_lines(&mut self, count: usize, spaces: bool, exec: &mut Exec<'_, '_>) {
        let buf = exec.buf();
        let first = buf.line_of(self.cursor);
        let last = first.saturating_add(count.max(2)).saturating_sub(1).min(buf.line_count().saturating_sub(1));
        if first == last {
            return;
        }

        let mut joined = buf.line(first).to_owned();
        let mut joined_at = 0;
        for line in first.saturating_add(1)..=last {
            joined_at = joined.len();
            // `J` drops the line's indentation, and puts one space (unless a side is empty).
            let line = buf.line(line);
            let line = if spaces { line.trim_start_matches([' ', '\t']) } else { line };
            if spaces && !joined.is_empty() && !line.is_empty() {
                joined.push(' ');
            }
            joined.push_str(line);
        }

        let start = buf.line_chars(first).start;
        let range = start..buf.line_chars(last).end;
        self.cursor = start.saturating_add(joined[..joined_at].chars().count());
        exec.edit(range, &joined);
    }

    /// `Ctrl+A` (`up`) / `Ctrl+X`: adds `count` to the number at or after the cursor on the line.
    ///
    /// e.g., `0.100000 x` with the cursor on `0` -> `1.100000 x`; `-1` -> `0`
    pub(super) fn increment(&mut self, count: usize, up: bool, exec: &mut Exec<'_, '_>) {
        let buf = exec.buf();
        // The number under the cursor, else the next one on the line.
        let digit = {
            let line_end = buf.line_end(self.cursor);
            let mut rest = buf.after(self.cursor).take_while(|(at, _)| *at < line_end);
            rest.find(|(_, c)| c.is_ascii_digit())
        };
        let Some((digit, _)) = digit else { return };
        let end = digit.saturating_add(buf.from(digit).chars().take_while(char::is_ascii_digit).count());
        let mut start = digit.saturating_sub(buf.before(digit).chars().rev().take_while(char::is_ascii_digit).count());
        if buf.before(start).ends_with('-') {
            start = start.saturating_sub(1);
        }

        let Ok(value) = buf.slice(start..end).parse::<i64>() else { return };
        let delta = i64::try_from(count).unwrap_or(i64::MAX);
        let value = if up { value.saturating_add(delta) } else { value.saturating_sub(delta) };
        let text = value.to_string();
        exec.edit(start..end, &text);
        self.cursor = start.saturating_add(text.chars().count()).saturating_sub(1);
    }

    // ── Visual mode ──────────────────────────────────────────────────────────

    /// The selection as a range (charwise: up to and including the cursor char) and whether
    /// it is linewise.
    fn visual_range(&self, buf: Buffer<'_>) -> (Range<usize>, bool) {
        let (lo, hi) = (self.anchor.min(self.cursor), self.anchor.max(self.cursor));
        if self.mode == Mode::VisualLine { (lo..hi, true) } else { (lo..hi.saturating_add(1).min(buf.len()), false) }
    }

    /// Visual-mode keys that act on the selection right away. Returns `false` if `key` is not
    /// one of them (it is then parsed as a normal command, e.g. a motion).
    ///
    /// `d x y c s S > < ~ u U J p P o O I A` and `gu gU g~` (after a pending `g`)
    pub(super) fn visual_operator(&mut self, key: VimKey, exec: &mut Exec<'_, '_>) -> bool {
        if self.mode == Mode::VisualBlock {
            return self.block_operator(key, exec);
        }
        let VimKey::Char(c) = key else { return false };
        let after_g = self.pending == [VimKey::Char('g')];
        if !self.pending.is_empty() && !after_g {
            return false;
        }
        let op = match (after_g, c) {
            (false, 'd' | 'x') => Operator::Delete,
            (false, 'y') => Operator::Yank,
            (false, 'c' | 's') => Operator::Change,
            (false, '>') => Operator::Indent,
            (false, '<') => Operator::Outdent,
            (_, '~') => Operator::ToggleCase,
            (_, 'u') => Operator::Lower,
            (_, 'U') => Operator::Upper,
            (true, 'c') => Operator::Comment,
            (false, 'S' | 'J' | 'p' | 'P' | 'o' | 'O' | 'I' | 'A') => {
                return self.visual_special(c, exec);
            }
            _ => return false,
        };
        self.pending.clear();

        let (range, linewise) = self.visual_range(exec.buf());
        let linewise = linewise || matches!(op, Operator::Indent | Operator::Outdent);
        self.cursor = range.start;
        self.operate(op, range, linewise, exec);
        self.mode = if self.mode == Mode::Insert { Mode::Insert } else { Mode::Normal };
        true
    }

    /// Visual keys that are not operators.
    fn visual_special(&mut self, c: char, exec: &mut Exec<'_, '_>) -> bool {
        let (range, linewise) = self.visual_range(exec.buf());
        let (lo, hi) = (range.start, range.end.saturating_sub(1).max(range.start));
        match c {
            // `S`: change whole lines.
            'S' => {
                self.cursor = lo;
                self.operate(Operator::Change, lo..hi, true, exec);
            }
            'J' => {
                let lines = exec.buf().line_of(hi).saturating_sub(exec.buf().line_of(lo)).saturating_add(1);
                self.cursor = lo;
                self.mode = Mode::Normal;
                self.join_lines(lines, true, exec);
            }
            // Replace the selection with the register (the old text goes to the register).
            'p' | 'P' => {
                let register = self.registers.get(self.active_register).clone();
                self.cursor = lo;
                self.operate(Operator::Delete, range, linewise, exec);
                // Deleted up to the line end: the cursor stepped back onto the char before.
                let at_line_end = !register.linewise && lo >= exec.buf().line_end(lo) && lo > exec.buf().line_start(lo);
                self.paste_register(&register, at_line_end, 1, exec);
            }
            // The other end of the selection.
            'o' | 'O' => std::mem::swap(&mut self.anchor, &mut self.cursor),
            'I' => {
                self.cursor = if linewise { exec.buf().line_start(lo) } else { lo };
                self.mode = Mode::Insert;
            }
            'A' => {
                self.cursor = if linewise { exec.buf().line_end(hi) } else { range.end };
                self.mode = Mode::Insert;
            }
            _ => return false,
        }
        true
    }
}

/// Lines `start..end` plus one line break, so deleting them removes the lines entirely.
/// On the last line the break *before* it is taken instead.
const fn with_line_break(buf: Buffer<'_>, start: usize, end: usize) -> Range<usize> {
    if end < buf.len() { start..end.saturating_add(1) } else { start.saturating_sub(1)..end }
}

/// Puts `text` with `gu` (lower), `gU` (upper) or `g~` (toggle) at the end of `out`.
pub(super) fn change_case(text: &str, op: Operator, out: &mut String) {
    for c in text.chars() {
        let lower = match op {
            Operator::Lower => true,
            Operator::Upper => false,
            _ => c.is_uppercase(),
        };
        if lower {
            out.extend(c.to_lowercase());
        } else {
            out.extend(c.to_uppercase());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn increments_numbers() {
        let mut vim = VimState::default();
        let mut e = Exec::of("time 9 x");
        vim.increment(1, true, &mut e);
        assert_eq!(e.text(), "time 10 x");
        assert_eq!(vim.cursor, 6);

        let mut vim = VimState::default();
        let mut e = Exec::of("-1");
        vim.increment(3, true, &mut e);
        assert_eq!(e.text(), "2");
    }
}
