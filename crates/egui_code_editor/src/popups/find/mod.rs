//! Find bar and "go to line" for [`Keymap::Normal`](crate::Keymap::Normal) (VS Code keys).
//! Vim has its own `/`, `n`, `N`, `*` and `:<line>` (see `keymap::vim::prompt`).
//!
//! ```text
//!                               ┌───────────────────────────────────────┐
//!                               │ ˅ [animmotion        ] .* 2/5  ↑ ↓ ✖ │  <- top right of the editor
//!                               │   [walk              ] (R) (R*)       │  <- with `Ctrl+H` / `˃`
//!                               └───────────────────────────────────────┘
//! ```
//!
//! | Key                       | Action                                            |
//! | ------------------------- | ------------------------------------------------- |
//! | `Ctrl+F`                  | Find (pre-filled with the selection)              |
//! | `Enter` / `Shift+Enter`   | Next / previous match (in the find field)         |
//! | `F3` / `Shift+F3`         | Next / previous match (anywhere)                  |
//! | `Ctrl+F3`                 | Find the word under the cursor                    |
//! | `Ctrl+H`                  | Find and replace                                  |
//! | `Enter` (replace field)   | Replace the current match, select the next        |
//! | `Ctrl+Alt+Enter`          | Replace all (in the replace field)                |
//! | `Ctrl+G`                  | Go to line                                        |
//! | `Esc`                     | Close                                             |
//!
//! Matching: text, or a regex with `.*` on; smartcase (see [`crate::search`]). A regex's
//! replacement may name its groups (`$1`).

mod ui;

use std::ops::Range;

use egui::{Key, Modifiers};

use crate::{
    Keymap,
    document::{Buffer, Editing},
    editor::cursor::{selection, show_selection},
    search::{Matcher, is_word, next_match},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Find,
    GotoLine,
}

/// State of the bar (one per document).
#[derive(Debug, Default)]
pub(crate) struct FindBar {
    /// `Some` while the bar is shown.
    pub(crate) open: Option<Kind>,
    pub(crate) query: String,
    pub(crate) line: String,
    /// Focus the input field on the next draw.
    pub(crate) focus_field: bool,
    /// Char index the incremental search starts from (the cursor when the bar opened).
    pub(crate) origin: usize,
    /// The match selected last.
    pub(crate) current: Option<Range<usize>>,
    /// `.*`: the query is a regex (as VS Code's toggle). Off: text.
    pub(crate) regex: bool,
    /// The replace field is shown (`Ctrl+H`, or `˃` beside the query).
    pub(crate) replacing: bool,
    pub(crate) replacement: String,
}

impl FindBar {
    /// The query as [`Self::regex`] says to read it.
    pub(crate) fn matcher(&self) -> Option<Matcher> {
        Matcher::with_options(&self.query, false, self.regex)
    }

    /// The matches to highlight while the find bar is open.
    pub(crate) fn highlight(&self) -> Option<Matcher> {
        (self.open == Some(Kind::Find)).then(|| self.matcher()).flatten()
    }

    /// Opens the find bar, pre-filled with a one-line selection like VS Code.
    pub(crate) fn open_find(&mut self, ctx: &egui::Context, id: egui::Id, buf: Buffer<'_>) {
        let selection = selection(ctx, id);
        if let Some(range) = selection.clone().filter(|r| !r.is_empty()) {
            let selected = buf.slice(range);
            if !selected.contains('\n') {
                selected.clone_into(&mut self.query);
            }
        }
        self.open_as(Kind::Find, selection.as_ref());
    }

    pub(crate) fn open_go_to_line(&mut self, ctx: &egui::Context, id: egui::Id) {
        self.line.clear();
        self.open_as(Kind::GotoLine, selection(ctx, id).as_ref());
    }

