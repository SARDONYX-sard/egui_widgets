//! The columns left of the text: the notes, which scroll with it, and the line numbers, which stay in
//! view however far right the text is scrolled, as VS Code's.
//!
//! ```text
//! not scrolled                           scrolled right
//! ┌ view ────────────────────────┐       ┌ view ────────────────────────┐
//! │ #2 fix the speed │  1 │ <hkobj│      │  1 │ject name="#0106" class="│
//! │                  │  2 │   <hkp│      │  2 │param name="id">#0105</hk│
//! └──────────────────────────────┘       └──────────────────────────────┘
//!   notes              numbers  text       numbers  text, cut off at the numbers
//! ```
//!
//! The editor's background may be see-through, so the text is not covered by the numbers: it is clipped
//! to [`GutterPlace::text_clip`], and not drawn under them.

use std::ops::Range;

use egui::Rect;

/// How wide the columns are; `0.0`: not shown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Gutter {
    pub(crate) notes: f32,
    pub(crate) numbers: f32,
}

impl Gutter {
    pub(crate) fn width(self) -> f32 {
        self.notes + self.numbers
    }

    /// Where the columns are when the gutter starts at `left` (left of `clip` once scrolled) and `clip`
    /// is what is in view.
    ///
    /// e.g. notes 100 and numbers 40 wide, scrolled 300 in a view from 0 on (`left` = -300): the notes
    /// are at -300..-200, out of view, the numbers at 0..40, and the text shows from 40 on.
    pub(crate) fn place(self, left: f32, clip: Rect) -> GutterPlace {
        let notes = left..left + self.notes;
        let numbers_left = notes.end.max(clip.left());
        let numbers = numbers_left..numbers_left + self.numbers;
        let text_clip = clip.with_min_x(numbers.end);
        GutterPlace { notes, numbers, text_clip }
    }
}

/// See [`Gutter::place`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GutterPlace {
    pub(crate) notes: Range<f32>,
    pub(crate) numbers: Range<f32>,
    /// The part of the view the text may be drawn in, and takes clicks in.
    pub(crate) text_clip: Rect,
}

/// Runs `draw` with what it draws cut off at `clip`.
pub(crate) fn clipped<R>(ui: &mut egui::Ui, clip: Rect, draw: impl FnOnce(&egui::Ui) -> R) -> R {
    let whole = ui.clip_rect();
    ui.set_clip_rect(clip);
    let drawn = draw(ui);
    ui.set_clip_rect(whole);
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_numbers_stay_in_view_and_the_notes_do_not() {
        let gutter = Gutter { notes: 100.0, numbers: 40.0 };
        let clip = Rect::from_x_y_ranges(0.0..=600.0, 0.0..=300.0);
        let place = |left, notes, numbers: Range<f32>| {
            let text_clip = Rect::from_x_y_ranges(numbers.end..=600.0, 0.0..=300.0);
            assert_eq!(gutter.place(left, clip), GutterPlace { notes, numbers, text_clip });
        };
        place(0.0, 0.0..100.0, 100.0..140.0);
        place(-60.0, -60.0..40.0, 40.0..80.0);
        place(-300.0, -300.0..-200.0, 0.0..40.0);
    }
}
