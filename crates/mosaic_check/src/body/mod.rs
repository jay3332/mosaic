//! Checking code, and turning it into the intermediate representation in the same step.
//!
//! [`Body`] goes through a function, constant or default once. An expression is looked at with the type that is expected
//! there, if there is one, and gives an [`mosaic_ir::Expr`] with its own type; [`Body::check`] converts it to the expected
//! one. The rules are chapters 4 to 6 of the specification.
//!
//! Code of a component or service sees its members. Views are lowered by the same [`Body`], in [`view`]: every value in them
//! is a [`mosaic_ir::Code`] with locals of its own, and names that views introduce are cells of the component.

mod address;
mod arguments;
mod asset;
mod assigned;
mod async_;
mod attempt;
mod bare_tokens;
mod behind;
mod call;
mod called_on;
mod collections;
mod compare;
mod control;
mod convert;
mod expr;
mod flexible;
mod follow;
mod func_value;
mod gesture;
mod heard;
mod held;
mod here;
mod hidden;
mod infer;
mod instance;
mod items;
mod json;
mod kernel;
mod lambda;
mod lanes;
mod looks;
mod meant;
mod members;
mod mismatch;
mod moments;
mod names;
mod operands;
mod ops;
mod optional;
mod own_size;
mod pattern;
mod pattern_values;
mod place;
mod position;
mod private;
mod proof;
mod range;
mod raw;
mod shortcuts;
mod simple;
mod spec;
mod stmt;
mod target;
mod terms;
pub(crate) mod test;
mod tested;
mod text;
mod type_args;
mod type_call;
mod unused;
mod vectors;
mod view;

