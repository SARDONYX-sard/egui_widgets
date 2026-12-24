//! XML syntax highlighting (line by line), tuned for Havok XML (`.xml` hkx).
//!
//! ```text
//! <hkparam name="time">0.100000</hkparam>   <!-- comment -->
//! ^^^^^^^^ ^^^^ ^^^^^^ ^^^^^^^^ ^^^^^^^^^   ^^^^^^^^^^^^^^^^
//! tag      attr value  number   tag         comment
//! ```
//! Also colors pointers such as `#0042`. A comment spanning several lines is only colored on
//! its first line (each line is highlighted on its own); Havok XML does not use those.

use std::ops::Range;

use egui::Color32;

use crate::language::{Indent, Language};

/// XML highlighter. e.g., `CodeEditor::new(..).language(&Xml)` or [`crate::line_job`].
#[derive(Debug, Clone, Copy, Default)]
pub struct Xml;

impl Language for Xml {
    fn comment(&self) -> Option<crate::Comment> {
        Some(crate::Comment::Block("<!--", "-->"))
    }

    /// Havok XML files are indented with tabs.
    #[inline]
    fn indent(&self) -> Indent {
        Indent::Tab(4)
    }

    fn highlight(&self, line: &str, visuals: &egui::Visuals) -> Vec<(Range<usize>, Color32)> {
        let palette = Palette::new(visuals.dark_mode);
        let mut out = Vec::with_capacity(16); // `<a b="c">1</a>` has 12.
        let mut i = 0;

        while let Some(rest) = line.get(i..).filter(|rest| !rest.is_empty()) {
            if let Some(comment) = rest.strip_prefix("<!--") {
                let end = comment.find("-->").map_or(line.len(), |at| {
                    i.saturating_add("<!--".len()).saturating_add(at).saturating_add("-->".len())
                });
                out.push((i..end, palette.comment));
                i = end;
            } else if rest.starts_with('<') {
                i = tag(line, i, &palette, &mut out);
            } else {
                i = text_token(line, i, &palette, &mut out);
            }
        }
        if !line.is_ascii() {
            to_columns(line, &mut out);
        }
        out
    }
}

/// The byte ranges `found` in `line`, in order, as ranges of chars.
///
/// e.g. `語 #1`: `4..6` -> `2..4`
fn to_columns(line: &str, found: &mut [(Range<usize>, Color32)]) {
    let (mut byte, mut column) = (0, 0_usize);
    let mut column_at = |to: usize| {
        column = column.saturating_add(line[byte..to].chars().count());
        byte = to;
        column
    };
    for (range, _) in found {
        *range = column_at(range.start)..column_at(range.end);
    }
}

/// One Dark / One Light colors (same family as the hkanno editor): XML's, and of the languages
/// that color as it does (e.g. the patch editor's animation data).
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub punct: Color32,
    pub tag: Color32,
    pub attr: Color32,
    pub string: Color32,
    pub number: Color32,
    pub pointer: Color32,
    pub comment: Color32,
}

impl Palette {
    /// For a dark theme (`dark`), or a light one.
    #[must_use]
    pub const fn new(dark: bool) -> Self {
        const fn rgb(dark: bool, d: (u8, u8, u8), l: (u8, u8, u8)) -> Color32 {
            let (r, g, b) = if dark { d } else { l };
            Color32::from_rgb(r, g, b)
        }
        Self {
            punct: rgb(dark, (127, 132, 142), (160, 161, 167)),
            tag: rgb(dark, (224, 108, 117), (228, 86, 73)),
            attr: rgb(dark, (209, 154, 102), (152, 104, 1)),
            string: rgb(dark, (152, 195, 121), (80, 161, 79)),
            number: rgb(dark, (209, 154, 102), (152, 104, 1)),
            pointer: rgb(dark, (97, 175, 239), (64, 120, 242)),
            comment: rgb(dark, (127, 132, 142), (160, 161, 167)),
        }
    }
}

