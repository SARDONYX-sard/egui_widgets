// SPDX-FileCopyrightText: (C) 2026 Pawel Jankiewicz, SARDONYX
// SPDX-License-Identifier: MIT
// ref: https://github.com/pjankiewicz/egui-shadcn/tree/fa5ceeed623eea983765fa4f886dd610d8b39470/src/widgets
//! Glass drop-ins for [`egui::TextEdit`] and [`egui::Label`].

use super::theme::{Palette, interpolate_color};

/// A framed single-line text input, like [`egui::TextEdit::singleline`].
///
/// The response is the inner [`egui::TextEdit`]'s one.
#[must_use = "You should put this widget in a ui with `ui.add(widget);`"]
pub struct TextEdit<'a> {
    text: &'a mut dyn egui::TextBuffer,
    hint_text: egui::WidgetText,
    desired_width: Option<f32>,
    id_salt: Option<egui::IdSalt>,
    password: bool,
    char_limit: usize,
    interactive: bool,
    height: f32,
    /// See [`Self::label`].
    label: Option<egui::WidgetText>,
}

/// Default of [`TextEdit::height`] and [`NumberInput::height`]: `h-8`.
const FIELD_HEIGHT: f32 = 32.0;

/// Of the text of a field that cannot be changed. Of the text color, as a theme may have a secondary one that is nearly
/// the same: 0.6 is seen beside the text of other fields, and clearer than a hint.
const READ_ONLY_ALPHA: f32 = 0.6;

/// The height of a [`TextEdit`] with a label: a line of the small font (11.5 points, at most 16 high with the fonts of
/// CJK), the text (14 points, at most 24 with its margin), and the line below.
pub const LABELED_FIELD_HEIGHT: f32 = 42.0;

impl std::fmt::Debug for TextEdit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextEdit").field("text", &self.text.as_str()).finish_non_exhaustive()
    }
}

impl<'a> TextEdit<'a> {
    #[inline]
    pub fn singleline(text: &'a mut dyn egui::TextBuffer) -> Self {
        Self {
            text,
            hint_text: egui::WidgetText::default(),
            desired_width: None,
            id_salt: None,
            password: false,
            char_limit: usize::MAX,
            interactive: true,
            height: FIELD_HEIGHT,
            label: None,
        }
    }

    /// A small label above the text (not in egui), so that it is clear which field it is of. In place of the frame there
    /// is a line below: in a frame the label is hard to tell from the text.
    /// The field gets [`LABELED_FIELD_HEIGHT`]; for another one call [`Self::height`] after this.
    /// ```text
    /// Output
    /// D:\out
    /// ────────────────
    /// ```
    /// The line has the accent color with the keyboard focus. It is dotted, and the text is darker, if the text cannot
    /// be changed (a `&str`, or [`Self::interactive`] is off), so that nobody waits for a cursor.
    ///
    /// As in Material UI the label is in the place of the text, as large as it, while there is nothing else to see: no
    /// text, no [`Self::hint_text`] and no keyboard focus.
    #[inline]
    pub fn label(mut self, label: impl Into<egui::WidgetText>) -> Self {
        self.label = Some(label.into());
        self.height = LABELED_FIELD_HEIGHT;
        self
    }

    /// The field's height (not in egui), e.g. smaller in a dense list.
    #[inline]
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    /// A source for the unique [`egui::Id`], e.g. `.id_salt("second_text_edit_field")`.
    #[inline]
    pub fn id_salt(mut self, id_salt: impl egui::AsIdSalt) -> Self {
        self.id_salt = Some(egui::IdSalt::new(id_salt));
        self
    }

    /// If true, hide the letters from view and prevent copying from the field.
    #[inline]
    pub const fn password(mut self, password: bool) -> Self {
        self.password = password;
        self
    }

    /// Sets the limit for the amount of characters can be entered
    #[inline]
    pub const fn char_limit(mut self, limit: usize) -> Self {
        self.char_limit = limit;
        self
    }

    /// Default is `true`. If set to `false` then you cannot interact with the text.
    #[inline]
    pub const fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Show a faint hint text when the text field is empty.
    #[inline]
    pub fn hint_text(mut self, hint_text: impl Into<egui::WidgetText>) -> Self {
        self.hint_text = hint_text.into();
        self
    }

