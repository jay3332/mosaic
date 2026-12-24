//! What the views of an example are called when a person reads about them, and where they are written.

use std::collections::HashMap;

use mosaic_base::Span;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Attr, BlockId, CompId, CompUse, Component, Node, Program};

use crate::answer::ViewBox;
use crate::prove::Prover;
use crate::scene::Names;

/// The views that a component has code for.
pub(crate) struct Places<'p> {
    comp: &'p Component,
    /// Where views and used components are written, by their name in paths.
    spans: HashMap<String, Span>,
}

struct Finder<'a> {
    names: &'a Names,
    prover: &'a Prover<'a>,
    spans: HashMap<String, Span>,
}

impl Visitor for Finder<'_> {
    fn node(&mut self, block: BlockId, node: &Node) {
        let name = self.names.of(node, node.kind.name());
        self.spans.insert(name, node.span);
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        let what = self.prover.program.comps[usage.comp].name;
        let name = self.names.of(usage, what.as_str());
        self.spans.insert(name, usage.span);
        read::walk_comp_use(self, usage);
    }
}

/// The parts of a step of a path: `Box#2[0][3]` is a `Box`, in the items 0 and 3 of two lists.
fn parts_of(step: &str) -> (&str, &str, Option<&str>) {
    let (name, items) = step.split_at(step.find('[').unwrap_or(step.len()));
    let kind = name.split('#').next().unwrap_or(name);
    // Views of a function have its name in front.
    let kind = match kind.rsplit('.').next().unwrap_or(kind) {
        // A string among views, which has no name since there is no call.
        "text" => "Text",
        kind => kind,
    };
    let last = items.rsplit('[').next().and_then(|i| i.strip_suffix(']'));
    (name, kind, last)
}

impl<'p> Places<'p> {
    pub(crate) fn new(prover: &Prover<'p>, comp: CompId) -> Self {
        let mut finder = Finder {
            names: prover.names(),
            prover,
            spans: HashMap::new(),
        };
        let comp = &prover.program.comps[comp];
        finder.component(comp);
        Self {
            comp,
            spans: finder.spans,
        }
    }

    /// Whether the code of a view is in the component, and not in another one that it uses.
    pub(crate) fn is_own(&self, view: &ViewBox) -> bool {
        let (own, at) = (self.comp.span, view.span);
        own.file == at.file && own.start <= at.start && at.end <= own.end
    }

    /// Where the component has the code for a view: for a view of another component, where that is used.
    pub(crate) fn span(&self, view: &ViewBox) -> Span {
        if self.is_own(view) {
            return view.span;
        }
        let first = view.path.split('/').next().unwrap_or_default();
        let (name, ..) = parts_of(first);
        self.spans.get(name).copied().unwrap_or(view.span)
    }

    /// `` `Text` ``, `` `Button` `` for the outermost view of one, or `` `Icon` in `Button` ``. Of the views of a list, with its number.
    pub(crate) fn noun(&self, boxes: &[ViewBox], view: &ViewBox) -> String {
        let mut steps = view.path.split('/');
        let first = steps.next().unwrap_or_default();
        let last = steps.next_back();
        let (_, kind, item) = parts_of(last.unwrap_or(first));
        let number = |item: Option<&str>| {
            let item = item.and_then(|item| item.parse::<u64>().ok());
            item.map_or(String::new(), |item| format!(" number {}", item + 1))
        };
        if last.is_none() || self.is_own(view) {
            return format!("`{kind}`{}", number(item));
        }
        let (_, user, used_item) = parts_of(first);
        let around = view.parent.map(|parent| &boxes[parent]);
        let is_outermost = around.is_none_or(|around| {
            self.is_own(around) || around.path.split('/').next() != Some(first)
        });
        let user = format!("`{user}`{}", number(used_item));
        if is_outermost {
            user
        } else {
            format!("`{kind}` in {user}")
        }
    }

    /// The attributes that the component gives to a view or to a component that it uses.
    pub(crate) fn attrs(&self, program: &Program, name: &str) -> Option<Vec<Attr>> {
        struct Finder<'a> {
            program: &'a Program,
            wanted: &'a str,
            counts: HashMap<String, u32>,
            found: Option<Vec<Attr>>,
        }
        impl Finder<'_> {
            fn look(&mut self, kind: &str, attrs: &[Attr]) {
                let count = self.counts.entry(kind.into()).or_default();
                *count += 1;
                if self.wanted == format!("{kind}#{count}") {
                    self.found = Some(attrs.to_vec());
                }
            }
        }
        impl Visitor for Finder<'_> {
            fn node(&mut self, block: BlockId, node: &Node) {
                self.look(node.kind.name(), &node.attrs);
                read::walk_node(self, block, node);
            }

            fn comp_use(&mut self, usage: &CompUse) {
                let name = self.program.comps[usage.comp].name;
                self.look(name.as_str(), &usage.outer);
                read::walk_comp_use(self, usage);
            }
        }
        let mut finder = Finder {
            program,
            wanted: name,
            counts: HashMap::new(),
            found: None,
        };
        finder.component(self.comp);
        finder.found
    }

    /// The view with a path in an example.
    pub(crate) fn find<'b>(boxes: &'b [ViewBox], path: &str) -> Option<&'b ViewBox> {
        boxes.iter().find(|view| *view.path == *path)
    }
}
