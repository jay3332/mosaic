//! What the browser has besides the language: the document, its nodes, and whatever tells about the visitor.

use std::collections::HashSet;
use std::rc::Rc;

use mosaic_abi::Address;
use mosaic_base::Symbol;

use super::dom::{Id, What};
use super::run::{Browser, Result, Stop, asks, error, type_error};
use super::value::{Kind, Obj, Slot, V};
use super::{html, visitor};
use crate::site::address;

/// Properties of elements that are attributes with another name.
const ATTRIBUTES: &[(&str, &str)] = &[
    ("className", "class"),
    ("htmlFor", "for"),
    ("tabIndex", "tabindex"),
    ("inputMode", "inputmode"),
    ("enterKeyHint", "enterkeyhint"),
    ("contentEditable", "contenteditable"),
    ("crossOrigin", "crossorigin"),
    ("srcObject", "src"),
];

/// Properties of elements that are attributes with the same name.
const SAME: &[&str] = &[
    "id",
    "title",
    "href",
    "src",
    "alt",
    "type",
    "name",
    "role",
    "placeholder",
    "target",
    "rel",
    "lang",
    "dir",
    "autocomplete",
    "loading",
    "decoding",
    "draggable",
    "spellcheck",
    "popover",
    "width",
    "height",
    "download",
];

/// Properties that are there or not.
const FLAGS: &[(&str, &str)] = &[
    ("hidden", "hidden"),
    ("disabled", "disabled"),
    ("readOnly", "readonly"),
    ("multiple", "multiple"),
    ("required", "required"),
    ("inert", "inert"),
    ("open", "open"),
    ("autofocus", "autofocus"),
];

/// `tab_size` for `tabSize`
fn dashed(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    // `webkitTransform`, but not `width`
    let is_prefixed = ["webkit-", "moz-"]
        .iter()
        .any(|prefix| out.starts_with(prefix));
    if is_prefixed { format!("-{out}") } else { out }
}

/// The attribute for a name in `dataset`.
pub(super) fn data_name(name: &str) -> String {
    format!("data-{}", dashed(name))
}

/// The attribute for `ariaLabel` and the like.
fn aria_name(name: &str) -> Option<String> {
    let rest = name
        .strip_prefix("aria")
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()));
    rest.map(|rest| format!("aria-{}", rest.to_ascii_lowercase()))
}

