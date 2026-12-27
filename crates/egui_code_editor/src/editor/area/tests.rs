use egui::{Event, ImeEvent, Key, Modifiers};

use crate::{
    CodeEditor, CodeEditorState,
    editor::cursor::{Selection, editor_id, selection, set_selection},
};

/// An editor with the keyboard in a view of 20 rows or so, one frame at a time.
struct Frames {
    ctx: egui::Context,
    text: String,
    state: CodeEditorState,
    time: f64,
    read_only: bool,
    version: Option<u64>,
    minimap: bool,
    output: egui::FullOutput,
}

impl Frames {
    fn new(text: &str) -> Self {
        let mut frames = Self {
            ctx: egui::Context::default(),
            text: text.to_owned(),
            state: CodeEditorState::default(),
            time: 0.0,
            read_only: false,
            version: None,
            minimap: false,
            output: egui::FullOutput::default(),
        };
        frames.run(vec![]);
        frames.select(0, 0);
        frames.run(vec![]);
        frames
    }

    fn id() -> egui::Id {
        editor_id("area")
    }

    /// A frame 0.1 seconds later.
    fn run(&mut self, events: Vec<Event>) -> bool {
        self.time += 0.1;
        let raw = egui::RawInput {
            events,
            time: Some(self.time),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0))),
            ..Default::default()
        };
        let mut changed = false;
        self.output = self.ctx.run_ui(raw, |ui| {
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                let mut editor =
                    CodeEditor::new("area", &mut self.text).read_only(self.read_only).minimap(self.minimap);
                if let Some(version) = self.version {
                    editor = editor.text_version(version);
                }
                changed = editor.show(ui, &mut self.state).changed;
            });
        });
        self.output.textures_delta.clear();
        changed
    }

    fn select(&self, anchor: usize, head: usize) {
        set_selection(&self.ctx, Self::id(), 0..0);
        Selection { anchor, head }.store(&self.ctx, Self::id());
    }

    fn selection(&self) -> std::ops::Range<usize> {
        selection(&self.ctx, Self::id()).unwrap()
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.run(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
    }

    fn keys(&mut self, keys: impl IntoIterator<Item = Key>) {
        for key in keys {
            self.key(key, Modifiers::NONE);
        }
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.run(vec![Event::Text(c.to_string())]);
        }
    }

    fn compose(&mut self, event: ImeEvent) {
        self.run(vec![Event::Ime(event)]);
    }

    fn preedit(&mut self, text: &str) {
        self.compose(ImeEvent::Preedit { text: text.to_owned(), active_range_chars: Some(0..1) });
    }

    /// The first line in view.
    const fn first_line(&self) -> usize {
        self.state.view.first_line
    }

    fn press(&mut self, pos: egui::Pos2, pressed: bool) {
        let button = egui::PointerButton::Primary;
        self.run(vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE },
        ]);
    }

    /// Where the char `column` of the row `row` in view is.
    fn pos(&self, row: u16, column: u16) -> egui::Pos2 {
        let font = egui::TextStyle::Monospace.resolve(&self.ctx.global_style());
        let (width, height) = self.ctx.fonts_mut(|fonts| (fonts.glyph_width(&font, '0'), fonts.row_height(&font)));
        let rect = self.ctx.read_response(Self::id()).unwrap().rect.min + egui::vec2(4.0, 1.0);
        rect + egui::vec2(f32::from(column) * width, (f32::from(row) + 0.5) * height)
    }
}

#[test]
fn the_cursor_goes_up_and_down_as_far_right_as_it_was() {
    let mut frames = Frames::new("abcdef\nx\nabcdef");
    frames.select(4, 4);
    frames.keys([Key::ArrowDown]);
    assert_eq!(frames.selection(), 8..8, "the end of the short line");
    frames.keys([Key::ArrowDown]);
    assert_eq!(frames.selection(), 13..13, "as far as at first");
    frames.keys([Key::ArrowDown]);
    assert_eq!(frames.selection(), 15..15, "below the last line: its end");
    frames.key(Key::Home, Modifiers::SHIFT);
    assert_eq!(frames.selection(), 9..15);
    frames.keys([Key::ArrowLeft]);
    assert_eq!(frames.selection(), 9..9, "to the start of what was selected");
}

#[test]
fn words_go_on_over_the_line_ends() {
    let mut frames = Frames::new("one two\nthree");
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let mut places = Vec::new();
    for _ in 0..3 {
        frames.key(Key::ArrowRight, ctrl);
        places.push(frames.selection().start);
    }
    assert_eq!(places, [3, 7, 13]);
    frames.key(Key::ArrowLeft, ctrl);
    frames.key(Key::ArrowLeft, ctrl);
    assert_eq!(frames.selection().start, 4);
    frames.key(Key::Delete, ctrl);
    assert_eq!(frames.text, "one \nthree");
}

