//! Frosted glass for floating surfaces (dialogs) without a backdrop blur, which egui lacks.
//!
//! A CSS glass sheet blurs what is behind it. Here the window's own background (the painted
//! wallpaper: lights far out of focus, already as smooth as a heavy blur) is painted again
//! under the sheet at the same screen place, and the sheet's tint goes over it lighter than
//! an opaque sheet would. The busy content between (lists, text) is left out, as a heavy blur
//! would leave it: the sheet stays readable and takes the wallpaper's colour.
//!
//! ```text
//!   ╭─────────────────────╮  <- glass_hi: a light line along the top edge
//!   │ wallpaper           │
//!   │ + window glass      │  <- what the main window shows there, without its content
//!   │ + sheet, lighter    │
//!   ╰─────────────────────╯
//! ```
//!
//! Under an OS backdrop or a picture there is nothing smooth to sample: [`paint_sheet`] then
//! paints the opaque sheet as before.

use egui::{Color32, Context, CornerRadius, Id, Painter, Rect, Stroke, TextureHandle, epaint::RectShape, pos2};

use crate::Palette;

/// How much of the sheet's opacity a frosted sheet keeps: the wallpaper shows through.
const SHEET_SHARE: f32 = 0.6;

/// What the window painted under its glass this frame, for frosted surfaces to sample.
#[derive(Clone)]
struct Source {
    /// The screen area the wallpaper covers.
    screen: Rect,
    /// UVs of the wallpaper shown over `screen` (cropped to keep its aspect).
    uv: Rect,
    texture: TextureHandle,
    /// The window's glass over it.
    glass: Color32,
}

impl Source {
    fn sample_uv(&self, rect: Rect) -> Rect {
        let map = |p: egui::Pos2| {
            pos2(
                egui::lerp(self.uv.x_range(), (p.x - self.screen.left()) / self.screen.width().max(1.0)),
                egui::lerp(self.uv.y_range(), (p.y - self.screen.top()) / self.screen.height().max(1.0)),
            )
        };

        Rect::from_min_max(map(rect.min), map(rect.max))
    }
}

fn key(ctx: &Context) -> Id {
    Id::unique("egui_glass_frost").with(ctx.viewport_id())
}

fn source_for(ctx: &Context) -> Option<Source> {
    let id = key(ctx);
    ctx.data(|d| d.get_temp::<Option<Source>>(id)).flatten()
}

/// Remember the wallpaper the window shows (`None`: something else, nothing to sample).
pub(crate) fn set_source(ctx: &Context, source: Option<(Rect, Rect, TextureHandle, Color32)>) {
    let id = key(ctx);
    ctx.data_mut(|d| match source {
        Some((screen, uv, texture, glass)) => d.insert_temp(id, Some(Source { screen, uv, texture, glass })),
        None => d.insert_temp::<Option<Source>>(id, None),
    });
}

/// A dialog's sheet over `rect`: frosted when the wallpaper can be sampled, else the opaque
/// sheet; then the light line along the top edge, as CSS glass has (`inset 0 1px 0`).
pub fn paint_sheet(painter: &Painter, rect: Rect, radius: CornerRadius) {
    let ctx = painter.ctx();
    let p = Palette::get(ctx);
    let source = source_for(ctx);

    match source {
        Some(s) => {
            let uv = s.sample_uv(rect);

            painter.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(s.texture.id(), uv));
            painter.rect_filled(rect, radius, s.glass);
            painter.rect_filled(rect, radius, p.sheet.gamma_multiply(SHEET_SHARE));
        }
        None => {
            painter.rect_filled(rect, radius, p.sheet);
        }
    }

    let r = f32::from(radius.nw.max(radius.ne));
    painter.hline((rect.left() + r)..=(rect.right() - r), rect.top() + 1.0, Stroke::new(1.0, p.glass_hi));
}

/// Screen-aligned, already smooth wallpaper, without the main window's dark tint.
/// Returns no shape for pictures or OS backdrops: those cannot be blurred here.
pub(crate) fn optical_source(ctx: &Context, rect: Rect, radius: CornerRadius) -> Option<egui::Shape> {
    let s = source_for(ctx)?;
    Some(RectShape::filled(rect, radius, Color32::WHITE).with_texture(s.texture.id(), s.sample_uv(rect)).into())
}

/// Cached blurred custom wallpaper, supplied by the host when its image changes.
pub fn set_picture(ctx: &Context, picture: Option<(TextureHandle, TextureHandle, f32)>) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("ambient_picture"), picture));
}

