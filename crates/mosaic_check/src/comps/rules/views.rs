//! Views that a type parameter brings into a state.
//!
//! The type of a state can't contain `View`. With `component Keep<T> { state kept: T = … }` it does as soon as somebody gives
//! `Keep` a view, and that call is the mistake.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{CellId, CellKind, CompId, CompUse, Expr, ExprKind, FuncId, Ty, TyId};

use crate::checker::Checker;
use crate::hash::{Map, Set};

/// Something with type parameters.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Generic {
    Comp(CompId),
    Func(FuncId),
}

/// A place that gives something its type arguments.
struct Given {
    by: Generic,
    to: Generic,
    type_args: Vec<TyId>,
    span: Span,
}

/// Collects those places.
struct Calls {
    /// What the code belongs to that is walked.
    by: Generic,
    found: Vec<Given>,
    /// What lambdas are written in, whose type parameters they use.
    around: Map<FuncId, Generic>,
}

impl Calls {
    fn add(&mut self, to: Generic, type_args: &[TyId], span: Span) {
        if !type_args.is_empty() {
            self.found.push(Given {
                by: self.by,
                to,
                type_args: type_args.to_vec(),
                span,
            });
        }
    }

    /// What has the type parameters that something uses.
    fn declares(&self, mut at: Generic) -> Generic {
        while let Generic::Func(func) = at
            && let Some(outer) = self.around.get(&func)
        {
            at = *outer;
        }
        at
    }
}

impl Visitor for Calls {
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Call(func, type_args, _) => {
                self.add(Generic::Func(*func), type_args, expr.span);
            }
            // A function by its name has no type parameters. One that names itself, directly or through others, isn't around itself.
            ExprKind::Closure(func, _)
                if !self.around.contains_key(func)
                    && self.declares(self.by) != Generic::Func(*func) =>
            {
                self.around.insert(*func, self.by);
            }
            _ => {}
        }
        read::walk_expr(self, expr);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.add(Generic::Comp(usage.comp), &usage.type_args, usage.span);
        read::walk_comp_use(self, usage);
    }
}

/// Types further inside than this are only in a type that contains itself with other type arguments.
const DEEP: u32 = 32;

impl Checker<'_> {
    /// Notes the type arguments of something that shows views.
    pub fn gives_types(&mut self, type_args: &[TyId]) {
        self.gives_views |= type_args.iter().any(|ty| self.holds_view(*ty));
    }

    /// Reports calls whose type arguments put a view into a state.
    pub(super) fn kept_views(&mut self) {
        // Hardly any program gives a view for a type parameter, and only such a one is worth the work.
        if !self.gives_views {
            return;
        }
        // The type parameters of which a state holds something, each with one such state.
        let mut kept: Map<(Generic, u32), (CompId, CellId)> = Map::default();
        for comp in (0..self.program.comps.len()).map(|i| CompId(i as u32)) {
            let of = &self.program.comps[comp];
            if of.generics.is_empty() {
                continue;
            }
            let states = of.cells.iter_enumerated();
            let states = states.filter(|(_, cell)| matches!(cell.kind, CellKind::State(_)));
            let states: Vec<(CellId, TyId)> = states.map(|(id, cell)| (id, cell.ty)).collect();
            for (cell, ty) in states {
                for param in self.params_in(ty) {
                    let of = (Generic::Comp(comp), param);
                    kept.entry(of).or_insert((comp, cell));
                }
            }
        }
        if kept.is_empty() {
            return;
        }
        let calls = self.calls_with_types();
        // Those that hand their own type parameters on to such a one.
        loop {
            let before = kept.len();
            for given in &calls {
                for (i, ty) in given.type_args.iter().enumerate() {
                    if let Some(state) = kept.get(&(given.to, i as u32)).copied() {
                        for param in self.params_in(*ty) {
                            kept.entry((given.by, param)).or_insert(state);
                        }
                    }
                }
            }
            if kept.len() == before {
                break;
            }
        }
        for given in calls {
            if self.project.is_std(given.span.file) {
                continue;
            }
            let mut params = given.type_args.iter().enumerate();
            let found = params.find_map(|(i, ty)| {
                let state = kept.get(&(given.to, i as u32))?;
                self.holds_view(*ty).then_some((i, *ty, *state))
            });
            if let Some((i, ty, state)) = found {
                self.view_for_param(&given, i, ty, state);
            }
        }
    }

    fn view_for_param(&mut self, given: &Given, i: usize, ty: TyId, state: (CompId, CellId)) {
        let generics = match given.to {
            Generic::Comp(comp) => &self.program.comps[comp].generics,
            Generic::Func(func) => &self.program.funcs[func].generics,
        };
        let param = generics[i].name;
        let comp = &self.program.comps[state.0];
        let (of, cell) = (comp.name, &comp.cells[state.1]);
        let (name, at) = (cell.name, cell.span);
        let shown = self.show(ty);
        let mut diagnostic = Diagnostic::error(
            "state.view",
            given.span,
            format!(
                "`{param}` is a `{shown}` here, and the state `{name}` of `{of}` can't hold a `View`, which belongs to the place where it is made"
            ),
        );
        if !self.project.is_std(at.file) {
            diagnostic = diagnostic.label(at, "the state is here");
        }
        self.report(
            diagnostic
                .note("give it what the view shows, and a function that makes the view from it"),
        );
    }

    /// All places where something with type parameters is used.
    fn calls_with_types(&self) -> Vec<Given> {
        let mut calls = Calls {
            by: Generic::Comp(CompId(0)),
            found: Vec::new(),
            around: Map::default(),
        };
        for (id, comp) in self.program.comps.iter_enumerated() {
            calls.by = Generic::Comp(id);
            calls.component(comp);
        }
        for (id, func) in self.program.funcs.iter_enumerated() {
            // The type parameters of a component are those of its functions as well.
            calls.by = match func.owner {
                Some((comp, _)) => Generic::Comp(comp),
                None => Generic::Func(id),
            };
            calls.func(func);
        }
        let mut found = std::mem::take(&mut calls.found);
        for given in &mut found {
            given.by = calls.declares(given.by);
        }
        found
    }

    /// The type parameters of which values of a type hold something.
    fn params_in(&mut self, ty: TyId) -> Vec<u32> {
        let mut found = Vec::new();
        self.find_params(ty, DEEP, &mut Set::default(), &mut found);
        found
    }

    fn find_params(&mut self, ty: TyId, deep: u32, seen: &mut Set<TyId>, found: &mut Vec<u32>) {
        if deep == 0 || !seen.insert(ty) {
            return;
        }
        match self.kind(ty) {
            Ty::Param(i, _) => found.push(*i),
            // It only takes or makes one.
            Ty::Func { .. } => {}
            _ => {
                for part in self.parts_of(ty) {
                    self.find_params(part, deep - 1, seen, found);
                }
            }
        }
    }
}
