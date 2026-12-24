//! A menu entry in the style of macOS menus: the whole width of the menu, roomy padding, and
//! an accent highlight with light text under the pointer. Replaces egui's menu buttons,
//! whose tight padding and gray hover look dated next to the glass widgets.

use egui::{Color32, Image, Rect, Response, Sense, TextStyle, Ui, Vec2, Widget, WidgetInfo, WidgetText, vec2};

use crate::Palette;

/// Space between the highlight's edge and the text.
const PAD: f32 = 10.0;
const ICON: f32 = 16.0;

/// One entry of a menu or popup list.
#[derive(Debug)]
pub struct MenuItem {
    text: WidgetText,
    icon: Option<Image<'static>>,
    /// Shown dimmed at the right (a key shortcut, a count).
    trailing: Option<String>,
    selected: bool,
    truncated: bool,
    danger: bool,
    glyph: Option<super::icon::Icon>,
    close_on_click: bool,
}

impl MenuItem {
    /// Height of an entry, in points.
    pub const HEIGHT: f32 = 24.0;

    pub fn new(text: impl Into<WidgetText>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            trailing: None,
            selected: false,
            truncated: false,
            danger: false,
            glyph: None,
            close_on_click: false,
        }
    }

    pub const fn glyph(mut self, icon: super::icon::Icon) -> Self {
        self.glyph = Some(icon);
        self
    }

    pub const fn close_on_click(mut self, close: bool) -> Self {
        self.close_on_click = close;
        self
    }

    /// An icon before the text (16 points).
    pub fn icon(mut self, image: Image<'static>) -> Self {
        self.icon = Some(image);
        self
    }

    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// The current choice, or the one the arrow keys are on (a command palette): a quiet fill as wide as
    /// the entry. No check mark: it would move the text of this entry only.
    pub const fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// In a list of a fixed width: a text with too little room ends with `…` (and is shown whole on hover),
    /// so that the trailing text is always whole. Otherwise the entry gets as wide as its texts.
    pub const fn truncated(mut self, truncated: bool) -> Self {
        self.truncated = truncated;
        self
    }

    /// Red text: destructive entries.
    pub const fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

impl Widget for MenuItem {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::get(ui.ctx());
        let lead = if self.icon.is_some() || self.glyph.is_some() { ICON + 8.0 } else { 0.0 };
        let trailing = self.trailing.map(|t| {
            WidgetText::from(t).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Small)
        });
        let trail_w = trailing.as_ref().map_or(0.0, |g| g.size().x + 24.0);
        let around = PAD.mul_add(2.0, lead) + trail_w;

        let (wrap, room) = if self.truncated {
            (egui::TextWrapMode::Truncate, (ui.available_width() - around).max(0.0))
        } else {
            (egui::TextWrapMode::Extend, f32::INFINITY)
        };
        let galley = self.text.into_galley(ui, Some(wrap), room, TextStyle::Button);
        let desired = around + galley.size().x;

        // The full width of the menu, except while the menu measures its content (otherwise
        // every menu would grow to the whole screen).
        let width = if ui.is_sizing_pass() { desired } else { ui.available_width().max(desired) };
        let (rect, mut response) = ui.allocate_exact_size(vec2(width, Self::HEIGHT), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), galley.text()));
        if self.close_on_click && response.clicked() {
            ui.close();
        }
        if galley.elided {
            response = response.on_hover_text(galley.text());
        }
        if !ui.is_rect_visible(rect) {
            return response;
        }
        let enabled = ui.is_enabled();
        let hot = enabled && response.hovered();
        // Quick: a menu is crossed fast, a slow fade would trail behind the pointer.
        let glow = ui.ctx().animate_bool_with_time(response.id.with("hover"), hot, 0.06);
        let painter = ui.painter();
        if self.selected {
            // (Not `control`: white on the white menu of the light theme.)
            painter.rect_filled(rect, 6.0, p.fill2);
        }
        if glow > 0.0 {
            painter.rect_filled(rect, 6.0, p.accent.gamma_multiply(glow * 0.85));
        }
        let color = match () {
            () if !enabled => p.text3,
            () if hot => p.on_accent(),
            () if self.danger => p.danger,
            () => p.text,
        };
        let mut x = rect.left() + PAD;
        if let Some(icon) = self.glyph {
            let at = Rect::from_center_size(egui::pos2(x + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
            super::icon::paint_icon(painter, at, icon, color);
        } else if let Some(icon) = self.icon {
            let at = Rect::from_center_size(egui::pos2(x + ICON / 2.0, rect.center().y), Vec2::splat(ICON));
            let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(110) };
            icon.tint(tint).paint_at(ui, at);
        }
        x += lead;
        painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
        if let Some(t) = trailing {
            let tc = if hot { p.on_accent().gamma_multiply(0.8) } else { p.text3 };
            painter.galley(egui::pos2(rect.right() - PAD - t.size().x, rect.center().y - t.size().y / 2.0), t, tc);
        }
        response
    }
}

/// Add a [`MenuItem`]; closes the menu when clicked. Returns whether it was clicked.
pub fn menu_item(ui: &mut Ui, item: MenuItem) -> bool {
    let clicked = ui.add(item).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an entry draws: where its text is, and the fills.
    fn draw(selected: bool, visuals: egui::Visuals) -> (egui::Pos2, Vec<Color32>) {
        let ctx = egui::Context::default();
        ctx.set_visuals(visuals);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.add(MenuItem::new("Debug").selected(selected));
        });
        output.textures_delta.clear();

        let (mut text, mut fills) = (egui::Pos2::ZERO, Vec::new());
        for shape in &output.shapes {
            match &shape.shape {
                egui::Shape::Text(drawn) if drawn.galley.text() == "Debug" => text = drawn.pos,
                egui::Shape::Rect(rect) => fills.push(rect.fill),
                _ => {}
            }
        }
        (text, fills)
    }

    #[test]
    fn the_choice_is_colored_and_its_text_stays() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let (text, fills) = draw(false, visuals.clone());
            let (chosen_text, chosen_fills) = draw(true, visuals);
            assert_eq!(chosen_text, text);
            assert_eq!(chosen_fills.len(), fills.len() + 1, "{chosen_fills:?}");
        }
    }
}
