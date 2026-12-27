//! The text itself: a text area that lays out, draws and edits only the lines it has to.
//!
//! egui's `TextEdit` lays out its whole text and keeps a copy of it per undo step, which takes seconds
//! per key from some 10,000 lines on. This one is as `TextEdit` is for the user and for the host (its
//! id, its cursor state, its [`egui::Response`]), and as fast for 200,000 lines as for 100.
//!
//! ```text
//! input.rs    keys, clipboard, input method  ─edits─> Editing      before the text has its place:
//!   ↓                                                               its height is the edited text's
//! placed.rs   where each line is; those in view are laid out
//!   ↓
//! pointer.rs  clicks and drags -> the selection
//!   ↓
//! paint.rs    the frame, the lines, the selection, the cursor
//! ```

mod input;
mod paint;
mod pointer;
#[cfg(test)]
mod tests;

use std::ops::Range;

use super::{
    cursor::Selection,
    gutter::{Gutter, GutterPlace},
    layout::{LineCache, LineSource, Lines},
    placed::{Font, Placed, Stack},
};
use crate::{Diagnostic, Indent, InlineDiff, Language, document::Editing, search::Matcher};

/// What the text area keeps between frames, besides the selection (see [`Selection`]).
#[derive(Debug, Default)]
pub(crate) struct AreaState {
    /// How far right the cursor wants to be while it goes up and down over shorter lines.
    wanted_x: Option<f32>,
    /// What an input method is composing: it is in the text, and selected.
    preedit: Option<Preedit>,
    press: pointer::Press,
    /// When the cursor last moved, in seconds: it does not blink right after.
    moved_at: f64,
    /// The selection as the frame before had it.
    selection: Option<Selection>,
    /// The selection last told to the OS: X11's middle click pastes it.
    reported: Option<Range<usize>>,
    /// The frame that last asked for a scroll: see [`follow`].
    scrolled_at: Option<u64>,
    /// The cursor moved out of view while that scroll was under way.
    is_behind: bool,
    /// The lines in view last frame: how far `PageUp` goes.
    page: usize,
}

/// See [`AreaState::preedit`].
#[derive(Debug, Clone, Default)]
struct Preedit {
    /// The part being converted, in chars of what is composed. Empty: a cursor in it.
    active: Option<Range<usize>>,
}

/// How the text looks.
#[derive(Clone, Copy)]
pub(crate) struct Look<'a> {
    pub(crate) language: &'a dyn Language,
    pub(crate) diagnostics: &'a [Diagnostic],
    pub(crate) search: Option<&'a Matcher>,
    pub(crate) inline_diff: Option<&'a InlineDiff>,
    pub(crate) desired_rows: usize,
    /// Vim selections often span many lines: a lighter color keeps the text readable.
    pub(crate) dim_selection: bool,
    /// e.g., Vim Normal mode draws a block cursor instead.
    pub(crate) hide_text_cursor: bool,
    /// Room to leave left of the text.
    pub(crate) gutter: Gutter,
    /// See [`crate::CodeEditor::background`].
    pub(crate) background: egui::Color32,
}

/// How what is typed is taken.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Typing {
    /// What `Tab` puts in.
    pub(crate) indent: Indent,
    /// All of it belongs to the last undo step, as Vim's Insert mode has it.
    pub(crate) joins: bool,
}

/// What the text area did, and where it drew.
pub(crate) struct AreaOutput {
    pub(crate) response: egui::Response,
    pub(crate) placed: Placed,
    pub(crate) gutter: GutterPlace,
    /// The selection, while the area has the keyboard.
    pub(crate) selection: Option<Selection>,
    /// The keyboard, the clipboard or the input method changed the text.
    pub(crate) typed: bool,
}

