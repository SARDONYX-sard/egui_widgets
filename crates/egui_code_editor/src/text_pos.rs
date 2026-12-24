//! The three ways the editor talks about a position, and conversions between them:
//!
//! - **char index** into the whole text: what egui's `CCursor` uses
//! - **line + column** (both 0-based, column in chars): what [`crate::Language`] methods use
//! - **byte offset**: what `String` slicing needs
//!
//! e.g., in `"ab\n␀c"` the `c` is char index 4, `LinePos { line: 1, column: 1 }`, byte offset 6.

/// 0-based line and char column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinePos {
    pub line: usize,
    pub column: usize,
}

impl LinePos {
    /// Line/column -> char index. A column past the line end clamps to the line end.
    pub fn to_char_index(self, text: &str) -> usize {
        let mut index = 0_usize;
        for (line_no, line) in text.split('\n').enumerate() {
            if line_no == self.line {
                return index.saturating_add(self.column.min(line.chars().count()));
            }
            index = index.saturating_add(line.chars().count().saturating_add(1)); // + '\n'
        }
        index.saturating_sub(1)
    }
}

/// Char index -> byte offset (clamped to the text end).
#[inline]
pub fn char_to_byte(text: &str, index: usize) -> usize {
    text.char_indices().nth(index).map_or(text.len(), |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_as_an_index() {
        let text = "ab\n␀c";
        let pos = LinePos { line: 1, column: 1 };
        assert_eq!(pos.to_char_index(text), 4);
        assert_eq!(char_to_byte(text, 4), 6);
    }
}
