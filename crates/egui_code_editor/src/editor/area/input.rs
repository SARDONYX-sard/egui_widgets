//! The keyboard, the clipboard and the input method.
//!
//! The keys are those of egui's `TextEdit`, plus the pages:
//!
//! | Key                                     | Action                                       |
//! | --------------------------------------- | -------------------------------------------- |
//! | arrows, `Home`, `End`                   | move, with `Shift` selecting                 |
//! | `PageUp`, `PageDown`                    | a view up or down                            |
//! | `Ctrl` (macOS `Alt`) + left / right     | by words                                     |
//! | `Ctrl+Home` / `Ctrl+End`, `Cmd+↑` / `↓` | the start / the end of the text              |
//! | `Ctrl+A`                                | select all                                   |
//! | `Backspace`, `Delete`                   | with `Ctrl` (macOS `Alt`) a word             |
//! | `Ctrl+H` `W` `U` `K`                    | delete a char, a word, to the line's start, end |
//! | `Tab`, `Shift+Tab`                      | indent, outdent                              |
//! | `Ctrl+Z`, `Ctrl+Y` / `Ctrl+Shift+Z`     | undo, redo                                   |
//! | macOS `Ctrl+A` `E` `P` `N` `B` `F`      | as Emacs: line start, end, up, down, back, forward |
//!
//! # Input method
//! What is being composed is put in the text and selected ([`super::Preedit`]): the next step of the
//! composition replaces it, a commit too. The window (or an own one, as a game's overlay has) sends it
//! as [`egui::ImeEvent`], and reads where the cursor is from [`egui::PlatformOutput::ime`]
//! (see `paint.rs`).

use std::ops::Range;

use egui::{
    Event, ImeEvent, Key, Modifiers,
    accesskit::{Action, ActionData, ActionRequest},
    os::OperatingSystem,
    text::CCursor,
    text_selection::text_cursor_state::{ccursor_next_word, ccursor_previous_word},
};

use super::{AreaState, Preedit, Typing};
use crate::{
    Indent,
    document::{Buffer, Editing},
    editor::{cursor::Selection, placed::Font},
    text_pos::LinePos,
};

/// Handles the events of this frame for the area `id`. Returns the selection after them, if the area has
/// the keyboard (or was given a text by a screen reader).
pub(super) fn handle(
    ui: &egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    (state, font): (&mut AreaState, &Font),
    typing: Typing,
) -> Option<Selection> {
    let stored = Selection::load(ui.ctx(), id);
    let has_focus = ui.memory(|memory| memory.has_focus(id));
    if !has_focus && state.preedit.take().is_some() {
        // What was composed stays, as a text like any other.
        if let Some(selection) = stored {
            Selection::one(selection.head).store(ui.ctx(), id);
        }
    }
    let value = (ui.is_enabled() && !editing.is_read_only()).then(|| asked_value(ui, id)).flatten();
    if !has_focus && value.is_none() {
        return None;
    }

    let len = editing.buf().len();
    if stored != state.selection {
        state.wanted_x = None; // moved by something else: a click, the keymap, the host
    }
    let mut input = Input {
        selection: stored.unwrap_or(Selection::one(len)).within(len),
        os: ui.os(),
        now: ui.input(|input| input.time),
        editing,
        state,
        font,
        typing,
    };
    if let Some(value) = value {
        input.editing.set_text(&value, input.selection.head);
        input.selection = Selection::one(input.editing.buf().len());
    }
    if has_focus {
        let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, tab: true, escape: false };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        for event in ui.input(|input| input.filtered_events(&filter)) {
            input.event(ui, id, &event);
        }
    }

    let selection = input.selection;
    selection.store(ui.ctx(), id);
    Some(selection)
}

/// The text of the last [`Action::SetValue`] request for the area, if any: a screen reader sets it
/// without giving the area the keyboard.
fn asked_value(ui: &egui::Ui, id: egui::Id) -> Option<String> {
    ui.input(|input| {
        let requests = input.accesskit_action_requests(id, Action::SetValue);
        let values = requests.filter_map(|request| match &request.data {
            Some(ActionData::Value(value)) => Some(value.to_string()),
            _ => None,
        });
        values.last()
    })
}

/// Which undo step an edit belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The last one, if it goes on with what was typed last.
    Typing,
    /// One of its own: e.g. a paste.
    Own,
    /// The last one: e.g. the next step of a composition.
    Last,
}

