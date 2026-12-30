//! Which values can refer to themselves in a circle.
//!
//! Values are never changed after they were made, so the only way is through a cell: a function or a view keeps the instance that it was written
//! in, and a cell of this instance, or of a service that it uses, holds the function. Counting owners alone never frees these, so the core looks for
//! them, for the kinds of blocks that have a function which shows what they own. Few programs have any. See "Circles" in `mosaic/inst.h`.

use mosaic_base::Idx;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Block, BlockId, CellKind, Code, CompId, Component, ContextId, Expr, ExprKind, Func, LocalId,
    Program, ServiceId, Ty, TyId, TypeTable, View,
};

use crate::maps::HashSet;
use crate::services::Services;
use crate::types::circles::circles;
use crate::types::layout::Layouts;

/// What a circle can go through.
#[derive(Default)]
pub struct Circles {
    /// Types, as [`Layouts::first`] gives them.
    types: HashSet<TyId>,
    /// Components, with all their frames.
    comps: HashSet<CompId>,
    /// Contexts that one of these components provides.
    contexts: HashSet<ContextId>,
}

impl Circles {
    /// Whether a value of a type can be a part of one.
    pub fn has_type(&self, layouts: &Layouts, ty: TyId) -> bool {
        self.types.contains(&layouts.first(ty))
    }

    /// Whether frames of a component can be.
    pub fn has_comp(&self, comp: CompId) -> bool {
        self.comps.contains(&comp)
    }

    /// Whether a frame that provides a context can be.
    pub fn has_context(&self, context: ContextId) -> bool {
        self.contexts.contains(&context)
    }

    /// Looks at a whole program.
    pub fn of(program: &Program, layouts: &Layouts, services: &Services) -> Self {
        let comps = program.comps.len();
        let mut find = Find {
            program,
            layouts,
            services,
            comp: None,
            edges: vec![Vec::new(); comps + program.types.len() + program.contexts.len()],
            late: Vec::new(),
            provides: Vec::new(),
        };
        for (id, _) in program.types.iter() {
            find.parts(id);
        }
        for func in &program.funcs {
            find.comp = func.owner.map(|(comp, _)| comp);
            find.func(func);
        }
        for (id, comp) in program.comps.iter_enumerated() {
            find.comp = Some(id);
            find.cells(id, comp);
            find.component(comp);
        }
        if services.looks_around() {
            // What was removed keeps what it was in, which can be any other component.
            let any = find.edges.len();
            find.edges[..comps].iter_mut().for_each(|to| to.push(any));
            find.edges.push((0..comps).collect());
        }
        let Find {
            edges,
            late,
            provides,
            ..
        } = find;
        if late.is_empty() {
            return Self::default();
        }
        let groups = circles(edges);
        let real: HashSet<u32> = (late.into_iter())
            .filter(|(comp, ty)| groups[*comp] != 0 && groups[*comp] == groups[*ty])
            .map(|(comp, _)| groups[comp])
            .collect();
        let is_real = |at: usize| real.contains(&groups[at]);
        Self {
            types: (0..program.types.len())
                .filter(|ty| is_real(comps + ty))
                .map(TyId::new)
                .collect(),
            comps: (0..comps)
                .filter(|c| is_real(*c))
                .map(CompId::new)
                .collect(),
            contexts: (provides.into_iter())
                .filter(|(_, comp)| is_real(comp.index()))
                .map(|(context, _)| context)
                .collect(),
        }
    }
}

/// Components come first in the numbers of `edges`, then types, then contexts, which lead to the components that provide them.
struct Find<'a> {
    program: &'a Program,
    layouts: &'a Layouts,
    services: &'a Services,
    /// Whose code is looked at.
    comp: Option<CompId>,
    edges: Vec<Vec<usize>>,
    /// Cells that can get a value which was made later than their instance. Without one there is no circle: what a parent gives is older.
    late: Vec<(usize, usize)>,
    provides: Vec<(ContextId, CompId)>,
}

