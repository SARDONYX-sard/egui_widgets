// SPDX-FileCopyrightText: (C) 2026 Pawel Jankiewicz, SARDONYX
// SPDX-License-Identifier: MIT
// ref: https://github.com/pjankiewicz/egui-shadcn/tree/fa5ceeed623eea983765fa4f886dd610d8b39470/src/icons
//! Lucide icons rendered as vector strokes.
//!
//! Only the icons used by this app are embedded. Their SVG is in `build/icons.rs`, and `build.rs` makes
//! constants of it: a new icon goes there and in [`Icon`].

use egui::pos2;

/// Lucide icons (ISC License: https://lucide.dev/license).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    ArrowLeft,
    ArrowRight,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    /// Collapse all.
    ChevronsDownUp,
    /// Expand all.
    ChevronsUpDown,
    Columns2,
    Copy,
    Crosshair,
    Diff,
    FilePlus,
    FolderOpen,
    FolderPlus,
    FolderSearch,
    Layers,
    ListTree,
    Lock,
    Logs,
    /// Fit to the view.
    Maximize,
    Pencil,
    Plus,
    RefreshCcw,
    RefreshCwOff,
    /// Replace one (the find bars).
    Replace,
    /// Replace every one.
    ReplaceAll,
    ScanSearch,
    Search,
    /// A gear.
    Settings,
    TextAlignJustify,
    Toolbox,
    Trash,
    Undo2,
    Workflow,
    /// Close, remove.
    X,
    ZoomIn,
    ZoomOut,
}

/// What an icon is drawn with, in the 24x24 view box. Points are `[x, y]`.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Path { closed: bool, points: &'static [[f32; 2]] },
    Circle { center: [f32; 2], radius: f32 },
    Rect { min: [f32; 2], size: [f32; 2], corner: f32 },
}

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// Shows the icon as an 18px image in the foreground color: `ui.add(Icon::Search)`.
impl egui::Widget for Icon {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
        let color = crate::Palette::get(ui.ctx()).text;
        paint_icon(ui.painter(), rect, self, color);
        response
    }
}

/// Paint an icon into `rect` with the given `color`.
///
/// Matches the Lucide default: stroke-width 2, 24×24 viewBox.
pub fn paint_icon(painter: &egui::Painter, rect: egui::Rect, icon: Icon, color: egui::Color32) {
    let scale = rect.width().min(rect.height()) / 24.0;
    let stroke = egui::Stroke::new(2.0 * scale, color);
    let map = |[x, y]: [f32; 2]| pos2(x.mul_add(scale, rect.min.x), y.mul_add(scale, rect.min.y));

    for shape in icon.shapes() {
        match *shape {
            Shape::Path { closed, points } => {
                let points = points.iter().copied().map(map).collect();
                painter.add(if closed {
                    egui::Shape::closed_line(points, stroke)
                } else {
                    egui::Shape::line(points, stroke)
                });
            }
            Shape::Circle { center, radius } => {
                painter.circle_stroke(map(center), radius * scale, stroke);
            }
            Shape::Rect { min, size, corner } => {
                let rect = egui::Rect::from_min_size(map(min), egui::Vec2::from(size) * scale);
                let corner = egui::CornerRadius::same((corner * scale) as u8);
                painter.rect_stroke(rect, corner, stroke, egui::epaint::StrokeKind::Outside);
            }
        }
    }
}

/// The reader of `build.rs`, for its tests.
#[cfg(test)]
#[path = "../../build/svg.rs"]
mod svg;

#[cfg(test)]
mod tests {
    use egui::Pos2;

    use super::*;

    /// Every point of the shapes `icon` paints into a 24x24 rect at the origin.
    fn painted_points(icon: Icon) -> Vec<Pos2> {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = egui::Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(24.0));
            paint_icon(ui.painter(), rect, icon, egui::Color32::WHITE);
        });
        output.textures_delta.clear(); // No renderer to hand the font atlas to.
        let mut points = Vec::new();
        for clipped in &output.shapes {
            match &clipped.shape {
                egui::Shape::Path(path) => points.extend_from_slice(&path.points),
                egui::Shape::LineSegment { points: segment, .. } => points.extend_from_slice(segment),
                _ => {}
            }
        }
        points
    }

    /// The 2nd path of `ArrowRight` (`m12 5 7 7-7 7`, the `>`) starts with a relative `m`: it is from
    /// the origin, and the `>` stays in the 24x24 box instead of going down to the right.
    #[test]
    fn a_relative_move_starts_each_path_from_the_origin() {
        let points = painted_points(Icon::ArrowRight);
        assert!(!points.is_empty());
        let inside = egui::Rect::from_min_size(Pos2::ZERO, egui::Vec2::splat(24.0));
        assert!(points.iter().all(|p| inside.contains(*p)), "{points:?}");
        assert!(points.contains(&pos2(12.0, 5.0)) && points.contains(&pos2(19.0, 12.0)), "{points:?}");
    }
}
