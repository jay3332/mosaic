//! What code reads as `direction` in a view that has a direction of its own.
//!
//! `direction` is a fact about the window. With an argument `direction: d`, a view and everything inside of it run the other way, and the
//! code there reads `d`: the other arguments of the call, its block, and the components in it, at any depth. The engines know nothing of
//! that. [`crate::mono`] puts the value into a `let`, which the code of the same component reads, and into a context around the view, which
//! the components inside read. A program in which no view has a direction of its own is left as it is.

use std::collections::HashMap;

use mosaic_abi::PropId;
use mosaic_base::{BitSet, Idx, IndexVec, Span, Symbol};

use crate::{
    Arm, Attr, Block, BlockId, Cell, CellId, CellKind, Code, CompId, Component, Context, ContextId,
    Conversion, Expr, ExprKind, FuncBody, FuncId, Handler, Local, LocalId, Pattern, PatternVar,
    Program, Ty, TyId, View, mono,
    visit::{
        read::{self, Visitor},
        write::{self, VisitorMut},
    },
};

/// The fact about the surroundings.
const NAME: &str = "direction";

/// The name of the context. One that a program declares can have it, too, but has a place where it was written.
const HERE: &str = "view_direction";

impl Program {
    /// Whether a context holds the direction of the views around an instance, as an optional.
    pub(crate) fn is_direction(&self, id: ContextId) -> bool {
        let context = &self.contexts[id];
        context.name == HERE && context.span == Span::default()
    }

    /// Whether no view has a direction of its own that can be another one than from left to right.
    pub(crate) fn has_no_turned_view(&self) -> bool {
        struct Turned<'a>(&'a IndexVec<CellId, Cell>, bool);
        impl Visitor for Turned<'_> {
            fn attr(&mut self, attr: &Attr) {
                self.1 |= attr.prop == PropId::Direction && !is_left(self.0, &attr.value.expr);
            }
        }
        /// Whether a value is written down as `.left_to_right`, or `none`.
        fn is_left(cells: &IndexVec<CellId, Cell>, e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Variant(0, _) | ExprKind::None => true,
                ExprKind::Some(inner) | ExprKind::Convert(_, inner) => is_left(cells, inner),
                ExprKind::Cell(id) => match &cells[*id].kind {
                    CellKind::Let(code) => is_left(cells, &code.expr),
                    _ => false,
                },
                _ => false,
            }
        }
        !self.comps.iter().any(|comp| {
            let mut turned = Turned(&comp.cells, false);
            turned.component(comp);
            turned.1
        })
    }
}

/// Lets code read the direction of the views around it.
pub(crate) fn resolve(program: &mut Program) {
    let Some(ty) = read_type(program) else {
        return;
    };
    let is_given = |comp: &Component| {
        let mut given = Given(false);
        given.component(comp);
        given.0
    };
    // `mono` runs again after the optimizer.
    let is_done = (program.contexts.indices()).any(|id| program.is_direction(id));
    if is_done || !program.comps.iter().any(is_given) {
        return;
    }
    let optional = program.types.intern(Ty::Optional(ty));
    let context = program.contexts.push(Context {
        name: Symbol::new(HERE),
        ty: optional,
        default: Code::constant(Expr::new(ExprKind::None, optional, Span::default())),
        span: Span::default(),
    });
    let mut pass = Pass {
        ty,
        optional,
        context,
        lets: HashMap::new(),
    };
    for id in program.comps.indices() {
        let empty = mono::empty_component(&program.comps[id]);
        let mut comp = std::mem::replace(&mut program.comps[id], empty);
        pass.component(program, id, &mut comp);
        program.comps[id] = comp;
    }
}

/// The type of the fact, if a component reads it.
fn read_type(program: &Program) -> Option<TyId> {
    let mut cells = program.comps.iter().flat_map(|comp| &comp.cells);
    cells.find(|cell| is_fact(cell)).map(|cell| cell.ty)
}

fn is_fact(cell: &Cell) -> bool {
    matches!(cell.kind, CellKind::Environment(name) if name == NAME)
}

/// The value of `direction: d` in a call.
pub(crate) fn given(view: &View) -> Option<&Attr> {
    let attrs = match view {
        View::Node(node) => &node.attrs,
        View::Comp(usage) => &usage.outer,
        _ => return None,
    };
    attrs.iter().find(|attr| attr.prop == PropId::Direction)
}