    /// Defaults to the available width.
    #[inline]
    pub const fn desired_width(mut self, desired_width: f32) -> Self {
        self.desired_width = Some(desired_width);
        self
    }
}

impl egui::Widget for TextEdit<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let theme = Palette::get(ui.ctx());

        let width = self.desired_width.unwrap_or_else(|| ui.available_width());
        let size = egui::vec2(width, self.height);
        let (outer_rect, text_rect) =
            if self.label.is_some() { labeled_field(ui, size) } else { field_frame(ui, &theme, size) };
        let is_editable = self.interactive && self.text.is_mutable();
        let text_margin = if self.label.is_some() { 0 } else { 4 };
        // Below the text, which gets the clicks on itself.
        let label = self.label.map(|label| {
            let field = ui.interact(outer_rect, ui.next_auto_id().with("field"), egui::Sense::click());
            (label, if is_editable { field.on_hover_cursor(egui::CursorIcon::Text) } else { field })
        });
        let is_blank = self.text.as_str().is_empty() && self.hint_text.is_empty();

        let mut child_ui = ui.new_child(
            egui::UiBuilder::new().max_rect(text_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );

        let mut text_edit = egui::TextEdit::singleline(self.text)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(text_margin, 2)))
            .hint_text(self.hint_text)
            .text_color(if is_editable { theme.text } else { theme.text.gamma_multiply(READ_ONLY_ALPHA) })
            .desired_width(child_ui.available_width())
            .password(self.password)
            .char_limit(self.char_limit)
            .interactive(self.interactive);
        if let Some(id_salt) = self.id_salt {
            text_edit = text_edit.id_salt(id_salt);
        }
        let response = child_ui.add(text_edit);
        if let Some((label, field)) = label {
            if field.clicked() && is_editable {
                response.request_focus();
            }
            let is_above = !is_blank || response.has_focus();
            let above = ui.ctx().animate_bool(response.id.with("label"), is_above);
            field_name(ui, &theme, &label, (outer_rect, text_rect), above);
            if is_editable {
                field_line(ui, &theme, outer_rect, response.has_focus());
            } else {
                dotted_line(ui, &theme, outer_rect);
            }
        } else if response.has_focus() {
            field_focus(ui, &theme, outer_rect);
        }
        response
    }
}