    /// Global keys. Call before the text area. `editor_focus`: the editor has the keyboard.
    ///
    /// Only for [`Keymap::Normal`]: Vim uses these keys itself (e.g., `Ctrl+F` = page down).
    ///
    /// With `requests` (see [`crate::CodeEditor::requests`]) `Ctrl+F` / `Ctrl+G` are the host's: what it
    /// asked for. `F3` and its variants stay the find bar's.
    pub(crate) fn handle_keys(
        &mut self,
        keymap: Keymap,
        ui: &egui::Ui,
        id: egui::Id,
        buf: Buffer<'_>,
        (editor_focus, requests): (bool, Option<&[crate::EditorRequest]>),
    ) {
        if keymap != Keymap::Normal {
            self.open = None; // e.g., switched to Vim while the bar was open
            return;
        }
        if !editor_focus && self.open.is_none() {
            return;
        }
        // NOTE: `consume_key` ignores extra Shift/Alt: the Shift variant must be tried first.
        let own = requests.is_none();
        let (find, replace, goto, word, prev, next, escape) = ui.input_mut(|i| {
            (
                if own {
                    i.consume_key(Modifiers::COMMAND, Key::F)
                } else {
                    crate::request::asked(requests, crate::EditorRequest::Find)
                },
                if own {
                    i.consume_key(Modifiers::COMMAND, Key::H)
                } else {
                    crate::request::asked(requests, crate::EditorRequest::Replace)
                },
                if own {
                    i.consume_key(Modifiers::COMMAND, Key::G)
                } else {
                    crate::request::asked(requests, crate::EditorRequest::GoToLine)
                },
                i.consume_key(Modifiers::COMMAND, Key::F3),
                i.consume_key(Modifiers::SHIFT, Key::F3),
                i.consume_key(Modifiers::NONE, Key::F3),
                // egui drops the editor focus on `Esc` itself; just close the bar.
                editor_focus && i.key_pressed(Key::Escape),
            )
        });
        let selection = selection(ui.ctx(), id);

        if find || replace {
            self.open_find(ui.ctx(), id, buf);
            self.replacing |= replace; // `Ctrl+F` keeps it as it was, as VS Code's
        }
        if goto {
            self.open_go_to_line(ui.ctx(), id);
        }
        if word && let Some(at) = selection.as_ref().map(|r| r.start) {
            if let Some(word) = word_at(buf, at) {
                word.clone_into(&mut self.query);
                self.open_as(Kind::Find, selection.as_ref());
                self.focus_field = false; // keep typing in the editor
                self.jump(ui.ctx(), id, buf, true);
            }
        }
        if next || prev {
            self.jump(ui.ctx(), id, buf, next);
        }
        if escape {
            self.open = None;
        }
    }

    pub(crate) fn open_as(&mut self, kind: Kind, selection: Option<&Range<usize>>) {
        self.open = Some(kind);
        self.focus_field = true;
        self.origin = selection.map_or(0, |r| r.start);
    }

    /// While typing: select the first match at or after where the search started.
    pub(crate) fn select_from_origin(&mut self, ctx: &egui::Context, id: egui::Id, buf: Buffer<'_>) {
        let Some(matcher) = self.matcher() else { return };
        self.select_at(ctx, id, &buf.matches(&matcher), self.origin);
    }

    /// Selects the first of `matches` at or after the char `at`, else the first of all. Returns whether
    /// there is any.
    fn select_at(&mut self, ctx: &egui::Context, id: egui::Id, matches: &[Range<usize>], at: usize) -> bool {
        let next = matches.partition_point(|found| found.start < at);
        let found = matches.get(next).or_else(|| matches.first()).cloned();
        found.map(|range| self.select(ctx, id, range)).is_some()
    }

    /// Selects the next (`forward`) or previous match, wrapping around. It starts from the
    /// current match, or from the cursor once the user moved it.
    pub(crate) fn jump(&mut self, ctx: &egui::Context, id: egui::Id, buf: Buffer<'_>, forward: bool) {
        let Some(matcher) = self.matcher() else { return };
        let matches = buf.matches(&matcher);
        let from = self.current_in(ctx, id, &matches).or_else(|| selection(ctx, id)).map_or(0, |r| r.start);
        if let Some(range) = next_match(&matches, from, forward) {
            self.select(ctx, id, range);
        }
    }

    /// Selects `range` in the editor and scrolls it into view, **without** taking the focus (the user
    /// keeps typing in the find field).
    pub(crate) fn select(&mut self, ctx: &egui::Context, id: egui::Id, range: Range<usize>) {
        show_selection(ctx, id, range.clone());
        self.current = Some(range);
    }

    /// Replaces the current match and selects the next one; without a current match, only selects
    /// the next one (as VS Code's first `Replace`).
    pub(crate) fn replace_current(&mut self, ctx: &egui::Context, id: egui::Id, editing: &mut Editing<'_>) {
        let Some(matcher) = self.matcher() else { return };
        let buf = editing.buf();
        let Some(current) = self.current_in(ctx, id, &buf.matches(&matcher)) else {
            self.jump(ctx, id, buf, true);
            return;
        };
        let Some(with) = matcher.replacement(buf.text, buf.byte_of(current.start), &self.replacement) else { return };

        editing.begin_step(current.end);
        let end = editing.replace(current, &with);
        editing.begin_step(end);
        // The next one after what was put in (which may match itself, e.g. `a` -> `aa`).
        let matches = editing.buf().matches(&matcher);
        if !self.select_at(ctx, id, &matches, end) {
            show_selection(ctx, id, end..end);
            self.current = None;
        }
    }

