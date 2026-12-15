//! Controls with state: segmented control (sliding thumb), switch (sliding knob), search field.
//! The thumb and knob are animated so a change reads as motion, not as a jump.

use egui::{
    Color32, CornerRadius, Margin, Response, RichText, Role, Sense, Stroke, TextStyle, Ui, Widget, WidgetInfo,
    WidgetText, pos2, vec2,
};

use super::Button;
use crate::Palette;

/// A segmented control: one of `labels`, with a sliding thumb. Returns whether it changed.
pub fn segmented<S: AsRef<str>>(ui: &mut Ui, id_salt: &str, value: &mut usize, labels: &[S], small: bool) -> Response {
    segmented_with(ui, id_salt, value, labels, &[], small)
}

/// [`segmented`] where segment `i` can be chosen only if `enabled[i]` (missing: enabled).
pub fn segmented_with<S: AsRef<str>>(
    ui: &mut Ui,
    id_salt: &str,
    value: &mut usize,
    labels: &[S],
    enabled: &[bool],
    small: bool,
) -> Response {
    let on = |i: usize| enabled.get(i).copied().unwrap_or(true);
    let p = Palette::get(ui.ctx());
    let style = if small { TextStyle::Small } else { TextStyle::Button };
    let (h, pad) = if small { (22.0, 10.0) } else { (28.0, 14.0) };
    let galleys: Vec<_> = labels
        .iter()
        .map(|l| {
            WidgetText::from(RichText::new(l.as_ref()).strong()).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                style.clone(),
            )
        })
        .collect();
    let widest = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
    #[expect(clippy::cast_precision_loss, reason = "few segments")]
    let n = labels.len().max(1) as f32;
    // Tight on room: give up padding before width (the caller may scroll what is left).
    // Whole points: a fraction over the room left shows a scroll bar for nothing.
    let seg_w = f32::mul_add(pad, 2.0, widest).min(((ui.available_width() - 4.0) / n).max(widest + 8.0)).floor();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(f32::mul_add(seg_w, n, 4.0), h), Sense::click());
    let id = ui.make_persistent_id(id_salt);
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos()
    {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped index")]
        let i = (((pos.x - rect.left() - 2.0) / seg_w).floor().max(0.0) as usize).min(labels.len().saturating_sub(1));
        if i != *value && on(i) {
            *value = i;
            resp.mark_changed();
        }
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(8), p.fill2);
        #[expect(clippy::cast_precision_loss, reason = "few segments")]
        let x = ui.ctx().animate_value_with_time(id, *value as f32, 0.2);
        let thumb = egui::Rect::from_min_size(
            pos2(x.mul_add(seg_w, rect.left() + 2.0), rect.top() + 2.0),
            vec2(seg_w, h - 4.0),
        );
        painter.add(
            egui::Shadow { offset: [0, 1], blur: 3, spread: 0, color: p.shadow.gamma_multiply(0.5) }.as_shape(thumb, 6),
        );
        let thumb_fill = if p.dark { Color32::from_white_alpha(32) } else { Color32::from_white_alpha(150) };
        painter.rect_filled(thumb, CornerRadius::same(6), thumb_fill);
        let hover_i = resp.hover_pos().map(|pos| ((pos.x - rect.left() - 2.0) / seg_w).floor());
        for (i, g) in galleys.into_iter().enumerate() {
            #[expect(clippy::cast_precision_loss, reason = "few segments")]
            let fi = i as f32;
            let c = egui::Rect::from_min_size(pos2(fi.mul_add(seg_w, rect.left() + 2.0), rect.top()), vec2(seg_w, h))
                .center();
            let color = if !on(i) && i != *value {
                p.text3.gamma_multiply(0.6)
            } else if i == *value || hover_i == Some(fi) {
                p.text
            } else {
                p.text2
            };
            painter.galley(c - g.size() / 2.0, g, color);
        }
    }
    resp
}

/// A macOS switch with a label on its right.
#[derive(Debug)]
pub struct Switch<'a> {
    on: &'a mut bool,
    label: WidgetText,
}

impl<'a> Switch<'a> {
    pub fn new(on: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self { on, label: label.into() }
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::get(ui.ctx());
        let galley = self.label.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
        let track = vec2(36.0, 22.0);
        let gap = if galley.size().x > 0.0 { 8.0 } else { 0.0 };
        let size = vec2(track.x + gap + galley.size().x, track.y.max(galley.size().y));
        let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
        if resp.clicked() {
            *self.on = !*self.on;
            resp.mark_changed();
        }
        resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *self.on, galley.text()));
        if ui.is_rect_visible(rect) {
            let t = ui.ctx().animate_bool_with_time(resp.id, *self.on, 0.18);
            let tr = egui::Rect::from_min_size(pos2(rect.left(), rect.center().y - track.y / 2.0), track);
            let painter = ui.painter();
            let enabled = ui.is_enabled();
            let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.11);
            let hover = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.14);
            paint_switch(painter, &p, tr, t, press, hover);
            if resp.has_focus() {
                painter.rect_stroke(tr.expand(2.0), 13, Stroke::new(1.5, p.accent), egui::StrokeKind::Outside);
            }
            if enabled && resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let text_color = if enabled { p.text2 } else { p.text3 };
            painter.galley(pos2(tr.right() + gap, rect.center().y - galley.size().y / 2.0), galley, text_color);
        }
        resp
    }
}

