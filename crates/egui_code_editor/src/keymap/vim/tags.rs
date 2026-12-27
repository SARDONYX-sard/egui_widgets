//! Vim's `%` between the start and the end tag of an element, as Vim's `matchit` plugin does, and the text
//! objects `it` / `at`: what is in an element, and all of it.
//!
//! ```text
//! <hkparam name="states" numelements="2">   <- `%` on this tag (or after the cursor on its line)
//!     <hkparam name="x">1</hkparam>            ...a nested one of the same name is skipped
//! </hkparam>                                <- goes here, and back
//! ```
//!
//! A `<` that starts no tag (`a < b`) is not one: `%` looks further for a bracket. Comments
//! (`<!--`), declarations (`<?xml`) and self-closed tags (`<a/>`) have no pair.

use std::ops::Range;

use super::buffer::Buffer;

/// A tag that has a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tag<'t> {
    /// e.g. `hkparam`
    name: &'t str,
    /// `</hkparam>`
    closing: bool,
}

/// The tag `text` starts with, if it is one that has a pair. e.g. `<hkparam name="a">` -> `hkparam`;
/// `</hkparam>` -> `hkparam`, closing; `<a/>`, `<!--`, `< b` -> `None`
fn tag_of(text: &str) -> Option<Tag<'_>> {
    let text = text.strip_prefix('<')?;
    let after_slash = text.strip_prefix('/');
    let closing = after_slash.is_some();
    let text = after_slash.unwrap_or(text);
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | ':' | '.');
    let name = &text[..text.find(|c| !is_name(c)).unwrap_or(text.len())];
    if !name.starts_with(|c: char| c.is_alphabetic() || c == '_') {
        return None;
    }

    // Self-closed (`/>` before its `>`): nothing to go to.
    let end = text.find('>')?;
    (closing || !text[..end].ends_with('/')).then_some(Tag { name, closing })
}

/// The tag the cursor `cur` is in on its line (from its `<` to its `>`), or else the first tag after
/// it on its line before any bracket. `None`: a bracket comes first, or there is no tag.
pub(super) fn tag_near(buf: Buffer<'_>, cur: usize) -> Option<usize> {
    let line = buf.line_chars(buf.line_of(cur));
    let is_tag = |at: usize| tag_of(buf.from(at)).is_some();
    // In a tag: its `<` is before the cursor with no `>` between (the cursor may be on the `>`).
    let on_line = buf.back_from(cur.saturating_add(1).min(line.end)).take_while(|(j, _)| *j >= line.start);
    let opened = on_line.filter(|&(j, c)| c == '<' || (c == '>' && j < cur)).map(|(j, c)| (j, c == '<')).next();
    if let Some((at, true)) = opened
        && is_tag(at)
    {
        return Some(at);
    }
    for (j, c) in buf.after(cur).take_while(|(j, _)| *j < line.end) {
        match c {
            '(' | ')' | '[' | ']' | '{' | '}' => return None,
            '<' if is_tag(j) => return Some(j),
            _ => {}
        }
    }
    None
}

/// The `<` of the tag that pairs with the tag at `at`: its end tag, or its start tag. Nested
/// elements of the same name are counted.
pub(super) fn matching_tag(buf: Buffer<'_>, at: usize) -> Option<usize> {
    let tag = tag_of(buf.from(at))?;
    let start = buf.byte_of(at);
    let mut depth = 0_usize;
    // Is the `<` at `byte` the partner?
    let mut is_partner = |byte: usize| {
        let Some(other) = tag_of(&buf.text[byte..]).filter(|other| other.name == tag.name) else { return false };
        if other.closing == tag.closing {
            depth = depth.saturating_add(1);
            return false;
        }
        let found = depth == 0;
        depth = depth.saturating_sub(1);
        found
    };
    let found = if tag.closing {
        buf.text[..start].rmatch_indices('<').map(|(byte, _)| byte).find(|&byte| is_partner(byte))
    } else {
        let after = start.saturating_add(1);
        buf.text[after..].match_indices('<').map(|(byte, _)| after.saturating_add(byte)).find(|&byte| is_partner(byte))
    };
    found.map(|byte| buf.char_of_byte(byte))
}

/// `it` / `at`: the element around the cursor `cur`, which may be on its tags. `it` is what is between them.
/// `count`: which element, from the inside out.
///
/// e.g., in `<hkparam name="a">null</hkparam>`: `cit` changes `null`
pub(super) fn tag_object(buf: Buffer<'_>, cur: usize, count: usize, around: bool) -> Option<Range<usize>> {
    let end_of_tag = |at: usize| buf.after(at).find(|(_, c)| *c == '>').map(|(at, _)| at.saturating_add(1));
    // The start tags at or before the cursor whose element does not end before it.
    let mut starts =
        buf.back_from(cur.saturating_add(1).min(buf.len())).filter(|(_, c)| *c == '<').filter_map(|(at, _)| {
            let is_start = tag_of(buf.from(at)).is_some_and(|tag| !tag.closing);
            let close = is_start.then(|| matching_tag(buf, at)).flatten()?;
            let element = at..end_of_tag(close)?;
            element.contains(&cur).then_some((element, close))
        });
    let (element, close) = starts.nth(count.saturating_sub(1))?;

    if around { Some(element) } else { Some(end_of_tag(element.start)?..close) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    const XML: &str = "<a n=\"1\">\n\t<a>x</a>\n\t<b/>\n</a>\n";

    #[test]
    fn a_start_tag_goes_to_its_end_tag_and_back() {
        let document = Document::of(XML);
        let buf = document.buffer(XML);
        let close = XML.rfind("</a>").unwrap();
        assert_eq!(matching_tag(buf, 0), Some(close), "the nested `<a>` is skipped");
        assert_eq!(matching_tag(buf, close), Some(0));

        let inner = XML.find("\t<a>").unwrap() + 1;
        assert_eq!(matching_tag(buf, inner), Some(XML.find("</a>").unwrap()), "on one line");
        assert_eq!(matching_tag(buf, XML.find("<b/>").unwrap()), None, "self-closed");
    }

    #[test]
    fn the_cursor_is_in_a_tag_or_before_one() {
        let document = Document::of(XML);
        let buf = document.buffer(XML);
        assert_eq!(tag_near(buf, 3), Some(0), "in `<a n=\"1\">`");
        assert_eq!(tag_near(buf, 8), Some(0), "on its `>`");
        let inner = XML.find("\t<a>").unwrap();
        assert_eq!(tag_near(buf, inner), Some(inner + 1), "after the cursor");

        let near = |text: &str| tag_near(Document::of(text).buffer(text), 0);
        assert_eq!(near("a < b (c)"), None, "`< b` is no tag; the bracket comes first");
        assert_eq!(near("<!-- x -->"), None);
    }
}
