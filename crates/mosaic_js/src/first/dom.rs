//! The nodes of a page: a small part of what browsers do, without any layout.

/// A node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Id(u32);

#[derive(Clone, Debug, PartialEq)]
pub(super) enum What {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        /// The declarations of `style`, in order.
        style: Vec<(String, String)>,
    },
    Text(String),
    Comment(String),
    Fragment,
}

#[derive(Debug)]
struct Node {
    what: What,
    parent: Option<Id>,
    children: Vec<Id>,
    /// It comes from HTML, and not from `createElement`.
    is_written: bool,
}

/// All nodes, also those that are in no page.
#[derive(Default, Debug)]
pub(super) struct Dom {
    nodes: Vec<Node>,
}

impl Dom {
    pub fn add(&mut self, what: What, is_written: bool) -> Id {
        self.nodes.push(Node {
            what,
            parent: None,
            children: Vec::new(),
            is_written,
        });
        Id(self.nodes.len() as u32 - 1)
    }

    pub fn element(&mut self, name: &str, is_written: bool) -> Id {
        let what = What::Element {
            name: name.to_owned(),
            attrs: Vec::new(),
            style: Vec::new(),
        };
        self.add(what, is_written)
    }

    fn node(&self, id: Id) -> &Node {
        &self.nodes[id.0 as usize]
    }

    fn node_mut(&mut self, id: Id) -> &mut Node {
        &mut self.nodes[id.0 as usize]
    }

    pub fn what(&self, id: Id) -> &What {
        &self.node(id).what
    }

    pub fn what_mut(&mut self, id: Id) -> &mut What {
        &mut self.node_mut(id).what
    }

    pub fn is_written(&self, id: Id) -> bool {
        self.node(id).is_written
    }

    /// Makes a node one of those that the program makes itself, as if by `createElement`.
    pub fn leave_out(&mut self, id: Id) {
        self.node_mut(id).is_written = false;
    }

    /// The name of an element.
    pub fn name(&self, id: Id) -> Option<&str> {
        match self.what(id) {
            What::Element { name, .. } => Some(name),
            _ => None,
        }
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.node(id).parent
    }

    pub fn children(&self, id: Id) -> &[Id] {
        &self.node(id).children
    }

    /// The node that is `by` places further in the same parent.
    pub fn sibling(&self, id: Id, by: isize) -> Option<Id> {
        let siblings = self.children(self.parent(id)?);
        let place = siblings.iter().position(|other| *other == id)?;
        siblings.get(place.checked_add_signed(by)?).copied()
    }

    /// Itself and what is around it, from the inside out.
    pub fn around(&self, id: Id) -> impl Iterator<Item = Id> {
        std::iter::successors(Some(id), |id| self.parent(*id))
    }

    /// Everything inside, in the order of the document.
    pub fn inside(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut next: Vec<Id> = self.children(id).iter().rev().copied().collect();
        while let Some(id) = next.pop() {
            out.push(id);
            next.extend(self.children(id).iter().rev());
        }
        out
    }

    pub fn remove(&mut self, id: Id) {
        if let Some(parent) = self.node_mut(id).parent.take() {
            self.node_mut(parent).children.retain(|other| *other != id);
        }
    }

    /// Puts a node before another one, or at the end. What is in a fragment moves out of it.
    pub fn insert(&mut self, parent: Id, id: Id, before: Option<Id>) {
        if *self.what(id) == What::Fragment {
            for child in std::mem::take(&mut self.node_mut(id).children) {
                self.node_mut(child).parent = None;
                self.insert(parent, child, before);
            }
            return;
        }
        if before == Some(id) {
            return;
        }
        self.remove(id);
        let place =
            before.and_then(|before| self.children(parent).iter().position(|c| *c == before));
        let place = place.unwrap_or(self.children(parent).len());
        self.node_mut(parent).children.insert(place, id);
        self.node_mut(id).parent = Some(parent);
    }

    pub fn clear(&mut self, id: Id) {
        for child in std::mem::take(&mut self.node_mut(id).children) {
            self.node_mut(child).parent = None;
        }
    }

