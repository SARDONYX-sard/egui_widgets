//! Where each line of the text is on screen, without laying out more than the lines in view.
//!
//! ```text
//! origin ─> <a>              line 0      galleys: none, it is above the view
//!        ┌─ <b> ──────────┐  line 1  ┐
//!  view  │  the old line  │  a gap   │   galleys of the lines `visible`
//!        └─ </b> ─────────┘  line 2  ┘
//!           </a>             line 3      measured only if its columns are asked for
//! ```
//!
//! Every line is one row (lines are never wrapped), and all rows are as tall as each other, so a line's
//! place is a multiplication, for a text of any length.

use std::{ops::Range, sync::Arc};

use egui::{Galley, Pos2, Rect, text::CCursor};

use crate::{
    document::Buffer,
    inline_diff::{Gaps, InlineDiff},
    keymap::View,
    text_pos::LinePos,
};

/// The font of the text, with what is measured once a frame.
#[derive(Debug, Clone)]
pub(crate) struct Font {
    ctx: egui::Context,
    pub(crate) id: egui::FontId,
    pub(crate) row_height: f32,
    /// The width of `0`.
    pub(crate) glyph_width: f32,
}

impl Font {
    /// The editor's font in the style of `ui`: its monospace one.
    pub(crate) fn of(ui: &egui::Ui) -> Self {
        let id = egui::TextStyle::Monospace.resolve(ui.style());
        let (row_height, glyph_width) = ui.fonts_mut(|fonts| {
            let zero = fonts.layout_no_wrap("0".to_owned(), id.clone(), egui::Color32::PLACEHOLDER);
            (zero.rect.height(), fonts.glyph_width(&id, '0'))
        });
        Self { ctx: ui.ctx().clone(), id, row_height, glyph_width }
    }

    /// `line` laid out only to measure it. (egui keeps it for the frame.)
    fn measured(&self, line: &str) -> Arc<Galley> {
        self.ctx.fonts_mut(|fonts| fonts.layout_no_wrap(line.to_owned(), self.id.clone(), egui::Color32::PLACEHOLDER))
    }

    /// How far right the char `column` of `line` starts.
    pub(crate) fn x_of(&self, line: &str, column: usize) -> f32 {
        x_in(&self.measured(line), column)
    }

    /// The column of `line` nearest to `x`.
    pub(crate) fn column_at(&self, line: &str, x: f32) -> usize {
        column_in(&self.measured(line), x)
    }
}

/// How far right the char `column` starts in the galley of its line. Past the end: its end.
fn x_in(galley: &Galley, column: usize) -> f32 {
    galley.pos_from_cursor(CCursor::new(column)).left()
}

fn column_in(galley: &Galley, x: f32) -> usize {
    galley.cursor_from_pos(egui::vec2(x, galley.rect.height() / 2.0)).index.0
}

/// How the lines are stacked: known before it is known where on screen they go.
#[derive(Debug, Clone)]
pub(crate) struct Stack {
    pub(crate) font: Font,
    gaps: Gaps,
    line_count: usize,
}

impl Stack {
    pub(crate) fn new(font: Font, line_count: usize, diff: Option<&InlineDiff>) -> Self {
        Self { font, gaps: Gaps::of(diff), line_count }
    }

    /// How tall all lines are, with the old ones of an inline diff.
    #[inline]
    pub(crate) fn height(&self) -> f32 {
        self.offset(self.line_count.saturating_add(self.gaps.total())) as f32
    }

    /// The top of row `row`, from the top of the text. `f64`: the row of a line far down a long text is
    /// more points down than `f32` tells apart, until the scroll is taken off.
    #[expect(clippy::cast_precision_loss, reason = "far fewer rows than an `f64` counts")]
    fn offset(&self, row: usize) -> f64 {
        row as f64 * f64::from(self.font.row_height)
    }
}

/// See the module docs.
#[derive(Debug)]
pub(crate) struct Placed {
    pub(crate) stack: Stack,
    /// The top left of the first line.
    pub(crate) origin: Pos2,
    /// The lines in view, if only a part of them.
    visible: Range<usize>,
    /// The layout of each line of [`Self::visible`].
    galleys: Vec<Arc<Galley>>,
}

