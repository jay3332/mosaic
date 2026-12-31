//! Checking code, and turning it into the intermediate representation in the same step.
//!
//! [`Body`] goes through a function, constant or default once. An expression is looked at with the type that is expected
//! there, if there is one, and gives an [`mosaic_ir::Expr`] with its own type; [`Body::check`] converts it to the expected
//! one. The rules are chapters 4 to 6 of the specification.
//!
//! Code of a component or service sees its members. Views are lowered by the same [`Body`], in [`view`]: every value in them
//! is a [`mosaic_ir::Code`] with locals of its own, and names that views introduce are cells of the component.

mod address;
mod after_name;
mod arguments;
mod asset;
mod assigned;
mod async_;
mod attempt;
mod background;
mod bare_tokens;
mod behind;
mod call;
mod called_on;
mod changes;
mod collections;
mod compare;
mod content;
mod control;
mod convert;
mod crosswise;
mod css;
mod dropped;
mod expr;
mod flexible;
mod follow;
mod func_value;
mod gesture;
mod grouped;
mod heard;
mod held;
mod here;
mod hidden;
mod implied;
mod infer;
mod instance;
mod items;
mod json;
mod kernel;
mod keys;
mod lacks;
mod lambda;
mod lanes;
mod lend;
mod looks;
mod loops;
mod meant;
mod media;
mod members;
mod mismatch;
mod model;
mod moments;
mod motions;
mod named_signs;
mod names;
mod operands;
mod ops;
mod optional;
mod options;
mod order;
mod other_words;
mod own_size;
mod parts;
mod pattern;
mod pattern_values;
mod place;
mod position;
mod private;
mod proof;
mod range;
mod raw;
mod sent;
mod shortcuts;
mod signs;
mod simple;
mod sorting;
mod spec;
mod stmt;
mod sums;
mod target;
mod terms;
pub(crate) mod test;
mod tested;
mod text;
mod texts;
mod type_args;
mod type_call;
mod unknown;
mod unnamed;
mod unused;
mod variables;
mod vectors;
mod view;
mod writable;
mod zone;

use mosaic_base::{Diagnostic, FixStatus, IndexVec, Span, Symbol, define_index};
use mosaic_ir::{
    BlockId, CellId, CompId, ContextId, Expr, ExprKind, FuncBody, FuncId, Local, LocalId,
    ServiceId, StmtKind, ThemeId, Ty, TyId, TypeTable, ViewKind,
};
use mosaic_syntax::ast;

pub(crate) use call::unit_word;
pub(crate) use content::limited;
pub(crate) use crosswise::Order;
#[cfg(test)]
pub(crate) use instance::FACTS;
pub(crate) use meant::{COLORS, is_color_name};
pub(crate) use proof::has_errors;
pub(crate) use simple::{Default as DefaultValue, is_literal};
pub(crate) use spec::is_fact;
pub(crate) use view::{
    ALL_COLUMNS, AllSized, Found, Handling, Shows, Styling, TEXT_PART, goes_on, is_part,
};

use crate::checker::{Checker, Mention};
use crate::comps::CodeRole;
use crate::decl::{DefaultOf, Entry, Need, TypeParams};
use crate::effects::{Effect, EffectKind};
use crate::hash::{Map, Set};
use crate::index::DefinitionId;
use crate::members::Env;
use crate::refine::Term;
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
    /// The cell that it is instead of a local, for names that views introduce.
    cell: Option<CellId>,
    ty: TyId,
    kind: VarKind,
    used: bool,
    /// Where lambdas mention it, until it is assigned to, with the functions between.
    mentions: Vec<(Span, Vec<Option<Span>>)>,
    /// What can be written if nothing uses it, where `_` would mean something else.
    instead: Option<(Span, String)>,
    /// A pattern that needn't match binds it, and its type is an enum with a case of this name.
    like_case: bool,
    /// The same with a constant of this name and type. That only says something if nothing uses the name.
    like_constant: bool,
    /// It is the whole pattern of an arm, for the value in an optional: `_` would match `none`, too.
    opened: bool,
    /// The list that it is a copy of an item of, in a loop.
    item_of: Option<ItemOf>,
    /// The whole number that it starts with, which alone says that it is an `int`.
    start: Option<Span>,
    /// The place that it is a copy of, if that can change itself.
    copy_of: Option<Span>,
}

impl Variable {
    /// Whether whoever wrote this name in a pattern seems to have meant something that is there already.
    fn is_mistaken(&self) -> bool {
        self.like_case || self.like_constant && !self.used
    }
}

