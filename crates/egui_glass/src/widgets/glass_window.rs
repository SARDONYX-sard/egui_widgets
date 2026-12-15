//! Glass-styled windows and modal dialogs.

use egui::{
    Align, Align2, Color32, Context, Frame, Id, Layout, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2, vec2,
};

use crate::Palette;

const MARGIN: i8 = 22;
const RADIUS: u8 = 20;

/// The screen height used by [`GlassWindow::tall`].
pub const TALL_SHARE: f32 = 0.7;

/// A resizable window or a centered modal dialog.
#[derive(Debug)]
#[must_use = "Call `show` to draw the window"]
pub struct GlassWindow {
    id: Id,
    title: String,
    subtitle: Option<String>,
    size: Vec2,
    percent: Option<Vec2>,
    min_width: f32,
    tall: bool,
    modal_share: Option<f32>,
    backdrop_rect: Option<Rect>,
    overlay: bool,
    scroll: bool,
    close_on_escape: bool,
    backdrop_alpha: u8,
}

impl GlassWindow {
    pub fn new(id_salt: &str, title: impl Into<String>) -> Self {
        Self {
            id: Id::unique(("glass_window", id_salt)),
            title: title.into(),
            subtitle: None,
            size: vec2(520.0, 0.0),
            percent: None,
            min_width: 280.0,
            tall: false,
            modal_share: None,
            backdrop_rect: None,
            overlay: false,
            scroll: false,
            close_on_escape: true,
            backdrop_alpha: 145,
        }
    }

    #[inline]
    pub fn subtitle(mut self, text: impl Into<String>) -> Self {
        self.subtitle = Some(text.into());
        self
    }

    /// The initial content size in points.
    /// A height of zero fits the content.
    #[inline]
    pub const fn size(mut self, width: f32, height: f32) -> Self {
        self.size = vec2(width, height);
        self
    }

    /// The content size as a fraction of the viewport.
    /// Takes precedence over [`Self::size`].
    #[inline]
    pub const fn percent(mut self, percent: Vec2) -> Self {
        self.percent = Some(percent);
        self
    }

    /// The minimum width in points.
    #[inline]
    pub const fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Uses [`TALL_SHARE`] of the viewport height.
    #[inline]
    pub const fn tall(mut self) -> Self {
        self.tall = true;
        self
    }

    /// Keep Escape available to embedded editors.
    pub const fn close_on_escape(mut self, enabled: bool) -> Self {
        self.close_on_escape = enabled;
        self
    }

    /// Override the modal dimming strength.
    pub const fn backdrop_alpha(mut self, alpha: u8) -> Self {
        self.backdrop_alpha = alpha;
        self
    }

    /// Bring an already open dialog to the front.
    pub fn bring_to_front(self, ctx: &Context) -> Self {
        ctx.move_to_top(egui::Modal::default_area(self.id).layer());
        self
    }

    /// Opens a fixed, centered modal.
    #[inline]
    pub const fn modal(mut self, share: f32) -> Self {
        self.modal_share = Some(share);
        self
    }

    /// Open a centered modal using the configured size, percent or tall height.
    #[inline]
    pub const fn overlay(mut self) -> Self {
        self.overlay = true;
        self
    }

    const fn is_modal(&self) -> bool {
        self.overlay || self.modal_share.is_some()
    }

    /// Restricts the modal backdrop to the given rectangle.
    ///
    /// Use the client area to exclude a custom application title bar.
    #[inline]
    pub const fn backdrop_rect(mut self, rect: Rect) -> Self {
        self.backdrop_rect = Some(rect);
        self
    }

    /// Scrolls the content vertically.
    #[inline]
    pub const fn scroll(mut self) -> Self {
        self.scroll = true;
        self
    }

    /// Shows the window and returns the content's value.
    pub fn show<R>(self, ctx: &Context, open: &mut bool, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        if !*open {
            return None;
        }

        let frame = glass_frame(ctx);

        if self.is_modal() {
            let frame = frame.shadow(egui::epaint::Shadow {
                offset: [0, 14],
                blur: 36,
                spread: 5,
                color: Color32::from_black_alpha(150),
            });
            return Some(self.show_modal(ctx, open, frame, add));
        }

        let size = self.content_size(ctx.content_rect().size());

        self.show_window(ctx, open, frame, size, add)
    }

