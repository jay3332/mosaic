//! The HTML that a component or block is made of, and how its program finds the nodes that it needs.

use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

use crate::js::tree::{Binding, Let, StmtKind as Js};
use crate::js::{self, Stmt, Var, Vars};
use mosaic_base::Symbol;

/// A node of a template. It gets a variable when somebody asks for it.
#[derive(Clone, Default, Debug)]
pub(in crate::code) struct NodeRef(Rc<RefCell<Option<Var>>>);

impl NodeRef {
    /// The variable of the node.
    pub fn var(&self, vars: &mut Vars) -> Var {
        *self
            .0
            .borrow_mut()
            .get_or_insert_with(|| vars.add(Symbol::new("n")))
    }

    /// Says which variable has the node.
    pub fn set(&self, var: Var) {
        *self.0.borrow_mut() = Some(var);
    }

    fn get(&self) -> Option<Var> {
        *self.0.borrow()
    }

    pub fn is_named(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// Says that this is the same node as another one. If both have a variable already, gives the one that has to be replaced, and by which.
    pub fn is_same(&self, other: &Self) -> Option<(Var, Var)> {
        let (own, there) = (self.get(), other.get());
        match (own, there) {
            (Some(own), Some(there)) => return Some((own, there)),
            (Some(own), None) => *other.0.borrow_mut() = Some(own),
            _ => {}
        }
        None
    }
}

/// A part of a template.
#[derive(Debug)]
pub(in crate::code) enum Part {
    Element(Element),
    /// A text that never changes. Two of them never stand next to each other.
    Text(String),
    /// A text that the program sets.
    Live(NodeRef),
    /// What a place puts its blocks before.
    Marker(NodeRef),
    /// A place that puts its blocks before the node that follows it here.
    Spot(NodeRef),
    /// A component, which the program puts there: before the node that follows, which it gets here.
    Hole(Hole),
}

/// Where a component goes.
#[derive(Clone, Default, Debug)]
pub(in crate::code) struct Hole {
    /// The next node of the template. Without one, the component is the last in its element.
    pub before: Rc<RefCell<Option<NodeRef>>>,
    /// The element that it is in, if that belongs to the same template.
    pub parent: Option<NodeRef>,
    /// The variable of the component, and whether its root is always the same element.
    pub made: Option<(Var, bool)>,
}

impl Part {
    /// Whether the template has something for it.
    pub const fn is_node(&self) -> bool {
        !matches!(self, Self::Hole(_) | Self::Spot(_))
    }
}

#[derive(Debug, Default)]
pub(in crate::code) struct Element {
    pub node: NodeRef,
    pub name: &'static str,
    /// Names and values of attributes, in the order in which they are written.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Part>,
}

impl Element {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    /// Sets an attribute. A class is added to those that are there.
    pub fn set(&mut self, name: &str, value: &str) {
        match self.attrs.iter_mut().find(|(n, _)| n == name) {
            Some((_, old)) if name == "class" => {
                if old.split(' ').any(|class| class == value) {
                    return;
                }
                if !old.is_empty() && !value.is_empty() {
                    old.push(' ');
                }
                old.push_str(value);
            }
            Some((_, old)) => value.clone_into(old),
            None => self.attrs.push((name.to_owned(), value.to_owned())),
        }
    }
}

pub(crate) fn is_void(name: &str) -> bool {
    matches!(name, "img" | "input" | "br" | "hr")
}

/// Text in HTML.
pub(crate) fn escaped(text: &str, is_attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' if !is_attribute => out.push_str("&lt;"),
            '"' if is_attribute => out.push_str("&quot;"),
            // A line break is read as one, but `\r` isn't.
            '\r' => out.push_str("&#13;"),
            '\0' => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}

/// ` name="value"`, as short as possible.
pub(crate) fn attribute(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " {name}");
    if value.is_empty() {
        return;
    }
    let is_plain =
        |c: char| !matches!(c, ' ' | '"' | '\'' | '=' | '<' | '>' | '`' | '&') && !c.is_control();
    if value.chars().all(is_plain) && !value.ends_with('/') {
        let _ = write!(out, "={value}");
    } else {
        let _ = write!(out, "=\"{}\"", escaped(value, true));
    }
}

/// Writes parts as HTML.
pub(in crate::code) fn write(parts: &[Part], out: &mut String) {
    for part in parts {
        match part {
            Part::Element(e) => {
                let _ = write!(out, "<{}", e.name);
                for (name, value) in &e.attrs {
                    if name != "class" || !value.is_empty() {
                        attribute(out, name, value);
                    }
                }
                out.push('>');
                if !is_void(e.name) {
                    // The first line break in a text area is left out by the browser.
                    write(&e.children, out);
                    let _ = write!(out, "</{}>", e.name);
                }
            }
            Part::Text(text) => out.push_str(&escaped(text, false)),
            Part::Live(_) => out.push(' '),
            Part::Marker(_) => out.push_str("<!---->"),
            Part::Hole(_) | Part::Spot(_) => {}
        }
    }
}

