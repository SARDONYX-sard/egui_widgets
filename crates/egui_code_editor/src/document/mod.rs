//! What the editor knows of the text it shows, kept between frames so that a frame, or an edit, never
//! goes through a text of hundreds of thousands of lines:
//!
//! ```text
//! the host's `String` ──sync (a compare, some 0.2 ms for 4 MB)──> Document ── Buffer ──> every part
//!                     <──replace / undo / redo (the lines edited)──┘   │
//!                                                                      ├ LineIndex   where each line is
//!                                                                      └ History     what undo takes back
//! ```
//!
//! The text stays the host's. Whoever edits it without [`Document::replace`] (the host, a completion,
//! the formatter) is found out by [`Document::sync`], which takes what changed as one edit.

mod buffer;
mod editing;
mod history;
mod lines;

use std::{cell::RefCell, ops::Range, sync::Arc};

pub(crate) use self::{buffer::Buffer, editing::Editing};
use self::{
    history::{Edit, History},
    lines::LineIndex,
};
use crate::search::Matcher;

/// A pause this long (seconds) while typing starts a new undo step.
const TYPING_PAUSE: f64 = 1.0;

/// See the module docs.
#[derive(Debug, Default)]
pub(crate) struct Document {
    lines: LineIndex,
    /// The text as last seen. Empty with a version: see [`Seen::version`].
    known: String,
    seen: SeenBy,
    /// Goes up with every change: what is made from the text is made again then.
    revision: u64,
    history: History,
    /// When the last edit was, in seconds.
    edited_at: f64,
    found: RefCell<Option<Found>>,
}

/// How the text was last seen, which tells what may have changed since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SeenBy {
    /// It was not yet.
    #[default]
    Nothing,
    /// By its content: [`Document::known`] has it.
    Text,
    /// By its version: see [`Seen::version`].
    Version(u64),
}

/// The matches of the last search, kept until the text or the pattern changes.
#[derive(Debug)]
struct Found {
    revision: u64,
    matcher: Matcher,
    matches: Arc<[Range<usize>]>,
}

/// How [`Document::sync`] sees the text.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Seen {
    /// See [`crate::CodeEditor::text_version`].
    pub(crate) version: Option<u64>,
    /// The cursor, for an undo of what changed.
    pub(crate) cursor: usize,
    /// What changed belongs to the last undo step (e.g. a completion in Vim's Insert mode).
    pub(crate) joins: bool,
}

impl Document {
    /// `text`, read for the first time: for tests.
    #[cfg(test)]
    pub(crate) fn of(text: &str) -> Self {
        let mut document = Self::default();
        document.sync(text, Seen::default());
        document
    }

    /// `text` with its lines. It has to be the one last seen.
    #[inline]
    pub(crate) const fn buffer<'t>(&'t self, text: &'t str) -> Buffer<'t> {
        Buffer { text, document: self }
    }

    /// Does any line end with `\r\n`?
    #[inline]
    pub(crate) const fn has_crlf(&self) -> bool {
        self.lines.has_crlf()
    }

    /// Takes in what changed in `text` since it was last seen.
    pub(crate) fn sync(&mut self, text: &str, seen: Seen) {
        let now = seen.version.map_or(SeenBy::Text, SeenBy::Version);
        match (std::mem::replace(&mut self.seen, now), now) {
            (SeenBy::Version(known), SeenBy::Version(version))
                if known == version && self.lines.bytes() <= text.len() =>
            {
                let added = text.len().saturating_sub(self.lines.bytes());
                if added > 0 {
                    self.lines.edited(text, self.lines.bytes(), 0, added);
                    self.revision = self.revision.saturating_add(1);
                }
            }
            (SeenBy::Text, SeenBy::Text) => self.sync_edit(text, seen),
            _ => {
                self.lines = LineIndex::new(text);
                self.known.clear();
                if seen.version.is_none() {
                    self.known.push_str(text);
                }
                self.history = History::default();
                self.revision = self.revision.saturating_add(1);
            }
        }
    }

    /// The change from the text last seen to `text`, if there is one, as an undo step.
    fn sync_edit(&mut self, text: &str, seen: Seen) {
        if self.known == text {
            return;
        }
        let (old, new) = changed(&self.known, text);
        let edit = Edit { at: old.start, removed: self.known[old.clone()].to_owned(), inserted: text[new].to_owned() };
        if !(seen.joins && self.history.is_open()) {
            self.history.begin(seen.cursor);
        }
        self.known.replace_range(old, &edit.inserted);
        self.lines.edited(text, edit.at, edit.removed.len(), edit.inserted.len());
        self.history.push(edit);
        if !seen.joins {
            self.history.begin(seen.cursor);
        }
        self.revision = self.revision.saturating_add(1);
    }

