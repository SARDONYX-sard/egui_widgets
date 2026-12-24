//! The host's text while a frame edits it.

use std::ops::Range;

use super::{Buffer, Document, changed};

/// The host's text, with what the editor knows of it: every edit the editor makes goes through here, so
/// that the [`Document`] follows it, and so that a text that is read only stays as it is.
#[derive(Debug)]
pub(crate) struct Editing<'t> {
    text: &'t mut String,
    document: &'t mut Document,
    read_only: bool,
    changed: bool,
}

impl<'t> Editing<'t> {
    /// `document` has to have seen `text`: see [`Document::sync`].
    pub(crate) const fn new(text: &'t mut String, document: &'t mut Document, read_only: bool) -> Self {
        Self { text, document, read_only, changed: false }
    }

    /// The text as it is now.
    #[inline]
    pub(crate) fn buf(&self) -> Buffer<'_> {
        self.document.buffer(self.text)
    }

    /// See [`crate::CodeEditor::read_only`].
    #[inline]
    pub(crate) const fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Has it been edited?
    #[inline]
    pub(crate) const fn is_changed(&self) -> bool {
        self.changed
    }

    /// The next edit is a new undo step, which goes back to the cursor `cursor`.
    #[inline]
    pub(crate) const fn begin_step(&mut self, cursor: usize) {
        self.document.begin_step(cursor);
    }

    /// [`Self::begin_step`], unless typing (or deleting) at the chars `range` goes on with what was typed
    /// last. `now`: in seconds.
    pub(crate) fn begin_typing(&mut self, range: &Range<usize>, cursor: usize, now: f64) {
        if !self.document.goes_on_typing(self.text, range, now) {
            self.document.begin_step(cursor);
        }
        self.document.edited_now(now);
    }

    /// Replaces the chars `range` by `with`, as a part of the current undo step. Returns the char right
    /// after it. Read only: nothing is done, and that is the end of `range`.
    pub(crate) fn replace(&mut self, range: Range<usize>, with: &str) -> usize {
        if self.read_only {
            return range.end;
        }
        self.changed = true;
        self.document.replace(self.text, range, with)
    }

    /// Makes the whole text `new`, as an undo step: only what differs is edited.
    pub(crate) fn set_text(&mut self, new: &str, cursor: usize) {
        let (old, new_range) = changed(self.text, new);
        if old.is_empty() && new_range.is_empty() {
            return;
        }
        let buf = self.buf();
        let chars = buf.char_of_byte(old.start)..buf.char_of_byte(old.end);
        self.begin_step(cursor);
        self.replace(chars, &new[new_range]);
        self.begin_step(cursor);
    }

    /// Takes the last step back. Returns where the cursor goes; `None`: nothing to undo.
    pub(crate) fn undo(&mut self) -> Option<usize> {
        self.step(Document::undo)
    }

    /// Does the last undone step again. Returns where the cursor goes; `None`: nothing was undone.
    pub(crate) fn redo(&mut self) -> Option<usize> {
        self.step(Document::redo)
    }

    fn step(&mut self, step: impl FnOnce(&mut Document, &mut String) -> Option<usize>) -> Option<usize> {
        if self.read_only {
            return None;
        }
        let moved = step(self.document, self.text)?;
        self.changed = true;
        Some(moved)
    }
}

#[cfg(test)]
impl Editing<'static> {
    /// A text of its own, for tests.
    pub(crate) fn of(text: &str) -> Self {
        // (A leak is fine in a test.)
        let document = Box::leak(Box::new(Document::of(text)));
        Self::new(Box::leak(Box::new(text.to_owned())), document, false)
    }

    pub(crate) fn read_only(self) -> Self {
        Self { read_only: true, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_differs_is_edited() {
        let mut editing = Editing::of("<a>\n1\n</a>");
        editing.set_text("<a>\n  1\n</a>", 5);
        assert_eq!((editing.buf().text, editing.is_changed()), ("<a>\n  1\n</a>", true));
        assert_eq!(editing.undo(), Some(5));
        assert_eq!(editing.buf().text, "<a>\n1\n</a>");
    }

    #[test]
    fn a_read_only_text_stays() {
        let mut editing = Editing::of("ab").read_only();
        assert_eq!(editing.replace(0..1, "xyz"), 1);
        editing.set_text("c", 0);
        assert_eq!((editing.undo(), editing.redo()), (None, None));
        assert_eq!((editing.buf().text, editing.is_changed()), ("ab", false));
    }
}
