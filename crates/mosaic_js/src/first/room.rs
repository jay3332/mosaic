//! What isn't shown around the places that a first screen leaves out, so that nothing moves when they are filled in.
//!
//! There is no layout here, only the classes of layout.css and the sizes that the program gives. They tell whether the size of an element depends on what is in
//! it. What they don't tell for sure counts as if it did, and then more is hidden.

use std::collections::{HashMap, HashSet};

use super::dom::{Dom, Id, What};
use super::left_out::{Hole, Part};
use crate::css::WINDOW_CLASS;

/// The declarations of classes that a rule is for alone, such as `.a{width:20px}`.
#[derive(Default)]
struct Rules(HashMap<String, Vec<(String, String)>>);

impl Rules {
    /// Reads a style sheet. Rules in `@media` and the like count as if they were always there.
    fn read(css: &str) -> Self {
        let mut rules = Self::default();
        let mut rest = css;
        while let Some(open) = rest.find('{') {
            let before = &rest[..open];
            let start = before.rfind(['}', ';', '{']).map_or(0, |at| at + 1);
            let selector = before[start..].trim();
            let after = &rest[open + 1..];
            let end = after.find(['{', '}']).unwrap_or(after.len());
            if selector.starts_with('@') || after[end..].starts_with('{') {
                // There are rules inside.
                rest = after;
                continue;
            }
            let declarations: Vec<(String, String)> = (after[..end].split(';'))
                .filter_map(|one| one.split_once(':'))
                .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
                .collect();
            for one in selector.split(',') {
                let name = one.trim().strip_prefix('.');
                let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
                if let Some(name) = name.filter(|name| name.chars().all(is_name)) {
                    let own = rules.0.entry(name.to_owned()).or_default();
                    own.extend(declarations.iter().cloned());
                }
            }
            rest = &after[end..];
        }
        rules
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

struct Room<'d> {
    dom: &'d Dom,
    body: Id,
    rules: Rules,
    hidden: HashSet<Id>,
}

/// The elements to hide until these holes are filled in. `None` if nothing would be left to be seen.
pub(super) fn around(dom: &Dom, body: Id, holes: &[Hole], css: &str) -> Option<Vec<Id>> {
    let mut room = Room {
        dom,
        body,
        rules: Rules::read(css),
        hidden: HashSet::new(),
    };
    for hole in holes {
        // The place around it can have been given up later.
        if dom.around(hole.node).any(|id| id == body) {
            room.leave(hole);
        }
    }
    room.shows_something().then(|| {
        let all = dom.inside(body).into_iter();
        all.filter(|id| room.hidden.contains(id)).collect()
    })
}

impl Room<'_> {
    fn leave(&mut self, hole: &Hole) {
        let Some(parent) = self.dom.parent(hole.node) else {
            return;
        };
        match self.dom.what(hole.node) {
            What::Text(_) => self.contents(parent),
            What::Element { .. } if hole.part == Part::Look => {
                self.hidden.insert(hole.node);
            }
            What::Element { .. } if hole.part == Part::Contents => self.contents(hole.node),
            _ => self.item(parent, hole.node),
        }
    }

    /// What is in an element can take any room.
    fn contents(&mut self, id: Id) {
        self.hidden.insert(id);
        if id == self.body || self.is_fixed(id, Axis::X) && self.is_fixed(id, Axis::Y) {
            return;
        }
        if self.has(id, &["L"]) {
            // Nothing makes room for a layer.
            return;
        }
        if let Some(parent) = self.dom.parent(id) {
            self.item(parent, id);
        }
    }

    /// Something in `parent` can take any room.
    fn item(&mut self, parent: Id, id: Id) {
        match self.moves_from(parent, id) {
            Some(first) => {
                self.hide_from(parent, first);
                self.grows(parent);
            }
            None => self.contents(parent),
        }
    }

