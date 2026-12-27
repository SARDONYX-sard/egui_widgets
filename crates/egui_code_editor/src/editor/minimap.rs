//! The minimap, as VS Code's: the whole text shrunk at the right of the view, in its colors, with
//! the part in view under a slider. A click or a drag on it scrolls the text there.
//!
//! ```text
//! ┌ view ─────────────────────────────┬ minimap ┐
//! │ <hkobject name="#0106" ...>       │ ▬▬ ▬▬▬  │
//! │   <hkparam name="id">#0105</...>  │░▬ ▬▬▬░░░│ <- the slider: the lines in view
//! │   ...                             │░▬▬ ▬ ░░░│
//! │                                   │ ▬▬▬ ▬   │
//! └───────────────────────────────────┴─────────┘
//! ```
//!
//! Each row is [`ROW`] points tall, its glyphs shrunk as much, a run of one color a bar. A text
//! taller than the view in the minimap scrolls in it, as the text does: at the top together, at the
//! bottom together. Only the rows in it are drawn, and read.

use egui::{Rect, Sense, epaint::text::ByteRangeExt as _, text::LayoutJob};

use super::{layout::Lines, placed::Placed};

/// The height of a row in the minimap, in points.
const ROW: f32 = 2.0;
/// The share of a row's height its bars take: a gap between rows.
const BAR: f32 = 0.75;
/// How many columns a tab takes, as it is drawn.
const TAB_COLUMNS: f32 = 4.0;

/// A run of chars of one color, whitespace left out: from the column `left` to `right`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Bar {
    left: f32,
    right: f32,
    color: egui::Color32,
}

/// The bars of a line.
pub(crate) fn bars_of(line: &LayoutJob) -> Vec<Bar> {
    let mut bars = Vec::new();
    let mut left = 0.0;
    for section in &line.sections {
        let color = section.format.color;
        let mut joined = false;
        for c in section.byte_range.slice(&line.text).chars() {
            let right = left + if c == '\t' { TAB_COLUMNS } else { f32::from(u8::from(!c.is_ascii())) + 1.0 };
            match bars.last_mut() {
                _ if c.is_whitespace() => joined = false,
                Some(Bar { right: end, .. }) if joined => *end = right,
                _ => {
                    bars.push(Bar { left, right, color });
                    joined = true;
                }
            }
            left = right;
        }
    }
    bars
}

/// Draws the minimap at the right of `view` (the editor's part on screen), `width` wide, for the
/// text at `placed`. A press or a drag on it scrolls the text there.
pub(crate) fn show(
    ui: &egui::Ui,
    id: egui::Id,
    (placed, lines): (&Placed, &mut Lines<'_>),
    (view, width): (Rect, f32),
) {
    let row_height = placed.row_height().max(1.0);
    let scale = ROW / row_height;
    let rect = Rect::from_min_max(egui::pos2(view.right() - width, view.top()), view.max);
    let origin = placed.origin;
    let map = Map::new(placed.height(), view.height(), view.top() - origin.y, scale);

    let response = ui.interact(rect, id.with("minimap"), Sense::click_and_drag());
    if let Some(pointer) = response.interact_pointer_pos().filter(|_| response.is_pointer_button_down_on()) {
        // The slider's middle at the pointer, at once: the minimap scrolls too as the text does, so
        // the place is found for both, not through where the minimap is now.
        let top = origin.y + map.scrolled_for(pointer.y - rect.top());
        // Up or down only: the left edge of the view stays where it is. (egui leaves the item spacing
        // before what it aligns.)
        let left = ui.clip_rect().left() + ui.spacing().item_spacing.x;
        let target = Rect::from_x_y_ranges(left..=left + 1.0, top..=top + 1.0);
        ui.scroll_to_rect_animation(target, Some(egui::Align::Min), super::decorations::instant());
    }

    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 0.0, visuals.extreme_bg_color.gamma_multiply(0.6));

    let left = rect.left() + 4.0;
    let column = placed.stack.font.glyph_width * scale;
    let first = placed.line_at(origin.y + map.text_y(0.0));
    let last = placed.line_at(origin.y + map.text_y(rect.height()));
    for line in first..=last {
        let top = rect.top() + map.mini_y(placed.line_top(line) - origin.y);
        for bar in lines.bars(ui, line) {
            let shape = Rect::from_min_max(
                egui::pos2(bar.left.mul_add(column, left), top),
                egui::pos2(bar.right.mul_add(column, left), ROW.mul_add(BAR, top)),
            );
            painter.rect_filled(shape.intersect(rect), 0.0, bar.color.gamma_multiply(0.8));
        }
    }

    let slider = Rect::from_x_y_ranges(rect.x_range(), {
        let top = rect.top() + map.mini_y(map.scrolled);
        top..=view.height().mul_add(scale, top)
    });
    let strength = if response.hovered() || response.dragged() { 0.35 } else { 0.18 };
    painter.rect_filled(slider, 0.0, visuals.text_color().gamma_multiply(strength * 0.5));
}