    pub fn copy(&mut self, id: Id) -> Id {
        let (what, is_written) = (self.what(id).clone(), self.is_written(id));
        let copy = self.add(what, is_written);
        for i in 0..self.children(id).len() {
            let child = self.copy(self.children(id)[i]);
            self.insert(copy, child, None);
        }
        copy
    }

    /// `textContent`
    pub fn text(&self, id: Id) -> String {
        match self.what(id) {
            What::Text(text) | What::Comment(text) => text.clone(),
            _ => {
                let inside = self.inside(id).into_iter();
                let texts = inside.filter_map(|id| match self.what(id) {
                    What::Text(text) => Some(&**text),
                    _ => None,
                });
                texts.collect()
            }
        }
    }

    pub fn set_text(&mut self, id: Id, text: &str) {
        match self.what_mut(id) {
            What::Text(old) | What::Comment(old) => text.clone_into(old),
            _ => {
                self.clear(id);
                if !text.is_empty() {
                    let node = self.add(What::Text(text.to_owned()), true);
                    self.insert(id, node, None);
                }
            }
        }
    }

    pub fn attribute(&self, id: Id, name: &str) -> Option<String> {
        let What::Element { attrs, style, .. } = self.what(id) else {
            return None;
        };
        if name == "style" {
            return (!style.is_empty()).then(|| declarations(style));
        }
        let found = attrs.iter().find(|(own, _)| own == name);
        found.map(|(_, value)| value.clone())
    }

    pub fn set_attribute(&mut self, id: Id, name: &str, value: Option<&str>) {
        let What::Element { attrs, style, .. } = self.what_mut(id) else {
            return;
        };
        if name == "style" {
            *style = value.map(read_declarations).unwrap_or_default();
            return;
        }
        let place = attrs.iter().position(|(own, _)| own == name);
        match (place, value) {
            (Some(i), Some(value)) => value.clone_into(&mut attrs[i].1),
            (Some(i), None) => {
                attrs.remove(i);
            }
            (None, Some(value)) => attrs.push((name.to_owned(), value.to_owned())),
            (None, None) => {}
        }
    }

    pub fn style(&self, id: Id, name: &str) -> String {
        let What::Element { style, .. } = self.what(id) else {
            return String::new();
        };
        let found = style.iter().find(|(own, _)| own == name);
        found.map_or(String::new(), |(_, value)| value.clone())
    }

    pub fn set_style(&mut self, id: Id, name: &str, value: &str) {
        let What::Element { style, .. } = self.what_mut(id) else {
            return;
        };
        let place = style.iter().position(|(own, _)| own == name);
        match place {
            Some(i) if value.is_empty() => {
                style.remove(i);
            }
            Some(i) => value.clone_into(&mut style[i].1),
            None if value.is_empty() => {}
            None => style.push((name.to_owned(), value.to_owned())),
        }
    }

    pub fn classes(&self, id: Id) -> Vec<String> {
        let text = self.attribute(id, "class").unwrap_or_default();
        text.split_ascii_whitespace().map(str::to_owned).collect()
    }

    pub fn set_class(&mut self, id: Id, name: &str, is_there: bool) {
        let mut classes = self.classes(id);
        if classes.iter().any(|own| own == name) != is_there {
            if is_there {
                classes.push(name.to_owned());
            } else {
                classes.retain(|own| own != name);
            }
            self.set_attribute(id, "class", Some(&classes.join(" ")));
        }
    }
}

/// The text of `style`.
fn declarations(style: &[(String, String)]) -> String {
    let one = |(name, value): &(String, String)| format!("{name}:{value}");
    style.iter().map(one).collect::<Vec<_>>().join(";")
}

/// Reads the text of `style`. A `;` can be in brackets or a string.
fn read_declarations(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let (mut depth, mut quote, mut start) = (0, None, 0);
    let mut add = |part: &str| {
        if let Some((name, value)) = part.split_once(':') {
            out.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    };
    for (i, c) in text.char_indices() {
        match c {
            _ if quote.is_some() => {
                if quote == Some(c) {
                    quote = None;
                }
            }
            '"' | '\'' => quote = Some(c),
            '(' => depth += 1,
            ')' => depth -= 1,
            ';' if depth == 0 => {
                add(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    add(&text[start..]);
    out
}
