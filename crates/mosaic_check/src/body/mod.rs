//! Checking code, and turning it into the intermediate representation in the same step.
//!
//! [`Body`] goes through a function, constant or default once. An expression is looked at with the type that is expected
//! there, if there is one, and gives an [`mosaic_ir::Expr`] with its own type; [`Body::check`] converts it to the expected
//! one. The rules are chapters 4 to 6 of the specification.
//!
//! What the names around the code mean comes from an [`Instance`] if the code belongs to a component or service.

mod assigned;
mod async_;
mod call;
mod control;
mod convert;
mod expr;
mod infer;
mod instance;
mod lambda;
mod members;
mod mismatch;
mod names;
mod ops;
mod optional;
mod pattern;
mod place;
mod proof;
mod simple;
mod stmt;
mod text;

use std::rc::Rc;

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol, define_index};
use mosaic_ir::{
    Code, ContextId, Expr, ExprKind, FuncBody, FuncId, GenericParam, GlobalId, Local, LocalId,
    StmtKind, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

pub(crate) use instance::Instance;
pub(crate) use simple::Default as DefaultValue;

use crate::checker::{Checker, GlobalState, Mention};
use crate::decl::{DefaultOf, FuncInfo, ModuleId, Need, Owner, Source, TypeParams};
use crate::effects::{Effect, EffectKind};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, DefinitionKind, Meaning};
use crate::members::Env;
use crate::refine::Term;
use crate::syms::sym;
use crate::types::TypeScope;

define_index! {
    /// A variable in the code that is being checked.
    VarId;
}

/// The type that is expected of an expression, if any.
pub(crate) type Want = Option<TyId>;

/// A name for a value.
#[derive(Clone, Debug)]
struct Variable {
    name: Symbol,
    span: Span,
    def: DefinitionId,
    /// How many functions are around the one that has it.
    frame: usize,
    local: LocalId,
    ty: TyId,
    kind: VarKind,
    used: bool,
    /// Where lambdas mention it, until it is assigned to.
    mentions: Vec<Span>,
    /// What can be written if nothing uses it, where `_` would mean something else.
    instead: Option<(Span, String)>,
    /// The whole number that it starts with, which alone says that it is an `int`.
    start: Option<Span>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VarKind {
    SelfValue,
    /// `self` of a mutating function.
    MutableSelf,
    Param,
    /// Of a lambda.
    LambdaParam,
    Let,
    Var,
    /// Bound by a pattern in a `match`, `if let` or `for`.
    Pattern,
}

impl VarKind {
    fn is_mutable(self) -> bool {
        matches!(self, Self::Var | Self::MutableSelf)
    }
}

/// What a local name means.
#[derive(Clone, Copy, Debug)]
enum LocalName {
    Var(VarId),
    /// The entry in the `needs` of the function around the code.
    Need(usize),
}

/// The function, lambda or constant that code is directly in.
struct Frame {
    locals: IndexVec<LocalId, Local>,
    /// The variable behind each local that has one.
    vars: Vec<Option<VarId>>,
    /// Variables of functions around this one, and the locals that hold their copies.
    captures: Vec<(VarId, LocalId)>,
    params: u32,
    ret: Ret,
    /// `await` can stand here.
    is_async: bool,
    /// Calls of async functions need `await` or `spawn`. False in handlers without an `await`, where they start tasks.
    must_wait: bool,
    /// The place of the lambda, if this is one.
    lambda: Option<Span>,
    /// The type that is expected for the lambda isn't `async`.
    sync_wanted: bool,
    /// The lambda does something that no lambda can.
    is_wrong: bool,
    /// `e?` returned `none` from a lambda whose result nobody has said.
    returns_none: bool,
    /// Code that must not leave: the expression after `defer`.
    in_defer: bool,
    /// There is a loop around that `defer`.
    defer_in_loop: bool,
    /// For each loop around the code, whether a `break` leaves it.
    loops: Vec<bool>,
    effects: Vec<Effect>,
    uses: Vec<(Mention, Span)>,
    /// The lambdas directly inside.
    closures: Vec<FuncId>,
    /// What locals stand for in facts.
    terms: Map<LocalId, Term>,
}

/// How a function value gets to its place.
#[derive(Clone, Copy, Debug)]
struct Passing {
    /// The parameter is declared with a type of functions that have no effects.
    must_be_pure: bool,
}

/// What a call does with functions that it is given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Direct {
    /// This function uses them, and has effects if it says so.
    To(FuncId),
    /// Something without effects uses them.
    Pure,
    /// Something that can have effects does.
    No,
}

