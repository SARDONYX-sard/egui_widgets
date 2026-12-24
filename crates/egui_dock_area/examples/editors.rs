//! Code editors in groups, as VS Code's: run it to see what a host writes for them.
//!
//! ```text
//! cargo run -p egui_dock_area --example editors
//! ```
//! Drag a tab onto an edge of an editor to split it, onto another group's tabs to move it, or out of
//! the window; `✖` closes it. `Ctrl+F` finds in the active editor.
//!
//! The host keeps its tabs, each with the number of its group; [`TabGroups`] keeps where the groups
//! are and which one is active.

use egui_code_editor::{CodeEditor, CodeEditorState};
use egui_dock_area::{GroupId, TabDrags, TabGroups, TabGroupsHost, TabGroupsOutput};
use egui_widgets::EditorTab;

/// A file open in a tab of `group`.
struct Doc {
    name: &'static str,
    text: String,
    state: CodeEditorState,
    group: GroupId,
    /// The tab its group shows.
    shown: bool,
}

struct App {
    /// What is dragged: a file, by its name.
    groups: TabGroups<&'static str>,
    docs: Vec<Doc>,
}

impl TabGroupsHost for App {
    type Item = &'static str;

    fn tab_groups(&mut self) -> &mut TabGroups<&'static str> {
        &mut self.groups
    }

    fn group_ui(&mut self, ui: &mut egui::Ui, group: GroupId, tabs: &mut TabDrags<'_, &'static str>) {
        self.tab_bar(ui, group, tabs);
        if let Some(doc) = self.docs.iter_mut().find(|doc| doc.group == group && doc.shown) {
            CodeEditor::new(doc.name, &mut doc.text).show(ui, &mut doc.state);
        }
    }

    fn group_title(&mut self, group: GroupId) -> String {
        self.docs.iter().find(|doc| doc.group == group && doc.shown).map_or("", |doc| doc.name).to_owned()
    }
}

impl App {
    fn tab_bar(&mut self, ui: &mut egui::Ui, group: GroupId, tabs: &mut TabDrags<'_, &'static str>) {
        let (mut show, mut close) = (None, None);
        let bar = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for doc in self.docs.iter().filter(|doc| doc.group == group) {
                let tab = EditorTab::new(doc.name, doc.shown).show(ui);
                tabs.tab(&tab.response, doc.name, true, || doc.name);
                if tab.close {
                    close = Some(doc.name);
                } else if tab.response.clicked() {
                    show = Some(doc.name);
                }
            }
            ui.allocate_space(egui::vec2(ui.available_width(), 0.0)); // a tab is dropped right of them too
        });
        tabs.bar(bar.response.rect);

        if let Some(name) = show {
            self.show_in(name, group);
        }
        if let Some(name) = close {
            self.docs.retain(|doc| doc.name != name);
        }
    }

    /// The tab of `name` goes to `group`, shown there.
    fn show_in(&mut self, name: &str, group: GroupId) {
        for doc in &mut self.docs {
            if doc.name == name {
                (doc.group, doc.shown) = (group, true);
            } else if doc.group == group {
                doc.shown = false;
            }
        }
    }

    /// Does what the groups leave to their host: moves tabs, then lets the emptied groups go.
    fn follow(&mut self, output: TabGroupsOutput<&'static str>) {
        let active = self.groups.active();
        for doc in self.docs.iter_mut().filter(|doc| output.closed.contains(&doc.group)) {
            (doc.group, doc.shown) = (active, false);
        }
        if let Some(moved) = output.moved {
            self.show_in(moved.item, moved.to);
        }

        let Self { groups, docs } = self;
        groups.retain(|group| docs.iter().any(|doc| doc.group == group));
        for group in groups.ids() {
            if !docs.iter().any(|doc| doc.group == group && doc.shown)
                && let Some(first) = docs.iter_mut().find(|doc| doc.group == group)
            {
                first.shown = true;
            }
        }
    }
}

fn main() -> eframe::Result {
    let doc = |name, text: &str| Doc {
        name,
        text: text.to_owned(),
        state: CodeEditorState::default(),
        group: 0,
        shown: name == "main.rs",
    };
    let docs = vec![
        doc("main.rs", "fn main() {\n    println!(\"hello\");\n}\n"),
        doc("lib.rs", "pub mod dock;\npub mod node;\n"),
        doc("notes.txt", "Drag a tab onto an edge of this editor.\n"),
    ];
    let mut app = App { groups: TabGroups::default(), docs };

    eframe::run_ui_native("editors", eframe::NativeOptions::default(), move |ui, _| {
        let output = TabGroups::show(ui, "editors", &mut app);
        app.follow(output);
    })
}