/// A list that a loop goes through, for messages about changing its items.
#[derive(Clone, Debug)]
struct ItemOf {
    /// How the list is written.
    list: String,
    /// The name for the position.
    index: Option<Symbol>,
    /// It is a `var`, a `state` or a part of one.
    can_change: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum VarKind {
    SelfValue,
    /// `self` of a mutating function.
    MutableSelf,
    Param,
    /// `mutating x: T`
    LentParam,
    /// Of a lambda.
    LambdaParam,
    Let,
    Var,
    /// Bound by a pattern in a `match`, `if let` or `for`.
    Pattern,
}

impl VarKind {
    fn is_mutable(self) -> bool {
        matches!(self, Self::Var | Self::MutableSelf | Self::LentParam)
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
    /// What the event brings, if this is a handler.
    handler: Option<Brings>,
    /// This is code of a handler whose condition has said that the key is used.
    uses_key: bool,
    /// The type that is expected for the lambda isn't `async`.
    sync_wanted: bool,
    /// The lambda runs in the background.
    is_work: bool,
    /// The lambda does something that no lambda can.
    is_wrong: bool,
    /// The first `?` that returns `none` from a lambda whose result nobody has said.
    returns_none: Option<Span>,
    /// The last statement of the function.
    last: Option<Span>,
    /// The name behind a dot at the start of a line, if that was reported as meant for a line of its own.
    goes_on: Option<Span>,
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

/// What an event brings to its handler.
struct Brings {
    /// Names that the handler gives to the values, or could give to them.
    names: Vec<Symbol>,
    types: Vec<TyId>,
    /// Where the names would be written, if the handler has none.
    place: Option<Span>,
}

/// How a function value gets to its place.
#[derive(Clone, Copy, Debug)]
struct Passing {
    /// The parameter is declared with a type of functions that have no effects.
    must_be_pure: bool,
    /// It is what `in_background` gets.
    is_work: bool,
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
    is_float_literal: bool,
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
    /// The component that the code belongs to, and the innermost of its blocks around the code.
    inside: Option<(CompId, BlockId)>,
    /// The service that the code is written in, where an implementation has taken it over.
    of_service: Option<ServiceId>,
    /// What the code is for, if it isn't in a function.
    role: Option<CodeRole>,
    /// Mistakes in the code are reported elsewhere.
    quiet: bool,
    /// Views around the code, in which variables of functions around them are cells.
    shown: Vec<view::Shown>,
    /// The views stand in a `Text`, which shows only strings and `Span`s.
    in_text: bool,
    /// Expressions that stand where a part of a `Text` can.
    part_places: Vec<Span>,
    /// The expression that is shown.
    view_place: Option<Span>,
    /// What can stand in the block of views around the code.
    holds: view::Holds<'a>,
    /// The code is the condition of a rule.
    in_rule: bool,
    /// The code is in a `forall` or `exists`, which changes none of the variables before this one.
    quantified_from: VarId,
    /// The rules around the code, and those beside them.
    written: view::Written,
    /// Names in patterns after `is`, which can't give them to anything.
    not_bound: Vec<Symbol>,
    /// Names of the next pattern become cells of this block.
    binding: Option<BlockId>,
    /// The function that is checked, or that a constant or default is for.
    func: Option<FuncId>,
    /// The parameter or field whose default this is. Nothing beside it can be used.
    default_of: Option<DefaultOf>,
    /// Contexts that callers pass along, with the parameters that have them.
    contexts: Vec<(ContextId, VarId)>,
    /// The code belongs to a test, which has this after `with`.
    test: Option<test::InTest>,
    /// What stands in for services in the test that the code belongs to, for code that asks for more than the service has.
    stand_ins: Vec<(ServiceId, VarId)>,
    /// The code is `on stop` of an app. It asks for services as a test does, and has nothing else of one.
    is_last_moment: bool,
    /// An entry after a `with` stands for nothing, which was reported.
    is_with_unclear: bool,
    /// The code belongs to a route with these names.
    route: Option<view::InRoute>,
    /// This is the value of a constant, context or token.
    is_constant: bool,
    /// The code belongs to a `spec`, or to a function that specs use.
    stating: Option<spec::Stating>,
    /// The code belongs to this theme.
    theme: Option<ThemeId>,
    /// Something that isn't in `needs` was used and reported.
    needs_wrong: bool,
    /// Names that were reported as unknown in this code, and what they mean if they only lack an import from the library.
    unknown: Map<Symbol, Option<Entry>>,
    /// What is called to show a view, which is a component if nothing has its name.
    view_called: Option<Span>,
    /// The next expression can be a call that starts a task.
    task_ok: bool,
    /// Where an `await` or `spawn` starts that is a statement.
    statement: Option<u32>,
    /// In `!a == b`, the places of `!a` and of all of it: `!` is done first.
    not_first: Option<(Span, Span)>,
    /// The next expression is an argument, and a function there goes to this parameter.
    passing: Option<Passing>,
    /// The next argument is what `in_background` gets.
    starts_work: bool,
    /// What `.name` at the start of a chain belongs to: the type that is expected of the whole chain.
    implied: Want,
    /// Nobody needs to hear that a type isn't known, because something around it was reported.
    quiet_implied: bool,
    /// The chain with a `?.` that was checked last, and where each value before a `?.` in it ends.
    skipping: (Span, Vec<u32>),
    /// The member that was last found to stand where no `none` can.
    needs_value: Span,
    /// The last member that a type doesn't have: what stands before the `.`, its type, and the name.
    unfound: Option<(&'a ast::Expr, TyId, ast::Ident)>,
    /// The variable whose new value is being checked.
    growing: Option<LocalId>,
    /// The place that is assigned to, while it is looked at.
    assigning: Option<Span>,
    /// Each `raw` in a branch that is the value of an argument of a view.
    raws: Vec<Span>,
    /// What a written conversion such as `float(…)` gets, or the branches of that. A division there may lose its rest.
    converted: Vec<Span>,
    /// The members behind each `?.` of the chains around the code whose objects were evaluated, inner ones last.
    chain: Vec<behind::Link>,
    /// Calls that stand directly in a list or map that is written out.
    items: Set<Span>,
    /// The code stands in the arguments of a row of a table.
    in_row: bool,
    /// Calls that are all that a lambda does.
    calling: Map<Span, &'a ast::Lambda>,
    /// Stands for this body among all of them.
    number: u32,
    /// Which expressions have no type by themselves in a place, for [`Body::lacks_type`]. They are known by their address.
    lacking: Map<(usize, Want), bool>,
    /// How much of the code around is checked again.
    attempts: attempt::Attempts,
    flow: proof::Flow,
}

impl<'c, 'a> Body<'c, 'a> {
    fn new(c: &'c mut Checker<'a>, env: Env, names: TypeParams, this: Option<TyId>) -> Self {
        let scope = TypeScope {
            module: env.module,
            names,
            this,
            of: env.this_trait,
        };
        c.bodies += 1;
        let number = c.bodies;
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
            inside: None,
            of_service: None,
            role: None,
            quiet: false,
            shown: Vec::new(),
            in_text: false,
            part_places: Vec::new(),
            view_place: None,
            holds: view::Holds::default(),
            in_rule: false,
            quantified_from: VarId(0),
            written: view::Written::default(),
            not_bound: Vec::new(),
            binding: None,
            func: None,
            default_of: None,
            contexts: Vec::new(),
            test: None,
            stand_ins: Vec::new(),
            is_last_moment: false,
            is_with_unclear: false,
            route: None,
            stating: None,
            is_constant: false,
            theme: None,
            needs_wrong: false,
            unknown: Map::default(),
            view_called: None,
            task_ok: false,
            statement: None,
            not_first: None,
            passing: None,
            starts_work: false,
            implied: None,
            quiet_implied: false,
            skipping: (Span::default(), Vec::new()),
            needs_value: Span::default(),
            unfound: None,
            growing: None,
            assigning: None,
            raws: Vec::new(),
            converted: Vec::new(),
            chain: Vec::new(),
            items: Set::default(),
            in_row: false,
            calling: Map::default(),
            number,
            lacking: Map::default(),
            attempts: Default::default(),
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
            handler: None,
            uses_key: false,
            sync_wanted: false,
            is_work: false,
            is_wrong: false,
            returns_none: None,
            last: None,
            goes_on: None,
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
            EffectKind::Call(func) => {
                self.c.uses(Mention::Func(func));
                if self.flow.is_on() {
                    self.c.look_whether_reads(func);
                }
                self.c.call_changes(func)
            }
            EffectKind::Closure(func) => {
                if self.flow.is_on() {
                    self.c.look_whether_reads(func);
                }
                self.c.changes_when_called(func)
            }
            EffectKind::Emit(_) | EffectKind::Action | EffectKind::Wait => true,
            _ => false,
        };
        if changes {
            self.states_changed();
        }
    }

    fn mention(&mut self, what: Mention, span: Span) {
        self.c.uses(what);
        if let Mention::Func(func) = what
            && [self.c.lang.cli_show, self.c.lang.cli_show_alone].contains(&Some(func))
        {
            self.c.apps.shows_below = true;
        }
        self.frame().uses.push((what, span));
    }

    fn void(&self, span: Span) -> Expr {
        Expr::new(
            ExprKind::Const(mosaic_ir::Const::Void),
            TypeTable::VOID,
            span,
        )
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
        self.c.allows_views = self.stating.is_some();
        let id = self.c.written(ty, &self.scope);
        self.c.allows_views = false;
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

impl<'a> Body<'_, 'a> {
    /// Takes back that a value isn't used, because something better is said about it.
    fn is_meant_as_result(&mut self, value: Span) {
        self.c
            .diagnostics
            .retain(|d| !(d.code == "statement.unused" && d.span == value));
        self.c.pending_unused.retain(|p| p.diagnostic.span != value);
    }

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
                (false, true) => VarKind::LentParam,
                _ => VarKind::Param,
            };
            let (var, _) = self.declare(name, local.ty, kind);
            if is_self {
                self.self_var = Some(var);
            }
            if i >= written {
                // Its name means the entry in `needs`, which knows whether it is used. In its place stands the name of
                // the function, so nothing is defined there.
                self.names.pop();
                let def = std::mem::replace(&mut self.vars[var].def, DefinitionId(u32::MAX));
                self.c.index.definitions.raw.truncate(def.0 as usize);
                self.c.index.references.pop();
                self.contexts.push((contexts[i - written], var));
            }
        }
        // The body is a block inside of the one with the parameters.
        self.block = self.names.len();
    }

