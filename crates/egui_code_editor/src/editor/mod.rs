//! The widget: a frame of it goes through the steps in the modules here. See the crate docs.

pub(crate) mod area;
pub(crate) mod comment;
pub(crate) mod cursor;
mod decorations;
mod gutter;
pub(crate) mod hole;
mod input;
pub(crate) mod layout;
mod menu;
mod minimap;
pub(crate) mod overlays;
pub(crate) mod placed;
mod popups;
pub(crate) mod state;

use self::{
    area::{AreaOutput, Look, Typing},
    cursor::{Selection, editor_id},
    decorations::{beside_numbers, draw_text_decorations, scroll_to_cursor},
    gutter::{Gutter, clipped},
    input::{apply_format, read_input},
    layout::{LineSource, Lines},
    menu::{context_menu, resolve_navigation, run_menu_action},
    placed::Placed,
    popups::{accept_completion, run_quick_fix, show_hover, show_signature, show_which_key, update_completion_popup},
    state::CodeEditorState,
};
use crate::{
    Diagnostic, DocumentEdit, EditorAction, EditorLabels, EditorRequest, InlineDiff, Keymap, Language, Location,
    PeekAsk, PeekInput, ReferenceList, References, Severity,
    command::{EditorCommand, EditorFeatures},
    document::{Editing, Seen},
    popups::{context_menu::MenuAction, palette},
    text_pos::LinePos,
    views::status::StatusCursor,
};

/// A resolved `F12` / `Shift+F12` / Vim `gd` / `gD` / `Ctrl+click` / right-click request:
/// the host opens the place, or lists the references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Navigation<'a> {
    Definition(Location<'a>),
    References(References<'a>),
}

/// What happened this frame.
///
/// `'a`: [`Self::navigation`] borrows from the language given to [`CodeEditor::language`].
#[derive(Debug)]
pub struct CodeEditorOutput<'a> {
    /// The text was edited (typing, completion, formatting, keymap commands).
    pub changed: bool,
    /// Cursor position, if the editor has one.
    pub cursor: Option<LinePos>,
    /// Request for the host, e.g., Vim `:w`.
    pub command: Option<EditorCommand>,
    /// The text area's response (e.g., to add a right-click menu).
    pub response: egui::Response,
    /// The char under the mouse pointer (a right click does not move the cursor there).
    pub pointer: Option<LinePos>,
    /// A go-to-definition / find-references result for the host to show.
    pub navigation: Option<Navigation<'a>>,
    /// The id of the [`EditorAction`] run from the command palette.
    pub action: Option<&'a str>,
    /// The id of the [`EditorAction`] whose `⚙` was clicked in the palette: the host lets its keys
    /// be changed, as VS Code's palette does.
    pub configure: Option<&'a str>,
    /// The editor's own command whose `⚙` was clicked: see [`CodeEditor::request_keys`].
    pub configure_request: Option<EditorRequest>,
    /// The `↶` of this [`InlineDiff::hunks`] entry was clicked: the host puts it back.
    pub inline_revert: Option<usize>,
    /// What the references' peek asked: see [`CodeEditor::references`].
    pub peek: Option<PeekAsk>,
    /// `F2` renamed a symbol: the edits of every document, the open one too, for the host to apply
    /// (see [`DocumentEdit::apply`]).
    pub rename: Option<Vec<DocumentEdit<'a>>>,
}

/// Language used when none is given: no colors, no completion, ...
struct PlainText;

impl Language for PlainText {}

/// The editor widget. See the crate docs.
#[must_use = "You should call .show()"]
pub struct CodeEditor<'a> {
    id: egui::Id,
    text: &'a mut String,
    text_version: Option<u64>,
    language: &'a dyn Language,
    diagnostics: &'a [Diagnostic],
    features: EditorFeatures,
    keymap: Keymap,
    desired_rows: usize,
    line_numbers: bool,
    whitespace: bool,
    labels: EditorLabels<'a>,
    actions: &'a [EditorAction<'a>],
    inline_diff: Option<&'a InlineDiff>,
    read_only: bool,
    host_commands: &'a [EditorCommand],
    requests: Option<&'a [EditorRequest]>,
    request_keys: Option<&'a [(EditorRequest, String)]>,
    annotations: &'a [String],
    /// The width of the minimap; none: not shown. See [`Self::minimap`].
    minimap: Option<f32>,
    background: egui::Color32,
    references: Option<(&'a mut Option<ReferenceList>, &'a PeekInput<'a>)>,
}

