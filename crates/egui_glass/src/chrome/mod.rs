//! The window itself: its glass surface and the OS backdrop (acrylic, mica, vibrancy).
//! Title bar and resize edges for a window without OS decorations are in submodules.

mod resize;
mod title_bar;

use egui::{Color32, CornerRadius, Rect};

pub use self::{
    resize::{client_area, client_rect, resize_edges, set_client_area},
    title_bar::*,
};
use super::{Palette, paint};

/// Keep window controls interactive while a modal blocks the application below them.
pub fn frame_ui(ui: &mut egui::Ui, rect: Rect) -> egui::Ui {
    let layer = ui.ctx().memory(|memory| memory.top_modal_layer()).unwrap_or_else(|| ui.layer_id());
    ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(rect))
}

/// What is behind the glass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Backdrop {
    /// The desktop, untouched (needs a transparent window).
    Clear,
    /// A painted wallpaper: a few lights far out of focus.
    #[default]
    Wallpaper,
    /// The desktop blurred by the OS: acrylic on Windows, vibrancy on macOS.
    Blur,
    /// Windows 11 mica.
    Mica,
}

impl Backdrop {
    pub const ALL: [Self; 4] = [Self::Wallpaper, Self::Blur, Self::Mica, Self::Clear];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clear => "Clear",
            Self::Wallpaper => "Wallpaper",
            Self::Blur => {
                if cfg!(target_os = "macos") {
                    "Vibrancy"
                } else {
                    "Acrylic"
                }
            }
            Self::Mica => "Mica",
        }
    }

    /// Whether the OS draws it.
    pub const fn is_os(self) -> bool {
        matches!(self, Self::Blur | Self::Mica)
    }
}

/// Applies an OS backdrop to the window (and removes the others). `eframe::Frame` is such a window.
///
/// # Errors
/// When the platform does not support it.
pub fn apply_backdrop(
    window: &impl raw_window_handle::HasWindowHandle,
    backdrop: Backdrop,
    p: &Palette,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::clear_acrylic(window);
        let _ = window_vibrancy::clear_mica(window);
        match backdrop {
            Backdrop::Blur => {
                let [r, g, b, _] = p.wall_base.to_srgba_unmultiplied();
                window_vibrancy::apply_acrylic(window, Some((r, g, b, 96))).map_err(|e| e.to_string())
            }
            Backdrop::Mica => window_vibrancy::apply_mica(window, Some(p.dark)).map_err(|e| e.to_string()),
            _ => Ok(()),
        }
    }
    #[cfg(target_os = "macos")]
    {
        // The material follows the system's appearance, not the palette.
        let _ = p;
        let _ = window_vibrancy::clear_vibrancy(window);
        match backdrop {
            Backdrop::Blur | Backdrop::Mica => window_vibrancy::apply_vibrancy(
                window,
                window_vibrancy::NSVisualEffectMaterial::UnderWindowBackground,
                None,
                Some(12.0),
            )
            .map_err(|e| e.to_string()),
            _ => Ok(()),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (window, p);
        if backdrop.is_os() { Err("OS backdrops need Windows or macOS".into()) } else { Ok(()) }
    }
}

/// How the window surface is painted.
pub struct Surface<'a> {
    pub backdrop: Backdrop,
    /// The OS window is transparent: the corners can be rounded.
    pub transparent: bool,
    /// No OS decorations: rounded corners, a hairline border.
    pub custom_frame: bool,
    /// An image over the wallpaper, and its opacity.
    pub image: Option<(&'a egui::TextureHandle, f32)>,
}

// Manual: `TextureHandle` has no `Debug`.
impl std::fmt::Debug for Surface<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Surface")
            .field("backdrop", &self.backdrop)
            .field("transparent", &self.transparent)
            .field("custom_frame", &self.custom_frame)
            .field("image", &self.image.map(|(_, opacity)| opacity))
            .finish()
    }
}

/// Paints the window's background and glass. Returns the window rect.
pub fn paint_window(ctx: &egui::Context, s: &Surface<'_>) -> Rect {
    let p = Palette::get(ctx);
    let rect = ctx.content_rect();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let radius: u8 = if s.transparent && s.custom_frame && !maximized { 12 } else { 0 };
    let cr = CornerRadius::same(radius);
    let painter = ctx.layer_painter(egui::LayerId::background());
    let os = s.backdrop.is_os() && s.transparent;
    // Under an OS backdrop, the glass is a lighter tint: the OS already frosts it.
    let fill = if os { p.glass.gamma_multiply(0.55) } else { p.glass };
    let wallpaper = if s.backdrop == Backdrop::Wallpaper || !s.transparent {
        let tex = paint::wallpaper_texture(ctx, &p);
        paint::cover_image(&painter, rect, cr, &tex, Color32::WHITE);
        Some((rect, paint::cover_uv(rect, &tex), tex, fill))
    } else {
        None
    };
    let frost = if let Some((tex, opacity)) = s.image {
        paint::cover_image(&painter, rect, cr, tex, Color32::WHITE.gamma_multiply(opacity.clamp(0.0, 1.0)));
        // A picture is sharp: sampled under a dialog it would show through, not frost.
        crate::frost::picture(ctx).and_then(|(blur, _, alpha)| {
            if alpha >= 0.99 { Some((rect, paint::cover_uv(rect, &blur), blur, fill)) } else { None }
        })
    } else {
        wallpaper
    };
    crate::frost::set_source(ctx, frost);
    painter.rect_filled(rect, cr, fill);
    rect
}

/// The color the OS window is cleared to.
pub fn clear_color(p: &Palette, transparent: bool) -> [f32; 4] {
    if transparent { [0.0; 4] } else { p.wall_base.to_normalized_gamma_f32() }
}
