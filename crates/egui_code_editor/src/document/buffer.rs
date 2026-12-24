//! A text with the index of its lines: what every part of the editor reads it through.
//!
//! The places are the three of [`crate::text_pos`], each found from the other without going through
//! the text (only the line it is on):
//!
//! | from \ to  | char index          | line and column    | byte                |
//! | ---------- | ------------------- | ------------------ | ------------------- |
//! | char index |                     | [`Buffer::pos`]    | [`Buffer::byte_of`] |
//! | line       | [`Buffer::char_of`] |                    | [`Buffer::line`]    |
//! | byte       | [`Buffer::char_of_byte`] |               |                     |

use std::{ops::Range, sync::Arc};

use super::Document;
use crate::{search::Matcher, text_pos::LinePos};

/// See the module docs. Places past the end are the end.
#[derive(Clone, Copy)]
pub(crate) struct Buffer<'t> {
    pub(crate) text: &'t str,
    pub(super) document: &'t Document,
}

impl std::fmt::Debug for Buffer<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Buffer").field("lines", &self.document.lines.count()).finish_non_exhaustive()
    }
}

impl<'t> Buffer<'t> {
    /// How many chars the text has.
    #[inline]
    pub(crate) const fn len(self) -> usize {
        self.document.lines.chars()
    }

    /// How many lines the text has: one at least.
    #[inline]
    pub(crate) const fn line_count(self) -> usize {
        self.document.lines.count()
    }

    /// Goes up with every change of the text.
    #[inline]
    pub(crate) const fn revision(self) -> u64 {
        self.document.revision
    }

    /// The most columns a line takes, a tab 4 of them.
    #[inline]
    pub(crate) const fn columns(self) -> usize {
        self.document.lines.columns()
    }

    /// Line `line` (0-based) without its `\n`; empty past the last one.
    #[inline]
    pub(crate) fn line(self, line: usize) -> &'t str {
        self.text.get(self.document.lines.byte_range(line)).unwrap_or_default()
    }

    /// The chars of line `line`, its `\n` left out.
    #[inline]
    pub(crate) fn line_chars(self, line: usize) -> Range<usize> {
        self.document.lines.char_range(line)
    }

    /// 0-based line number of the char `at`.
    #[inline]
    pub(crate) fn line_of(self, at: usize) -> usize {
        self.document.lines.line_of_char(at)
    }

    /// Char index -> line and column.
    #[inline]
    pub(crate) fn pos(self, at: usize) -> LinePos {
        let at = at.min(self.len());
        let line = self.line_of(at);
        LinePos { line, column: at.saturating_sub(self.line_chars(line).start) }
    }

    /// Line and column -> char index. A column past the line's end is its end.
    #[inline]
    pub(crate) fn char_of(self, pos: LinePos) -> usize {
        let chars = self.line_chars(pos.line);
        chars.start.saturating_add(pos.column).min(chars.end)
    }

    /// Char index -> byte.
    pub(crate) fn byte_of(self, at: usize) -> usize {
        if at >= self.len() {
            return self.text.len();
        }
        let line = self.line_of(at);
        let (bytes, chars) = (self.document.lines.byte_range(line), self.line_chars(line));
        let column = at.saturating_sub(chars.start);
        if bytes.len() == chars.len() {
            return bytes.start.saturating_add(column); // ASCII
        }
        let columns = self.line(line).char_indices().map(|(byte, _)| byte);
        bytes.start.saturating_add(columns.chain([bytes.len()]).nth(column).unwrap_or_else(|| bytes.len()))
    }

    /// Byte (of a char's start) -> char index.
    pub(crate) fn char_of_byte(self, at: usize) -> usize {
        let line = self.document.lines.line_of_byte(at);
        let (bytes, chars) = (self.document.lines.byte_range(line), self.line_chars(line));
        let column = at.min(self.text.len()).saturating_sub(bytes.start);
        if bytes.len() == chars.len() {
            return chars.start.saturating_add(column); // ASCII
        }
        chars.start.saturating_add(self.text.get(bytes.start..at).map_or(column, |before| before.chars().count()))
    }

    /// The chars of `range` as text.
    #[inline]
    pub(crate) fn slice(self, range: Range<usize>) -> &'t str {
        self.text.get(self.byte_of(range.start)..self.byte_of(range.end)).unwrap_or_default()
    }

    /// The char ranges of `matcher`, searched for again only once the text or the pattern has changed.
    #[inline]
    pub(crate) fn matches(self, matcher: &Matcher) -> Arc<[Range<usize>]> {
        self.document.matches(self.text, matcher)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_convert_both_ways() {
        let text = "ab\n日本\n\nc";
        let document = Document::of(text);
        let buffer = document.buffer(text);
        for (at, (byte, _)) in text.char_indices().chain([(text.len(), ' ')]).enumerate() {
            assert_eq!((buffer.byte_of(at), buffer.char_of_byte(byte)), (byte, at));
            assert_eq!(buffer.pos(at).to_char_index(text), at);
            assert_eq!(buffer.char_of(buffer.pos(at)), at);
        }
        assert_eq!(buffer.slice(3..5), "日本");
        assert_eq!(buffer.char_of(LinePos { line: 1, column: 9 }), 5, "its end");
        assert_eq!((buffer.byte_of(99), buffer.line(9)), (text.len(), ""), "past the end");
    }
}
