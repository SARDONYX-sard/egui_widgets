//! The directory row of the pages.

use std::path::PathBuf;

use crate::glass::{Button, Icon, LABELED_FIELD_HEIGHT, TextEdit};

/// What a [`PathRow`] does with the file system. Given by the app: this crate only knows egui.
///
/// e.g. `PathActions { open: gui_shared::fs::open_dir_of, pick: gui_shared::fs::pick_folder_from }`
#[derive(Debug, Clone, Copy)]
pub struct PathActions {
    /// Opens the directory `path` in the file manager. `Err`: why it could not.
    pub open: fn(path: &str) -> Result<(), String>,
    /// The folder dialog, starting from `path`. `None`: cancelled.
    pub pick: fn(path: &str) -> Option<PathBuf>,
}

/// A row of a path, like a form of Material UI: its small label is above the path.
/// ```text
///     Output
///  📂 D:\out                     [trailing] [Select]
///  ^  ──────────────────────────
///  opens the path in the file manager
/// ```
#[derive(Debug, Clone, Copy)]
#[must_use = "Call `show` or `show_with` to draw it"]
pub struct PathRow<'a> {
    label: &'a str,
    select: &'a str,
    actions: PathActions,
    /// See [`Self::open_hover`].
    open_hover: Option<&'a str>,
    /// See [`Self::field_hover`].
    field_hover: Option<&'a str>,
    hint: Option<&'a str>,
    button_size: [f32; 2],
}

/// What happened in a [`PathRow`] this frame.
#[derive(Debug, Default)]
#[must_use]
pub struct PathRowOutput {
    /// A path was chosen in the dialog.
    pub picked: bool,
    /// `Enter` was pressed in the field.
    pub submitted: bool,
    /// The path changed, by typing or in the dialog.
    pub changed: bool,
    /// Why the path could not be opened.
    pub open_error: Option<String>,
}

impl<'a> PathRow<'a> {
    /// Default of [`Self::button_size`]. A button in the `trailing` of [`Self::show_with`] should have
    /// the same size.
    pub const BUTTON_SIZE: [f32; 2] = [90.0, 32.0];

    /// The height of a row with a label, e.g. to put something else beside it.
    pub const HEIGHT: f32 = LABELED_FIELD_HEIGHT;

    /// `label`: what the path is of; none if empty, e.g. in a table that has it in a column of its own. A `:` at its
    /// end is not shown, as the path is below it. `select`: the button that opens the dialog.
    #[inline]
    pub const fn new(label: &'a str, select: &'a str, actions: PathActions) -> Self {
        Self { label, select, actions, open_hover: None, field_hover: None, hint: None, button_size: Self::BUTTON_SIZE }
    }

    /// The size of the select button. The open button and a field without a label are as high.
    #[inline]
    pub const fn button_size(mut self, button_size: [f32; 2]) -> Self {
        self.button_size = button_size;
        self
    }

    /// The hover of the open button, which has only an icon, e.g. "Open this path". Markdown is drawn as such
    /// (see [`crate::HoverMarkdown`]).
    #[inline]
    pub const fn open_hover(mut self, open_hover: &'a str) -> Self {
        self.open_hover = Some(open_hover);
        self
    }

    /// The field's hover: what to enter, e.g. which directory and what goes in it. Markdown is drawn
    /// as such (see [`crate::HoverMarkdown`]).
    #[inline]
    pub const fn field_hover(mut self, field_hover: &'a str) -> Self {
        self.field_hover = Some(field_hover);
        self
    }

    /// The field's text while it is empty.
    #[inline]
    pub const fn hint(mut self, hint: Option<&'a str>) -> Self {
        self.hint = hint;
        self
    }

    /// Draws the row.
    #[inline]
    pub fn show(self, ui: &mut egui::Ui, path: &mut String) -> PathRowOutput {
        self.show_with(ui, path, |_| {})
    }

    /// Draws a row of a path that is not chosen here: it can be selected, but not changed. `trailing` (right to left)
    /// is in place of the select button. Returns why the path could not be opened, if so.
    pub fn show_read_only(self, ui: &mut egui::Ui, path: &str, trailing: impl FnOnce(&mut egui::Ui)) -> Option<String> {
        self.row(ui, |ui| {
            let error = self.open_button(ui, path);
            right_to_left(ui, |ui| {
                trailing(ui);
                let mut path = path;
                self.field(ui, &mut path);
            });
            error
        })
    }

    /// Draws the row, with `trailing` between the field and the select button (right to left).
    pub fn show_with(
        self,
        ui: &mut egui::Ui,
        path: &mut String,
        trailing: impl FnOnce(&mut egui::Ui),
    ) -> PathRowOutput {
        self.row(ui, |ui| {
            let open_error = self.open_button(ui, path);
            let output = right_to_left(ui, |ui| self.select_and_field(ui, path, trailing));
            PathRowOutput { open_error, ..output }
        })
    }

