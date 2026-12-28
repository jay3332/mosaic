//! Functions with `mutating` parameters: what they may be, and how they get the form that everything after the checker
//! knows, with one first parameter that is changed in place.

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol};
use mosaic_ir::visit::write::{self, VisitorMut};
use mosaic_ir::{
    Expr, ExprKind, FuncBody, FuncId, Local, LocalId, Place, PlaceRoot, PlaceStep, Ty, TyId,
};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::decl::Owner;

impl<'a> Checker<'a> {
    /// Whether a function changes something that its caller lends.
    pub fn is_lending(&self, func: FuncId) -> bool {
        let source = self.funcs[func].source.func();
        source.is_some_and(|ast| ast.params.iter().any(|param| param.is_mutating))
    }

    /// Reports `mutating` in front of a parameter where nothing can be lent.
    pub fn no_lending(&mut self, param: &'a ast::Param, what: &str) {
        if !param.is_mutating {
            return;
        }
        let word = self.changes_word(param);
        let whole = Span::new(word.file, word.start, param.name.span.start);
        self.report(
            Diagnostic::error(
                "lend.parameter",
                word,
                format!("{what} can't change what it is given"),
            )
            .note("only a function without `async` that is called by its name can have a `mutating` parameter")
            .fix(FixStatus::Likely, "remove `mutating`", whole, ""),
        );
    }

    /// The word in front of a parameter.
    fn changes_word(&self, param: &ast::Param) -> Span {
        let name = param.name.span;
        let text = &self.project.sources.file(name.file).text[..name.start as usize];
        let start = text.rfind("mutating").map_or(name.start, |at| at as u32);
        Span::new(name.file, start, start + "mutating".len() as u32)
    }

    /// The rules for a function with `mutating` parameters.
    pub(super) fn lending(&mut self, id: FuncId, ast: &'a ast::Func) {
        let what = match self.funcs[id].owner {
            _ if ast.is_async => {
                for param in ast.params.iter().filter(|param| param.is_mutating) {
                    let word = self.changes_word(param);
                    let (func, name) = (ast.name.name, param.name.name);
                    self.report(
                        Diagnostic::error(
                            "lend.waits",
                            word,
                            format!("`{func}` can wait, and nothing can be lent meanwhile"),
                        )
                        .note(format!(
                            "take it and give it back: `{name} = await {func}({name})`"
                        )),
                    );
                }
                return;
            }
            Owner::Trait(_) => "a function of a trait",
            Owner::Service(_) => "a function of a service",
            Owner::Extern(_) => "a function of a library",
            Owner::Component(_) => "a function of a component",
            _ if ast.is_const => "a `const` function",
            _ => {
                for param in ast.params.iter().filter(|param| param.is_mutating) {
                    if let Some(default) = &param.default {
                        self.report(Diagnostic::error(
                            "lend.parameter",
                            default.span,
                            "a parameter that changes what the caller has needs an argument in each call, so it has no default value",
                        ));
                    }
                }
                return;
            }
        };
        for param in &ast.params {
            self.no_lending(param, what);
        }
    }

    /// Puts what a function changes into its first parameter.
    pub(super) fn join_lent(&mut self) {
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            if !self.is_lending(id) {
                continue;
            }
            let ast = self.funcs[id].source.func().expect("it has parameters");
            let func = &self.program.funcs[id];
            let count = func.params as usize;
            let own = usize::from(func.locals.raw.first().is_some_and(|l| l.name == "self"));
            let changed: Vec<usize> = (0..count)
                .filter(|i| match i.checked_sub(own) {
                    None => ast.is_mutating,
                    Some(param) => ast.params.get(param).is_some_and(|p| p.is_mutating),
                })
                .collect();
            let name = func.name.as_str();
            let name = Symbol::new(name.rsplit('.').next().unwrap_or(name));
            let head = crate::index::func_signature(&self.program, id, name);
            self.index.heads.insert(id, head);
            let tuple = (changed.len() > 1).then(|| {
                let locals = &self.program.funcs[id].locals;
                let parts = changed.iter().map(|i| locals.raw[*i].ty).collect();
                self.ty(Ty::Tuple(parts))
            });
            join(&mut self.program.funcs[id], &changed, tuple);
        }
    }

    /// A state can be lent to a function that has no effects: another one could change the state meanwhile.
    pub(super) fn lent_to_effects(&mut self) {
        for (func, cell, comp, span) in std::mem::take(&mut self.lent_states) {
            let of = &self.program.funcs[func];
            if of.is_pure {
                continue;
            }
            let Some(comp) = comp else { continue };
            let state = self.program.comps[comp].cells[cell].name;
            let name = self.func_name(func);
            self.report(
                Diagnostic::error(
                    "lend.place",
                    span,
                    format!("`{name}` has effects, so it could change `{state}` while it has it"),
                )
                .note(format!(
                    "lend a copy, and give the state its value afterwards: `var now = {state}`"
                )),
            );
        }
    }
}

/// Moves the parameters that change to the front, as a tuple if there are several.
fn join(func: &mut mosaic_ir::Func, changed: &[usize], tuple: Option<TyId>) {
    let count = func.params as usize;
    let mut new = vec![Name::Local(LocalId(0)); func.locals.len()];
    let mut locals: IndexVec<LocalId, Local> = IndexVec::new();
    let mut defaults = vec![None];
    match (tuple, changed) {
        (Some(ty), _) => {
            for (part, old) in changed.iter().enumerate() {
                new[*old] = Name::Part(part as u32, func.locals.raw[*old].ty);
            }
            locals.push(Local {
                name: Symbol::new("changed"),
                ty,
                mutable: true,
                span: func.span,
            });
        }
        (None, [only]) => _ = locals.push(func.locals.raw[*only].clone()),
        (None, _) => return,
    }
    for (i, local) in func.locals.raw.iter().enumerate() {
        if changed.contains(&i) {
            continue;
        }
        new[i] = Name::Local(locals.push(local.clone()));
        if i < count {
            defaults.push(func.defaults.get(i).cloned().flatten());
        }
    }
    func.locals = locals;
    func.params = defaults.len() as u32;
    func.defaults = defaults;
    func.inout_self = true;
    if let FuncBody::Expr(body) = &mut func.body {
        let whole = tuple;
        Rename { new, whole }.expr(body);
    }
}

/// What a local is called afterwards.
#[derive(Clone, Copy)]
enum Name {
    Local(LocalId),
    /// A part of the first parameter, with its type.
    Part(u32, TyId),
}

struct Rename {
    new: Vec<Name>,
    /// The type of the first parameter, if it is a tuple.
    whole: Option<TyId>,
}

impl VisitorMut for Rename {
    fn local(&mut self, id: &mut LocalId) {
        if let Name::Local(new) = self.new[id.0 as usize] {
            *id = new;
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Local(id) = e.kind
            && let (Name::Part(part, _), Some(ty)) = (self.new[id.0 as usize], self.whole)
        {
            let whole = Expr::new(ExprKind::Local(LocalId(0)), ty, e.span);
            e.kind = ExprKind::Field(Box::new(whole), part);
            return;
        }
        write::walk_expr(self, e);
    }

    fn place(&mut self, place: &mut Place) {
        if let PlaceRoot::Local(id) = place.root
            && let Name::Part(part, _) = self.new[id.0 as usize]
        {
            for step in &mut place.path {
                if let PlaceStep::Index(at) | PlaceStep::Key(at) = step {
                    self.expr(at);
                }
            }
            place.root = PlaceRoot::Local(LocalId(0));
            place.path.insert(0, PlaceStep::Field(part));
            return;
        }
        write::walk_place(self, place);
    }
}
