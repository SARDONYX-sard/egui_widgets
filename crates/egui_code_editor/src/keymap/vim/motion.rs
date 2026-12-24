//! Where a [`Motion`] goes (used both to move and as an operator's range).
//!
//! # Range kinds
//! Like Vim, a motion used by an operator (`d`, `c`, `y`, ...) is one of:
//! - **exclusive**: the target char is not included (e.g., `dw` stops before the next word)
//! - **inclusive**: the target char is included (e.g., `de`, `d$`, `df,`)
//! - **linewise**: whole lines (e.g., `dj`, `dG`, `d'a`)

use std::ops::Range;

use super::{View, VimState, buffer::Buffer, command::Motion, textobj::partner};
use crate::keymap::Scroll;

/// How a motion's range is interpreted by operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Exclusive,
    Inclusive,
    Linewise,
}

/// The last `f` / `t` / `F` / `T`, for `;` and `,`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Find {
    pub(super) forward: bool,
    pub(super) till: bool,
    pub(super) ch: char,
}

impl VimState {
    /// Where `motion` (repeated `count` times) goes from the cursor, or `None` if it cannot
    /// (e.g., `fx` without an `x`), in which case nothing happens.
    ///
    /// `for_operator`: `l` and `w` may then reach the line end (e.g., `dl` on the last char).
    pub(super) fn motion_target(
        &mut self,
        motion: Motion,
        count: usize,
        explicit_count: bool,
        buf: Buffer<'_>,
        for_operator: bool,
    ) -> Option<(usize, Kind)> {
        let cur = self.cursor;
        let line_end = buf.line_end(cur);
        let repeat = |mut i: usize, step: &dyn Fn(usize) -> usize| {
            for _ in 0..count {
                i = step(i);
            }
            i
        };
        // `count` lines down/up -> first non-blank (`+`, `-`, `_`, `j`/`k` keep the column instead).
        let line_first_non_blank = |line: usize| buf.first_non_blank(buf.nth_line_start(line));
        let last_line = buf.line_count().saturating_sub(1);

        Some(match motion {
            Motion::Left => (cur.saturating_sub(count).max(buf.line_start(cur)), Kind::Exclusive),
            Motion::Right => {
                let limit = if for_operator { line_end } else { buf.line_last_char(cur) };
                (cur.saturating_add(count).min(limit), Kind::Exclusive)
            }
            Motion::Down | Motion::Up => {
                let col = *self.desired_col.get_or_insert_with(|| cur.saturating_sub(buf.line_start(cur)));
                let line = buf.line_of(cur);
                let line = if motion == Motion::Down {
                    line.saturating_add(count).min(last_line)
                } else {
                    line.saturating_sub(count)
                };
                let start = buf.nth_line_start(line);
                (start.saturating_add(col).min(buf.line_last_char(start)), Kind::Linewise)
            }
            Motion::WordForward { big } => {
                let mut i = repeat(cur, &|i| buf.next_word_start(i, big));
                // `dw` on the last word of a line must not eat the newline.
                if for_operator && i > line_end {
                    i = line_end;
                }
                (i, Kind::Exclusive)
            }
            Motion::WordBackward { big } => (repeat(cur, &|i| buf.prev_word_start(i, big)), Kind::Exclusive),
            Motion::WordEnd { big } => (repeat(cur, &|i| buf.word_end(i, big)), Kind::Inclusive),
            Motion::WordEndBackward { big } => (repeat(cur, &|i| buf.prev_word_end(i, big)), Kind::Inclusive),
            Motion::LineStart => (buf.line_start(cur), Kind::Exclusive),
            Motion::FirstNonBlank => (buf.first_non_blank(cur), Kind::Exclusive),
            Motion::LineEnd => {
                // `3$` = end of the line 2 below.
                let line = buf.line_of(cur).saturating_add(count).saturating_sub(1).min(last_line);
                (buf.line_last_char(buf.nth_line_start(line)), Kind::Inclusive)
            }
            Motion::Column => {
                let start = buf.line_start(cur);
                (start.saturating_add(count).saturating_sub(1).min(buf.line_last_char(start)), Kind::Exclusive)
            }
            Motion::NextLineStart => {
                (line_first_non_blank(buf.line_of(cur).saturating_add(count).min(last_line)), Kind::Linewise)
            }
            Motion::PrevLineStart => (line_first_non_blank(buf.line_of(cur).saturating_sub(count)), Kind::Linewise),
            Motion::CurrentLineStart => (
                line_first_non_blank(buf.line_of(cur).saturating_add(count).saturating_sub(1).min(last_line)),
                Kind::Linewise,
            ),
            Motion::FileStart | Motion::FileEnd => {
                let line = if explicit_count {
                    count.saturating_sub(1)
                } else if motion == Motion::FileStart {
                    0
                } else {
                    last_line
                };
                (line_first_non_blank(line.min(last_line)), Kind::Linewise)
            }
            Motion::ParagraphForward => (repeat(cur, &|i| paragraph_boundary(buf, i, true)), Kind::Exclusive),
            Motion::ParagraphBackward => (repeat(cur, &|i| paragraph_boundary(buf, i, false)), Kind::Exclusive),
            Motion::MatchPair => (match_pair(buf, cur, self.options.comment)?, Kind::Inclusive),
            Motion::Find { forward, till, ch } => {
                self.last_find = Some(Find { forward, till, ch });
                find_char(buf, cur, Find { forward, till, ch }, count, false)?
            }
            Motion::RepeatFind { reverse } => {
                let mut find = self.last_find?;
                find.forward ^= reverse;
                find_char(buf, cur, find, count, true)?
            }
            Motion::Mark { name, linewise } => {
                let at = self.marks.get(name)?.min(buf.len());
                if linewise {
                    (buf.first_non_blank(at), Kind::Linewise)
                } else {
                    (buf.clamp_normal(at), Kind::Exclusive)
                }
            }
            Motion::ScreenTop | Motion::ScreenMiddle | Motion::ScreenBottom => {
                let View { first_line, lines } = self.view;
                let last_visible = first_line.saturating_add(lines.max(1)).saturating_sub(1).min(last_line);
                let line = match motion {
                    Motion::ScreenTop => first_line.saturating_add(count).saturating_sub(1).min(last_visible),
                    Motion::ScreenBottom => last_visible.saturating_sub(count.saturating_sub(1)).max(first_line),
                    _ => first_line.saturating_add(last_visible.saturating_sub(first_line) / 2),
                };
                (line_first_non_blank(line), Kind::Linewise)
            }
            Motion::HalfPage { down } | Motion::Page { down } => {
                let lines = self.view.lines.max(2);
                let step = if matches!(motion, Motion::HalfPage { .. }) {
                    if explicit_count { count } else { lines / 2 }
                } else {
                    count.saturating_mul(lines.saturating_sub(2).max(1))
                };
                let line = buf.line_of(cur);
                let line = if down { line.saturating_add(step).min(last_line) } else { line.saturating_sub(step) };
                // The view scrolls with the cursor, like Vim.
                let step_i32 = i32::try_from(step).unwrap_or(i32::MAX);
                self.scroll = Some(Scroll::Lines(if down { step_i32 } else { step_i32.saturating_neg() }));
                (line_first_non_blank(line), Kind::Linewise)
            }
            Motion::SearchNext { reverse } => (self.search_target(!reverse, count, buf)?, Kind::Exclusive),
        })
    }
}

