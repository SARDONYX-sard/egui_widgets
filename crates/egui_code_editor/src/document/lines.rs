//! Where each line of a text starts, so that a place in a text of hundreds of thousands of lines is
//! found without going through the text.
//!
//! ```text
//! text                 line   byte  char  columns
//! <a>⏎                 0      0     0     3
//! ⇥日本⏎                1      4     4     8        (a tab: up to 4 wide, `日`: 2)
//! </a>                 2      12    8     4
//! ```
//!
//! An edit reads only the lines it is in ([`LineIndex::edited`]); the lines below it are moved by
//! adding to their starts, which takes some 50 µs for 160,000 of them.

use std::ops::Range;

/// The widest a tab gets, in columns.
const TAB_COLUMNS: usize = 4;

/// Where a line starts, and how wide it is. `u32`: a text of up to 4 GB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    byte: u32,
    char: u32,
    /// How many columns it takes at most: for the width of the view, which must not cut a line.
    columns: u32,
    /// It ends with `\r\n`.
    crlf: bool,
}

/// See the module docs. Lines are split at `\n`: a text always has one line at least, and one that
/// ends with `\n` has an empty last line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineIndex {
    lines: Vec<Line>,
    bytes: usize,
    chars: usize,
    /// Some line ends with `\r\n`.
    crlf: bool,
    /// The widest line's columns.
    columns: u32,
}

impl Default for LineIndex {
    fn default() -> Self {
        let first = Line { byte: 0, char: 0, columns: 0, crlf: false };
        Self { lines: vec![first], bytes: 0, chars: 0, crlf: false, columns: 0 }
    }
}

impl LineIndex {
    /// Reads all of `text`.
    pub(crate) fn new(text: &str) -> Self {
        let mut index = Self::default();
        index.edited(text, 0, 0, text.len());
        index
    }

    /// How many lines there are.
    #[inline]
    pub(crate) const fn count(&self) -> usize {
        self.lines.len()
    }

    /// How many bytes the text has.
    #[inline]
    pub(crate) const fn bytes(&self) -> usize {
        self.bytes
    }

    /// How many chars the text has.
    #[inline]
    pub(crate) const fn chars(&self) -> usize {
        self.chars
    }

    /// Does any line end with `\r\n`?
    #[inline]
    pub(crate) const fn has_crlf(&self) -> bool {
        self.crlf
    }

    /// The most columns a line takes.
    #[inline]
    pub(crate) const fn columns(&self) -> usize {
        self.columns as usize
    }

    /// The bytes of line `line`, its `\n` left out. Past the last line: empty, at the end.
    #[inline]
    pub(crate) fn byte_range(&self, line: usize) -> Range<usize> {
        let Some(start) = self.lines.get(line) else { return self.bytes..self.bytes };
        start.byte as usize
            ..self.lines.get(line.saturating_add(1)).map_or(self.bytes, |next| (next.byte as usize).saturating_sub(1))
    }

    /// The chars of line `line`, its `\n` left out. Past the last line: empty, at the end.
    #[inline]
    pub(crate) fn char_range(&self, line: usize) -> Range<usize> {
        let Some(start) = self.lines.get(line) else { return self.chars..self.chars };
        start.char as usize
            ..self.lines.get(line.saturating_add(1)).map_or(self.chars, |next| (next.char as usize).saturating_sub(1))
    }

    /// The line the char `at` is on (its `\n` is of the line it ends), or the last one.
    #[inline]
    pub(crate) fn line_of_char(&self, at: usize) -> usize {
        self.lines.partition_point(|line| line.char as usize <= at).saturating_sub(1)
    }

    /// The line the byte `at` is on, or the last one.
    #[inline]
    pub(crate) fn line_of_byte(&self, at: usize) -> usize {
        self.lines.partition_point(|line| line.byte as usize <= at).saturating_sub(1)
    }