/// Shows the text area `id` and handles its input. See the module docs.
pub(crate) fn show(
    ui: &mut egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    (state, cache): (&mut AreaState, &mut LineCache),
    (look, typing): (Look<'_>, Typing),
) -> AreaOutput {
    let font = Font::of(ui);
    let (revision, before) = (editing.buf().revision(), Selection::load(ui.ctx(), id));
    let mut selection = input::handle(ui, id, editing, (state, &font), typing);

    let stack = Stack::new(font, editing.buf().line_count(), look.inline_diff);
    let (gutter_left, rect) = allocate(ui, editing, &stack, look);
    // The text is neither drawn nor clicked under the line numbers.
    let whole_clip = ui.clip_rect();
    let gutter = look.gutter.place(gutter_left, whole_clip);
    ui.set_clip_rect(gutter.text_clip);
    let response = sense(ui, id, rect);

    let origin = rect.min + ui.spacing().button_padding;
    let visible = rect.intersect(ui.clip_rect());
    let placed = {
        let source = LineSource {
            buf: editing.buf(),
            language: look.language,
            diagnostics: look.diagnostics,
            search: look.search,
        };
        let mut lines = Lines::new(ui, &stack.font, source, cache);
        Placed::new(stack, origin, visible.y_range(), |line| lines.galley(ui, line))
    };

    if let Some(pointed) = pointer::handle(ui, id, editing, (&response, &placed), state) {
        pointed.store(ui.ctx(), id);
        selection = Some(pointed);
    }
    if ui.memory(|memory| memory.has_focus(id)) {
        selection = selection.or_else(|| Selection::load(ui.ctx(), id));
    }
    state.page = placed.view(visible.y_range()).lines;

    let typed = editing.buf().revision() != revision;
    let moved = typed || (before.is_some() && selection.is_some() && selection != before);
    follow(ui, editing, (&placed, visible), state, (selection, moved), look.gutter);

    paint::paint(ui, editing, (&response, &placed), look, (state, selection));
    report(ui, (&response, &placed), editing, state, selection);
    ui.set_clip_rect(whole_clip);
    AreaOutput { response, placed, gutter, selection, typed }
}

/// Takes the room for the text and its gutter. Returns the gutter's left edge and the rect of the text
/// area.
#[expect(clippy::cast_precision_loss, reason = "columns of a line, rows of a view")]
fn allocate(ui: &mut egui::Ui, editing: &Editing<'_>, stack: &Stack, look: Look<'_>) -> (f32, egui::Rect) {
    let margin = ui.spacing().button_padding * 2.0;
    // As VS Code's: the whole view takes a click, not only as many rows as the text has. In a scroll
    // area the height left is the view's; elsewhere it may be unbounded, and the rows decide.
    let fill = Some(ui.available_height()).filter(|height| height.is_finite()).unwrap_or_default();
    let desired = look.desired_rows as f32 * stack.font.row_height;
    let height = (stack.height().max(desired) + margin.y).max(fill);
    // (One more: the cursor after the last char.)
    let text_width = (editing.buf().columns().saturating_add(1) as f32).mul_add(stack.font.glyph_width, margin.x);

    let allocated = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let gutter_left = ui.cursor().left();
        ui.add_space(look.gutter.width());
        let width = ui.available_width().max(text_width);
        (gutter_left, ui.allocate_space(egui::vec2(width, height)).1)
    });
    allocated.inner
}

/// The area takes clicks and drags, those of a finger only once it has the keyboard: before, they
/// scroll.
fn sense(ui: &egui::Ui, id: egui::Id, rect: egui::Rect) -> egui::Response {
    let drags = ui.input(|input| !input.has_touch_screen()) || ui.memory(|memory| memory.has_focus(id));
    let sense = if drags { egui::Sense::click_and_drag() } else { egui::Sense::click() };
    let mut response = ui.interact(rect, id, sense);
    // `Space` and `Enter` are typed, they click nothing.
    response.flags.remove(egui::response::Flags::FAKE_PRIMARY_CLICKED);
    response
}

/// Scrolls to the cursor when the area `moved` it: for a key to where it is, for a drag as far as the
/// pointer is out of `visible`. (A click is in view already, and what others move, they scroll to.)
///
/// A scroll shows two frames later. In the frame between, the text is drawn where it was, but egui
/// would add how far it is from there to where it goes: a jump far down would go twice as far. So that
/// frame asks for nothing, and the next one catches up.
fn follow(
    ui: &egui::Ui,
    editing: &Editing<'_>,
    (placed, visible): (&Placed, egui::Rect),
    state: &mut AreaState,
    (selection, moved): (Option<Selection>, bool),
    gutter: Gutter,
) {
    let Some(selection) = selection else { return };
    if state.selection.replace(selection) != Some(selection) {
        state.moved_at = ui.input(|input| input.time);
    }
    let is_dragged = state.press.is_down();
    let is_out = || {
        let pointer = ui.input(|input| input.pointer.latest_pos());
        pointer.is_some_and(|pos| !visible.y_range().contains(pos.y))
    };
    let frame = ui.ctx().cumulative_frame_nr();
    let is_under_way = state.scrolled_at.is_some_and(|at| frame.saturating_sub(at) == 1);
    let wants_scroll = if is_dragged { is_out() } else { moved || state.is_behind };
    state.is_behind = wants_scroll && is_under_way;
    if state.is_behind {
        ui.request_repaint();
    } else if wants_scroll {
        state.scrolled_at = Some(frame);
        let cursor = placed.char_rect(editing.buf(), selection.head).expand(1.5);
        let target = super::decorations::beside_numbers(cursor, gutter);
        ui.scroll_to_rect_animation(target, None, super::decorations::instant());
    }
    if is_dragged {
        ui.request_repaint(); // the pointer may rest: the text goes on under it
    }
}

/// Tells the OS what is selected and a screen reader what is there.
fn report(
    ui: &egui::Ui,
    (response, placed): (&egui::Response, &Placed),
    editing: &Editing<'_>,
    state: &mut AreaState,
    selection: Option<Selection>,
) {
    let selected = selection.map(Selection::range).filter(|range| !range.is_empty());
    // Once it has settled, e.g. after a drag.
    if selected != state.reported && !ui.input(|input| input.pointer.any_down()) {
        state.reported.clone_from(&selected);
        if let Some(range) = selected {
            let text = editing.buf().slice(range).to_owned();
            ui.ctx().send_cmd(egui::OutputCommand::TextSelectionSettled(text));
        }
    }

    response.widget_info(|| {
        let shown: Vec<&str> = placed.visible().map(|line| editing.buf().line(line)).collect();
        let shown = shown.join("\n");
        egui::WidgetInfo::text_edit(ui.is_enabled(), &shown, &shown, "")
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_role(egui::accesskit::Role::MultilineTextInput);
        if editing.is_read_only() {
            node.set_read_only();
        } else {
            node.add_action(egui::accesskit::Action::SetValue);
            node.add_action(egui::accesskit::Action::ReplaceSelectedText);
        }
    });
}