/// `}` (`forward`) / `{`: the next / previous blank line after (before) a non-blank one.
fn paragraph_boundary(buf: Buffer<'_>, i: usize, forward: bool) -> usize {
    let last_line = buf.line_count().saturating_sub(1);
    let blank = |line: usize| buf.is_blank_line(line);
    let mut line = buf.line_of(i);
    if forward {
        // Skip blank lines, then the paragraph.
        while line < last_line && blank(line) {
            line = line.saturating_add(1);
        }
        while line < last_line && !blank(line) {
            line = line.saturating_add(1);
        }
        if line == last_line && !blank(line) { buf.len() } else { buf.nth_line_start(line) }
    } else {
        while line > 0 && blank(line) {
            line = line.saturating_sub(1);
        }
        while line > 0 && !blank(line) {
            line = line.saturating_sub(1);
        }
        buf.nth_line_start(line)
    }
}

/// `%`: from the tag the cursor is in (or the first after it), or the first bracket at or after `i`
/// on the line, to its partner, as VS Code's: a bracket pairs with one of the same place, the code or
/// the same comment / string. e.g. in JSON, the `[` of the code skips the `]` of `// ]`, and the `[`
/// of `// []` pairs with its own `]`. `comment`: the language's.
fn match_pair(buf: Buffer<'_>, i: usize, comment: Option<crate::Comment>) -> Option<usize> {
    // `<tag>` / `</tag>`, as Vim's `matchit`: see `tags`.
    if let Some(at) = super::tags::tag_near(buf, i) {
        return super::tags::matching_tag(buf, at);
    }
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let (at, bracket) = buf.after(i).take_while(|(_, c)| *c != '\n').find(|(_, c)| "()[]{}".contains(*c))?;
    let at = buf.byte_of(at);

    let places = places(buf.text, comment);
    let place = place_of(&places, at);
    let counts = |&(at, _): &(usize, char)| place_of(&places, at) == place;
    // (The brackets and the marks are ASCII: a byte is enough.)
    let is_bracket = |(_, c): &(usize, char)| "()[]{}".contains(*c);
    let chars = buf.text.bytes().map(char::from);
    let found = PAIRS.iter().find_map(|&(open, close)| {
        if bracket == open {
            partner(
                chars.clone().enumerate().skip(at.saturating_add(1)).filter(is_bracket).filter(counts),
                (open, close),
            )
        } else if bracket == close {
            partner(chars.clone().enumerate().take(at).rev().filter(is_bracket).filter(counts), (close, open))
        } else {
            None
        }
    });
    found.map(|byte| buf.char_of_byte(byte))
}

