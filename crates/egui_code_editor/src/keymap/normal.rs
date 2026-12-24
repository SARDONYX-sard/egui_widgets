//! [`Keymap::Normal`](super::Keymap::Normal): plain egui editing plus VS Code's line commands
//! (the Vim `dd`, `ddp`, `yyp`, `o` / `O` of plain editing).
//!
//! | Key                           | Action                                        |
//! | ----------------------------- | --------------------------------------------- |
//! | `Ctrl+Shift+K`                | Delete the line(s)                            |
//! | `Alt+↑` / `Alt+↓`             | Move the line(s) up / down                    |
//! | `Shift+Alt+↑` / `Shift+Alt+↓` | Copy the line(s) up / down                    |
//! | `Ctrl+Enter`                  | Insert a line below                           |
//! | `Ctrl+Shift+Enter`            | Insert a line above                           |
//!
//! "The line(s)": every line the selection touches (a selection ending at column 0 does not
//! include that last line, like VS Code).

use std::ops::Range;

use egui::{
    Key, Modifiers,
    text::{CCursor, CCursorRange},
};

use super::{KeymapOutput, Scroll};
use crate::{
    document::{Buffer, Editing},
    editor::comment,
    text_pos::LinePos,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineOp {
    Delete,
    Move {
        up: bool,
    },
    Copy {
        up: bool,
    },
    Insert {
        above: bool,
    },
    /// `Ctrl+/`: comment the lines out, or back in.
    ToggleComment,
}

/// Runs the line commands. Call before the `TextEdit` (only while the editor has the focus).
pub(crate) fn handle(
    ui: &egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    (mark, requests): (Option<crate::Comment>, Option<&[crate::EditorRequest]>),
) -> KeymapOutput {
    // The host's keys: what it asked for.
    if let Some(requests) = requests {
        let op = requests.iter().find_map(|request| line_op(*request));
        return op.map_or_else(KeymapOutput::default, |op| run(ui, id, editing, op, mark));
    }
    let shift_alt = Modifiers::SHIFT | Modifiers::ALT;
    let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
    let op = ui.input_mut(|i| {
        // Most specific modifiers first: `consume_key` ignores extra Shift.
        [
            (ctrl_shift, Key::K, LineOp::Delete),
            (shift_alt, Key::ArrowUp, LineOp::Copy { up: true }),
            (shift_alt, Key::ArrowDown, LineOp::Copy { up: false }),
            (Modifiers::ALT, Key::ArrowUp, LineOp::Move { up: true }),
            (Modifiers::ALT, Key::ArrowDown, LineOp::Move { up: false }),
            (ctrl_shift, Key::Enter, LineOp::Insert { above: true }),
            (Modifiers::COMMAND, Key::Enter, LineOp::Insert { above: false }),
            (Modifiers::COMMAND, Key::Slash, LineOp::ToggleComment),
        ]
        .into_iter()
        .find(|&(modifiers, key, _)| i.consume_key(modifiers, key))
        .map(|(_, _, op)| op)
    });
    let Some(op) = op else { return KeymapOutput::default() };
    run(ui, id, editing, op, mark)
}

/// `Ctrl+/` in a keymap of its own (Vim's, as VSCodeVim keeps VS Code's key). `None`: not pressed.
pub(crate) fn comment_key(
    ui: &egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    (mark, requests): (Option<crate::Comment>, Option<&[crate::EditorRequest]>),
) -> Option<KeymapOutput> {
    let pressed = match requests {
        Some(_) => crate::request::asked(requests, crate::EditorRequest::ToggleComment),
        None => ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Slash)),
    };
    pressed.then(|| run(ui, id, editing, LineOp::ToggleComment, mark))
}

/// The line command of a host's request. e.g. `MoveLinesUp` -> `Move { up: true }`
const fn line_op(request: crate::EditorRequest) -> Option<LineOp> {
    use crate::EditorRequest as Request;
    Some(match request {
        Request::DeleteLines => LineOp::Delete,
        Request::MoveLinesUp => LineOp::Move { up: true },
        Request::MoveLinesDown => LineOp::Move { up: false },
        Request::CopyLinesUp => LineOp::Copy { up: true },
        Request::CopyLinesDown => LineOp::Copy { up: false },
        Request::InsertLineBelow => LineOp::Insert { above: false },
        Request::InsertLineAbove => LineOp::Insert { above: true },
        Request::ToggleComment => LineOp::ToggleComment,
        _ => return None,
    })
}

/// Does `op` on the lines of the selection.
fn run(
    ui: &egui::Ui,
    id: egui::Id,
    editing: &mut Editing<'_>,
    op: LineOp,
    mark: Option<crate::Comment>,
) -> KeymapOutput {
    let Some(range) = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()) else {
        return KeymapOutput::default();
    };
    let buf = editing.buf();
    let ends = (buf.pos(range.primary.index.0), buf.pos(range.secondary.index.0));
    let Some(LineEdit { range: replaced, with, ends }) = edit_of(buf, op, ends, mark) else {
        return KeymapOutput::default();
    };
    if editing.is_read_only() {
        return KeymapOutput::default();
    }
    editing.begin_step(range.primary.index.0);
    editing.replace(replaced, &with);
    editing.begin_step(range.primary.index.0);

    let buf = editing.buf();
    let at = |pos: LinePos| CCursor::new(buf.char_of(pos));
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(at(ends.1), at(ends.0))));
    state.store(ui.ctx(), id);
    KeymapOutput { scroll: Some(Scroll::IntoView), ..Default::default() }
}

/// What a line command does: the chars `range` become `with`, and the cursor's ends (primary,
/// secondary) go to `ends`.
struct LineEdit {
    range: Range<usize>,
    with: String,
    ends: (LinePos, LinePos),
}