pub(crate) fn picture(ctx: &Context) -> Option<(TextureHandle, TextureHandle, f32)> {
    ctx.data(|d| d.get_temp::<Option<(TextureHandle, TextureHandle, f32)>>(Id::unique("ambient_picture"))).flatten()
}

/// Paint the same ambient material as a glass window, without a floating shadow.
/// The texture is sampled in screen coordinates, not stretched to each panel.
pub fn paint_surface(painter: &Painter, rect: Rect, radius: CornerRadius) {
    if !rect.is_positive() || !rect.is_finite() {
        return;
    }

    let ctx = painter.ctx();
    let p = Palette::get(ctx);
    if let Some((_, panel, alpha)) = picture(ctx)
        && alpha >= 0.99
        && p.panel_blur > 0.0
        && let Some(source) = source_for(ctx)
    {
        painter.add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(panel.id(), source.sample_uv(rect)));
        painter.rect_filled(rect, radius, source.glass);
    }
    let tint = if p.dark { Color32::BLACK } else { Color32::WHITE };
    painter.rect_filled(rect, radius, tint.gamma_multiply(p.panel_opacity.clamp(0.0, 1.0)));
}

/// A floating window's material: the smooth wallpaper under a light tint. With nothing to
/// sample (OS backdrops), the sheet color instead: the tint alone would leave the text
/// behind the window readable through it.
pub(crate) fn surface_shape(ctx: &Context, rect: Rect, radius: CornerRadius) -> egui::Shape {
    optical_source(ctx, rect, radius).map_or_else(
        || RectShape::filled(rect, radius, Palette::get(ctx).sheet).into(),
        |source| egui::Shape::Vec(vec![source, crate::paint::glass_shape(ctx, rect, radius)]),
    )
}

/// Cached wallpaper for menus, independent of the panel and window materials.
pub fn set_menu_picture(ctx: &Context, texture: Option<TextureHandle>) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("ambient_menu_picture"), texture));
}

/// Paint a menu behind its contents, retaining egui's popup positioning and input handling.
pub fn menu<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let margin = ui.spacing().menu_margin;
    material(ui, margin, add)
}

fn material<R>(ui: &mut egui::Ui, margin: egui::Margin, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let painter = ui.ctx().layer_painter(ui.layer_id());
    let slot = painter.add(egui::Shape::Noop);
    let result = add(ui);
    // A combo box runs its contents inside its own scroll area: `min_rect` is then the whole
    // list, and framing it would show blank glass above and below the part on screen.
    let rect = ui.min_rect().intersect(ui.clip_rect()) + margin;
    if !ui.is_sizing_pass() && rect.is_positive() && rect.is_finite() {
        let ctx = ui.ctx();
        let p = Palette::get(ctx);
        let radius = CornerRadius::same(p.menu_radius.min(18));
        let mut shapes = popup_background(ctx, rect, radius, &p);
        let edge = if p.dark { Color32::from_white_alpha(42) } else { Color32::from_black_alpha(35) };
        shapes.push(RectShape::stroke(rect, radius, Stroke::new(1.0, edge), egui::StrokeKind::Inside).into());
        painter.set(slot, egui::Shape::Vec(shapes));
    }
    result
}

/// The menu's blurred wallpaper and tint without its border, for popups with their own frame.
/// Falls back to a solid tint when the host has no wallpaper to sample.
pub fn popup_background(ctx: &Context, rect: Rect, radius: CornerRadius, p: &Palette) -> Vec<egui::Shape> {
    let source = source_for(ctx);
    let texture = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(Id::unique("ambient_menu_picture"))).flatten();
    let [r, g, b, _] = p.glass_strong.to_srgba_unmultiplied();
    let tint = Color32::from_rgb(r, g, b);
    let mut shapes = Vec::new();

    if let Some(source) = source {
        let texture = texture.unwrap_or_else(|| source.texture.clone());
        shapes.push(
            RectShape::filled(rect, radius, Color32::WHITE).with_texture(texture.id(), source.sample_uv(rect)).into(),
        );
        shapes.push(RectShape::filled(rect, radius, tint.gamma_multiply(p.menu_opacity.clamp(0.0, 1.0))).into());
    } else {
        shapes.push(RectShape::filled(rect, radius, tint).into());
    }

    shapes
}

/// Adapt a popup content closure to the shared glass material.
pub fn menu_contents<R>(add: impl FnOnce(&mut egui::Ui) -> R) -> impl FnOnce(&mut egui::Ui) -> R {
    move |ui| menu(ui, add)
}

