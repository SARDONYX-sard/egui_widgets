//! Things drawn on top of the text: signature help, inlay hints,
//! current-line tint and the Vim block cursor. (The hover popup has state: see `hover`.)
//!
//! None of them change the text or its layout, so they cannot break cursor mapping.

use egui::{Color32, Rect};

use super::placed::{Font, Placed};
use crate::{
    document::Buffer,
    inline_diff::{CharChange, InlineDiff},
    language::Language,
    text_pos::LinePos,
};

/// Signature help box just above the cursor line.
///
/// e.g., `animmotion <x: f32> <y: f32> <z: f32>` with the active parameter emphasized.
pub(crate) fn signature_box(
    ctx: &egui::Context,
    id: egui::Id,
    cursor_rect: Rect,
    language: &dyn Language,
    buf: Buffer<'_>,
    cursor: LinePos,
) {
    let Some(help) = language.signature_help(buf.line(cursor.line), cursor.column) else { return };

    egui::Area::new(id.with("signature_help"))
        .order(egui::Order::Tooltip)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .fixed_pos(cursor_rect.left_top() - egui::vec2(0.0, 2.0))
        .interactable(false)
        .show(ctx, |ui| {
            crate::widget_frame(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new(&help.label).monospace());
                ui.horizontal(|ui| {
                    for (i, param) in help.params.iter().enumerate() {
                        let text = egui::RichText::new(param).monospace();
                        ui.label(if i == help.active { text.strong().underline() } else { text.weak() });
                    }
                });
                if let Some(doc) = &help.documentation {
                    ui.separator();
                    ui.set_max_width(420.0);
                    egui_widgets::markdown::markdown(ui, doc);
                }
            });
        });
}