impl Placed {
    /// The lines of `stack` from `origin` on, those within `ys` laid out by `galley_of`.
    pub(crate) fn new(
        stack: Stack,
        origin: Pos2,
        ys: egui::Rangef,
        galley_of: impl FnMut(usize) -> Arc<Galley>,
    ) -> Self {
        let mut placed = Self { stack, origin, visible: 0..0, galleys: Vec::new() };
        if ys.min <= ys.max {
            let end = placed.line_at(ys.max).saturating_add(1);
            placed.visible = placed.line_at(ys.min)..end;
        }
        placed.galleys = placed.visible.clone().map(galley_of).collect();
        placed
    }

    #[inline]
    pub(crate) const fn row_height(&self) -> f32 {
        self.stack.font.row_height
    }

    /// How tall the text is, with the old lines of an inline diff.
    #[inline]
    pub(crate) fn height(&self) -> f32 {
        self.stack.height()
    }

    /// The lines in view.
    #[inline]
    pub(crate) fn visible(&self) -> Range<usize> {
        self.visible.clone()
    }

    /// The top of line `line`, on screen or off it.
    #[inline]
    pub(crate) fn line_top(&self, line: usize) -> f32 {
        (f64::from(self.origin.y) + self.stack.offset(self.stack.gaps.row_of(line))) as f32
    }

    /// The line at the height `y` of the screen: the nearest one, and below a gap, the line it is above of.
    #[expect(clippy::cast_sign_loss, reason = "a cast of a negative number is 0: the first line")]
    pub(crate) fn line_at(&self, y: f32) -> usize {
        let row = (f64::from(y) - f64::from(self.origin.y)) / f64::from(self.row_height().max(1.0));
        self.stack.gaps.line_of(row as usize).min(self.stack.line_count.saturating_sub(1))
    }

    /// The row of line `line`, `width` wide.
    fn row_rect(&self, line: usize, width: f32) -> Rect {
        let top = self.line_top(line);
        Rect::from_min_size(Pos2::new(self.origin.x, top), egui::vec2(width, self.row_height()))
    }

    /// The lines in view, each with its rect and its layout.
    pub(crate) fn rows(&self) -> impl Iterator<Item = (usize, Rect, &Arc<Galley>)> {
        let lines = self.visible().zip(&self.galleys);
        lines.map(|(line, galley)| (line, self.row_rect(line, galley.rect.width()), galley))
    }

    /// The rect of line `line`: as wide as its text if it is in view.
    pub(crate) fn line_rect(&self, line: usize) -> Rect {
        self.row_rect(line, self.galley(line).map_or(0.0, |galley| galley.rect.width()))
    }

    /// The layout of line `line`, if it is in view.
    fn galley(&self, line: usize) -> Option<&Arc<Galley>> {
        self.galleys.get(line.checked_sub(self.visible.start)?)
    }

    /// Where the char `column` of line `line` is: as tall as its row, without a width.
    pub(crate) fn pos_rect(&self, buf: Buffer<'_>, pos: LinePos) -> Rect {
        let x = match self.galley(pos.line) {
            Some(galley) => x_in(galley, pos.column),
            None => self.stack.font.x_of(buf.line(pos.line), pos.column),
        };
        self.row_rect(pos.line, 0.0).translate(egui::vec2(x, 0.0))
    }

    /// Where the char `at` is: as tall as its row, without a width.
    #[inline]
    pub(crate) fn char_rect(&self, buf: Buffer<'_>, at: usize) -> Rect {
        self.pos_rect(buf, buf.pos(at))
    }

    /// The chars `range` of one line.
    pub(crate) fn chars_rect(&self, buf: Buffer<'_>, range: &Range<usize>) -> Rect {
        let start = self.char_rect(buf, range.start);
        Rect::from_min_max(start.min, egui::pos2(self.char_rect(buf, range.end).left(), start.bottom()))
    }

    /// The char nearest to `pos` on screen.
    pub(crate) fn char_at(&self, buf: Buffer<'_>, pos: Pos2) -> usize {
        let line = self.line_at(pos.y);
        let x = pos.x - self.origin.x;
        let column = match self.galley(line) {
            Some(galley) => column_in(galley, x),
            None => self.stack.font.column_at(buf.line(line), x),
        };
        buf.char_of(LinePos { line, column })
    }

