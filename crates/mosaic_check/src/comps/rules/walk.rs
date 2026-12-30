//! Going through the views of a component.

use std::cell::Cell;

use mosaic_abi::PropId;
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{
    Attr, BlockId, Code, CompId, CompUse, Component, Expr, ExprKind, FuncBody, FuncId, Node,
    Program, Provided, Rule, Ty, TyId, View,
};

use crate::hash::Set;
use crate::services::Need;

/// Calls `f` for the blocks that a view shows, and with whether that is certain.
pub(crate) fn blocks_of(view: &View, f: &mut dyn FnMut(BlockId, bool)) {
    match view {
        View::If { then, or_else, .. } => {
            f(*then, false);
            if let Some(block) = or_else {
                f(*block, false);
            }
        }
        View::Match { arms, .. } => {
            let is_only = arms.len() == 1;
            arms.iter().for_each(|arm| f(arm.body, is_only));
        }
        View::For { body, .. } => f(*body, false),
        View::ProvideContext { body, .. } | View::ProvideService { body, .. } => f(*body, true),
        View::Node(_) | View::Comp(_) | View::Slot { .. } => {}
    }
}

/// A view or an expression.
pub(crate) enum Part<'p> {
    View(&'p View),
    Expr(&'p Expr),
}

/// Calls `f` for everything that is written in a block: the views and expressions in it, in the blocks inside, and in the lambdas and handlers
/// there. A function that is only called there isn't one of them.
pub(crate) fn each_in_block(
    program: &Program,
    comp: CompId,
    block: BlockId,
    f: &mut dyn FnMut(Part<'_>),
) {
    struct Written<'p, 'f> {
        program: &'p Program,
        comp: CompId,
        blocks: Set<BlockId>,
        funcs: Set<FuncId>,
        f: &'f mut dyn FnMut(Part<'_>),
    }
    impl Visitor for Written<'_, '_> {
        fn expr(&mut self, e: &Expr) {
            (self.f)(Part::Expr(e));
            read::walk_expr(self, e);
        }
        fn view(&mut self, block: BlockId, view: &View) {
            (self.f)(Part::View(view));
            read::walk_view(self, block, view);
        }
        fn block_id(&mut self, id: &BlockId) {
            if !self.blocks.insert(*id) {
                return;
            }
            let program = self.program;
            let comp = &program.comps[self.comp];
            let block = &comp.blocks[*id];
            for cell in &block.lets {
                self.cell_decl(&comp.cells[*cell]);
            }
            for view in &block.views {
                self.view(*id, view);
            }
        }
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            let program = self.program;
            let func = &program.funcs[*id];
            let is_here = func.owner.is_some_and(|(comp, _)| comp == self.comp);
            let mut named = program.comps[self.comp].funcs.iter();
            if is_here && named.all(|(_, func)| func != id) && self.funcs.insert(*id) {
                self.func(func);
            }
        }
    }
    let mut written = Written {
        program,
        comp,
        blocks: Set::default(),
        funcs: Set::default(),
        f,
    };
    written.block_id(&block);
}

