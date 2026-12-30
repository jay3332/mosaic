//! A component that uses `self.width` takes the width that there is, and asks for none. So in a view that is only as wide as what is in it, it
//! gets nothing, unless something else in there asks for a width.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Attr, BlockId, CompId, CompUse, Const, Expr, ExprKind, Node, Program, View};

use super::paths::{Path, path_of_node, paths_of_call};
use super::sizes::{Asking, Axis, case_of, fills};
use super::walk::{blocks_of, parts};
use crate::checker::Checker;
use crate::hash::Set;
use crate::text::whole_value;

/// What views ask for in a parent that is as large as what is in it.
#[derive(Clone, Default)]
struct Asks<'p> {
    /// They may ask for some space.
    some: bool,
    /// They may get more than that.
    more: bool,
    /// Calls that get nothing if they don't.
    empty: Vec<&'p CompUse>,
}

impl Asks<'_> {
    /// Of views about which nothing is certain.
    fn unknown() -> Self {
        Self {
            some: true,
            more: true,
            empty: Vec::new(),
        }
    }
}

/// What views ask for together. Along a line they share what is left; otherwise each of them gets all that there is.
fn together<'p>(all: &[Asks<'p>], in_line: bool) -> Asks<'p> {
    let is_open = |asks: &&Asks<'p>| asks.some && (asks.more || !in_line);
    let open: Vec<&Asks<'p>> = all.iter().filter(is_open).collect();
    // One that asks for something gets exactly that, unless it shares what is left with others.
    let mut others = all.iter().filter(|asks| !is_open(asks));
    let is_alone = !in_line || others.all(|asks| asks.empty.is_empty());
    let empty = match open[..] {
        [] => all.iter().flat_map(|asks| &asks.empty).copied().collect(),
        [one] if is_alone => one.empty.clone(),
        _ => Vec::new(),
    };
    Asks {
        some: all.iter().any(|asks| asks.some),
        more: all.iter().any(|asks| asks.more || !asks.empty.is_empty()),
        empty,
    }
}

/// Looks for views that are only as large as what is in them.
struct Hugs<'a, 'p> {
    program: &'p Program,
    axis: Axis,
    asking: &'a Asking,
    of: CompId,
}