    /// The next edit is a new undo step, which goes back to the cursor `cursor`.
    #[inline]
    const fn begin_step(&mut self, cursor: usize) {
        self.history.begin(cursor);
    }

    /// Does typing (or deleting) at the chars `range` now go on with what was typed last? Then it is
    /// undone with it.
    fn goes_on_typing(&self, text: &str, range: &Range<usize>, now: f64) -> bool {
        let buffer = self.buffer(text);
        self.history.is_open()
            && now - self.edited_at < TYPING_PAUSE
            && self
                .history
                .last_end()
                .is_some_and(|end| buffer.byte_of(range.start) == end || buffer.byte_of(range.end) == end)
    }

    /// Replaces the chars `range` of `text` by `with`: one edit of the current undo step (see
    /// [`Self::begin_step`]). Returns the char right after it.
    fn replace(&mut self, text: &mut String, range: Range<usize>, with: &str) -> usize {
        let buffer = self.buffer(text);
        let bytes = buffer.byte_of(range.start)..buffer.byte_of(range.end.max(range.start));
        let after = range.start.min(buffer.len()).saturating_add(with.chars().count());
        if bytes.is_empty() && with.is_empty() {
            return after;
        }
        let edit = Edit { at: bytes.start, removed: text[bytes].to_owned(), inserted: with.to_owned() };
        self.apply(text, edit.at, edit.removed.len(), with);
        self.history.push(edit);
        after
    }

    /// Notes when an edit was made, in seconds: see [`Self::goes_on_typing`].
    #[inline]
    const fn edited_now(&mut self, now: f64) {
        self.edited_at = now;
    }

    /// `with` in place of the `removed` bytes at `at`, everywhere but in the history.
    fn apply(&mut self, text: &mut String, at: usize, removed: usize, with: &str) {
        text.replace_range(at..at.saturating_add(removed), with);
        if self.seen == SeenBy::Text {
            self.known.replace_range(at..at.saturating_add(removed), with);
        }
        self.lines.edited(text, at, removed, with.len());
        self.revision = self.revision.saturating_add(1);
    }

    /// Takes the last step back. Returns where the cursor goes: where it was before it. `None`: nothing
    /// to undo.
    fn undo(&mut self, text: &mut String) -> Option<usize> {
        let mut history = std::mem::take(&mut self.history);
        let cursor = history.undone().map(|step| {
            for edit in step.edits.iter().rev() {
                self.apply(text, edit.at, edit.inserted.len(), &edit.removed);
            }
            step.cursor
        });
        self.history = history;
        cursor
    }

    /// Does the last undone step again. Returns where the cursor goes: right after its last edit.
    /// `None`: nothing was undone.
    fn redo(&mut self, text: &mut String) -> Option<usize> {
        let mut history = std::mem::take(&mut self.history);
        let end = history.redone().map(|step| {
            for edit in &step.edits {
                self.apply(text, edit.at, edit.removed.len(), &edit.inserted);
            }
            step.end()
        });
        self.history = history;
        end.map(|end| self.buffer(text).char_of_byte(end))
    }

    /// See [`Buffer::matches`].
    fn matches(&self, text: &str, matcher: &Matcher) -> Arc<[Range<usize>]> {
        if let Some(found) = &*self.found.borrow()
            && found.revision == self.revision
            && found.matcher.is_same(matcher)
        {
            return Arc::clone(&found.matches);
        }
        let buffer = self.buffer(text);
        let to_chars = |bytes: Range<usize>| buffer.char_of_byte(bytes.start)..buffer.char_of_byte(bytes.end);
        let matches: Arc<[_]> = matcher.byte_ranges(text).map(to_chars).collect();
        let found = Found { revision: self.revision, matcher: matcher.clone(), matches: Arc::clone(&matches) };
        self.found.replace(Some(found));
        matches
    }
}