/// What `return` gives.
#[derive(Clone, Debug)]
enum Ret {
    Known(TyId),
    /// A lambda whose result nobody has said: what it returns, as far as it was found.
    Open(Vec<Returned>),
    /// Code that isn't a function.
    Nothing,
}

/// One `return` of a lambda with an unknown result.
#[derive(Clone, Copy, Debug)]
struct Returned {
    part: Part,
    /// Its value takes on the type of the others.
    is_flexible: bool,
    /// It is `none`, or could be.
    can_be_none: bool,
    /// False for `none`, `[]` and `.name`, which weren't looked at.
    has_type: bool,
}

/// The type of one of several expressions that make one value.
#[derive(Clone, Copy, Debug)]
struct Part {
    ty: TyId,
    span: Span,
}

/// Checks one piece of code.
pub(crate) struct Body<'c, 'a> {
    c: &'c mut Checker<'a>,
    env: Env,
    /// For types that are written in the code.
    scope: TypeScope,
    frames: Vec<Frame>,
    vars: IndexVec<VarId, Variable>,
    /// Names in scope, inner ones last.
    names: Vec<(Symbol, LocalName)>,
    /// Where the names of the innermost block start.
    block: usize,
    self_var: Option<VarId>,
    needs: Vec<Need>,
    instance: Option<Rc<Instance>>,
    /// The function that is checked, or that a constant or default is for.
    func: Option<FuncId>,
    /// The parameter or field whose default this is. Nothing beside it can be used.
    default_of: Option<DefaultOf>,
    /// Contexts that callers pass along, with the parameters that have them.
    contexts: Vec<(ContextId, VarId)>,
    /// This is the value of a constant or context.
    is_constant: bool,
    /// Something that isn't in `needs` was used and reported.
    needs_wrong: bool,
    /// Names that were reported as unknown in this code.
    unknown: Set<Symbol>,
    /// The next expression can be a call that starts a task.
    task_ok: bool,
    /// The next expression is an argument, and a function there goes to this parameter.
    passing: Option<Passing>,
    /// What `.name` at the start of a chain belongs to: the type that is expected of the whole chain.
    implied: Want,
    /// Nobody needs to hear that a type isn't known, because something around it was reported.
    quiet_implied: bool,
    /// The member that was last found to stand where no `none` can.
    needs_value: Span,
    /// The variable whose new value is being checked.
    growing: Option<LocalId>,
    /// The place that is assigned to, while it is looked at.
    assigning: Option<Span>,
    /// What the innermost part of an optional chain stands for: the object of this member is the value that was found.
    chain: Vec<(*const ast::Expr, Expr)>,
    /// How many lambdas around the code are checked a second time.
    reruns: u32,
    flow: proof::Flow,
}

impl<'c, 'a> Body<'c, 'a> {
    fn new(c: &'c mut Checker<'a>, env: Env, names: TypeParams, this: Option<TyId>) -> Self {
        let scope = TypeScope {
            module: env.module,
            names,
            this,
        };
        let flow = proof::Flow::new(c.follow_facts && !c.modules[env.module].is_std);
        Self {
            c,
            env,
            scope,
            frames: Vec::new(),
            vars: IndexVec::new(),
            names: Vec::new(),
            block: 0,
            self_var: None,
            needs: Vec::new(),
            instance: None,
            func: None,
            default_of: None,
            contexts: Vec::new(),
            is_constant: false,
            needs_wrong: false,
            unknown: Set::default(),
            task_ok: false,
            passing: None,
            implied: None,
            quiet_implied: false,
            needs_value: Span::default(),
            growing: None,
            assigning: None,
            chain: Vec::new(),
            reruns: 0,
            flow,
        }
    }

    // The function around the code

