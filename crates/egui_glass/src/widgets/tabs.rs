//! Translucent surfaces and segmented tabs adapted from moon_vfs/egui_glass
//! (MIT OR Apache-2.0). Colors follow the host's egui visuals.

use egui::{Color32, Frame, Id, Response, RichText, Sense, Stroke, Ui, WidgetText, vec2};

/// A tinted surface with a fine highlight at the edge.
pub fn surface(fill: Color32) -> Frame {
    Frame::NONE
        .fill(fill.gamma_multiply(0.88))
        .corner_radius(9)
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(32)))
        .inner_margin(6)
}

/// Draw a sliding selection behind individually focusable tab labels.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, salt: &str, current: &mut T, items: &[(T, &str)]) -> Response {
    let id = ui.make_persistent_id(salt);
    let dark = ui.visuals().dark_mode;
    let track = if dark { Color32::from_white_alpha(16) } else { Color32::from_black_alpha(16) };
    let previous = *current;
    let mut response = Frame::NONE
        .fill(track)
        .corner_radius(9)
        .inner_margin(2)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                let thumb = ui.painter().add(egui::Shape::Noop);
                for &(value, label) in items {
                    let galley = WidgetText::from(RichText::new(label).strong()).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    );
                    let (rect, tab) = ui
                        .allocate_exact_size((galley.size() + vec2(26.0, 12.0)).max(vec2(56.0, 32.0)), Sense::click());
                    let selected = previous == value;
                    tab.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), selected, label)
                    });
                    if selected {
                        let x = slide(ui, id.with("x"), rect.left() - ui.min_rect().left());
                        let w = slide(ui, id.with("width"), rect.width());
                        let mut highlight = rect;
                        highlight.min.x = ui.min_rect().left() + x;
                        highlight.max.x = highlight.min.x + w;
                        let fill = if dark { Color32::from_white_alpha(38) } else { Color32::from_white_alpha(185) };
                        ui.painter().set(thumb, egui::Shape::rect_filled(highlight, 7, fill));
                    }
                    if tab.clicked() && !selected {
                        *current = value;
                    }
                    let color = if selected || tab.hovered() || tab.has_focus() {
                        ui.visuals().strong_text_color()
                    } else {
                        ui.visuals().text_color()
                    };
                    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, color);
                }
            });
        })
        .response;
    if *current != previous {
        response.mark_changed();
    }
    response
}

fn slide(ui: &Ui, id: Id, target: f32) -> f32 {
    ui.ctx().animate_value_with_time(id, target, ui.style().animation_time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_changes_only_the_target_group() {
        let ctx = egui::Context::default();
        let mut direction = true;
        let mut format = true;
        let mut changed = false;
        let mut target = egui::Pos2::ZERO;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerMoved(target));
                input.events.push(egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            ctx.run_ui(input, |ui| {
                let response = tabs(ui, "direction", &mut direction, &[(true, "Import"), (false, "Export")]);
                changed |= response.changed();
                target = response.rect.right_center() - vec2(10.0, 0.0);
                tabs(ui, "format", &mut format, &[(true, "DMerge"), (false, "Pandora")]);
            })
            .drop_without_applying_deltas();
        }
        assert!(changed && !direction);
        assert!(format);
    }
}