/// Inlay hints, drawn faintly after the end of each line.
///
/// e.g., `0.5 animmotion 1 2 3      time · event · x · y · z`
///
/// Real inline hints would need virtual text inside the galley, which breaks egui's
/// char-index <-> position mapping, so they are shown at the line end instead.
pub(crate) fn inlay_hints(ui: &egui::Ui, (buf, placed): (Buffer<'_>, &Placed), language: &dyn Language) {
    let painter = ui.painter();
    let font = &placed.stack.font.id;
    let color = ui.visuals().weak_text_color().gamma_multiply(0.8);

    for (line, rect, _) in placed.rows() {
        let hints = language.inlay_hints_at(line, buf.line(line));
        let pos = rect.right_top() + egui::vec2(24.0, 0.0);
        match hints.as_slice() {
            [] => continue,
            [only] => painter.text(pos, egui::Align2::LEFT_TOP, only, font.clone(), color),
            _ => painter.text(pos, egui::Align2::LEFT_TOP, hints.join(" · "), font.clone(), color),
        };
    }
}

/// Width of the line number gutter for `lines` lines: room for the largest number (at least 3 digits).
pub(crate) fn gutter_width(ui: &egui::Ui, lines: usize) -> f32 {
    let digits = lines.to_string().len().max(3);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let digit_width = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
    #[expect(clippy::cast_precision_loss, reason = "a few digits")]
    let width = digits as f32 * digit_width;
    width + 16.0 // padding on both sides
}

/// The widest a column of [`annotations`] gets: a longer note is cut off.
const MAX_ANNOTATIONS_WIDTH: f32 = 280.0;

/// The width of the column of `annotations`: its longest note, at most [`MAX_ANNOTATIONS_WIDTH`];
/// `0` without any.
pub(crate) fn annotations_width(ui: &egui::Ui, annotations: &[String]) -> f32 {
    if annotations.iter().all(String::is_empty) {
        return 0.0;
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let longest = annotations.iter().map(|note| note.chars().count()).max().unwrap_or(0);
    let char_width = ui.fonts_mut(|f| f.glyph_width(&font, 'n'));
    #[expect(clippy::cast_precision_loss, reason = "a short note")]
    let width = (longest as f32).mul_add(char_width, 16.0);
    width.min(MAX_ANNOTATIONS_WIDTH)
}

/// The notes of the lines in the column `x_range`, as GitLens' blame: the first line of a run of the
/// same note has it, with a line above the run; the column has a faint background.
pub(crate) fn annotations(ui: &egui::Ui, placed: &Placed, x_range: std::ops::Range<f32>, annotations: &[String]) {
    if x_range.is_empty() || annotations.is_empty() {
        return;
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    let visuals = ui.visuals();
    let clip = ui.clip_rect();
    let xs = egui::Rangef::new(x_range.start, x_range.end);
    let column = Rect::from_x_y_ranges(xs, clip.y_range());
    let painter = ui.painter().with_clip_rect(column.intersect(clip));
    painter.rect_filled(column, 0.0, visuals.faint_bg_color);
    let border = visuals.widgets.noninteractive.bg_stroke;
    for (line, rect, _) in placed.rows() {
        let note = annotations.get(line).map_or("", String::as_str);
        let above = line.checked_sub(1).and_then(|above| annotations.get(above));
        let starts_run = line == 0 || above.map(String::as_str) != Some(note);
        if !starts_run || note.is_empty() {
            continue;
        }
        if line > 0 {
            painter.hline(xs, rect.top(), border);
        }
        let pos = egui::pos2(x_range.start + 8.0, rect.center().y);
        painter.text(pos, egui::Align2::LEFT_CENTER, note, font.clone(), visuals.weak_text_color());
    }
}

/// Line numbers right-aligned in the gutter `x_range`; the cursor line is brighter.
pub(crate) fn line_numbers(ui: &egui::Ui, placed: &Placed, x_range: std::ops::Range<f32>, current_line: Option<usize>) {
    let font = &placed.stack.font.id;
    let visuals = ui.visuals();
    let (weak, strong) = (visuals.weak_text_color(), visuals.text_color());

    for (line, rect, _) in placed.rows() {
        let color = if current_line == Some(line) { strong } else { weak };
        let pos = egui::pos2(x_range.end - 8.0, rect.center().y);
        let number = line.saturating_add(1).to_string();
        ui.painter().text(pos, egui::Align2::RIGHT_CENTER, number, font.clone(), color);
    }
}

/// The inline diff: a green tint on new lines, the old lines in red in their gaps, what differs
/// darker, and `↶` at each place. Returns the place whose `↶` was clicked.
///
/// The tints go across the whole view, the text only in `text_clip`, and `↶` stays left of it.
/// See [`crate::inline_diff`].
pub(crate) fn inline_diff(
    ui: &egui::Ui,
    (buf, placed): (Buffer<'_>, &Placed),
    diff: &InlineDiff,
    (id, hover): (egui::Id, &str),
    text_clip: Rect,
) -> Option<usize> {
    let (left, height) = (placed.origin.x, placed.row_height());
    let button_right = left.max(text_clip.left() + ui.spacing().button_padding.x);
    let text_painter = ui.painter().with_clip_rect(text_clip);
    let clip = ui.clip_rect().y_range();
    let mut clicked = None;
    for (index, hunk) in diff.hunks.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "line counts are small")]
        let old_height = hunk.old_lines.len() as f32 * height;
        // In the gap above its first new line, or under the last line.
        let top = if hunk.new_lines.start < buf.line_count() {
            placed.line_top(hunk.new_lines.start) - old_height
        } else {
            placed.origin.y + placed.height() - old_height
        };
        if top > clip.max {
            break; // so are those after it
        }

        let visible = placed.visible();
        for line in hunk.new_lines.start.max(visible.start)..hunk.new_lines.end.min(visible.end) {
            let change = line.checked_sub(hunk.new_lines.start).and_then(|at| hunk.changes.get(at));
            let changed = change.map(|change| {
                let char_of = |column| buf.char_of(LinePos { line, column });
                placed.chars_rect(buf, &(char_of(change.new.start)..char_of(change.new.end)))
            });
            draw_new_line(ui, &text_painter, placed.line_rect(line), changed);
        }
        let mut y = top;
        for (at, line) in hunk.old_lines.iter().enumerate() {
            let rect = Rect::from_x_y_ranges(ui.clip_rect().x_range(), y..=y + height);
            if rect.y_range().intersects(clip) {
                draw_old_line(ui, &text_painter, (rect, left), (line, hunk.changes.get(at)), &placed.stack.font);
            }
            y += height;
        }
        let button = Rect::from_min_size(egui::pos2(button_right - height, top), egui::vec2(height, height));
        if revert_button(ui, button, id.with(("inline_diff_revert", index)), hover) {
            clicked = Some(index);
        }
    }
    clicked
}

/// The tint of a new line at `rect`, stronger on what `changed` in it.
fn draw_new_line(ui: &egui::Ui, text_painter: &egui::Painter, rect: Rect, changed: Option<Rect>) {
    let green = Color32::from_rgb(46, 160, 67);
    let across = Rect::from_x_y_ranges(ui.clip_rect().x_range(), rect.y_range());
    ui.painter().rect_filled(across, 0.0, green.gamma_multiply(0.18));
    if let Some(changed) = changed {
        text_painter.rect_filled(changed, 0.0, green.gamma_multiply(0.3));
    }
}

/// An old line in the row `across`, its text from `left` on.
fn draw_old_line(
    ui: &egui::Ui,
    text_painter: &egui::Painter,
    (across, left): (Rect, f32),
    (line, change): (&str, Option<&CharChange>),
    font: &Font,
) {
    let red = Color32::from_rgb(248, 81, 73);
    ui.painter().rect_filled(across, 0.0, red.gamma_multiply(0.18));
    if let Some(CharChange { old, .. }) = change {
        let xs = left + font.x_of(line, old.start)..=left + font.x_of(line, old.end);
        text_painter.rect_filled(Rect::from_x_y_ranges(xs, across.y_range()), 0.0, red.gamma_multiply(0.3));
    }
    let pos = egui::pos2(left, across.top());
    text_painter.text(pos, egui::Align2::LEFT_TOP, line, font.id.clone(), ui.visuals().weak_text_color());
}

/// `↶` in the gutter. Returns whether it was clicked.
fn revert_button(ui: &egui::Ui, rect: Rect, id: egui::Id, hover: &str) -> bool {
    if !rect.intersects(ui.clip_rect()) {
        return false;
    }
    let response = ui.interact(rect, id, egui::Sense::click()).on_hover_text(hover);
    let color = if response.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "↶", font, color);
    response.clicked()
}

