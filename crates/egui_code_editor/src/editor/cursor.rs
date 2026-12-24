//! The cursor and selection of an editor, from outside of it. They are kept as egui's text fields keep
//! theirs ([`egui::text_edit::TextEditState`]), so that a host reads and sets them the same way.

use std::ops::Range;

use egui::text::{CCursor, CCursorRange};

/// The id used by `CodeEditor::new(id_salt, ..)`.
///
/// Lets a host address the editor (e.g., [`set_cursor`]) without holding the text.
#[inline]
pub fn editor_id(id_salt: impl egui::AsIdSalt) -> egui::Id {
    egui::Id::unique(("code_editor", id_salt))
}

/// Moves the cursor of the editor `id` and scrolls it into view (applied on the next frame).
///
/// e.g., jumping to a diagnostic from a problems list. Get `id` from [`editor_id`].
#[inline]
pub fn set_cursor(ctx: &egui::Context, id: egui::Id, index: usize) {
    place_cursor(ctx, id, index);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// Moves the cursor of the editor `id` and scrolls it into view, as [`set_cursor`], but leaves the
/// keyboard where it is: e.g., a tab opened from a tree shows its first change while the tree keeps
/// the keyboard.
#[inline]
pub fn place_cursor(ctx: &egui::Context, id: egui::Id, index: usize) {
    show_selection(ctx, id, index..index);
}

/// Selects `range` in the editor `id` and scrolls it into view, leaving the keyboard where it is.
pub(crate) fn show_selection(ctx: &egui::Context, id: egui::Id, range: Range<usize>) {
    Selection::from(range).store(ctx, id);
    // The editor only scrolls for cursor moves it makes itself, so ask `show` to do it.
    ctx.data_mut(|data| data.insert_temp(scroll_request_id(id), true));
}

/// Temp-memory flag: "scroll the cursor into view on the next `show`".
pub(crate) fn scroll_request_id(id: egui::Id) -> egui::Id {
    id.with("scroll_to_cursor")
}

/// Selects `range` (char indices) in the editor `id` and focuses it.
pub(crate) fn set_selection(ctx: &egui::Context, id: egui::Id, range: Range<usize>) {
    Selection::from(range).store(ctx, id);
    ctx.memory_mut(|mem| mem.request_focus(id));
}

/// The selection of the editor `id` in chars, start first; empty: only the cursor.
pub(crate) fn selection(ctx: &egui::Context, id: egui::Id) -> Option<Range<usize>> {
    Selection::load(ctx, id).map(Selection::range)
}

/// A selection in char indices: from where it was started to the cursor, whichever is first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) anchor: usize,
    /// The cursor.
    pub(crate) head: usize,
}

impl Selection {
    /// Only the cursor.
    #[inline]
    pub(crate) const fn one(at: usize) -> Self {
        Self { anchor: at, head: at }
    }

    /// The chars selected, start first.
    #[inline]
    pub(crate) const fn range(self) -> Range<usize> {
        if self.anchor <= self.head { self.anchor..self.head } else { self.head..self.anchor }
    }

    #[inline]
    pub(crate) const fn is_empty(self) -> bool {
        self.anchor == self.head
    }

    /// Kept within a text of `len` chars.
    #[inline]
    pub(crate) fn within(self, len: usize) -> Self {
        Self { anchor: self.anchor.min(len), head: self.head.min(len) }
    }

    /// Is the char index `at` on it? Its end counts: the pointer on the right half of the last char is
    /// there. An empty selection covers nothing.
    pub(crate) const fn covers(self, at: usize) -> bool {
        let range = self.range();
        !self.is_empty() && range.start <= at && at <= range.end
    }

    /// The one of the editor `id`, if it has a cursor.
    pub(crate) fn load(ctx: &egui::Context, id: egui::Id) -> Option<Self> {
        let range = egui::TextEdit::load_state(ctx, id)?.cursor.char_range()?;
        Some(Self { anchor: range.secondary.index.0, head: range.primary.index.0 })
    }

    pub(crate) fn store(self, ctx: &egui::Context, id: egui::Id) {
        let range =
            CCursorRange { primary: CCursor::new(self.head), secondary: CCursor::new(self.anchor), h_pos: None };
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(range));
        state.store(ctx, id);
    }
}

impl From<Range<usize>> for Selection {
    #[inline]
    fn from(range: Range<usize>) -> Self {
        Self { anchor: range.start, head: range.end }
    }
}
