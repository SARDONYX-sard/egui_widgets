//! Visual block mode (`Ctrl+V`): a rectangle of columns over several lines.
//!
//! ```text
//! d x  delete the block      y  yank it (pasted as a block by p / P)
//! c s  change: type, Esc applies the text to every line
//! I A  insert before / append after the block on every line
//! r<c> replace every char      ~ u U  change case     > <  shift the lines
//! o    other corner            O  other side on the same line
//! ```
//! Columns are display columns (a tab reaches the next multiple of [`TAB_WIDTH`]), like Vim's
//! `virtcol`: lines with tabs and lines with spaces line up. egui has a single text selection, so
//! the editor draws the block itself from [`VimState::block_ranges`].

use std::ops::Range;

use super::{Mode, VimState, buffer::Buffer, command::Operator, exec::Exec, keys::VimKey, registers::Register};

/// Width of a tab in display columns (egui's monospace tab).
pub(crate) const TAB_WIDTH: usize = 4;

/// The display column after `c` at display column `at`.
const fn next_column(at: usize, c: char) -> usize {
    if c == '\t' { (at / TAB_WIDTH).saturating_add(1).saturating_mul(TAB_WIDTH) } else { at.saturating_add(1) }
}

/// How many display columns `text` takes from the start of its line (a tab advances to the next
/// multiple of [`TAB_WIDTH`]).
fn width(text: &str) -> usize {
    text.chars().fold(0, next_column)
}

/// The byte of the char of `line` covering display column `target` (`line.len()` past the end).
fn byte_at(line: &str, target: usize) -> usize {
    let mut column = 0;
    let covers = |&(_, c): &(usize, char)| {
        column = next_column(column, c);
        target < column
    };
    line.char_indices().find(covers).map_or(line.len(), |(byte, _)| byte)
}

/// The bytes of `line` covering the display columns `left..=right`: empty past its end.
fn bytes_between(line: &str, left: usize, right: usize) -> Range<usize> {
    let last = byte_at(line, right);
    byte_at(line, left)..last.saturating_add(line[last..].chars().next().map_or(0, char::len_utf8))
}

/// Puts `with` into `line` at display column `column`, a line shorter than that filled up with spaces.
fn insert_at(line: &str, column: usize, with: &str, out: &mut String) {
    let (before, after) = line.split_at(byte_at(line, column));
    out.push_str(before);
    out.extend(std::iter::repeat_n(' ', column.saturating_sub(width(before))));
    out.push_str(with);
    out.push_str(after);
}

/// Text typed in Insert mode after `I` / `A` / `c` on a block, to be copied to the other lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BlockInsert {
    /// The other lines (the first one gets the typed text directly).
    lines: (usize, usize),
    /// Display column.
    column: usize,
    /// `A`: short lines are padded with spaces up to `column` (`I` skips them).
    append: bool,
}

impl VimState {
    /// The block: (first line, last line, first display column, last display column), inclusive.
    fn block(&self, buf: Buffer<'_>) -> (usize, usize, usize, usize) {
        let pos = |i: usize| (buf.line_of(i), width(buf.slice(buf.line_start(i)..i)));
        let ((l1, c1), (l2, c2)) = (pos(self.anchor), pos(self.cursor));
        (l1.min(l2), l1.max(l2), c1.min(c2), c1.max(c2))
    }

    /// Char ranges of the block, one per line of `lines` it is on (empty for lines shorter than it).
    fn block_ranges_in(&self, buf: Buffer<'_>, lines: Range<usize>) -> Vec<Range<usize>> {
        let (first, last, left, right) = self.block(buf);
        let chars = |line: usize| {
            let (start, line) = (buf.line_chars(line).start, buf.line(line));
            let Range { start: from, end: to } = bytes_between(line, left, right);
            let from_char = start.saturating_add(line[..from].chars().count());
            from_char..from_char.saturating_add(line[from..to].chars().count())
        };
        (first.max(lines.start)..last.saturating_add(1).min(lines.end)).map(chars).collect()
    }

    /// The block to draw on `lines`, if Visual block mode is on.
    pub(crate) fn block_ranges(&self, buf: Buffer<'_>, lines: Range<usize>) -> Option<Vec<Range<usize>>> {
        (self.mode == Mode::VisualBlock).then(|| self.block_ranges_in(buf, lines))
    }

