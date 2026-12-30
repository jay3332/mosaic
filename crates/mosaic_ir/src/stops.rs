//! Whether the condition of a refinement type, or a value in the views of a component, could stop the program.
//!
//! A condition isn't true for a value with which it stops. Whoever asks for that has to catch the stop, which is slower than a plain call, and
//! can't take anything from what the condition did until then. Most conditions only compare, and need none of that.
//!
//! A value that views may need stops the program only when one of them reads it. If it can't stop, it may be computed before anybody asks.

use std::collections::HashSet;

use mosaic_base::{BitSet, Idx};

use crate::{
    BinaryOp, CellId, CellKind, CompId, Const, Expr, ExprKind, FuncBody, FuncId, Place, PlaceStep,
    Program, ServiceId, Stmt, StmtKind, Ty, TyId, UnaryOp, intrinsics,
    types_util::underlying,
    visit::{Visitor, read},
};

/// Whether running a condition could stop the program, as far as its code shows. `is_safe` says about an operation on integers or a call
/// of the library that it certainly doesn't, as [`Proofs::is_safe`](crate::proofs::Proofs::is_safe) does.
pub fn can_stop(program: &Program, condition: FuncId, is_safe: &dyn Fn(&Expr) -> bool) -> bool {
    let mut search = Search::new(program, is_safe, None);
    search.func(condition);
    search.found
}

/// Whether running a function could stop the program, or never end. Unlike [`can_stop`], it looks at each statement. `is_safe` is the same as there.
pub fn func_can_stop(program: &Program, func: FuncId, is_safe: &dyn Fn(&Expr) -> bool) -> bool {
    let mut search = Search::new(program, is_safe, None);
    search.has_blocks = true;
    search.func(func);
    search.found
}

/// Whether computing a value in the views of a component could stop the program, or never end. That counts for the cells too that are computed when
/// it reads them. `has_value` says of a cell that it isn't one of those, because it was computed before.
pub fn value_can_stop(
    program: &Program,
    comp: CompId,
    value: &Expr,
    is_safe: &dyn Fn(&Expr) -> bool,
    has_value: &dyn Fn(CellId) -> bool,
) -> bool {
    let mut search = Search::new(program, is_safe, Some((comp, has_value)));
    search.expr(value);
    search.found
}

/// The same for the value of a cell of the component.
pub fn cell_can_stop(
    program: &Program,
    comp: CompId,
    cell: CellId,
    is_safe: &dyn Fn(&Expr) -> bool,
) -> bool {
    let mut search = Search::new(program, is_safe, Some((comp, NOTHING)));
    search.read_cell(cell);
    search.found
}

/// Whether what is evaluated before the call of an `async computed` could stop the program, if its `inputs` have a value.
pub fn args_can_stop(
    program: &Program,
    comp: CompId,
    call: &Expr,
    inputs: &[CellId],
    is_safe: &dyn Fn(&Expr) -> bool,
) -> bool {
    let has_value = |id: CellId| inputs.contains(&id);
    let mut search = Search::new(program, is_safe, Some((comp, &has_value)));
    let (stmts, args) = before_call(call);
    stmts.iter().for_each(|stmt| search.stmt(stmt));
    args.iter().for_each(|arg| search.expr(arg));
    search.found
}

/// What is evaluated before a call: statements, which are there for arguments in another order than the parameters, and the arguments.
pub fn before_call(call: &Expr) -> (Vec<&Stmt>, &[Expr]) {
    let (mut stmts, mut call) = (Vec::new(), call);
    while let ExprKind::Block(before, Some(value)) = &call.kind {
        stmts.extend(before);
        call = value;
    }
    let args = match &call.kind {
        ExprKind::Call(_, _, args)
        | ExprKind::CallService(_, _, args)
        | ExprKind::CallValue(_, args)
        | ExprKind::Background(_, args) => &args[..],
        _ => &[],
    };
    (stmts, args)
}

/// No cell was computed before.
const NOTHING: &dyn Fn(CellId) -> bool = &|_| false;

struct Search<'a> {
    program: &'a Program,
    is_safe: &'a dyn Fn(&Expr) -> bool,
    /// For a value in views: whose they are, and which cells have their value.
    views: Option<(CompId, &'a dyn Fn(CellId) -> bool)>,
    /// Looks at each statement of a block.
    has_blocks: bool,
    /// Computed cells that were looked into.
    cells: BitSet,
    /// Cells of services that were looked into.
    services: HashSet<(ServiceId, u32)>,
    /// Functions that were looked into, and those of them of which nothing is left to look at.
    entered: BitSet,
    left: BitSet,
    globals: BitSet,
    found: bool,
}

impl<'a> Search<'a> {
    fn new(
        program: &'a Program,
        is_safe: &'a dyn Fn(&Expr) -> bool,
        views: Option<(CompId, &'a dyn Fn(CellId) -> bool)>,
    ) -> Self {
        Self {
            program,
            is_safe,
            has_blocks: views.is_some(),
            views,
            cells: BitSet::new(),
            services: HashSet::new(),
            entered: BitSet::new(),
            left: BitSet::new(),
            globals: BitSet::new(),
            found: false,
        }
    }

    fn func(&mut self, id: FuncId) {
        let at = id.index();
        if !self.entered.insert(at) {
            // One that calls itself may do so too often.
            self.found |= !self.left.contains(at);
            return;
        }
        match &self.program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.func(self.program.kernels[*kernel].reference),
            _ => self.found = true,
        }
        self.left.insert(at);
    }

