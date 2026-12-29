//! `let`s of blocks. Most are variables that are set with the views. One that could stop the program is computed when a view asks for it, if it isn't
//! certain that one does: `let share = 10 / (n - 3)` before `if n != 3 { … }`.

use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::stops::value_can_stop;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, Component, Expr, ExprKind, StmtKind, View,
};

use crate::code::members::is_cheap;
use crate::code::{Gen, Want};
use crate::js::tree::StmtKind as Js;
use crate::js::{self, Stmt};

impl<'p> Gen<'p> {
    /// Declares the `let`s of a block. Those that functions read keep the value that they were set to with the views, also when something behind them has
    /// changed since.
    pub(super) fn start_lets(&mut self, id: BlockId) {
        let comp = self.current_comp();
        let program = self.program;
        let lazy = self.lazy_lets(comp, id);
        for cell in &program.comps[comp].blocks[id].lets {
            let of = &program.comps[comp].cells[*cell];
            let CellKind::Let(code) = &of.kind else {
                continue;
            };
            let bits = self.bits_of(code);
            if lazy.contains(cell.index()) {
                self.lazy_let(*cell, code, bits);
                continue;
            }
            let var = self.changing_var(of.name.as_str());
            // A function can read it after a collection that it came from has been changed in its place.
            let want = if program.comps[comp].kept.contains(cell.index()) {
                Want::Keep
            } else {
                Want::Read
            };
            let (mut stmts, value) = self.apart(|g| g.code(Some(comp), code, want));
            self.body.cells.bind(*cell, var.into());
            if bits == 0 {
                self.frame().make.extend(stmts);
                self.make(Stmt::constant(var, value));
                continue;
            }
            self.make(Stmt::variable(var, None));
            stmts.push(Stmt::expr(js::Expr::assign(var.into(), value)));
            self.piece(bits, stmts);
            self.frame().lets.push(*cell);
        }
    }

    /// Declares a `let` as a function that gives its value. It is computed once for each update in which somebody asks, or each time if that is cheap.
    fn lazy_let(&mut self, cell: CellId, code: &'p Code, bits: u32) {
        let comp = self.current_comp();
        let name = self.program.comps[comp].cells[cell].name.as_str();
        let (mut body, value) = self.apart(|g| g.code(Some(comp), code, Want::Read));
        let is_cheap = body.is_empty() && is_cheap(&code.expr, 12);
        body.push(Stmt::new(Js::Return(Some(value))));
        let func = js::Expr::from(js::Func::arrow(Vec::new(), body));
        let func = if is_cheap {
            func
        } else {
            self.call("lazy", vec![func], Span::default())
        };
        let var = self.var(name);
        self.make(Stmt::constant(var, func));
        let read = js::Expr::call(var.into(), Vec::new(), Span::default());
        self.body.cells.bind_lazy(cell, read);
        if bits == 0 {
            return;
        }
        if !is_cheap {
            let forget = vec![js::Expr::Bool(true)];
            let forget = js::Expr::call(var.into(), forget, Span::default());
            self.piece(bits, vec![Stmt::expr(forget)]);
        }
        // Another `let` that it is made from can be set by a piece.
        self.frame().lets.push(cell);
    }

    /// The `let`s of a block that are only computed when a view asks for them: they could stop the program, and nothing is certain to read them whenever the
    /// block is made or updated.
    fn lazy_lets(&self, comp: CompId, id: BlockId) -> BitSet {
        let of = &self.program.comps[comp];
        let lets = &of.blocks[id].lets;
        let mut lazy = BitSet::new();
        for cell in lets {
            if !of.kept.contains(cell.index()) && self.let_can_stop(comp, *cell, &lazy) {
                lazy.insert(cell.index());
            }
        }
        if lazy.is_empty() {
            return lazy;
        }
        let mut sure = Sure::default();
        sure.views(of, &of.blocks[id].views);
        for cell in lets.iter().rev() {
            if let CellKind::Let(code) = &of.cells[*cell].kind
                && (!lazy.contains(cell.index()) || sure.read.contains(cell.index()))
            {
                lazy.remove(cell.index());
                sure.code(code);
            }
        }
        // Some were only here because of another one, which is a variable now.
        for cell in lets {
            if lazy.contains(cell.index()) {
                lazy.remove(cell.index());
                if self.let_can_stop(comp, *cell, &lazy) {
                    lazy.insert(cell.index());
                }
            }
        }
        lazy
    }

