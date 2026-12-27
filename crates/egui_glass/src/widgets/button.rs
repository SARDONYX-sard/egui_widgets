//! The push button: frosted, accent (primary) or ghost, with a press animation.

use egui::{Color32, CornerRadius, Response, Role, Sense, TextStyle, Ui, Widget, WidgetInfo, WidgetText, vec2};

use crate::{Palette, paint::lerp};

/// The look of a [`Button`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Variant {
    /// A frosted control.
    #[default]
    Default,
    /// The accent gradient: the main action.
    Primary,
    /// No background until hovered.
    Ghost,
}

/// A push button.
#[derive(Debug)]
pub struct Button {
    text: WidgetText,
    variant: Variant,
    danger: bool,
    small: bool,
    full_width: bool,
    truncate: bool,
    glyph: Option<super::icon::Icon>,
    glyph_color: Option<Color32>,
    selectable: bool,
    selected: bool,
    /// Drawn before the text (alone when the text is empty), with its size in points.
    image: Option<(egui::Image<'static>, egui::Vec2)>,
    min_size: egui::Vec2,
    sense: Sense,
}

impl Button {
    /// Width and height of an icon-only small button.
    pub const SMALL_ICON_WIDTH: f32 = 22.0;

    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            variant: Variant::Default,
            danger: false,
            small: false,
            full_width: false,
            truncate: false,
            glyph: None,
            glyph_color: None,
            selectable: false,
            selected: false,
            image: None,
            min_size: egui::Vec2::ZERO,
            sense: Sense::click(),
        }
    }

    pub fn selectable(selected: bool, text: impl Into<WidgetText>) -> Self {
        Self { selectable: true, selected, ..Self::new(text) }
    }

    pub const fn glyph(mut self, icon: super::icon::Icon) -> Self {
        self.glyph = Some(icon);
        self
    }

    /// The color of the [`Self::glyph`] alone, e.g. green or red for a state. Default: as the text.
    #[inline]
    pub const fn glyph_color(mut self, color: Color32) -> Self {
        self.glyph_color = Some(color);
        self
    }

    pub const fn truncate(mut self) -> Self {
        self.truncate = true;
        self
    }

    pub const fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// A button showing an image (an icon) of `size` points, with no text.
    pub fn image(image: egui::Image<'static>, size: egui::Vec2) -> Self {
        Self::new("").icon(image, size)
    }

    /// An image (an icon) of `size` points before the text.
    pub fn icon(mut self, image: egui::Image<'static>, size: egui::Vec2) -> Self {
        self.image = Some((image, size));
        self
    }

    /// The smallest size the button takes, for rows of equal buttons.
    pub const fn min_size(mut self, size: egui::Vec2) -> Self {
        self.min_size = size;
        self
    }

    pub const fn sense(mut self, sense: Sense) -> Self {
        self.sense = sense;
        self
    }

    pub const fn primary(mut self) -> Self {
        self.variant = Variant::Primary;
        self
    }

    /// Red text: destructive actions (combines with [`Self::ghost`]).
    pub const fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub const fn ghost(mut self) -> Self {
        self.variant = Variant::Ghost;
        self
    }

    pub const fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Shown pressed (a toggle that is on).
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

struct ButtonLayout {
    size: egui::Vec2,
    content: egui::Vec2,
    image_size: egui::Vec2,
    gap: f32,
    galley: std::sync::Arc<egui::Galley>,
}

impl Button {
    /// Measure using the same glyph, font and padding as the painted control.
    pub fn desired_size(&self, ui: &Ui) -> egui::Vec2 {
        self.layout(ui).size
    }