    /// Replaces every match, as one undo step.
    pub(crate) fn replace_all(&mut self, ctx: &egui::Context, id: egui::Id, editing: &mut Editing<'_>) {
        let Some(matcher) = self.matcher() else { return };
        let (replaced, count) = matcher.replace_all(editing.buf().text, &self.replacement);
        if count == 0 {
            return;
        }
        let at = selection(ctx, id).map_or(0, |range| range.start);
        editing.set_text(&replaced, at);
        // Where the cursor was, within the new text.
        let at = at.min(editing.buf().len());
        show_selection(ctx, id, at..at);
        self.current = None;
    }

    /// [`Self::current`] while it is still valid: the cursor is at its end (not moved by the user) and
    /// it is one of `matches`, the query's in the text.
    pub(crate) fn current_in(
        &self,
        ctx: &egui::Context,
        id: egui::Id,
        matches: &[Range<usize>],
    ) -> Option<Range<usize>> {
        let current = self.current.clone()?;
        let cursor = selection(ctx, id)?;
        let is_match = || {
            let at = matches.partition_point(|found| found.start < current.start);
            matches.get(at) == Some(&current)
        };
        (cursor.end == current.end && is_match()).then_some(current)
    }
}

/// The word (`[A-Za-z0-9_]+`, Unicode letters too) at or right before the char `at`.
fn word_at(buf: Buffer<'_>, at: usize) -> Option<&str> {
    let line = buf.line(buf.line_of(at));
    let column = buf.pos(at).column;
    let byte = line.char_indices().nth(column).map_or(line.len(), |(byte, _)| byte);
    let (before, after) = line.split_at(byte);
    let start = before.trim_end_matches(is_word).len();
    let end = line.len().saturating_sub(after.trim_start_matches(is_word).len());
    line.get(start..end).filter(|word| !word.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_both_ways() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("editor");
        let editing = Editing::of("ab x ab x ab");
        let mut bar = FindBar { query: "ab".to_string(), ..Default::default() };

        bar.select(&ctx, id, 5..7); // 2nd match
        bar.jump(&ctx, id, editing.buf(), true);
        assert_eq!(bar.current, Some(10..12));
        bar.jump(&ctx, id, editing.buf(), false);
        assert_eq!(bar.current, Some(5..7));
        bar.jump(&ctx, id, editing.buf(), false);
        assert_eq!(bar.current, Some(0..2));

        show_selection(&ctx, id, 9..9);
        bar.jump(&ctx, id, editing.buf(), false);
        assert_eq!(bar.current, Some(5..7), "from the cursor once it was moved");
    }

    /// `Replace`: the first press selects a match, then each replaces it and selects the next;
    /// `All` replaces the rest. Each is an undo step.
    #[test]
    fn replace_one_then_all() {
        let ctx = egui::Context::default();
        let id = egui::Id::unique("editor");
        let mut editing = Editing::of("ab x ab x ab");
        let mut bar = FindBar { query: "ab".to_owned(), replacement: "c".to_owned(), ..Default::default() };
        show_selection(&ctx, id, 0..0);

        bar.replace_current(&ctx, id, &mut editing);
        assert!(!editing.is_changed(), "selects first");
        assert_eq!(bar.current, Some(5..7));
        bar.replace_current(&ctx, id, &mut editing);
        assert_eq!(editing.buf().text, "ab x c x ab");
        assert_eq!(bar.current, Some(9..11), "the next one, after what was put in");

        bar.replace_all(&ctx, id, &mut editing);
        assert_eq!(editing.buf().text, "c x c x c");
        editing.undo();
        assert_eq!(editing.buf().text, "ab x c x ab");
        editing.undo();
        assert_eq!(editing.buf().text, "ab x ab x ab");
    }

    #[test]
    fn word_under_cursor() {
        let editing = Editing::of("0.5 animmotion 1");
        assert_eq!(word_at(editing.buf(), 6), Some("animmotion"));
        assert_eq!(word_at(editing.buf(), 14), Some("animmotion")); // right after the word
        assert_eq!(word_at(editing.buf(), 3), Some("5"));
        assert_eq!(word_at(editing.buf(), 1), Some("0"));
    }
}