/// `<name attr="value" ...>` / `</name>` / `<?xml ...?>` starting at the byte `start` (`<`).
/// Returns the byte after the tag (or the line end for an unclosed tag).
fn tag(line: &str, start: usize, p: &Palette, out: &mut Vec<(Range<usize>, Color32)>) -> usize {
    // `<`, `</`, `<?`
    let mut i = start.saturating_add(1);
    if line[i..].starts_with(['/', '?']) {
        i = i.saturating_add(1);
    }
    out.push((start..i, p.punct));

    let name_end = scan(line, i, |c| !c.is_whitespace() && !matches!(c, '>' | '/' | '?'));
    out.push((i..name_end, p.tag));
    i = name_end;

    while let Some(c) = line[i..].chars().next() {
        match c {
            '>' => {
                out.push((i..i.saturating_add(1), p.punct));
                return i.saturating_add(1);
            }
            '/' | '?' | '=' => {
                out.push((i..i.saturating_add(1), p.punct));
                i = i.saturating_add(1);
            }
            quote @ ('"' | '\'') => {
                let end = line[i.saturating_add(1)..]
                    .find(quote)
                    .map_or(line.len(), |at| i.saturating_add(at).saturating_add(2));
                out.push((i..end, p.string));
                i = end;
            }
            c if c.is_whitespace() => i = i.saturating_add(c.len_utf8()),
            _ => {
                let end = scan(line, i, |c| !c.is_whitespace() && !matches!(c, '=' | '>' | '/'));
                out.push((i..end, p.attr));
                i = end;
            }
        }
    }
    i
}

/// One word of text between tags. e.g., `0.100000`, `#0042`, `(1.0`
fn text_token(line: &str, start: usize, p: &Palette, out: &mut Vec<(Range<usize>, Color32)>) -> usize {
    let is_sep = |c: char| c.is_whitespace() || matches!(c, '<' | '(' | ')' | ',');
    let end = scan(line, start, |c| !is_sep(c));
    let word = &line[start..end];
    if word.is_empty() {
        return start.saturating_add(line[start..].chars().next().map_or(1, char::len_utf8));
    }
    if word.starts_with('#') && word.len() > 1 {
        out.push((start..end, p.pointer));
    } else if word.parse::<f64>().is_ok() || word == "true" || word == "false" {
        out.push((start..end, p.number));
    }
    end
}

/// End of the run of chars from the byte `start` that satisfy `keep`.
fn scan(line: &str, start: usize, keep: impl Fn(char) -> bool) -> usize {
    line[start..].find(|c| !keep(c)).map_or(line.len(), |at| start.saturating_add(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str) -> Vec<(String, Color32)> {
        let chars: Vec<char> = line.chars().collect();
        Xml.highlight(line, &egui::Visuals::dark()).into_iter().map(|(r, c)| (chars[r].iter().collect(), c)).collect()
    }

    #[test]
    fn colors_tag_attr_value_and_number() {
        let p = Palette::new(true);
        let got = kinds(r#"<hkparam name="time">0.5</hkparam>"#);
        assert!(got.contains(&("hkparam".into(), p.tag)));
        assert!(got.contains(&("name".into(), p.attr)));
        assert!(got.contains(&(r#""time""#.into(), p.string)));
        assert!(got.contains(&("0.5".into(), p.number)));
        assert!(got.contains(&("</".into(), p.punct)));
    }

    #[test]
    fn colors_comment_and_pointer() {
        let p = Palette::new(true);
        let got = kinds("#0042 <!-- note -->");
        assert_eq!(got, vec![("#0042".into(), p.pointer), ("<!-- note -->".into(), p.comment)]);
    }

    #[test]
    fn columns_are_chars() {
        let got = kinds("あ #1 <い う='え'>");
        let p = Palette::new(true);
        assert_eq!(got[0], ("#1".into(), p.pointer));
        assert!(got.contains(&("い".into(), p.tag)) && got.contains(&("'え'".into(), p.string)), "{got:?}");
    }
}