    /// The body of a function that is written with `=` or as a block.
    fn function_code(&mut self, code: &'a ast::FuncBody, ret: TyId, ast: &'a ast::Func) -> Expr {
        if let Some(kind) = ViewKind::of(ret) {
            let holds = view::Holds::result(kind, ast.ret.as_ref().map(|ty| ty.span));
            return match code {
                ast::FuncBody::Expr(e) => self.view_value(e.span, holds, |b, out| b.view(e, out)),
                ast::FuncBody::Block(block) => {
                    self.view_value(block.span, holds, |b, out| b.views(block, out))
                }
            };
        }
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
                if ast.ret.is_none()
                    && let Some(at) = self.c.after_params(ast)
                {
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
            ast::FuncBody::Block(block) => self.function_block(block, ret, Some(ast.name.name)),
        }
    }

    /// The code of a function or lambda in `{ }`, which gives its result with `return`.
    fn function_block(&mut self, block: &'a ast::Block, ret: TyId, name: Option<Symbol>) -> Expr {
        self.frame().last = block.stmts.last().map(|stmt| stmt.span);
        let code = self.steps(block);
        self.block_ends(block, code, ret, name)
    }

    /// Reports the end of a block in `{ }` that can be reached although a result is missing.
    fn block_ends(
        &mut self,
        block: &'a ast::Block,
        expr: Expr,
        ret: TyId,
        name: Option<Symbol>,
    ) -> Expr {
        if expr.ty == TypeTable::NEVER || matches!(ret, TypeTable::VOID | TypeTable::ERROR) {
            return expr;
        }
        // What can't be read may be the `return`, as in `throw error`.
        if !self.c.broken.is_inside(block.span) {
            self.missing_return(block, &expr, ret, name);
        }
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
        name: Option<Symbol>,
    ) {
        // The last line was reported, and it gives the result once it is a line of its own.
        let frame = self.frame();
        if let (Some(last), Some(name)) = (frame.last, frame.goes_on)
            && crate::text::is_inside(name, last)
        {
            return;
        }
        let end = Span::new(
            block.span.file,
            block.span.end.saturating_sub(1),
            block.span.end,
        );
        let shown = self.show(ret);
        let what = match name {
            Some(name) => format!("`{name}`"),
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
            self.is_meant_as_result(e.span);
            diagnostic = Diagnostic::error(
                "function.missing_return",
                e.span,
                format!("{what} must give a `{shown}`, but this value is dropped"),
            )
            .note("the result of a block is what stands after `return`")
            .fix(
                // Something else is wrong with it, and it may never give a value.
                match self.c.has_error(value.ty) {
                    true => FixStatus::Likely,
                    false => FixStatus::Certain,
                },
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