/// Where the text is in the minimap, and the other way round. See the module docs.
#[derive(Debug, Clone, Copy)]
struct Map {
    /// How far the text is scrolled: the top of the view in the text.
    scrolled: f32,
    scale: f32,
    /// How far the minimap is scrolled, in its points.
    offset: f32,
    /// How far the text can be scrolled, and how far the minimap then.
    room: f32,
    excess: f32,
    view_height: f32,
}

impl Map {
    /// `text_height` tall in a view `view_height` tall, scrolled `scrolled`.
    ///
    /// e.g. a text of 1000 rows of 20 (20000 tall) in a view of 500, scrolled to its end (19500): the
    /// minimap is 2000 tall, scrolled 1500 (to its end too).
    fn new(text_height: f32, view_height: f32, scrolled: f32, scale: f32) -> Self {
        let mini_height = text_height * scale;
        let room = (text_height - view_height).max(1.0);
        let fraction = (scrolled / room).clamp(0.0, 1.0);
        let excess = (mini_height - view_height).max(0.0);
        Self { scrolled: scrolled.max(0.0), scale, offset: excess * fraction, room, excess, view_height }
    }

    /// How far the text is to be scrolled for the slider's middle to be at `y` of the minimap. The
    /// slider's top is at `scrolled * (scale - excess / room)`: the text scrolls, and the minimap
    /// with it.
    fn scrolled_for(self, y: f32) -> f32 {
        let along = (self.scale - self.excess / self.room).max(f32::EPSILON);
        let half_slider = self.view_height * self.scale / 2.0;
        ((y - half_slider) / along).clamp(0.0, self.room)
    }

    /// The top of text `y` in the minimap, from its top on screen.
    fn mini_y(self, y: f32) -> f32 {
        y.mul_add(self.scale, -self.offset)
    }

    /// The other way round: the text at `mini_y` of the minimap.
    fn text_y(self, mini_y: f32) -> f32 {
        (mini_y + self.offset) / self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar per run of one color, the whitespace between left out; a tab and a wide char take more
    /// columns.
    #[test]
    fn bars_follow_the_colors() {
        let font = egui::FontId::monospace(10.0);
        let (red, blue) = (egui::Color32::RED, egui::Color32::BLUE);
        let mut line = LayoutJob::default();
        line.append("ab\tc", 0.0, egui::TextFormat::simple(font.clone(), red));
        line.append("日d", 0.0, egui::TextFormat::simple(font, blue));

        let bar = |left, right, color| Bar { left, right, color };
        assert_eq!(bars_of(&line), [bar(0.0, 2.0, red), bar(6.0, 7.0, red), bar(7.0, 10.0, blue)]);
    }

    /// A long text scrolls in the minimap with the text: at the top and at the end together; a
    /// point of it is the same text either way.
    #[test]
    fn the_minimap_scrolls_with_the_text() {
        let scale = ROW / 20.0;
        let at_top = Map::new(20_000.0, 500.0, 0.0, scale);
        assert!(at_top.offset.abs() < f32::EPSILON);
        let at_end = Map::new(20_000.0, 500.0, 19_500.0, scale);
        assert!((at_end.offset - 1500.0).abs() < 0.01, "{}", at_end.offset);

        // The slider put where it is: the text stays.
        let middle = Map::new(20_000.0, 500.0, 9_000.0, scale);
        let slider_middle = middle.mini_y(middle.scrolled) + 500.0 * scale / 2.0;
        assert!((middle.scrolled_for(slider_middle) - 9_000.0).abs() < 0.5, "{}", middle.scrolled_for(slider_middle));

        let short = Map::new(400.0, 500.0, 0.0, scale);
        assert!(short.offset.abs() < f32::EPSILON, "shorter than the view: it does not scroll");
    }
}
