//! What Vim commands ask of the text: its lines, words and chars.

pub(super) use crate::document::Buffer;

/// Word class: Vim treats `foo_1` and `.,|` as different words.
#[derive(PartialEq, Eq, Clone, Copy)]
pub(super) enum Class {
    Space,
    Word,
    Punct,
}

/// The class of `c`. `big`: a WORD (`W`, `B`, `E`, `iW`) is any run of non-blanks.
pub(super) fn class(c: char, big: bool) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if big || c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punct
    }
}

/// What Vim asks of a text. Places are **char indices** into the whole text (egui's `CCursor` unit).
/// e.g., in `"ab\ncd"`, `c` is index 3 and `\n` is index 2.
impl<'t> Buffer<'t> {
    /// The char at `at`; `None` at the end.
    #[inline]
    pub(super) fn char_at(self, at: usize) -> Option<char> {
        self.from(at).chars().next()
    }

    /// The text from the char `at` on.
    #[inline]
    pub(super) fn from(self, at: usize) -> &'t str {
        self.text.get(self.byte_of(at)..).unwrap_or_default()
    }

    /// The text before the char `at`.
    #[inline]
    pub(super) fn before(self, at: usize) -> &'t str {
        self.text.get(..self.byte_of(at)).unwrap_or_default()
    }

    // ── Lines ────────────────────────────────────────────────────────────────

    /// Index of the first char of the line containing `i`.
    pub(super) fn line_start(self, i: usize) -> usize {
        self.line_chars(self.line_of(i)).start
    }

    /// Index of the `\n` ending the line containing `i` (or the text length on the last line).
    pub(super) fn line_end(self, i: usize) -> usize {
        self.line_chars(self.line_of(i)).end
    }

    /// Last char of the line (where Normal mode may put the cursor), or the line start if empty.
    pub(super) fn line_last_char(self, i: usize) -> usize {
        let line = self.line_chars(self.line_of(i));
        if line.is_empty() { line.start } else { line.end.saturating_sub(1) }
    }

    /// Start index of line `line` (clamped to the last line).
    pub(super) fn nth_line_start(self, line: usize) -> usize {
        self.line_chars(line.min(self.line_count().saturating_sub(1))).start
    }

    /// First non-blank char of the line containing `i` (`^`).
    pub(super) fn first_non_blank(self, i: usize) -> usize {
        let line = self.line_of(i);
        let start = self.line_chars(line).start;
        self.line(line).chars().position(|c| !c.is_whitespace()).map_or(start, |column| start.saturating_add(column))
    }

    /// Keeps the Normal-mode cursor on a char: never on `\n` or past the end (unless the line is empty).
    pub(super) fn clamp_normal(self, i: usize) -> usize {
        self.line_last_char(i).min(i)
    }

    // ── Chars ────────────────────────────────────────────────────────────────

    /// The chars from `i` on, with where each is.
    pub(super) fn after(self, i: usize) -> impl Iterator<Item = (usize, char)> + 't {
        self.from(i).chars().enumerate().map(move |(n, c)| (i.saturating_add(n), c))
    }

    /// The chars before `i`, the nearest first, with where each is.
    pub(super) fn back_from(self, i: usize) -> impl Iterator<Item = (usize, char)> + 't {
        self.before(i).chars().rev().enumerate().map(move |(n, c)| (i.saturating_sub(1).saturating_sub(n), c))
    }

    /// How many chars from `i` on are of `class`, in a row.
    fn run_after(self, i: usize, of: Class, big: bool) -> usize {
        self.from(i).chars().take_while(|&c| class(c, big) == of).count()
    }

    /// How many chars before `i` are of `class`, in a row.
    fn run_before(self, i: usize, of: Class, big: bool) -> usize {
        self.before(i).chars().rev().take_while(|&c| class(c, big) == of).count()
    }

    // ── Words ────────────────────────────────────────────────────────────────

    /// `w` / `W`: start of the next word.
    pub(super) fn next_word_start(self, i: usize, big: bool) -> usize {
        let Some(c) = self.char_at(i) else { return self.len() };
        let of = class(c, big);
        // The rest of the current word, and the spaces after it.
        let word_end = if of == Class::Space { i } else { i.saturating_add(self.run_after(i, of, big)) };
        word_end.saturating_add(self.run_after(word_end, Class::Space, big))
    }

    /// `b` / `B`: start of the previous word.
    pub(super) fn prev_word_start(self, i: usize, big: bool) -> usize {
        let word_end = i.saturating_sub(self.run_before(i, Class::Space, big));
        let Some((_, c)) = self.back_from(word_end).next() else { return 0 };
        word_end.saturating_sub(self.run_before(word_end, class(c, big), big))
    }

    /// `e` / `E`: end (last char) of the current/next word.
    pub(super) fn word_end(self, i: usize, big: bool) -> usize {
        let start = i.saturating_add(1).saturating_add(self.run_after(i.saturating_add(1), Class::Space, big));
        let Some(c) = self.char_at(start) else { return self.len().saturating_sub(1) };
        start.saturating_add(self.run_after(start, class(c, big), big)).saturating_sub(1)
    }

    /// `ge` / `gE`: end (last char) of the previous word.
    pub(super) fn prev_word_end(self, i: usize, big: bool) -> usize {
        let Some(c) = self.char_at(i) else { return i.saturating_sub(1) };
        let of = class(c, big);
        // Out of the current word, then over the spaces before it.
        let before_word =
            if of == Class::Space { i } else { i.saturating_sub(self.run_before(i.saturating_add(1), of, big)) };
        before_word.saturating_sub(self.run_before(before_word.saturating_add(1), Class::Space, big))
    }

    /// The word under the cursor for `*` / `#` (or the next one on the line), e.g. `animmotion`.
    pub(super) fn keyword_at(self, i: usize) -> Option<&'t str> {
        let mut rest = self.after(i).take_while(|(_, c)| *c != '\n');
        let (start, _) = rest.find(|(_, c)| class(*c, false) == Class::Word)?;
        Some(self.slice(self.word_object(start, false, false)))
    }
}

#[cfg(test)]
mod tests {
    use crate::document::Document;

    const WORDS: &str = "0.5 animmotion x";
    const LINES: &str = "ab\n\ncd";

    #[test]
    fn words() {
        let document = Document::of(WORDS);
        let b = document.buffer(WORDS);
        assert_eq!(b.next_word_start(4, false), 15);
        assert_eq!(b.prev_word_start(15, false), 4);
        assert_eq!(b.word_end(4, false), 13);
        assert_eq!(b.word_object(6, false, false), 4..14);
        assert_eq!(b.prev_word_end(15, false), 13); // `ge`
        assert_eq!(b.next_word_start(0, false), 1); // `0` then `.`
        assert_eq!(b.next_word_start(0, true), 4); // WORD `0.5`
        assert_eq!(b.keyword_at(0), Some("0"));
    }

    #[test]
    fn lines() {
        let document = Document::of(LINES);
        let b = document.buffer(LINES);
        assert_eq!(b.line_end(0), 2);
        assert_eq!(b.line_start(5), 4);
        assert_eq!(b.nth_line_start(1), 3);
        assert_eq!(b.clamp_normal(2), 1); // never on `\n`
        assert_eq!(b.clamp_normal(3), 3); // empty line
    }
}