struct Input<'a, 't> {
    editing: &'a mut Editing<'t>,
    state: &'a mut AreaState,
    font: &'a Font,
    typing: Typing,
    selection: Selection,
    os: OperatingSystem,
    /// Seconds.
    now: f64,
}

impl Input<'_, '_> {
    fn event(&mut self, ui: &egui::Ui, id: egui::Id, event: &Event) {
        match event {
            Event::Copy => self.copy(ui),
            Event::Cut => {
                self.copy(ui);
                self.replace_selected("", Step::Own);
            }
            Event::Paste(text) if !text.is_empty() => self.replace_selected(text, Step::Own),
            // Newlines are `Key::Enter`.
            Event::Text(text) if !matches!(text.as_str(), "" | "\n" | "\r") => {
                self.replace_selected(text, Step::Typing);
            }
            Event::Key { key, pressed: true, modifiers, .. } => {
                if !self.moved(*key, *modifiers) {
                    self.edit_key(*key, *modifiers);
                }
            }
            Event::Ime(event) => self.compose(event),
            Event::AccessKitActionRequest(ActionRequest {
                action: Action::ReplaceSelectedText,
                target_node,
                data: Some(ActionData::Value(text)),
                ..
            }) if *target_node == id.accesskit_id() => self.replace_selected(text, Step::Own),
            _ => {}
        }
    }

    fn copy(&self, ui: &egui::Ui) {
        if !self.selection.is_empty() {
            ui.copy_text(self.editing.buf().slice(self.selection.range()).to_owned());
        }
    }

    // ── Moving ───────────────────────────────────────────────────────────────

    /// Moves the cursor if `key` does. Returns whether it is such a key.
    fn moved(&mut self, key: Key, modifiers: Modifiers) -> bool {
        let emacs = self.os == OperatingSystem::Mac && modifiers.ctrl && !modifiers.shift;
        if key == Key::A && modifiers.command {
            self.selection = (0..self.editing.buf().len()).into();
            return true;
        }
        let (key, modifiers) = match (emacs, key) {
            (false, _) => (key, modifiers),
            (true, Key::A) => (Key::Home, Modifiers::NONE),
            (true, Key::E) => (Key::End, Modifiers::NONE),
            (true, Key::P) => (Key::ArrowUp, Modifiers::NONE),
            (true, Key::N) => (Key::ArrowDown, Modifiers::NONE),
            (true, Key::B) => (Key::ArrowLeft, Modifiers::NONE),
            (true, Key::F) => (Key::ArrowRight, Modifiers::NONE),
            (true, _) => (key, modifiers),
        };

        let Some((head, wanted_x)) = self.target(key, modifiers) else { return false };
        self.state.wanted_x = wanted_x;
        self.selection = Selection { anchor: if modifiers.shift { self.selection.anchor } else { head }, head };
        self.state.preedit = None;
        true
    }

    /// Where `key` moves the cursor to, and how far right it wants to be from there on.
    fn target(&self, key: Key, modifiers: Modifiers) -> Option<(usize, Option<f32>)> {
        let buf = self.editing.buf();
        let head = self.selection.head;
        let line = buf.line_chars(buf.line_of(head));
        let by_word = modifiers.alt || modifiers.ctrl; // alt on macOS, ctrl elsewhere
        let to = match key {
            Key::ArrowLeft if modifiers.is_none() && !self.selection.is_empty() => self.selection.range().start,
            Key::ArrowRight if modifiers.is_none() && !self.selection.is_empty() => self.selection.range().end,
            Key::ArrowLeft if by_word => word_before(buf, head),
            Key::ArrowRight if by_word => word_after(buf, head),
            Key::ArrowLeft if modifiers.mac_cmd => line.start,
            Key::ArrowRight if modifiers.mac_cmd => line.end,
            Key::ArrowLeft => head.saturating_sub(1),
            Key::ArrowRight => head.saturating_add(1).min(buf.len()),
            Key::ArrowUp if modifiers.command => 0,
            Key::ArrowDown if modifiers.command => buf.len(),
            Key::ArrowUp => return Some(self.lines_away(1, false)),
            Key::ArrowDown => return Some(self.lines_away(1, true)),
            Key::PageUp if modifiers.is_none() || modifiers.shift_only() => {
                return Some(self.lines_away(self.state.page.max(1), false));
            }
            Key::PageDown if modifiers.is_none() || modifiers.shift_only() => {
                return Some(self.lines_away(self.state.page.max(1), true));
            }
            Key::Home if modifiers.ctrl => 0,
            Key::End if modifiers.ctrl => buf.len(),
            Key::Home => line.start,
            Key::End => line.end,
            _ => return None,
        };
        Some((to, None))
    }

