//! Scrolls a list to a place without a bounce.
//!
//! # Why the offset alone bounces
//! egui springs a list back when it is scrolled past its end (kinetic scrolling), and it takes that
//! end from the *last* frame. When rows were just added (something was installed, a parent opened, a
//! filter cleared), a jump to a new row is past the old end, even if it is within the new one:
//!
//! | frame | rows | end | offset | what egui does |
//! |---|---|---|---|---|
//! | 1 | 100 | 2000 | 0 | |
//! | 2 | 110 | 2220 | 2220 (the jump) | is past 2000: springs back, with a speed |
//! | 3 | 110 | 2220 | about 2100 | within the end now, but coasts on with that speed |
//!
//! So never call [`ScrollArea::vertical_scroll_offset`] itself: clippy refuses it (`.clippy.toml`).

use egui::{ScrollArea, Ui};

/// Shows `area` by `show`, scrolled to `offset` (if any). It is there in this very frame and stays
/// there: no bounce, no coasting.
///
/// Keep `offset` in the range that can be scrolled, as [`centered_offset`] does: past it, this one
/// frame shows the room below the end.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// # let (rows, just_added) = (100, Some(99));
/// let height = 20.0;
/// let sizes = (height, ui.spacing().item_spacing.y);
/// let offset = just_added.map(|row| egui_widgets::scroll::centered_offset(row, sizes, rows, ui.available_height()));
///
/// egui_widgets::scroll::show_at(ui, egui::ScrollArea::vertical(), offset, |ui, area| {
///     area.show_rows(ui, height, rows, |ui, range| {
///         for row in range {
///             ui.label(row.to_string());
///         }
///     })
/// });
/// # });
/// ```
pub fn show_at<R>(
    ui: &mut Ui,
    area: ScrollArea,
    offset: Option<f32>,
    show: impl FnOnce(&mut Ui, ScrollArea) -> R,
) -> R {
    let Some(offset) = offset else { return show(ui, area) };

    #[expect(clippy::disallowed_methods, reason = "the spring and the speed are off, right below")]
    let area = area.vertical_scroll_offset(offset);

    // For this frame only. The next one knows the new end.
    let kinetic = ui.spacing().scroll.kinetic;
    {
        let still = &mut ui.spacing_mut().scroll.kinetic;
        still.rubber_band = false;
        // Every speed counts as stopped: a list still coasting from a swipe stays there too.
        still.stop_distance = f32::INFINITY;
    }

    let shown = show(ui, area);
    ui.spacing_mut().scroll.kinetic = kinetic;
    shown
}

/// The offset with `row` in the middle of a view `view` high, as far as the list can be scrolled.
///
/// `(row_height, spacing)`: as given to `show_rows`; `rows`: how many there are.
///
/// e.g. 100 rows of 20 px (no spacing), 100 px seen: row 50 -> `960.0`; row 99 -> `1900.0` (the end);
/// row 1 -> `0.0`.
#[inline]
#[must_use]
pub fn centered_offset(row: usize, (row_height, spacing): (f32, f32), rows: usize, view: f32) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "far fewer rows than f32 can count")]
    let (row, rows) = (row as f32, rows as f32);
    let step = row_height + spacing;

    let middle = row.mul_add(step, (row_height - view) / 2.0);
    // As `show_rows` makes the content: no spacing after the last row.
    let end = rows.mul_add(step, -spacing) - view;
    middle.min(end).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: (f32, f32) = (20.0, 4.0);
    const VIEW: f32 = 100.0;

    /// Draws one frame of a list of `rows` rows. Returns where it is drawn, a bounce included.
    fn frame(ctx: &egui::Context, rows: usize, jump: Option<usize>) -> f32 {
        let mut offset = 0.0;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, VIEW));
        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
        ctx.run_ui(input, |ui| {
            ui.spacing_mut().item_spacing.y = SIZES.1;
            let jump = jump.map(|row| centered_offset(row, SIZES, rows, ui.available_height()));
            let area = ScrollArea::vertical().auto_shrink(false);
            let output = show_at(ui, area, jump, |ui, area| {
                area.show_rows(ui, SIZES.0, rows, |ui, range| {
                    for _ in range {
                        ui.allocate_space(egui::vec2(50.0, SIZES.0));
                    }
                })
            });
            offset = output.state.unclamped_offset().y;
        })
        .drop_without_applying_deltas();
        offset
    }

    /// One row added, many added, and rows taken away: at the last one at once, and it stays.
    #[test]
    fn a_jump_in_the_frame_the_rows_change_does_not_bounce() {
        for rows in [101, 150, 50] {
            let ctx = egui::Context::default();
            frame(&ctx, 100, Some(99));
            frame(&ctx, 100, None);

            let end = centered_offset(rows - 1, SIZES, rows, VIEW);
            assert_eq!(frame(&ctx, rows, Some(rows - 1)), end);
            for _ in 0..60 {
                assert_eq!(frame(&ctx, rows, None), end, "{rows} rows");
            }
        }
    }

    #[test]
    fn a_row_is_centered_as_far_as_the_list_scrolls() {
        let at = |row, rows| centered_offset(row, (20.0, 0.0), rows, VIEW);
        assert_eq!(at(1, 100), 0.0, "not above the start");
        assert_eq!(at(50, 100), 960.0);
        assert_eq!(at(99, 100), 1900.0, "not past the end");
        assert_eq!(at(2, 3), 0.0, "all of a short list is seen");
        assert_eq!(centered_offset(9, SIZES, 10, VIEW), 136.0, "no spacing after the last row");
    }
}
