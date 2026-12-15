//! A title bar drawn by the app: Windows caption buttons or macOS traffic lights, and the
//! drag region that moves the window.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, ViewportCommand, pos2, vec2};

use crate::Palette;

/// Where the window buttons are, without OS decorations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WindowControls {
    /// Minimize, maximize and close on the right.
    #[default]
    Windows,
    /// Traffic lights on the left.
    Mac,
}

/// Windows caption buttons (minimize, maximize/restore, close), right to left.
/// Call in a right-to-left layout; they fill the height of the row.
pub fn caption_buttons(ui: &mut Ui) {
    let p = Palette::get(ui.ctx());
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let h = ui.available_height();
    let prev = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 0.0;
    for k in 0..3 {
        let (rect, resp) = ui.allocate_exact_size(vec2(46.0, h), Sense::click());
        let painter = ui.painter();
        let close = k == 0;
        let hover = resp.hovered();
        let mut fg = p.text;
        if hover {
            let bg = if close { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { p.fill2 };
            let cr = if close { CornerRadius { ne: 12, ..CornerRadius::ZERO } } else { CornerRadius::ZERO };
            let cr = if maximized { CornerRadius::ZERO } else { cr };
            painter.rect_filled(rect, cr, bg);
            if close {
                fg = Color32::WHITE;
            }
        }
        let c = rect.center();
        let s = Stroke::new(1.0, fg);
        match k {
            0 => {
                painter.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
                painter.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
            }
            1 if maximized => {
                painter.rect_stroke(
                    Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)),
                    1,
                    s,
                    egui::StrokeKind::Middle,
                );
                painter.line_segment([c + vec2(-2.0, -5.0), c + vec2(5.0, -5.0)], s);
                painter.line_segment([c + vec2(5.0, -5.0), c + vec2(5.0, 2.0)], s);
            }
            1 => {
                painter.rect_stroke(Rect::from_center_size(c, vec2(10.0, 10.0)), 1, s, egui::StrokeKind::Middle);
            }
            _ => {
                painter.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], s);
            }
        }
        if resp.clicked() {
            let cmd = match k {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maximized),
                _ => ViewportCommand::Minimized(true),
            };
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
    ui.spacing_mut().item_spacing.x = prev;
}

/// macOS traffic lights: close, minimize, maximize.
pub fn traffic_lights(ui: &mut Ui) {
    let size = vec2(8.0_f32.mul_add(2.0, 12.0 * 3.0), 14.0);
    let (rect, group) = ui.allocate_exact_size(size, Sense::hover());
    let hovered = ui.rect_contains_pointer(rect.expand(4.0));
    let colors =
        [Color32::from_rgb(0xff, 0x5f, 0x57), Color32::from_rgb(0xfe, 0xbc, 0x2e), Color32::from_rgb(0x28, 0xc8, 0x40)];
    let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
    let focused = ui.ctx().input(|i| i.viewport().focused.unwrap_or(true));
    for (k, color) in colors.into_iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "3 buttons")]
        let c = pos2((k as f32).mul_add(20.0, rect.left() + 6.0), rect.center().y);
        let r = Rect::from_center_size(c, vec2(14.0, 14.0));
        let resp = ui.interact(r, group.id.with(k), Sense::click());
        let painter = ui.painter();
        let color = if focused || hovered { color } else { Color32::from_gray(128).gamma_multiply(0.5) };
        painter.circle_filled(c, 6.0, color);
        painter.circle_stroke(c, 6.0, Stroke::new(0.5, Color32::from_black_alpha(50)));
        if hovered {
            let s = Stroke::new(1.2, Color32::from_black_alpha(150));
            match k {
                0 => {
                    painter.line_segment([c + vec2(-2.5, -2.5), c + vec2(2.5, 2.5)], s);
                    painter.line_segment([c + vec2(-2.5, 2.5), c + vec2(2.5, -2.5)], s);
                }
                1 => {
                    painter.line_segment([c + vec2(-3.0, 0.0), c + vec2(3.0, 0.0)], s);
                }
                _ => {
                    painter.line_segment([c + vec2(-3.0, 0.0), c + vec2(3.0, 0.0)], s);
                    painter.line_segment([c + vec2(0.0, -3.0), c + vec2(0.0, 3.0)], s);
                }
            }
        }
        if resp.clicked() {
            let cmd = match k {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Minimized(true),
                _ => ViewportCommand::Maximized(!maximized),
            };
            ui.ctx().send_viewport_cmd(cmd);
        }
    }
}

/// Makes `rect` move the window when dragged, and maximize it when double-clicked.
/// Call before adding the widgets on top of it.
pub fn drag_region(ui: &Ui, rect: Rect) {
    let resp = ui.interact(rect, ui.scope_id().with("drag_region"), Sense::click_and_drag());
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if resp.double_clicked() {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    }
}
