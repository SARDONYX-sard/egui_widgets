//! The right-click menu, and what it and `Ctrl+click` navigate to.

use super::{Navigation, cursor::set_selection, state::CodeEditorState};
use crate::{
    EditorLabels, Language,
    document::Editing,
    popups::{
        context_menu,
        context_menu::{MenuAction, MenuContext},
        palette,
    },
    text_pos::LinePos,
};

/// Asks the language about what the keyboard, `Ctrl+click` or the right-click menu requested.
///
/// `requested`: `(position, references)` from `F12`, Vim `gd`, the menu and the like.
pub(crate) fn resolve_navigation<'a>(
    response: &egui::Response,
    language: &'a dyn Language,
    text: &str,
    pointer: Option<LinePos>,
    requested: Option<(LinePos, bool)>,
) -> Option<Navigation<'a>> {
    let ctrl_click = response.clicked() && response.ctx.input(|i| i.modifiers.command);
    let at_pointer = pointer.filter(|_| ctrl_click).map(|pos| (pos, false));
    let (pos, references) = requested.or(at_pointer)?;
    if references {
        language.references(text, pos.line, pos.column).map(Navigation::References)
    } else {
        language.definition(text, pos.line, pos.column).map(Navigation::Definition)
    }
}

/// The right-click menu. `menu_target` and `menu_selection` remember the symbol under the pointer
/// and the selection when it opened: Copy and Cut act on that one.
pub(crate) fn context_menu(
    response: &egui::Response,
    language: &dyn Language,
    text: &str,
    pointer: Option<LinePos>,
    (menu_target, menu_selection): (&mut Option<(LinePos, String)>, &mut std::ops::Range<usize>),
    labels: &EditorLabels<'_>,
    selection: &std::ops::Range<usize>,
) -> Option<MenuAction> {
    if response.secondary_clicked() {
        // Asked once: the language may read the whole document for it.
        *menu_target = pointer.and_then(|pos| {
            let definition = language.definition(text, pos.line, pos.column)?;
            Some((pos, definition.document.into_owned()))
        });
        menu_selection.clone_from(selection);
    }
    let selection = &*menu_selection;
    let mut action = None;
    response.context_menu(egui_widgets::glass::frost::menu_contents(|ui| {
        let symbol = menu_target.as_ref().map(|(pos, document)| (*pos, document.as_str()));
        let menu = MenuContext { symbol, has_selection: !selection.is_empty() };
        action = context_menu::contents(ui, labels, menu);
    }));
    action
}

/// Carries out the editing items of the menu.
pub(crate) fn run_menu_action(
    action: Option<MenuAction>,
    ui: &egui::Ui,
    id: egui::Id,
    state: &mut CodeEditorState,
    editing: &mut Editing<'_>,
    selection: &std::ops::Range<usize>,
    response: &egui::Response,
) {
    let Some(action) = action else { return };
    let ctx = ui.ctx();
    match action {
        MenuAction::Copy | MenuAction::Cut => {
            if !selection.is_empty() {
                ctx.copy_text(editing.buf().slice(selection.clone()).to_owned());
            }
            if action == MenuAction::Cut {
                editing.begin_step(selection.end);
                let at = editing.replace(selection.clone(), "");
                set_selection(ctx, id, at..at);
            }
        }
        MenuAction::Paste => {
            // Reading the clipboard is asynchronous: see `take_requested_paste`.
            state.pending_paste = Some(ui.input(|i| i.time));
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        MenuAction::SelectAll => set_selection(ctx, id, 0..editing.buf().len()),
        MenuAction::CommandPalette => {
            palette::ui::open(&mut state.palette, ui, id);
            return;
        }
        MenuAction::Navigate { .. } => return,
    }
    response.request_focus();
}
