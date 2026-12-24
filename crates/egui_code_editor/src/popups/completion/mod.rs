//! Completion popup.
//!
//! # Lifecycle
//! ```text
//! typing a trigger char (Language::completion_triggers) or a word char, or Ctrl+Space
//!     -> refresh(): ask the language for candidates at the cursor; open if any
//! while open:
//!     ArrowUp/Down  -> move the selection
//!     Enter / Tab   -> accept: replace the typed word with the candidate
//!     Escape        -> close
//!     cursor leaves the line / no candidates -> close
//! ```
//!
//! Keys are consumed **before** the text area runs, otherwise Enter would insert a newline.

mod ui;

use crate::{
    document::Buffer,
    language::{CompletionList, Language},
    text_pos::LinePos,
};

#[derive(Debug, Default)]
pub(crate) struct CompletionPopup {
    /// `Some` while open.
    pub(crate) list: Option<CompletionList>,
    /// Line the list was computed for; moving to another line closes the popup.
    line: usize,
    /// Highlighted candidate.
    pub(crate) selected: usize,
    /// The candidate the list was last scrolled to (scroll again when `selected` moves).
    pub(crate) scrolled_to: Option<usize>,
}

/// Result of accepting a candidate.
pub(crate) struct Accepted {
    /// Char range that becomes [`Self::insert`].
    pub(crate) replace: std::ops::Range<usize>,
    pub(crate) insert: std::borrow::Cow<'static, str>,
    /// Char range to select afterwards (a placeholder, or an empty range after the insertion).
    pub(crate) select: std::ops::Range<usize>,
}

impl CompletionPopup {
    pub(crate) const fn is_open(&self) -> bool {
        self.list.is_some()
    }

    pub(crate) fn close(&mut self) {
        self.list = None;
    }

    /// Consumes the navigation keys while open. Returns `true` when the user accepted.
    /// Call before showing the text area.
    pub(crate) fn handle_keys(&mut self, ui: &egui::Ui) -> bool {
        let Some(len) = self.list.as_ref().map(|list| list.items.len()) else { return false };
        let consume = |key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));

        if consume(egui::Key::Escape) {
            self.close();
            return false;
        }
        if consume(egui::Key::ArrowDown) {
            self.selected = if self.selected.saturating_add(1) < len { self.selected.saturating_add(1) } else { 0 };
        }
        if consume(egui::Key::ArrowUp) {
            self.selected = self.selected.checked_sub(1).unwrap_or_else(|| len.saturating_sub(1));
        }
        consume(egui::Key::Enter) || consume(egui::Key::Tab)
    }

    /// Recomputes candidates at `cursor`. Opens/closes the popup accordingly.
    pub(crate) fn refresh(&mut self, language: &dyn Language, buf: Buffer<'_>, cursor: LinePos) {
        let list = language.complete(buf.line(cursor.line), cursor.column);

        if list.items.is_empty() {
            self.close();
        } else {
            self.selected = self.selected.min(list.items.len().saturating_sub(1));
            self.line = cursor.line;
            self.list = Some(list);
        }
    }

    /// Decides whether the edit made this frame should (re)open the popup.
    ///
    /// e.g., typing `.` after `PIE` opens it; typing while it is open refreshes (filters) it.
    pub(crate) fn on_text_changed(&mut self, ui: &egui::Ui, language: &dyn Language, buf: Buffer<'_>, cursor: LinePos) {
        let triggers = language.completion_triggers();
        let typed_trigger = ui.input(|i| {
            i.events.iter().any(|event| match event {
                egui::Event::Text(s) => {
                    s.chars().last().is_some_and(|c| triggers.contains(&c) || c.is_alphanumeric() || c == '_')
                }
                _ => false,
            })
        });

        if typed_trigger || self.is_open() {
            self.refresh(language, buf, cursor);
        }
    }

    /// Closes the popup when the cursor moved to another line.
    pub(crate) fn follow_cursor(&mut self, cursor: Option<LinePos>) {
        if self.is_open() && cursor.is_none_or(|c| c.line != self.line) {
            self.close();
        }
    }

    /// Closes the popup and tells what the selected candidate puts in.
    pub(crate) fn accept(&mut self, buf: Buffer<'_>) -> Option<Accepted> {
        let mut list = self.list.take()?;
        let line = self.line;
        let item = (self.selected < list.items.len()).then(|| list.items.swap_remove(self.selected))?;

        let char_of = |column| buf.char_of(LinePos { line, column });
        let replace = char_of(list.replace.start)..char_of(list.replace.end);
        let within = |at: usize| replace.start.saturating_add(at);
        let select = match &item.select {
            Some(select) => within(select.start)..within(select.end),
            None => within(item.insert.chars().count())..within(item.insert.chars().count()),
        };
        Some(Accepted { replace, insert: item.insert, select })
    }
}
