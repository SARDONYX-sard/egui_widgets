use super::Palette;

/// Edit the native Glass material and all documented color groups.
pub fn palette_editor(ui: &mut egui::Ui, palette: &mut Palette) -> bool {
    let before = *palette;
    let text2 = Palette::get(ui.ctx()).text2;
    ui.horizontal(|ui| {
        ui.add(super::Switch::new(&mut palette.dark, "Dark mode"));
        if ui.add(super::Button::new("Reset to defaults")).clicked() {
            *palette = if palette.dark { Palette::dark() } else { Palette::light() };
        }
    });
    egui::CollapsingHeader::new("Glass material").default_open(true).show(ui, |ui| {
        ui.add(egui::Slider::new(&mut palette.panel_blur, 0.0..=32.0).text("Panel blur"));
        ui.add(egui::Slider::new(&mut palette.window_blur, 0.0..=32.0).text("Window blur"));
        ui.add(egui::Slider::new(&mut palette.panel_opacity, 0.0..=1.0).text("Panel opacity"));
        ui.add(egui::Slider::new(&mut palette.menu_blur, 0.0..=32.0).text("Menu blur"));
        ui.add(egui::Slider::new(&mut palette.menu_opacity, 0.0..=1.0).text("Menu opacity"));
        ui.add(egui::Slider::new(&mut palette.menu_radius, 0..=18).text("Menu radius"));
    });
    let mut colors = palette.colors_mut();
    for (at, (title, fields)) in Palette::GROUPS.iter().enumerate() {
        egui::CollapsingHeader::new(*title).default_open(at == 0).show(ui, |ui| {
            egui::Grid::new(("theme_group", at)).num_columns(3).spacing([12.0, 4.0]).show(ui, |ui| {
                for (name, doc, c) in colors.iter_mut().filter(|(n, _, _)| fields.contains(n)) {
                    ui.label(*name).on_hover_text(*doc);
                    ui.color_edit_button_srgba(c);
                    ui.label(egui::RichText::new(Palette::hex(**c)).monospace().size(11.5).color(text2));
                    ui.end_row();
                }
            });
        });
        ui.add_space(2.0);
    }

    *palette != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_the_editor_preserves_both_default_palettes() {
        let ctx = egui::Context::default();
        for initial in [Palette::light(), Palette::dark()] {
            let mut palette = initial;
            Palette::install(&ctx, initial, initial, 1.0);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                assert!(!palette_editor(ui, &mut palette));
            });
            output.textures_delta.clear();
            assert_eq!(palette, initial);
        }
    }
}
