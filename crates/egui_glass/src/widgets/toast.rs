//! Toasts: short notices floating in a corner, for results of actions the user started (a
//! sort, an install). A faint status line is easy to miss; a card with an icon is not.

use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, Context, FontId, Frame, Id, Layout, Margin, Order, RichText, Sense, Shadow, Stroke, Ui,
    Vec2, pos2, vec2,
};

use crate::Palette;

/// How long an info or success notice stays before fading out.
const LIFE: Duration = Duration::from_secs(5);
/// The fade at the end of a notice's life.
const FADE: Duration = Duration::from_millis(400);
/// Older notices are dropped beyond this: a burst must not cover the window.
const MAX: usize = 4;
const WIDTH: f32 = 340.0;

/// What a notice reports; sets its icon, color and lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    /// Stays until clicked: an error read too late is still worth reading.
    Error,
    /// Work in progress, with a spinner; stays until replaced by a notice with the same key.
    Busy,
}

#[derive(Debug, Clone)]
struct Toast {
    key: Option<&'static str>,
    level: Level,
    text: String,
    at: Instant,
}

impl Toast {
    /// Opacity now; `None` once gone.
    fn alpha(&self) -> Option<f32> {
        if matches!(self.level, Level::Error | Level::Busy) {
            return Some(1.0);
        }
        let left = LIFE.checked_sub(self.at.elapsed())?;
        Some((left.as_secs_f32() / FADE.as_secs_f32()).min(1.0))
    }
}

/// The notices on screen.
#[derive(Debug, Default)]
pub struct Toasts {
    items: Vec<Toast>,
}

impl Toasts {
    pub fn push(&mut self, level: Level, text: impl Into<String>) {
        self.add(None, level, text.into());
    }

    /// A notice replacing the one with the same key, so a "working…" notice turns into its
    /// result in place instead of stacking.
    pub fn keyed(&mut self, key: &'static str, level: Level, text: impl Into<String>) {
        self.items.retain(|t| t.key != Some(key));
        self.add(Some(key), level, text.into());
    }

    fn add(&mut self, key: Option<&'static str>, level: Level, text: String) {
        self.items.push(Toast { key, level, text, at: Instant::now() });
        if self.items.len() > MAX {
            self.items.remove(0);
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Draw the notices stacked up from the bottom right corner, `margin` inside it (above a
    /// status bar, say). A click dismisses one.
    pub fn show(&mut self, ctx: &Context, margin: Vec2) {
        self.items.retain(|t| t.alpha().is_some());
        if self.items.is_empty() {
            return;
        }
        let p = Palette::get(ctx);
        let mut dismissed = None;
        egui::Area::new(Id::unique("glass_toasts"))
            .anchor(Align2::RIGHT_BOTTOM, -margin)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                // Oldest on top, the newest nearest the corner. Not `bottom_up`: in an area that
                // grows to fit, a bottom-up layout spans the whole screen height.
                ui.with_layout(Layout::top_down(Align::Max), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    for (i, toast) in self.items.iter().enumerate() {
                        if card(ui, &p, toast).clicked() {
                            dismissed = Some(i);
                        }
                    }
                });
            });
        if let Some(i) = dismissed {
            self.items.remove(i);
        }
        // Wake up for the next fade; a spinner repaints by itself.
        let next = self
            .items
            .iter()
            .filter(|t| matches!(t.level, Level::Info | Level::Success))
            .map(|t| LIFE.saturating_sub(t.at.elapsed()).saturating_sub(FADE))
            .min();
        if let Some(next) = next {
            ctx.request_repaint_after(if next.is_zero() { Duration::from_millis(16) } else { next });
        }
    }
}

fn card(ui: &mut Ui, p: &Palette, toast: &Toast) -> egui::Response {
    let alpha = toast.alpha().unwrap_or(0.0);
    let color = match toast.level {
        Level::Info | Level::Busy => p.accent,
        Level::Success => p.ok,
        Level::Error => p.danger,
    };
    let frame = Frame::new()
        .fill(p.sheet)
        .stroke(Stroke::new(1.0, p.glass_border))
        .corner_radius(12)
        .shadow(Shadow { offset: [0, 8], blur: 24, spread: 0, color: p.shadow })
        .inner_margin(Margin::symmetric(12, 10))
        .multiply_with_opacity(alpha);
    let inner = frame.show(ui, |ui| {
        ui.set_max_width(WIDTH);
        // A left-aligned column first: in the right-aligned stack, `horizontal` would lay out
        // from the right; and a row with a centered cross axis would fill the whole height.
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if toast.level == Level::Busy {
                    ui.add(egui::Spinner::new().size(18.0).color(color));
                } else {
                    notice_icon(ui, toast.level, color.gamma_multiply(alpha));
                }
                let text = RichText::new(&toast.text).size(12.5).color(p.text.gamma_multiply(alpha));
                ui.add(egui::Label::new(text).wrap().selectable(false));
            })
        });
    });
    let response = inner.response.interact(Sense::click());
    if toast.level == Level::Busy { response } else { response.on_hover_cursor(egui::CursorIcon::PointingHand) }
}

/// A toast's icon.
fn notice_icon(ui: &mut Ui, level: Level, color: Color32) {
    notice_icon_sized(ui, level, color, 18.0);
}

/// A colored disc with a check, "!" or "i", `size` points wide: a notice's icon, also for a
/// status line.
pub fn notice_icon_sized(ui: &mut Ui, level: Level, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let k = size / 18.0;
    painter.circle_filled(c, size / 2.0, color);
    let white = Color32::WHITE.gamma_multiply(f32::from(color.a()) / 255.0);
    if level == Level::Success {
        let stroke = Stroke::new(2.0 * k, white);
        let at = |x: f32, y: f32| pos2(x.mul_add(k, c.x), y.mul_add(k, c.y));
        painter.line_segment([at(-4.0, 0.0), at(-1.0, 3.0)], stroke);
        painter.line_segment([at(-1.0, 3.0), at(4.5, -3.5)], stroke);
    } else {
        let glyph = if level == Level::Error { "!" } else { "i" };
        painter.text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(12.0 * k), white);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_notice_replaces_its_busy_one() {
        let mut toasts = Toasts::default();
        toasts.keyed("sort", Level::Busy, "Sorting…");
        toasts.push(Level::Info, "other");
        toasts.keyed("sort", Level::Success, "Sorted");
        let texts: Vec<_> = toasts.items.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(texts, ["other", "Sorted"]);
    }

    #[test]
    fn errors_and_busy_notices_do_not_expire() {
        let old = Instant::now().checked_sub(LIFE * 2).expect("clock far enough from boot");
        let toast = |level| Toast { key: None, level, text: String::new(), at: old };
        assert!(toast(Level::Info).alpha().is_none());
        assert_eq!(toast(Level::Error).alpha(), Some(1.0));
        assert_eq!(toast(Level::Busy).alpha(), Some(1.0));
    }

    #[test]
    fn a_burst_keeps_the_newest() {
        let mut toasts = Toasts::default();
        for i in 0..MAX + 2 {
            toasts.push(Level::Info, i.to_string());
        }
        assert_eq!(toasts.items.len(), MAX);
        assert_eq!(toasts.items[0].text, "2");
    }
}
