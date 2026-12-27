//! What code of a component looks at, so that it runs again when that changes.
//!
//! [`mosaic_ir::effects`] knows which cells code reads. Views also have to know of the services whose functions it calls, and of the theme. Code that
//! calls functions which a cell has kept also reads the fact of [`mosaic_ir::answers`].

use std::collections::BTreeSet;

use mosaic_base::{BitSet, Idx};
use mosaic_ir::answers::{self, Answers};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Block, CellId, CellKind, CompId, Expr, ExprKind, FuncBody, FuncId, Place, PlaceRoot, Program,
    ServiceId, Stmt, StmtKind, TokenId,
};

use crate::context::Cx;
use crate::maps::HashSet;

/// What some code reads, directly and through everything that it calls.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Reads {
    /// Cells of the component. For a computed one, also those that it is computed from.
    pub cells: BitSet,
    /// Services of which it calls functions.
    pub services: BTreeSet<ServiceId>,
    /// Values of the theme.
    pub theme: bool,
    /// The width of the instance, for a condition of a style.
    pub width: bool,
}

impl Reads {
    /// Only the width.
    pub fn width() -> Self {
        Self {
            width: true,
            ..Self::default()
        }
    }
}

struct Scan<'c, 'p> {
    cx: &'c Cx<'p>,
    program: &'p Program,
    comp: Option<CompId>,
    found: Reads,
    funcs: HashSet<FuncId>,
}

/// What an expression of a component reads.
pub(crate) fn of(cx: &Cx, comp: CompId, expr: &Expr) -> Reads {
    let mut scan = Scan::new(cx, comp);
    scan.code(expr);
    scan.found
}

/// What the program has to compute for the value of a slot. Tokens are left to the scene.
pub(crate) fn of_slot(cx: &Cx, comp: CompId, expr: &Expr, may_miss: bool) -> Reads {
    let mut scan = Scan::new(cx, comp);
    each_computed(expr, may_miss, &mut |_| {}, &mut |e| scan.code(e));
    scan.found
}

/// Whether a value is that of a token, or of one of several.
pub(crate) fn is_token(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Token(_) => true,
        ExprKind::Some(of) => is_token(of),
        ExprKind::Block(stmts, Some(value)) => stmts.is_empty() && is_token(value),
        ExprKind::If(_, a, Some(b)) => is_token(a) && is_token(b),
        _ => false,
    }
}

/// The only token that a value can be.
pub(crate) fn token_of(e: &Expr) -> Option<TokenId> {
    match &e.kind {
        ExprKind::Token(token) => Some(*token),
        ExprKind::Some(of) => token_of(of),
        ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => token_of(value),
        _ => None,
    }
}

/// Whether an `if` in the value of a slot becomes one around the slot, so that a token in it stays one.
pub(crate) fn chooses_token(cond: &Expr, then: &Expr, or_else: &Expr, may_miss: bool) -> bool {
    !may_miss
        && (is_token(then) || is_token(or_else))
        && !matches!(cond.kind, ExprKind::Is(..) | ExprKind::And(..))
}

/// Calls `tokens` with the tokens that the value of a slot can be, and `look` with all that has to be computed for it.
pub(crate) fn each_computed(
    e: &Expr,
    may_miss: bool,
    tokens: &mut dyn FnMut(TokenId),
    look: &mut dyn FnMut(&Expr),
) {
    match &e.kind {
        ExprKind::Block(stmts, Some(value)) if stmts.is_empty() => {
            each_computed(value, may_miss, tokens, look);
        }
        ExprKind::If(cond, a, Some(b)) if chooses_token(cond, a, b, may_miss) => {
            look(cond);
            each_computed(a, may_miss, tokens, look);
            each_computed(b, may_miss, tokens, look);
        }
        _ => match token_of(e) {
            Some(token) => tokens(token),
            None => look(e),
        },
    }
}

/// What a cell stands for: itself, and everything that its value is computed from.
pub(crate) fn of_cell(cx: &Cx, comp: CompId, cell: CellId) -> Reads {
    let mut scan = Scan::new(cx, comp);
    scan.cell(cell);
    scan.found
}