    /// `lines` up or down, as far right as the cursor was: past the first or the last line, the start or
    /// the end of the text.
    fn lines_away(&self, lines: usize, down: bool) -> (usize, Option<f32>) {
        let buf = self.editing.buf();
        let LinePos { line, column } = buf.pos(self.selection.head);
        let last = buf.line_count().saturating_sub(1);
        if line == if down { last } else { 0 } {
            return (if down { buf.len() } else { 0 }, None);
        }
        let to = if down { line.saturating_add(lines).min(last) } else { line.saturating_sub(lines) };
        let x = self.state.wanted_x.unwrap_or_else(|| self.font.x_of(buf.line(line), column));
        (buf.char_of(LinePos { line: to, column: self.font.column_at(buf.line(to), x) }), Some(x))
    }

    // ── Editing ──────────────────────────────────────────────────────────────

    fn edit_key(&mut self, key: Key, modifiers: Modifiers) {
        let shift_only = modifiers.is_none() || modifiers.shift_only();
        match key {
            Key::Enter if shift_only => self.replace_selected("\n", Step::Own),
            Key::Tab if modifiers.shift => self.outdent(),
            Key::Tab if modifiers.is_none() => match self.typing.indent {
                Indent::Tab(_) => self.replace_selected("\t", Step::Typing),
                Indent::Spaces(width) => self.replace_selected(&" ".repeat(width), Step::Typing),
            },
            Key::Z if modifiers.command && !modifiers.shift => {
                let head = self.editing.undo();
                self.go_back(head);
            }
            Key::Z | Key::Y if modifiers.command => {
                let head = self.editing.redo();
                self.go_back(head);
            }
            _ => {
                if let Some(deleted) = self.deleted_by(key, modifiers) {
                    self.replace(deleted, "", Step::Typing);
                }
            }
        }
    }

    /// The cursor after an undo or a redo.
    fn go_back(&mut self, head: Option<usize>) {
        if let Some(head) = head {
            self.selection = Selection::one(head);
            self.state.wanted_x = None;
        }
    }

    /// The chars `key` deletes, if it does.
    fn deleted_by(&self, key: Key, modifiers: Modifiers) -> Option<Range<usize>> {
        let buf = self.editing.buf();
        let Range { start, end } = self.selection.range();
        let line = buf.line_chars(buf.line_of(start)).start..buf.line_chars(buf.line_of(end)).end;
        let char_before = start.saturating_sub(1)..end;
        let char_after = start..end.saturating_add(1).min(buf.len());
        let by_word = modifiers.alt || modifiers.ctrl; // alt on macOS, ctrl elsewhere
        let selected = !self.selection.is_empty();

        // To the line's start or end; there already, the line is joined with the next one.
        let to_line_start = if line.start == end { char_before.clone() } else { line.start..end };
        let to_line_end = if line.end == start { char_after.clone() } else { start..line.end };
        Some(match key {
            Key::Backspace if modifiers.mac_cmd => to_line_start,
            Key::U if modifiers.ctrl => to_line_start,
            Key::Delete if modifiers.shift && self.os == OperatingSystem::Windows => return None, // a cut
            Key::Delete if modifiers.mac_cmd => to_line_end,
            Key::K if modifiers.ctrl => to_line_end,
            Key::Backspace | Key::Delete if selected => start..end,
            Key::H | Key::W if modifiers.ctrl && selected => start..end,
            Key::Backspace if by_word => word_before(buf, start)..end,
            Key::W if modifiers.ctrl => word_before(buf, start)..end,
            Key::Delete if by_word => start..word_after(buf, end),
            Key::Backspace => char_before,
            Key::H if modifiers.ctrl => char_before,
            Key::Delete => char_after,
            _ => return None,
        })
    }

