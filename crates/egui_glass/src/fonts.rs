//! System fonts as fallbacks, so text in any script renders (mod names are often Japanese,
//! Chinese or Korean) without bundling tens of megabytes of CJK fonts.
//!
//! The bundled UI font stays first; a system font is only used for characters it lacks.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Candidates per platform, most preferred first. The first one found per group is used.
#[cfg(target_os = "windows")]
const CANDIDATES: &[&[&str]] = &[
    &["C:/Windows/Fonts/YuGothM.ttc", "C:/Windows/Fonts/meiryo.ttc", "C:/Windows/Fonts/msgothic.ttc"],
    &["C:/Windows/Fonts/malgun.ttf"],
    &["C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/simsun.ttc"],
    &["C:/Windows/Fonts/seguisym.ttf"],
];
#[cfg(target_os = "macos")]
const CANDIDATES: &[&[&str]] = &[
    &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"],
    &["/System/Library/Fonts/AppleSDGothicNeo.ttc"],
    &["/System/Library/Fonts/Apple Symbols.ttf"],
];
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const CANDIDATES: &[&[&str]] = &[&[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
]];

/// Add the system fallback fonts found to `ctx`'s fonts. Reads a few font files once, at
/// startup; missing fonts are skipped.
pub fn install_system_fallbacks(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut added = Vec::new();
    for group in CANDIDATES {
        let Some((path, bytes)) = group.iter().find_map(|p| std::fs::read(p).ok().map(|b| (*p, b))) else {
            continue;
        };
        fonts.font_data.insert(path.to_owned(), Arc::new(FontData::from_owned(bytes)));
        added.push(path.to_owned());
    }
    if added.is_empty() {
        return;
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(family).or_default().extend(added.iter().cloned());
    }
    ctx.set_fonts(fonts);
}