fn given_mut(view: &mut View) -> Option<&mut Attr> {
    let attrs = match view {
        View::Node(node) => &mut node.attrs,
        View::Comp(usage) => &mut usage.outer,
        _ => return None,
    };
    attrs.iter_mut().find(|attr| attr.prop == PropId::Direction)
}

/// Whether a view has a direction of its own.
struct Given(bool);

impl Visitor for Given {
    fn view(&mut self, block: BlockId, view: &View) {
        self.0 |= given(view).is_some();
        read::walk_view(self, block, view);
    }
}

struct Pass {
    /// `TextDirection`
    ty: TyId,
    /// `TextDirection?`
    optional: TyId,
    context: ContextId,
    /// For the component at hand: the value of `direction` in the block that is made for a view with one of its own.
    lets: HashMap<BlockId, CellId>,
}

impl Pass {
    fn component(&mut self, program: &mut Program, id: CompId, comp: &mut Component) {
        self.lets.clear();
        let fact = comp.cells.iter().position(is_fact);
        let mut own = fact.map(|at| CellId(at as u32));
        // New blocks come at the end, so views in views are found as well.
        let mut at = 0;
        while at < comp.blocks.len() {
            let block = BlockId(at as u32);
            let mut views = std::mem::take(&mut comp.blocks[block].views);
            let is_new = self.lets.contains_key(&block);
            for view in &mut views {
                match view {
                    // The view for which the block was made. Others with a direction of their own can stand in it.
                    View::Node(node) if is_new => {
                        for child in &mut node.children {
                            self.view(program, id, comp, &mut own, block, child);
                        }
                    }
                    _ if is_new => {}
                    _ => self.view(program, id, comp, &mut own, block, view),
                }
            }
            comp.blocks[block].views = views;
            at += 1;
        }
        let Some(own) = own else { return };
        if !self.lets.is_empty() {
            let parents = comp.blocks.iter().map(|block| block.parent).collect();
            let mut inside = Inside {
                own,
                lets: &self.lets,
                parents,
                now: own,
            };
            inside.component(comp);
            for func in program.funcs.iter_mut() {
                if let (Some((of, block)), FuncBody::Expr(body)) = (func.owner, &mut func.body)
                    && of == id
                {
                    inside.scope(Some(block));
                    inside.expr(body);
                }
            }
        }
        self.place(comp, own);
    }

    /// Finds the views with a direction of their own in a view of a block.
    fn view(
        &mut self,
        program: &mut Program,
        id: CompId,
        comp: &mut Component,
        own: &mut Option<CellId>,
        block: BlockId,
        view: &mut View,
    ) {
        if given(view).is_none() {
            if let View::Node(node) = view {
                for child in &mut node.children {
                    self.view(program, id, comp, own, block, child);
                }
            }
            return;
        }
        let own = *own.get_or_insert_with(|| {
            let kind = CellKind::Environment(Symbol::new(NAME));
            comp.cells.push(self.cell(comp.span, None, kind, self.ty))
        });
        let body = comp.blocks.push(Block {
            parent: Some(block),
            params: Vec::new(),
            lets: Vec::new(),
            views: Vec::new(),
        });
        let mut movers = Movers {
            program,
            comp,
            id,
            from: block,
            blocks: Vec::new(),
            funcs: Vec::new(),
            seen: BitSet::new(),
        };
        movers.view(block, view);
        let (blocks, funcs) = (movers.blocks, movers.funcs);
        for inner in blocks {
            comp.blocks[inner].parent = Some(body);
        }
        for func in funcs {
            program.funcs[func].owner = Some((id, body));
        }

        // `let way = d ?? direction`, and `direction: way` in place of `direction: d`.
        let attr = given_mut(view).expect("it was there");
        let span = attr.value.expr.span;
        let nothing = Code::constant(Expr::new(ExprKind::None, self.optional, span));
        let value = self.or_around(std::mem::replace(&mut attr.value, nothing), own);
        let kind = CellKind::Let(value);
        let way = comp.cells.push(self.cell(span, Some(block), kind, self.ty));
        comp.blocks[block].lets.push(way);
        self.lets.insert(body, way);
        let way = Expr::new(ExprKind::Cell(way), self.ty, span);
        let some = Expr::new(ExprKind::Some(Box::new(way)), self.optional, span);
        attr.value = Code::constant(some.clone());

        let provide = View::ProvideContext {
            context: self.context,
            value: Code::constant(some),
            body,
        };
        let inner = std::mem::replace(view, provide);
        comp.blocks[body].views.push(inner);
    }