    fn layout(&self, ui: &Ui) -> ButtonLayout {
        let (h, pad, style): (f32, f32, TextStyle) =
            if self.small { (Self::SMALL_ICON_WIDTH, 5.0, TextStyle::Small) } else { (28.0, 10.0, TextStyle::Button) };
        let (wrap, limit) = if self.truncate || self.full_width {
            (
                egui::TextWrapMode::Truncate,
                (2.0_f32.mul_add(-pad, ui.available_width()) - if self.glyph.is_some() { 22.0 } else { 0.0 }).max(1.0),
            )
        } else {
            (egui::TextWrapMode::Extend, f32::INFINITY)
        };
        let galley = self.text.clone().into_galley(ui, Some(wrap), limit, style);
        let image_size = if self.glyph.is_some() {
            egui::Vec2::splat(if self.small { 14.0 } else { 16.0 })
        } else {
            self.image.as_ref().map_or(egui::Vec2::ZERO, |(_, size)| *size)
        };
        let gap = if image_size.x > 0.0 && galley.size().x > 0.0 { 6.0 } else { 0.0 };
        let content = vec2(image_size.x + gap + galley.size().x, image_size.y.max(galley.size().y));
        let width = if self.full_width && !ui.is_sizing_pass() {
            ui.available_width()
        } else if image_size.x > 0.0 && galley.size().x == 0.0 {
            h
        } else {
            f32::mul_add(pad, 2.0, content.x)
        };
        let size = vec2(width, h.max(content.y + 6.0)).max(self.min_size);
        ButtonLayout { size, content, image_size, gap, galley }
    }
}

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        if self.selectable
            && ui.stack().iter().any(|frame| frame.tags().get_downcast::<bool>("glass::combo_item").is_some())
        {
            return ui.add(super::MenuItem::new(self.text).selected(self.selected));
        }
        let p = Palette::get(ui.ctx());
        let ButtonLayout { size, content, image_size, gap, galley } = self.layout(ui);
        let (rect, resp) = ui.allocate_exact_size(size, self.sense);
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), galley.text()));
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let enabled = ui.is_enabled();
        if enabled && self.sense != Sense::hover() && resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let press = ui.ctx().animate_bool_with_time(resp.id.with("press"), resp.is_pointer_button_down_on(), 0.08);
        let rect = rect.shrink2(rect.size() * 0.02 * press);
        // Fades in and out instead of switching: the pointer crossing a tool bar reads calmer.
        let hover = ui.ctx().animate_bool_with_time(
            resp.id.with("hover"),
            enabled && self.sense != Sense::hover() && resp.hovered(),
            0.12,
        );
        let cr = CornerRadius::same(if self.small { 6 } else { 9 });
        let painter = ui.painter();
        let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
        let fg = if self.danger { p.danger } else { p.text };
        let text_color = match self.variant {
            Variant::Primary => {
                let fill = p.accent.gamma_multiply(0.12_f32.mul_add(press, 0.18_f32.mul_add(hover, 0.24)));
                painter.rect_filled(rect, cr, dim(fill));
                fg
            }
            Variant::Ghost => {
                let t = if self.selected { 1.0 } else { hover };
                if t > 0.0 {
                    painter.rect_filled(rect, cr, p.control.gamma_multiply(0.25_f32.mul_add(press, t).min(1.0)));
                }
                fg
            }
            Variant::Default => {
                let fill = if self.selected {
                    p.accent.gamma_multiply(0.12_f32.mul_add(press, 0.18_f32.mul_add(hover, 0.34)))
                } else {
                    lerp(
                        p.control,
                        if p.dark { Color32::from_white_alpha(100) } else { Color32::from_black_alpha(65) },
                        press.mul_add(0.35, hover * 0.65).min(1.0),
                    )
                };
                painter.rect_filled(rect, cr, dim(fill));
                fg
            }
        };
        let left = rect.center().x - content.x / 2.0;
        if resp.has_focus() {
            painter.rect_stroke(rect, cr, egui::Stroke::new(1.5, p.accent), egui::StrokeKind::Inside);
        }
        if let Some(icon) = self.glyph {
            let at = egui::Rect::from_min_size(egui::pos2(left, rect.center().y - image_size.y / 2.0), image_size);
            super::icon::paint_icon(painter, at, icon, dim(self.glyph_color.unwrap_or(text_color)));
        } else if let Some((image, _)) = self.image {
            let at = egui::Rect::from_min_size(egui::pos2(left, rect.center().y - image_size.y / 2.0), image_size);
            let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(100) };
            image.tint(tint).paint_at(ui, at);
        }
        let pos = egui::pos2(left + image_size.x + gap, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, dim(text_color));
        resp
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn the_glyph_color_is_of_the_glyph_alone() {
        let color = Color32::from_rgb(1, 2, 3);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.add(Button::new("Result").glyph(crate::widgets::icon::Icon::Check).glyph_color(color));
        });
        output.textures_delta.clear();

        let color = format!("{color:?}");
        let (texts, others): (Vec<_>, Vec<_>) =
            output.shapes.iter().map(|clipped| &clipped.shape).partition(|shape| matches!(shape, egui::Shape::Text(_)));
        assert!(others.iter().any(|shape| format!("{shape:?}").contains(&color)), "{others:?}");
        assert!(!texts.is_empty() && texts.iter().all(|shape| !format!("{shape:?}").contains(&color)));
    }

    #[test]
    fn measured_actions_fit_their_full_label_and_use_the_requested_height() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            for text in ["Auto Detect", "Normalize", "Import/Export"] {
                let button =
                    Button::new(text).glyph(crate::widgets::icon::Icon::FolderSearch).min_size(vec2(90.0, 40.0));
                let expected = button.desired_size(ui);
                assert!(!button.layout(ui).galley.elided);
                assert_eq!(ui.add(button).rect.size(), expected);
                assert!(expected.y >= 40.0);
            }
        })
        .drop_without_applying_deltas();
    }
}
