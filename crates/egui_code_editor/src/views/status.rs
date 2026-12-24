//! The status bar under an editor, like VS Code's:
//!
//! ```text
//! [ NORMAL ]  recording @a  2d  ✖ 1 ⚠ 2        Ln 12, Col 5 (3 selected)   Tab: 4   UTF-8   LF
//! ```
//! The left part is the keymap's (e.g., Vim's mode badge and `:w`, `/foo [2/5]`); keymaps without
//! modes have none. The right part says where the cursor is and what the text is.

use egui_widgets::glass::{Button, ComboBox};

use crate::{CodeEditorState, Keymap, document::Buffer, editor::cursor::Selection, keymap::StatusLine};

/// The height of the status bar's items.
const ITEM_HEIGHT: f32 = 20.0;

/// How wide a tab counts for `Col`, like the tabs drawn in the editor.
const TAB_WIDTH: usize = 4;

/// Draws the status bar of the editor of `state`: [`StatusBar`] without the host's items.
///
/// The badge color follows the mode (see [`crate::StatusMode::color`]). Returns the response of the
/// problem counts: a click on them shows or hides the host's Problems panel (see [`crate::views::problems`]).
pub fn status_line(ui: &mut egui::Ui, state: &CodeEditorState, keymap: Keymap) -> egui::Response {
    StatusBar::new(state, keymap).show(ui).problems
}

/// The status bar, with what the host lets be changed from it, as VS Code's status bar items:
///
/// ```text
/// [ NORMAL ]  ✖ 1 ⚠ 2              Ln 12, Col 5   Tab: 4   UTF-8   LF   Vim ▾   ⚙
///                                                                      ^ keymap  ^ language features
/// ```
/// e.g. `StatusBar::new(&state, keymap).keymap_select(&mut keymap).options(&mut open, "Language features").show(ui)`
#[must_use = "Call `show` to draw it"]
pub struct StatusBar<'a> {
    state: &'a CodeEditorState,
    keymap: Keymap,
    keymap_select: Option<&'a mut Keymap>,
    options: Option<(&'a mut bool, &'a str)>,
}

/// What was done in a [`StatusBar`].
#[derive(Debug)]
pub struct StatusBarOutput {
    /// Of the problem counts: a click shows or hides the host's Problems panel.
    pub problems: egui::Response,
    /// Another keymap was chosen (it is in the `Keymap` given to [`StatusBar::keymap_select`]).
    pub keymap_changed: bool,
    /// The `⚙` of [`StatusBar::options`]: the host's options open at it, e.g. in an
    /// `egui_widgets::AnchoredPopup`.
    pub options: Option<egui::Response>,
}

impl std::fmt::Debug for StatusBar<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatusBar").field("keymap", &self.keymap).finish_non_exhaustive()
    }
}

impl<'a> StatusBar<'a> {
    #[inline]
    pub const fn new(state: &'a CodeEditorState, keymap: Keymap) -> Self {
        Self { state, keymap, keymap_select: None, options: None }
    }

    /// `Vim ▾`: a click lists the keymaps to choose from.
    #[inline]
    pub const fn keymap_select(mut self, keymap: &'a mut Keymap) -> Self {
        self.keymap_select = Some(keymap);
        self
    }

    /// `⚙`: shows / hides the host's options (`open`), with `hover` on it.
    #[inline]
    pub const fn options(mut self, open: &'a mut bool, hover: &'a str) -> Self {
        self.options = Some((open, hover));
        self
    }

    pub fn show(self, ui: &mut egui::Ui) -> StatusBarOutput {
        let Self { state, keymap, keymap_select, options } = self;
        let mut keymap_changed = false;
        let mut gear = None;
        let problems = draw(ui, state, keymap, |ui| {
            if let Some((open, hover)) = options {
                let button = ui.add(Button::selectable(*open, "⚙").small()).on_hover_text(hover);
                if button.clicked() {
                    *open = !*open;
                }
                gear = Some(button);
            }
            if let Some(current) = keymap_select {
                let mut index = Keymap::ALL.iter().position(|keymap| keymap == current).unwrap_or_default();
                let select = ComboBox::from_id_salt("status_keymap").trigger_height(ITEM_HEIGHT).width(84.0);
                if select.show_index(ui, &mut index, Keymap::ALL.len(), |at| Keymap::ALL[at].label()).changed() {
                    *current = Keymap::ALL[index];
                    keymap_changed = true;
                }
            }
        });
        StatusBarOutput { problems, keymap_changed, options: gear }
    }
}

fn draw(
    ui: &mut egui::Ui,
    state: &CodeEditorState,
    keymap: Keymap,
    items: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    ui.horizontal(|ui| {
        if let Some(StatusLine { mode, text }) = state.keymap.status(keymap) {
            // Same width for every mode, so the details do not jump around when it changes.
            let badge = format!(" {:^7} ", mode.label());
            let dark_text = egui::Color32::from_rgb(40, 44, 52);
            ui.label(egui::RichText::new(badge).monospace().strong().color(dark_text).background_color(mode.color()));
            ui.label(egui::RichText::new(text).monospace());
        }
        let counts = state.host_problems.unwrap_or(state.status_problems);
        let problem_response = crate::views::problems::status_counts(ui, counts);

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            // The host's items at the far right, where they are always seen.
            items(ui);
            ui.weak(if state.document.has_crlf() { "CRLF" } else { "LF" });
            ui.weak("UTF-8");
            ui.weak(state.indent.to_string());
            if let Some(cursor) = state.status_cursor {
                ui.weak(cursor.to_string());
            }
        });

        problem_response
    })
    .inner
}

/// What the status bar tells of the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StatusCursor {
    /// 1-based, both.
    line: usize,
    column: usize,
    /// How many chars are selected.
    selected: usize,
}

impl StatusCursor {
    pub(crate) fn of(buf: Buffer<'_>, selection: Selection) -> Self {
        let pos = buf.pos(selection.head);
        Self {
            line: pos.line.saturating_add(1),
            column: visual_column(buf.line(pos.line), pos.column).saturating_add(1),
            selected: selection.range().len(),
        }
    }
}

impl std::fmt::Display for StatusCursor {
    /// `Ln 12, Col 5`, with `(3 selected)` if chars are selected.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { line, column, selected } = self;
        write!(f, "Ln {line}, Col {column}")?;
        if *selected > 0 { write!(f, " ({selected} selected)") } else { Ok(()) }
    }
}

/// The on-screen column of char `column`: a tab reaches the next tab stop, as VS Code counts it.
///
/// e.g., `\t\tab`, char 3 -> 9
fn visual_column(line: &str, column: usize) -> usize {
    line.chars().take(column).fold(0, |visual: usize, c| {
        let next = visual.saturating_add(1);
        if c == '\t' { next.next_multiple_of(TAB_WIDTH) } else { next }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_columns_like_the_screen() {
        assert_eq!(visual_column("abc", 2), 2);
        assert_eq!(visual_column("\t\tab", 3), 9);
        assert_eq!(visual_column("a\tb", 2), 4);
        assert_eq!(visual_column("ab", 9), 2); // past the end
    }

    #[test]
    fn tells_the_cursor_and_selection() {
        let document = crate::document::Document::of("first\n\tsecond");
        let told =
            |anchor, head| StatusCursor::of(document.buffer("first\n\tsecond"), Selection { anchor, head }).to_string();
        assert_eq!(told(8, 8), "Ln 2, Col 6");
        assert_eq!(told(3, 0), "Ln 1, Col 1 (3 selected)");
    }
}