use mosaic_base::{Diagnostic, Edit, FixStatus, IndexVec, Span, Symbol, define_index};
use mosaic_ir::{
    BlockId, CellId, CompId, ContextId, Expr, ExprKind, FuncBody, FuncId, Local, LocalId,
    PatternVar, StmtKind, ThemeId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

pub(crate) use call::unit_word;
pub(crate) use meant::{COLORS, is_color_name};
pub(crate) use proof::has_errors;
pub(crate) use simple::Default as DefaultValue;
pub(crate) use spec::is_fact;
pub(crate) use view::{AllSized, Styling};

use crate::checker::{Checker, Mention};
use crate::comps::CodeRole;
use crate::decl::{DefaultOf, Need, TypeParams};
use crate::effects::{Effect, EffectKind};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, DefinitionKind, Meaning};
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
    /// The list that it is a copy of an item of, in a loop.
    item_of: Option<ItemOf>,
    /// The whole number that it starts with, which alone says that it is an `int`.
    start: Option<Span>,
    /// The place that it is a copy of, if that can change itself.
    copy_of: Option<Span>,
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
    /// What the event brings, if this is a handler.
    handler: Option<Brings>,
    /// The type that is expected for the lambda isn't `async`.
    sync_wanted: bool,
    /// The lambda does something that no lambda can.
    is_wrong: bool,
    /// `e?` returned `none` from a lambda whose result nobody has said.
    returns_none: bool,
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
    /// What the code is for, if it isn't in a function.
    role: Option<CodeRole>,
    /// Mistakes in the code are reported elsewhere.
    quiet: bool,
    /// Views around the code, in which variables of functions around them are cells.
    shown: Vec<view::Shown>,
    /// The views stand in a `Text`, which shows only strings and `Span`s.
    in_text: bool,
    /// The code is the condition of a rule.
    in_rule: bool,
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
    /// Names that were reported as unknown in this code.
    unknown: Set<Symbol>,
    /// The next expression can be a call that starts a task.
    task_ok: bool,
    /// Where an `await` or `spawn` starts that is a statement.
    statement: Option<u32>,
    /// In `!a == b`, the places of `!a` and of all of it: `!` is done first.
    not_first: Option<(Span, Span)>,
    /// The next expression is an argument, and a function there goes to this parameter.
    passing: Option<Passing>,
    /// What `.name` at the start of a chain belongs to: the type that is expected of the whole chain.
    implied: Want,
    /// Nobody needs to hear that a type isn't known, because something around it was reported.
    quiet_implied: bool,
    /// The chain with a `?.` that was checked last, and where each value before a `?.` in it ends.
    skipping: (Span, Vec<u32>),
    /// The member that was last found to stand where no `none` can.
    needs_value: Span,
    /// The variable whose new value is being checked.
    growing: Option<LocalId>,
    /// The place that is assigned to, while it is looked at.
    assigning: Option<Span>,
    /// Each `raw` in a branch that is the value of an argument of a view.
    raws: Vec<Span>,
    /// The members behind each `?.` of the chains around the code whose objects were evaluated, inner ones last.
    chain: Vec<behind::Link>,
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
            inside: None,
            role: None,
            quiet: false,
            shown: Vec::new(),
            in_text: false,
            in_rule: false,
            written: view::Written::default(),
            not_bound: Vec::new(),
            binding: None,
            func: None,
            default_of: None,
            contexts: Vec::new(),
            test: None,
            is_last_moment: false,
            is_with_unclear: false,
            route: None,
            stating: None,
            is_constant: false,
            theme: None,
            needs_wrong: false,
            unknown: Set::default(),
            task_ok: false,
            statement: None,
            not_first: None,
            passing: None,
            implied: None,
            quiet_implied: false,
            skipping: (Span::default(), Vec::new()),
            needs_value: Span::default(),
            growing: None,
            assigning: None,
            raws: Vec::new(),
            chain: Vec::new(),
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
            sync_wanted: false,
            is_wrong: false,
            returns_none: false,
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
                self.c.may_change_state(func)
            }
            EffectKind::Emit(_)
            | EffectKind::Action
            | EffectKind::Wait
            | EffectKind::Closure(_) => true,
            _ => false,
        };
        if changes {
            self.states_changed();
        }
    }

    fn mention(&mut self, what: Mention, span: Span) {
        self.c.uses(what);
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

    /// Introduces a name for a value in the innermost block. In a pattern of a view, it is a cell.
    fn bind_name(&mut self, name: ast::Ident, ty: TyId, kind: VarKind) -> (VarId, PatternVar) {
        let Some(block) = self.binding else {
            let (var, local) = self.declare(name, ty, kind);
            return (var, PatternVar::Local(local));
        };
        let cell = self.new_bound(block, name, ty);
        (self.declare_cell(name, ty, cell), PatternVar::Cell(cell))
    }

    /// Introduces a name for a cell in the innermost block.
    fn declare_cell(&mut self, name: ast::Ident, ty: TyId, cell: CellId) -> VarId {
        self.c.check_reserved(name);
        self.check_duplicate(
            name,
            "views are made again whenever something changes, so a name stands for one thing",
        );
        let kind = DefinitionKind::Let;
        let def = self.c.index.define(name.name, kind, name.span, None, None);
        self.c.index.definitions[def].meaning = Meaning::Type(ty);
        let var = self.vars.push(Variable {
            name: name.name,
            span: name.span,
            def,
            // Without a function around it, the name is only read by functions inside of its block.
            frame: self.frames.len().wrapping_sub(1),
            local: LocalId(u32::MAX),
            cell: Some(cell),
            ty,
            kind: VarKind::Let,
            used: false,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name.name, LocalName::Var(var)));
        self.track(var);
        var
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
            self.check_duplicate(
                name,
                match kind {
                    VarKind::LambdaParam => "",
                    _ => "a `var` can get a new value: leave out the `let`",
                },
            );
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
            cell: None,
            ty,
            kind,
            used: false,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name.name, LocalName::Var(var)));
        self.track(var);
        (var, local)
    }

    /// Introduces a name again that is there already, for a value that it has in an arm. It is the same thing for editors, and
    /// needn't be used.
    fn bind_again(&mut self, name: Symbol, span: Span, ty: TyId, def: DefinitionId) -> PatternVar {
        let (cell, frame) = match self.binding {
            Some(block) => (
                Some(self.new_bound(block, ast::Ident { name, span }, ty)),
                self.frames.len().wrapping_sub(1),
            ),
            None => (None, self.frames.len() - 1),
        };
        let var = self.vars.next_id();
        let local = match cell {
            Some(_) => LocalId(u32::MAX),
            None => {
                let into = &mut self.frames[frame];
                into.vars.push(Some(var));
                into.locals.push(Local {
                    name,
                    ty,
                    mutable: false,
                    span,
                })
            }
        };
        self.vars.push(Variable {
            name,
            span,
            def,
            frame,
            local,
            cell,
            ty,
            kind: VarKind::Param,
            used: true,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name, LocalName::Var(var)));
        self.track(var);
        cell.map_or(PatternVar::Local(local), PatternVar::Cell)
    }

    /// Without a note, it is a parameter.
    fn check_duplicate(&mut self, name: ast::Ident, note: &str) {
        let same = self.names[self.block..]
            .iter()
            .rev()
            .find(|(n, _)| *n == name.name);
        if let Some((_, LocalName::Var(first))) = same {
            let first = &mut self.vars[*first];
            first.used = true;
            let first = first.span;
            let shown = name.name;
            let diagnostic = if note.is_empty() {
                Diagnostic::error(
                    "function.duplicate_parameter",
                    name.span,
                    format!("there are two parameters with the name `{shown}`"),
                )
            } else {
                Diagnostic::error(
                    "name.duplicate",
                    name.span,
                    format!("this block already has a `{shown}`"),
                )
                .note(note)
            };
            self.c
                .report(diagnostic.label(first, "the first one is here"));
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
            if var.like_case {
                let of = self.c.below_optionals(self.c.underlying(var.ty));
                let of = self.c.show(self.c.underlying(of));
                let diagnostic = Diagnostic::warning(
                    "match.new_name",
                    var.span,
                    format!("`{name}` is a new name here, and not the case `.{name}` of `{of}`"),
                );
                self.c.report(if var.used {
                    diagnostic.note("with another name, nobody takes it for the case")
                } else {
                    let title = "match the case";
                    diagnostic.fix(FixStatus::Likely, title, var.span.at_start(), ".")
                });
                continue;
            }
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
                    None => {
                        let mut all = vec![var.span];
                        if var.kind == VarKind::Pattern {
                            // The other alternatives have the name too.
                            let others = self.c.index.references.iter().rev();
                            let others =
                                others.filter(|(span, def)| *def == var.def && *span != var.span);
                            all.extend(others.map(|(span, _)| *span));
                        }
                        let edits = all.into_iter().map(|span| Edit {
                            span,
                            text: "_".into(),
                        });
                        // Somebody gave a name to a whole value in order to use it.
                        let text = &self.c.project.sources.file(var.span.file).text;
                        let before = text[..var.span.start as usize].trim_end();
                        let status = if before.ends_with("let") || before.ends_with("var") {
                            FixStatus::Likely
                        } else {
                            FixStatus::Certain
                        };
                        diagnostic.fix_edits(
                            status,
                            "use `_` where a value isn't needed",
                            edits.collect(),
                        )
                    }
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

    /// The value of a variable in the code of a function, for a function that is made there.
    fn copied(&mut self, var: VarId, frame: usize, span: Span) -> Expr {
        let variable = &self.vars[var];
        let ty = variable.ty;
        let kind = match variable.cell {
            Some(cell) if variable.frame == frame => ExprKind::Cell(cell),
            _ => ExprKind::Local(self.local_in(var, frame)),
        };
        Expr::new(kind, ty, span)
    }

    /// Whether the views around the code are in the block of a cell. In `if let x = a, f(() => x)` the cell of `x` is
    /// for the block after the condition, which isn't there when the lambda is made: it gets a copy.
    fn is_set(&self, cell: CellId) -> bool {
        let Some((comp, inside)) = self.inside else {
            return false;
        };
        let comp = &self.c.program.comps[comp];
        let Some(block) = comp.cells[cell].block else {
            return true;
        };
        std::iter::successors(Some(inside), |b| comp.blocks[*b].parent).any(|b| b == block)
    }

    /// Reads a variable.
    fn read(&mut self, var: VarId, span: Span) -> Expr {
        self.vars[var].used = true;
        let variable = &self.vars[var];
        let home = variable.frame;
        if let Some(cell) = variable.cell
            && (home == self.frames.len().wrapping_sub(1) || self.is_set(cell))
        {
            return Expr::new(ExprKind::Cell(cell), variable.ty, span);
        }
        if let Some(around) = self.shown.iter().position(|s| home < s.frame) {
            let (cell, ty) = self.captured_cell(around, var, span);
            return Expr::new(ExprKind::Cell(cell), ty, span);
        }
        let frame = self.frames.len() - 1;
        let variable = &mut self.vars[var];
        if variable.frame < frame && variable.kind.is_mutable() {
            let between = self.frames[variable.frame + 1..].iter();
            let lambdas = between.map(|f| f.lambda).collect();
            variable.mentions.push((span, lambdas));
        }
        let ty = variable.ty;
        let local = self.local_in(var, frame);
        Expr::new(ExprKind::Local(local), ty, span)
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
            ast::FuncBody::Expr(e) if ret == TypeTable::VIEW => {
                self.view_value(e.span, |b, out| b.view(e, out))
            }
            ast::FuncBody::Block(block) if ret == TypeTable::VIEW => {
                self.view_value(block.span, |b, out| b.views(block, out))
            }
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