impl Find<'_> {
    fn number(&self, ty: TyId) -> usize {
        self.program.comps.len() + self.layouts.first(ty).index()
    }

    fn context(&self, context: ContextId) -> usize {
        self.program.comps.len() + self.program.types.len() + context.index()
    }

    /// What a type is made of.
    fn parts(&mut self, ty: TyId) {
        if self.layouts.first(ty) != ty {
            return;
        }
        let program = self.program;
        let parts: Vec<TyId> = match program.types.get(ty) {
            Ty::Optional(of) | Ty::List(of) | Ty::Set(of) => vec![*of],
            Ty::Map(k, v) => vec![*k, *v],
            Ty::Tuple(parts) => parts.clone(),
            Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                cases
                    .flat_map(|c| c.payload.iter().map(|(_, ty)| *ty))
                    .collect()
            }
            _ => return,
        };
        let from = self.number(ty);
        for part in parts {
            let to = self.number(part);
            self.edges[from].push(to);
        }
    }

    /// What an instance holds.
    fn cells(&mut self, id: CompId, comp: &Component) {
        let from = id.index();
        let mut hold = |ty: TyId, is_late: bool| {
            let to = self.number(ty);
            self.edges[from].push(to);
            if is_late {
                self.late.push((from, to));
            }
        };
        for cell in &comp.cells {
            let is_late = match &cell.kind {
                CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_) => true,
                CellKind::Computed(code) | CellKind::Let(code) => makes_values(&code.expr),
                _ => false,
            };
            hold(cell.ty, is_late);
        }
        for prop in &comp.props {
            let is_late = (prop.default.as_ref()).is_some_and(|code| makes_values(&code.expr));
            hold(comp.cells[prop.cell].ty, is_late);
        }
        for watch in &comp.watches {
            hold(watch.value.expr.ty, makes_values(&watch.value.expr));
        }
        for cell in &comp.cells {
            match cell.kind {
                CellKind::Service(service, _) => self.uses(service),
                // An instance keeps the one that provides a context to it.
                CellKind::Context(context) => {
                    let to = self.context(context);
                    self.edges[from].push(to);
                }
                _ => {}
            }
        }
    }

    /// An instance keeps the services that it uses.
    fn uses(&mut self, service: ServiceId) {
        if let Some(comp) = self.comp {
            let made = self.services.implementations(self.program, service);
            self.edges[comp.index()].extend(made.into_iter().map(CompId::index));
        }
    }

    /// A function or view that keeps the instance whose code is looked at.
    fn keeps_instance(&mut self, ty: TyId) {
        if let Some(comp) = self.comp {
            let from = self.number(ty);
            self.edges[from].push(comp.index());
        }
    }

    fn provided(&mut self, context: ContextId, value: &Code) {
        let Some(comp) = self.comp else { return };
        let to = self.number(self.program.contexts[context].ty);
        self.edges[comp.index()].push(to);
        let at = self.context(context);
        self.edges[at].push(comp.index());
        self.provides.push((context, comp));
        if makes_values(&value.expr) {
            self.late.push((comp.index(), to));
        }
    }
}

impl Visitor for Find<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Closure(func, _) => {
                let from = self.number(e.ty);
                let f: &Func = &self.program.funcs[*func];
                for capture in 0..f.captures {
                    let to = self.number(f.locals[LocalId(capture)].ty);
                    self.edges[from].push(to);
                }
                if self.services.has_instance(*func) {
                    match f.owner {
                        Some((owner, _)) => self.edges[from].push(owner.index()),
                        // It keeps whichever instance has called the function that it is written in.
                        None => self.edges[from].extend(0..self.program.comps.len()),
                    }
                }
            }
            ExprKind::ViewBlock(_) => {
                self.keeps_instance(e.ty);
                self.keeps_instance(TypeTable::VIEW);
            }
            ExprKind::MakeView(usage) => {
                let from = self.number(TypeTable::VIEW);
                for (_, code) in &usage.props {
                    let to = self.number(code.expr.ty);
                    self.edges[from].push(to);
                }
            }
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.uses(*service);
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn block(&mut self, block: &Block) {
        // What a view with parameters gets.
        for param in &block.params {
            if let Some(comp) = self.comp {
                let from = self.number(TypeTable::VIEW);
                let to = self.number(self.program.comps[comp].cells[*param].ty);
                self.edges[from].push(to);
            }
        }
        read::walk_block(self, block);
    }

    fn view(&mut self, block: BlockId, view: &View) {
        if let View::ProvideContext { context, value, .. } = view {
            self.provided(*context, value);
        }
        read::walk_view(self, block, view);
    }
}

/// Whether code does more than to look at values that are there.
fn makes_values(e: &Expr) -> bool {
    struct Makes(bool);
    impl Visitor for Makes {
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(
                e.kind,
                ExprKind::Closure(..)
                    | ExprKind::ViewBlock(_)
                    | ExprKind::MakeView(_)
                    | ExprKind::Call(..)
                    | ExprKind::CallMut(..)
                    | ExprKind::CallValue(..)
                    | ExprKind::CallService(..)
            );
            if !self.0 {
                read::walk_expr(self, e);
            }
        }
    }
    let mut find = Makes(false);
    find.expr(e);
    find.0
}
