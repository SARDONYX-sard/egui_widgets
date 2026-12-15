//! Resize handles for a window without OS decorations.

use egui::{CursorIcon, Rect, ResizeDirection, Sense, Ui, ViewportCommand, pos2};

const EDGE: f32 = 5.0;

/// The application area below the custom title bar, inside the resize handles.
pub fn client_rect(ctx: &egui::Context, title_bottom: f32) -> Rect {
    let mut rect = ctx.content_rect();
    if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
        rect = rect.shrink(EDGE);
    }
    rect.min.y = title_bottom;
    rect
}

/// Register the application client area once per UI pass. None means native decorations.
pub fn set_client_area(ctx: &egui::Context, title_bottom: Option<f32>) {
    let rect = title_bottom.map_or_else(|| ctx.content_rect(), |bottom| client_rect(ctx, bottom));
    let key = egui::Id::unique(("egui_glass.client_area", ctx.viewport_id()));
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| data.insert_temp(key, (rect, pass)));
}

/// Current client area, or the full content rect if no custom chrome registered this pass.
pub fn client_area(ctx: &egui::Context) -> Rect {
    let key = egui::Id::unique(("egui_glass.client_area", ctx.viewport_id()));
    let viewport = ctx.content_rect();
    ctx.data(|data| data.get_temp::<(Rect, u64)>(key))
        .filter(|(_, pass)| *pass == ctx.cumulative_pass_nr())
        .map_or(viewport, |(rect, _)| rect.intersect(viewport))
}

/// Invisible edges and corners that resize a window without decorations.
/// Call last, so they are on top.
pub fn resize_edges(ui: &mut Ui, rect: Rect) {
    if ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let edges = super::frame_ui(ui, rect);
    let e = EDGE;
    let c = 12.0;
    let (l, r, t, b) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let zones = [
        (Rect::from_min_max(pos2(l, t), pos2(l + c, t + c)), ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
        (Rect::from_min_max(pos2(r - c, t), pos2(r, t + c)), ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
        (Rect::from_min_max(pos2(l, b - c), pos2(l + c, b)), ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        (Rect::from_min_max(pos2(r - c, b - c), pos2(r, b)), ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
        (Rect::from_min_max(pos2(l + c, t), pos2(r - c, t + e)), ResizeDirection::North, CursorIcon::ResizeVertical),
        (Rect::from_min_max(pos2(l + c, b - e), pos2(r - c, b)), ResizeDirection::South, CursorIcon::ResizeVertical),
        (Rect::from_min_max(pos2(l, t + c), pos2(l + e, b - c)), ResizeDirection::West, CursorIcon::ResizeHorizontal),
        (Rect::from_min_max(pos2(r - e, t + c), pos2(r, b - c)), ResizeDirection::East, CursorIcon::ResizeHorizontal),
    ];
    for (k, (zone, dir, cursor)) in zones.into_iter().enumerate() {
        let resp = edges.interact(zone, egui::Id::unique(("resize_edge", k)), Sense::drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Context, Event, PointerButton, RawInput, vec2};

    use super::*;

    #[test]
    fn settings_leave_window_controls_interactive_and_close_on_the_backdrop() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 700.0));
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0));
        let mut open = true;
        let mut dragged = false;
        let mut minimized = false;
        let mut resized = false;
        let mut frame = |pos, pressed: Option<bool>| {
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                });
            }
            let input = RawInput { screen_rect: Some(rect), events, ..Default::default() };
            let output = ctx.run_ui(input, |ui| {
                let mut bar = crate::chrome::frame_ui(ui, title);
                crate::chrome::drag_region(&bar, title);
                bar.with_layout(egui::Layout::right_to_left(egui::Align::Min), crate::chrome::caption_buttons);
                set_client_area(ui.ctx(), Some(title.bottom()));
                crate::GlassWindow::new("settings", "Settings").modal(0.8).show(ui.ctx(), &mut open, |_| {});
                resize_edges(ui, rect);
            });
            for cmd in output.viewport_output.values().flat_map(|v| &v.commands) {
                dragged |= matches!(cmd, ViewportCommand::StartDrag);
                minimized |= matches!(cmd, ViewportCommand::Minimized(true));
                resized |= matches!(cmd, ViewportCommand::BeginResize(ResizeDirection::East));
            }
            output.drop_without_applying_deltas();
            open
        };
        let start = title.center();
        let end = start + vec2(40.0, 0.0);
        assert!(frame(start, None));
        assert!(frame(start, None));
        assert!(frame(start, Some(true)));
        assert!(frame(end, None));
        assert!(frame(end, Some(false)));
        let minimize = pos2(885.0, 17.0);
        assert!(frame(minimize, Some(true)));
        assert!(frame(minimize, Some(false)));
        let edge = pos2(998.0, 350.0);
        assert!(frame(edge, Some(true)));
        assert!(frame(edge, Some(false)));
        let outside = pos2(50.0, 350.0);
        assert!(frame(outside, Some(true)));
        assert!(!frame(outside, Some(false)));
        assert!(dragged);
        assert!(minimized);
        assert!(resized);
    }
}
