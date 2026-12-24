//! Painting of glass surfaces: the wallpaper, frosted rectangles, gradients.

use egui::{
    Color32, ColorImage, CornerRadius, Mesh, Painter, Rect, TextureHandle, TextureOptions,
    epaint::{RectShape, TessellationOptions, Tessellator},
    pos2,
};

use super::Palette;

/// Size of the wallpaper texture; it is smooth, so stretching it is fine.
const WALL_W: usize = 192;
const WALL_H: usize = 120;

/// A few lights far out of focus on a plain ground.
///
/// Most of it is the ground (`wall_base`), so text reads as on a plain window. The built-in palettes
/// have no color in their lights; a theme may.
///
/// ```text
///      ( wall1 )
///                          ( wall2     each light is wide and without an edge; they lie at the
/// ( wall4 )                             sides, and the middle is the ground's
///                   ( wall3 )
/// ```
/// Frosted sheets sample it as it is, in place of a blurred one.
pub fn wallpaper_image(p: &Palette) -> ColorImage {
    let rgb = |c: Color32| {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        [f32::from(r), f32::from(g), f32::from(b)]
    };
    let colors = [p.wall1, p.wall2, p.wall3, p.wall4].map(rgb);
    let base = rgb(p.wall_base);

    #[expect(clippy::cast_precision_loss, reason = "small sizes")]
    let at = |i: usize, size: usize| (i as f32 + 0.5) / size as f32;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=255")]
    let channel = |v: f32| v.round() as u8;
    let pixels = (0..WALL_H).flat_map(|y| (0..WALL_W).map(move |x| (at(x, WALL_W), at(y, WALL_H)))).map(|(x, y)| {
        let c = LIGHTS.iter().zip(colors).fold(base, |c, (light, color)| mix(c, color, light.at(x, y)));
        Color32::from_rgb(channel(c[0]), channel(c[1]), channel(c[2]))
    });
    ColorImage::new([WALL_W, WALL_H], pixels.collect())
}

/// A light out of focus: an ellipse, brightest in its middle, that fades out without an edge.
struct Light {
    /// Its middle and how far it reaches, as shares of the window's width and height.
    center: (f32, f32),
    reach: (f32, f32),
    /// How much its lower part leans to the right.
    lean: f32,
    /// Its share in the middle: `0.0..=1.0`.
    strength: f32,
}

/// Of `wall1`, `wall2`, `wall3` and `wall4`.
const LIGHTS: [Light; 4] = [
    Light { center: (0.30, 0.00), reach: (0.42, 0.50), lean: -0.15, strength: 1.0 },
    Light { center: (1.00, 0.52), reach: (0.22, 0.42), lean: 0.10, strength: 0.9 },
    Light { center: (0.80, 1.02), reach: (0.34, 0.36), lean: 0.20, strength: 0.9 },
    Light { center: (0.10, 0.66), reach: (0.30, 0.46), lean: 0.25, strength: 0.8 },
];

impl Light {
    /// Its share at `(x, y)`.
    fn at(&self, x: f32, y: f32) -> f32 {
        let down = y - self.center.1;
        let across = self.lean.mul_add(-down, x - self.center.0);
        let away = (across / self.reach.0).hypot(down / self.reach.1);
        self.strength * (-2.2 * away * away).exp()
    }
}

fn mix(from: [f32; 3], to: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| f32::mul_add(to[k] - from[k], t, from[k]))
}

/// The wallpaper as a texture, cached for the palette.
pub fn wallpaper_texture(ctx: &egui::Context, p: &Palette) -> TextureHandle {
    // A color drag can create hundreds of intermediate palettes. Retain only the current one.
    let key = egui::Id::unique("glass_wallpaper");
    let colors = [p.wall1, p.wall2, p.wall3, p.wall4, p.wall_base];
    if let Some((cached, texture)) = ctx.data(|d| d.get_temp::<([Color32; 5], TextureHandle)>(key))
        && cached == colors
    {
        return texture;
    }
    let t = ctx.load_texture("glass_wallpaper", wallpaper_image(p), TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(key, (colors, t.clone())));
    t
}

/// Paints a texture covering `rect` (cropped to keep its aspect), with rounded corners.
pub fn cover_image(painter: &Painter, rect: Rect, radius: CornerRadius, tex: &TextureHandle, tint: Color32) {
    painter.add(RectShape::filled(rect, radius, tint).with_texture(tex.id(), cover_uv(rect, tex)));
}

