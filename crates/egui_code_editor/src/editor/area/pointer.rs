//! Clicks and drags on the text.
//!
//! | Pointer                          | Action                                                   |
//! | -------------------------------- | -------------------------------------------------------- |
//! | a press, and a drag from it      | the cursor goes there, and selects as far as the drag     |
//! | the second / third press         | selects the word / the line, and a drag more of them     |
//! | `Shift` + press                  | selects from where the selection started                 |
//! | the right button on the selection | nothing: the menu's Copy and Cut act on it              |
//! | the right button elsewhere       | the cursor goes there, as in VS Code                     |
//! | the middle button (X11, Wayland) | pastes what is selected there                            |

use egui::{
    Event, PointerButton, Pos2,
    text::CCursor,
    text_selection::text_cursor_state::{ccursor_next_word, ccursor_previous_word},
};

use super::AreaState;
use crate::{
    document::{Buffer, Editing},
    editor::{cursor::Selection, placed::Placed},
    text_pos::LinePos,
};

/// What a press selects, and a drag from it adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Unit {
    #[default]
    Char,
    Word,
    Line,
}

/// The last press of the left button.
#[derive(Debug, Default)]
pub(super) struct Press {
    /// When and where it was, to count the ones that follow at once.
    at: Option<(f64, Pos2)>,
    count: u32,
    /// What it selected, while the button is down: a drag selects from it.
    drag: Option<(Unit, Selection)>,
}

impl Press {
    /// Is the button down, so that a drag selects?
    pub(super) const fn is_down(&self) -> bool {
        self.drag.is_some()
    }

    /// Counts a press at `pos`: a double click selects a word on its second press.
    fn counted(&mut self, ui: &egui::Ui, pos: Pos2) -> Unit {
        let now = ui.input(|input| input.time);
        let options = ui.ctx().options(|options| options.input_options);
        let goes_on = self.at.is_some_and(|(at, from)| {
            now - at < options.max_double_click_delay && from.distance(pos) < options.max_click_dist
        });
        self.count = if goes_on { self.count.saturating_add(1) } else { 1 };
        self.at = Some((now, pos));
        match self.count % 3 {
            1 => Unit::Char,
            2 => Unit::Word,
            _ => Unit::Line,
        }
    }
}

/// Handles the pointer on the area `id`. Returns the selection it made, if it did.
pub(super) fn handle(
    ui: &egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    (response, placed): (&egui::Response, &Placed),
    state: &mut AreaState,
) -> Option<Selection> {
    if response.hovered() {
        ui.set_cursor_icon(egui::CursorIcon::Text);
        if !editing.is_read_only() {
            ui.output_mut(|output| output.mutable_text_under_cursor = true);
        }
    }
    if let Some(pasted) = middle_click(ui, editing, (response, placed)) {
        take_keyboard(ui, id);
        return Some(pasted);
    }

    let (primary, secondary, primary_down, shift) = ui.input(|input| {
        let pointer = &input.pointer;
        (
            pointer.button_pressed(PointerButton::Primary),
            pointer.button_pressed(PointerButton::Secondary),
            pointer.primary_down(),
            input.modifiers.shift,
        )
    });
    if !primary_down && !primary {
        state.press.drag = None;
    }
    let pos = response.interact_pointer_pos()?;
    let (buf, at) = (editing.buf(), placed.char_at(editing.buf(), pos));
    let current = Selection::load(ui.ctx(), id).map(|selection| selection.within(buf.len()));

    if response.hovered() && primary {
        let unit = state.press.counted(ui, pos);
        let from = match current {
            Some(current) if shift => Selection::one(current.anchor),
            _ => select(unit, buf, at),
        };
        state.press.drag = Some((unit, from));
        state.preedit = None;
        take_keyboard(ui, id);
        return Some(if shift { extend((unit, from), buf, at) } else { from });
    }
    if response.hovered() && secondary {
        take_keyboard(ui, id);
        return Some(current.filter(|current| current.covers(at)).unwrap_or_else(|| Selection::one(at)));
    }
    if primary_down {
        return state.press.drag.map(|drag| extend(drag, buf, at));
    }
    None
}

/// The keyboard is the area's now. What an input method was composing ends: the cursor leaves it.
fn take_keyboard(ui: &egui::Ui, id: egui::Id) {
    ui.memory_mut(|memory| {
        memory.request_focus(id);
        memory.interrupt_ime();
    });
}

/// Pastes what the middle button was pressed with, where it was.
fn middle_click(
    ui: &egui::Ui,
    editing: &mut Editing<'_>,
    (response, placed): (&egui::Response, &Placed),
) -> Option<Selection> {
    if !ui.is_enabled() || editing.is_read_only() || !response.contains_pointer() {
        return None;
    }
    let (pos, text) = ui.input(|input| {
        input.events.iter().find_map(|event| match event {
            Event::MiddleClickPaste { pos, text } => Some((*pos, text.clone())),
            _ => None,
        })
    })?;
    let pos = ui.ctx().layer_transform_from_global(ui.layer_id()).map_or(pos, |from_global| from_global * pos);

    let at = placed.char_at(editing.buf(), pos);
    editing.begin_step(at);
    let after = editing.replace(at..at, &text);
    editing.begin_step(after);
    ui.request_repaint(); // the lines are placed already: again, with it
    Some(Selection::one(after))
}

/// The char, the word or the line at `at`.
fn select(unit: Unit, buf: Buffer<'_>, at: usize) -> Selection {
    let LinePos { line, column } = buf.pos(at);
    match unit {
        Unit::Char => Selection::one(at),
        Unit::Word => {
            let (text, column) = (buf.line(line), CCursor::new(column));
            let char_of = |column| buf.char_of(LinePos { line, column });
            let start = char_of(ccursor_previous_word(text, column).index.0);
            (start..char_of(ccursor_next_word(text, column).index.0)).into()
        }
        Unit::Line => buf.line_chars(line).into(),
    }
}

/// The selection from what the press selected to the pointer at `at`, by whole units: what the press
/// selected stays in it, whichever way the drag goes.
fn extend((unit, from): (Unit, Selection), buf: Buffer<'_>, at: usize) -> Selection {
    let (from, to) = (from.range(), select(unit, buf, at).range());
    if at < from.start {
        Selection { anchor: from.end, head: to.start }
    } else if at > from.end || from.is_empty() {
        Selection { anchor: from.start, head: to.end }
    } else {
        from.into()
    }
}
