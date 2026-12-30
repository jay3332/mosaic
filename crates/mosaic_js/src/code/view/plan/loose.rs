//! Views that are values in places where nobody follows them: in a list, in a state, as an argument of a function. They can be wherever such a value is shown.

use std::collections::{HashMap, HashSet};

use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, Cell, CellKind, CompId, Expr, ExprKind, FuncBody, Program, Stmt, StmtKind, Ty, TyId,
    TypeTable, View,
};

use super::{Plan, What, address, is_view};

/// By type: what a value can be that isn't followed.
pub(super) type Loose = HashMap<TyId, Vec<What>>;

/// The type by which such a value is found: that of the function for one that gives views, and that of views for any other.
pub(super) fn key(program: &Program, ty: TyId) -> TyId {
    match program.types.get(ty) {
        Ty::Optional(inner) => key(program, *inner),
        Ty::Func { .. } => ty,
        _ => TypeTable::VIEW,
    }
}

/// What values of one type can be: views, and values of other types that nobody follows either.
#[derive(Default)]
struct Found {
    views: Vec<What>,
    others: Vec<TyId>,
}

struct Values<'a, 'p> {
    plan: &'a Plan<'p>,
    /// The component of the code. Code outside of components has neither cells nor blocks, so there it doesn't matter.
    comp: CompId,
    /// What `return` gives is found from the calls of the function.
    follows_results: bool,
    /// Expressions that are found from where their value is used, by address.
    followed: HashSet<usize>,
    found: HashMap<TyId, Found>,
}

impl Values<'_, '_> {
    fn follow(&mut self, e: &Expr) {
        if !self.followed.insert(address(e)) {
            return;
        }
        match &e.kind {
            ExprKind::If(_, then, or_else) => {
                self.follow(then);
                or_else.iter().for_each(|e| self.follow(e));
            }
            ExprKind::Match(_, arms) => arms.iter().for_each(|arm| self.follow(&arm.body)),
            ExprKind::Some(e)
            | ExprKind::Convert(_, e)
            | ExprKind::Block(_, Some(e))
            | ExprKind::CallValue(e, _) => self.follow(e),
            _ => {}
        }
    }

    fn add(&mut self, ty: TyId, e: &Expr) {
        let (views, others) = self.plan.values(self.comp, e);
        let found = self.found.entry(ty).or_default();
        for view in views {
            if !found.views.contains(&view) {
                found.views.push(view);
            }
        }
        for other in others {
            if !found.others.contains(&other) {
                found.others.push(other);
            }
        }
    }
}

impl Visitor for Values<'_, '_> {
    fn view(&mut self, block: BlockId, view: &View) {
        if let View::Slot { value, .. } = view {
            self.follow(&value.expr);
        }
        walk::walk_view(self, block, view);
    }

    fn cell_decl(&mut self, cell: &Cell) {
        if let CellKind::Computed(code) | CellKind::Let(code) = &cell.kind {
            self.follow(&code.expr);
        }
        walk::walk_cell(self, cell);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Return(Some(e)) = &stmt.kind
            && self.follows_results
        {
            self.follow(e);
        }
        walk::walk_stmt(self, stmt);
    }

    fn expr(&mut self, e: &Expr) {
        let program = self.plan.program;
        match &e.kind {
            ExprKind::CallValue(callee, _) => self.follow(callee),
            // What a function of the browser gets, as `map` does, it can call.
            ExprKind::Call(id, _, args)
                if !matches!(program.funcs[*id].body, FuncBody::Expr(_)) =>
            {
                for arg in args.iter().filter(|arg| is_view(program, arg.ty)) {
                    self.add(TypeTable::VIEW, arg);
                }
            }
            _ => {}
        }
        if is_view(program, e.ty) && !self.followed.contains(&address(e)) {
            self.follow(e);
            self.add(key(program, e.ty), e);
        }
        walk::walk_expr(self, e);
    }
}

/// Finds them all.
pub(super) fn find(plan: &Plan<'_>) -> Loose {
    let program = plan.program;
    let mut values = Values {
        plan,
        comp: CompId(0),
        follows_results: false,
        followed: HashSet::new(),
        found: HashMap::new(),
    };
    let given = plan.given.values().flatten().map(|(_, value)| *value);
    for value in given.chain(plan.bound.values().copied()) {
        values.follow(value);
    }
    let comps: HashSet<CompId> = plan.comps.iter().copied().collect();
    let can_run = |comp: CompId| comps.contains(&comp) || !plan.is_shown(comp);
    for func in &program.funcs {
        let owner = func.owner.map(|(comp, _)| comp);
        if !owner.is_none_or(can_run) {
            continue;
        }
        values.comp = owner.unwrap_or(CompId(0));
        // The caller of a service doesn't know whose function it is.
        values.follows_results = owner.is_none_or(|comp| plan.is_shown(comp)) && !func.is_async;
        if let FuncBody::Expr(body) = &func.body
            && values.follows_results
        {
            values.follow(body);
        }
        walk::walk_func(&mut values, func);
    }
    for (id, comp) in program.comps.iter_enumerated() {
        if can_run(id) {
            values.comp = id;
            walk::walk_component(&mut values, comp);
        }
    }
    values.comp = CompId(0);
    let codes = program.globals.iter().map(|global| &global.value);
    let codes = codes.chain(program.contexts.iter().map(|context| &context.default));
    let of_tests = program.tests.iter().flat_map(|test| {
        let services = test.services.iter().map(|(_, code)| code);
        services.chain(test.contexts.iter().map(|(_, code)| code))
    });
    for code in codes.chain(of_tests) {
        values.code(code);
    }
    let found = values.found;
    let all = |ty: &TyId| {
        let mut types = vec![*ty];
        let mut views = Vec::new();
        let mut next = 0;
        while let Some(of) = types.get(next).map(|ty| found.get(ty)) {
            next += 1;
            for view in of.iter().flat_map(|of| &of.views) {
                if !views.contains(view) {
                    views.push(*view);
                }
            }
            for ty in of.iter().flat_map(|of| &of.others) {
                if !types.contains(ty) {
                    types.push(*ty);
                }
            }
        }
        (*ty, views)
    };
    found.keys().map(all).collect()
}