    /// `Shift+Tab`: takes one level of indentation off the cursor's line.
    fn outdent(&mut self) {
        let buf = self.editing.buf();
        let line = buf.line_of(self.selection.head);
        let (text, start) = (buf.line(line), buf.line_chars(line).start);
        let width = match self.typing.indent {
            Indent::Tab(width) | Indent::Spaces(width) => width,
        };
        let spaces = text.chars().take(width).take_while(|c| *c == ' ').count();
        let removed = if text.starts_with('\t') { 1 } else { spaces };
        if removed == 0 || self.editing.is_read_only() {
            return;
        }

        let Selection { anchor, head } = self.selection;
        self.replace(start..start.saturating_add(removed), "", Step::Own);
        let moved = |at: usize| if at > start { at.saturating_sub(removed).max(start) } else { at };
        self.selection = Selection { anchor: moved(anchor), head: moved(head) };
    }

    fn replace_selected(&mut self, with: &str, step: Step) {
        self.replace(self.selection.range(), with, step);
    }

    /// Replaces the chars `range` by `with`; the cursor goes right after it.
    fn replace(&mut self, range: Range<usize>, with: &str, step: Step) {
        if self.editing.is_read_only() || (range.is_empty() && with.is_empty()) {
            return;
        }
        let head = self.selection.head;
        match step {
            _ if self.typing.joins => {}
            Step::Typing => self.editing.begin_typing(&range, head, self.now),
            Step::Own => self.editing.begin_step(head),
            Step::Last => {}
        }
        let after = self.editing.replace(range, with);
        if step == Step::Own && !self.typing.joins {
            self.editing.begin_step(after);
        }
        self.selection = Selection::one(after);
        (self.state.wanted_x, self.state.preedit) = (None, None);
    }

    // ── Input method ─────────────────────────────────────────────────────────

    /// A step of the composition: see the module docs.
    fn compose(&mut self, event: &ImeEvent) {
        let composing = self.state.preedit.is_some();
        // The first step replaces what is selected, the others what was composed so far.
        let step = if composing { Step::Last } else { Step::Typing };
        match event {
            // Some windows send these with nothing being composed: what is selected stays then.
            ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text) if text.is_empty() && !composing => {}
            ImeEvent::Preedit { text, .. } | ImeEvent::Commit(text) if text == "\n" || text == "\r" => {}
            ImeEvent::Preedit { text, active_range_chars } => {
                let start = self.selection.range().start;
                self.replace_selected(text, step);
                if !text.is_empty() && !self.editing.is_read_only() {
                    self.selection.anchor = start;
                    self.state.preedit = Some(Preedit { active: active_range_chars.clone() });
                }
            }
            ImeEvent::Commit(text) => self.replace_selected(text, step),
            ImeEvent::DeleteSurrounding { before_chars, after_chars } => {
                self.delete_around(*before_chars, *after_chars);
            }
            #[expect(deprecated, reason = "sent by older windows: nothing to do")]
            ImeEvent::Enabled | ImeEvent::Disabled => {}
        }
    }

    /// Deletes that many chars before and after the selection, which stays.
    fn delete_around(&mut self, before: usize, after: usize) {
        let len = self.editing.buf().len();
        let (Selection { anchor, head }, preedit) = (self.selection, self.state.preedit.clone());
        let Range { start, end } = self.selection.range();
        self.replace(end..end.saturating_add(after).min(len), "", Step::Last);
        let before = before.min(start);
        self.replace(start.saturating_sub(before)..start, "", Step::Last);
        if !self.editing.is_read_only() {
            self.selection = Selection { anchor: anchor.saturating_sub(before), head: head.saturating_sub(before) };
            self.state.preedit = preedit;
        }
    }
}

/// The start of the word before `at`: on the line before, from a line's start.
fn word_before(buf: Buffer<'_>, at: usize) -> usize {
    let LinePos { line, column } = buf.pos(at);
    let (line, column) = match line.checked_sub(1) {
        Some(above) if column == 0 => (above, buf.line_chars(above).len()),
        _ => (line, column),
    };
    let to = ccursor_previous_word(buf.line(line), CCursor::new(column)).index.0;
    buf.char_of(LinePos { line, column: to })
}

/// The end of the word after `at`: on the next line, from a line's end.
fn word_after(buf: Buffer<'_>, at: usize) -> usize {
    let LinePos { line, column } = buf.pos(at);
    let next = line.saturating_add(1);
    let at_end = column >= buf.line_chars(line).len() && next < buf.line_count();
    let (line, column) = if at_end { (next, 0) } else { (line, column) };
    let to = ccursor_next_word(buf.line(line), CCursor::new(column)).index.0;
    buf.char_of(LinePos { line, column: to })
}
