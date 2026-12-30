//! Which `let`s of view blocks may only be computed when a view asks for them.
//!
//! Such a `let` counts as read only where a view reads it, so one whose code would stop the program must not be computed before somebody asks:
//! `let share = 10 / (n - 3)` in front of `if n != 3 { Text("$share") }`. Most `let`s can't stop, or are read in any case. Those can be computed with the views
//! of their block, and be a variable.

use mosaic_base::{BitSet, Idx};

use crate::{
    BlockId, CellId, CellKind, Code, CompId, Component, Expr, ExprKind, Program, StmtKind, View,
    stops::value_can_stop,
    visit::{Visitor, read},
};

/// The `let`s of a block that have to wait until a view asks: they could stop the program, and nothing is certain to read them whenever the block is made or
/// updated. Those in [`Component::kept`] are never among them.
///
/// `is_safe` says about an operation on integers or a call of the library that it certainly doesn't stop the program, and `is_lazy` about a `let` of a block
/// around that it is only computed when it is read.
pub fn lazy(
    program: &Program,
    comp: CompId,
    block: BlockId,
    is_safe: &dyn Fn(&Expr) -> bool,
    is_lazy: &dyn Fn(CellId) -> bool,
) -> BitSet {
    let of = &program.comps[comp];
    let lets = &of.blocks[block].lets;
    // If all others have a value, except those in `lazy`.
    let can_stop = |cell: CellId, lazy: &BitSet| {
        let CellKind::Let(code) = &of.cells[cell].kind else {
            return false;
        };
        let has_value = |id: CellId| {
            let is_let = matches!(of.cells[id].kind, CellKind::Let(_));
            is_let && !lazy.contains(id.index()) && !is_lazy(id)
        };
        value_can_stop(program, comp, &code.expr, is_safe, &has_value)
    };
    let mut lazy = BitSet::new();
    for cell in lets {
        if !of.kept.contains(cell.index()) && can_stop(*cell, &lazy) {
            lazy.insert(cell.index());
        }
    }
    if lazy.is_empty() {
        return lazy;
    }
    let mut sure = Sure::default();
    sure.views(of, &of.blocks[block].views);
    for cell in lets.iter().rev() {
        if let CellKind::Let(code) = &of.cells[*cell].kind
            && (!lazy.contains(cell.index()) || sure.read.contains(cell.index()))
        {
            lazy.remove(cell.index());
            sure.code(code);
        }
    }
    // Some were only here because of another one, which has a value now.
    for cell in lets {
        if lazy.contains(cell.index()) {
            lazy.remove(cell.index());
            if can_stop(*cell, &lazy) {
                lazy.insert(cell.index());
            }
        }
    }
    lazy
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
