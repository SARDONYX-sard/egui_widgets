//! Small pieces: sidebar rows, badges, captions, hairlines, cards, status dots.

use egui::{Align2, Color32, CornerRadius, Frame, Margin, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

use crate::{
    Palette,
    paint::{gradient_rect, lerp, lighten},
};

/// A sidebar row: a title, a caption, a count; filled with the selection color when active.
pub fn nav_item(ui: &mut Ui, active: bool, title: &str, sub: &str, count: Option<&str>) -> Response {
    nav_row(ui, active, false, None, title, sub, count)
}

/// A [`nav_item`] with an icon before the title (a program's icon). Without one the room is
/// kept, so the titles of a list line up.
pub fn nav_item_icon(
    ui: &mut Ui,
    active: bool,
    icon: Option<egui::Image<'_>>,
    title: &str,
    sub: &str,
    count: Option<&str>,
) -> Response {
    nav_row(ui, active, true, icon, title, sub, count)
}

/// Reserve a column even for missing icons when the list has icons.
fn nav_row(
    ui: &mut Ui,
    active: bool,
    reserve_icon: bool,
    icon: Option<egui::Image<'_>>,
    title: &str,
    sub: &str,
    count: Option<&str>,
) -> Response {
    let p = Palette::get(ui.ctx());
    let w = ui.available_width();
    let h = if sub.is_empty() { 26.0 } else { 38.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let cr = CornerRadius::same(7);
        // The selection fades in on the row picked (and out of the last one); hover too.
        let picked = ui.ctx().animate_bool_with_time(resp.id.with("active"), active, 0.15);
        let hover = ui.ctx().animate_bool_with_time(resp.id.with("hover"), resp.hovered(), 0.12);
        if hover > 0.0 && picked < 1.0 {
            painter.rect_filled(rect, cr, p.fill2.gamma_multiply(hover * (1.0 - picked)));
        }
        if picked > 0.0 {
            painter.rect_filled(rect, cr, p.sel.gamma_multiply(picked));
        }
        let (fg, fg2) =
            (lerp(p.text, p.on_accent(), picked), lerp(p.text3, p.on_accent().gamma_multiply(0.75), picked));
        let mut right = rect.right() - 8.0;
        if let Some(c) = count {
            let font = egui::FontId::proportional(11.0);
            let g = painter.layout_no_wrap(c.to_owned(), font, fg);
            let br = egui::Rect::from_min_size(
                pos2(right - g.size().x - 12.0, rect.center().y - 8.0),
                vec2(g.size().x + 12.0, 16.0),
            );
            let bg = if active { Color32::from_white_alpha(64) } else { p.fill2 };
            painter.rect_filled(br, CornerRadius::same(8), bg);
            painter.galley(br.center() - g.size() / 2.0, g, fg);
            right = br.left() - 6.0;
        }
        let clip = egui::Rect::from_min_max(rect.min, pos2(right, rect.max.y));
        let painter = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
        let mut x = rect.left() + 8.0;
        if reserve_icon {
            let side = if sub.is_empty() { 16.0 } else { 24.0 };
            if let Some(icon) = icon {
                icon.paint_at(ui, egui::Rect::from_min_size(pos2(x, rect.center().y - side / 2.0), vec2(side, side)));
            }
            x += side + 8.0;
        }
        if sub.is_empty() {
            painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), fg);
        } else {
            painter.text(pos2(x, rect.top() + 11.0), Align2::LEFT_CENTER, title, egui::FontId::proportional(13.0), fg);
            painter.text(pos2(x, rect.top() + 27.0), Align2::LEFT_CENTER, sub, egui::FontId::proportional(11.0), fg2);
        }
    }
    resp
}

/// A small capsule label in `color` on a soft background of it.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = egui::FontId::proportional(11.0);
    let g = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 14.0, 18.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(9), color.gamma_multiply(0.18));
    ui.painter().galley(rect.center() - g.size() / 2.0, g, color);
    resp
}

/// A small, bold, faint caption above a group (`FILES`).
pub fn section_label(ui: &mut Ui, text: &str) {
    let p = Palette::get(ui.ctx());
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.0).strong().color(p.text3));
}

/// A section title in a settings tab.
pub fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong().size(15.0));
    ui.add_space(2.0);
}

/// A hairline with some space around it.
pub fn section_separator(ui: &mut Ui) {
    ui.add_space(6.0);
    hline(ui);
    ui.add_space(6.0);
}

/// A full-width hairline.
pub fn hline(ui: &mut Ui) {
    let p = Palette::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, p.line.gamma_multiply(0.45)));
}

/// A vertical hairline between toolbar groups.
pub fn vsep(ui: &mut Ui, height: f32) {
    let p = Palette::get(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(9.0, height), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, p.line.gamma_multiply(0.45)));
}

/// A card: a panel on the glass.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    let p = Palette::get(ui.ctx());

    Frame::new().fill(p.fill).corner_radius(CARD_RADIUS).inner_margin(Margin::same(10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    })
}

const CARD_RADIUS: u8 = 10;

/// A thin capsule progress bar.
pub fn progress(ui: &mut Ui, frac: f32, width: f32) -> Response {
    let p = Palette::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    let cr = CornerRadius::same(3);
    ui.painter().rect_filled(rect, cr, p.fill2);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let mut done = rect;
        done.set_width((rect.width() * f).max(6.0));
        gradient_rect(ui.painter(), done, cr, lighten(p.accent, 0.25), p.accent);
    }
    resp
}

/// A status dot, glowing when `glow`.
pub fn dot(ui: &mut Ui, color: Color32, glow: bool) {
    let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
    if glow {
        ui.painter().circle_filled(r.center(), 5.5, color.gamma_multiply(0.3));
    }
    ui.painter().circle_filled(r.center(), 3.5, color);
}

/// A secondary text.
pub fn muted(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(Palette::get(ui.ctx()).text2)
}

/// A stacked bar of shares (`(count, color)`), like a disk usage bar.
pub fn stacked_bar(ui: &mut Ui, parts: &[(usize, Color32)], width: f32, height: f32) -> Response {
    let p = Palette::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "small radius")]
    let r = (height / 2.0).round() as u8;
    ui.painter().rect_filled(rect, CornerRadius::same(r), p.fill2);
    let total: usize = parts.iter().map(|(n, _)| n).sum();
    let shown: Vec<_> = parts.iter().filter(|(n, _)| *n > 0).collect();
    let mut x = rect.left();
    for (k, (n, color)) in shown.iter().enumerate() {
        #[expect(clippy::cast_precision_loss, reason = "a share")]
        let w = rect.width() * *n as f32 / total as f32;
        let seg = egui::Rect::from_min_max(pos2(x, rect.top()), pos2((x + w).min(rect.right()), rect.bottom()));
        // Only the ends of the bar are round.
        let (first, last) = (k == 0, k.saturating_add(1) == shown.len());
        let cr = CornerRadius {
            nw: if first { r } else { 0 },
            sw: if first { r } else { 0 },
            ne: if last { r } else { 0 },
            se: if last { r } else { 0 },
        };
        ui.painter().rect_filled(seg, cr, *color);
        x += w;
    }
    resp
}