    /// `d ?? direction`, for a value that can be `none`.
    fn or_around(&self, mut value: Code, own: CellId) -> Code {
        if value.expr.ty != self.optional {
            return value;
        }
        if let ExprKind::Some(inner) | ExprKind::Convert(Conversion::Wrap, inner) = value.expr.kind
        {
            value.expr = *inner;
            return value;
        }
        value.expr = self.either(value.expr, &mut value.locals, own);
        value
    }

    /// What an optional direction holds, or else the value of a cell.
    fn either(&self, value: Expr, locals: &mut IndexVec<LocalId, Local>, other: CellId) -> Expr {
        let span = value.span;
        let local = locals.push(Local {
            name: Symbol::new(NAME),
            ty: self.ty,
            mutable: false,
            span,
        });
        let arm = |pattern, body| Arm {
            pattern,
            guard: None,
            body: Expr::new(body, self.ty, span),
        };
        let some = Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(local))));
        let arms = vec![
            arm(some, ExprKind::Local(local)),
            arm(Pattern::None, ExprKind::Cell(other)),
        ];
        Expr::new(ExprKind::Match(Box::new(value), arms), self.ty, span)
    }

    fn cell(&self, span: Span, block: Option<BlockId>, kind: CellKind, ty: TyId) -> Cell {
        Cell {
            name: Symbol::new(NAME),
            ty,
            kind,
            block,
            span,
        }
    }

    /// The direction where an instance is: that of the nearest view around it with one of its own, or that of the window.
    fn place(&self, comp: &mut Component, own: CellId) {
        let span = comp.span;
        let mut new = |kind, ty| comp.cells.push(self.cell(span, None, kind, ty));
        let given = new(CellKind::Context(self.context), self.optional);
        let window = new(CellKind::Environment(Symbol::new(NAME)), self.ty);
        let mut locals = IndexVec::new();
        let given = Expr::new(ExprKind::Cell(given), self.optional, span);
        let expr = self.either(given, &mut locals, window);
        comp.cells[own].kind = CellKind::Computed(Code {
            locals,
            expr,
            deps: BitSet::new(),
            needs_size: false,
        });
    }
}

/// Finds what stands in a view and belongs to the block around the view, because it has to belong to a block of its own.
struct Movers<'a> {
    program: &'a Program,
    comp: &'a Component,
    id: CompId,
    from: BlockId,
    blocks: Vec<BlockId>,
    funcs: Vec<FuncId>,
    seen: BitSet,
}

impl Movers<'_> {
    /// A handler or a lambda. A function of the component stays where it is.
    fn made_here(&mut self, id: FuncId) {
        let func = &self.program.funcs[id];
        if func.owner != Some((self.id, self.from))
            || self.comp.funcs.iter().any(|(_, member)| *member == id)
            || !self.seen.insert(id.index())
        {
            return;
        }
        self.funcs.push(id);
        if let FuncBody::Expr(body) = &func.body {
            self.expr(body);
        }
    }
}

impl Visitor for Movers<'_> {
    fn block_id(&mut self, id: &BlockId) {
        if self.comp.blocks[*id].parent == Some(self.from) {
            self.blocks.push(*id);
        }
    }

    fn handler(&mut self, handler: &Handler) {
        self.made_here(handler.func);
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Closure(id, _) = &e.kind {
            self.made_here(*id);
        }
        read::walk_expr(self, e);
    }
}

/// Lets the code inside of a view with a direction of its own read that one.
struct Inside<'a> {
    /// The direction where the instance is.
    own: CellId,
    lets: &'a HashMap<BlockId, CellId>,
    parents: IndexVec<BlockId, Option<BlockId>>,
    /// What code reads in the block at hand.
    now: CellId,
}

impl VisitorMut for Inside<'_> {
    fn scope(&mut self, mut block: Option<BlockId>) {
        self.now = self.own;
        while let Some(at) = block {
            if let Some(way) = self.lets.get(&at) {
                self.now = *way;
                return;
            }
            block = self.parents[at];
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Cell(id) = &mut e.kind
            && *id == self.own
        {
            *id = self.now;
        }
        write::walk_expr(self, e);
    }
}