/// The frame of a field (its background and border a little stronger while pointed at): allocates it and
/// returns `(the frame, inside its padding)`.
fn field_frame(ui: &mut egui::Ui, theme: &Palette, size: egui::Vec2) -> (egui::Rect, egui::Rect) {
    let h_padding: f32 = 10.0; // px-2.5
    let v_padding: f32 = if size.y < FIELD_HEIGHT { 1.0 } else { 4.0 }; // py-1
    let cr = egui::CornerRadius::same(theme.menu_radius);
    let base_bg = interpolate_color(theme.fill2, theme.fill, 0.4);

    let (outer_rect, outer_response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let outer_hovered = outer_response.hovered() || ui.rect_contains_pointer(outer_rect);
    let (bg, border_color) = if outer_hovered { (theme.fill2, theme.line_strong) } else { (base_bg, theme.line) };
    ui.painter().rect_filled(outer_rect, cr, bg);
    let border = egui::Stroke::new(1.0_f32, border_color);
    ui.painter().rect_stroke(outer_rect, cr, border, egui::epaint::StrokeKind::Inside);

    let inner_rect = egui::Rect::from_min_max(
        egui::pos2(outer_rect.min.x + h_padding, outer_rect.min.y + v_padding),
        egui::pos2(outer_rect.max.x - h_padding, outer_rect.max.y - v_padding),
    );
    (outer_rect, inner_rect)
}

/// Allocates a field with a label. Returns `(all of it, the place of the text)`.
fn labeled_field(ui: &mut egui::Ui, size: egui::Vec2) -> (egui::Rect, egui::Rect) {
    let (outer_rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut text_rect = outer_rect;
    text_rect.min.y += ui.text_style_height(&egui::TextStyle::Small);
    text_rect.max.y -= 2.0; // The line while it has the keyboard.
    (outer_rect, text_rect)
}

/// The line below a field with a label: clearer while pointed at, and thick in the accent color with the keyboard.
fn field_line(ui: &egui::Ui, theme: &Palette, field: egui::Rect, has_focus: bool) {
    let line = if has_focus {
        egui::Stroke::new(2.0_f32, theme.accent)
    } else if ui.rect_contains_pointer(field) {
        egui::Stroke::new(1.0_f32, theme.text2)
    } else {
        egui::Stroke::new(1.0_f32, theme.text3)
    };
    ui.painter().hline(field.x_range(), field.bottom() - line.width / 2.0, line);
}

/// The line below a field with a label that cannot be changed.
fn dotted_line(ui: &egui::Ui, theme: &Palette, field: egui::Rect) {
    let y = field.bottom() - 0.5;
    let ends = [egui::pos2(field.left(), y), egui::pos2(field.right(), y)];
    ui.painter().extend(egui::Shape::dashed_line(&ends, egui::Stroke::new(1.0_f32, theme.text3), 2.0, 3.0));
}

/// The label of a field, cut off with `…` if it is too long. `above`: 0.0 is in the place of the text, 1.0 is small at
/// the top, and it is on its way in between.
fn field_name(
    ui: &egui::Ui,
    theme: &Palette,
    label: &egui::WidgetText,
    (field, text): (egui::Rect, egui::Rect),
    above: f32,
) {
    let size = |style: egui::TextStyle| style.resolve(ui.style()).size;
    // In steps of half a point: each size of a glyph takes its place in the font texture.
    let font_size = egui::lerp(size(egui::TextStyle::Body)..=size(egui::TextStyle::Small), above);
    let font = egui::FontId::proportional((font_size * 2.0).round() / 2.0);

    let galley = label.clone().into_galley(ui, Some(egui::TextWrapMode::Truncate), field.width(), font);

    let in_text = text.center().y - galley.size().y / 2.0;
    let top = egui::lerp(in_text..=field.top(), above);
    ui.painter().galley(egui::pos2(field.left(), top), galley, theme.text2);
}

/// The border of a field with the keyboard: clear, but without the accent, which would draw the eye
/// from the text in it.
fn field_focus(ui: &egui::Ui, theme: &Palette, outer_rect: egui::Rect) {
    let border = egui::Stroke::new(1.0_f32, theme.text2);
    let radius = egui::CornerRadius::same(theme.menu_radius);
    ui.painter().rect_stroke(outer_rect, radius, border, egui::epaint::StrokeKind::Inside);
}

/// A row as high as a field from the start, its contents in its middle: a label put in before a
/// field is beside it, not above (in the middle of the lower row `ui.horizontal` starts with).
///
/// e.g. `Output format: [HKX SE (64-bit) ▼]`
pub fn field_row<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let row = egui::vec2(ui.available_width(), FIELD_HEIGHT);
    ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), add_contents)
}

/// A label as high as a field, its text in its middle: e.g. in a grid's cell beside a field.
pub fn field_label(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    field_row(ui, |ui| ui.label(text)).inner
}

/// A framed number, dragged or typed, like [`egui::DragValue`] in the frame of [`TextEdit`].
///
/// The response is the inner [`egui::DragValue`]'s one.
#[must_use = "You should put this widget in a ui with `ui.add(widget);`"]
pub struct NumberInput<'a> {
    inner: egui::DragValue<'a>,
    desired_width: Option<f32>,
    height: f32,
}

impl std::fmt::Debug for NumberInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NumberInput").field("height", &self.height).finish_non_exhaustive()
    }
}

impl<'a> NumberInput<'a> {
    #[inline]
    pub fn new<Num: egui::emath::Numeric>(value: &'a mut Num) -> Self {
        Self { inner: egui::DragValue::new(value), desired_width: None, height: FIELD_HEIGHT }
    }

