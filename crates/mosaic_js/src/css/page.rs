//! A page that never changes, without a program: for tests, and for pictures of single components.

use std::fmt::Write;

use mosaic_abi::{NodeKind, PropId};
use mosaic_ir::builder::Builder;
use mosaic_ir::style::{Style, StyleValue};
use mosaic_ir::{CompId, Const, ExprKind, Sides};

use super::{Count, Css, Meaning, Options, ViewCss, ViewId};

/// A view with everything in it.
#[derive(Clone, Debug)]
pub struct Static {
    /// Its kind.
    pub kind: NodeKind,
    /// Its values, and rules for conditions that a browser can check.
    pub style: Style,
    /// Attributes for the outermost element, as they are in HTML.
    pub attributes: String,
    /// HTML in the element that children are in, in front of them. For an image, icon, canvas or field these are attributes of that element, and for a
    /// field with several lines its text.
    pub content: String,
    /// The views in it.
    pub children: Vec<Self>,
    /// If it is the root of a component: which of its own sizes that uses.
    pub uses_size: Sides,
}

impl Static {
    /// An empty view.
    pub const fn new(kind: NodeKind, style: Style) -> Self {
        Self {
            kind,
            style,
            attributes: String::new(),
            content: String::new(),
            children: Vec::new(),
            uses_size: Sides {
                width: false,
                height: false,
            },
        }
    }

    /// Whether it is a field with several lines.
    fn has_lines(&self) -> bool {
        let is_set = |value: &StyleValue| match value {
            StyleValue::Const(constant) => {
                matches!(constant.expr().kind, ExprKind::Const(Const::Bool(true)))
            }
            _ => false,
        };
        let mut base = self.style.base.iter();
        self.kind == NodeKind::TextInput
            && base.any(|(prop, value)| *prop == PropId::Multiline && is_set(value))
    }
}

/// The style sheet, and the HTML of each of the views, which are placed in the window independently.
pub fn page(roots: &[Static], options: Options<'_>) -> (String, Vec<String>) {
    let mut builder = Builder::default();
    let comps = [(true, false), (false, true), (true, true)].map(|(width, height)| {
        let sides = Sides { width, height };
        let comp = builder.component("Sized");
        builder.program.comps[comp].uses_size = Some(sides);
        (sides, comp)
    });
    let program = builder.program;
    let mut css = Css::new(&program, options);
    let mut ids = Vec::new();
    for root in roots {
        let id = add(&mut css, root, &comps, &mut ids);
        css.put_in_window(id);
    }
    let sheet = css.finish();
    let mut ids = ids.into_iter();
    let write_one = |root: &Static| {
        let mut html = String::new();
        write(root, &sheet.views, &mut ids, &mut html);
        html
    };
    let pages = roots.iter().map(write_one).collect();
    (sheet.text, pages)
}

/// Adds a view and what is in it. The numbers are in the order in which the elements are written.
fn add(
    css: &mut Css<'_>,
    node: &Static,
    comps: &[(Sides, CompId)],
    ids: &mut Vec<ViewId>,
) -> ViewId {
    let name = format!("{:?}", node.kind);
    let id = css.view(
        node.kind,
        (&node.style, &[]),
        None,
        Meaning::default(),
        &name,
    );
    ids.push(id);
    if let Some((_, comp)) = comps.iter().find(|(sides, _)| *sides == node.uses_size) {
        css.root(*comp, id);
    }
    for child in &node.children {
        let child = add(css, child, comps, ids);
        css.put(id, child, Count::One);
    }
    id
}

fn write(
    node: &Static,
    views: &mosaic_base::IndexVec<ViewId, ViewCss>,
    ids: &mut dyn Iterator<Item = ViewId>,
    out: &mut String,
) {
    let Some(view) = ids.next().map(|id| &views[id]) else {
        return;
    };
    if let Some(classes) = &view.around {
        let _ = write!(out, "<div class=\"{classes}\">");
    }
    let mut names = view.form.elements(node.kind).to_vec();
    let last = names.len() - 1;
    if node.has_lines() {
        names[last] = "textarea rows=1";
    }
    let is_empty = matches!(names[last], "img" | "input" | "svg" | "canvas");
    for (i, (name, classes)) in names.iter().zip(&view.classes).enumerate() {
        let _ = write!(out, "<{name}");
        if !classes.is_empty() {
            let _ = write!(out, " class=\"{classes}\"");
        }
        if i == 0 && !node.attributes.is_empty() {
            let _ = write!(out, " {}", node.attributes);
        }
        if i == last && is_empty && !node.content.is_empty() {
            let _ = write!(out, " {}", node.content);
        }
        out.push('>');
        if i == 0 && view.has_gradient {
            out.push_str("<i class=g></i>");
        }
    }
    if !is_empty {
        out.push_str(&node.content);
    }
    for child in &node.children {
        write(child, views, ids, out);
    }
    for name in names
        .iter()
        .rev()
        .filter(|name| !matches!(**name, "img" | "input"))
    {
        let name = name.split(' ').next().unwrap_or(name);
        let _ = write!(out, "</{name}>");
    }
    if view.around.is_some() {
        out.push_str("</div>");
    }
}
