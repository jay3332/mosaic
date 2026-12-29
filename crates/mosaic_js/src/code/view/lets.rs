//! `let`s of blocks. Most are variables that are set with the views. One that could stop the program is computed when a view asks for it, if it isn't
//! certain that one does: `let share = 10 / (n - 3)` before `if n != 3 { … }`.

use mosaic_base::{Idx, Span};
use mosaic_ir::{BlockId, CellId, CellKind, Code, lets};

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
        let lazy = lets::lazy(program, comp, id, &|e| self.facts.is_safe(e), &|cell| {
            self.body.cells.is_lazy(cell)
        });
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
            self.call("whenAsked", vec![func], Span::default())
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
}
