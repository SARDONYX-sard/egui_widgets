//! A macOS-like "glass" look for egui: translucent surfaces over a wallpaper or an OS
//! backdrop, and hand-drawn widgets with small animations.
//!
//! Why a crate: the look is not specific to one app. Every SARDONYX-sard egui app can share it
//! and its theme files, and fixes land everywhere at once.
//!
//! - [`Palette`]: the color tokens of a theme, installed into egui's style.
//! - [`chrome`]: the window's glass, the OS backdrop and a macOS title bar.
//! - [`widgets`]: buttons, segmented controls, switches, list rows, cards.

pub mod chrome;
pub mod fonts;
pub mod frost;
pub mod paint;
pub mod palette;
pub mod widgets;

pub use self::{
    chrome::{Backdrop, WindowControls},
    palette::{PRESETS, Palette},
    widgets::{Button, GlassWindow, MenuItem, Switch},
};
