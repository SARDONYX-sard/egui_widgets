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
    selected: bool,
    /// Drawn before the text (alone when the text is empty), with its size in points.
    image: Option<(egui::Image<'static>, egui::Vec2)>,
    min_size: egui::Vec2,
    sense: Sense,
}

impl Button {
    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            variant: Variant::Default,
            danger: false,
            small: false,
            selected: false,
            image: None,
            min_size: egui::Vec2::ZERO,
            sense: Sense::click(),
        }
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

impl Widget for Button {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::get(ui.ctx());
        let (h, pad, style): (f32, f32, TextStyle) =
            if self.small { (22.0, 8.0, TextStyle::Small) } else { (32.0, 15.0, TextStyle::Button) };
        let galley = self.text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, style);
        let image_size = self.image.as_ref().map_or(egui::Vec2::ZERO, |(_, size)| *size);
        let gap = if image_size.x > 0.0 && galley.size().x > 0.0 { 6.0 } else { 0.0 };
        let content = vec2(image_size.x + gap + galley.size().x, image_size.y.max(galley.size().y));
        let size = vec2(content.x + pad * 2.0, h.max(content.y + 6.0)).max(self.min_size);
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
                let fill = p.accent.gamma_multiply(0.24 + 0.18 * hover + 0.12 * press);
                painter.rect_filled(rect, cr, dim(fill));
                fg
            }
            Variant::Ghost => {
                let t = if self.selected { 1.0 } else { hover };
                if t > 0.0 {
                    painter.rect_filled(rect, cr, p.control.gamma_multiply((t + 0.25 * press).min(1.0)));
                }
                fg
            }
            Variant::Default => {
                let fill = if self.selected {
                    p.accent.gamma_multiply(0.34 + 0.18 * hover + 0.12 * press)
                } else {
                    lerp(
                        p.control,
                        if p.dark { Color32::from_white_alpha(100) } else { Color32::from_black_alpha(65) },
                        (hover * 0.65 + press * 0.35).min(1.0),
                    )
                };
                painter.rect_filled(rect, cr, dim(fill));
                fg
            }
        };
        let left = rect.center().x - content.x / 2.0;
        if let Some((image, _)) = self.image {
            let at = egui::Rect::from_min_size(egui::pos2(left, rect.center().y - image_size.y / 2.0), image_size);
            let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(100) };
            image.tint(tint).paint_at(ui, at);
        }
        let pos = egui::pos2(left + image_size.x + gap, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, dim(text_color));
        resp
    }
}
