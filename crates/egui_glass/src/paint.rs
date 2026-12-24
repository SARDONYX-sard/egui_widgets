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

/// Folds of colored light over the whole window, like a macOS wallpaper behind glass.
///
/// ```text
/// wall1 ─────────── wall2    each corner's color flows into the others, along bent lines
///   │   ~~~~~~~~~~~   │      a fold: lit along its upper edge, falling into `wall_base` below it
///   │ ~~~~~~~~~~~~~~~ │
/// wall4 ─────────── wall3
/// ```
/// Nothing in it is sharp: what is drawn on it stays readable, and frosted sheets sample it as it is.
pub fn wallpaper_image(p: &Palette) -> ColorImage {
    let rgb = |c: Color32| {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        [f32::from(r), f32::from(g), f32::from(b)]
    };
    let corners = [p.wall1, p.wall2, p.wall3, p.wall4].map(rgb);
    let base = rgb(p.wall_base);

    #[expect(clippy::cast_precision_loss, reason = "small sizes")]
    let at = |i: usize, size: usize| (i as f32 + 0.5) / size as f32;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=255")]
    let channel = |v: f32| v.round() as u8;
    let pixels = (0..WALL_H).flat_map(|y| (0..WALL_W).map(move |x| (at(x, WALL_W), at(y, WALL_H)))).map(|(x, y)| {
        let mut c = corner_mix(corners, x, y);
        for fold in &FOLDS {
            let (light, shade) = fold.at(x, y);
            c = mix(c, base, shade);
            c = brighten(c, light);
        }
        Color32::from_rgb(channel(c[0]), channel(c[1]), channel(c[2]))
    });
    ColorImage::new([WALL_W, WALL_H], pixels.collect())
}

/// The colors of the corners (top left, top right, bottom right, bottom left) at `(x, y)`, `0.0..=1.0`.
fn corner_mix([top_left, top_right, bottom_right, bottom_left]: [[f32; 3]; 4], x: f32, y: f32) -> [f32; 3] {
    // Bent, or the colors would meet in a cross.
    let (across, down) = (
        smooth(0.14_f32.mul_add(y.mul_add(4.2, 0.5).sin(), x)),
        smooth(0.16_f32.mul_add(x.mul_add(4.8, 2.4).sin(), y)),
    );
    mix(mix(top_left, top_right, across), mix(bottom_left, bottom_right, across), down)
}

/// A fold across the window. Its upper edge is a wave: `y = height + rise * x + bend * sin(..)`.
struct Fold {
    height: f32,
    rise: f32,
    bend: f32,
    /// Where the wave starts.
    phase: f32,
    /// How much brighter its edge is, and how dark it is behind it: `0.0..=1.0`.
    light: f32,
    shade: f32,
}

const FOLDS: [Fold; 3] = [
    Fold { height: 0.30, rise: -0.25, bend: 0.12, phase: 0.4, light: 0.45, shade: 0.55 },
    Fold { height: 0.72, rise: -0.35, bend: 0.14, phase: 2.2, light: 0.50, shade: 0.60 },
    Fold { height: 1.12, rise: -0.30, bend: 0.10, phase: 4.0, light: 0.40, shade: 0.50 },
];

impl Fold {
    /// The `(light, shade)` at `(x, y)`: the light along the edge, the shade above it, which the fold lies in front of.
    fn at(&self, x: f32, y: f32) -> (f32, f32) {
        let edge = self.bend.mul_add(x.mul_add(4.5, self.phase).sin(), self.rise.mul_add(x, self.height));
        let below = y - edge;
        let light = (-(below - 0.05).max(0.0) * 9.0).exp() * smooth(below / 0.05);
        let shade = (below.min(0.0) * 6.0).exp() * smooth(1.0 - below / 0.05);
        (self.light * light, self.shade * shade)
    }
}

/// `c` brighter by the share `by`, as colorful as it was: a pastel does not turn white.
fn brighten(c: [f32; 3], by: f32) -> [f32; 3] {
    let most = 255.0 / c.into_iter().fold(1.0, f32::max);
    c.map(|v| v * (1.0 + by).min(most))
}

fn mix(from: [f32; 3], to: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| f32::mul_add(to[k] - from[k], t, from[k]))
}

/// From `0.0` to `1.0` with a soft start and end.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * 2.0_f32.mul_add(-t, 3.0)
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

    /// Frosted sheets sample the wallpaper as it is, in place of a blurred one.
    #[test]
    fn the_wallpaper_has_no_sharp_edge() {
        for palette in [Palette::dark(), Palette::light()] {
            let image = wallpaper_image(&palette);
            for row in image.pixels().chunks(WALL_W) {
                for pair in row.windows(2) {
                    let (left, right) = (pair[0].to_array(), pair[1].to_array());
                    assert!(left.iter().zip(right).all(|(a, b)| a.abs_diff(b) <= 16), "{left:?} {right:?}");
                }
            }
        }
    }
}
