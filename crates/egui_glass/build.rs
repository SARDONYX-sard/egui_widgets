//! Turns the SVG of the icons into constants, for the app not to read it in every frame.
//!
//! `<path d="M5 12h14" />` of `ArrowRight` -> in `$OUT_DIR/icons.rs`:
//! ```ignore
//! Self::ArrowRight => &[Shape::Path { closed: false, points: &[[5.0, 12.0], [19.0, 12.0]] }, ..],
//! ```

#[path = "build/icons.rs"]
mod icons;
#[path = "build/svg.rs"]
mod svg;

use std::{fmt::Write as _, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=build");

    let mut code = String::from(
        "impl Icon {\n    /// Written by `build.rs`.\n    const fn shapes(self) -> &'static [Shape] {\n        match self {\n",
    );
    for (name, svg) in icons::ICONS {
        writeln!(code, "            Self::{name} => &[")?;
        for shape in svg::shapes(svg) {
            // As Rust writes it: only a slice for the `Vec`.
            let shape = format!("{shape:?}").replace("points: [", "points: &[");
            writeln!(code, "                Shape::{shape},")?;
        }
        code.push_str("            ],\n");
    }
    code.push_str("        }\n    }\n}\n");

    let out = PathBuf::from(std::env::var("OUT_DIR")?).join("icons.rs");
    std::fs::write(out, code)?;
    Ok(())
}