    fn enter(&mut self, ret: Ret, is_async: bool) {
        self.frames.push(Frame {
            locals: IndexVec::new(),
            vars: Vec::new(),
            captures: Vec::new(),
            params: 0,
            ret,
            is_async,
            must_wait: is_async,
            lambda: None,
            sync_wanted: false,
            is_wrong: false,
            returns_none: false,
            in_defer: false,
            defer_in_loop: false,
            loops: Vec::new(),
            effects: Vec::new(),
            uses: Vec::new(),
            closures: Vec::new(),
            terms: Map::default(),
        });
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("code is in a function")
    }

    fn effect(&mut self, kind: EffectKind, span: Span) {
        self.frame().effects.push(Effect { kind, span });
        // What a `Write` changes is known where it is written.
        let changes = match kind {
            EffectKind::Call(func) => self.c.may_change_state(func),
            EffectKind::Emit(_) | EffectKind::Action | EffectKind::Wait | EffectKind::Closure(_) => {
                true
            }
            _ => false,
        };
        if changes {
            self.states_changed();
        }
    }

    fn mention(&mut self, what: Mention, span: Span) {
        self.frame().uses.push((what, span));
    }

    // Variables

    /// A local without a name.
    fn temporary(&mut self, ty: TyId, span: Span) -> LocalId {
        let frame = self.frame();
        frame.vars.push(None);
        frame.locals.push(Local {
            name: Symbol::EMPTY,
            ty,
            mutable: false,
            span,
        })
    }

    /// Introduces a name for a value in the innermost block.
    fn declare(&mut self, name: ast::Ident, ty: TyId, kind: VarKind) -> (VarId, LocalId) {
        let what = match kind {
            VarKind::Var => DefinitionKind::Var,
            VarKind::Param | VarKind::LambdaParam | VarKind::SelfValue | VarKind::MutableSelf => {
                DefinitionKind::Param
            }
            VarKind::Let | VarKind::Pattern => DefinitionKind::Let,
        };
        let is_self = matches!(kind, VarKind::SelfValue | VarKind::MutableSelf);
        if !is_self && kind != VarKind::Param {
            self.c.check_reserved(name);
            self.check_duplicate(name);
        }
        let def = if is_self {
            DefinitionId(u32::MAX)
        } else {
            let def = self.c.index.define(name.name, what, name.span, None, None);
            self.c.index.definitions[def].meaning = Meaning::Type(ty);
            def
        };
        let frame = self.frames.len() - 1;
        let var = self.vars.next_id();
        let into = &mut self.frames[frame];
        into.vars.push(Some(var));
        let local = into.locals.push(Local {
            name: name.name,
            ty,
            mutable: kind.is_mutable(),
            span: name.span,
        });
        self.vars.push(Variable {
            name: name.name,
            span: name.span,
            def,
            frame,
            local,
            ty,
            kind,
            used: false,
            mentions: Vec::new(),
            instead: None,
            start: None,
        });
        self.names.push((name.name, LocalName::Var(var)));
        self.track(var);
        (var, local)
    }

    fn check_duplicate(&mut self, name: ast::Ident) {
        let same = self.names[self.block..]
            .iter()
            .rev()
            .find(|(n, _)| *n == name.name);
        if let Some((_, LocalName::Var(first))) = same {
            let first = &mut self.vars[*first];
            first.used = true;
            let first = first.span;
            self.c.report(
                Diagnostic::error(
                    "name.duplicate",
                    name.span,
                    format!("this block already has a `{}`", name.name),
                )
                .label(first, "the first one is here")
                .note("a `var` can get a new value: leave out the `let`"),
            );
        }
    }