/// `None` when nothing changes (e.g., moving the first line up).
fn edit_of(
    buf: Buffer<'_>,
    op: LineOp,
    (primary, secondary): (LinePos, LinePos),
    mark: Option<crate::Comment>,
) -> Option<LineEdit> {
    let (start, end) = if primary.line <= secondary.line { (primary, secondary) } else { (secondary, primary) };
    let first = start.line;
    // A selection that ends at column 0 of a later line does not touch that line, as VS Code.
    let last = if end.column == 0 && end.line > start.line { end.line.saturating_sub(1) } else { end.line };
    let count = buf.line_count();
    // The chars of the lines `from..=to`, without the last `\n`.
    let lines = |from: usize, to: usize| buf.line_chars(from).start..buf.line_chars(to).end;
    let block = buf.slice(lines(first, last));
    let moved = |to_line: &dyn Fn(usize) -> usize| {
        let to = |pos: LinePos| LinePos { line: to_line(pos.line), ..pos };
        (to(primary), to(secondary))
    };

    Some(match op {
        LineOp::Delete => {
            let range = if last.saturating_add(1) < count {
                lines(first, last).start..buf.line_chars(last.saturating_add(1)).start
            } else {
                // The last line goes with the `\n` before it.
                first.checked_sub(1).map_or(0, |before| buf.line_chars(before).end)..buf.len()
            };
            let left = count.saturating_sub(last.saturating_add(1).saturating_sub(first));
            let cursor = LinePos { line: first.min(left.saturating_sub(1)), column: primary.column };
            LineEdit { range, with: String::new(), ends: (cursor, cursor) }
        }
        LineOp::Move { up: true } => {
            let above = first.checked_sub(1)?;
            let with = format!("{block}\n{}", buf.line(above));
            LineEdit { range: lines(above, last), with, ends: moved(&|line| line.saturating_sub(1)) }
        }
        LineOp::Move { up: false } => {
            let below = Some(last.saturating_add(1)).filter(|below| *below < count)?;
            let with = format!("{}\n{block}", buf.line(below));
            LineEdit { range: lines(first, below), with, ends: moved(&|line| line.saturating_add(1)) }
        }
        LineOp::Copy { up } => {
            let at = lines(first, last).end;
            // Up: the cursor stays on the upper copy; down: it moves to the lower one.
            let by = if up { 0 } else { last.saturating_add(1).saturating_sub(first) };
            LineEdit { range: at..at, with: format!("\n{block}"), ends: moved(&|line| line.saturating_add(by)) }
        }
        LineOp::Insert { above } => {
            let (line, at) = if above {
                (first, lines(first, first).start)
            } else {
                (last.saturating_add(1), lines(last, last).end)
            };
            let cursor = LinePos { line, column: 0 };
            LineEdit { range: at..at, with: "\n".to_owned(), ends: (cursor, cursor) }
        }
        LineOp::ToggleComment => {
            let (with, edits) = comment::toggle(block, mark?)?;
            // The ends move with what was put in or taken out.
            let follow = |pos: LinePos| LinePos {
                column: comment::follow(pos.line.saturating_sub(first), pos.column, &edits),
                ..pos
            };
            LineEdit { range: lines(first, last), with, ends: (follow(primary), follow(secondary)) }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn pos(line: usize, column: usize) -> LinePos {
        LinePos { line, column }
    }

    fn run(text: &str, op: LineOp, cursor: LinePos) -> Option<(String, LinePos)> {
        apply(text, op, cursor, cursor).map(|(text, primary, _)| (text, primary))
    }

    fn apply(text: &str, op: LineOp, primary: LinePos, secondary: LinePos) -> Option<(String, LinePos, LinePos)> {
        let mut editing = Editing::of(text);
        let LineEdit { range, with, ends } = edit_of(editing.buf(), op, (primary, secondary), None)?;
        editing.replace(range, &with);
        Some((editing.buf().text.to_owned(), ends.0, ends.1))
    }

    #[test]
    fn line_ops() {
        let text = "a\nb\nc";
        assert_eq!(run(text, LineOp::Delete, pos(1, 0)), Some(("a\nc".into(), pos(1, 0))));
        assert_eq!(run(text, LineOp::Move { up: true }, pos(1, 0)), Some(("b\na\nc".into(), pos(0, 0))));
        assert_eq!(run(text, LineOp::Move { up: false }, pos(1, 0)), Some(("a\nc\nb".into(), pos(2, 0))));
        assert_eq!(run(text, LineOp::Move { up: true }, pos(0, 0)), None);
        assert_eq!(run(text, LineOp::Copy { up: false }, pos(1, 1)), Some(("a\nb\nb\nc".into(), pos(2, 1))));
        assert_eq!(run(text, LineOp::Copy { up: true }, pos(1, 1)), Some(("a\nb\nb\nc".into(), pos(1, 1))));
        assert_eq!(run(text, LineOp::Insert { above: false }, pos(0, 1)), Some(("a\n\nb\nc".into(), pos(1, 0))));
        assert_eq!(run("a", LineOp::Delete, pos(0, 0)), Some((String::new(), pos(0, 0))));
    }

    #[test]
    fn selection_ending_at_column_zero_skips_that_line() {
        // `a\n` selected (to the start of `b`): only `a` moves.
        let (text, primary, secondary) = apply("a\nb\nc", LineOp::Move { up: false }, pos(1, 0), pos(0, 0)).unwrap();
        assert_eq!(text, "b\na\nc");
        assert_eq!((primary, secondary), (pos(2, 0), pos(1, 0)));
    }
}