    /// An element can be higher, but not wider, and what it shows already stays where it is.
    fn grows(&mut self, mut id: Id) {
        while id != self.body {
            if self.has(id, &["Sx", "Sy", "Sb"]) {
                // A bar for scrolling can appear, and take some of the width.
                return self.contents(id);
            }
            if self.is_fixed(id, Axis::Y) {
                return;
            }
            let Some(parent) = self.dom.parent(id) else {
                return;
            };
            if self.has(parent, &["box"])
                && self.has(id, &["fy", "fl"])
                && self.is_fixed(parent, Axis::X)
            {
                // It begins at the top. Others can stand in the middle or at the bottom.
                let others = self.dom.children(parent).iter();
                self.hidden.extend(others.filter(|other| **other != id));
            } else {
                match self.moves_from(parent, id) {
                    Some(first) if first == id => {
                        if let Some(next) = self.dom.sibling(id, 1) {
                            self.hide_from(parent, next);
                        }
                    }
                    Some(first) => self.hide_from(parent, first),
                    None => return self.contents(parent),
                }
            }
            id = parent;
        }
    }

    /// Hides something in `parent` and what comes after it.
    fn hide_from(&mut self, parent: Id, id: Id) {
        let children = self.dom.children(parent).iter();
        self.hidden
            .extend(children.skip_while(|other| **other != id));
    }

    /// The first child of `parent` that can move when `id` gets higher, if there is one and all before it stay. That is `id` itself, or what comes after a
    /// `Scroll` that takes what is left: only its height changes.
    fn moves_from(&self, parent: Id, id: Id) -> Option<Id> {
        if !self.has(parent, &["C"]) || !self.is_fixed(parent, Axis::X) || !self.starts(parent) {
            return None;
        }
        let before = self.dom.children(parent).iter().copied();
        let mut gives = before
            .take_while(|other| *other != id)
            .filter(|other| self.has(*other, &["fy", "fl", "s", "ratio"]));
        let Some(scroll) = gives.next() else {
            return Some(id);
        };
        if gives.next().is_some() || !self.is_scroll_from_top(scroll) {
            return None;
        }
        self.dom.sibling(scroll, 1)
    }

    /// Whether this scrolls down, and nothing in it depends on how high it is. A bar that appears in a very low window is all that can be seen then.
    fn is_scroll_from_top(&self, id: Id) -> bool {
        let id = match self.dom.children(id) {
            [only] if self.has(id, &["scroll"]) => *only,
            _ => id,
        };
        let is_free = |column: Id| {
            let children = self.dom.children(column).iter();
            let mut heights = children.clone().flat_map(|child| {
                ["height", "min-height", "max-height"].map(|name| self.said(*child, name))
            });
            self.has(column, &["C"])
                && self.starts(column)
                && !children
                    .clone()
                    .any(|child| self.has(*child, &["fy", "fl", "s"]))
                && !heights.any(|said| said.iter().any(|value| value.contains('%')))
        };
        let inside = self.dom.children(id).iter();
        let mut columns =
            inside.filter(|child| matches!(self.dom.what(**child), What::Element { .. }));
        self.has(id, &["Sy"])
            && if self.has(id, &["C"]) {
                is_free(id)
            } else {
                columns.all(|column| is_free(*column))
            }
            // What sticks to the lower edge.
            && !self.dom.inside(id).into_iter().any(|id| self.has(id, &["kb"]))
    }

    /// Whether the first child is at the top, however much room is left.
    fn starts(&self, id: Id) -> bool {
        let is_top = |value: &str| matches!(value, "start" | "flex-start" | "normal");
        let mut said = self.said(id, "justify-content").into_iter();
        said.all(|value| is_top(&value))
    }