    /// Runs something in a block of its own, so that the names in it end with it.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.block, self.names.len());
        let result = f(self);
        self.end_names(self.block);
        self.block = outer;
        result
    }

    fn end_names(&mut self, from: usize) {
        for (name, what) in self.names.split_off(from) {
            let LocalName::Var(var) = what else {
                continue;
            };
            let var = &self.vars[var];
            let counts = matches!(
                var.kind,
                VarKind::Let | VarKind::Var | VarKind::Pattern | VarKind::LambdaParam
            );
            // A value with a mistake is used once that is corrected.
            if !var.used && counts && name != Symbol::EMPTY && !self.c.has_error(var.ty) {
                let what = if var.kind == VarKind::LambdaParam {
                    "parameter"
                } else {
                    "name"
                };
                let diagnostic = Diagnostic::warning(
                    "name.unused",
                    var.span,
                    format!("nothing uses the {what} `{name}`"),
                );
                self.c.report(match &var.instead {
                    Some((span, test)) => diagnostic.fix(
                        FixStatus::Certain,
                        "only test whether there is a value",
                        *span,
                        test.clone(),
                    ),
                    None => diagnostic.fix(
                        FixStatus::Certain,
                        "use `_` where a value isn't needed",
                        var.span,
                        "_",
                    ),
                });
            }
        }
    }

    /// The local that holds a variable in a function: its own, or a copy.
    fn local_in(&mut self, var: VarId, frame: usize) -> LocalId {
        let variable = &self.vars[var];
        if variable.frame == frame {
            return variable.local;
        }
        let into = &mut self.frames[frame];
        if let Some((_, local)) = into.captures.iter().find(|(v, _)| *v == var) {
            return *local;
        }
        into.vars.push(Some(var));
        let local = into.locals.push(Local {
            name: variable.name,
            ty: variable.ty,
            mutable: false,
            span: variable.span,
        });
        into.captures.push((var, local));
        self.track_copy(var, frame, local);
        local
    }

    /// Reads a variable.
    fn read(&mut self, var: VarId, span: Span) -> Expr {
        let frame = self.frames.len() - 1;
        let variable = &mut self.vars[var];
        variable.used = true;
        if variable.frame < frame && variable.kind.is_mutable() {
            variable.mentions.push(span);
        }
        let ty = variable.ty;
        let local = self.local_in(var, frame);
        Expr::new(ExprKind::Local(local), ty, span)
    }

    fn void(&self, span: Span) -> Expr {
        Expr::new(ExprKind::Const(mosaic_ir::Const::Void), TypeTable::VOID, span)
    }

    fn error(&self, span: Span) -> Expr {
        Expr::new(ExprKind::Error, TypeTable::ERROR, span)
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        self.c.report(diagnostic);
    }

    fn show(&self, ty: TyId) -> String {
        self.c.show(ty)
    }

    /// The type that stands in the code.
    fn written(&mut self, ty: &'a ast::Type) -> TyId {
        let from = self.c.obligations.len();
        let id = self.c.written(ty, &self.scope);
        self.c.duties_since(from, &self.env);
        id
    }

    /// Ends the innermost function and gives its locals, effects and what it mentions.
    fn leave(&mut self) -> Frame {
        let frame = self.frames.pop().expect("entered before");
        debug_assert!(frame.captures.is_empty() || !self.frames.is_empty());
        frame
    }
}

impl<'a> Checker<'a> {
    /// Checks all code.
    pub fn bodies(&mut self) {
        // Conditions of refinement types first: proofs need them. Closures and defaults are added at the end while this
        // runs.
        for id in (0..self.refined.len()).map(|i| mosaic_ir::RefinedId(i as u32)) {
            self.function_body(self.program.refined[id].condition);
        }
        self.service_cells_without_types();
        for id in (0..self.funcs.len()).map(|i| FuncId(i as u32)) {
            self.function_body(id);
        }
        for id in (0..self.globals.len()).map(|i| GlobalId(i as u32)) {
            self.global(id);
        }
        self.all_defaults();
        for id in (0..self.contexts.len()).map(|i| mosaic_ir::ContextId(i as u32)) {
            let place = self.contexts[id];
            let ty = self.program.contexts[id].ty;
            let env = Env::module(place.module);
            let (code, effects, uses) = self.constant_code(&place.ast.default, Some(ty), env, None);
            self.program.contexts[id].default = code;
            self.context_code.push((effects, uses));
        }
        self.private_types_of_constants();
    }

