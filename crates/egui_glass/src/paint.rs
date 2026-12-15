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

/// Soft color blobs on a base color, like a macOS wallpaper behind glass.
pub fn wallpaper_image(p: &Palette) -> ColorImage {
    // (center x, center y, radius as a fraction of the width, color)
    let blobs = [
        (0.12, 0.18, 0.40, p.wall1),
        (0.88, 0.12, 0.45, p.wall2),
        (0.80, 0.92, 0.40, p.wall3),
        (0.10, 0.90, 0.38, p.wall4),
    ];
    let lin = |c: Color32| {
        let [r, g, b, _] = c.to_srgba_unmultiplied();
        [f32::from(r), f32::from(g), f32::from(b)]
    };
    let base = lin(p.wall_base);
    #[expect(clippy::cast_precision_loss, reason = "small sizes")]
    let (w, h) = (WALL_W as f32, WALL_H as f32);
    // The window is wider than tall: radii are relative to its width (like CSS `vw`).
    let aspect = 1.6_f32;
    let mut pixels = Vec::with_capacity(WALL_W * WALL_H);
    for y in 0..WALL_H {
        for x in 0..WALL_W {
            #[expect(clippy::cast_precision_loss, reason = "small sizes")]
            let (fx, fy) = ((x as f32 + 0.5) / w, (y as f32 + 0.5) / h);
            let mut c = base;
            for (cx, cy, r, col) in blobs {
                let dx = fx - cx;
                let dy = (fy - cy) / aspect;
                let d = dx.hypot(dy) / (r * 0.6);
                let t = (1.0 - d).clamp(0.0, 1.0);
                let a = t * t * 2.0_f32.mul_add(-t, 3.0);
                let col = lin(col);
                for k in 0..3 {
                    c[k] = f32::mul_add(col[k] - c[k], a, c[k]);
                }
            }
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=255")]
            pixels.push(Color32::from_rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8));
        }
    }
    ColorImage::new([WALL_W, WALL_H], pixels)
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