impl std::fmt::Debug for CodeEditor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeEditor").field("id", &self.id).field("keymap", &self.keymap).finish_non_exhaustive()
    }
}

impl<'a> CodeEditor<'a> {
    /// Default of [`Self::minimap_width`].
    pub const MINIMAP_WIDTH: f32 = 90.0;

    /// `id_salt` must be stable per document (cursor and undo history are stored under it).
    pub fn new(id_salt: impl egui::AsIdSalt, text: &'a mut String) -> Self {
        Self {
            id: editor_id(id_salt),
            text,
            text_version: None,
            language: &PlainText,
            diagnostics: &[],
            features: EditorFeatures::default(),
            keymap: Keymap::Normal,
            desired_rows: 30,
            line_numbers: true,
            whitespace: true,
            labels: EditorLabels::default(),
            actions: &[],
            inline_diff: None,
            read_only: false,
            host_commands: &[],
            requests: None,
            request_keys: None,
            annotations: &[],
            minimap: None,
            background: egui::Color32::TRANSPARENT,
            references: None,
        }
    }

    /// The references found, as VS Code's peek: inside the editor, under the line they were asked
    /// from, pushing the lines below it down. `list` is `None` once it has closed; what it asked is
    /// [`CodeEditorOutput::peek`]. See [`ReferenceList`].
    #[inline]
    pub const fn references(mut self, list: &'a mut Option<ReferenceList>, input: &'a PeekInput<'a>) -> Self {
        self.references = Some((list, input));
        self
    }

    /// The minimap at the right of the view, as VS Code's (default: not shown): the whole text
    /// shrunk, the part in view under a slider; a click or a drag on it scrolls there.
    #[inline]
    pub const fn minimap(mut self, show: bool) -> Self {
        self.minimap = if show { Some(Self::MINIMAP_WIDTH) } else { None };
        self
    }

    /// The minimap's width, if shown (default [`Self::MINIMAP_WIDTH`]).
    #[inline]
    pub const fn minimap_width(mut self, width: f32) -> Self {
        if self.minimap.is_some() {
            self.minimap = Some(width);
        }
        self
    }

    /// The color behind the text. Default: none, so the page's own shows, as VS Code's editor is on
    /// its window's: e.g., in a window with a see-through color, a color of its own would be a second
    /// layer over it. e.g., `ui.visuals().text_edit_bg_color()` looks as egui's text fields.
    #[inline]
    pub const fn background(mut self, color: egui::Color32) -> Self {
        self.background = color;
        self
    }

    /// A note per line in a column left of the line numbers, as GitLens' blame: e.g.
    /// `#2 fix the speed`. A run of lines with the same note shows it once, on its first line, with
    /// a line above the run. Missing ones are none.
    #[inline]
    pub const fn line_annotations(mut self, annotations: &'a [String]) -> Self {
        self.annotations = annotations;
        self
    }

    /// The host's keys of the editor's commands, as its palette shows them (e.g.
    /// `(Format, "shift+alt+f")`; `""`: none), each with a `⚙` that asks the host to change them
    /// ([`CodeEditorOutput::configure_request`]). For a host that gives its [`Self::requests`].
    #[inline]
    pub const fn request_keys(mut self, keys: &'a [(EditorRequest, String)]) -> Self {
        self.request_keys = Some(keys);
        self
    }

    /// The editor's commands the host's keys asked for this frame (see [`EditorRequest`]): the
    /// editor then reads none of its own keys for them, so that the host's key bindings decide.
    #[inline]
    pub const fn requests(mut self, requests: &'a [EditorRequest]) -> Self {
        self.requests = Some(requests);
        self
    }

    /// What the host acts on, so Vim's list of keys offers them. e.g., a host without a tree has no
    /// [`EditorCommand::ToggleExplorer`].
    #[inline]
    pub const fn host_commands(mut self, host_commands: &'a [EditorCommand]) -> Self {
        self.host_commands = host_commands;
        self
    }

    /// Everything but changing the text: the cursor, selecting, copying, hover, go to definition.
    /// `changed` stays `false`.
    #[inline]
    pub const fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// For a long text the host only adds to at its end, as a log: as long as `version` is the same, the
    /// text of the last frame is the start of this one's, so only what was added is read. Another
    /// version: any text. Default: none, so each frame compares the text to a copy of the last one,
    /// which finds any edit of the host's.
    ///
    /// The undo history needs that copy: with a version, what the *host* changes can't be undone.
    #[inline]
    pub const fn text_version(mut self, version: u64) -> Self {
        self.text_version = Some(version);
        self
    }