/// What a component provides, with the blocks that have it.
pub(crate) fn provides_of(comp: &Component) -> Vec<(Need, BlockId)> {
    fn look(view: &View, found: &mut Vec<(Need, BlockId)>) {
        match view {
            View::ProvideContext { context, body, .. } => {
                found.push((Need::Context(*context), *body));
            }
            View::ProvideService { service, body, .. } => {
                found.push((Need::Service(*service), *body));
            }
            View::Node(node) => node.children.iter().for_each(|child| look(child, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for view in comp.blocks.iter().flat_map(|block| &block.views) {
        look(view, &mut found);
    }
    found
}

/// How often to follow components into those that they show as their root. Where each has two ways to the next one, the ways
/// double with each component, and nothing is said about what lies behind this many.
pub(super) struct Steps(Cell<u32>);

impl Steps {
    pub fn new() -> Self {
        Self(Cell::new(10_000))
    }

    /// Whether there is one more.
    pub fn next(&self) -> bool {
        self.0.set(self.0.get().saturating_sub(1));
        self.0.get() > 0
    }
}

/// The blocks inside of a block, with itself.
pub(super) fn inside(comp: &Component, block: BlockId) -> Vec<BlockId> {
    let mut found = vec![block];
    // A block comes after the one that it is in.
    for (id, of) in comp.blocks.iter_enumerated() {
        if of.parent.is_some_and(|p| found.contains(&p)) && !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// The last value for a property, whether it always holds or not.
pub(super) fn attr<'c>(attrs: &'c [Attr], rules: &'c [Rule], prop: PropId) -> Option<&'c Code> {
    let of_rules = rules.iter().flat_map(|r| &r.attrs);
    let mut all = attrs.iter().chain(of_rules);
    all.find(|a| a.prop == prop).map(|a| &a.value)
}

/// Whether values of a type are, hold or give a view.
fn shows(program: &Program, ty: TyId) -> bool {
    fn any(program: &Program, ty: TyId, seen: &mut Vec<TyId>) -> bool {
        if seen.contains(&ty) {
            return false;
        }
        seen.push(ty);
        match program.types.get(ty) {
            Ty::View | Ty::ScenePart => true,
            Ty::Optional(of) | Ty::List(of) | Ty::Map(_, of) => any(program, *of, seen),
            Ty::Func { ret, .. } => any(program, *ret, seen),
            Ty::Tuple(parts) => parts.iter().any(|of| any(program, *of, seen)),
            Ty::Struct(id, args) => {
                let fields = program.structs[*id].fields.iter().map(|field| field.ty);
                let mut parts = fields.chain(args.iter().copied());
                parts.any(|of| any(program, of, seen))
            }
            _ => false,
        }
    }
    any(program, ty, &mut Vec::new())
}

/// Views that a value holds or a function gives.
pub(crate) struct Look<'c> {
    program: &'c Program,
    pub blocks: Vec<BlockId>,
    pub comps: Vec<CompUse>,
    /// It comes from somewhere else, such as a property.
    pub passed: bool,
    seen: Set<FuncId>,
}

impl<'c> Look<'c> {
    /// Something that looks through expressions for the views in them.
    pub fn new(program: &'c Program) -> Self {
        Self {
            program,
            blocks: Vec::new(),
            comps: Vec::new(),
            passed: false,
            seen: Set::default(),
        }
    }

    /// What an expression of the type `View` shows. It goes into no function that is in `followed`, and adds those that it
    /// goes into: a function can show itself, so whoever looks into what was found asks with the same set again.
    pub fn onward(program: &'c Program, e: &Expr, followed: &mut Set<FuncId>) -> Self {
        let mut look = Self::new(program);
        std::mem::swap(&mut look.seen, followed);
        look.view(e);
        std::mem::swap(&mut look.seen, followed);
        look
    }

    /// The same for an argument, which can also hold views or give one. Any other shows nothing.
    pub fn argument(program: &'c Program, e: &Expr, followed: &mut Set<FuncId>) -> Self {
        let mut look = Self::new(program);
        std::mem::swap(&mut look.seen, followed);
        look.given(e);
        std::mem::swap(&mut look.seen, followed);
        look
    }

    /// Follows a value that has views somewhere in it.
    fn given(&mut self, e: &Expr) {
        if !shows(self.program, e.ty) {
            return;
        }
        match &e.kind {
            ExprKind::List(parts) | ExprKind::Tuple(parts) | ExprKind::Struct(parts) => {
                parts.iter().for_each(|part| self.given(part));
            }
            ExprKind::Some(value) | ExprKind::Convert(_, value) => self.given(value),
            _ => self.view(e),
        }
    }

    /// Follows an expression of the type `View`.
    pub fn view(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::ViewBlock(block) => self.blocks.push(*block),
            ExprKind::MakeView(usage) => self.comps.push((**usage).clone()),
            ExprKind::Call(func, _, args) => {
                self.func(*func);
                // What a function is given can be what it shows.
                args.iter().for_each(|arg| self.views_in(arg));
            }
            ExprKind::CallValue(value, _) => self.view(value),
            ExprKind::Closure(func, values) => {
                self.func(*func);
                values.iter().for_each(|value| self.views_in(value));
            }
            ExprKind::If(_, then, or_else) => {
                self.view(then);
                if let Some(e) = or_else {
                    self.view(e);
                }
            }
            ExprKind::Match(_, arms) => arms.iter().for_each(|arm| self.view(&arm.body)),
            ExprKind::Block(_, Some(value)) => self.view(value),
            ExprKind::Some(value) => self.view(value),
            ExprKind::None | ExprKind::Error => {}
            _ => self.passed = true,
        }
    }

    /// Looks for views anywhere in a value.
    pub fn views_in(&mut self, e: &Expr) {
        each_expr(e, &mut |e| match &e.kind {
            ExprKind::ViewBlock(block) => self.blocks.push(*block),
            ExprKind::MakeView(usage) => self.comps.push((**usage).clone()),
            ExprKind::Call(func, ..) | ExprKind::Closure(func, _) => self.func(*func),
            _ => {}
        });
    }

    fn func(&mut self, id: FuncId) {
        let program = self.program;
        if self.seen.insert(id)
            && let FuncBody::Expr(body) = &program.funcs[id].body
        {
            self.views_in(body);
        }
    }
}

/// Everything that a component has among its views, whatever block it is in.
#[derive(Default)]
pub(super) struct Parts<'c> {
    pub nodes: Vec<&'c Node>,
    pub comps: Vec<&'c CompUse>,
    pub slots: Vec<&'c Code>,
    /// Services that are made here.
    pub services: Vec<&'c Provided>,
}

/// What is among the views of some blocks: directly, as children of nodes, and in calls.
pub(super) fn parts<'c>(comp: &'c Component, blocks: &[BlockId]) -> Parts<'c> {
    let mut found = Parts::default();
    for block in blocks {
        for view in &comp.blocks[*block].views {
            found.view(view);
        }
    }
    found
}

impl<'c> Parts<'c> {
    pub fn view(&mut self, view: &'c View) {
        match view {
            View::Node(node) => {
                self.nodes.push(node);
                self.comps.extend(node.comp.as_deref());
                node.children.iter().for_each(|view| self.view(view));
            }
            View::Comp(usage) => self.comps.push(usage),
            View::Slot { value, .. } => self.slots.push(value),
            View::ProvideService { value, .. } => self.services.push(value),
            _ => {}
        }
    }
}
