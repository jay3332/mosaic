//! HTML that this crate has written, into nodes and back.

use std::collections::HashMap;
use std::fmt::Write;

use super::dom::{Dom, Id, What};
use crate::code::view::html::{attribute, escaped, is_void};

/// Reads HTML into the end of `into`. It has to be as [`write`] and the templates of the program are: every element is closed, except for those without
/// contents.
pub(super) fn read(dom: &mut Dom, into: Id, html: &str) -> Option<()> {
    let mut open = vec![into];
    let mut rest = html;
    while !rest.is_empty() {
        let parent = *open.last()?;
        if let Some(after) = rest.strip_prefix("<!--") {
            let (text, after) = after.split_once("-->")?;
            let node = dom.add(What::Comment(text.to_owned()), true);
            dom.insert(parent, node, None);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("<!>") {
            let node = dom.add(What::Comment(String::new()), true);
            dom.insert(parent, node, None);
            rest = after;
        } else if let Some(after) = rest.strip_prefix("</") {
            let (name, after) = after.split_once('>')?;
            if open.len() < 2 || dom.name(parent)? != name {
                return None;
            }
            open.pop();
            rest = after;
        } else if let Some(after) = rest.strip_prefix('<') {
            let end = after.find([' ', '>'])?;
            let name = &after[..end];
            let node = dom.element(name, true);
            rest = attributes(dom, node, &after[end..])?;
            dom.insert(parent, node, None);
            if !is_void(name) {
                open.push(node);
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            let node = dom.add(What::Text(unescaped(&rest[..end])), true);
            dom.insert(parent, node, None);
            rest = &rest[end..];
        }
    }
    (open.len() == 1).then_some(())
}

/// Reads attributes, and gives what follows the `>`.
fn attributes<'t>(dom: &mut Dom, node: Id, mut rest: &'t str) -> Option<&'t str> {
    loop {
        rest = rest.trim_start_matches(' ');
        if let Some(after) = rest.strip_prefix('>') {
            return Some(after);
        }
        let end = rest.find(['=', ' ', '>'])?;
        let name = &rest[..end];
        rest = &rest[end..];
        let mut value = "";
        if let Some(after) = rest.strip_prefix("=\"") {
            (value, rest) = after.split_once('"')?;
        } else if let Some(after) = rest.strip_prefix('=') {
            let end = after.find([' ', '>'])?;
            (value, rest) = after.split_at(end);
        }
        dom.set_attribute(node, name, Some(&unescaped(value)));
    }
}

fn unescaped(text: &str) -> String {
    let text = text.replace("&lt;", "<").replace("&quot;", "\"");
    text.replace("&#13;", "\r").replace("&amp;", "&")
}

/// The comment before a place whose blocks aren't known.
pub(super) const GAP: &str = "?";

/// A mark for the first node of each template: which one it is, and how many nodes further the last one is.
pub(super) type Marks = HashMap<Id, (usize, usize)>;

/// Writes what is in a node. `None` if it would be read as something else. With marks, what the program doesn't make from HTML is left out, since it makes
/// that anew.
pub(super) fn write(dom: &Dom, inside: Id, marks: Option<&Marks>, out: &mut String) -> Option<()> {
    let mut was_text = false;
    for id in dom.children(inside) {
        if marks.is_some() && !dom.is_written(*id) {
            continue;
        }
        let mark = marks
            .and_then(|marks| marks.get(id))
            .map(|(number, more)| match more {
                0 => number.to_string(),
                _ => format!("{number}+{more}"),
            });
        let is_text = matches!(dom.what(*id), What::Text(_));
        // Two texts side by side are read as one.
        if is_text && (was_text || mark.is_some()) {
            return None;
        }
        was_text = is_text;
        match dom.what(*id) {
            // Without any characters there is no node.
            What::Text(text) if text.is_empty() => out.push(' '),
            What::Text(text) => out.push_str(&escaped(text, false)),
            What::Comment(text) => {
                // One that was read has its mark already.
                let is_mark = text.starts_with('_') || text == GAP;
                let old = if is_mark { text } else { "" };
                let mark = mark.map_or(old.to_owned(), |mark| format!("_{mark}"));
                let _ = write!(out, "<!--{mark}-->");
            }
            What::Fragment => return None,
            What::Element { name, attrs, .. } => {
                let _ = write!(out, "<{name}");
                if let Some(mark) = mark {
                    attribute(out, "_", &mark);
                }
                for (name, value) in attrs {
                    if name != "class" || !value.is_empty() {
                        attribute(out, name, value);
                    }
                }
                if let Some(style) = dom.attribute(*id, "style") {
                    attribute(out, "style", &style);
                }
                out.push('>');
                if !is_void(name) {
                    let start = out.len();
                    write(dom, *id, marks, out)?;
                    if name == "textarea" && out[start..].starts_with('\n') {
                        // The first line break in one isn't read.
                        out.insert(start, '\n');
                    }
                    let _ = write!(out, "</{name}>");
                }
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let mut dom = Dom::default();
        let page = dom.add(What::Fragment, true);
        let html = "<div class=\"a b\" style=\"color:red;background:url(&quot;a;b&quot;)\"><p>a &amp; b&lt;c</p><!----><input value=\"&quot;\"><br><svg viewBox=\"0 0 1 1\"><path d=M0></path></svg></div> ";
        read(&mut dom, page, html).expect("HTML");
        let mut out = String::new();
        write(&dom, page, None, &mut out).expect("nothing that is read in another way");
        assert_eq!(out, html);

        let div = dom.children(page)[0];
        assert_eq!(dom.style(div, "background"), "url(\"a;b\")");
        assert_eq!(dom.text(page), "a & b<c ");
        dom.set_style(div, "color", "");
        dom.set_class(div, "a", false);
        dom.set_text(dom.children(div)[0], "");
        let own = dom.element("canvas", false);
        dom.insert(div, own, None);
        let marks = Marks::from([(div, (0, 0)), (dom.children(div)[1], (1, 2))]);
        out.clear();
        write(&dom, page, Some(&marks), &mut out).expect("HTML");
        assert!(out.starts_with("<div _=0 class=b style=\"background:url(&quot;a;b&quot;)\"><p></p><!--_1+2--><input"), "{out}");

        for _ in 0..2 {
            let more = dom.add(What::Text("x".to_owned()), true);
            dom.insert(page, more, None);
        }
        assert!(write(&dom, page, Some(&marks), &mut out).is_none());
        assert!(read(&mut dom, page, "<div><p></div>").is_none());
    }
}
