//! The list of the tests of a program, with what each of them gives to itself by `with`.

use mosaic_base::Symbol;
use mosaic_ir::{Code, ExprKind, Test, Ty};

use super::{Gen, Want};
use crate::js;
use crate::js::Stmt;
use crate::js::tree::{Prop, StmtKind};

impl<'p> Gen<'p> {
    /// Exports the tests as a list of `[name, function, with]`, and what runs one: `runTest(test[1], test[2])`.
    pub fn tests(&mut self) {
        let mut entries = Vec::with_capacity(self.program.tests.len());
        for test in &self.program.tests {
            let mut entry = vec![js::Expr::str(&test.name), self.steps_of(test)];
            if !test.services.is_empty() || !test.contexts.is_empty() {
                entry.push(self.given(test));
            }
            entries.push(js::Expr::Array(entry));
        }
        let var = self.var("tests");
        let list = js::Expr::Array(entries);
        self.script.start.push(js::Stmt::constant(var, list));
        let run = self.runtime.var(&mut self.script.vars, "runTest");
        for (var, name) in [(var, "tests"), (run, "runTest")] {
            self.script.exports.push((var, Symbol::new(name)));
        }
        // What the views need, which are known when everything is there.
        self.finish();
        let themes = self.start_themes();
        self.finish();
        let listeners = self.listeners();
        self.script.start.extend(themes);
        self.script.start.extend(listeners);
    }

    /// The function of a test. One with parameters gets what stands in for services.
    fn steps_of(&mut self, test: &'p Test) -> js::Expr {
        let func = &self.program.funcs[test.func];
        if func.params == 0 {
            return self.func_var(test.func).into();
        }
        let up = self.var("up");
        let outer = (self.body.owner.replace(up.into()), self.at);
        self.at = test.span;
        let (mut stmts, call) = self.apart(|g| {
            let params = func.locals.iter().take(func.params as usize);
            let mut stand_ins = Vec::with_capacity(func.params as usize);
            for param in params {
                if let Ty::Service(service, _) = g.program.types.get(param.ty) {
                    stand_ins.push(g.service_of(*service));
                }
            }
            g.call_with(test.func, stand_ins, func.ret, test.span)
        });
        stmts.push(Stmt::new(StmtKind::Return(Some(call))));
        (self.body.owner, self.at) = outer;
        js::Func::arrow(vec![up], stmts).into()
    }

    /// What stands after `with`: a function that puts it in the scope of the owner that it gets. All values are computed at once, but services
    /// are made when somebody asks for them.
    fn given(&mut self, test: &'p Test) -> js::Expr {
        let up = self.var("up");
        let outer = (self.body.owner.replace(up.into()), self.at);
        self.at = test.span;
        let (stmts, ()) = self.apart(|g| {
            let mut makes = Vec::with_capacity(test.services.len());
            for (id, code) in &test.services {
                makes.push(Prop::Named(g.service_name(*id), g.given_service(code)));
            }
            let mut contexts = Vec::with_capacity(test.contexts.len());
            for (id, code) in &test.contexts {
                let value = g.code(None, code, Want::Keep);
                contexts.push((*id, g.stable("value", value)));
            }
            if !makes.is_empty() {
                let args = vec![up.into(), js::Expr::Object(makes)];
                let call = g.call("serve", args, test.span);
                g.out.push(Stmt::expr(call));
            }
            for (id, value) in contexts {
                let call = if let Some(name) = g.program.contexts[id].setting() {
                    g.setting(name, value)
                } else {
                    let name = js::Expr::Str(g.context_name(id).text);
                    g.call("provide", vec![up.into(), name, value], test.span)
                };
                g.out.push(Stmt::expr(call));
            }
        });
        (self.body.owner, self.at) = outer;
        js::Func::arrow(vec![up], stmts).into()
    }

    /// The function that makes the implementation of a service, whose properties are computed before.
    fn given_service(&mut self, code: &'p Code) -> js::Expr {
        self.with_code(None, code, |g| {
            let up = g.var("up");
            let ExprKind::MakeService(comp, given) = &code.expr.kind else {
                let instance = g.value(&code.expr, Want::Read);
                let instance = g.stable("service", instance);
                return js::Func::giving(Vec::new(), instance).into();
            };
            let mut values = Vec::with_capacity(given.len());
            for (cell, value) in given {
                let value = g.value(value, Want::Keep);
                values.push((*cell, g.stable("value", value)));
            }
            let outer = g.body.owner.replace(up.into());
            let (mut stmts, instance) = g.apart(|g| g.instance_with(*comp, &mut values));
            g.body.owner = outer;
            stmts.push(Stmt::new(StmtKind::Return(Some(instance))));
            js::Func::arrow(vec![up], stmts).into()
        })
    }
}
