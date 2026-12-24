//! Draws the text, what is selected in it, and the cursor.

use egui::{
    Rect,
    text::{CCursor, CCursorRange},
    text_selection::visuals::{paint_text_cursor, paint_text_selection},
};

use super::{AreaState, Look, Preedit};
use crate::{
    document::{Buffer, Editing},
    editor::{cursor::Selection, placed::Placed},
};

pub(super) fn paint(
    ui: &egui::Ui,
    editing: &Editing<'_>,
    (response, placed): (&egui::Response, &Placed),
    look: Look<'_>,
    (state, selection): (&AreaState, Option<Selection>),
) {
    if !ui.is_rect_visible(response.rect) {
        return;
    }
    let (buf, selection) = (editing.buf(), selection.filter(|_| response.has_focus()));
    paint_frame(ui, response, look);
    // An own painter: a cursor at the edge is not cut off.
    let painter = ui.painter_at(response.rect.shrink2(ui.spacing().button_padding).expand(2.0));
    // (What is composed is underlined instead.)
    let selected = selection.filter(|selection| !selection.is_empty() && state.preedit.is_none());
    paint_lines(ui, &painter, (buf, placed), look, selected);

    let Some(selection) = selection else { return };
    let cursor = placed.char_rect(buf, selection.head).expand(1.5);
    match &state.preedit {
        Some(preedit) => paint_preedit(ui, &painter, (buf, placed), (preedit, selection, state.moved_at)),
        // It blinks only in the window with the keyboard: it is where one can type.
        None if !look.hide_text_cursor && ui.input(|input| input.focused) => {
            paint_text_cursor(ui, &painter, cursor, ui.input(|input| input.time) - state.moved_at);
        }
        None => {}
    }
    if !editing.is_read_only() {
        tell_input_method(ui, response.rect.intersect(ui.clip_rect()), cursor);
    }
}

/// The background and the border, as egui's text fields have them.
fn paint_frame(ui: &egui::Ui, response: &egui::Response, look: Look<'_>) {
    let visuals = ui.visuals();
    let widget = ui.style().interact(response);
    let stroke = if response.has_focus() { visuals.selection.stroke } else { widget.bg_stroke };
    ui.painter().rect(response.rect, widget.corner_radius, look.background, stroke, egui::StrokeKind::Inside);
}

/// The lines in view, what is `selected` marked.
fn paint_lines(
    ui: &egui::Ui,
    painter: &egui::Painter,
    (buf, placed): (Buffer<'_>, &Placed),
    look: Look<'_>,
    selected: Option<Selection>,
) {
    let mut visuals = std::borrow::Cow::Borrowed(ui.visuals());
    if look.dim_selection && selected.is_some() {
        let fill = &mut visuals.to_mut().selection.bg_fill;
        *fill = fill.gamma_multiply(0.55);
    }
    let selected = selected.map(Selection::range).unwrap_or_default();

    for (line, rect, galley) in placed.rows() {
        let mut galley = std::sync::Arc::clone(galley);
        let chars = buf.line_chars(line);
        if selected.start <= chars.end && chars.start < selected.end {
            let column = |at: usize| CCursor::new(at.saturating_sub(chars.start).min(chars.len()));
            let range = CCursorRange::two(column(selected.start), column(selected.end));
            paint_text_selection(&mut galley, &visuals, &range, None);
            // Past the text: the line's end is selected too.
            if selected.end > chars.end {
                let end = Rect::from_min_size(rect.right_top(), egui::vec2(rect.height() / 2.0, rect.height()));
                painter.rect_filled(end, 0.0, visuals.selection.bg_fill);
            }
        }
        painter.galley(rect.min, galley, ui.visuals().text_color());
    }
}

/// Underlines what an input method composes, the part it converts stronger, with a cursor in it if it has
/// one.
fn paint_preedit(
    ui: &egui::Ui,
    painter: &egui::Painter,
    (buf, placed): (Buffer<'_>, &Placed),
    (Preedit { active }, selection, moved_at): (&Preedit, Selection, f64),
) {
    let composed = selection.range();
    let char_of = |at: usize| composed.start.saturating_add(at).min(composed.end);
    let style = &ui.visuals().ime_composition;
    let underline = |chars: std::ops::Range<usize>, stroke: egui::Stroke| {
        if !chars.is_empty() {
            let rect = placed.chars_rect(buf, &chars);
            painter.hline(rect.x_range(), rect.bottom(), stroke);
        }
    };

    let Some(active) = active.as_ref().map(|active| char_of(active.start)..char_of(active.end)) else {
        underline(composed, style.inactive_underline_stroke);
        return;
    };
    underline(composed.start..active.start, style.inactive_underline_stroke);
    underline(active.clone(), style.active_underline_stroke);
    underline(active.end..composed.end, style.inactive_underline_stroke);
    if active.is_empty() {
        let cursor = placed.char_rect(buf, active.start).expand(1.5);
        paint_text_cursor(ui, painter, cursor, ui.input(|input| input.time) - moved_at);
    }
}

/// Tells the window where the text is typed: it opens the input method's list there.
fn tell_input_method(ui: &egui::Ui, rect: Rect, cursor_rect: Rect) {
    let to_global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
    let ime = egui::output::IMEOutput {
        purpose: egui::IMEPurpose::Normal,
        rect: to_global * rect,
        cursor_rect: to_global * cursor_rect,
        should_interrupt_composition: false,
    };
    ui.output_mut(|output| output.ime = Some(ime));
}