/// What a function reads.
pub(crate) fn of_func(cx: &Cx, comp: CompId, func: FuncId) -> Reads {
    let mut scan = Scan::new(cx, comp);
    scan.called(func);
    scan.asks(|answers| answers.follows_call(func));
    scan.found
}

/// Whether nothing can come from a block of a component as a value.
pub(crate) fn is_empty(block: &Block) -> bool {
    block.views.is_empty() && block.params.is_empty()
}

/// Whether a value is a view that needs the instance in whose component it is written.
fn has_block(program: &Program, comp: CompId, expr: &Expr) -> bool {
    struct Find<'p>(&'p Program, CompId, bool);
    impl Visitor for Find<'_> {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::ViewBlock(block) = e.kind {
                self.2 |= !is_empty(&self.0.comps[self.1].blocks[block]);
            }
            read::walk_expr(self, e);
        }
    }
    let mut find = Find(program, comp, false);
    find.expr(expr);
    find.2
}

/// The code that gives a property its value when nobody else does, if only the instance can compute it: the value can change, or it is a
/// view with blocks.
pub(crate) fn changing_default<'p>(
    cx: &Cx<'p>,
    comp: CompId,
    cell: CellId,
) -> Option<&'p mosaic_ir::Code> {
    let program = cx.program;
    let prop = program.comps[comp].props.iter().find(|p| p.cell == cell)?;
    prop.default.as_ref().filter(|code| {
        of(cx, comp, &code.expr) != Reads::default() || has_block(program, comp, &code.expr)
    })
}

impl<'c, 'p> Scan<'c, 'p> {
    fn new(cx: &'c Cx<'p>, comp: CompId) -> Self {
        Self {
            cx,
            program: cx.program,
            comp: Some(comp),
            found: Reads::default(),
            funcs: HashSet::default(),
        }
    }

    fn code(&mut self, expr: &Expr) {
        self.expr(expr);
        if let Some(comp) = self.comp {
            self.asks(|answers| answers.follows(self.program, comp, expr));
        }
    }

    /// Notes the fact about functions that cells keep, if this says that the code follows it.
    fn asks(&mut self, follows: impl FnOnce(&Answers) -> bool) {
        if let Some(comp) = self.comp
            && let Some(answers) = self.cx.effects.answers()
            && let Some(fact) = answers::fact_of(&self.program.comps[comp])
            && follows(answers)
        {
            self.found.cells.insert(fact.index());
        }
    }

    fn cell(&mut self, id: CellId) {
        let Some(comp) = self.comp else { return };
        if !self.found.cells.insert(id.index()) {
            return;
        }
        let program = self.program;
        let code = match &program.comps[comp].cells[id].kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            CellKind::Prop => program.comps[comp]
                .props
                .iter()
                .find(|p| p.cell == id)
                .and_then(|p| p.default.as_ref()),
            _ => None,
        };
        if let Some(code) = code {
            self.code(&code.expr);
        }
    }

    fn called(&mut self, id: FuncId) {
        if !self.funcs.insert(id) {
            return;
        }
        let program = self.program;
        match &program.funcs[id].body {
            FuncBody::Expr(body) => self.expr(body),
            FuncBody::Kernel(kernel) => self.called(program.kernels[*kernel].reference),
            _ => {}
        }
    }
}

impl Visitor for Scan<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Cell(cell) => self.cell(*cell),
            ExprKind::Token(_) => self.found.theme = true,
            ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) | ExprKind::Closure(func, _) => {
                self.called(*func)
            }
            ExprKind::CallService(service, ..) | ExprKind::ServiceCell(service, _) => {
                self.found.services.insert(*service);
            }
            ExprKind::CheckRefined(id, _) => self.called(self.program.refined[*id].condition),
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
        let place = match &s.kind {
            StmtKind::Assign(place, _) if !place.path.is_empty() => Some(place),
            StmtKind::AssignOp(_, place, _) => Some(place),
            _ => None,
        };
        if let Some(Place {
            root: PlaceRoot::Cell(cell),
            ..
        }) = place
        {
            self.cell(*cell);
        }
        read::walk_stmt(self, s);
    }
}
