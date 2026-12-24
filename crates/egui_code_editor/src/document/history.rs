//! Undo and redo, as what each edit took out and put in: a text of megabytes is not kept once per
//! edit, as egui's own undoer does.
//!
//! ```text
//! typed `foo`, then `x` deleted a char        undos: [ step(0: "" -> "foo"), step(1: "o" -> "") ]
//! undo                                        undos: [ step(0: "" -> "foo") ]   redos: [ step(1 ...) ]
//! ```
//!
//! A step is what one undo takes back. It may have several edits (e.g. Vim's `:s` on many lines, or
//! everything typed in one Insert session).

use std::{collections::VecDeque, ops::Range};

/// The most steps kept: the oldest are dropped.
const MAX_STEPS: usize = 1000;
/// The most text the steps keep, in bytes: the oldest are dropped, but never the last.
const MAX_BYTES: usize = 64 << 20;

/// `removed` at byte `at` became `inserted`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Edit {
    pub(super) at: usize,
    pub(super) removed: String,
    pub(super) inserted: String,
}

impl Edit {
    /// The bytes [`Self::inserted`] is at.
    const fn inserted_range(&self) -> Range<usize> {
        self.at..self.at.saturating_add(self.inserted.len())
    }

    const fn bytes(&self) -> usize {
        self.removed.len().saturating_add(self.inserted.len())
    }

    /// Takes in a later edit of what this one put in. e.g. typing: `fo` then `o` at its end -> `foo`;
    /// an input method: `ｋ` -> `か` -> `仮`. Gives it back if it is somewhere else.
    fn join(&mut self, next: Self) -> Option<Self> {
        let range = self.inserted_range();
        let end = next.at.saturating_add(next.removed.len());
        if next.at < range.start || range.end < end {
            return Some(next);
        }
        self.inserted.replace_range(next.at.saturating_sub(self.at)..end.saturating_sub(self.at), &next.inserted);
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) edits: Vec<Edit>,
    /// Where the cursor (a char index) was before the edits: an undo goes back there.
    pub(super) cursor: usize,
}

impl Step {
    fn bytes(&self) -> usize {
        self.edits.iter().map(Edit::bytes).sum()
    }

    /// Where its last edit left off, in bytes.
    pub(super) fn end(&self) -> usize {
        self.edits.last().map_or(0, |edit| edit.inserted_range().end)
    }
}

/// See the module docs.
#[derive(Debug, Default)]
pub(super) struct History {
    undos: VecDeque<Step>,
    redos: Vec<Step>,
    /// The next edit starts a step, with the cursor here. `None`: it belongs to the last one.
    next: Option<usize>,
    /// What `undos` keeps, in bytes.
    bytes: usize,
}

impl History {
    /// The next edit starts a new step, which an undo brings the cursor back to `cursor` for.
    pub(super) const fn begin(&mut self, cursor: usize) {
        self.next = Some(cursor);
    }

    /// Would the next edit belong to the last step?
    pub(super) fn is_open(&self) -> bool {
        self.next.is_none() && !self.undos.is_empty()
    }

    /// Where the last edit left off: its end, in bytes.
    pub(super) fn last_end(&self) -> Option<usize> {
        self.undos.back().map(Step::end)
    }

    /// What was undone can't be redone after it, as in every editor.
    pub(super) fn push(&mut self, edit: Edit) {
        self.redos.clear();
        match (self.next.take(), self.undos.back_mut()) {
            (None, Some(step)) => {
                self.bytes = self.bytes.saturating_add(edit.bytes());
                let apart = match step.edits.last_mut() {
                    Some(last) => {
                        let apart_bytes = last.bytes().saturating_add(edit.bytes());
                        let apart = last.join(edit);
                        if apart.is_none() {
                            self.bytes = self.bytes.saturating_add(last.bytes()).saturating_sub(apart_bytes);
                        }
                        apart
                    }
                    None => Some(edit),
                };
                step.edits.extend(apart);
                // e.g. a composition given up: there is nothing to undo.
                if step.edits.last().is_some_and(|last| last.bytes() == 0) {
                    step.edits.pop();
                }
                if step.edits.is_empty() {
                    self.next = self.undos.pop_back().map(|step| step.cursor);
                }
            }
            (cursor, _) => {
                self.bytes = self.bytes.saturating_add(edit.bytes());
                self.undos.push_back(Step { edits: vec![edit], cursor: cursor.unwrap_or(0) });
            }
        }
        self.drop_oldest();
    }