#[test]
fn a_page_down_goes_as_far_as_the_view() {
    let mut frames = Frames::new(&"line\n".repeat(200_000));
    frames.keys([Key::PageDown, Key::PageDown]);
    let line = frames.selection().start / 5;
    frames.run(vec![]); // the scroll shows in the next frame
    assert!((20..80).contains(&line), "{line}");
    assert!(frames.first_line() > 0, "the view follows");

    frames.key(Key::End, Modifiers { ctrl: true, command: true, ..Modifiers::NONE });
    for _ in 0..3 {
        frames.run(vec![]);
    }
    assert_eq!(frames.selection().start, 1_000_000);
    assert!(frames.first_line() > 199_900, "{}", frames.first_line());
    frames.type_text("x");
    assert!(frames.text.ends_with("line\nx"));
}

/// Keys in every frame, the cursor far out of view: the view goes there, and stays.
#[test]
fn keys_at_once_scroll_once() {
    let mut frames = Frames::new(&"line\n".repeat(200_000));
    frames.select(500_000, 500_000);
    let firsts: Vec<_> = (0..12)
        .map(|_| {
            frames.keys([Key::ArrowDown]);
            frames.first_line()
        })
        .collect();
    assert!(firsts[4..].iter().all(|first| (99_900..100_020).contains(first)), "{firsts:?}");
}

/// What is typed in one go is one step; another place, or a paste, is another.
#[test]
fn typing_is_undone_as_it_was_typed() {
    let command = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let mut frames = Frames::new("ab");
    frames.type_text("xy");
    frames.keys([Key::End]);
    frames.type_text("z");
    frames.run(vec![Event::Paste("P\nQ".to_owned())]);
    assert_eq!(frames.text, "xyabzP\nQ");

    let mut undone = Vec::new();
    for _ in 0..4 {
        frames.key(Key::Z, command);
        undone.push((frames.text.clone(), frames.selection().start));
    }
    let undone: Vec<_> = undone.iter().map(|(text, at)| (text.as_str(), *at)).collect();
    assert_eq!(undone, [("xyabz", 5), ("xyab", 4), ("ab", 0), ("ab", 0)]);
    frames.key(Key::Y, command);
    assert_eq!((frames.text.as_str(), frames.selection().start), ("xyab", 2));
}

/// An input method: each step replaces the last, a commit too, and all of it is one undo step.
#[test]
fn what_is_composed_is_in_the_text() {
    let mut frames = Frames::new("ab");
    frames.select(1, 1);
    frames.run(vec![]);
    for step in ["ｋ", "か", "かｎ", "かんじ"] {
        frames.preedit(step);
        assert_eq!(frames.text, format!("a{step}b"));
    }
    assert_eq!(frames.selection(), 1..4, "it is selected: the next step replaces it");
    let ime = frames.output.platform_output.ime.expect("the window is told where the list opens");
    assert!(ime.cursor_rect.is_positive() && ime.rect.intersects(ime.cursor_rect));

    frames.compose(ImeEvent::Commit("漢字".to_owned()));
    assert_eq!((frames.text.as_str(), frames.selection()), ("a漢字b", 3..3));
    frames.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(frames.text, "ab");
}

#[test]
fn a_composition_replaces_the_selection_and_can_be_given_up() {
    let mut frames = Frames::new("abc");
    frames.select(0, 2);
    frames.preedit("");
    assert_eq!((frames.text.as_str(), frames.selection()), ("abc", 0..2), "nothing composed: nothing to clear");

    frames.preedit("か");
    assert_eq!(frames.text, "かc");
    frames.preedit("");
    assert_eq!((frames.text.as_str(), frames.selection()), ("c", 0..0));

    frames.select(1, 1);
    frames.compose(ImeEvent::DeleteSurrounding { before_chars: 1, after_chars: 5 });
    assert_eq!(frames.text, "");
}

#[test]
fn a_read_only_text_can_be_selected_and_copied() {
    let mut frames = Frames::new("abc def");
    frames.read_only = true;
    frames.select(0, 3);
    frames.preedit("か");
    frames.keys([Key::Backspace, Key::Enter, Key::Tab]);
    frames.key(Key::Tab, Modifiers::SHIFT);
    let changed = frames.run(vec![Event::Text("x".to_owned()), Event::Paste("y".to_owned()), Event::Cut]);
    assert_eq!((frames.text.as_str(), changed, frames.selection()), ("abc def", false, 0..3));
    let copied = &frames.output.platform_output.commands;
    assert!(copied.iter().any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == "abc")));
}

#[test]
fn shift_tab_takes_the_indentation_off() {
    let shift = Modifiers::SHIFT;
    let mut frames = Frames::new("a\n      b");
    frames.select(8, 9);
    frames.key(Key::Tab, shift);
    assert_eq!((frames.text.as_str(), frames.selection()), ("a\n  b", 4..5));
    frames.key(Key::Tab, shift);
    frames.key(Key::Tab, shift);
    assert_eq!((frames.text.as_str(), frames.selection()), ("a\nb", 2..3));
}