    /// A compact confirmation dialog whose height follows its content.
    pub fn prompt<R>(ctx: &Context, id: Id, add: impl FnOnce(&mut Ui) -> R) -> egui::ModalResponse<R> {
        let mut material = None;
        let response = egui::Modal::new(id)
            .frame(glass_frame(ctx))
            .backdrop_color(Color32::from_black_alpha(145))
            .show(ctx, |ui| {
                material = Some(reserve_material(ui));
                add(ui)
            });
        if let Some((painter, slot)) = material {
            paint_material(ctx, &painter, slot, response.response.rect, true);
        }
        response
    }

    /// Shows a regular, resizable window.
    fn show_window<R>(
        &self,
        ctx: &Context,
        open: &mut bool,
        frame: Frame,
        size: Vec2,
        add: impl FnOnce(&mut Ui) -> R,
    ) -> Option<R> {
        let fixed_height = size.y > 0.0;

        let mut close = false;
        let mut material = None;
        let window = egui::Window::new(&self.title)
            .id(self.id)
            .open(open)
            .title_bar(false)
            .frame(frame)
            .collapsible(false)
            .resizable(true)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .default_width(size.x)
            .min_width(self.min_width.min(size.x));

        let window = if fixed_height { window.default_height(size.y).min_height(80.0) } else { window };

        let response = window.show(ctx, |ui| {
            let bounds = ui.available_rect_before_wrap();
            material = Some(reserve_material(ui));

            close = self.show_header(ui);
            ui.add_space(12.0);
            self.show_subtitle(ui);

            if fixed_height {
                let body = remaining_body(ui, bounds);
                self.show_body(ui, body, add)
            } else {
                self.show_auto_body(ui, add)
            }
        });

        if let (Some(r), Some((painter, slot))) = (&response, material) {
            paint_material(ctx, &painter, slot, r.response.rect, false);
        }

        if close {
            *open = false;
        }

        if self.close_on_escape && response.as_ref().is_some_and(|r| escape_closes(ctx, r.response.layer_id)) {
            *open = false;
        }

        response.and_then(|r| r.inner)
    }

    /// Shows a modal whose size is independent of its contents.
    fn show_modal<R>(&self, ctx: &Context, open: &mut bool, frame: Frame, add: impl FnOnce(&mut Ui) -> R) -> R {
        let viewport = ctx.content_rect();
        let backdrop = self.backdrop_rect.unwrap_or_else(|| crate::chrome::client_area(ctx)).intersect(viewport);

        let size = self.content_size(backdrop.size());
        let mut close = false;
        let mut material = None;

        let area = egui::Modal::default_area(self.id).constrain_to(backdrop);

        // Paint only the requested backdrop region.
        // The native modal backdrop is kept transparent.
        ctx.layer_painter(area.layer()).with_clip_rect(backdrop).rect_filled(
            backdrop,
            0.0,
            Color32::from_black_alpha(self.backdrop_alpha),
        );

        let response =
            egui::Modal::new(self.id).area(area).frame(frame).backdrop_color(Color32::TRANSPARENT).show(ctx, |ui| {
                material = Some(reserve_material(ui));

                // Establish finite bounds before laying out content.
                ui.set_min_size(size);
                ui.set_max_size(size);

                let bounds = Rect::from_min_size(ui.cursor().min, size);

                close = self.show_header(ui);

                self.show_subtitle(ui);
                ui.add_space(10.0);

                let body = remaining_body(ui, bounds);
                self.show_body(ui, body, add)
            });

        if let Some((painter, slot)) = material {
            paint_material(ctx, &painter, slot, response.response.rect, true);
        }

        // egui registers the top modal at the end of its first frame.
        let first_escape = self.close_on_escape
            && !response.any_popup_open
            && ctx.memory(|m| m.top_modal_layer().is_none())
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if close
            || first_escape
            || response.backdrop_response.clicked()
            || response.response.should_close()
            || (self.close_on_escape && response.should_close())
        {
            *open = false;
        }

        response.inner
    }