    #[inline]
    pub const fn language(mut self, language: &'a dyn Language) -> Self {
        self.language = language;
        self
    }

    /// Problems to underline (and show on hover).
    #[inline]
    pub const fn diagnostics(mut self, diagnostics: &'a [Diagnostic]) -> Self {
        self.diagnostics = diagnostics;
        self
    }

    #[inline]
    pub const fn features(mut self, features: EditorFeatures) -> Self {
        self.features = features;
        self
    }

    /// Key binding style. Default: [`Keymap::Normal`].
    #[inline]
    pub const fn keymap(mut self, keymap: Keymap) -> Self {
        self.keymap = keymap;
        self
    }

    /// Shows the changes inside the text, like Monaco's inline diff. See [`InlineDiff`].
    #[inline]
    pub const fn inline_diff(mut self, diff: Option<&'a InlineDiff>) -> Self {
        self.inline_diff = diff;
        self
    }

    /// Translated texts of the right-click menu and the command palette.
    #[inline]
    pub const fn labels(mut self, labels: EditorLabels<'a>) -> Self {
        self.labels = labels;
        self
    }

    /// The host's commands in the palette (`Ctrl+Shift+P`). See [`CodeEditorOutput::action`].
    #[inline]
    pub const fn actions(mut self, actions: &'a [EditorAction<'a>]) -> Self {
        self.actions = actions;
        self
    }

    /// Show `·` / `→` for spaces / tabs and tint the indent levels (default `true`).
    #[inline]
    pub const fn whitespace(mut self, show: bool) -> Self {
        self.whitespace = show;
        self
    }

    /// Show the line number gutter (default `true`). It stays in view when the text is scrolled right.
    #[inline]
    pub const fn line_numbers(mut self, show: bool) -> Self {
        self.line_numbers = show;
        self
    }

    /// Minimum height in text rows (default 30).
    #[inline]
    pub const fn desired_rows(mut self, rows: usize) -> Self {
        self.desired_rows = rows;
        self
    }

    /// One frame; see the crate docs for the order of the steps and why.
    pub fn show(self, ui: &mut egui::Ui, state: &mut CodeEditorState) -> CodeEditorOutput<'a> {
        let Self {
            id,
            text,
            text_version,
            language,
            diagnostics,
            features,
            keymap,
            desired_rows,
            line_numbers,
            whitespace,
            labels,
            actions,
            inline_diff,
            read_only,
            host_commands,
            requests,
            request_keys,
            annotations,
            minimap,
            background,
            mut references,
        } = self;
        let frame = EditorFrame {
            id,
            language,
            underlines: if features.diagnostics { diagnostics } else { &[] },
            features,
            keymap,
            requests,
            request_keys,
        };
        state.indent = language.indent();
        state.keymap.vim_options_mut().indent = state.indent;
        state.keymap.set_comment(language.comment());

        // Beside the state, which the steps change while the text is edited with it.
        let mut document = std::mem::take(&mut state.document);
        document.sync(
            text,
            Seen {
                version: text_version,
                cursor: Selection::load(ui.ctx(), id).unwrap_or_default().head,
                joins: joins_last_step(state, keymap),
            },
        );
        let editing = &mut Editing::new(text, &mut document, read_only);

        // The references' peek floats under the cursor's line, over the lines below it.
        let peek_line = references
            .as_mut()
            .and_then(|(list, _)| list.as_mut())
            .map(|list| list.anchor(|| editing.buf().line_of(Selection::load(ui.ctx(), id).unwrap_or_default().head)));

        // Step 1: the keys of the keymap and the popups.
        let input = read_input(frame, ui, state, editing, &labels, actions);
        // A line found in the palette, or `:42`: the cursor goes there.
        if let Some(palette::Picked::Jump { line, column }) = input.picked {
            cursor::set_cursor(ui.ctx(), id, editing.buf().char_of(LinePos { line, column }));
        }
        if !read_only && rename_asked(ui, id, requests) {
            let buf = editing.buf();
            let at = Selection::load(ui.ctx(), id).unwrap_or_default().head;
            state.rename.open(language, buf, buf.pos(at));
        }
        if input.triggers.format || input.keys.format {
            apply_format(frame, ui, editing);
        }
        let navigate_keys = match input.keys.command {
            Some(EditorCommand::GoToDefinition) => Some(false),
            Some(EditorCommand::FindReferences) => Some(true),
            _ => input.triggers.navigate, // (Vim's `gd` / `gD` arrive as commands, the rest as keys.)
        };
        let inserting = state.keymap.is_inserting(keymap);
        let joins = joins_last_step(state, keymap);

        // Step 2: the text, with a gutter on its left (drawn below, once the lines have their places):
        // the notes first, then the line numbers.
        let gutter = Gutter {
            notes: overlays::annotations_width(ui, annotations),
            numbers: if line_numbers { overlays::gutter_width(ui, editing.buf().line_count()) } else { 0.0 },
        };
        // What the editor draws from here on: the references' peek punches a hole in it.
        let first_shape = ui.ctx().graphics_mut(|graphics| graphics.entry(ui.layer_id()).next_idx().0);
        let search = state.search_highlight(keymap);
        let AreaOutput { response, placed, gutter: gutter_place, selection, typed } = {
            let look = Look {
                language,
                diagnostics: frame.underlines,
                search: search.as_ref(),
                inline_diff,
                desired_rows,
                dim_selection: keymap == Keymap::Vim,
                // e.g., Vim Normal mode draws a block cursor: no blinking I-beam then.
                hide_text_cursor: state.keymap.hides_text_cursor(keymap),
                gutter,
                background,
            };
            let typing = Typing { indent: state.indent, joins };
            area::show(ui, id, editing, (&mut state.area, &mut state.lines), (look, typing))
        };
        let visible = response.rect.intersect(gutter_place.text_clip);

        // The area reports the cursor only while it has the keyboard; a jump from outside (e.g., a
        // problems list, `set_cursor`) arrives one frame before that does, so read the state.
        let mut selection = selection.or_else(|| Selection::load(ui.ctx(), id));
        let anchor = selection.map(|selection| placed.char_rect(editing.buf(), selection.head));

        // Step 3: what opens over the text, and may edit it.
        let cursor = selection.map(|selection| editing.buf().pos(selection.head));
        let request = (input.triggers.completion, typed);
        update_completion_popup(frame, ui, state, editing.buf(), cursor, inserting, request);
        if let Some(accepted) = accept_completion(ui, id, state, (editing, joins), (anchor, input.accept_key)) {
            selection = Some(accepted);
            response.request_focus();
        }
        let cursor = selection.map(|selection| editing.buf().pos(selection.head));
        let cursor_line = cursor.map(|cursor| cursor.line);
        run_quick_fix(ui.ctx(), id, state, editing, anchor, input.fix);

        // Step 4: the overlays.
        let text_clip = gutter_place.text_clip;
        let inline_revert = inline_diff.and_then(|diff| {
            overlays::inline_diff(ui, (editing.buf(), &placed), diff, (id, labels.revert_change), text_clip)
        });
        if let Some(line) = cursor_line {
            overlays::current_line(ui, &placed, line);
        }
        clipped(ui, text_clip, |ui| {
            draw_text_decorations(ui, (state, keymap), (editing.buf(), &placed), whitespace);
        });
        if line_numbers {
            overlays::line_numbers(ui, &placed, gutter_place.numbers, cursor_line);
        }
        overlays::annotations(ui, &placed, gutter_place.notes, annotations);
        if let Some(width) = minimap {
            let source =
                LineSource { buf: editing.buf(), language, diagnostics: frame.underlines, search: search.as_ref() };
            let mut lines = Lines::new(ui, &placed.stack.font, source, &mut state.lines);
            minimap::show(ui, id, (&placed, &mut lines), (visible, width));
        }
        if let Some(cursor) = anchor {
            scroll_to_cursor(ui, id, beside_numbers(cursor, gutter), placed.row_height(), input.keys.scroll);
        }
        state.find.ui(ui, id, visible, (editing, &placed));
        let rename = state.rename.ui(ui, id, language, (editing.buf(), &placed));
        show_which_key(ui, id, state, keymap, visible, host_commands);
        state.view = placed.view(ui.clip_rect().y_range());
        state.had_focus = response.has_focus();
        let head = selection.map(|selection| selection.head);
        if let Some(index) = state.keymap.block_cursor(keymap, head, editing.buf()) {
            clipped(ui, text_clip, |ui| overlays::block_cursor(ui, (editing.buf(), &placed), index));
        }
        if features.inlay_hints {
            clipped(ui, text_clip, |ui| overlays::inlay_hints(ui, (editing.buf(), &placed), language));
        }
        // The references' peek last, as VS Code's: over all the editor draws (the minimap, the hints,
        // the cursor); its popups are above it, in layers of their own.
        let peek = references.and_then(|(list, input)| {
            let top = placed.line_rect(peek_line?).bottom();
            // Left of the minimap, which stays in view beside it.
            let right = ui.clip_rect().right() - minimap.unwrap_or(0.0);
            ReferenceList::show_inline(ui, list, input, (top, right, first_shape))
        });
        let open_hover = head.filter(|_| input.keys.show_hover || input.triggers.hover); // e.g., Vim `K`
        show_hover(frame, ui, state, (editing.buf(), &placed), &response, open_hover);
        if inserting && !state.completion.is_open() && response.has_focus() {
            show_signature(frame, ui, editing.buf(), cursor, anchor);
        }

        // Step 5: the menu, and what the host is told.
        let pointer = pointed_at(&response, editing, &placed);
        state.status_cursor = selection.map(|selection| StatusCursor::of(editing.buf(), selection));
        let errors = frame.underlines.iter().filter(|problem| problem.severity == Severity::Error).count();
        state.status_problems = (errors, frame.underlines.len().saturating_sub(errors));

        let menu_action = {
            let menu_state = (&mut state.menu_target, &mut state.menu_selection);
            let selected = selection.map(Selection::range).unwrap_or_default();
            context_menu(&response, language, editing.buf().text, pointer, menu_state, &labels, &selected)
        };
        let menu_selection = state.menu_selection.clone();
        run_menu_action(menu_action, ui, id, state, editing, &menu_selection, &response);
        let navigation = {
            let keyboard = navigate_keys.and_then(|references| Some((cursor?, references)));
            let from_menu = match menu_action {
                Some(MenuAction::Navigate { pos, references }) => Some((pos, references)),
                _ => None,
            };
            resolve_navigation(&response, language, editing.buf().text, pointer, keyboard.or(from_menu))
        };

        let changed = editing.is_changed();
        state.document = document;
        let action = input.picked.and_then(palette::Picked::host_action);
        CodeEditorOutput {
            changed,
            cursor,
            // A command of the palette asks for the same as its key.
            command: input.keys.command.or_else(|| action.and_then(EditorCommand::from_action_id)),
            response,
            pointer,
            navigation,
            action,
            configure: input.picked.and_then(palette::Picked::configure),
            configure_request: input.picked.and_then(palette::Picked::configure_request),
            inline_revert,
            peek,
            rename,
        }
    }
}