    /// Whether the size of an element along an axis is the same whatever is in it.
    fn is_fixed(&self, id: Id, axis: Axis) -> bool {
        if id == self.body {
            return true;
        }
        let Some(parent) = self.dom.parent(id) else {
            return false;
        };
        let (own, limit) = match axis {
            Axis::X => ("width", "min-width"),
            Axis::Y => ("height", "min-height"),
        };
        let said = self.said(id, own);
        if !said.is_empty() {
            return said.iter().all(|value| is_length(value));
        }
        let lines = self.said(id, "max-height");
        if axis == Axis::Y && self.has(id, &["tx"]) && !lines.is_empty() {
            // A text is never without a line, not even an empty one.
            return lines.iter().all(|value| value == "1lh");
        }
        if self.has(id, &["L", "hx", "wr", "w", "flow"]) && axis == Axis::X
            || self.has(id, &["L", "hy", "h", "Y", "Z", "ratio", "pic"]) && axis == Axis::Y
        {
            return false;
        }
        let around = self.is_fixed(parent, axis);
        // What scrolls, and the element around it.
        if self.has(parent, &["scroll"]) {
            return around && self.has(id, &["Sx", "Sy", "Sb"]);
        }
        // The text in what cuts it.
        if self.has(parent, &["cut"]) && self.has(id, &["ell"]) {
            let has_lines = !self.said(id, "-webkit-line-clamp").is_empty();
            return if axis == Axis::X { around } else { !has_lines };
        }
        let is_stretched = |parent_is: &str| {
            self.said(parent, parent_is)
                .iter()
                .all(|value| matches!(value.as_str(), "stretch" | "normal"))
                && self
                    .said(id, parent_is.replace("items", "self").as_str())
                    .is_empty()
                && !self.has(parent, &["al"])
                && !self.has(id, &["as"])
        };
        // Along a row or column, contents that aren't cut need their room.
        let has_floor = || {
            let said = self.said(id, limit);
            !self.has(id, &["s"]) && (said.is_empty() || !said.iter().all(|value| is_length(value)))
        };
        let fills = match axis {
            Axis::X => self.has(id, &["fx", "fl"]),
            Axis::Y => self.has(id, &["fy", "fl"]),
        };
        around
            && if self.has(parent, &["R"]) {
                match axis {
                    Axis::X => fills && self.said(id, limit).iter().any(|value| is_length(value)),
                    Axis::Y => self.has(id, &["fy", "st"]) && !self.has(parent, &["flow", "bl"]),
                }
            } else if self.has(parent, &["C"]) {
                match axis {
                    Axis::X => fills || is_stretched("align-items"),
                    Axis::Y => fills && !has_floor(),
                }
            } else if self.has(parent, &["box"]) {
                fills || axis == Axis::X && is_stretched("justify-items")
            } else {
                self.has(parent, &["Sx"]) && self.has(id, &["X"]) && axis == Axis::Y
            }
    }

    fn has(&self, id: Id, any: &[&str]) -> bool {
        if id == self.body {
            // The page gives it this one, not the script.
            return any.contains(&WINDOW_CLASS);
        }
        let classes = self.dom.classes(id);
        any.iter().any(|name| classes.iter().any(|own| own == name))
    }

    /// What the program says about a property of an element.
    fn said(&self, id: Id, name: &str) -> Vec<String> {
        let own = self.dom.style(id, name);
        let mut all: Vec<String> = (!own.is_empty()).then_some(own).into_iter().collect();
        for class in self.dom.classes(id) {
            let rules = self.rules.0.get(&class).into_iter().flatten();
            all.extend(
                rules
                    .filter(|(own, _)| own == name)
                    .map(|(_, value)| value.clone()),
            );
        }
        all
    }

    fn shows_something(&self) -> bool {
        let is_hidden = |id: Id| self.dom.around(id).any(|id| self.hidden.contains(&id));
        self.dom.inside(self.body).into_iter().any(|id| {
            let is_something = match self.dom.what(id) {
                What::Text(text) => !text.trim().is_empty(),
                What::Element { name, .. } => {
                    matches!(
                        name.as_str(),
                        "img" | "svg" | "canvas" | "input" | "textarea"
                    )
                }
                _ => false,
            };
            is_something && self.dom.is_written(id) && !is_hidden(id)
        })
    }
}

