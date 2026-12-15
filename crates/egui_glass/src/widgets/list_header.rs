//! A sortable header over a hand-painted list (the side panel's tabs): column titles that
//! sort on click (again: reverse), and the column x ranges the rows paint into, so header
//! and rows always line up.

use egui::{Align2, Rangef, Rect, Sense, TextStyle, Ui, vec2};

use crate::Palette;

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Width {
    /// Points.
    Fixed(f32),
    /// A share of the row (0..1): for text such as mod names that should grow with the pane.
    Share(f32),
    /// What the other columns leave (one column per header).
    Fill,
}

#[derive(Debug, Clone, Copy)]
pub struct Column<'a> {
    pub title: &'a str,
    pub width: Width,
    /// Sorting by this column is offered.
    pub sortable: bool,
}

impl<'a> Column<'a> {
    pub const fn new(title: &'a str, width: Width) -> Self {
        Self { title, width, sortable: true }
    }

    /// A column that does not sort (a button column).
    pub const fn fixed(mut self) -> Self {
        self.sortable = false;
        self
    }
}

/// The sort order of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortBy {
    pub column: usize,
    pub descending: bool,
}

impl SortBy {
    pub const fn new(column: usize, descending: bool) -> Self {
        Self { column, descending }
    }

    /// `ordering` reversed when descending.
    pub const fn apply(self, ordering: std::cmp::Ordering) -> std::cmp::Ordering {
        if self.descending { ordering.reverse() } else { ordering }
    }
}

const HEADER_H: f32 = 22.0;
/// Space between columns.
pub const COLUMN_GAP: f32 = 8.0;

/// The x ranges of `columns` within `row` (left to right).
pub fn column_ranges(row: Rangef, columns: &[Column<'_>]) -> Vec<Rangef> {
    let total = row.span();
    let gaps = COLUMN_GAP * columns.len().saturating_sub(1) as f32;
    let width = |c: &Column<'_>| match c.width {
        Width::Fixed(w) => w,
        Width::Share(s) => total * s,
        Width::Fill => 0.0,
    };
    let taken: f32 = columns.iter().map(width).sum();
    let fill = (total - taken - gaps).max(0.0);
    let mut x = row.min;
    columns
        .iter()
        .map(|c| {
            let w = if c.width == Width::Fill { fill } else { width(c) };
            let range = Rangef::new(x, x + w);
            x += w + COLUMN_GAP;
            range
        })
        .collect()
}

/// Paint the header across the available width; returns the column ranges and whether the
/// order changed.
pub fn list_header(ui: &mut Ui, columns: &[Column<'_>], sort: &mut SortBy) -> (Vec<Rangef>, bool) {
    let p = Palette::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_H), Sense::hover());
    // Room on the right for the list's floating scroll bar, which covers the rows' last pixels.
    let ranges = column_ranges(Rangef::new(rect.left() + 6.0, rect.right() - 14.0), columns);
    let font = TextStyle::Small.resolve(ui.style());
    let mut changed = false;
    for (i, (column, range)) in columns.iter().zip(&ranges).enumerate() {
        let cell = Rect::from_x_y_ranges(*range, rect.y_range());
        let id = ui.scope_id().with(("list_header", i));
        let response = ui.interact(cell, id, if column.sortable { Sense::click() } else { Sense::hover() });
        let active = sort.column == i;
        let color = if active || response.hovered() { p.text } else { p.text3 };
        let arrow = match (active, sort.descending) {
            (false, _) => "",
            (true, false) => " ⏶",
            (true, true) => " ⏷",
        };
        ui.painter().with_clip_rect(cell).text(
            cell.left_center(),
            Align2::LEFT_CENTER,
            format!("{}{arrow}", column.title),
            font.clone(),
            color,
        );
        if response.clicked() {
            *sort = if active { SortBy::new(i, !sort.descending) } else { SortBy::new(i, false) };
            changed = true;
        }
    }
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, p.line));
    (ranges, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_takes_what_the_others_leave() {
        let cols =
            [Column::new("a", Width::Fill), Column::new("b", Width::Share(0.25)), Column::new("c", Width::Fixed(40.0))];
        let r = column_ranges(Rangef::new(0.0, 216.0), &cols);
        assert_eq!(r[1].span(), 54.0);
        assert_eq!(r[2], Rangef::new(176.0, 216.0));
        assert_eq!(r[0], Rangef::new(0.0, 216.0 - 54.0 - 40.0 - 16.0));
    }

    #[test]
    fn descending_reverses() {
        use std::cmp::Ordering;
        assert_eq!(SortBy::new(0, true).apply(Ordering::Less), Ordering::Greater);
    }
}