/// The bytes that differ between two texts, of each: between their common start and common end.
///
/// e.g. `n>1<` and `n>25<` -> `2..3`, `2..4`
pub(crate) fn changed(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let mut start = common_start(old.as_bytes(), new.as_bytes());
    while !(old.is_char_boundary(start) && new.is_char_boundary(start)) {
        start = start.saturating_sub(1);
    }
    let room = old.len().min(new.len()).saturating_sub(start);
    let mut end = common_end(
        &old.as_bytes()[old.len().saturating_sub(room)..],
        &new.as_bytes()[new.len().saturating_sub(room)..],
    );
    while !(old.is_char_boundary(old.len().saturating_sub(end)) && new.is_char_boundary(new.len().saturating_sub(end)))
    {
        end = end.saturating_sub(1);
    }
    (start..old.len().saturating_sub(end), start..new.len().saturating_sub(end))
}

/// As many bytes as are compared at once, which is far faster than one by one.
const BLOCK: usize = 4096;

fn common_start(a: &[u8], b: &[u8]) -> usize {
    let blocks = a.chunks(BLOCK).zip(b.chunks(BLOCK)).take_while(|(a, b)| a == b);
    let same = blocks.map(|(a, _)| a.len()).sum::<usize>();
    same.saturating_add(a[same..].iter().zip(&b[same..]).take_while(|(a, b)| a == b).count())
}

fn common_end(a: &[u8], b: &[u8]) -> usize {
    let blocks = a.rchunks(BLOCK).zip(b.rchunks(BLOCK)).take_while(|(a, b)| a == b);
    let same = blocks.map(|(a, _)| a.len()).sum::<usize>();
    let (a, b) = (&a[..a.len().saturating_sub(same)], &b[..b.len().saturating_sub(same)]);
    same.saturating_add(a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_changed() {
        assert_eq!(changed("n>1<", "n>25<"), (2..3, 2..4));
        assert_eq!(changed("aa", "aaa"), (2..2, 2..3));
        assert_eq!(changed("日", "旦"), (0..3, 0..3), "their first byte is the same");
        let long = "x".repeat(BLOCK * 3);
        assert_eq!(changed(&long, &format!("{long}y")), (long.len()..long.len(), long.len()..long.len() + 1));
        assert_eq!(changed(&long, &format!("y{long}")), (0..0, 0..1));
    }

    /// An edit the document did not make is one step, found by comparing.
    #[test]
    fn an_edit_from_outside_can_be_undone() {
        let mut text = "one\ntwo".to_owned();
        let mut document = Document::of(&text);
        assert_eq!(document.undo(&mut text), None, "the text it opened with is no edit");

        text.replace_range(0..3, "1");
        document.sync(&text, Seen { cursor: 2, ..Seen::default() });
        assert_eq!(document.buffer(&text).line_chars(1), 2..5);

        assert_eq!(document.undo(&mut text), Some(2));
        assert_eq!((text.as_str(), document.buffer(&text).line(1)), ("one\ntwo", "two"));
        assert_eq!(document.redo(&mut text), Some(1));
        assert_eq!(text, "1\ntwo");
        document.sync(&text, Seen::default());
        assert_eq!(document.redo(&mut text), None);
    }

    #[test]
    fn typing_goes_on_until_a_pause_or_another_place() {
        let mut text = "ab".to_owned();
        let mut document = Document::of(&text);
        document.begin_step(2);
        assert_eq!(document.replace(&mut text, 2..2, "c"), 3);
        document.edited_now(10.0);
        assert!(document.goes_on_typing(&text, &(3..3), 10.5));
        assert!(document.goes_on_typing(&text, &(2..3), 10.5), "a backspace");
        assert!(!document.goes_on_typing(&text, &(3..3), 11.5), "after a pause");
        assert!(!document.goes_on_typing(&text, &(0..0), 10.5), "elsewhere");
    }

    /// With a version, a text that got longer is read from where it ended; it is not kept.
    #[test]
    fn a_text_with_a_version_only_grows() {
        let seen = |version| Seen { version: Some(version), ..Seen::default() };
        let mut document = Document::default();
        document.sync("a\nb", seen(1));
        document.sync("a\nbc\nd", seen(1));
        assert_eq!((document.buffer("a\nbc\nd").line(1), document.known.len()), ("bc", 0));

        document.sync("bc\nd", seen(2));
        assert_eq!(document.buffer("bc\nd").line_count(), 2);
    }

    #[test]
    fn matches_are_found_once() {
        let mut document = Document::of("é ab ab");
        let matcher = Matcher::with_options("ab", false, false).unwrap();
        let first = document.matches("é ab ab", &matcher);
        assert_eq!(*first, [2..4, 5..7]);
        assert!(Arc::ptr_eq(&first, &document.matches("é ab ab", &matcher)));
        document.sync("ab", Seen::default());
        assert_eq!(document.matches("ab", &matcher).first(), Some(&(0..2)));
    }
}