    /// Block-mode keys. Returns `false` if `key` is not one of them (e.g., a motion).
    pub(super) fn block_operator(&mut self, key: VimKey, exec: &mut Exec<'_, '_>) -> bool {
        let VimKey::Char(c) = key else { return false };
        // `r<c>`: the char comes as the next key.
        if self.pending == [VimKey::Char('r')] {
            self.pending.clear();
            self.block_rewrite(exec, |block, out| out.extend(block.chars().map(|_| c)));
            return true;
        }
        if !self.pending.is_empty() {
            return false;
        }

        let (first, last, left, right) = self.block(exec.buf());
        match c {
            'r' => {
                self.pending.push(key);
                return true;
            }
            'd' | 'x' => self.block_delete(exec),
            'y' => {
                self.block_yank(true, exec);
                self.leave_block(left, first, exec);
            }
            'c' | 's' => {
                self.block_delete(exec);
                self.start_block_insert((first, last), left, false, exec);
            }
            'I' => self.start_block_insert((first, last), left, false, exec),
            'A' => self.start_block_insert((first, last), right.saturating_add(1), true, exec),
            '~' | 'u' | 'U' => {
                let op = match c {
                    'u' => Operator::Lower,
                    'U' => Operator::Upper,
                    _ => Operator::ToggleCase,
                };
                self.block_rewrite(exec, |block, out| super::edit::change_case(block, op, out));
            }
            '>' | '<' => {
                self.shift_lines(first, last, c == '>', exec);
                self.mode = Mode::Normal;
                self.cursor = exec.buf().first_non_blank(exec.buf().nth_line_start(first));
            }
            'o' => std::mem::swap(&mut self.anchor, &mut self.cursor),
            'O' => self.swap_block_sides(exec.buf()),
            _ => return false,
        }
        true
    }

    fn leave_block(&mut self, column: usize, line: usize, exec: &Exec<'_, '_>) {
        self.mode = Mode::Normal;
        self.cursor = exec.buf().clamp_normal(char_at_column(exec.buf(), line, column));
    }

    /// The block as text, its lines joined by `\n`, into the register.
    fn block_yank(&mut self, is_yank: bool, exec: &Exec<'_, '_>) {
        let buf = exec.buf();
        let (first, last, left, right) = self.block(buf);
        let part = |line: usize| &buf.line(line)[bytes_between(buf.line(line), left, right)];
        let text = (first..=last).map(part).collect::<Vec<_>>().join("\n");
        let register = Register { text, linewise: false, block: true };
        self.registers.store(self.active_register, register, is_yank, &exec.ctx);
    }

    /// Writes the block anew on every line, `rewrite` as in [`Exec::rewrite_lines`], then leaves it.
    fn block_rewrite(&mut self, exec: &mut Exec<'_, '_>, rewrite: impl Fn(&str, &mut String)) {
        let (first, last, left, right) = self.block(exec.buf());
        exec.rewrite_lines((first, last), |line, out| {
            let bytes = bytes_between(line, left, right);
            out.push_str(&line[..bytes.start]);
            rewrite(&line[bytes.clone()], out);
            out.push_str(&line[bytes.end..]);
        });
        self.leave_block(left, first, exec);
    }

    /// `d`: removes the block from every line; it goes to the register.
    fn block_delete(&mut self, exec: &mut Exec<'_, '_>) {
        self.block_yank(false, exec);
        self.block_rewrite(exec, |_, _| {});
    }

    /// `O`: the cursor goes to the other side of the block, on its own line.
    fn swap_block_sides(&mut self, buf: Buffer<'_>) {
        let column = |i: usize| i.saturating_sub(buf.line_start(i));
        let (anchor_col, cursor_col) = (column(self.anchor), column(self.cursor));
        let line_start = |i: usize| buf.line_start(i);
        let clamp = |start: usize, col: usize| start.saturating_add(col.min(buf.line_end(start).saturating_sub(start)));
        let (anchor_start, cursor_start) = (line_start(self.anchor), line_start(self.cursor));
        self.anchor = clamp(anchor_start, cursor_col);
        self.cursor = clamp(cursor_start, anchor_col);
    }