    /// Shows the modal title and close button.
    fn show_header(&self, ui: &mut Ui) -> bool {
        let p = Palette::get(ui.ctx());
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        let close = close_button(ui, self.id, rect, &p);

        let title_rect = rect.shrink2(vec2(38.0, 0.0));
        ui.painter().with_clip_rect(title_rect).text(
            rect.center(),
            Align2::CENTER_CENTER,
            &self.title,
            egui::FontId::proportional(14.0),
            p.text,
        );
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.line.gamma_multiply(0.45)));
        close
    }

    /// Shows the optional subtitle.
    fn show_subtitle(&self, ui: &mut Ui) {
        if let Some(subtitle) = &self.subtitle {
            let p = Palette::get(ui.ctx());

            ui.label(RichText::new(subtitle).size(12.0).color(p.text3));

            ui.add_space(8.0);
        }
    }

    /// Shows content inside a bounded, isolated child UI.
    ///
    /// The child's measured size is not propagated to the parent.
    fn show_body<R>(&self, ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
        let rect = rect.intersect(ui.clip_rect());
        ui.allocate_rect(rect, Sense::hover());

        let mut body =
            ui.new_child(UiBuilder::new().id_salt("body").max_rect(rect).layout(Layout::top_down(Align::Min)));

        body.set_clip_rect(rect);

        if self.scroll {
            egui::ScrollArea::vertical().auto_shrink(false).show(&mut body, add).inner
        } else {
            add(&mut body)
        }
    }

    /// Shows content that determines its own height.
    fn show_auto_body<R>(&self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
        if self.scroll { egui::ScrollArea::vertical().auto_shrink(true).show(ui, add).inner } else { add(ui) }
    }

    /// Resolves the content size independently of previous frames.
    fn content_size(&self, viewport: Vec2) -> Vec2 {
        let margin = Vec2::splat(f32::from(MARGIN) * 2.0);
        let available = (viewport - margin).max(Vec2::ZERO);

        let mut size = if let Some(percent) = self.percent {
            viewport * percent - margin
        } else if let Some(share) = self.modal_share {
            viewport * share - margin
        } else {
            self.size
        };

        if self.percent.is_none() && self.modal_share.is_none() && self.tall {
            size.y = viewport.y.mul_add(TALL_SHARE, -margin.y);
        }

        size.x = size.x.max(self.min_width).min(available.x);

        size.y = if self.is_modal() { size.y.max(80.0).min(available.y) } else { size.y.max(0.0).min(available.y) };

        size
    }
}

fn remaining_body(ui: &Ui, bounds: Rect) -> Rect {
    let min = ui.cursor().min;
    Rect::from_min_max(min, bounds.max.max(min))
}

fn reserve_material(ui: &Ui) -> (egui::Painter, egui::layers::ShapeIdx) {
    let painter = ui.ctx().layer_painter(ui.layer_id());
    let slot = painter.add(egui::Shape::Noop);

    (painter, slot)
}

fn escape_closes(ctx: &Context, layer: egui::LayerId) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
        && !egui::Popup::is_any_open(ctx)
        && ctx.top_layer_id() == Some(layer)
}

fn close_button(ui: &Ui, id: Id, rect: Rect, p: &Palette) -> bool {
    let center = rect.right_center() - vec2(17.0, 0.0);
    let close_rect = Rect::from_center_size(center, vec2(34.0, 28.0));
    let response = ui.interact(close_rect, id.with("glass_close"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Close"));
    let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
    ui.painter().rect_filled(close_rect, 7.0, p.fill2.gamma_multiply(hover));
    let stroke = Stroke::new(1.5, crate::paint::lerp(p.text2, p.text, hover));
    ui.painter().line_segment([center - vec2(4.5, 4.5), center + vec2(4.5, 4.5)], stroke);
    ui.painter().line_segment([center + vec2(-4.5, 4.5), center + vec2(4.5, -4.5)], stroke);
    response.on_hover_text("Close (Esc)").clicked()
}

/// Frosted material approximation; does not sample the framebuffer.
fn glass_frame(ctx: &Context) -> Frame {
    let dark = ctx.global_style().visuals.dark_mode;
    Frame::window(&ctx.global_style())
        .inner_margin(MARGIN)
        .corner_radius(RADIUS)
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .shadow(egui::epaint::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 2,
            color: Color32::from_black_alpha(if dark { 105 } else { 48 }),
        })
}

/// Paint the final window bounds into the slot reserved before its content.
fn paint_material(ctx: &Context, painter: &egui::Painter, slot: egui::layers::ShapeIdx, rect: Rect, modal: bool) {
    let radius = egui::CornerRadius::same(RADIUS);
    let mut shapes = vec![crate::frost::surface_shape(ctx, rect, radius)];

    if modal {
        let dark = ctx.global_style().visuals.dark_mode;
        let tint = if dark { Color32::from_white_alpha(12) } else { Color32::from_white_alpha(28) };
        shapes.push(egui::epaint::RectShape::filled(rect, radius, tint).into());
    }

    if !modal {
        let p = crate::Palette::get(ctx);
        let edge = if p.dark { egui::Color32::from_white_alpha(38) } else { egui::Color32::from_black_alpha(35) };
        shapes.push(
            egui::epaint::RectShape::stroke(rect, radius, Stroke::new(1.0, edge), egui::StrokeKind::Inside).into(),
        );
    }

    painter.set(slot, egui::Shape::Vec(shapes));
}