/// The bytes of `text` that are not code, in their order: each string (`"..."`, to the line's end at
/// most) and each comment of `comment` (with the line comment `//`, block comments `/* */` too, as in
/// JSONC and Rust).
///
/// e.g. `[1, "]", // ]` -> `"]"` and `// ]`
fn places(text: &str, comment: Option<crate::Comment>) -> Vec<Range<usize>> {
    // A line comment's mark, and a block comment's open and close marks. Empty: none.
    let (line, open, close) = match comment {
        Some(crate::Comment::Line("//")) => ("//", "/*", "*/"),
        Some(crate::Comment::Line(mark)) => (mark, "", ""),
        Some(crate::Comment::Block(open, close)) => ("", open, close),
        None => ("", "", ""),
    };
    let bytes = text.as_bytes();
    let is_at = |i: usize, mark: &str| !mark.is_empty() && bytes[i..].starts_with(mark.as_bytes());

    let mut places = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let end = if bytes[i] == b'"' {
            string_end(bytes, i)
        } else if is_at(i, line) {
            text[i..].find('\n').map_or(text.len(), |length| i.saturating_add(length))
        } else if is_at(i, open) {
            let inside = i.saturating_add(open.len());
            text[inside..]
                .find(close)
                .map_or(text.len(), |length| inside.saturating_add(length).saturating_add(close.len()))
        } else {
            i = i.saturating_add(1);
            continue;
        };
        places.push(i..end);
        i = end;
    }
    places
}

