//! Makes modules for [`super::run`] from programs.

use mosaic_base::{Idx, IndexVec, Span, Symbol};
use mosaic_ir::builder::{block, discard, make, place, stmt};
use mosaic_ir::*;
use mosaic_js::Options;
use mosaic_js::code::Gen;
use mosaic_js::js::Script;
use mosaic_js::js::tree::{Binary, Expr as E, Func as F, Item, Stmt as S, Var};
use mosaic_js::js::write::{Style, Text, write};

use super::values::Writer;

/// A number from the environment.
pub fn from_env(name: &str, or: u64) -> u64 {
    let value = std::env::var(name).ok();
    value.and_then(|s| s.parse().ok()).unwrap_or(or)
}

/// Adds a function that calls another one with constants. Of one that changes its first parameter, it gives that too.
pub fn add_call(program: &mut Program, id: FuncId, args: Vec<Expr>, name: &str) -> FuncId {
    let of = &program.funcs[id];
    let (ret, changes, at) = (of.ret, of.inout_self, of.span);
    // A stop in something of the library is where it is called.
    let make = |kind, ty| Expr {
        span: at,
        ..make(kind, ty)
    };
    let mut locals = IndexVec::new();
    let (body, ret) = if changes {
        let mut args = args.into_iter();
        let this = args.next().expect("what changes");
        let ty = this.ty;
        for (name, ty) in [("this", ty), ("result", ret)] {
            locals.push(Local {
                name: name.into(),
                ty,
                mutable: name == "this",
                span: Span::default(),
            });
        }
        let both = program.types.intern(Ty::Tuple(vec![ty, ret]));
        let target = place(LocalId::new(0), ty);
        let call = ExprKind::CallMut(id, vec![], Box::new(target), args.collect());
        let get = |id, ty| make(ExprKind::Local(LocalId::new(id)), ty);
        let mut stmts = vec![stmt(StmtKind::Let(LocalId::new(0), this))];
        if ret == TypeTable::VOID {
            stmts.push(discard(make(call, ret)));
            (block(stmts, get(0, ty)), ty)
        } else {
            stmts.push(stmt(StmtKind::Let(LocalId::new(1), make(call, ret))));
            let result = ExprKind::Tuple(vec![get(0, ty), get(1, ret)]);
            (block(stmts, make(result, both)), both)
        }
    } else {
        (make(ExprKind::Call(id, vec![], args), ret), ret)
    };
    let func = Func {
        name: name.into(),
        locals,
        captures: 0,
        params: 0,
        inout_self: false,
        is_async: false,
        ret,
        body: FuncBody::Expr(body),
        defaults: Vec::new(),
        ..program.funcs[id].clone()
    };
    program.funcs.push(func)
}

/// Statements that join the texts of values, for a function that gives the whole.
pub struct Texts {
    pub text: Var,
    pub stmts: Vec<S>,
}

impl Texts {
    pub fn new(writer: &mut Writer<'_>) -> Self {
        let text = writer.vars.add(Symbol::new("text"));
        Self {
            text,
            stmts: vec![S::variable(text, Some(E::str("")))],
        }
    }

    pub fn add(&mut self, writer: &mut Writer<'_>, ty: TyId, value: E) {
        let shown = E::call(writer.of(ty), vec![value], Span::default());
        for part in [shown, E::str(";")] {
            let sum = E::binary(Binary::Add, self.text.into(), part);
            let set = E::assign(self.text.into(), sum);
            self.stmts.push(S::expr(set));
        }
    }

    pub fn finish(mut self) -> E {
        let result = mosaic_js::js::tree::StmtKind::Return(Some(self.text.into()));
        self.stmts.push(S::new(result));
        F::arrow(vec![], self.stmts).into()
    }
}

fn put(script: &mut Script, items: Vec<(Var, E)>) {
    script
        .items
        .extend(items.into_iter().map(|(var, value)| Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        }));
}

/// The text of a module with these functions to run.
pub fn module(
    mut g: Gen<'_>,
    mut items: Vec<(Var, E)>,
    runs: Vec<E>,
    options: &Options,
) -> Result<Text, String> {
    let stopped = g.of_runtime("stopped");
    let set = E::assign(stopped.member("_by"), E::Undefined);
    let reset = F::arrow(vec![], vec![S::expr(set)]);
    for (name, value) in [("runs", E::Array(runs)), ("reset", reset.into())] {
        let var = g.script.vars.add(Symbol::new(name));
        g.script.exports.push((var, Symbol::new(name)));
        items.push((var, value));
    }
    put(&mut g.script, items);
    let script = g.script().map_err(|missing| format!("{missing:?}"))?;
    let style = Style {
        is_readable: options.is_dev,
        shortens_properties: options.is_release(),
        maps: true,
    };
    Ok(write(&script, style))
}