    /// Finds the types of states of services from their first values, for the code that uses the services. What is wrong
    /// with the values is reported when the services themselves are checked.
    fn service_cells_without_types(&mut self) {
        for id in (0..self.services.len()).map(|i| mosaic_ir::ServiceId(i as u32)) {
            let place = self.services[id].place;
            for member in &place.ast.members {
                let ast::MemberKind::State(cell) = &member.kind else {
                    continue;
                };
                let Some(def) = self.service_cells.get(&(id, cell.name.name)).copied() else {
                    continue;
                };
                if cell.ty.is_some() {
                    continue;
                }
                let reported = self.diagnostics.len();
                let env = Env::module(place.module);
                let ty = self.constant_code(&cell.value, None, env, None).0.expr.ty;
                self.diagnostics.truncate(reported);
                let cells = &mut self.program.services[id].cells;
                if let Some((_, slot)) = cells.iter_mut().find(|(name, _)| *name == cell.name.name) {
                    *slot = ty;
                    self.index.definitions[def].meaning = Meaning::Type(ty);
                }
            }
        }
    }

    fn env_of(&self, func: FuncId, generics: Rc<[GenericParam]>) -> Env {
        let info = &self.funcs[func];
        Env {
            module: info.module,
            generics,
            this_trait: match info.owner {
                Owner::Trait(id) => Some(id),
                _ => None,
            },
        }
    }

    /// `Self` for the code of a function.
    fn this_of(&mut self, owner: Owner) -> Option<TyId> {
        match owner {
            Owner::Extend(id) => Some(self.extends[id].ty),
            Owner::Trait(_) => Some(self.ty(Ty::SelfTy)),
            _ => None,
        }
    }

    /// Checks the code of a function, unless that has been done.
    pub(super) fn function_body(&mut self, id: FuncId) {
        if !matches!(self.program.funcs[id].body, FuncBody::None) {
            return;
        }
        let info = &self.funcs[id];
        let (owner, module, source) = (info.owner, info.module, info.source);
        let instance = info.instance.clone();
        if let Owner::Condition(refined) = owner {
            self.condition_body(id, refined, module);
            return;
        }
        if matches!(owner, Owner::Service(_) | Owner::Made) {
            return;
        }
        let names = info.names.clone();
        let needs = info.needs.clone().unwrap_or_default();
        let generics: Rc<[GenericParam]> = self.program.funcs[id].generics.clone().into();
        let env = self.env_of(id, generics);
        let this = self.this_of(owner);
        match source {
            Source::None | Source::Intrinsic => {}
            Source::Value(value) => {
                let ret = self.program.funcs[id].ret;
                let mut body = Body::new(self, env, names, this);
                body.instance = instance;
                body.func = Some(id);
                body.enter(Ret::Known(ret), false);
                body.parameters(id);
                let expr = body.check(value, ret);
                body.finish(id, expr);
            }
            Source::Func(ast) => {
                let Some(code) = &ast.body else {
                    return;
                };
                let ret = self.program.funcs[id].ret;
                let mut body = Body::new(self, env, names, this);
                body.instance = instance;
                body.func = Some(id);
                body.enter(Ret::Known(ret), ast.is_async);
                for (i, need) in needs.iter().enumerate() {
                    body.names.push((need.name.name, LocalName::Need(i)));
                }
                body.needs = needs;
                body.parameters(id);
                let expr = body.function_code(code, ret, ast);
                body.finish(id, expr);
            }
        }
    }

    fn condition_body(&mut self, id: FuncId, refined: mosaic_ir::RefinedId, module: ModuleId) {
        let place = self.refined[refined];
        let base = self.program.refined[refined].base;
        let func = &mut self.program.funcs[id];
        if func.params > 0 {
            // Its own condition makes values of the type.
            return;
        }
        let Some(condition) = &place.ast.condition else {
            return;
        };
        func.locals.push(Local {
            name: sym().self_,
            ty: base,
            mutable: false,
            span: place.ast.name.span,
        });
        func.params = 1;
        func.defaults = vec![None];
        func.ret = TypeTable::BOOL;
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.func = Some(id);
        body.enter(Ret::Known(TypeTable::BOOL), false);
        body.parameters(id);
        let expr = body.check(condition, TypeTable::BOOL);
        body.finish(id, expr);
    }

