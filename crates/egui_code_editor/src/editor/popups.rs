//! Step 3 of a frame: what opens over the text.

use super::{
    EditorFrame,
    cursor::{Selection, set_cursor, set_selection},
    overlays,
    placed::Placed,
    state::CodeEditorState,
};
use crate::{
    Keymap, Language, QuickFix,
    command::EditorCommand,
    document::{Buffer, Editing},
    popups::{completion::CompletionPopup, hover::HoverCtx, which_key},
    text_pos::LinePos,
};

/// The list of what can follow a Vim key that waits for another, once it has waited for a moment.
pub(crate) fn show_which_key(
    ui: &egui::Ui,
    id: egui::Id,
    state: &mut CodeEditorState,
    keymap: Keymap,
    visible: egui::Rect,
    host_commands: &[EditorCommand],
) {
    let Some(prefix) = state.keymap.which_key_prefix(keymap) else {
        state.which_key_waiting = None;
        return;
    };
    let now = ui.input(|input| input.time);
    match which_key::wait(&mut state.which_key_waiting, prefix, now) {
        Some(left) => ui.ctx().request_repaint_after_secs(left as f32),
        None => which_key::show(ui.ctx(), id, visible, prefix, host_commands),
    }
}

/// Step 3: opens, updates or closes the completion list.
///
/// `(requested, typed)`: `Ctrl+Space` was pressed, the text changed.
pub(crate) fn update_completion_popup(
    frame: EditorFrame<'_>,
    ui: &egui::Ui,
    state: &mut CodeEditorState,
    buf: Buffer<'_>,
    cursor: Option<LinePos>,
    inserting: bool,
    request: (bool, bool),
) {
    if frame.features.completion && inserting {
        update_completion(&mut state.completion, ui, frame.language, buf, cursor, request);
    } else {
        state.completion.close();
    }
}

/// Draws the popup and puts in the item picked by a click or `accept_key`. `joins`: as a part of the last
/// undo step (see [`super::area::Typing::joins`]). Returns the selection then.
pub(crate) fn accept_completion(
    ui: &egui::Ui,
    id: egui::Id,
    state: &mut CodeEditorState,
    (editing, joins): (&mut Editing<'_>, bool),
    (anchor, accept_key): (Option<egui::Rect>, bool),
) -> Option<Selection> {
    let clicked = anchor.is_some_and(|anchor| state.completion.ui(ui.ctx(), id, anchor));
    if !(clicked || accept_key) {
        return None;
    }
    let accepted = state.completion.accept(editing.buf())?;
    if !joins {
        editing.begin_step(accepted.replace.end);
    }
    editing.replace(accepted.replace, &accepted.insert);
    set_selection(ui.ctx(), id, accepted.select.clone());
    Some(accepted.select.into())
}

/// Draws the quick fix menu and applies the fix picked by a click or `key_fix`.
pub(crate) fn run_quick_fix(
    ctx: &egui::Context,
    id: egui::Id,
    state: &mut CodeEditorState,
    editing: &mut Editing<'_>,
    anchor: Option<egui::Rect>,
    key_fix: Option<QuickFix>,
) {
    let clicked = anchor.and_then(|anchor| state.quick_fix.ui(ctx, id, anchor));
    if let Some(fix) = clicked.or(key_fix) {
        set_cursor(ctx, id, apply_quick_fix(editing, &fix));
    }
}

/// The hover popup (diagnostics and docs). `open_at`: opens it there, not at the pointer.
pub(crate) fn show_hover(
    frame: EditorFrame<'_>,
    ui: &egui::Ui,
    state: &mut CodeEditorState,
    (buf, placed): (Buffer<'_>, &Placed),
    response: &egui::Response,
    open_at: Option<usize>,
) {
    if !(frame.features.hover || frame.features.diagnostics) {
        return;
    }
    let hover = HoverCtx {
        id: frame.id,
        response,
        buf,
        placed,
        language: frame.language,
        diagnostics: frame.underlines,
        with_docs: frame.features.hover,
    };
    state.hover.show(ui, &hover, open_at);
}

/// The signature help above the cursor.
pub(crate) fn show_signature(
    frame: EditorFrame<'_>,
    ui: &egui::Ui,
    buf: Buffer<'_>,
    cursor: Option<LinePos>,
    anchor: Option<egui::Rect>,
) {
    if frame.features.signature_help
        && let (Some(cursor), Some(anchor)) = (cursor, anchor)
    {
        overlays::signature_box(ui.ctx(), frame.id, anchor, frame.language, buf, cursor);
    }
}

/// Refreshes the completion list. `(requested, typed)`: `Ctrl+Space` was pressed, the text changed.
pub(crate) fn update_completion(
    completion: &mut CompletionPopup,
    ui: &egui::Ui,
    language: &dyn Language,
    buf: Buffer<'_>,
    cursor: Option<LinePos>,
    (requested, typed): (bool, bool),
) {
    if let Some(cursor) = cursor {
        if requested {
            completion.refresh(language, buf, cursor);
        } else if typed {
            completion.on_text_changed(ui, language, buf, cursor);
        }
    }
    completion.follow_cursor(cursor);
}

/// Applies `fix`, as an undo step. Returns the char index where it starts, for the cursor.
pub(crate) fn apply_quick_fix(editing: &mut Editing<'_>, fix: &QuickFix) -> usize {
    let char_of = |column| editing.buf().char_of(LinePos { line: fix.line, column });
    let chars = char_of(fix.columns.start)..char_of(fix.columns.end);
    let start = chars.start;
    editing.begin_step(start);
    editing.replace(chars, &fix.new_text);
    start
}