impl<'p> Hugs<'_, 'p> {
    /// The case of `Extent` that a view has, if it is the same for every state of the program and nothing else has a say. Its padding has none.
    fn extent(&self, path: &Path<'p>) -> Option<&'static str> {
        // `Err` for one that changes.
        let only = |prop| match path.said(prop)[..] {
            [] => Ok(None),
            [said] if said.cond.is_none() => Ok(Some(&said.attr.value.expr)),
            _ => Err(()),
        };
        let [size, min, _] = self.axis.props();
        let size = match only(size).ok()? {
            Some(e) => case_of(self.program, e)?,
            None => "auto",
        };
        if size == "length" {
            return Some(size);
        }
        let fill = only(PropId::Fill).ok()?;
        let is_filled = fill.map_or(Some(false), |e| fills(self.program, e))?;
        let has_least = !only(min).ok()?.is_none_or(is_nothing);
        let has_ratio = only(PropId::Aspect).ok()?.is_some();
        if has_least || has_ratio {
            return None;
        }
        Some(if is_filled { "weight" } else { size })
    }

    fn views(&self, views: &'p [View], in_line: bool) -> Asks<'p> {
        let all: Vec<_> = views.iter().map(|view| self.view(view, in_line)).collect();
        together(&all, in_line)
    }

    fn view(&self, view: &'p View, in_line: bool) -> Asks<'p> {
        let mut all = Vec::new();
        match view {
            View::Node(node) => return self.node(node),
            View::Comp(usage) => return self.call(usage),
            View::Slot { .. } => return Asks::unknown(),
            _ => blocks_of(view, &mut |block, _| {
                let block = &self.program.comps[self.of].blocks[block];
                all.push(self.views(&block.views, in_line));
            }),
        }
        // One beside another that is like it.
        if let (View::For { .. }, [each]) = (view, &all[..]) {
            return together(&[each.clone(), each.clone()], in_line);
        }
        // Only one of them is there.
        Asks {
            some: all.iter().any(|asks| asks.some),
            more: all.iter().any(|asks| asks.more),
            empty: all.into_iter().flat_map(|asks| asks.empty).collect(),
        }
    }

    fn node(&self, node: &'p Node) -> Asks<'p> {
        if node.kind == NodeKind::Layer {
            return Asks::default();
        }
        match self.extent(&path_of_node(self.program, self.of, node)) {
            Some("length" | "hug") => Asks {
                some: true,
                ..Asks::default()
            },
            Some("auto") => self.inside(node),
            Some("weight") => Asks {
                more: true,
                ..self.inside(node)
            },
            _ => Asks::unknown(),
        }
    }

    /// The same for what is in a node, with its padding.
    fn inside(&self, node: &'p Node) -> Asks<'p> {
        use NodeKind::{Box, Column, Layer, Row, Scroll, Text};
        let of_rules = node.rules.iter().flat_map(|rule| &rule.attrs);
        let said: Vec<_> = node.attrs.iter().chain(of_rules).map(|a| a.prop).collect();
        let in_line = match (node.kind, self.axis) {
            (Row, Axis::X) | (Column | Layer, Axis::Y) => true,
            (Row | Box, Axis::Y) | (Column | Layer | Box, Axis::X) => false,
            // It goes up and down.
            (Scroll, Axis::X) if !said.contains(&PropId::Axis) => false,
            (Text, _) => {
                return Asks {
                    some: true,
                    ..Asks::default()
                };
            }
            _ => return Asks::unknown(),
        };
        let mut asks = self.views(&node.children, in_line);
        let edges = match self.axis {
            Axis::X => [
                PropId::PadStart,
                PropId::PadEnd,
                PropId::BorderStart,
                PropId::BorderEnd,
            ],
            Axis::Y => [
                PropId::PadTop,
                PropId::PadBottom,
                PropId::BorderTop,
                PropId::BorderBottom,
            ],
        };
        asks.some |= edges.iter().any(|edge| said.contains(edge));
        asks
    }

    fn call(&self, usage: &'p CompUse) -> Asks<'p> {
        let mut is_asking = true;
        let mut is_fixed = true;
        let ways = paths_of_call(self.program, self.of, usage);
        for way in &ways {
            let extent = self.extent(way);
            is_asking &= extent == Some("weight") && self.asked(way).is_some();
            is_fixed &= matches!(extent, Some("length" | "hug"));
        }
        match (ways.is_empty(), is_asking, is_fixed) {
            (false, true, _) => Asks {
                empty: vec![usage],
                ..Asks::default()
            },
            (false, _, true) => Asks {
                some: true,
                ..Asks::default()
            },
            _ => Asks::unknown(),
        }
    }

    /// Where a component on the way to a root view uses its size.
    fn asked(&self, way: &Path<'p>) -> Option<Span> {
        let all = way.called().map(|comp| (comp, self.axis));
        let first = all.filter(|one| self.asking.contains_key(one)).min()?;
        self.asking.get(&first).copied()
    }
}

/// Whether a length is 0.
fn is_nothing(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(Const::Float(length)) => *length == 0.0,
        ExprKind::Some(e) => is_nothing(e),
        _ => false,
    }
}

impl Checker<'_> {
    /// Finds components that ask for their size where nothing gives them one. `sized` are those whose root view a call says something about.
    pub(super) fn without_size(
        &self,
        asking: &Asking,
        sized: &Set<(CompId, Axis)>,
        found: &mut Vec<Diagnostic>,
    ) {
        for axis in [Axis::X, Axis::Y] {
            if !asking.keys().any(|(_, used)| *used == axis) {
                continue;
            }
            for (of, comp) in self.program.comps.iter_enumerated() {
                // What is wrong in a copy is reported in what it was made from, and a call can say how large a root view is.
                let is_copy = self.comps[of].copy_of.is_some();
                let is_sized = sized.contains(&(of, axis));
                let blocks: Vec<BlockId> = comp.blocks.indices().collect();
                for node in parts(comp, &blocks).nodes {
                    if !is_copy && !(node.is_root && is_sized) {
                        self.without_size_in(of, axis, node, asking, found);
                    }
                }
            }
        }
    }

    fn without_size_in(
        &self,
        of: CompId,
        axis: Axis,
        node: &Node,
        asking: &Asking,
        found: &mut Vec<Diagnostic>,
    ) {
        let program = &self.program;
        let size = node.attrs.iter().find(|a| a.prop == axis.props()[0]);
        let size = size.map(|attr| &attr.value.expr);
        let hugs = Hugs {
            program,
            axis,
            asking,
            of,
        };
        let is_layer = node.kind == NodeKind::Layer;
        let is_hugging = match size {
            Some(e) => case_of(program, e) == Some("hug"),
            None => is_layer && belongs_to_view(program, node),
        };
        if !is_hugging {
            return;
        }
        let extent = hugs.extent(&path_of_node(program, of, node));
        if !matches!(extent, Some("hug" | "auto")) {
            return;
        }
        let (word, large) = (axis.word(), if axis == Axis::X { "wide" } else { "high" });
        for usage in hugs.inside(node).empty {
            let ways = paths_of_call(program, of, usage);
            let Some(used) = ways.first().and_then(|way| hugs.asked(way)) else {
                continue;
            };
            let at = self.name_at(usage.span);
            // One in a `for` counts twice.
            if found.last().is_some_and(|last| last.span == at) {
                continue;
            }
            let name = program.comps[usage.comp].name;
            let around = size.map_or_else(|| self.name_at(node.span), |e| e.span);
            let diagnostic = Diagnostic::error(
                "layout.cyclic",
                at,
                format!("nothing gives `{name}` a {word} here"),
            )
            .label(around, format!("this is only as {large} as what is in it"))
            .label(
                used,
                format!("it uses `self.{word}` here, so it is as {large} as there is space"),
            );
            found.push(match size {
                Some(e) if !is_layer => {
                    let title = format!("let the parent decide the {word}");
                    let at = whole_value(&self.project.sources, e.span);
                    diagnostic.fix(FixStatus::Likely, title, at, ".fill")
                }
                _ => diagnostic.note(format!("give the `Layer` a `{word}`")),
            });
        }
    }
}

/// Whether a layer is certain to belong to the view that it stands in, and not to the window.
fn belongs_to_view(program: &Program, node: &Node) -> bool {
    let is_anchor = |a: &&Attr| a.prop == PropId::Anchor;
    let mut in_rules = node.rules.iter().flat_map(|rule| &rule.attrs);
    let anchor = node.attrs.iter().find(is_anchor);
    let case = anchor.and_then(|attr| case_of(program, &attr.value.expr));
    !in_rules.any(|a| a.prop == PropId::Anchor)
        && case.is_some_and(|case| !case.starts_with("window"))
}