    /// Keeps it within [`MAX_STEPS`] and [`MAX_BYTES`].
    fn drop_oldest(&mut self) {
        while self.undos.len() > MAX_STEPS || (self.bytes > MAX_BYTES && self.undos.len() > 1) {
            let Some(oldest) = self.undos.pop_front() else { return };
            self.bytes = self.bytes.saturating_sub(oldest.bytes());
        }
    }

    /// The step to take back: its edits, last first.
    pub(super) fn undone(&mut self) -> Option<&Step> {
        let step = self.undos.pop_back()?;
        self.bytes = self.bytes.saturating_sub(step.bytes());
        self.next = Some(step.cursor);
        self.redos.push(step);
        self.redos.last()
    }

    /// The step to do again: its edits, in their order.
    pub(super) fn redone(&mut self) -> Option<&Step> {
        let step = self.redos.pop()?;
        self.bytes = self.bytes.saturating_add(step.bytes());
        self.next = Some(step.cursor);
        self.undos.push_back(step);
        self.undos.back()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(step: &Step) -> (&[Edit], usize) {
        (&step.edits, step.cursor)
    }

    fn edit(at: usize, removed: &str, inserted: &str) -> Edit {
        Edit { at, removed: removed.to_owned(), inserted: inserted.to_owned() }
    }

    /// Typing is one edit however many keys it took, an input method's steps too.
    #[test]
    fn edits_of_what_was_just_put_in_are_one() {
        let mut history = History::default();
        history.begin(3);
        for next in [edit(3, "", "a"), edit(4, "", "k"), edit(4, "k", "か"), edit(4, "か", "仮")] {
            history.push(next);
        }
        assert_eq!(history.bytes, "a仮".len());
        assert_eq!(history.undone().map(parts), Some((&[edit(3, "", "a仮")][..], 3)));
        assert_eq!(history.bytes, 0);
        assert_eq!(history.redone().map(parts), Some((&[edit(3, "", "a仮")][..], 3)));

        history.push(edit(0, "", "x"));
        assert_eq!(history.undos.len(), 2, "after an undo or a redo: a step of its own");
        assert_eq!(history.redone(), None, "a new edit: nothing to do again");
    }

    /// Typed and deleted again: nothing is left to undo.
    #[test]
    fn a_step_that_did_nothing_is_dropped() {
        let mut history = History::default();
        history.begin(3);
        history.push(edit(3, "", "ab"));
        history.push(edit(3, "ab", ""));
        assert_eq!(history.undone(), None);
        assert_eq!(history.bytes, 0);
        history.push(edit(3, "", "c"));
        assert_eq!(history.undone().map(parts), Some((&[edit(3, "", "c")][..], 3)));
    }

    #[test]
    fn a_step_may_have_edits_apart() {
        let mut history = History::default();
        history.begin(0);
        history.push(edit(9, "b", ""));
        history.push(edit(5, "a", ""));
        assert_eq!(history.undone().map(parts), Some((&[edit(9, "b", ""), edit(5, "a", "")][..], 0)));
        assert_eq!(history.undone(), None);
    }

    #[test]
    fn the_oldest_steps_are_dropped() {
        let mut history = History::default();
        for at in 0..MAX_STEPS + 5 {
            history.begin(at);
            history.push(edit(at, "", "x"));
        }
        assert_eq!((history.undos.len(), history.bytes), (MAX_STEPS, MAX_STEPS));
        assert_eq!(history.undos[0].cursor, 5);
    }
}
