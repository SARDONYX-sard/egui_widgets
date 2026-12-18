//! The built-in themes. `sardonyx` and `one_dark` are the glass themes of d-merge
//! (`d_merge/themes/*_glass.json`), carried over to these tokens.

use egui::Color32;

use super::{Palette, rgba};

/// Names of the built-in themes. `system` follows the OS light/dark mode.
pub const PRESETS: &[&str] = &["system", "light", "rose", "dark", "sardonyx", "one_dark", "ocean", "forest"];

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    /// A built-in theme. `system` is resolved by the caller.
    pub fn preset(name: &str) -> Option<Self> {
        let accent = |mut p: Self, c: Color32| {
            p.accent = c;
            p.link = c;
            p.sel = c.gamma_multiply(0.9);
            p
        };
        Some(match name {
            "light" => Self::light(),
            "dark" => Self::dark(),
            "sardonyx" => Self::sardonyx(),
            "one_dark" => Self::one_dark(),
            "ocean" => Self {
                wall1: rgb(0x0d_3b66),
                wall2: rgb(0x14_506e),
                wall3: rgb(0x1b_6b73),
                wall4: rgb(0x0f_3a4a),
                wall_base: rgb(0x07_1019),
                glass: rgba(30, 40, 52, 0.5),
                ..accent(Self::dark(), rgb(0x2f_b3d9))
            },
            "forest" => Self {
                wall1: rgb(0x1f_5a2e),
                wall2: rgb(0x4a_5a12),
                wall3: rgb(0x0f_4a3a),
                wall4: rgb(0x2a_3b1f),
                wall_base: rgb(0x0b_120c),
                glass: rgba(32, 42, 34, 0.5),
                ..accent(Self::dark(), rgb(0x30_d158))
            },
            "rose" => Self {
                wall1: rgb(0xff_c2d4),
                wall2: rgb(0xe0_c3ff),
                wall3: rgb(0xff_d8b8),
                wall4: rgb(0xff_e6ee),
                wall_base: rgb(0xf6_ecf0),
                ..accent(Self::light(), rgb(0xff_375f))
            },
            _ => return None,
        })
    }

    /// Smoky black glass with a slate accent (d-merge's `sardonyx_dark_glass`).
    const fn sardonyx() -> Self {
        Self {
            dark: true,
            panel_blur: 3.0,
            window_blur: 12.0,
            panel_opacity: 0.20,
            menu_blur: 18.0,
            menu_opacity: 0.72,
            menu_radius: 10,
            accent: rgb(0x3e_5457),
            link: rgb(0x3e_5457),
            danger: rgb(0xff_6369),
            warn: rgb(0xff_8f00),
            ok: rgb(0x30_d158),
            text: rgb(0xdf_dada),
            text2: rgb(0xa3_a3a3),
            text3: rgba(161, 161, 161, 0.7),
            line: rgba(255, 255, 255, 0.07),
            line_strong: rgb(0x3c_3c3c),
            glass: rgba(13, 13, 13, 0.35),
            glass_strong: rgba(23, 24, 26, 0.95),
            sheet: rgba(18, 18, 18, 0.94),
            glass_border: rgb(0x3c_3c3c),
            glass_hi: rgba(255, 255, 255, 0.1),
            shadow: rgba(0, 0, 0, 0.6),
            fill: rgba(12, 12, 12, 0.45),
            fill2: rgba(255, 255, 255, 0.07),
            control: rgba(60, 60, 60, 0.8),
            sel: rgba(62, 84, 87, 0.95),
            wall1: rgb(0x2a_2a2a),
            wall2: rgb(0x3e_5457),
            wall3: rgb(0x1f_1f1f),
            wall4: rgb(0x33_302f),
            wall_base: rgb(0x0a_0a0a),
        }
    }

    /// Atom's One Dark as glass (d-merge's `one_dark_glass`).
    const fn one_dark() -> Self {
        Self {
            dark: true,
            panel_blur: 3.0,
            window_blur: 12.0,
            panel_opacity: 0.20,
            menu_blur: 18.0,
            menu_opacity: 0.72,
            menu_radius: 10,
            accent: rgb(0x61_afef),
            link: rgb(0x61_afef),
            danger: rgb(0xe0_6c75),
            warn: rgb(0xe5_c07b),
            ok: rgb(0x98_c379),
            text: rgb(0xe6_eaf0),
            text2: rgb(0xab_b2bf),
            text3: rgb(0x7f_848e),
            line: rgba(59, 64, 72, 0.6),
            line_strong: rgb(0x3b_4048),
            glass: rgba(27, 31, 39, 0.5),
            glass_strong: rgba(33, 37, 43, 0.91),
            sheet: rgba(37, 43, 54, 0.93),
            glass_border: rgb(0x3b_4048),
            glass_hi: rgba(255, 255, 255, 0.1),
            shadow: rgba(0, 0, 0, 0.55),
            fill: rgba(30, 34, 42, 0.56),
            fill2: rgba(44, 49, 60, 0.6),
            control: rgba(44, 49, 60, 0.85),
            sel: rgba(62, 68, 81, 0.95),
            wall1: rgb(0x22_405f),
            wall2: rgb(0x4a_2d5c),
            wall3: rgb(0x5c_4a22),
            wall4: rgb(0x1f_4a45),
            wall_base: rgb(0x16_191f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_but_system_exists() {
        for name in PRESETS.iter().filter(|n| **n != "system") {
            assert!(Palette::preset(name).is_some(), "{name}");
        }
        assert!(Palette::preset("sardonyx").is_some_and(|p| p.dark));
        assert!(Palette::preset("rose").is_some_and(|p| !p.dark));
    }
}