    fn stops(&mut self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Const(_)
            | ExprKind::Local(_)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Is(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Field(..)
            | ExprKind::Convert(..)
            | ExprKind::None
            | ExprKind::Some(_)
            | ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::List(_)
            | ExprKind::Unary(UnaryOp::Not, _) => false,
            // In views, `stmt` looks at each of them.
            ExprKind::Block(stmts, _) => !self.has_blocks && !stmts.is_empty(),
            ExprKind::Concat(_)
            | ExprKind::Map(_)
            | ExprKind::Token(_)
            | ExprKind::ViewBlock(_)
            | ExprKind::Try { .. }
                if self.views.is_some() =>
            {
                false
            }
            // Whoever gets it may call it.
            ExprKind::Closure(id, _) if self.views.is_some() => {
                self.func(*id);
                false
            }
            ExprKind::CallMut(id, ..) if self.views.is_some() => self.call(*id, e),
            ExprKind::Cell(id) if self.views.is_some() => {
                self.read_cell(*id);
                false
            }
            ExprKind::Global(id) => {
                if self.globals.insert(id.index()) {
                    self.expr(&self.program.globals[*id].value.expr);
                }
                false
            }
            ExprKind::Unary(UnaryOp::Neg, a) => !is_float(self.program, a.ty) && !(self.is_safe)(e),
            ExprKind::Binary(BinaryOp::Div | BinaryOp::Rem, _, by) if is_plain_divisor(by) => false,
            ExprKind::Binary(op, a, _) => {
                !never_stops(self.program, *op, a.ty) && !(self.is_safe)(e)
            }
            ExprKind::Call(id, ..) => self.call(*id, e),
            _ => true,
        }
    }

    /// Whether calling a function could stop the program by itself. What it does is looked at right away.
    fn call(&mut self, id: FuncId, e: &Expr) -> bool {
        if let FuncBody::Intrinsic(name) = &self.program.funcs[id].body {
            return intrinsics::info(name.as_str()).stops && !(self.is_safe)(e);
        }
        self.func(id);
        false
    }

    /// Looks at what a cell is computed from, if somebody has to compute it for whoever reads it.
    fn read_cell(&mut self, id: CellId) {
        let Some((comp, has_value)) = self.views else {
            return;
        };
        if has_value(id) || !self.cells.insert(id.index()) {
            return;
        }
        let of = &self.program.comps[comp];
        match &of.cells[id].kind {
            CellKind::Computed(code) | CellKind::Let(code) => self.expr(&code.expr),
            CellKind::Prop => {
                let mut props = of.props.iter().filter(|prop| prop.cell == id);
                if let Some(code) = props.find_map(|prop| prop.default.as_ref()) {
                    self.expr(&code.expr);
                }
            }
            CellKind::Service(service, index) => self.read_service(*service, *index),
            _ => {}
        }
    }

    /// The same for a cell of a service, in everything that could be provided for it.
    fn read_service(&mut self, service: ServiceId, index: u32) {
        if !self.services.insert((service, index)) {
            return;
        }
        for (comp, of) in self.program.comps.iter_enumerated() {
            let Some(own) = of.implements.as_ref().filter(|own| own.service == service) else {
                continue;
            };
            let views = self.views.replace((comp, NOTHING));
            let cells = std::mem::take(&mut self.cells);
            self.read_cell(own.cells[index as usize]);
            (self.views, self.cells) = (views, cells);
        }
    }
}

impl Visitor for Search<'_> {
    fn stmt(&mut self, s: &Stmt) {
        self.found |= match &s.kind {
            StmtKind::Let(..)
            | StmtKind::LetPattern(..)
            | StmtKind::Assign(..)
            | StmtKind::Expr(_)
            | StmtKind::Return(_)
            | StmtKind::Break
            | StmtKind::Continue
            | StmtKind::For { .. } => false,
            StmtKind::AssignOp(op, place, _) => !never_stops(self.program, *op, place.ty),
            // It may never end.
            _ => true,
        };
        if !self.found {
            read::walk_stmt(self, s);
        }
    }

    fn place(&mut self, place: &Place) {
        self.found |= (place.path.iter()).any(|step| matches!(step, PlaceStep::Index(_)));
        read::walk_place(self, place);
    }

    fn expr(&mut self, e: &Expr) {
        if !self.found && self.stops(e) {
            self.found = true;
        }
        if !self.found {
            read::walk_expr(self, e);
        }
    }
}

/// An integer that every other one can be divided by.
fn is_plain_divisor(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Const(Const::Int(by)) if by != 0 && by != -1)
}

pub(crate) fn is_float(program: &Program, ty: TyId) -> bool {
    match program.types.get(underlying(program, ty)) {
        Ty::Float | Ty::Float32 => true,
        Ty::Dim(dim) => *dim != crate::Dim::Bytes,
        _ => false,
    }
}

/// Whether `a op b` with an `a` of this type never stops the program.
pub(crate) fn never_stops(program: &Program, op: BinaryOp, ty: TyId) -> bool {
    use BinaryOp::*;
    matches!(op, Eq | Ne | Lt | Le | Gt | Ge | BitAnd | BitOr | BitXor) || is_float(program, ty)
}
