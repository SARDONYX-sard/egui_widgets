//! Draws the find bar and the "go to line" bar. The state and the search are in [`crate::popups::find`].

use egui::Key;
use egui_widgets::glass::{Button, Icon};

use super::{FindBar, Kind};
use crate::{
    document::{Buffer, Editing},
    editor::{overlays, placed::Placed},
    search::index_of,
    text_pos::LinePos,
};

impl FindBar {
    /// Draws the bar at the top right of `editor_rect` (the visible part of the editor), and
    /// marks the current match (the editor shows no selection while the bar has the focus).
    /// The replace field can be shown unless the text is read only.
    pub(crate) fn ui(
        &mut self,
        ui: &egui::Ui,
        id: egui::Id,
        editor_rect: egui::Rect,
        (editing, placed): (&mut Editing<'_>, &Placed),
    ) {
        let Some(kind) = self.open else { return };
        let ctx = ui.ctx();
        let buf = editing.buf();
        // For the mark and the counter.
        let matches = self.highlight().map(|matcher| buf.matches(&matcher)).unwrap_or_default();
        if let Some(current) = self.current_in(ctx, id, &matches)
            && placed.visible().contains(&buf.line_of(current.start))
        {
            overlays::block_selection(ui, (buf, placed), &[current]);
        }

        egui::Area::new(id.with("find_bar"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(editor_rect.right_top() + egui::vec2(-16.0, 4.0))
            .show(ctx, |ui| {
                crate::widget_frame(ui.style()).show(ui, |ui| match kind {
                    Kind::Find => self.find_and_replace_ui(ui, id, editing, &matches),
                    Kind::GotoLine => {
                        ui.horizontal(|ui| self.goto_ui(ui, id, editing.buf()));
                    }
                });
            });
    }

    /// The find row, and the replace row under it while it is shown. `matches`: the query's.
    fn find_and_replace_ui(
        &mut self,
        ui: &mut egui::Ui,
        id: egui::Id,
        editing: &mut Editing<'_>,
        matches: &[std::ops::Range<usize>],
    ) {
        let editable = !editing.is_read_only();
        let replacing = editable && self.replacing;
        ui.horizontal(|ui| {
            // `˃` / `˅`, as VS Code's: the replace field shown or not.
            if editable {
                let chevron = if replacing { Icon::ChevronDown } else { Icon::ChevronRight };
                let toggle = ui.add(Button::new("").glyph(chevron).small());
                if toggle.on_hover_text("Toggle Replace (Ctrl+H)").clicked() {
                    self.replacing = !self.replacing;
                }
            }
            self.find_ui(ui, id, editing.buf(), matches);
        });
        if !replacing {
            return;
        }
        ui.horizontal(|ui| {
            // Under the query, past the toggle.
            ui.add_space(ui.spacing().interact_size.y + ui.spacing().item_spacing.x);
            self.replace_ui(ui, id, editing);
        });
    }

    /// `[replacement] (replace) (replace all)`
    fn replace_ui(&mut self, ui: &mut egui::Ui, id: egui::Id, editing: &mut Editing<'_>) {
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.replacement)
                .hint_text("Replace")
                .desired_width(200.0)
                .id(id.with("find_replacement")),
        );
        let (enter, all_keys) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.command && i.modifiers.alt));
        // A single-line `TextEdit` gives up the focus on `Enter`: take it back.
        let submitted = field.lost_focus() && enter;
        if submitted {
            field.request_focus();
        }
        let one = ui.add(Button::new("").glyph(Icon::Replace).small()).on_hover_text("Replace (Enter)").clicked()
            || (submitted && !all_keys);
        let all = ui
            .add(Button::new("").glyph(Icon::ReplaceAll).small())
            .on_hover_text("Replace All (Ctrl+Alt+Enter)")
            .clicked()
            || (submitted && all_keys);
        if all {
            self.replace_all(ui.ctx(), id, editing);
        } else if one {
            self.replace_current(ui.ctx(), id, editing);
        }
        if all || one {
            ui.ctx().request_repaint(); // the text is drawn before the replace: again, with it
        }
    }

    /// `[query] .* 2/5 ↑ ↓ ✖`
    fn find_ui(&mut self, ui: &mut egui::Ui, id: egui::Id, buf: Buffer<'_>, matches: &[std::ops::Range<usize>]) {
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .hint_text("Find")
                .desired_width(200.0)
                .id(id.with("find_query")),
        );
        self.take_focus(&field);
        if field.changed() {
            self.select_from_origin(ui.ctx(), id, buf);
        }

        // `.*`, as VS Code's: the query is a regex.
        let regex = egui_widgets::glass::Button::selectable(self.regex, egui::RichText::new(".*").monospace()).small();
        if ui.add(regex).on_hover_text("Use regular expression").clicked() {
            self.regex = !self.regex;
            self.select_from_origin(ui.ctx(), id, buf);
        }
        let total = matches.len();
        let current = self.current_in(ui.ctx(), id, matches).and_then(|range| index_of(matches, range.start));
        let counter = match (total, current) {
            (0, _) if self.query.is_empty() => String::new(),
            (0, _) => "No results".to_string(),
            (total, Some(current)) => format!("{current}/{total}"),
            (total, None) => format!("?/{total}"),
        };
        ui.label(egui::RichText::new(counter).weak());

        let (enter, shift) = ui.input(|i| (i.key_pressed(Key::Enter), i.modifiers.shift));
        // A single-line `TextEdit` gives up the focus on `Enter`: take it back.
        let submitted = field.lost_focus() && enter;
        if submitted {
            self.jump(ui.ctx(), id, buf, !shift);
            self.focus_field = true;
        }
        if ui.small_button("↑").on_hover_text("Previous match (Shift+Enter, Shift+F3)").clicked() {
            self.jump(ui.ctx(), id, buf, false);
        }
        if ui.small_button("↓").on_hover_text("Next match (Enter, F3)").clicked() {
            self.jump(ui.ctx(), id, buf, true);
        }
        self.close_ui(ui, id, &field, submitted);
    }

    /// `Go to line (1-120): [42] ✖`
    pub(crate) fn goto_ui(&mut self, ui: &mut egui::Ui, id: egui::Id, buf: Buffer<'_>) {
        let lines = buf.line_count();
        ui.label(format!("Go to line (1-{lines}):"));
        let field = ui.add(egui::TextEdit::singleline(&mut self.line).desired_width(60.0).id(id.with("goto_line")));
        self.take_focus(&field);

        let submitted = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if submitted {
            if let Ok(line) = self.line.trim().parse::<usize>() {
                let line = line.clamp(1, lines).saturating_sub(1);
                let index = buf.char_of(LinePos { line, column: 0 });
                crate::set_cursor(ui.ctx(), id, index); // also focuses the editor
            }
            self.open = None;
            return;
        }
        self.close_ui(ui, id, &field, submitted);
    }

    /// `✖` button and `Esc` in the field: close and give the keyboard back to the editor.
    pub(crate) fn close_ui(&mut self, ui: &mut egui::Ui, id: egui::Id, field: &egui::Response, submitted: bool) {
        let escape = field.lost_focus() && !submitted && ui.input(|i| i.key_pressed(Key::Escape));
        if ui.small_button("✖").on_hover_text("Close (Esc)").clicked() || escape {
            self.open = None;
            ui.memory_mut(|m| m.request_focus(id));
        }
    }

    pub(crate) fn take_focus(&mut self, field: &egui::Response) {
        if std::mem::take(&mut self.focus_field) {
            field.request_focus();
        }
    }
}