    /// Follows an edit: `removed` bytes at byte `at` became `inserted` bytes, which gave `text`. Reads
    /// only the lines the edit is in.
    pub(crate) fn edited(&mut self, text: &str, at: usize, removed: usize, inserted: usize) {
        let first = self.line_of_byte(at);
        let last = self.line_of_byte(at.saturating_add(removed));
        let start = self.lines[first];
        let old_end = self
            .lines
            .get(last.saturating_add(1))
            .map_or((self.bytes, self.chars), |l| (l.byte as usize, l.char as usize));

        let end = old_end.0.saturating_sub(removed).saturating_add(inserted);
        let is_last = last.saturating_add(1) == self.lines.len();
        let (new_lines, end_char) = read_lines(&text[start.byte as usize..end], start, is_last);
        let below = first.saturating_add(new_lines.len());
        // Gone through again only if what is taken out may have been the widest, or the only `\r\n`.
        let widest = |lines: &[Line]| {
            let each = lines.iter().map(|line| (line.columns, line.crlf));
            each.fold((0, false), |(columns, crlf), line| (columns.max(line.0), crlf | line.1))
        };
        let ((old_columns, old_crlf), (columns, crlf)) = (widest(&self.lines[first..=last]), widest(&new_lines));
        let is_known = (old_columns < self.columns || old_columns <= columns) && (!old_crlf || crlf);
        self.lines.splice(first..=last, new_lines);

        self.bytes = text.len();
        self.chars = self.chars.saturating_sub(old_end.1).saturating_add(end_char);
        let shift_byte = narrow(end).wrapping_sub(narrow(old_end.0));
        let shift_char = narrow(end_char).wrapping_sub(narrow(old_end.1));
        for line in &mut self.lines[below..] {
            line.byte = line.byte.wrapping_add(shift_byte);
            line.char = line.char.wrapping_add(shift_char);
        }
        (self.columns, self.crlf) =
            if is_known { (self.columns.max(columns), self.crlf | crlf) } else { widest(&self.lines) };
    }
}

/// The lines of `text`, the first of which starts where `start` does, and the char after them all.
/// `is_last`: the text ends here, so what follows the last `\n` is a line too, if only an empty one.
fn read_lines(text: &str, start: Line, is_last: bool) -> (Vec<Line>, usize) {
    let mut lines = Vec::new();
    let (mut byte, mut char) = (start.byte as usize, start.char as usize);
    for line in text.split_inclusive('\n') {
        let (chars, columns) = measure(line);
        lines.push(Line {
            byte: narrow(byte),
            char: narrow(char),
            columns: narrow(columns),
            crlf: line.ends_with("\r\n"),
        });
        byte = byte.saturating_add(line.len());
        char = char.saturating_add(chars);
    }
    if is_last && (text.is_empty() || text.ends_with('\n')) {
        lines.push(Line { byte: narrow(byte), char: narrow(char), columns: 0, crlf: false });
    }
    (lines, char)
}

/// The chars of `line`, and the columns it takes at most: a tab [`TAB_COLUMNS`], a char that is not
/// ASCII 2 (e.g. `日`).
fn measure(line: &str) -> (usize, usize) {
    let tabs = line.bytes().filter(|byte| *byte == b'\t').count();
    let chars = if line.is_ascii() { line.len() } else { line.chars().count() };
    // (Each char that is not ASCII has a byte that starts it, all at or above 0xc0.)
    let wide = if chars == line.len() { 0 } else { line.bytes().filter(|byte| *byte >= 0xc0).count() };
    (chars, chars.saturating_add(wide).saturating_add(tabs.saturating_mul(TAB_COLUMNS - 1)))
}

/// Texts are far below 4 GB; a larger one is cut off rather than wrapped around.
fn narrow(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<a>\n\t日本\n</a>";

    #[test]
    fn places_of_lines() {
        let index = LineIndex::new(TEXT);
        assert_eq!((index.count(), index.bytes(), index.chars()), (3, TEXT.len(), 12));
        assert_eq!((index.byte_range(1), index.char_range(1)), (4..11, 4..7));
        assert_eq!((index.byte_range(2), index.char_range(2)), (12..16, 8..12));
        assert_eq!(index.char_range(9), 12..12, "past the end");

        assert_eq!(index.line_of_char(7), 1, "its `\\n`");
        assert_eq!((index.line_of_char(8), index.line_of_char(99)), (2, 2));
        assert_eq!(index.columns(), 9, "a tab and two wide ones, with the `\\n`");
    }

    #[test]
    fn a_text_has_a_line_at_least() {
        assert_eq!(LineIndex::new("").count(), 1);
        assert_eq!(LineIndex::new("a\n").count(), 2, "an empty last line");
        assert_eq!(LineIndex::new("a\n").char_range(1), 2..2);
        assert!(LineIndex::new("a\r\nb").has_crlf() && !LineIndex::new("a\nb").has_crlf());
    }

    /// Whatever is edited: the same as reading the whole text again.
    #[test]
    fn an_edit_gives_what_a_new_index_does() {
        let texts = ["", "\n", "ab", TEXT, "a\r\nb\n\n日\nc\n"];
        let parts = ["", "x", "\n", "日\n\ty", "\r\n"];
        for text in texts {
            let bounds: Vec<usize> = (0..=text.len()).filter(|&at| text.is_char_boundary(at)).collect();
            for (n, &from) in bounds.iter().enumerate() {
                for &to in &bounds[n..] {
                    for part in parts {
                        let mut index = LineIndex::new(text);
                        let mut edited = text.to_owned();
                        edited.replace_range(from..to, part);
                        index.edited(&edited, from, to - from, part.len());
                        assert_eq!(index, LineIndex::new(&edited), "{text:?} {from}..{to} -> {part:?}");
                    }
                }
            }
        }
    }
}
