//! Text objects (`iw`, `a(`, `i"`, `ip`, ...): the range an operator acts on, around the cursor.
//!
//! `inner` (`i`) excludes the delimiters / trailing space, `around` (`a`) includes them.
//! e.g., in `f(a, b)` with the cursor on `a`: `i(` = `a, b`, `a(` = `(a, b)`

use std::ops::Range;

use super::buffer::{Buffer, class};

impl Buffer<'_> {
    /// `iw` / `aw` (`big`: `iW` / `aW`): the word under `i`; `around` also takes the
    /// following blanks.
    pub(super) fn word_object(self, i: usize, around: bool, big: bool) -> Range<usize> {
        let Some(c) = self.char_at(i) else { return self.len()..self.len() };
        let word_class = class(c, big);
        let same = |c: &char| class(*c, big) == word_class && *c != '\n';
        let start = i.saturating_sub(self.before(i).chars().rev().take_while(same).count());
        let mut end =
            i.saturating_add(1).saturating_add(self.from(i.saturating_add(1)).chars().take_while(same).count());
        if around {
            end = end.saturating_add(self.blanks_at(end));
        }
        start..end
    }

    /// How many spaces and tabs there are from `i` on, in a row.
    fn blanks_at(self, i: usize) -> usize {
        self.from(i).chars().take_while(|c| matches!(c, ' ' | '\t')).count()
    }

    /// `ip` / `ap`: the block of lines around `i` that are all blank or all non-blank.
    /// `around` also takes the blank lines after it. Returns a linewise range
    /// (first line start .. last line start).
    pub(super) fn paragraph_object(self, i: usize, around: bool) -> Range<usize> {
        let last_line = self.line_count().saturating_sub(1);
        let line = self.line_of(i);
        let kind = self.is_blank_line(line);

        let mut first = line;
        while first > 0 && self.is_blank_line(first.saturating_sub(1)) == kind {
            first = first.saturating_sub(1);
        }
        let mut last = line;
        while last < last_line && self.is_blank_line(last.saturating_add(1)) == kind {
            last = last.saturating_add(1);
        }
        if around {
            while last < last_line && self.is_blank_line(last.saturating_add(1)) != kind {
                last = last.saturating_add(1);
            }
        }
        self.nth_line_start(first)..self.nth_line_start(last)
    }

    /// `i"` / `a"`: the quoted string on the line that contains `i` (or the next one).
    pub(super) fn quote_object(self, i: usize, quote: char, around: bool) -> Option<Range<usize>> {
        let start = self.line_start(i);
        let line = self.line(self.line_of(i));
        // Quotes pair up left to right: 1st-2nd, 3rd-4th, ...
        let quotes =
            line.chars().enumerate().filter(|(_, c)| *c == quote).map(|(column, _)| start.saturating_add(column));
        let quotes: Vec<usize> = quotes.collect();
        let &[open, close] = quotes.as_chunks::<2>().0.iter().find(|[_, close]| i <= *close)?;

        Some(if around {
            open..close.saturating_add(1).saturating_add(self.blanks_at(close.saturating_add(1)))
        } else {
            open.saturating_add(1)..close
        })
    }

    /// `i(` / `a(` (and `[`, `{`, `<`): the innermost pair around `i`, across lines.
    pub(super) fn pair_object(self, i: usize, open: char, close: char, around: bool) -> Option<Range<usize>> {
        let open_at = self.enclosing_open(i, open, close)?;
        let close_at = self.matching_close(open_at, open, close)?;
        if around {
            return Some(open_at..close_at.saturating_add(1));
        }
        // A block on its own lines: `{\n  body\n}` -> inner is just the body lines.
        let start = open_at
            .saturating_add(1)
            .saturating_add(usize::from(self.char_at(open_at.saturating_add(1)) == Some('\n')));
        let close_line_start = self.line_start(close_at);
        let only_indented = self.slice(close_line_start..close_at).chars().all(char::is_whitespace);
        let end = if close_line_start > start && only_indented { close_line_start } else { close_at };
        Some(start..end.max(start))
    }

    /// The unmatched `open` at or before `i`.
    fn enclosing_open(self, i: usize, open: char, close: char) -> Option<usize> {
        let at_cursor = self.char_at(i);
        if at_cursor == Some(open) {
            return Some(i);
        }
        let mut depth = 0_usize;
        // On a `close`, start inside its pair.
        let from = if at_cursor == Some(close) { i } else { i.saturating_add(1) };
        for (j, c) in self.back_from(from.min(self.len())) {
            if c == close && j != i {
                depth = depth.saturating_add(1);
            } else if c == open {
                if depth == 0 {
                    return Some(j);
                }
                depth = depth.saturating_sub(1);
            }
        }
        None
    }

    /// The `close` matching the `open` at `open_at`.
    pub(super) fn matching_close(self, open_at: usize, open: char, close: char) -> Option<usize> {
        partner(self.after(open_at.saturating_add(1)), (open, close))
    }

    /// Is line `line` blank (or empty)?
    pub(super) fn is_blank_line(self, line: usize) -> bool {
        self.line(line).chars().all(char::is_whitespace)
    }
}

/// Of `chars` going away from a bracket, where its partner is: the first `partner` not of a pair that
/// starts on the way, with `same`. e.g. from the `(` of `(a (b) c)`: the last `)`
pub(super) fn partner(chars: impl Iterator<Item = (usize, char)>, (same, partner): (char, char)) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, c) in chars {
        if c == same {
            depth = depth.saturating_add(1);
        } else if c == partner {
            if depth == 0 {
                return Some(at);
            }
            depth = depth.saturating_sub(1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use crate::document::Document;

    #[test]
    fn objects() {
        let text = "f(a, (b)) \"x y\" z";
        let document = Document::of(text);
        let b = document.buffer(text);
        assert_eq!(b.pair_object(2, '(', ')', false), Some(2..8));
        assert_eq!(b.pair_object(6, '(', ')', true), Some(5..8));
        assert_eq!(b.quote_object(12, '"', false), Some(11..14));
        assert_eq!(b.quote_object(0, '"', true), Some(10..16)); // next quote on the line
        assert_eq!(b.word_object(2, true, false), 2..3);

        let text = "{\n  a\n}";
        let document = Document::of(text);
        let block = document.buffer(text);
        assert_eq!(block.pair_object(3, '{', '}', false), Some(2..6));

        let text = "a\nb\n\nc";
        let document = Document::of(text);
        let paragraphs = document.buffer(text);
        assert_eq!(paragraphs.paragraph_object(0, false), 0..2);
        assert_eq!(paragraphs.paragraph_object(0, true), 0..4);
    }
}