/// The UVs of `tex` that [`cover_image`] shows over `rect`.
pub fn cover_uv(rect: Rect, tex: &TextureHandle) -> Rect {
    let size = tex.resolution_vec2();
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let shown = rect.size() / (size * scale);
    Rect::from_center_size(pos2(0.5, 0.5), shown)
}

/// A rounded rectangle filled with a vertical gradient.
pub fn gradient_rect(painter: &Painter, rect: Rect, radius: CornerRadius, top: Color32, bottom: Color32) {
    let ppp = painter.pixels_per_point();
    let mut tess = Tessellator::new(ppp, TessellationOptions::default(), [1, 1], Vec::new());
    let mut mesh = Mesh::default();
    tess.tessellate_rect(&RectShape::filled(rect, radius, Color32::WHITE), &mut mesh);
    let h = rect.height().max(1.0);
    for v in &mut mesh.vertices {
        let t = ((v.pos.y - rect.top()) / h).clamp(0.0, 1.0);
        let c = lerp(top, bottom, t);
        // Feathering fades the white edge: keep that fade.
        v.color = c.gamma_multiply(f32::from(v.color.a()) / 255.0);
    }
    painter.add(mesh);
}

/// Linear interpolation of colors (in sRGB, premultiplied).
pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| {
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=255")]
        let v = f32::mul_add(f32::from(y) - f32::from(x), t, f32::from(x)).round() as u8;
        v
    };
    let (a, b) = (a.to_array(), b.to_array());
    Color32::from_rgba_premultiplied(l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]), l(a[3], b[3]))
}

/// `c` lighter by `t` (towards white).
pub fn lighten(c: Color32, t: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let w = Color32::from_rgba_unmultiplied(255, 255, 255, a);
    lerp(Color32::from_rgba_unmultiplied(r, g, b, a), w, t)
}

/// Neutral ambient tint. Background color comes from the sampled wallpaper.
pub fn glass_shape(ctx: &egui::Context, rect: Rect, radius: CornerRadius) -> egui::Shape {
    let dark = ctx.global_style().visuals.dark_mode;
    let fill = if dark {
        Color32::from_rgba_unmultiplied(13, 18, 29, 128)
    } else {
        Color32::from_rgba_unmultiplied(247, 249, 252, 165)
    };
    RectShape::filled(rect, radius, fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Text stays readable wherever it is over the wallpaper and the window's glass: WCAG's 4.5 : 1.
    #[test]
    fn text_is_readable_all_over_the_wallpaper() {
        /// `over` on `under`, in gamma space as egui blends.
        fn blend(over: Color32, under: [f32; 3]) -> [f32; 3] {
            let [r, g, b, a] = over.to_array().map(f32::from);
            let kept = 1.0 - a / 255.0;
            [r, g, b].iter().zip(under).map(|(o, u)| u.mul_add(kept, *o)).collect::<Vec<_>>().try_into().unwrap()
        }
        fn luminance(c: [f32; 3]) -> f32 {
            let [r, g, b] = c.map(|v| ((v / 255.0 + 0.055) / 1.055).powf(2.4));
            0.0722_f32.mul_add(b, 0.7152_f32.mul_add(g, 0.2126 * r)) + 0.05
        }

        for palette in [Palette::dark(), Palette::light()] {
            for pixel in wallpaper_image(&palette).pixels() {
                let [r, g, b, _] = pixel.to_array().map(f32::from);
                let glass = blend(palette.glass, [r, g, b]);
                let (ground, text) = (luminance(glass), luminance(blend(palette.text2, glass)));
                let contrast = ground.max(text) / ground.min(text);
                assert!(contrast >= 4.5, "{contrast} on {pixel:?}");
            }
        }
    }

    /// Frosted sheets sample the wallpaper as it is, in place of a blurred one.
    #[test]
    fn the_wallpaper_has_no_sharp_edge() {
        for palette in [Palette::dark(), Palette::light()] {
            let image = wallpaper_image(&palette);
            for row in image.pixels().chunks(WALL_W) {
                for pair in row.windows(2) {
                    let (left, right) = (pair[0].to_array(), pair[1].to_array());
                    assert!(left.iter().zip(right).all(|(a, b)| a.abs_diff(b) <= 4), "{left:?} {right:?}");
                }
            }
        }
    }
}
