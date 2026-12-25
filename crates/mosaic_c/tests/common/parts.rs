//! Which functions of a program can be translated by themselves.

use mosaic_base::Idx;
use mosaic_c::services::Services;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, Program, Stmt, StmtKind};

/// Functions of the library that work on something of a component, on what is drawn, or on a test.
const OF_COMPONENTS: &[&str] = &[
    "canvas.",
    "child.",
    "found.",
    "router.",
    "testclock.",
    "testrandom.",
    "testview.",
];

/// Which functions can't run without a component around them, such as those that read tokens of a theme, or ask a service that something in the
/// program replaces. Those of tests and specs are among them, and those that call one of the library functions in `more`.
pub fn in_components(program: &Program, more: &[&str]) -> Vec<bool> {
    let services = Services::of(program, false);
    struct Found<'p> {
        program: &'p Program,
        services: &'p Services,
        needs_it: bool,
        calls: Vec<FuncId>,
    }
    impl Visitor for Found<'_> {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Cell(_)
                | ExprKind::Token(_)
                | ExprKind::ServiceCell(..)
                | ExprKind::Emit(..)
                | ExprKind::Reload(_)
                | ExprKind::ViewBlock(_)
                | ExprKind::MakeView(_)
                | ExprKind::MakeService(..)
                | ExprKind::Render(_)
                | ExprKind::SpecAttr(..)
                | ExprKind::SpecCall(..)
                | ExprKind::SpecSelf
                | ExprKind::SpecStateIs(..) => self.needs_it = true,
                ExprKind::Call(func, ..)
                | ExprKind::CallMut(func, ..)
                | ExprKind::Closure(func, _) => self.calls.push(*func),
                ExprKind::CallService(service, method, _) => {
                    let func = self.services.function(self.program, *service, *method);
                    self.needs_it |= func.is_none();
                    self.calls.extend(func);
                }
                _ => {}
            }
            read::walk_expr(self, e);
        }
        fn stmt(&mut self, stmt: &Stmt) {
            self.needs_it |= matches!(stmt.kind, StmtKind::Expect(_));
            read::walk_stmt(self, stmt);
        }
    }
    let mut callers = vec![Vec::new(); program.funcs.len()];
    let mut waiting = Vec::new();
    for (id, func) in program.funcs.iter_enumerated() {
        let mut found = Found {
            program,
            services: &services,
            needs_it: false,
            calls: Vec::new(),
        };
        match &func.body {
            FuncBody::Expr(body) => found.expr(body),
            FuncBody::Intrinsic(name) => {
                let name = name.as_str().to_ascii_lowercase();
                found.needs_it = (OF_COMPONENTS.iter().chain(more)).any(|of| name.starts_with(of));
            }
            _ => {}
        }
        for called in found.calls {
            callers[called.index()].push(id);
        }
        if found.needs_it {
            waiting.push(id);
        }
    }
    let mut all = vec![false; program.funcs.len()];
    while let Some(id) = waiting.pop() {
        if !std::mem::replace(&mut all[id.index()], true) {
            waiting.extend(&callers[id.index()]);
        }
    }
    all
}