/// A double click selects a word, and a drag from it whole words.
#[test]
fn a_drag_goes_by_what_the_press_selected() {
    let mut frames = Frames::new("one two three\nfour five");
    let at = frames.pos(0, 5);
    for pressed in [true, false, true] {
        frames.time -= 0.05; // within a double click
        frames.press(at, pressed);
    }
    assert_eq!(frames.selection(), 4..7);

    frames.run(vec![Event::PointerMoved(frames.pos(1, 1))]);
    assert_eq!(frames.selection(), 4..18, "to the end of `four`");
    frames.run(vec![Event::PointerMoved(frames.pos(0, 1))]);
    assert_eq!(frames.selection(), 0..7, "the other way, `two` stays in it");
}

/// The pointer below the view: the text scrolls under it, and is selected on.
#[test]
fn a_drag_out_of_the_view_scrolls() {
    let mut frames = Frames::new(&"line\n".repeat(1000));
    frames.press(frames.pos(0, 0), true);
    frames.run(vec![Event::PointerMoved(egui::pos2(50.0, 340.0))]);
    let selected = frames.selection().end;
    for _ in 0..10 {
        frames.run(vec![]);
    }
    assert!(frames.selection().end > selected, "{selected}");
    assert!(frames.first_line() > 0);
}

/// A log: only what was added is read, and what is selected stays.
#[test]
fn a_text_that_grows_keeps_its_selection() {
    let mut frames = Frames::new("a\nb\n");
    (frames.read_only, frames.version) = (true, Some(1));
    frames.run(vec![]);
    frames.select(0, 3);
    frames.text.push_str("c\n");
    assert!(!frames.run(vec![]), "the host's own change");
    assert_eq!(frames.selection(), 0..3);
    frames.keys([Key::ArrowDown, Key::ArrowDown, Key::ArrowDown]);
    assert_eq!(frames.selection().end, 6);
}

impl Frames {
    /// Until a scroll asked for shows: see [`super::follow`].
    fn settle(&mut self) {
        for _ in 0..4 {
            self.run(vec![]);
        }
    }

    /// The texts drawn: each with its left edge and the left edge of what it is cut off at.
    fn texts(&self) -> Vec<(&str, f32, f32)> {
        let shapes = self.output.shapes.iter();
        shapes
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some((text.galley.text(), text.pos.x, clipped.clip_rect.left())),
                _ => None,
            })
            .collect()
    }

    /// The left edge of the line number `number`, and that of the text's clip.
    fn number_and_clip(&self, number: &str, line: &str) -> (f32, f32) {
        let texts = self.texts();
        let find = |wanted: &str| *texts.iter().find(|(text, ..)| *text == wanted).unwrap();
        (find(number).1, find(line).2)
    }
}

/// The numbers stay at the left of the view, and the text is not drawn under them; the cursor going back
/// left is not hidden by them.
#[test]
fn the_line_numbers_stay_when_the_text_scrolls_right() {
    let line = "x".repeat(300);
    let mut frames = Frames::new(&line);
    let (number, clip) = frames.number_and_clip("1", &line);
    let text_left = frames.pos(0, 0).x;

    frames.keys([Key::End]);
    frames.settle();
    assert!(frames.pos(0, 0).x < text_left - 100.0, "scrolled right");
    let (scrolled_number, scrolled_clip) = frames.number_and_clip("1", &line);
    assert!((0.0..=number).contains(&scrolled_number), "{scrolled_number}");
    assert!(scrolled_clip > scrolled_number && scrolled_clip <= clip, "{scrolled_clip}");

    for _ in 0..290 {
        frames.key(Key::ArrowLeft, Modifiers::NONE);
    }
    frames.settle();
    let cursor = frames.pos(0, 10).x;
    assert!(cursor >= scrolled_clip, "{cursor} is under the numbers, up to {scrolled_clip}");
}

/// A click on the minimap scrolls up and down only.
#[test]
fn the_minimap_leaves_the_text_where_it_is_across() {
    let text = format!("{}\n", "x".repeat(300)).repeat(1000);
    let mut frames = Frames::new(&text);
    frames.minimap = true;
    for scrolls in [false, true] {
        if scrolls {
            frames.keys([Key::End]);
        }
        frames.settle();
        let left = frames.pos(0, 0).x;
        let first_line = frames.first_line();

        let at = egui::pos2(550.0, if scrolls { 50.0 } else { 200.0 });
        frames.press(at, true);
        frames.press(at, false);
        frames.settle();
        assert_ne!(frames.first_line(), first_line, "it scrolled");
        let after = frames.pos(0, 0).x;
        assert!((after - left).abs() < 0.5, "{left} -> {after}");
    }
}