    /// Whether computing a `let` could stop the program, if all others are variables besides those in `lazy` and in blocks around that are lazy too.
    fn let_can_stop(&self, comp: CompId, cell: CellId, lazy: &BitSet) -> bool {
        let CellKind::Let(code) = &self.program.comps[comp].cells[cell].kind else {
            return false;
        };
        let is_safe = |e: &Expr| self.facts.is_safe(e);
        let has_value = |id: CellId| !lazy.contains(id.index()) && !self.body.cells.is_lazy(id);
        value_can_stop(self.program, comp, &code.expr, &is_safe, &has_value)
    }
}

/// Finds cells that are certainly read when some code runs. Those that it doesn't find may be read all the same.
#[derive(Default)]
struct Sure {
    read: BitSet,
    /// What follows may not run.
    is_over: bool,
}

impl Sure {
    /// The views of a block, whenever it is made or updated. What is in other blocks doesn't count.
    fn views(&mut self, of: &Component, views: &[View]) {
        for view in views {
            match view {
                View::Node(node) => {
                    for attr in &node.attrs {
                        self.known(&attr.value);
                    }
                    self.views(of, &node.children);
                }
                // All of it waits for a size that it needs.
                View::Comp(usage) if usage.props.iter().any(|(_, code)| code.needs_size) => {}
                View::Comp(usage) => {
                    for (_, code) in &usage.props {
                        self.known(code);
                    }
                }
                View::If { cond: code, .. }
                | View::Match { value: code, .. }
                | View::For { iter: code, .. }
                | View::Slot { value: code, .. } => self.known(code),
                View::ProvideContext { value, .. } if value.needs_size => {}
                View::ProvideContext { value, body, .. } => {
                    self.known(value);
                    self.views(of, &of.blocks[*body].views);
                }
                // The values are only asked for when somebody needs the service.
                View::ProvideService { body, .. } => self.views(of, &of.blocks[*body].views),
            }
        }
    }

    /// Code that runs unless it waits for a size.
    fn known(&mut self, code: &Code) {
        if !code.needs_size {
            self.code(code);
        }
    }
}

impl Visitor for Sure {
    fn code(&mut self, code: &Code) {
        self.is_over = false;
        self.expr(&code.expr);
    }

    fn expr(&mut self, e: &Expr) {
        if self.is_over {
            return;
        }
        match &e.kind {
            ExprKind::Cell(id) => {
                self.read.insert(id.index());
            }
            // Only what stands first.
            ExprKind::And(first, _)
            | ExprKind::Or(first, _)
            | ExprKind::If(first, ..)
            | ExprKind::Match(first, _)
            | ExprKind::Is(first, _) => self.expr(first),
            ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::Convert(..)
            | ExprKind::Struct(_)
            | ExprKind::Field(..)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::Some(_)
            | ExprKind::List(_)
            | ExprKind::Map(_)
            | ExprKind::Concat(_)
            | ExprKind::Call(..) => read::walk_expr(self, e),
            ExprKind::Block(stmts, value) => {
                match (stmts.first().map(|stmt| &stmt.kind), value) {
                    (Some(StmtKind::Let(_, first)), _) => self.expr(first),
                    (None, Some(value)) => return self.expr(value),
                    _ => {}
                }
                self.is_over = true;
            }
            // It can leave.
            _ => self.is_over = true,
        }
    }
}