/// Whether a size has nothing to do with what is in the element or around it.
fn is_length(value: &str) -> bool {
    let value = value.trim_end_matches("!important").trim_end();
    value.starts_with(|c: char| c.is_ascii_digit() || c == '.')
        && value.ends_with(|c: char| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::super::html;
    use super::*;

    /// The texts that are still seen when the one that begins with `?` isn't known.
    fn shown(html: &str, css: &str) -> Vec<String> {
        let mut dom = Dom::default();
        let body = dom.element("body", true);
        html::read(&mut dom, body, html).expect("HTML");
        let texts = dom
            .inside(body)
            .into_iter()
            .filter(|id| matches!(dom.what(*id), What::Text(_)));
        let texts: Vec<Id> = texts.collect();
        let holes: Vec<Hole> = (texts.iter())
            .filter(|id| dom.text(**id).starts_with('?'))
            .map(|id| Hole {
                node: *id,
                part: Part::Size,
                what: "the time",
                at: Vec::new(),
            })
            .collect();
        let hidden = around(&dom, body, &holes, css).unwrap_or_else(|| vec![body]);
        let is_shown = |id: &&Id| !dom.around(**id).any(|id| hidden.contains(&id));
        texts
            .iter()
            .filter(is_shown)
            .map(|id| dom.text(*id))
            .collect()
    }

    #[test]
    fn only_what_can_move_is_hidden() {
        let css = "@layer{.m{margin:0}.C>.fx{width:100%}}.wide{width:80px;height:20px}\
                   .part{width:50%}.middle{justify-content:center}.line{max-height:1lh;overflow:clip}";
        let same: [(&str, &[&str]); 15] = [
            // What comes after it moves, and what stands before it doesn't.
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">a</p><p class=\"m tx\">?</p><p class=\"m tx\">b</p></main>",
                &["a"],
            ),
            (
                "<main class=\"m C fx fy middle\"><p class=\"m tx\">a</p><p class=\"m tx\">?</p></main>",
                &[],
            ),
            // One line has its height already.
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">a</p><p class=\"m tx cut\"><span class=ell>?</span></p><p class=\"m tx\">b</p></main>",
                &["a", "b"],
            ),
            (
                "<main class=\"m C fx fy\"><p class=\"m tx line\">?</p><p class=\"m tx\">b</p></main>",
                &["b"],
            ),
            // What fills a box begins at its top, however high it gets.
            (
                "<main class=\"m B box fx fy\"><div class=\"m C fx fy\"><p class=\"m tx\">a</p><p class=\"m tx\">?</p></div><p class=\"m tx\">b</p></main>",
                &["a"],
            ),
            // A row puts all of its views in the middle.
            (
                "<main class=\"m C fx fy\"><div class=\"m R\"><p class=\"m tx\">a</p><p class=\"m tx\">?</p></div><p class=\"m tx\">b</p></main>",
                &[],
            ),
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">c</p><div class=\"m R\"><p class=\"m tx\">a</p><div class=\"m B box wide\"><p class=\"m tx\">?</p></div></div><p class=\"m tx\">b</p></main>",
                &["c", "a", "b"],
            ),
            // Half of something that isn't known isn't either.
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">c</p><div class=\"m R\"><div class=\"m B box part\"><p class=\"m tx\">?</p></div></div><p class=\"m tx\">b</p></main>",
                &["c"],
            ),
            // What scrolls has its size from what is around it, but a bar can appear in it.
            (
                "<main class=\"m C fx fy s\"><p class=\"m tx\">a</p><div class=\"m scroll fl s\"><div class=\"C Sy\"><div class=\"m C Y\"><p class=\"m tx\">b</p><p class=\"m tx\">?</p></div></div></div><p class=\"m tx\">c</p></main>",
                &["a", "c"],
            ),
            // One that is above it and takes what is left gets lower, and what is in it stays.
            (
                "<main class=\"m C fx fy s\"><p class=\"m tx\">a</p><div class=\"m Sy fl s\"><div class=\"m C Y\"><p class=\"m tx\">b</p></div></div><p class=\"m tx\">c</p><p class=\"m tx\">?</p></main>",
                &["a", "b"],
            ),
            (
                "<main class=\"m C fx fy s\"><p class=\"m tx\">a</p><p class=\"m tx\">?</p><div class=\"m Sy fl s\"><div class=\"m C Y\"><p class=\"m tx\">b</p></div></div></main>",
                &["a"],
            ),
            (
                "<main class=\"m C fx fy s\"><p class=\"m tx\">a</p><div class=\"m scroll fl s\"><div class=\"C Sy middle\"><p class=\"m tx\">b</p></div></div><p class=\"m tx\">?</p></main>",
                &[],
            ),
            (
                "<main class=\"m C fx fy s\"><p class=\"m tx\">a</p><div class=\"m Sy fl s\"><div class=\"m C Y fy\"><p class=\"m tx\">b</p><p class=\"m tx fy\">c</p></div></div><p class=\"m tx\">?</p></main>",
                &[],
            ),
            // Any other view above it that takes what is left gets smaller.
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">a</p><p class=\"m tx fy\">b</p><p class=\"m tx\">?</p></main>",
                &[],
            ),
            (
                "<main class=\"m C fx fy\"><p class=\"m tx\">?</p></main>",
                &[],
            ),
        ];
        for (html, wanted) in same {
            assert_eq!(shown(html, css), wanted, "{html}");
        }
    }
}
