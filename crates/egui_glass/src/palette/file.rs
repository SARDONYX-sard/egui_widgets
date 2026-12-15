//! Themes as files: `<dir>/<name>.toml`.
//!
//! The directory is passed in instead of being fixed here, so every app decides where its
//! themes live (a portable app keeps them next to its executable).

use std::path::{Path, PathBuf};

use super::Palette;

/// The light and dark palettes of a theme: `system` (or empty), a preset name, the stem of a
/// file in `dir`, or a path to a TOML file.
///
/// A fixed theme returns the same palette twice; `system` returns light and dark so the app
/// follows the OS.
///
/// # Errors
/// When the file cannot be read or parsed.
pub fn load(theme: &str, dir: &Path) -> Result<(Palette, Palette), String> {
    if theme.is_empty() || theme == "system" {
        return Ok((Palette::light(), Palette::dark()));
    }
    if let Some(p) = Palette::preset(theme) {
        return Ok((p, p));
    }
    let mut path = PathBuf::from(theme);
    if path.extension().is_none() {
        path = dir.join(format!("{theme}.toml"));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let palette: Palette = toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((palette, palette))
}

/// Whether theme `name` is a dark one: `None` for `system` (it follows the OS) and for a
/// theme file that cannot be read.
pub fn is_dark(name: &str, dir: &Path) -> Option<bool> {
    if name.is_empty() || name == "system" {
        return None;
    }
    load(name, dir).ok().map(|(light, _)| light.dark)
}

/// Theme names (file stems) in `dir`, sorted.
pub fn user_themes(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            (p.extension()? == "toml").then(|| p.file_stem().map(|s| s.to_string_lossy().into_owned()))?
        })
        .collect();
    out.sort();
    out
}

/// Save a palette as `<dir>/<name>.toml`.
///
/// # Errors
/// On I/O errors.
pub fn save(palette: &Palette, dir: &Path, name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.toml"));
    let text = toml::to_string_pretty(palette).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let p = Palette::preset("sardonyx").unwrap();
        save(&p, dir.path(), "mine").unwrap();
        assert_eq!(user_themes(dir.path()), ["mine"]);
        let (light, dark) = load("mine", dir.path()).unwrap();
        assert_eq!(Palette::hex(light.accent), Palette::hex(p.accent));
        assert!(dark.dark);
        assert_eq!(load("system", dir.path()).unwrap().0, Palette::light());
    }
}