/// Apply the menu material to an egui tooltip, retaining its native hover behavior.
pub fn tooltip_contents<R>(add: impl FnOnce(&mut egui::Ui) -> R) -> impl FnOnce(&mut egui::Ui) -> R {
    move |ui| {
        let margin = ui.spacing().window_margin;
        material(ui, margin, add)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_hides_what_is_behind_it_without_a_wallpaper() {
        let ctx = Context::default();
        let p = Palette::dark();
        Palette::install(&ctx, p, p, 1.0);
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 50.0));
        let shape = surface_shape(&ctx, rect, CornerRadius::ZERO);
        assert!(matches!(shape, egui::Shape::Rect(sheet) if sheet.fill == p.sheet));
    }

    #[test]
    fn popup_uses_the_menu_blur_at_the_popup_position() {
        let ctx = Context::default();
        let p = Palette::dark();
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 200.0));
        let rect = Rect::from_min_max(pos2(100.0, 50.0), pos2(300.0, 150.0));
        let radius = CornerRadius::same(4);
        let fallback = popup_background(&ctx, rect, radius, &p);
        assert!(matches!(&fallback[..], [egui::Shape::Rect(fill)] if fill.fill.a() == 255));

        let texture =
            |name| ctx.load_texture(name, egui::ColorImage::filled([1, 1], Color32::WHITE), Default::default());
        let menu = texture("menu");
        set_source(
            &ctx,
            Some((screen, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), texture("window"), p.glass)),
        );
        set_menu_picture(&ctx, Some(menu.clone()));
        let shapes = popup_background(&ctx, rect, radius, &p);
        let [egui::Shape::Rect(image), egui::Shape::Rect(tint)] = &shapes[..] else {
            panic!("expected image and tint")
        };
        let brush = image.brush.as_ref().unwrap();
        assert_eq!(brush.fill_texture_id, menu.id());
        assert_eq!(brush.uv, Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75)));
        assert_eq!(tint.rect, rect);
        assert_eq!(tint.corner_radius, radius);
    }

    #[test]
    fn the_frame_of_a_scrolled_list_stays_around_its_viewport() {
        use egui::{Event, Modifiers, PointerButton, RawInput, Shape, vec2};
        let ctx = Context::default();
        let button = std::cell::Cell::new(Rect::NOTHING);
        let frame = |time: f64, events| {
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 600.0));
            let input = RawInput { time: Some(time), screen_rect: Some(screen), events, ..Default::default() };
            let view = std::cell::Cell::new((Rect::NOTHING, Rect::NOTHING));
            let out = ctx.run_ui(input, |ui| {
                ui.add_space(200.0);
                let shown = egui::ComboBox::from_id_salt("long").show_ui(
                    ui,
                    menu_contents(|ui| {
                        for i in 0..40 {
                            ui.label(i.to_string());
                        }
                        view.set((ui.min_rect(), ui.clip_rect()));
                    }),
                );
                button.set(shown.response.rect);
            });
            // The glass edge is the only 1 pt stroke with this colour.
            fn find(shape: &Shape, edge: Color32, found: &mut Vec<Rect>) {
                match shape {
                    Shape::Vec(all) => all.iter().for_each(|s| find(s, edge, found)),
                    Shape::Rect(r) if r.stroke.color == edge => found.push(r.rect),
                    _ => {}
                }
            }
            let edge =
                if Palette::get(&ctx).dark { Color32::from_white_alpha(42) } else { Color32::from_black_alpha(35) };
            let mut found = Vec::new();
            out.shapes.iter().for_each(|s| find(&s.shape, edge, &mut found));
            out.drop_without_applying_deltas();
            (found, view.get())
        };
        frame(0.0, vec![]);
        let at = button.get().center();
        let press = |pressed| Event::PointerButton {
            pos: at,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        frame(0.1, vec![Event::PointerMoved(at), press(true)]);
        frame(0.2, vec![press(false)]);
        for i in 0..5 {
            frame(f64::from(i).mul_add(0.1, 0.3), vec![]);
        }
        let (_, (_, clip)) = frame(1.0, vec![]);
        let scroll = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -150.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        frame(1.1, vec![Event::PointerMoved(pos2(30.0, clip.center().y)), scroll]);
        for i in 0..10 {
            frame(f64::from(i).mul_add(0.1, 1.2), vec![]);
        }
        let (found, (contents, clip)) = frame(3.0, vec![]);
        assert!(contents.top() < clip.top() - 50.0, "the list scrolled: {contents} in {clip}");
        assert!(contents.bottom() > clip.bottom() + 50.0);
        assert_eq!(found.len(), 1);
        assert!(clip.expand(12.0).contains_rect(found[0]), "{} around {clip}", found[0]);
    }
}
