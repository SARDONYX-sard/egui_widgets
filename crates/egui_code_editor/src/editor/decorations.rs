//! Step 4 of a frame: what is drawn beside and under the text, and scrolling.

use super::{cursor::scroll_request_id, overlays, placed::Placed, state::CodeEditorState};
use crate::{Keymap, document::Buffer, keymap::Scroll};

/// The line numbers, and the rectangle of Vim's Visual block.
pub(crate) fn draw_line_decorations(
    ui: &egui::Ui,
    (state, keymap): (&CodeEditorState, Keymap),
    (buf, placed): (Buffer<'_>, &Placed),
    gutter: Option<std::ops::Range<f32>>,
    cursor_line: Option<usize>,
) {
    if let Some(x_range) = gutter {
        overlays::line_numbers(ui, placed, x_range, cursor_line);
    }
    if let Some(ranges) = state.keymap.block_selection(keymap, buf, placed.visible()) {
        overlays::block_selection(ui, (buf, placed), &ranges);
    }
}

/// Scrolls for a cursor moved from outside the text area (it only scrolls for its own moves):
/// - requested by [`crate::set_cursor`] (e.g., a click in a problems list): centers it
/// - moved by the keymap (e.g., Vim `G`, `n`): just brings it into view
pub(crate) fn scroll_to_cursor(
    ui: &egui::Ui,
    id: egui::Id,
    cursor: egui::Rect,
    row_height: f32,
    scroll: Option<Scroll>,
) {
    // A jump from outside (a problem, a definition, the next change, the preview): at once, as
    // VS Code's, not an animation through the text in between.
    if ui.data_mut(|d| d.remove_temp::<bool>(scroll_request_id(id))).unwrap_or(false) {
        ui.scroll_to_rect_animation(cursor, Some(egui::Align::Center), instant());
        return;
    }
    match scroll {
        // Keymap moves (Vim `gg`, `G`, `zz`, ...) jump at once: an animation is slow over a long
        // distance.
        Some(Scroll::IntoView) => ui.scroll_to_rect_animation(cursor, None, instant()),
        Some(Scroll::Align(align)) => ui.scroll_to_rect_animation(cursor, Some(align), instant()),
        Some(Scroll::Lines(lines)) => {
            #[expect(clippy::cast_precision_loss, reason = "a few lines")]
            ui.scroll_with_delta(egui::vec2(0.0, -(lines as f32) * row_height));
        }
        None => {}
    }
}

/// What goes behind the text: the cursor line's tint and the whitespace marks.
pub(crate) fn draw_text_background(ui: &egui::Ui, placed: &Placed, cursor_line: Option<usize>, whitespace: bool) {
    if let Some(line) = cursor_line {
        overlays::current_line(ui, placed, line);
    }
    if whitespace {
        overlays::whitespace(ui, placed);
    }
}

/// No scroll animation.
pub(crate) fn instant() -> egui::style::ScrollAnimation {
    egui::style::ScrollAnimation::none()
}