    /// Checks the value of a constant, unless that has been done.
    pub fn global(&mut self, id: GlobalId) {
        let info = &self.globals[id];
        if info.state != GlobalState::New {
            return;
        }
        let (ast, module, owner) = (info.ast, info.module, info.owner);
        let declared = ast.ty.is_some().then(|| self.program.globals[id].ty);
        self.globals[id].state = GlobalState::Open;
        let this = owner.map(|o| self.extends[o].ty);
        let env = Env::module(module);
        let (code, effects, uses) = self.constant_code(&ast.value, declared, env, this);
        let ty = code.expr.ty;
        let global = &mut self.program.globals[id];
        if global.ty == TypeTable::ERROR && declared.is_none() {
            global.ty = ty;
        }
        global.value = code;
        let ty = global.ty;
        self.const_type(id, ty);
        let info = &mut self.globals[id];
        info.state = GlobalState::Done;
        info.effects = effects;
        info.uses = uses;
        let def = info.def;
        self.index.definitions[def].meaning = Meaning::Type(ty);
    }

    /// Checks an expression outside of functions.
    pub fn constant_code(
        &mut self,
        value: &'a ast::Expr,
        ty: Want,
        env: Env,
        this: Option<TyId>,
    ) -> (Code, Vec<Effect>, Vec<(Mention, Span)>) {
        let mut body = Body::new(self, env, TypeParams::from([]), this);
        body.is_constant = true;
        body.enter(Ret::Nothing, false);
        let expr = match ty {
            Some(ty) => body.check(value, ty),
            None => body.value(value, None),
        };
        let frame = body.leave();
        let code = Code {
            locals: frame.locals,
            expr,
            deps: Default::default(),
        };
        (code, frame.effects, frame.uses)
    }
}