/// Faint background behind the cursor line.
pub(crate) fn current_line(ui: &egui::Ui, placed: &Placed, line: usize) {
    let rect = Rect::from_x_y_ranges(ui.clip_rect().x_range(), placed.line_rect(line).y_range());
    // A faint tint of the text color works for both dark and light themes.
    let tint: Color32 = ui.visuals().text_color().gamma_multiply(0.06);
    ui.painter().rect_filled(rect, 0.0, tint);
}

/// Indent rainbow + whitespace marks, on the visible rows only.
///
/// ```text
/// →   →   <hkparam ...>      tabs: `→`, spaces: `·`
/// ████████                   leading indent: one tint per level (a tab, or 4 spaces)
/// ```
pub(crate) fn whitespace(ui: &egui::Ui, placed: &Placed) {
    // Yellow, green, purple, blue: the indent-rainbow palette, very faint.
    const RAINBOW: [Color32; 4] = [
        Color32::from_rgb(255, 255, 64),
        Color32::from_rgb(127, 255, 127),
        Color32::from_rgb(255, 127, 255),
        Color32::from_rgb(79, 236, 236),
    ];
    let painter = ui.painter();
    let mark_color = ui.visuals().weak_text_color().gamma_multiply(0.6);
    let font = placed.stack.font.id.clone();
    // Laid out once and reused: there are hundreds of marks on screen, every frame.
    let tab_mark = painter.layout_no_wrap("→".to_string(), font.clone(), mark_color);
    let space_mark = painter.layout_no_wrap("·".to_string(), font, mark_color);

    for (_, row, galley) in placed.rows() {
        let (mut leading, mut spaces, mut level) = (true, 0_u32, 0_usize);
        for glyph in galley.rows.iter().flat_map(|row| &row.row.glyphs) {
            let (is_tab, is_space) = (glyph.chr == '\t', glyph.chr == ' ');
            if !is_tab && !is_space {
                leading = false;
                continue;
            }
            let left = row.left() + glyph.pos.x;
            let rect = Rect::from_x_y_ranges(left..=left + glyph.advance_width, row.y_range());
            if leading {
                let color =
                    RAINBOW.get(level.checked_rem(RAINBOW.len()).unwrap_or_default()).copied().unwrap_or_default();
                painter.rect_filled(rect, 0.0, color.gamma_multiply(0.07));
                spaces = if is_tab { 4 } else { spaces.saturating_add(1) };
                if spaces == 4 {
                    (level, spaces) = (level.saturating_add(1), 0);
                }
            }
            let mark = if is_tab { &tab_mark } else { &space_mark };
            painter.galley(rect.center() - mark.size() / 2.0, std::sync::Arc::clone(mark), mark_color);
        }
    }
}

/// A rectangular selection (Vim `Ctrl+V`): one char range per line, drawn like a selection.
pub(crate) fn block_selection(ui: &egui::Ui, (buf, placed): (Buffer<'_>, &Placed), ranges: &[std::ops::Range<usize>]) {
    // Painted over the text (unlike the editor's own selection), so it must stay see-through.
    let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.35);
    for range in ranges.iter().filter(|range| !range.is_empty()) {
        ui.painter().rect_filled(placed.chars_rect(buf, range), 0.0, fill);
    }
}

/// Vim's block cursor (Normal / Visual mode) over the char at `index`.
pub(crate) fn block_cursor(ui: &egui::Ui, (buf, placed): (Buffer<'_>, &Placed), index: usize) {
    let pos = buf.pos(index);
    let left = placed.pos_rect(buf, pos);
    let next = LinePos { column: pos.column.saturating_add(1), ..pos };
    let width = placed.pos_rect(buf, next).left() - left.left();
    // On an empty line, or at its end, there is no char: as wide as one.
    let width = if width > 0.0 { width } else { placed.stack.font.glyph_width };

    let color = ui.visuals().text_cursor.stroke.color;
    let rect = Rect::from_min_size(left.min, egui::vec2(width, left.height()));
    ui.painter().rect_filled(rect, 0.0, color.gamma_multiply(0.5));
}