/// Translucent capsule with a recessed track and a raised, illuminated lens.
fn paint_switch(painter: &egui::Painter, p: &Palette, tr: egui::Rect, t: f32, press: f32, hover: f32) {
    let white = Color32::from_white_alpha;
    let black = Color32::from_black_alpha;
    let rim = if p.dark { white(66) } else { black(45) };
    let neutral = if p.dark { white(44) } else { black(40) };
    let track = crate::paint::lerp(neutral, p.accent, t);
    painter.rect_filled(tr.translate(vec2(0.0, 0.7)), 11, white(24));
    painter.rect_filled(tr, 11, track);
    painter.rect_stroke(tr, 11, Stroke::new(0.8, rim), egui::StrokeKind::Inside);
    painter.with_clip_rect(tr.with_max_y(tr.center().y)).rect_stroke(
        tr.shrink(0.8),
        10,
        Stroke::new(1.2, black(42)),
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(tr.shrink(1.0), 10, white(22).gamma_multiply(hover));

    // Keep the outer edge anchored while the thumb widens on press.
    let inset = press.mul_add(1.8, 11.0);
    let x = egui::lerp((tr.left() + inset)..=(tr.right() - inset), t);
    let lens = egui::Rect::from_center_size(pos2(x, tr.center().y), vec2(press.mul_add(3.6, 18.0), 18.0));
    painter.rect_filled(lens.translate(vec2(0.0, 1.2)).expand(0.8), 10, black(42));
    painter.rect_filled(lens.translate(vec2(0.0, 0.6)).expand(0.3), 10, black(55));
    painter.rect_filled(lens, 9, white(210));
    painter.rect_stroke(lens, 9, Stroke::new(1.0, white(245)), egui::StrokeKind::Inside);
    painter.with_clip_rect(lens.with_max_y(lens.center().y)).rect_filled(lens.shrink(1.2), 8, white(115));
    painter.with_clip_rect(lens.with_min_y(lens.center().y)).rect_stroke(
        lens.shrink(1.0),
        8,
        Stroke::new(1.2, track.gamma_multiply(0.33)),
        egui::StrokeKind::Inside,
    );
}

/// The field's height in points.
const SEARCH_H: f32 = 24.0;

/// A search field with its magnifier and text centered on the same line.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let p = Palette::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width.max(60.0), SEARCH_H), Sense::hover());
    ui.painter().rect_filled(rect, 7.0, p.fill2);
    let mid = rect.center().y;
    // Magnifier: a ring and a handle.
    let c = egui::pos2(rect.left() + 13.0, mid - 1.0);
    let stroke = Stroke::new(1.4, p.text2);
    ui.painter().circle_stroke(c, 4.2, stroke);
    ui.painter().line_segment([c + vec2(3.0, 3.0), c + vec2(6.5, 6.5)], stroke);

    let row = ui.text_style_height(&egui::TextStyle::Body);
    let clear_w = if text.is_empty() { 0.0 } else { 22.0 };
    let left = rect.left() + 26.0;
    let right = rect.right() - 6.0 - clear_w;
    let top = mid - row / 2.0;
    let place = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right.max(left), top + row));
    let resp = ui.put(
        place,
        egui::TextEdit::singleline(text)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .hint_text(RichText::new(hint).color(p.text3))
            .desired_width(place.width()),
    );
    if clear_w > 0.0 {
        let at = egui::Rect::from_center_size(egui::pos2(rect.right() - 6.0 - clear_w / 2.0, mid), vec2(20.0, 20.0));
        if ui.put(at, Button::new("✕").ghost().small()).clicked() {
            text.clear();
        }
    }
    resp
}

/// Native checkbox interaction with a quiet, neutral glass indicator.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: impl Into<WidgetText>) -> Response {
    let p = Palette::get(ui.ctx());
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let fill = if *checked {
            p.accent
        } else if p.dark {
            Color32::from_white_alpha(38)
        } else {
            Color32::from_black_alpha(24)
        };
        for state in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.6, if *checked { p.on_accent() } else { p.text });
            state.corner_radius = CornerRadius::same(4);
        }
        ui.checkbox(checked, label)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_has_a_stable_track_and_a_clickable_label() {
        for palette in [Palette::light(), Palette::dark()] {
            let ctx = egui::Context::default();
            palette.install_over(&ctx, egui::Visuals::default());
            let mut on = false;
            let mut bounds = egui::Rect::NOTHING;
            for pressed in [None, Some(true), Some(false), None] {
                let mut input = egui::RawInput::default();
                if let Some(pressed) = pressed {
                    let pos = bounds.right_center() - vec2(4.0, 0.0);
                    input.events.push(egui::Event::PointerMoved(pos));
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                ctx.run_ui(input, |ui| {
                    let response = ui.add(Switch::new(&mut on, "Auto run"));
                    if bounds.is_positive() {
                        assert_eq!(bounds, response.rect);
                    }
                    bounds = response.rect;
                    assert!(bounds.width() > 36.0 && bounds.height() >= 22.0);
                })
                .drop_without_applying_deltas();
            }
            assert!(on);
        }
    }
}
