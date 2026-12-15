//! Glass controls for forms and editors.
mod alert_dialog;
mod select;
mod table;
mod text;
mod theme {
    pub(super) use egui_glass::{Palette, paint::lerp as interpolate_color};
    pub(super) const fn popup_shadow() -> egui::Shadow {
        egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: egui::Color32::from_black_alpha(52) }
    }
    pub(super) fn with_alpha(c: egui::Color32, a: u8) -> egui::Color32 {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        egui::Color32::from_rgba_unmultiplied(r, g, b, a)
    }
    pub(super) fn paint_focus_ring(painter: &egui::Painter, rect: egui::Rect, radius: f32, color: egui::Color32) {
        painter.rect_stroke(
            rect.expand(1.0),
            radius,
            egui::Stroke::new(1.5, color.gamma_multiply(0.55)),
            egui::StrokeKind::Outside,
        );
    }
}

pub use self::{
    alert_dialog::{AlertDialog, AlertDialogChoice},
    select::ComboBox,
    table::TableHead,
    text::{Label, NumberInput, TextEdit, field_label, field_row},
};

pub use egui_glass::{
    Palette,
    widgets::{Button, MenuItem, Switch, icon, icon::Icon, tabs},
};

pub fn menu_button<R>(
    ui: &mut egui::Ui,
    button: Button,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let response = ui.add(button);
    let inner = egui::Popup::menu(&response).show(contents).map(|shown| shown.inner);
    egui::InnerResponse::new(inner, response)
}

/// A glass checkbox with mixed-state support for tree headers.
#[derive(Debug)]
pub struct Checkbox<'a> {
    checked: &'a mut bool,
    text: egui::WidgetText,
    mixed: bool,
}

impl<'a> Checkbox<'a> {
    pub fn new(checked: &'a mut bool, text: impl Into<egui::WidgetText>) -> Self {
        Self { checked, text: text.into(), mixed: false }
    }

    pub fn without_text(checked: &'a mut bool) -> Self {
        Self::new(checked, "")
    }

    pub const fn indeterminate(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
}

impl egui::Widget for Checkbox<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        if self.mixed {
            ui.add(egui::Checkbox::new(self.checked, self.text).indeterminate(true))
        } else {
            egui_glass::widgets::checkbox(ui, self.checked, self.text)
        }
    }
}

/// Keeps egui's keyboard and numeric input behavior with a glass track and accent fill.
#[must_use]
pub struct Slider<'a>(egui::Slider<'a>);

impl std::fmt::Debug for Slider<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slider").finish_non_exhaustive()
    }
}

impl<'a> Slider<'a> {
    pub fn new<N: egui::emath::Numeric>(value: &'a mut N, range: std::ops::RangeInclusive<N>) -> Self {
        Self(egui::Slider::new(value, range).trailing_fill(true))
    }

    pub fn show_value(self, show: bool) -> Self {
        Self(self.0.show_value(show))
    }
}

impl egui::Widget for Slider<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let palette = Palette::get(ui.ctx());
        ui.scope(|ui| {
            let v = ui.visuals_mut();
            v.selection.bg_fill = palette.accent;
            v.widgets.inactive.bg_fill = palette.fill2;
            v.widgets.inactive.fg_stroke = egui::Stroke::new(1.5, palette.text);
            v.widgets.hovered.bg_fill = palette.control;
            v.widgets.active.bg_fill = palette.accent;
            ui.add(self.0)
        })
        .inner
    }
}