    /// How much the value changes per point dragged.
    #[inline]
    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.inner = self.inner.speed(speed);
        self
    }

    /// The values it can take.
    #[inline]
    pub fn range<Num: egui::emath::Numeric>(mut self, range: std::ops::RangeInclusive<Num>) -> Self {
        self.inner = self.inner.range(range);
        self
    }

    /// At most this many decimals are shown and kept.
    #[inline]
    pub fn max_decimals(mut self, max_decimals: usize) -> Self {
        self.inner = self.inner.max_decimals(max_decimals);
        self
    }

    /// Defaults to the available width.
    #[inline]
    pub const fn desired_width(mut self, desired_width: f32) -> Self {
        self.desired_width = Some(desired_width);
        self
    }

    /// The field's height (not in egui), e.g. smaller in a dense list.
    #[inline]
    pub const fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
}

impl egui::Widget for NumberInput<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let theme = Palette::get(ui.ctx());
        let width = self.desired_width.unwrap_or_else(|| ui.available_width());
        let (outer_rect, inner_rect) = field_frame(ui, &theme, egui::vec2(width, self.height));
        let mut child_ui = ui.new_child(
            egui::UiBuilder::new().max_rect(inner_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );

        // The frame is the field's: egui's own is not drawn.
        let widgets = &mut child_ui.visuals_mut().widgets;
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
            state.bg_fill = egui::Color32::TRANSPARENT;
            state.weak_bg_fill = egui::Color32::TRANSPARENT;
            state.bg_stroke = egui::Stroke::NONE;
            state.fg_stroke.color = theme.text;
        }
        let response = child_ui.add_sized(inner_rect.size(), self.inner);
        if response.has_focus() || response.dragged() {
            field_focus(ui, &theme, outer_rect);
        }
        response
    }
}

/// Static text: `text-sm font-medium`, like [`egui::Label`].
#[derive(Debug)]
#[must_use = "You should put this widget in a ui with `ui.add(widget);`"]
pub struct Label {
    text: egui::WidgetText,
}

impl Label {
    #[inline]
    pub fn new(text: impl Into<egui::WidgetText>) -> Self {
        Self { text: text.into() }
    }
}

impl egui::Widget for Label {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let color = Palette::get(ui.ctx()).text;
        let galley = ui.painter().layout_no_wrap(self.text.text().to_owned(), egui::FontId::proportional(14.0), color);

        let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().galley(rect.min, galley, color);
        }

        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws a field with the label `Output` until nothing moves. Returns the top of the label.
    fn label_top(ctx: &egui::Context, text: &mut String, hint: &str, press: Option<egui::Pos2>) -> f32 {
        let mut top = f32::NAN;
        for frame in 0..20_u8 {
            let events = match (press, frame) {
                (Some(pos), 1 | 2) => {
                    let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
                    let press = egui::Event::PointerButton { pos, button, pressed: frame == 1, modifiers };
                    vec![egui::Event::PointerMoved(pos), press]
                }
                _ => Vec::new(),
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 100.0))),
                time: Some(f64::from(frame) * 0.1), // A press of 0.1 s: a long one is no click.
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                ui.add(TextEdit::singleline(text).hint_text(hint).label("Output"));
            });
            output.textures_delta.clear(); // No renderer to hand the font atlas to.
            for shape in output.shapes {
                if let egui::Shape::Text(shape) = shape.shape
                    && shape.galley.text() == "Output"
                {
                    top = shape.pos.y;
                }
            }
        }
        top
    }

    #[test]
    fn the_label_is_in_the_place_of_the_text_while_there_is_nothing_else() {
        let blank = label_top(&egui::Context::default(), &mut String::new(), "", None);
        let filled = label_top(&egui::Context::default(), &mut "D:/out".to_owned(), "", None);
        let hinted = label_top(&egui::Context::default(), &mut String::new(), "e.g. D:/out", None);
        assert!(filled + 5.0 < blank, "{filled} {blank}");
        assert!((filled - hinted).abs() < 0.1, "{filled} {hinted}");
    }

    #[test]
    fn a_click_anywhere_in_the_field_moves_the_label_up() {
        let filled = label_top(&egui::Context::default(), &mut "D:/out".to_owned(), "", None);
        for y in [3.0, LABELED_FIELD_HEIGHT / 2.0, LABELED_FIELD_HEIGHT - 3.0] {
            let clicked = label_top(&egui::Context::default(), &mut String::new(), "", Some(egui::pos2(100.0, y)));
            assert!((filled - clicked).abs() < 0.1, "{y}: {filled} {clicked}");
        }
    }
}
