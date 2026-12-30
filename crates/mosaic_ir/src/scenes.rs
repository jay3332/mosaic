//! Where a program needs what paints things in space, for backends that don't have it.

use mosaic_abi::NodeKind;
use mosaic_base::Span;

use crate::visit::{Visitor, read};
use crate::{BlockId, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId, Node, Program};

/// The first place where a program shows a scene or reads a model, or `None` if it never does. That is where it calls a component or a
/// function that does, which is always of the library. Every program has that component until [`mono`](crate::mono) takes out what isn't
/// reached, and after [`opt`](crate::opt) it may be a part of what called it: ask between both.
pub fn first_scene(program: &Program) -> Option<Span> {
    let mut found = Found::default();
    for (id, comp) in program.comps.iter_enumerated() {
        found.at = Some(id);
        found.component(comp);
    }
    // Functions can give views too.
    found.at = None;
    let reads = |func: FuncId| matches!(&program.funcs[func].body, FuncBody::Intrinsic(name) if name.as_str() == "about_model");
    for (id, func) in program.funcs.iter_enumerated() {
        let before = found.calls.len();
        found.func(func);
        if found.calls[before..]
            .iter()
            .any(|(called, _)| reads(*called))
        {
            found.readers.push(id);
        }
    }
    let shown = found.uses.iter();
    let shown = shown.filter(|(comp, _)| found.scenes.contains(comp));
    let read = found.calls.iter();
    let read = read.filter(|(func, _)| found.readers.contains(func));
    let all = shown.map(|(_, span)| *span);
    all.chain(read.map(|(_, span)| *span)).min()
}

#[derive(Default)]
struct Found {
    /// The component that is looked at.
    at: Option<CompId>,
    /// Those with a scene of their own.
    scenes: Vec<CompId>,
    uses: Vec<(CompId, Span)>,
    /// Functions that look into the file of a model.
    readers: Vec<FuncId>,
    calls: Vec<(FuncId, Span)>,
}

impl Visitor for Found {
    fn node(&mut self, block: BlockId, node: &Node) {
        if node.kind == NodeKind::SceneView {
            self.scenes.extend(self.at);
        }
        read::walk_node(self, block, node);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, ..) = e.kind {
            self.calls.push((func, e.span));
        }
        read::walk_expr(self, e);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.uses.push((usage.comp, usage.span));
        read::walk_comp_use(self, usage);
    }
}