    /// `I` / `A` / `c`: Insert mode on the first line; the typed text is copied to the other
    /// lines when Insert mode is left ([`Self::finish_block_insert`]).
    fn start_block_insert(
        &mut self,
        (first, last): (usize, usize),
        column: usize,
        append: bool,
        exec: &mut Exec<'_, '_>,
    ) {
        let buf = exec.buf();
        let missing = column.saturating_sub(width(buf.line(first)));
        if append && missing > 0 {
            let end = buf.line_chars(first).end;
            exec.edit(end..end, &" ".repeat(missing));
        }
        self.cursor = char_at_column(exec.buf(), first, column);
        self.mode = Mode::Insert;
        self.block_insert =
            (last > first).then_some(BlockInsert { lines: (first.saturating_add(1), last), column, append });
    }

    /// Copies `typed` (the text typed on the first line) to the other lines of the block.
    pub(super) fn finish_block_insert(&mut self, typed: Option<&str>, exec: &mut Exec<'_, '_>) {
        let Some(BlockInsert { lines: (first, last), column, append }) = self.block_insert.take() else {
            return;
        };
        // Only plain one-line insertions are repeated, like Vim.
        let Some(text) = typed.filter(|t| !t.is_empty() && !t.contains('\n')) else { return };

        let last = last.min(exec.buf().line_count().saturating_sub(1));
        exec.rewrite_lines((first.min(last), last), |line, out| {
            // `I` skips lines that end before the block.
            if append || width(line) >= column {
                insert_at(line, column, text, out);
            } else {
                out.push_str(line);
            }
        });
    }

    /// `p` / `P` of a block register: each of its lines goes to the next line, at the cursor
    /// column (lines are added / padded as needed).
    pub(super) fn paste_block(&mut self, text: &str, after: bool, exec: &mut Exec<'_, '_>) {
        let buf = exec.buf();
        let first = buf.line_of(self.cursor);
        let line = buf.line_chars(first);
        let at = self.cursor.saturating_add(usize::from(after && !line.is_empty()));
        let column = width(buf.slice(line.start..at));

        let mut pasted = String::new();
        for (n, part) in text.split('\n').enumerate() {
            if n > 0 {
                pasted.push('\n');
            }
            insert_at(buf.line(first.saturating_add(n)), column, part, &mut pasted);
        }
        let last = first.saturating_add(text.matches('\n').count());
        exec.edit(line.start..buf.line_chars(last).end, &pasted);
        self.cursor = at;
    }
}

/// The char of line `line` covering display column `column`, or its end.
fn char_at_column(buf: Buffer<'_>, line: usize, column: usize) -> usize {
    let text = buf.line(line);
    buf.line_chars(line).start.saturating_add(text[..byte_at(text, column)].chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(anchor: usize, cursor: usize) -> VimState {
        VimState { mode: Mode::VisualBlock, anchor, cursor, ..VimState::default() }
    }

    #[test]
    fn tabs_line_up_with_spaces() {
        // `\tab` and `    cd`: column 4 is `a` on the first line and `c` on the second.
        let e = Exec::of("\tab\n    cd");
        let vim = block(1, 8); // `a` (char 1) .. `c` (char 8: line 2 starts at 4, then 4 spaces)
        assert_eq!(vim.block_ranges_in(e.buf(), 0..9), vec![1..2, 8..9]);
    }

    #[test]
    fn delete_yank_and_paste_block() {
        let mut e = Exec::of("abcd\nefgh\nij");
        let mut vim = block(1, 7); // `b`..`g` (columns 1..=2, lines 0..=1)
        assert_eq!(vim.block_ranges_in(e.buf(), 0..9), vec![1..3, 6..8]);
        vim.block_operator(VimKey::Char('d'), &mut e);
        assert_eq!(e.text(), "ad\neh\nij");
        assert_eq!(vim.mode, Mode::Normal);

        vim.cursor = 0;
        vim.paste_block("bc\nfg", true, &mut e);
        assert_eq!(e.text(), "abcd\nefgh\nij");
    }

    #[test]
    fn insert_on_every_line() {
        let mut e = Exec::of("ab\ncd\n\nef");
        let mut vim = block(0, 9); // column 0, lines 0..=3
        vim.block_operator(VimKey::Char('I'), &mut e);
        assert_eq!(vim.mode, Mode::Insert);
        e.edit(0..0, "- "); // typed on the first line
        vim.finish_block_insert(Some("- "), &mut e);
        assert_eq!(e.text(), "- ab\n- cd\n- \n- ef");
    }
}
