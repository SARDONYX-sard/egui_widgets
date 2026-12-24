//! Step 1 of a frame: what the keys ask for, before the text area sees them.

use super::{
    EditorFrame,
    cursor::{Selection, set_selection},
    state::CodeEditorState,
};
use crate::{
    EditorAction, EditorLabels, Keymap, QuickFix,
    document::Editing,
    keymap::KeymapOutput,
    popups::{
        palette,
        palette::{PaletteContext, ui::PaletteInput},
    },
};

/// What the keys of this frame asked for. See [`read_input`].
pub(crate) struct FrameInput<'a> {
    pub(crate) picked: Option<palette::Picked<'a>>,
    pub(crate) triggers: palette::Triggers,
    /// `Enter` / `Tab` in the quick fix menu.
    pub(crate) fix: Option<QuickFix>,
    /// `Enter` / `Tab` in the completion popup.
    pub(crate) accept_key: bool,
    pub(crate) keys: KeymapOutput,
}

/// Step 1: the keys owned by the popups and the keymap. Must run before the text area.
pub(crate) fn read_input<'a>(
    frame: EditorFrame<'a>,
    ui: &egui::Ui,
    state: &mut CodeEditorState,
    editing: &mut Editing<'_>,
    labels: &EditorLabels<'a>,
    actions: &'a [EditorAction<'a>],
) -> FrameInput<'a> {
    let EditorFrame { id, language, features, keymap, requests, request_keys, .. } = frame;
    let has_focus = current_focus(ui, id, keymap, state.had_focus);

    state.hover.handle_input(ui, id); // before the keymap swallows the key events
    let context = PaletteContext { keymap, features, inserting: state.keymap.is_inserting(keymap) };
    let palette_input =
        PaletteInput { id, has_focus, context, labels, actions, requests, request_keys, buf: editing.buf() };
    let picked = palette::ui::show(&mut state.palette, ui, palette_input);
    let triggers = palette::ui::read_triggers(ui, has_focus, requests).with_picked(picked);
    state.open_requested_menus(ui.ctx(), id, editing.buf(), language, triggers);
    // While the quick fix menu is open it owns the arrow keys.
    let fix = state.quick_fix.handle_keys(ui);
    state.find.handle_keys(keymap, ui, id, editing.buf(), (has_focus, requests));
    let accept_key = state.completion.handle_keys(ui);
    take_requested_paste(ui, id, state, editing);
    let keys = if has_focus && !state.quick_fix.is_open() {
        state.keymap.handle(keymap, ui, id, editing, (state.view, requests))
    } else {
        KeymapOutput::default()
    };
    FrameInput { picked, triggers, fix, accept_key, keys }
}

/// `Shift+Alt+F`: one undo step.
pub(crate) fn apply_format(frame: EditorFrame<'_>, ui: &egui::Ui, editing: &mut Editing<'_>) {
    if !frame.features.format || editing.is_read_only() {
        return;
    }
    let Some(formatted) = frame.language.format(editing.buf().text) else { return };
    let head = Selection::load(ui.ctx(), frame.id).map(|selection| selection.head);
    let pos = head.map(|head| editing.buf().pos(head));
    editing.set_text(&formatted, head.unwrap_or(0));
    // The cursor stays on its line. The char index would be on another one by then: every line before it
    // may have changed its indentation.
    if let Some(pos) = pos {
        Selection::one(editing.buf().char_of(pos)).store(ui.ctx(), frame.id);
    }
}

/// Whether the editor has the keyboard.
///
/// egui drops a widget's focus on `Esc` before we run, but Vim needs that key (e.g., to leave
/// Visual mode): the focus is taken back then.
pub(crate) fn current_focus(ui: &egui::Ui, id: egui::Id, keymap: Keymap, had_focus: bool) -> bool {
    let has_focus = ui.memory(|m| m.has_focus(id));
    if !has_focus && had_focus && keymap == Keymap::Vim && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui.memory_mut(|m| m.request_focus(id));
        return true;
    }
    has_focus
}

/// The clipboard text the menu's Paste asked for, put in at the selection.
///
/// It is taken before the keymap: Vim's Normal mode reads a paste event as `Ctrl+V`.
pub(crate) fn take_requested_paste(
    ui: &egui::Ui,
    id: egui::Id,
    state: &mut CodeEditorState,
    editing: &mut Editing<'_>,
) {
    /// Seconds until the request is forgotten, so that a later `Ctrl+V` means what it should.
    const WAIT: f64 = 0.5;
    let Some(asked_at) = state.pending_paste else { return };
    let pasted = ui.input_mut(|i| {
        let at = i.events.iter().position(|event| matches!(event, egui::Event::Paste(_)))?;
        match i.events.remove(at) {
            egui::Event::Paste(pasted) => Some(pasted),
            _ => None,
        }
    });
    let Some(pasted) = pasted else {
        if ui.input(|i| i.time) - asked_at > WAIT {
            state.pending_paste = None;
        } else {
            ui.ctx().request_repaint();
        }
        return;
    };
    state.pending_paste = None;
    let selection = Selection::load(ui.ctx(), id).unwrap_or_default();
    editing.begin_step(selection.head);
    let at = editing.replace(selection.range(), &pasted);
    set_selection(ui.ctx(), id, at..at);
}