    /// The lines **fully** within `ys`.
    ///
    /// Half-visible rows do not count: Vim `L` on one would scroll the view to show it, so `H` / `L`
    /// pressed in turn would creep down a line each time.
    pub(crate) fn view(&self, ys: egui::Rangef) -> View {
        const EPS: f32 = 0.5; // rounding of the scroll offset
        let is_whole = |&line: &usize| {
            let row = self.row_rect(line, 0.0);
            row.top() >= ys.min - EPS && row.bottom() <= ys.max + EPS
        };
        let first_line = self.visible().find(is_whole).unwrap_or(self.visible.start);
        let last = self.visible().rev().find(is_whole).unwrap_or(first_line);
        View { first_line, lines: last.saturating_sub(first_line).saturating_add(1) }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{document::Document, inline_diff::DiffHunk};

    /// `text` from `origin` on, the lines within `ys` in view: for tests.
    pub(crate) fn placed(ui: &egui::Ui, buf: Buffer<'_>, origin: Pos2, ys: egui::Rangef) -> Placed {
        placed_with(ui, buf, (origin, ys), None)
    }

    fn placed_with(
        ui: &egui::Ui,
        buf: Buffer<'_>,
        (origin, ys): (Pos2, egui::Rangef),
        diff: Option<&InlineDiff>,
    ) -> Placed {
        let font = Font::of(ui);
        let stack = Stack::new(font.clone(), buf.line_count(), diff);
        Placed::new(stack, origin, ys, |line| font.measured(buf.line(line)))
    }

    /// Two old lines above line 1: lines 1 and 2 move down, and positions still map to chars.
    #[test]
    fn the_gap_for_old_lines_keeps_cursor_positions_right() {
        egui::__run_test_ui(|ui| {
            let text = "aa\nbb\ncc";
            let document = Document::of(text);
            let buf = document.buffer(text);
            let hunk = DiffHunk { new_lines: 1..1, old_lines: vec![String::new(), String::new()], changes: Vec::new() };
            let diff = InlineDiff { hunks: vec![hunk] };
            let shown = (Pos2::ZERO, egui::Rangef::new(0.0, 1000.0));

            let plain = placed_with(ui, buf, shown, None);
            let shifted = placed_with(ui, buf, shown, Some(&diff));
            let height = plain.row_height();
            assert!((shifted.line_top(0) - plain.line_top(0)).abs() < 0.01);
            assert!((shifted.line_top(1) - 2.0_f32.mul_add(height, plain.line_top(1))).abs() < 0.01);
            assert!((shifted.height() - 2.0_f32.mul_add(height, plain.height())).abs() < 0.01);

            // `b` of line 1 is char 3: the cursor is drawn at the moved row, and a click there finds it.
            let rect = shifted.char_rect(buf, 3);
            assert!((rect.top() - shifted.line_top(1)).abs() < 0.01);
            assert_eq!(shifted.char_at(buf, rect.center()), 3);
            // A click in the gap goes to the line below it, not a wrong place far away.
            assert_eq!(shifted.char_at(buf, egui::pos2(0.0, shifted.line_top(1) - height)), 3);
        });
    }

    /// Lines out of view are placed as those in view are, however far down.
    #[test]
    fn a_line_out_of_view_has_a_place_too() {
        egui::__run_test_ui(|ui| {
            let text = "ab\n".repeat(200_000);
            let document = Document::of(&text);
            let buf = document.buffer(&text);
            let row_height = Font::of(ui).row_height;

            // Scrolled so that line 150,000 is at the top of a view of 10 rows.
            let origin = egui::pos2(8.0, -150_000.0 * row_height);
            let placed = placed(ui, buf, origin, egui::Rangef::new(0.0, 10.0 * row_height));
            assert_eq!((placed.visible().start, placed.rows().count()), (150_000, 11));
            assert_eq!(placed.view(egui::Rangef::new(0.0, 10.0 * row_height)).lines, 10);

            for line in [150_003, 10] {
                let at = buf.line_chars(line).start + 1;
                let rect = placed.char_rect(buf, at);
                assert_eq!(placed.char_at(buf, rect.center()), at, "line {line}");
            }
            assert_eq!(placed.char_at(buf, egui::pos2(0.0, f32::MAX)), buf.len(), "below all: the last line");
        });
    }
}
