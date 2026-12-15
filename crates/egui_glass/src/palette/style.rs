//! How a [`Palette`] becomes egui's style. Everything egui would draw on its own (panels,
//! windows, text edits) is restyled here, so stock widgets blend in with the glass ones.

use egui::{Color32, CornerRadius, FontId, Margin, Shadow, Stroke, Style, TextStyle, Theme, Visuals, vec2};

use super::Palette;

impl Palette {
    fn style(&self, base: &Style, mut v: Visuals) -> Style {
        let mut s = base.clone();
        v.dark_mode = self.dark;
        let r7 = CornerRadius::same(7);
        v.override_text_color = Some(self.text);
        v.weak_text_color = Some(self.text3);
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = self.glass_strong;
        v.window_stroke =
            Stroke::new(1.0, if self.dark { Color32::from_white_alpha(38) } else { Color32::from_black_alpha(35) });
        v.window_corner_radius = CornerRadius::same(12);
        v.window_shadow = Shadow { offset: [0, 18], blur: 48, spread: 0, color: self.shadow };
        // Menus and popups float well above the window: a wide, soft shadow and round corners.
        v.popup_shadow = Shadow { offset: [0, 10], blur: 32, spread: 0, color: self.shadow.gamma_multiply(0.8) };
        v.menu_corner_radius = CornerRadius::same(self.menu_radius.min(18));
        v.extreme_bg_color = self.fill2;
        v.text_edit_bg_color = Some(self.fill2);
        v.faint_bg_color = self.fill;
        v.selection.bg_fill = self.accent.gamma_multiply(0.38);
        v.selection.stroke = Stroke::new(1.0, self.accent.gamma_multiply(0.65));
        v.hyperlink_color = self.accent;
        v.warn_fg_color = self.warn;
        v.error_fg_color = self.danger;
        v.slider_trailing_fill = true;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.indent_has_left_vline = false;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = Color32::TRANSPARENT;
        w.noninteractive.weak_bg_fill = self.fill;
        w.noninteractive.bg_stroke = Stroke::new(1.0, self.line.gamma_multiply(0.45));
        w.noninteractive.fg_stroke = Stroke::new(1.0, self.text2);
        w.inactive.bg_fill = self.fill2;
        w.inactive.weak_bg_fill = self.control;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0, self.text);
        w.hovered.bg_fill = self.control;
        // Also the highlight of egui's own menu entries (submenus): a tint of the accent,
        // like `MenuItem`'s, readable with the normal text color.
        w.hovered.weak_bg_fill = self.accent.gamma_multiply(0.18);
        w.hovered.bg_stroke = Stroke::NONE;
        w.hovered.fg_stroke = Stroke::new(1.5, self.text);
        w.active.bg_fill = self.accent.gamma_multiply(0.45);
        w.active.weak_bg_fill = self.accent.gamma_multiply(0.30);
        w.active.bg_stroke = Stroke::NONE;
        w.active.fg_stroke = Stroke::new(2.0, self.text);
        w.open.bg_fill = self.fill2;
        w.open.weak_bg_fill = self.fill2;
        w.open.bg_stroke = Stroke::NONE;
        w.open.fg_stroke = Stroke::new(1.0, self.text);
        for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            x.corner_radius = r7;
            x.expansion = 0.0;
        }
        s.visuals = v;
        // An app, not a document: selectable labels take the pointer from the row or tree item
        // under them, so hover, click and double-click would miss on the text.
        s.interaction.selectable_labels = false;

        let sp = &mut s.spacing;
        sp.item_spacing = vec2(8.0, 6.0);
        sp.button_padding = vec2(10.0, 4.0);
        sp.interact_size.y = 24.0;
        sp.menu_margin = Margin::same(5);
        sp.menu_spacing = 1.0;
        sp.window_margin = Margin::same(14);
        sp.combo_width = 160.0;
        // The hit area of a scroll bar is `bar_width` wide: keep it wide enough to grab,
        // and draw it thin until hovered.
        sp.scroll.floating = true;
        sp.scroll.bar_width = 14.0;
        sp.scroll.floating_width = 4.0;
        sp.scroll.handle_min_length = 24.0;
        sp.scroll.dormant_handle_opacity = 0.5;

        s.text_styles = [
            (TextStyle::Heading, FontId::proportional(17.0)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        s
    }

    /// Installs a theme: `light` and `dark` palettes for the OS modes (the
    /// same palette twice for a fixed theme). `opacity` scales the glass.
    pub fn install(ctx: &egui::Context, mut light: Self, mut dark: Self, opacity: f32) {
        for p in [&mut light, &mut dark] {
            let [r, g, b, a] = p.glass.to_srgba_unmultiplied();
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to 0..=255")]
            let a = (f32::from(a) * opacity.clamp(0.0, 2.0)).clamp(0.0, 255.0).round() as u8;
            p.glass = Color32::from_rgba_unmultiplied(r, g, b, a);
        }
        let defaults = |p: Self| if p.dark { Visuals::dark() } else { Visuals::light() };
        Self::install_pair(ctx, light, dark, defaults(light), defaults(dark));
    }

    /// Layer a fixed glass palette over host visuals. Non-glass settings such as code
    /// backgrounds, striping and disabled opacity retain the host's values.
    pub fn install_over(self, ctx: &egui::Context, visuals: Visuals) {
        Self::install_pair(ctx, self, self, visuals.clone(), visuals);
    }

    fn install_pair(ctx: &egui::Context, light: Self, dark: Self, light_base: Visuals, dark_base: Visuals) {
        let base = ctx.global_style();
        ctx.set_style_of(Theme::Light, light.style(&base, light_base));
        ctx.set_style_of(Theme::Dark, dark.style(&base, dark_base));
        // A fixed theme decides the mode; two palettes follow the OS.
        let pref = if light == dark {
            if light.dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light }
        } else {
            egui::ThemePreference::System
        };
        ctx.set_theme(pref);
        ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, (light, dark)));
    }
}