impl<'a> Body<'_, 'a> {
    /// Gives the parameters of a function names.
    fn parameters(&mut self, id: FuncId) {
        let contexts = self.c.funcs[id].contexts();
        let func = &self.c.program.funcs[id];
        let locals: Vec<Local> = func.locals.raw[..func.params as usize].to_vec();
        let written = locals.len() - contexts.len();
        let has_self = match &self.c.funcs[id].sig {
            Some(sig) => sig.this.is_some(),
            // A condition.
            None => true,
        };
        self.frame().params = locals.len() as u32;
        for (i, local) in locals.into_iter().enumerate() {
            let name = ast::Ident {
                name: local.name,
                span: local.span,
            };
            let is_self = has_self && i == 0;
            let kind = match (is_self, local.mutable) {
                (true, true) => VarKind::MutableSelf,
                (true, false) => VarKind::SelfValue,
                _ => VarKind::Param,
            };
            let (var, _) = self.declare(name, local.ty, kind);
            if is_self {
                self.self_var = Some(var);
            }
            if i >= written {
                // Its name means the entry in `needs`, which knows whether it is used.
                self.names.pop();
                self.contexts.push((contexts[i - written], var));
            }
        }
        // The body is a block inside of the one with the parameters.
        self.block = self.names.len();
    }

    /// The body of a function that is written with `=` or as a block.
    fn function_code(&mut self, code: &'a ast::FuncBody, ret: TyId, ast: &'a ast::Func) -> Expr {
        match code {
            ast::FuncBody::Expr(e) if ret == TypeTable::VOID => {
                let value = self.run(e);
                let ty = match self.c.kind(value.ty) {
                    Ty::Void | Ty::Never | Ty::Error | Ty::Task(_) => return self.dropped(value),
                    _ => value.ty,
                };
                let shown = self.show(ty);
                let mut diagnostic = Diagnostic::error(
                    "type.mismatch",
                    e.span,
                    format!("this is a `{shown}`, and `{}` has no result", ast.name.name),
                );
                if ast.ret.is_none() && let Some(at) = self.c.after_params(ast) {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("give the function the result type `{shown}`"),
                        at,
                        format!(" -> {shown}"),
                    );
                }
                self.report(diagnostic);
                self.dropped(value)
            }
            ast::FuncBody::Expr(e) => self.check(e, ret),
            ast::FuncBody::Block(block) => self.function_block(block, ret, Some(ast)),
        }
    }

    /// The code of a function or lambda in `{ }`, which gives its result with `return`.
    fn function_block(
        &mut self,
        block: &'a ast::Block,
        ret: TyId,
        ast: Option<&'a ast::Func>,
    ) -> Expr {
        let code = self.steps(block);
        self.block_ends(block, code, ret, ast)
    }

    /// Reports the end of a block in `{ }` that can be reached although a result is missing.
    fn block_ends(
        &mut self,
        block: &'a ast::Block,
        expr: Expr,
        ret: TyId,
        ast: Option<&'a ast::Func>,
    ) -> Expr {
        if expr.ty == TypeTable::NEVER || matches!(ret, TypeTable::VOID | TypeTable::ERROR) {
            return expr;
        }
        self.missing_return(block, &expr, ret, ast);
        Expr {
            ty: TypeTable::NEVER,
            ..expr
        }
    }

    fn missing_return(
        &mut self,
        block: &'a ast::Block,
        code: &Expr,
        ret: TyId,
        ast: Option<&'a ast::Func>,
    ) {
        let end = Span::new(
            block.span.file,
            block.span.end.saturating_sub(1),
            block.span.end,
        );
        let shown = self.show(ret);
        let what = match ast {
            Some(ast) => format!("`{}`", ast.name.name),
            None => "this lambda".into(),
        };
        let mut diagnostic = Diagnostic::error(
            "function.missing_return",
            end,
            format!("{what} must give a `{shown}`, and its end can be reached without one"),
        );
        // `{ …; x }` is a habit from languages where the last expression is the result.
        if let Some(last) = block.stmts.last()
            && let ast::StmtKind::Expr(e) = &last.kind
            && !matches!(e.kind, ast::ExprKind::If(_) | ast::ExprKind::Match(_))
            && let ExprKind::Block(stmts, _) = &code.kind
            && let Some(StmtKind::Expr(value)) = stmts.last().map(|s| &s.kind)
            && self.fits(value.ty, ret)
        {
            let lone = e.span;
            self.c
                .diagnostics
                .retain(|d| !(d.code == "statement.unused" && d.span == lone));
            self.c.pending_unused.retain(|p| p.diagnostic.span != lone);
            diagnostic = Diagnostic::error(
                "function.missing_return",
                e.span,
                format!("{what} must give a `{shown}`, but this value is dropped"),
            )
            .note("the result of a block is what stands after `return`")
            .fix(
                FixStatus::Certain,
                "return it",
                e.span.at_start(),
                "return ",
            );
        }
        self.report(diagnostic);
    }

    /// Stores what was found in the function that was checked.
    fn finish(mut self, id: FuncId, expr: Expr) {
        self.end_names(0);
        let needs = std::mem::take(&mut self.needs);
        let needs_wrong = self.needs_wrong;
        let frame = self.leave();
        let func = &mut self.c.program.funcs[id];
        func.locals = frame.locals;
        func.body = FuncBody::Expr(expr);
        let info = &mut self.c.funcs[id];
        info.effects = frame.effects;
        info.uses = frame.uses;
        info.closures = frame.closures;
        info.needs_wrong = needs_wrong;
        if info.needs.is_some() {
            info.needs = Some(needs);
        }
    }
}

impl<'a> Checker<'a> {
    /// The expression of a default, checked in a place of its own.
    fn default_code(
        &mut self,
        of: DefaultOf,
        value: &'a ast::Expr,
        ty: TyId,
        env: Env,
        names: TypeParams,
        this: Option<TyId>,
    ) -> (Expr, Frame) {
        let mut body = Body::new(self, env, names, this);
        body.default_of = Some(of);
        body.func = match of {
            DefaultOf::Param(func, _) => Some(func),
            DefaultOf::Field(..) => None,
        };
        body.enter(Ret::Nothing, false);
        let expr = body.check(value, ty);
        let frame = body.leave();
        (expr, frame)
    }

    /// Makes a function for code that has none of its own.
    fn synthesize(
        &mut self,
        name: Symbol,
        span: Span,
        module: ModuleId,
        generics: Vec<GenericParam>,
        names: TypeParams,
        ret: TyId,
    ) -> FuncId {
        let id = self.new_func(name, span, FuncInfo::made(module, Owner::Made, names));
        let func = &mut self.program.funcs[id];
        func.generics = generics;
        func.ret = ret;
        id
    }
}