/// The end of the string whose `"` is at `start`: after its closing quote (an escaped one does not
/// close it), or the line's end.
fn string_end(text: &[u8], start: usize) -> usize {
    let mut i = start.saturating_add(1);
    while i < text.len() && !matches!(text[i], b'"' | b'\n') {
        i = i.saturating_add(if text[i] == b'\\' { 2 } else { 1 });
    }
    i.saturating_add(1).min(text.len())
}

/// Which of `places` the byte `at` is in; `None`: the code.
fn place_of(places: &[Range<usize>], at: usize) -> Option<usize> {
    let place = places.partition_point(|place| place.end <= at);
    places.get(place).is_some_and(|found| found.start <= at).then_some(place)
}

/// `f`/`t`/`F`/`T` on the current line. `repeating` (`;`, `,`): `t` does not get stuck right
/// before the char it already stopped at.
fn find_char(buf: Buffer<'_>, cur: usize, find: Find, count: usize, repeating: bool) -> Option<(usize, Kind)> {
    let (start, end) = (buf.line_start(cur), buf.line_end(cur));
    let Find { forward, till, ch } = find;
    let mut at = cur;
    for n in 0..count {
        // `t,` then `;`: skip the char right next to the cursor, or it would never move.
        let skip = usize::from(till && (repeating || n > 0));
        at = if forward {
            buf.after(at.saturating_add(1).saturating_add(skip))
                .take_while(|(j, _)| *j < end)
                .find(|(_, c)| *c == ch)?
                .0
        } else {
            buf.back_from(at.saturating_sub(skip)).take_while(|(j, _)| *j >= start).find(|(_, c)| *c == ch)?.0
        };
    }
    let at = match (till, forward) {
        (true, true) => at.saturating_sub(1),
        (true, false) => at.saturating_add(1),
        (false, _) => at,
    };
    Some((at, if forward { Kind::Inclusive } else { Kind::Exclusive }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    #[test]
    fn finds_and_pairs() {
        let text = "a(b, c) d, e";
        let document = Document::of(text);
        let b = document.buffer(text);
        let f = |forward, till, ch| Find { forward, till, ch };
        assert_eq!(find_char(b, 0, f(true, false, ','), 1, false), Some((3, Kind::Inclusive)));
        assert_eq!(find_char(b, 0, f(true, false, ','), 2, false), Some((9, Kind::Inclusive)));
        assert_eq!(find_char(b, 0, f(true, true, ','), 1, false), Some((2, Kind::Inclusive)));
        assert_eq!(find_char(b, 2, f(true, true, ','), 1, true), Some((8, Kind::Inclusive)));
        assert_eq!(find_char(b, 9, f(false, false, '('), 1, false), Some((1, Kind::Exclusive)));
        assert_eq!(find_char(b, 0, f(true, false, 'z'), 1, false), None);

        assert_eq!(match_pair(b, 0, None), Some(6));
        assert_eq!(match_pair(b, 6, None), Some(1));

        let text = "a\nb\n\nc\n\nd";
        let document = Document::of(text);
        let p = document.buffer(text);
        assert_eq!(paragraph_boundary(p, 0, true), 4);
        assert_eq!(paragraph_boundary(p, 4, true), 7);
        assert_eq!(paragraph_boundary(p, 9, false), 7);
    }

    /// As VS Code's `%`: a bracket of the code skips those of comments and strings; one of a comment
    /// pairs within it.
    #[test]
    fn a_pair_is_of_the_same_place() {
        let line = Some(crate::Comment::Line("//"));
        let text = "[\n  \"a\",\n  // []\n  \"]\", /* ] */\n]";
        let document = Document::of(text);
        let b = document.buffer(text);
        let last = b.len() - 1;
        assert_eq!(match_pair(b, 0, line), Some(last), "the code's `]`");
        assert_eq!(match_pair(b, last, line), Some(0));
        let in_comment = text.find("[]").unwrap();
        assert_eq!(match_pair(b, in_comment, line), Some(in_comment + 1), "`// []` within itself");
    }
}
