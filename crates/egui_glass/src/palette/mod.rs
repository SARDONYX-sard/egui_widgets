//! Color tokens of the glass look (macOS-like translucent surfaces).
//!
//! A theme is a [`Palette`] with colors as `#RRGGBB` or `#RRGGBBAA` (not premultiplied): a
//! built-in preset or a TOML file in `<home>/themes` (see [`file`]). Themes are data so that
//! anyone can restyle the app without touching code; colors that only one app
//! needs belong to that app, next to its palette.

mod file;
mod presets;
mod style;

use egui::{Color32, Theme};

pub use self::{
    file::{is_dark, load, save, user_themes},
    presets::PRESETS,
};

/// `#RRGGBB(AA)` (de)serialization of colors.
mod hex {
    use egui::Color32;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub(super) fn to_string(c: Color32) -> String {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
    }

    pub(super) fn parse(s: &str) -> Option<Color32> {
        let s = s.trim().trim_start_matches('#');
        let byte = |i: usize| u8::from_str_radix(s.get(i..)?.get(..2)?, 16).ok();
        match s.len() {
            6 => Some(Color32::from_rgb(byte(0)?, byte(2)?, byte(4)?)),
            8 => Some(Color32::from_rgba_unmultiplied(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
            _ => None,
        }
    }

    pub(super) fn serialize<S: Serializer>(c: &Color32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&to_string(*c))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color32, D::Error> {
        let s = String::deserialize(d)?;
        parse(&s).ok_or_else(|| D::Error::custom(format!("not a #RRGGBB(AA) color: {s}")))
    }
}

/// `#RRGGBB(AA)` (de)serialization of an optional color: absent is `None`.
mod hex_opt {
    use egui::Color32;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(c: &Option<Color32>, s: S) -> Result<S::Ok, S::Error> {
        match c {
            Some(c) => super::hex::serialize(c, s),
            None => s.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Color32>, D::Error> {
        #[derive(Deserialize)]
        struct Hex(#[serde(with = "super::hex")] Color32);
        Ok(Option::<Hex>::deserialize(d)?.map(|Hex(c)| c))
    }
}

macro_rules! palette {
    ($($name:ident: $doc:literal,)*) => {
        /// The colors of a theme.
        #[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
        #[serde(default)]
        pub struct Palette {
            /// Dark text on light surfaces, or the reverse.
            pub dark: bool,
            pub panel_blur: f32,
            pub window_blur: f32,
            pub panel_opacity: f32,
            pub menu_blur: f32,
            pub menu_opacity: f32,
            pub menu_radius: u8,
            /// Hyperlinks, when they differ from the accent (e.g. lighter on dark glass, where
            /// the accent sinks into blue wallpapers). `None`: the accent. See [`Self::link()`].
            #[serde(with = "hex_opt", skip_serializing_if = "Option::is_none")]
            pub link: Option<Color32>,
            $(#[doc = $doc] #[serde(with = "hex")] pub $name: Color32,)*
        }

        impl Palette {
            /// Every color with its name and description, for an editor.
            pub fn colors_mut(&mut self) -> Vec<(&'static str, &'static str, &mut Color32)> {
                vec![$((stringify!($name), $doc, &mut self.$name),)*]
            }
        }
    };
}

palette! {
    accent: "Selection, primary buttons, links (unless `link` is set).",
    danger: "Errors, destructive actions.",
    warn: "Warnings.",
    ok: "Success, switches.",
    text: "Primary text.",
    text2: "Secondary text.",
    text3: "Tertiary text: captions, placeholders.",
    line: "Hairlines between areas.",
    line_strong: "Borders of controls.",
    glass: "The window's frosted surface.",
    glass_strong: "Popups and menus.",
    sheet: "Dialogs (nearly opaque).",
    glass_border: "Edge of glass surfaces.",
    glass_hi: "Highlight along the top edge of glass.",
    shadow: "Shadow of floating surfaces.",
    fill: "Panels, cards.",
    fill2: "Inputs, hovered rows.",
    control: "Buttons and other controls.",
    sel: "Selected list rows.",
    wall1: "Wallpaper color, top left.",
    wall2: "Wallpaper color, top right.",
    wall3: "Wallpaper color, bottom right.",
    wall4: "Wallpaper color, bottom left.",
    wall_base: "Wallpaper base color.",
}

impl Default for Palette {
    fn default() -> Self {
        Self::dark()
    }
}

pub(super) const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0..=1 alpha")]
    let a = a.mul_add(255.0, 0.5) as u8;
    // Unmultiplied, like CSS `rgba()`.
    Color32::from_rgba_premultiplied(premultiplied(r, a), premultiplied(g, a), premultiplied(b, a), a)
}

/// `channel * a / 255`, rounded. e.g. `255`, `128` -> `128`
const fn premultiplied(channel: u8, a: u8) -> u8 {
    // (At most 255 * 255 + 127, which a `u16` holds.)
    ((channel as u16).saturating_mul(a as u16).saturating_add(127) / 255) as u8
}

impl Palette {
    /// macOS-like light glass.
    pub const fn light() -> Self {
        Self {
            dark: false,
            panel_blur: 3.0,
            window_blur: 12.0,
            panel_opacity: 0.20,
            menu_blur: 18.0,
            menu_opacity: 0.72,
            menu_radius: 10,
            link: None,
            accent: Color32::from_rgb(0x0a, 0x84, 0xff),
            danger: Color32::from_rgb(0xff, 0x45, 0x3a),
            warn: Color32::from_rgb(0xd9, 0x7f, 0x00),
            ok: Color32::from_rgb(0x30, 0xd1, 0x58),
            text: Color32::from_rgb(0x1d, 0x1d, 0x1f),
            text2: rgba(29, 29, 31, 0.66),
            text3: rgba(29, 29, 31, 0.38),
            line: rgba(0, 0, 0, 0.08),
            line_strong: rgba(0, 0, 0, 0.14),
            glass: rgba(255, 255, 255, 0.52),
            glass_strong: rgba(246, 246, 250, 0.82),
            sheet: rgba(248, 248, 251, 0.94),
            glass_border: rgba(255, 255, 255, 0.65),
            glass_hi: rgba(255, 255, 255, 0.9),
            shadow: rgba(30, 40, 80, 0.30),
            fill: rgba(0, 0, 0, 0.05),
            fill2: rgba(0, 0, 0, 0.08),
            control: rgba(255, 255, 255, 0.75),
            sel: rgba(10, 132, 255, 0.9),
            // Plain, as the dark one's: a light gray, white controls stand out from it.
            wall1: Color32::from_rgb(0xdc, 0xdc, 0xe0),
            wall2: Color32::from_rgb(0xd8, 0xd8, 0xdc),
            wall3: Color32::from_rgb(0xd2, 0xd2, 0xd7),
            wall4: Color32::from_rgb(0xd5, 0xd5, 0xda),
            wall_base: Color32::from_rgb(0xd6, 0xd6, 0xdb),
        }
    }

    /// macOS-like dark glass.
    pub const fn dark() -> Self {
        Self {
            dark: true,
            panel_blur: 3.0,
            window_blur: 12.0,
            panel_opacity: 0.20,
            menu_blur: 18.0,
            menu_opacity: 0.72,
            menu_radius: 10,
            link: None,
            accent: Color32::from_rgb(0x0a, 0x84, 0xff),
            danger: Color32::from_rgb(0xff, 0x45, 0x3a),
            warn: Color32::from_rgb(0xff, 0x9f, 0x0a),
            ok: Color32::from_rgb(0x30, 0xd1, 0x58),
            text: Color32::from_rgb(0xf5, 0xf5, 0xf7),
            text2: rgba(245, 245, 247, 0.62),
            text3: rgba(245, 245, 247, 0.36),
            line: rgba(255, 255, 255, 0.08),
            line_strong: rgba(255, 255, 255, 0.14),
            glass: rgba(22, 22, 25, 0.45),
            glass_strong: rgba(28, 28, 34, 0.86),
            sheet: rgba(30, 30, 36, 0.94),
            glass_border: rgba(255, 255, 255, 0.12),
            glass_hi: rgba(255, 255, 255, 0.18),
            shadow: rgba(0, 0, 0, 0.55),
            fill: rgba(255, 255, 255, 0.06),
            fill2: rgba(255, 255, 255, 0.1),
            control: rgba(255, 255, 255, 0.1),
            sel: rgba(10, 132, 255, 0.9),
            // Plain, as a window in macOS's dark mode: near black, a little lighter at the top.
            wall1: Color32::from_rgb(0x1d, 0x1d, 0x20),
            wall2: Color32::from_rgb(0x17, 0x17, 0x19),
            wall3: Color32::from_rgb(0x13, 0x13, 0x15),
            wall4: Color32::from_rgb(0x16, 0x16, 0x18),
            wall_base: Color32::from_rgb(0x10, 0x10, 0x12),
        }
    }

    /// Groups of [`Self::colors_mut`] for an editor: (title, field names).
    pub const GROUPS: [(&'static str, &'static [&'static str]); 5] = [
        ("Accents", &["accent", "danger", "warn", "ok"]),
        ("Text", &["text", "text2", "text3"]),
        ("Glass", &["glass", "glass_strong", "sheet", "glass_border", "glass_hi", "shadow"]),
        ("Surfaces", &["fill", "fill2", "control", "sel", "line", "line_strong"]),
        ("Wallpaper", &["wall1", "wall2", "wall3", "wall4", "wall_base"]),
    ];

    /// The color of hyperlinks: the `link` override if set, else the accent.
    #[inline]
    pub fn link(&self) -> Color32 {
        self.link.unwrap_or(self.accent)
    }

    /// The color as `#RRGGBB(AA)`.
    pub fn hex(c: Color32) -> String {
        hex::to_string(c)
    }

    /// The palette of the current frame.
    pub fn get(ctx: &egui::Context) -> Self {
        let theme = ctx.theme();
        ctx.data(|d| d.get_temp::<(Self, Self)>(egui::Id::NULL)).map_or_else(
            || if ctx.global_style().visuals.dark_mode { Self::dark() } else { Self::light() },
            |(l, d)| if theme == Theme::Dark { d } else { l },
        )
    }

    /// The accent's text color (white or black).
    pub fn on_accent(&self) -> Color32 {
        let [r, g, b, _] = self.accent.to_array();
        let luma = 0.114_f32.mul_add(f32::from(b), 0.587_f32.mul_add(f32::from(g), 0.299 * f32::from(r)));
        if luma > 186.0 { Color32::BLACK } else { Color32::WHITE }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        // Translucent colors are stored premultiplied: the channels may round.
        let back = hex::parse("#0a84ff28").unwrap();
        assert_eq!(back.a(), 0x28);
        assert_eq!(hex::to_string(Color32::from_rgb(10, 132, 255)), "#0a84ff");
        assert_eq!(hex::parse("#ffffff"), Some(Color32::WHITE));
    }

    #[test]
    fn palette_toml_round_trip() {
        let p = Palette::preset("sardonyx").unwrap();
        let text = toml::to_string(&p).unwrap();
        let q: Palette = toml::from_str(&text).unwrap();
        assert_eq!(Palette::hex(p.accent), Palette::hex(q.accent));
        assert!(q.dark);
    }

    #[test]
    fn link_is_an_optional_override_of_the_accent() {
        // A theme written before `link` existed links in its accent.
        let old: Palette = toml::from_str("accent = \"#b892ff\"").unwrap();
        assert_eq!(old.link, None);
        assert_eq!(old.link(), old.accent);

        let p = Palette { link: Some(Color32::from_rgb(0x41, 0x9c, 0xff)), ..Palette::dark() };
        let q: Palette = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(q.link(), Color32::from_rgb(0x41, 0x9c, 0xff));
    }
}