/// Is what is typed now a part of the last undo step? One Insert session of Vim's is one step.
fn joins_last_step(state: &CodeEditorState, keymap: Keymap) -> bool {
    keymap.is_vim() && cfg!(feature = "vim") && state.keymap.is_inserting(keymap)
}

/// The char under the mouse pointer.
fn pointed_at(response: &egui::Response, editing: &Editing<'_>, placed: &Placed) -> Option<LinePos> {
    let buf = editing.buf();
    response.hover_pos().map(|pos| buf.pos(placed.char_at(buf, pos)))
}

/// What every step of a frame needs. Does not change during the frame.
#[derive(Clone, Copy)]
struct EditorFrame<'a> {
    id: egui::Id,
    language: &'a dyn Language,
    /// The problems to underline (none with [`EditorFeatures::diagnostics`] off).
    underlines: &'a [Diagnostic],
    features: EditorFeatures,
    keymap: Keymap,
    /// See [`CodeEditor::requests`].
    requests: Option<&'a [EditorRequest]>,
    /// See [`CodeEditor::request_keys`].
    request_keys: Option<&'a [(EditorRequest, String)]>,
}

/// `F2` (or the host's request) while the editor has the keyboard.
fn rename_asked(ui: &egui::Ui, id: egui::Id, requests: Option<&[EditorRequest]>) -> bool {
    if requests.is_some() {
        return crate::request::asked(requests, EditorRequest::Rename);
    }
    ui.memory(|memory| memory.has_focus(id))
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F2))
}

#[cfg(test)]
mod tests;