/// Tells each component before which node it goes. A place that follows one has a marker anyway.
pub(in crate::code) fn settle_holes(parts: &[Part]) {
    let mut next: Option<NodeRef> = None;
    for part in parts.iter().rev() {
        match part {
            Part::Element(e) => {
                settle_holes(&e.children);
                next = Some(e.node.clone());
            }
            Part::Text(_) => {}
            Part::Live(node) | Part::Marker(node) | Part::Spot(node) => next = Some(node.clone()),
            Part::Hole(hole) => *hole.before.borrow_mut() = next.clone(),
        }
    }
}

/// Declares the variables of all nodes that somebody has asked for. `of` is what the parts are in. If the page can have the blocks and components already
/// that go between them, `node_at` is what finds the way there.
pub(in crate::code) fn find(
    parts: &[Part],
    of: &js::Expr,
    out: &mut Vec<(Var, js::Expr)>,
    vars: &mut Vars,
    node_at: Option<Var>,
) {
    let nodes: Vec<&Part> = parts.iter().filter(|part| part.is_node()).collect();
    // How many places and components there are before each node, and in all.
    let mut between = Vec::with_capacity(nodes.len());
    let mut open = 0;
    for part in parts {
        open += usize::from(matches!(
            part,
            Part::Hole(_) | Part::Spot(_) | Part::Marker(_)
        ));
        if part.is_node() {
            between.push(open);
        }
    }
    if node_at.is_none() {
        between.fill(0);
        open = 0;
    }
    let mut last: Option<(usize, js::Expr)> = None;
    for (i, part) in nodes.iter().enumerate() {
        let (node, inside) = match part {
            Part::Element(e) => (Some(&e.node), needed(&e.children)),
            Part::Live(node) | Part::Marker(node) => (Some(node), 0),
            Part::Text(_) | Part::Hole(_) | Part::Spot(_) => (None, 0),
        };
        let Some(node) = node else { continue };
        if !node.is_named() && inside == 0 {
            continue;
        }
        let step = |from: js::Expr, name: &str, times: usize| {
            (0..times).fold(from, |from, _| from.member(name))
        };
        let from_end = nodes.len() - 1 - i;
        // Only the shortest way is written down, as each can have thousands of steps.
        let from_start = (between[i] == 0).then_some(i + 1);
        let from_end = (between[i] == open).then_some(from_end + 1);
        let from_near = last.as_ref().filter(|(j, _)| between[i] == between[*j]);
        let from_near = from_near.map(|(j, near)| (i - j, near));
        let is_shorter = |cost: usize, than: Option<usize>| than.is_none_or(|than| cost < than);
        let shortest = [from_start, from_end].into_iter().flatten().min();
        let best = match (from_near, from_start, from_end) {
            (Some((steps, near)), ..) if is_shorter(steps, shortest) => {
                step(near.clone(), "nextSibling", steps)
            }
            (_, start, Some(end)) if is_shorter(end, start) => {
                step(of.clone().member("lastChild"), "previousSibling", end - 1)
            }
            (_, Some(start), _) => step(of.clone().member("firstChild"), "nextSibling", start - 1),
            _ => {
                let node_at = node_at.expect("otherwise there is always a way");
                let args = vec![of.clone(), js::Expr::int(i as i64)];
                js::Expr::call(node_at.into(), args, mosaic_base::Span::default())
            }
        };
        // What is needed several times is found once.
        if inside > 1 {
            node.var(vars);
        }
        let place = match node.get() {
            Some(var) => {
                out.push((var, best));
                last = Some((i, var.into()));
                var.into()
            }
            None => best,
        };
        if let Part::Element(e) = part {
            find(&e.children, &place, out, vars, node_at);
        }
    }
}

/// How many of these nodes are needed, or have something needed inside.
pub(in crate::code) fn needed(parts: &[Part]) -> usize {
    let one = |part: &Part| match part {
        Part::Element(e) => e.node.is_named() || needed(&e.children) > 0,
        Part::Live(node) | Part::Marker(node) => node.is_named(),
        Part::Text(_) | Part::Hole(_) | Part::Spot(_) => false,
    };
    parts.iter().filter(|part| one(part)).count()
}

/// `const a = …, b = …`
pub(in crate::code) fn declaration(found: Vec<(Var, js::Expr)>) -> Option<Stmt> {
    if found.is_empty() {
        return None;
    }
    let parts = found.into_iter();
    let parts = parts
        .map(|(var, value)| (Binding::Var(var), Some(value)))
        .collect();
    Some(Stmt::new(Js::Let(Let::Const, parts)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_are_short() {
        let mut out = String::new();
        attribute(&mut out, "class", "a");
        attribute(&mut out, "title", "a \"b\" & c");
        attribute(&mut out, "disabled", "");
        attribute(&mut out, "href", "/a/");
        assert_eq!(
            out,
            " class=a title=\"a &quot;b&quot; &amp; c\" disabled href=\"/a/\""
        );
    }
}
