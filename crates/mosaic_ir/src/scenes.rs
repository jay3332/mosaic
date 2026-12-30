//! Where a program needs what paints things in space, and how much of it.

use mosaic_abi::NodeKind;
use mosaic_base::Span;

use crate::visit::{Visitor, read};
use crate::{
    Attr, BlockId, CompId, CompUse, Expr, ExprKind, Func, FuncBody, FuncId, Node, Program,
};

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

/// What of that a program needs, in every state between two passes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scenes {
    /// It shows models from files, or reads what is in one.
    pub models: bool,
}

impl Scenes {
    /// Nothing if it shows no scenes and reads no models. After [`mono`](crate::mono), which leaves only what the program can reach.
    pub fn of(program: &Program) -> Option<Self> {
        let mut found = Kinds::default();
        read::walk_program(&mut found, program);
        let reads = |func: &Func| matches!(&func.body, FuncBody::Intrinsic(name) if name.as_str() == "about_model");
        let models = found.models || program.funcs.iter().any(reads);
        (models || found.scenes).then_some(Self { models })
    }
}

#[derive(Default)]
struct Kinds {
    scenes: bool,
    models: bool,
}

impl Visitor for Kinds {
    fn node(&mut self, block: BlockId, node: &Node) {
        self.scenes |= node.kind == NodeKind::SceneView;
        self.models |= node.kind == NodeKind::Figure;
        read::walk_node(self, block, node);
    }

    fn attr(&mut self, attr: &Attr) {
        // Views can stand in values, such as the content of a dialog.
        self.code(&attr.value);
    }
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