impl<'a> Browser<'a> {
    /// The object of a node, which is always the same.
    pub fn node(&self, id: Id) -> V<'a> {
        let mut nodes = self.nodes.borrow_mut();
        nodes
            .entry(id)
            .or_insert_with(|| V::object(Kind::Node(id)))
            .clone()
    }

    fn node_or_null(&self, id: Option<Id>) -> V<'a> {
        id.map_or(V::Null, |id| self.node(id))
    }

    fn is_in_page(&self, id: Id) -> bool {
        self.dom.borrow().around(id).any(|id| id == self.root)
    }

    pub fn node_get(&self, id: Id, of: &V<'a>, name: Symbol) -> Result<'a> {
        let text = name.as_str();
        let dom = self.dom.borrow();
        let is_element = |id: &Id| dom.name(*id).is_some();
        let elements = || dom.children(id).iter().copied().filter(is_element);
        let nodes = |ids: Vec<Id>| V::list(ids.into_iter().map(|id| self.node(id)).collect());
        let is_field = matches!(dom.name(id), Some("input" | "textarea" | "select"));
        Ok(match text {
            "parentNode" | "parentElement" => self.node_or_null(dom.parent(id)),
            "firstChild" => self.node_or_null(dom.children(id).first().copied()),
            "lastChild" => self.node_or_null(dom.children(id).last().copied()),
            "nextSibling" => self.node_or_null(dom.sibling(id, 1)),
            "previousSibling" => self.node_or_null(dom.sibling(id, -1)),
            "childNodes" => nodes(dom.children(id).to_vec()),
            "children" => nodes(elements().collect()),
            "firstElementChild" => self.node_or_null(elements().next()),
            "lastElementChild" => self.node_or_null(elements().next_back()),
            "childElementCount" => V::int(elements().count()),
            "isConnected" => V::Bool(self.is_in_page(id)),
            "nodeType" => V::Num(match dom.what(id) {
                What::Element { .. } => 1.0,
                What::Text(_) => 3.0,
                What::Comment(_) => 8.0,
                What::Fragment => 11.0,
            }),
            "localName" => dom.name(id).map_or(V::Undefined, V::str),
            "data" | "textContent" | "nodeValue" => V::str(dom.text(id)),
            "style" => V::object(Kind::Style(id)),
            "classList" => V::object(Kind::Classes(id)),
            "dataset" => V::object(Kind::Data(id)),
            // The contents of a `<template>` are its children here.
            "content" if dom.name(id) == Some("template") => of.clone(),
            "value" if is_field => V::str(dom.attribute(id, "value").unwrap_or_default()),
            "checked" if is_field => V::Bool(dom.attribute(id, "checked").is_some()),
            "indeterminate" => V::Bool(false),
            // Nobody has scrolled yet, or put a caret there.
            "scrollTop" | "scrollLeft" => V::Num(0.0),
            "selectionStart" | "selectionEnd" if is_field => V::Num(0.0),
            _ if text.starts_with(['_', '$']) => V::Undefined,
            _ => {
                if let Some((_, attribute)) = FLAGS.iter().find(|(own, _)| *own == text) {
                    return Ok(V::Bool(dom.attribute(id, attribute).is_some()));
                }
                let attribute = ATTRIBUTES.iter().find(|(own, _)| *own == text);
                let attribute = attribute.map(|(_, attribute)| *attribute);
                if let Some(aria) = aria_name(text) {
                    return Ok(dom.attribute(id, &aria).map_or(V::Null, V::str));
                }
                let attribute = attribute.or_else(|| SAME.iter().copied().find(|own| *own == text));
                match attribute {
                    Some("role") => dom.attribute(id, "role").map_or(V::Null, V::str),
                    Some("tabindex") => {
                        let given = dom.attribute(id, "tabindex");
                        let usual = matches!(dom.name(id), Some("button" | "input" | "textarea"))
                            || dom.name(id) == Some("a") && dom.attribute(id, "href").is_some();
                        let usual = if usual { 0.0 } else { -1.0 };
                        V::Num(given.map_or(usual, |text| text.parse().unwrap_or(usual)))
                    }
                    Some(attribute) => V::str(dom.attribute(id, attribute).unwrap_or_default()),
                    None if METHODS.contains(&text) => V::object(Kind::Method(of.clone(), name)),
                    None => return asks(format!("`{text}` of a node")),
                }
            }
        })
    }

    pub fn node_set(
        &self,
        id: Id,
        own: &Rc<Obj<'a>>,
        name: Symbol,
        value: V<'a>,
    ) -> Result<'a, ()> {
        let text = name.as_str();
        if text.starts_with(['_', '$']) {
            own.props.borrow_mut().set(name, Slot::Value(value));
            return Ok(());
        }
        if text.starts_with("on") {
            self.waits_for(&format!("`{text}`"));
            return Ok(());
        }
        let is_nothing = value.is_nothing();
        let value = if value.is_secret() {
            self.seen(&value)?
        } else {
            value
        };
        if text == "innerHTML" {
            let html = self.text(&value)?;
            let mut dom = self.dom.borrow_mut();
            dom.clear(id);
            return match html::read(&mut dom, id, &html) {
                Some(()) => Ok(()),
                None => asks("HTML that it can't read"),
            };
        }
        if matches!(text, "data" | "textContent" | "nodeValue") {
            let new = if is_nothing {
                "".into()
            } else {
                self.text(&value)?
            };
            self.dom.borrow_mut().set_text(id, &new);
            return Ok(());
        }
        let mut dom = self.dom.borrow_mut();
        let flag = FLAGS.iter().find(|(own, _)| *own == text);
        let flag = flag.map(|(_, attribute)| *attribute);
        if let Some(attribute) = flag.or((text == "checked").then_some("checked")) {
            dom.set_attribute(id, attribute, self.is_true(&value)?.then_some(""));
            return Ok(());
        }
        if let Some(aria) = aria_name(text) {
            let new = if is_nothing {
                None
            } else {
                Some(self.text(&value)?)
            };
            dom.set_attribute(id, &aria, new.as_deref());
            return Ok(());
        }
        let attribute = ATTRIBUTES.iter().find(|(own, _)| *own == text);
        let attribute = attribute.map(|(_, attribute)| *attribute);
        match attribute.or_else(|| SAME.iter().copied().find(|own| *own == text)) {
            Some("role") if is_nothing => dom.set_attribute(id, "role", None),
            Some(attribute) => {
                let new = self.text(&value)?;
                dom.set_attribute(id, attribute, Some(&new));
            }
            None if text == "value" => {
                let new = self.text(&value)?;
                if dom.name(id) == Some("textarea") {
                    dom.set_text(id, &new);
                }
                dom.set_attribute(id, "value", Some(&new));
            }
            None if matches!(text, "indeterminate" | "scrollTop" | "scrollLeft") => {
                self.waits_for(&format!("`{text}`"));
            }
            None => return asks(format!("to set `{text}` of a node")),
        }
        Ok(())
    }

    fn node_of(&self, v: &V<'a>) -> Option<Id> {
        match v.kind() {
            Some(Kind::Node(id)) => Some(*id),
            _ => None,
        }
    }

    pub fn node_method(&self, id: Id, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first().cloned().unwrap_or(V::Undefined);
        if let ("setAttribute" | "toggleAttribute", V::Str(_)) = (name, &first)
            && self.leaves(id, "data", name, &args[1..])
        {
            return Ok(V::Undefined);
        }
        let text = |i: usize| self.text(args.get(i).unwrap_or(&V::Undefined));
        // Nodes, or texts that become some.
        let nodes = |args: &[V<'a>]| -> Result<'a, Vec<Id>> {
            let one = |arg: &V<'a>| match self.node_of(arg) {
                Some(id) => Ok(id),
                None => {
                    let text = self.text(arg)?.to_string();
                    Ok(self.dom.borrow_mut().add(What::Text(text), true))
                }
            };
            args.iter().map(one).collect()
        };
        Ok(match name {
            "insertBefore" | "moveBefore" | "appendChild" => {
                let (Some(node), before) = (self.node_of(&first), args.get(1)) else {
                    return type_error("this is no node");
                };
                let before = before.and_then(|before| self.node_of(before));
                self.dom.borrow_mut().insert(id, node, before);
                first
            }
            // What `findAdopted` in block.js asks for.
            "querySelectorAll" if *text(0)? == *"[_]" => {
                let dom = self.dom.borrow();
                let marked = (dom.inside(id).into_iter())
                    .filter(|id| dom.attribute(*id, "_").is_some())
                    .map(|id| self.node(id));
                V::list(marked.collect())
            }
            "insertAdjacentHTML" if *text(0)? == *"beforeend" => {
                let html = text(1)?;
                let mut dom = self.dom.borrow_mut();
                let before = dom.children(id).len();
                if html::read(&mut dom, id, &html).is_none() {
                    return asks("HTML that isn't written as this compiler does");
                }
                // The program makes it again.
                let added = dom.children(id)[before..].to_vec();
                for child in added {
                    dom.leave_out(child);
                }
                V::Undefined
            }
            "append" | "prepend" | "replaceChildren" => {
                let nodes = nodes(args)?;
                let mut dom = self.dom.borrow_mut();
                if name == "replaceChildren" {
                    dom.clear(id);
                }
                let before = dom
                    .children(id)
                    .first()
                    .copied()
                    .filter(|_| name == "prepend");
                for node in nodes {
                    dom.insert(id, node, before);
                }
                V::Undefined
            }
            "before" | "after" | "replaceWith" => {
                let nodes = nodes(args)?;
                let mut dom = self.dom.borrow_mut();
                let Some(parent) = dom.parent(id) else {
                    return Ok(V::Undefined);
                };
                let before = if name == "after" {
                    dom.sibling(id, 1)
                } else {
                    Some(id)
                };
                for node in nodes {
                    dom.insert(parent, node, before);
                }
                if name == "replaceWith" {
                    dom.remove(id);
                }
                V::Undefined
            }
            "remove" => {
                self.dom.borrow_mut().remove(id);
                V::Undefined
            }
            "cloneNode" => {
                let mut dom = self.dom.borrow_mut();
                if !self.is_true(&first)? {
                    return asks("a copy of a node without its contents");
                }
                let copy = dom.copy(id);
                let ends = match dom.children(copy) {
                    [first, .., last] if *dom.what(copy) == What::Fragment => (*first, *last),
                    _ => (copy, copy),
                };
                drop(dom);
                self.made.borrow_mut().push(ends);
                self.node(copy)
            }
            "contains" => {
                let inner = self.node_of(&first);
                V::Bool(inner.is_some_and(|inner| {
                    self.dom.borrow().around(inner).any(|around| around == id)
                }))
            }
            "setAttribute" => {
                let (name, value) = (text(0)?, text(1)?);
                self.dom.borrow_mut().set_attribute(id, &name, Some(&value));
                V::Undefined
            }
            "removeAttribute" => {
                self.dom.borrow_mut().set_attribute(id, &text(0)?, None);
                V::Undefined
            }
            "toggleAttribute" => {
                let name = text(0)?;
                let mut dom = self.dom.borrow_mut();
                let is_there = match args.get(1) {
                    Some(is_there) => self.is_true(is_there)?,
                    None => dom.attribute(id, &name).is_none(),
                };
                dom.set_attribute(id, &name, is_there.then_some(""));
                V::Bool(is_there)
            }
            "getAttribute" => {
                let found = self.dom.borrow().attribute(id, &text(0)?);
                found.map_or(V::Null, V::str)
            }
            "hasAttribute" => V::Bool(self.dom.borrow().attribute(id, &text(0)?).is_some()),
            "compareDocumentPosition" => {
                let other = self.node_of(&first);
                let all = self.dom.borrow().inside(self.root);
                let place = |id: Option<Id>| all.iter().position(|own| Some(*own) == id);
                let is_later = place(other) > place(Some(id));
                V::Num(if is_later { 4.0 } else { 2.0 })
            }
            "addEventListener" => {
                self.waits_for(&format!("`{}`", text(0)?));
                V::Undefined
            }
            _ => return asks(format!("`{name}` of a node")),
        })
    }

    // `style`, `classList` and `dataset`

    pub fn part_get(&self, of: &V<'a>, name: Symbol) -> Result<'a> {
        let (dom, text) = (self.dom.borrow(), name.as_str());
        Ok(match of.kind() {
            Some(Kind::Style(id)) if text == "cssText" => {
                V::str(dom.attribute(*id, "style").unwrap_or_default())
            }
            Some(Kind::Style(id)) if !METHODS.contains(&text) => {
                V::str(dom.style(*id, &dashed(text)))
            }
            Some(Kind::Data(id)) => {
                let found = dom.attribute(*id, &data_name(text));
                found.map_or(V::Undefined, V::str)
            }
            Some(Kind::Classes(id)) if text == "length" => V::int(dom.classes(*id).len()),
            _ => V::object(Kind::Method(of.clone(), name)),
        })
    }

    pub fn part_set(&self, of: &Rc<Obj<'a>>, name: Symbol, value: &V<'a>) -> Result<'a, ()> {
        let new = if matches!(value, V::Null) {
            "".into()
        } else {
            self.text(value)?
        };
        let (mut dom, text) = (self.dom.borrow_mut(), name.as_str());
        match &of.kind {
            Kind::Style(id) if text == "cssText" => dom.set_attribute(*id, "style", Some(&new)),
            Kind::Style(id) => dom.set_style(*id, &dashed(text), &new),
            Kind::Data(id) => dom.set_attribute(*id, &data_name(text), Some(&new)),
            _ => return asks("to set a part of a list of classes"),
        }
        Ok(())
    }

    pub fn part_method(&self, of: &Rc<Obj<'a>>, name: &str, args: &[V<'a>]) -> Result<'a> {
        if let Kind::Style(id) | Kind::Classes(id) = of.kind
            && self.leaves(id, "data", name, args)
        {
            return Ok(V::Undefined);
        }
        let mut texts = Vec::with_capacity(args.len());
        for arg in args {
            texts.push(match arg {
                V::Null => "".into(),
                other => self.text(other)?,
            });
        }
        let mut dom = self.dom.borrow_mut();
        Ok(match (&of.kind, name, &*texts) {
            (Kind::Style(id), "setProperty", [name, value]) => {
                dom.set_style(*id, name, value);
                V::Undefined
            }
            (Kind::Style(id), "removeProperty", [name]) => {
                dom.set_style(*id, name, "");
                V::Undefined
            }
            (Kind::Classes(id), "add" | "remove", names) => {
                for class in names {
                    dom.set_class(*id, class, name == "add");
                }
                V::Undefined
            }
            (Kind::Classes(id), "toggle", [class, ..]) => {
                let is_there = match args.get(1) {
                    Some(is_there) => self.is_true(is_there)?,
                    None => !dom.classes(*id).iter().any(|own| **own == **class),
                };
                dom.set_class(*id, class, is_there);
                V::Bool(is_there)
            }
            (Kind::Classes(id), "contains", [class]) => {
                V::Bool(dom.classes(*id).iter().any(|own| **own == **class))
            }
            _ => return asks(format!("`{name}` of a part of a node")),
        })
    }

    // Names of the browser

    pub fn global(&self, name: Symbol) -> Result<'a> {
        let text = name.as_str();
        match text {
            "undefined" => return Ok(V::Undefined),
            "NaN" => return Ok(V::Num(f64::NAN)),
            "Infinity" => return Ok(V::Num(f64::INFINITY)),
            "innerWidth" => return Ok(visitor::width()),
            "innerHeight" => return Ok(visitor::height()),
            _ if KNOWN.contains(&text) => {}
            _ => return asks(format!("`{text}`")),
        }
        let mut globals = self.globals.borrow_mut();
        let found = globals.entry(name);
        Ok(found
            .or_insert_with(|| V::object(Kind::Global(name)))
            .clone())
    }

    pub fn global_get(&self, global: Symbol, of: &V<'a>, name: Symbol) -> Result<'a> {
        let text = name.as_str();
        Ok(match (global.as_str(), text) {
            ("document", "body") => self.node(self.body),
            ("document", "documentElement") => self.node(self.root),
            ("document", "activeElement") => self.node(self.body),
            ("document", "hidden") => V::Bool(false),
            ("document", "fonts") => V::object(Kind::Watcher),
            ("location", "pathname") => V::str(&self.place),
            ("location", "search" | "hash") => V::str(""),
            ("history", "state") => V::Null,
            ("Math", "PI") => V::Num(std::f64::consts::PI),
            ("Math", "E") => V::Num(std::f64::consts::E),
            ("Math", "SQRT2") => V::Num(std::f64::consts::SQRT_2),
            ("Number", "MAX_SAFE_INTEGER") => V::Num(9_007_199_254_740_991.0),
            ("Number", "EPSILON") => V::Num(f64::EPSILON),
            ("navigator", _) => return self.navigator(text),
            ("Symbol", _) => return asks("`Symbol`"),
            (_, _) if text.starts_with(['_', '$']) => V::Undefined,
            ("document" | "location" | "history", _) if !METHODS.contains(&text) => {
                return asks(format!("`{global}.{text}`"));
            }
            _ => V::object(Kind::Method(of.clone(), name)),
        })
    }

    pub fn global_set(&self, global: Symbol, name: Symbol, value: &V<'a>) -> Result<'a, ()> {
        if (global.as_str(), name.as_str()) == ("document", "title") {
            *self.title.borrow_mut() = Some(self.text(value)?.to_string());
            return Ok(());
        }
        asks(format!("to set `{global}.{name}`"))
    }

    pub fn global_method(&self, global: &str, name: &str, args: Vec<V<'a>>) -> Result<'a> {
        let first = args.first().cloned().unwrap_or(V::Undefined);
        Ok(match (global, name) {
            ("document", "createElement") => {
                let name = self.text(&first)?;
                let id = self.dom.borrow_mut().element(&name, false);
                self.node(id)
            }
            ("document", "createTextNode" | "createComment") => {
                let text = self.text(&first)?.to_string();
                let what = if name == "createComment" {
                    What::Comment(text)
                } else {
                    What::Text(text)
                };
                let id = self.dom.borrow_mut().add(what, false);
                self.node(id)
            }
            // The contents of a `<template>`: the first use moves them out of it.
            ("document", "adoptNode") => {
                let Some(id) = self.node_of(&first) else {
                    return type_error("this is no node");
                };
                let mut dom = self.dom.borrow_mut();
                let fragment = dom.add(What::Fragment, true);
                for child in dom.children(id).to_vec() {
                    dom.insert(fragment, child, None);
                }
                drop(dom);
                self.node(fragment)
            }
            // Those that `marksIn` in block.js asks for.
            ("document", "evaluate") => {
                let into = args.get(1).and_then(|node| self.node_of(node));
                let dom = self.dom.borrow();
                let inside = into.map_or(Vec::new(), |into| dom.inside(into)).into_iter();
                let is_marked = |id: &Id| match dom.what(*id) {
                    What::Comment(text) => text.starts_with('_'),
                    _ => dom.attribute(*id, "_").is_some(),
                };
                let found: Vec<V<'a>> = inside.filter(is_marked).map(|id| self.node(id)).collect();
                let count = V::int(found.len());
                let list = V::list(found);
                if let V::Obj(o) = &list {
                    let item = V::object(Kind::Method(list.clone(), Symbol::new("at")));
                    let mut props = o.props.borrow_mut();
                    props.set(Symbol::new("snapshotLength"), Slot::Value(count));
                    props.set(Symbol::new("snapshotItem"), Slot::Value(item));
                }
                list
            }
            ("document" | "window", "addEventListener") => {
                let event = self.text(&first)?;
                if !self.is_for_some_views(&event, args.get(1))? {
                    self.waits_for(&format!("`{event}`"));
                }
                V::Undefined
            }
            ("history", _) => {
                self.moves.set(true);
                if let Some(address) = args.get(2) {
                    *self.went.borrow_mut() = Some(self.text(address)?.to_string());
                }
                V::Undefined
            }
            ("console", _) => V::Undefined,
            ("performance" | "Date", "now") => visitor::time(),
            ("localStorage", "getItem") => return self.stored(&self.text(&first)?),
            ("Promise", _) => {
                self.waits_for("something that takes time");
                V::object(Kind::Promise)
            }
            ("document", "getElementById") => {
                let id = self.text(&first)?;
                let dom = self.dom.borrow();
                let has_it = |node: &Id| dom.attribute(*node, "id").as_deref() == Some(&*id);
                self.node_or_null(dom.inside(self.root).into_iter().find(has_it))
            }
            ("document", _) => return asks(format!("`document.{name}`")),
            ("TextEncoder" | "TextDecoder" | "Intl.Segmenter", _) => {
                return self.tool_of_text(global, &first);
            }
            // It says only whether the runtime has to help, which changes no nodes.
            ("CSS", "supports") => V::Bool(true),
            _ => return self.standard(global, name, &args),
        })
    }

    /// Whether a listener is one of those that only click or scroll views. They wait for nothing if there is no such view: see
    /// [`Self::hears_clicks`] and [`Self::scrolls_with_keys`].
    fn is_for_some_views(&self, event: &str, listener: Option<&V<'a>>) -> Result<'a, bool> {
        let usual: &[&str] = match event {
            "click" => &["onClick"],
            "keydown" => &["onRepeat", "onScrollKey", "stopSideways"],
            "readystatechange" => &["stopSideways"],
            "mousedown" => &["onPressed"],
            _ => &[],
        };
        let Some(listener) = listener else {
            return Ok(false);
        };
        for var in usual.iter().filter_map(|name| self.runtime(name)) {
            if self.item(var)?.is(listener) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the page has a view that keys scroll although nobody has used it. In one that only goes sideways, such as the one around a wide
    /// table, that is left to the browser: it can have the focus there, see [`super::stops`].
    pub fn scrolls_with_keys(&self) -> bool {
        let dom = self.dom.borrow();
        let mut inside = dom.inside(self.body).into_iter();
        inside.any(|id| {
            let classes = dom.attribute(id, "class");
            classes.is_some_and(|classes| classes.split(' ').any(|class| class == "Sy"))
        })
    }

    /// Whether the script has a say when something in the page is clicked: a view listens to it, or a link isn't followed as the browser would do it.
    /// The router has one too, for links that lead to places in the program: that sets [`Self::moves`], and those places are in the result.
    pub fn hears_clicks(&self) -> std::result::Result<Vec<String>, &'static str> {
        let has = |id: Id, name: &str| match self.nodes.borrow().get(&id) {
            Some(V::Obj(own)) => own.props.borrow().get(Symbol::new(name)).is_some(),
            _ => false,
        };
        let dom = self.dom.borrow();
        let mut places = Vec::new();
        for id in dom.inside(self.body) {
            if has(id, "_click") {
                return Err("a click");
            }
            let Some(href) = dom.attribute(id, "href") else {
                continue;
            };
            if dom.name(id) != Some("a") {
                return Err("a link with controls in it");
            }
            let is_disabled =
                |id: Id| dom.attribute(id, "aria-disabled").as_deref() == Some("true");
            if dom.around(id).any(is_disabled) {
                return Err("a link that is disabled");
            }
            // Addresses that are only known now can lead out of the program, and then the browser follows them.
            if has(id, "_go") && !Address::is_outside(&href) {
                self.moves.set(true);
                places.push(href);
            }
        }
        Ok(places)
    }

    /// What the views in the page have in an attribute, each once, in their order.
    pub fn values_of(&self, attribute: &str) -> Vec<String> {
        let dom = self.dom.borrow();
        let inside = dom.inside(self.body).into_iter();
        let mut seen = HashSet::new();
        inside
            .filter_map(|id| dom.attribute(id, attribute))
            .filter(|value| seen.insert(value.clone()))
            .collect()
    }

    pub fn global_call(&self, name: Symbol, args: Vec<V<'a>>) -> Result<'a> {
        match name.as_str() {
            "addEventListener" => {
                let event = self.text(args.first().unwrap_or(&V::Undefined))?;
                if &*event == "popstate" {
                    self.moves.set(true);
                } else {
                    self.waits_for(&format!("`{event}`"));
                }
                Ok(V::Undefined)
            }
            "setTimeout" | "setInterval" | "requestAnimationFrame" | "queueMicrotask" => {
                self.waits_for("something that happens later");
                Ok(V::Num(1.0))
            }
            "matchMedia" => {
                let query = self.text(args.first().unwrap_or(&V::Undefined))?;
                let found = V::object(Kind::Watcher);
                if let V::Obj(o) = &found {
                    let name = Symbol::new("matches");
                    o.props
                        .borrow_mut()
                        .set(name, Slot::Value(visitor::matches(&query)));
                }
                Ok(found)
            }
            "lookAround" => self.look_around(),
            "lookOut" => self.look_out(),
            "makeRuler" | "textSize" => self.measured(),
            "hearLaunches" => {
                self.waits_for("what the browser opens");
                Ok(V::Undefined)
            }
            "clearTimeout" | "clearInterval" | "cancelAnimationFrame" => Ok(V::Undefined),
            "encodeURIComponent" => {
                let text = self.text(args.first().unwrap_or(&V::Undefined))?;
                Ok(V::str(address::part(&text)))
            }
            "decodeURIComponent" => {
                let text = self.text(args.first().unwrap_or(&V::Undefined))?;
                match address::decoded(&text) {
                    Some(text) => Ok(V::str(text)),
                    None => Err(Stop::Throws(error("URIError", "URI malformed"))),
                }
            }
            "Error" | "TypeError" | "RangeError" => self.make(name, args),
            name => self.convert(name, &args),
        }
    }

    /// `new Map(…)`
    pub fn make(&self, name: Symbol, args: Vec<V<'a>>) -> Result<'a> {
        let made = match name.as_str() {
            "Map" | "WeakMap" => V::object(Kind::Map(Default::default())),
            "Set" | "WeakSet" => V::object(Kind::Set(Default::default())),
            "ResizeObserver" | "IntersectionObserver" | "MutationObserver" => {
                return Ok(V::object(Kind::Watcher));
            }
            "Array" => return self.convert("Array", &args),
            "TextEncoder" | "TextDecoder" | "Intl.Segmenter" => {
                return Ok(V::object(Kind::Global(name)));
            }
            "Uint8Array" => return self.make_bytes(&args),
            // It is told to stop only later.
            "AbortController" => return Ok(V::object(Kind::Promise)),
            "Date" => return self.not_known(visitor::DAY),
            "Uint32Array" => return asks("random numbers"),
            kind @ ("Error" | "TypeError" | "RangeError") => {
                let text = args.first().map(|text| self.text(text)).transpose()?;
                return Ok(error(kind, &text.unwrap_or_default()));
            }
            name => return asks(format!("`new {name}`")),
        };
        if let Some(items) = args.first().filter(|items| !items.is_nothing()) {
            for item in self.items(items)? {
                self.all_known(std::slice::from_ref(&item))?;
                match made.kind() {
                    Some(Kind::Map(table)) => {
                        let pair = self.items(&item)?;
                        self.all_known(pair.get(..1).unwrap_or_default())?;
                        let mut pair = pair.into_iter();
                        let mut next = || pair.next().unwrap_or(V::Undefined);
                        table.borrow_mut().set(next(), next());
                    }
                    Some(Kind::Set(table)) => table.borrow_mut().set(item.clone(), item),
                    _ => unreachable!("it was just made"),
                }
            }
        }
        Ok(made)
    }
}

/// Methods that can be taken from a node or the document without calling them.
const METHODS: &[&str] = &[
    "insertBefore",
    "moveBefore",
    "append",
    "appendChild",
    "remove",
    "replaceState",
    "pushState",
    "addEventListener",
    "createElement",
    "setProperty",
    "removeProperty",
    "setAttribute",
];

/// Names of the browser that say nothing about the visitor. All others end the first screen.
const KNOWN: &[&str] = &[
    "document",
    "location",
    "history",
    "console",
    "CSS",
    "Math",
    "Object",
    "Array",
    "Number",
    "String",
    "Boolean",
    "BigInt",
    "JSON",
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "isNaN",
    "isFinite",
    "parseFloat",
    "parseInt",
    "addEventListener",
    "setTimeout",
    "setInterval",
    "clearTimeout",
    "clearInterval",
    "requestAnimationFrame",
    "cancelAnimationFrame",
    "queueMicrotask",
    "navigator",
    "performance",
    "Date",
    "localStorage",
    "Promise",
    "Error",
    "TypeError",
    "RangeError",
    "SyntaxError",
    "Uint8Array",
    "matchMedia",
    "encodeURIComponent",
    "decodeURIComponent",
];