    /// The rest of the row, from the right: `[ D:\out ] [trailing] [Select]`
    fn select_and_field(
        &self,
        ui: &mut egui::Ui,
        path: &mut String,
        trailing: impl FnOnce(&mut egui::Ui),
    ) -> PathRowOutput {
        let mut output = PathRowOutput::default();

        let select = Button::new(self.select).glyph(Icon::FolderSearch).min_size(self.button_size.into());
        if ui.add(select).clicked()
            && let Some(picked) = (self.actions.pick)(path.as_str())
        {
            *path = picked.display().to_string();
            output.picked = true;
            output.changed = true;
        }
        trailing(ui);

        let field = self.field(ui, path);
        output.changed |= field.changed();
        output.submitted = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        output
    }

    /// All in the middle of the height of the row.
    fn row<R>(&self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        // As high as the field from the start: else the row is moved down by it.
        let size = egui::vec2(ui.available_width(), self.height());
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), add).inner
    }

    const fn height(&self) -> f32 {
        if self.label.is_empty() { self.button_size[1] } else { Self::HEIGHT }
    }

    /// `📂`. Returns why the path could not be opened, if so.
    fn open_button(&self, ui: &mut egui::Ui, path: &str) -> Option<String> {
        let button = Button::new("").glyph(Icon::FolderOpen).ghost().min_size(egui::Vec2::splat(self.button_size[1]));
        let mut button = ui.add_enabled(!path.trim().is_empty(), button);
        if let Some(hover) = self.open_hover {
            button = crate::markdown::HoverMarkdown::on_hover_markdown(button, hover);
        }
        if button.clicked() { (self.actions.open)(path).err() } else { None }
    }

    /// The path, its label above it.
    fn field(&self, ui: &mut egui::Ui, path: &mut dyn egui::TextBuffer) -> egui::Response {
        let mut field = TextEdit::singleline(path).desired_width(ui.available_width());
        if !self.label.is_empty() {
            // `Output:` -> `Output`
            field = field.label(self.label.trim_end_matches(':'));
        }
        field = field.height(self.height());
        if let Some(hint) = self.hint {
            field = field.hint_text(hint);
        }

        let field = ui.add(field);
        match self.field_hover {
            Some(hover) => crate::markdown::HoverMarkdown::on_hover_markdown(field, hover),
            None => field,
        }
    }
}

/// The buttons take their width first, the field gets the rest.
fn right_to_left<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add).inner
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIONS: PathActions =
        PathActions { open: |path| Err(format!("opened {path}")), pick: |_| Some(PathBuf::from("picked")) };

    /// Draws `add` with `events`. Returns the texts, each with where it is seen.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, add: impl FnMut(&mut egui::Ui)) -> Vec<(String, f32, f32)> {
        let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 200.0)));
        let mut output = ctx.run_ui(egui::RawInput { screen_rect, events, ..Default::default() }, add);
        output.textures_delta.clear(); // No renderer to hand the font atlas to.
        let texts = output.shapes.into_iter().filter_map(|shape| match shape.shape {
            egui::Shape::Text(text) => {
                let rect = text.visual_bounding_rect();
                Some((text.galley.text().to_owned(), rect.left(), rect.center().y))
            }
            _ => None,
        });
        texts.collect()
    }

    fn click(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        let (button, modifiers) = (egui::PointerButton::Primary, egui::Modifiers::NONE);
        vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed, modifiers }]
    }

    #[test]
    fn labels_are_above_their_paths_which_line_up() {
        let ctx = egui::Context::default();
        let (mut a, mut b) = ("D:/a".to_owned(), "D:/b".to_owned());
        let texts = frame(&ctx, Vec::new(), |ui| {
            let _ = PathRow::new("Data directory:", "Select", ACTIONS).show(ui, &mut a);
            let _ = PathRow::new("Out:", "Select", ACTIONS).show(ui, &mut b);
        });
        let of = |wanted: &str| texts.iter().find(|(text, ..)| text == wanted).unwrap_or_else(|| panic!("{texts:?}"));

        for (label, path) in [("Data directory", "D:/a"), ("Out", "D:/b")] {
            let ((_, label_x, label_y), (_, path_x, path_y)) = (of(label), of(path));
            assert!((label_x - path_x).abs() < 2.0 && label_y + 8.0 < *path_y, "{texts:?}");
        }
        assert!((of("D:/a").1 - of("D:/b").1).abs() < 0.5, "{texts:?}");
    }

    #[test]
    fn the_first_button_opens_the_path_and_the_last_selects_one() {
        let ctx = egui::Context::default();
        let mut path = "D:/a".to_owned();
        let mut last = PathRowOutput::default();
        let mut press = |path: &mut String, x: f32| {
            let pos = egui::pos2(x, PathRow::HEIGHT / 2.0);
            for events in [Vec::new(), click(pos, true), click(pos, false)] {
                frame(&ctx, events, |ui| last = PathRow::new("Out", "Select", ACTIONS).show(ui, path));
            }
            std::mem::take(&mut last)
        };

        let open = press(&mut path, 10.0);
        assert_eq!((open.open_error.as_deref(), open.changed), (Some("opened D:/a"), false));
        let select = press(&mut path, 560.0);
        assert!(select.picked && select.changed && select.open_error.is_none());
        assert_eq!(path, "picked");
    }
}
