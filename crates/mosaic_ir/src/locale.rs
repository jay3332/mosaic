//! How code gets the locale: the language and region that texts, numbers and dates are written for.
//!
//! In the source, `locale` can be read everywhere. The checker makes a call of [`CURRENT`] from each mention, an intrinsic without
//! arguments. [`crate::mono`] replaces them all at its end, when only code that is used is left and every call says which function it means.
//! After that nobody has to know about it: functions are pure, and what depends on the locale depends on a cell or an argument.
//!
//! - **A function** outside of components gets one more parameter, the last one, if it or something that it calls needs the locale. Calls
//!   pass on theirs.
//!   If everything is kept ([`crate::mono::MonoOptions::keep_all`]), tools may call every function by its id. Then a function stays as it was
//!   written, with the program's own language, and the calls in the program go to a copy of it.
//! - **A lambda** outside of components gets one more captured value: it has the locale of the place where it is written.
//! - **A constant** that needs it becomes a function, because it has a value for each locale.
//! - **A component** and its functions read a cell. That is the fact `locale` about the surroundings ([`CellKind::Environment`]), which changes
//!   when the person chooses another language. If something in the program provides the context `locale`, it is the value of the context where
//!   the instance is, and the fact if there is none.
//! - **What is written inside of `provide locale = … { }`** has the value given there, which is kept in a `let` in front of it.
//! - **Everything else**, such as the defaults of other contexts and tests, has the program's own language. A test `with { locale: … }` has
//!   that one.
//!
//! Two more facts go the same way. They have no context, and everything else has the value from the start of a program.
//! - **The fonts of a window** are a number that is another one after a font has arrived. Every size of a text depends on them, and
//!   `text_size` of the library passes [`FONTS`] on to say so.
//! - **Whether `storage` can write** is [`STORAGE_PROBLEM`], for `storage.problem`.
//! - **Whether a field has the focus** is [`TYPING`], for `focus.is_typing`.

mod words;

use std::collections::HashMap;

use mosaic_base::{BitSet, Idx, IndexVec, Span, Symbol};

use crate::{
    Arm, BlockId, Cell, CellId, CellKind, Code, Component, Const, ContextId, Expr, ExprKind, Func,
    FuncBody, FuncId, Global, GlobalId, Local, LocalId, Pattern, PatternVar, Program, Stmt,
    StmtKind, Ty, TyId, TypeTable, View,
    visit::{Visitor, VisitorMut, read, write},
};

pub use words::words;

/// The intrinsic that a mention of `locale` calls, a function that gives a `Locale` of the standard library. There is none after
/// [`crate::mono`].
pub const CURRENT: &str = "locale.current";

/// The intrinsic that gives the state of the fonts, an `int`. There is none after [`crate::mono`] either.
pub const FONTS: &str = "fonts_now";

/// The intrinsic that says why `storage` can't write, an optional enum. There is none after [`crate::mono`] either.
pub const STORAGE_PROBLEM: &str = "storage_problem";

/// The intrinsic that says whether a field has the focus, a `bool`. There is none after [`crate::mono`] either.
pub const TYPING: &str = "typing_now";

/// The language of a program that doesn't say which one it is written in, as in [`Program::languages`].
pub const DEFAULT_LANGUAGE: &str = "en";

/// The name of the function that the checker makes for a program with translations: it takes the tag of a locale and gives the place of its
/// language in [`Program::languages`].
pub const LANGUAGE_INDEX: &str = "language_index";

/// The fact about the surroundings that says which way the layout runs, and the context by which a test sets it.
const DIRECTION: &str = "direction";

/// Which way lines run in the languages of a program, and so its layout: that of a window is the direction of the language that is shown in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Directions {
    /// All of them are written from left to right.
    LeftToRight,
    /// All of them are written from right to left.
    RightToLeft,
    /// It depends on the language that somebody gets.
    Both,
}

impl Program {
    /// The directions of the languages.
    pub fn directions(&self) -> Directions {
        let is_right =
            |tag: &Symbol| mosaic_locale::Locale::new("", tag.as_str()).is_right_to_left();
        match self.languages.iter().filter(|tag| is_right(tag)).count() {
            0 => Directions::LeftToRight,
            all if all == self.languages.len() => Directions::RightToLeft,
            _ => Directions::Both,
        }
    }

    /// Whether `direction` is `.left_to_right` wherever the program reads it: no language of the program is written from right to left, and no
    /// test and no view wants it so.
    pub fn is_left_to_right(&self) -> bool {
        self.directions() == Directions::LeftToRight
            && !self
                .contexts
                .iter()
                .any(|context| context.name == DIRECTION)
            && self.has_no_turned_view()
    }
}

/// Something about the surroundings that code can ask for everywhere, and that this module hands over.
struct Fact {
    /// The intrinsic that a mention calls.
    current: &'static str,
    /// The name of the fact, and of the context if it has one.
    name: &'static str,
    has_context: bool,
    /// The value for code that nobody can give another one.
    own: fn(&Program) -> ExprKind,
}

const FACTS: [Fact; 4] = [
    Fact {
        current: CURRENT,
        name: "locale",
        has_context: true,
        own: own_language,
    },
    Fact {
        current: FONTS,
        name: "fonts",
        has_context: false,
        own: |_| ExprKind::Const(Const::Int(0)),
    },
    Fact {
        current: STORAGE_PROBLEM,
        name: "storage_problem",
        has_context: false,
        own: |_| ExprKind::None,
    },
    Fact {
        current: TYPING,
        name: "typing",
        has_context: false,
        own: |_| ExprKind::Const(Const::Bool(false)),
    },
];

/// The program's own language, as a `Locale`.
fn own_language(program: &Program) -> ExprKind {
    let language = program.languages.first();
    let tag = language.map_or_else(|| Symbol::new(DEFAULT_LANGUAGE), |l| *l);
    let tag = ExprKind::Const(Const::Str(tag));
    ExprKind::Struct(vec![Expr::new(tag, TypeTable::STR, Span::default())])
}

/// Replaces every call of [`CURRENT`], [`FONTS`], [`STORAGE_PROBLEM`] and [`TYPING`]. With `keep_ids` a function that somebody has the id of keeps its
/// parameters.
pub(crate) fn resolve(program: &mut Program, keep_ids: bool) {
    for fact in &FACTS {
        hand_over(program, fact, keep_ids);
    }
}

fn hand_over(program: &mut Program, fact: &'static Fact, keep_ids: bool) {
    let current: BitSet = (program.funcs.iter_enumerated())
        .filter(|(_, f)| is_current(f, fact))
        .map(|(id, _)| id.index())
        .collect();
    let Some(ty) = (current.iter().next()).map(|f| program.funcs.raw[f].ret) else {
        return;
    };
    let mut mentions = self::mentions(program, &current);
    if keep_ids && copy_named(program, &mentions.funcs) {
        mentions = self::mentions(program, &current);
    }
    let mut pass = Pass {
        fact,
        ty,
        optional: match fact.has_context {
            true => program.types.intern(Ty::Optional(ty)),
            false => ty,
        },
        current,
        mentions,
        constants: HashMap::new(),
        wrappers: HashMap::new(),
    };
    pass.functions(program);
    let context = (program.contexts.iter_enumerated())
        .find(|(_, c)| fact.has_context && c.name == fact.name && c.ty == ty)
        .map(|(id, _)| id);
    pass.components(program, context);
    pass.everything_else(program, context);
}

/// Makes copies of functions, which take over all their uses in the program. Whether there are any.
fn copy_named(program: &mut Program, funcs: &BitSet) -> bool {
    struct Move(HashMap<FuncId, FuncId>);
    impl VisitorMut for Move {
        fn expr(&mut self, e: &mut Expr) {
            if let ExprKind::Call(id, ..)
            | ExprKind::CallMut(id, ..)
            | ExprKind::Closure(id, _)
            | ExprKind::Background(id, _) = &mut e.kind
            {
                *id = self.0.get(id).copied().unwrap_or(*id);
            }
            write::walk_expr(self, e);
        }
    }
    let mut copies = HashMap::new();
    for id in funcs.iter().map(FuncId::new) {
        // What captures something is a lambda, and nobody outside can call that.
        if program.funcs[id].captures == 0 {
            let copy = program.funcs[id].clone();
            copies.insert(id, program.funcs.push(copy));
        }
    }
    let found = !copies.is_empty();
    write::walk_program(&mut Move(copies), program);
    found
}

fn is_current(f: &Func, fact: &Fact) -> bool {
    matches!(&f.body, FuncBody::Intrinsic(name) if crate::intrinsics::normalized(name.as_str()) == fact.current)
}

/// What needs the locale and gets it handed over, directly or through what it calls.
struct Mentions {
    /// Functions outside of components.
    funcs: BitSet,
    constants: BitSet,
    /// Functions that something calls.
    called: BitSet,
    /// Functions that something uses as a value.
    values: BitSet,
    /// Functions whose arguments the runtime gives, so that they can't have another one.
    fixed: BitSet,
}

fn mentions(program: &Program, current: &BitSet) -> Mentions {
    /// Who mentions what: functions and, after them, constants.
    struct Walk {
        by: Vec<Vec<usize>>,
        /// What is being walked, if it can have the locale handed over.
        at: Option<usize>,
        called: BitSet,
        values: BitSet,
        funcs: usize,
    }
    impl Walk {
        fn found(&mut self, what: usize) {
            self.by[what].extend(self.at);
        }
    }
    impl Visitor for Walk {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                ExprKind::Call(id, ..) | ExprKind::CallMut(id, ..) => {
                    self.called.insert(id.index());
                    self.found(id.index());
                }
                ExprKind::Closure(id, _) | ExprKind::Background(id, _) => {
                    self.values.insert(id.index());
                    self.found(id.index());
                }
                ExprKind::Global(id) => self.found(self.funcs + id.index()),
                _ => {}
            }
            read::walk_expr(self, e);
        }
        fn func(&mut self, _: &Func) {}
    }

    let mut fixed = BitSet::new();
    for f in (program.refined.iter().map(|r| r.condition)).chain(
        program
            .opaques
            .iter()
            .flat_map(|o| o.close.into_iter().chain(o.cancel)),
    ) {
        fixed.insert(f.index());
    }
    for kernel in &program.kernels {
        fixed.insert(kernel.func.index());
        fixed.insert(kernel.reference.index());
        for (_, f) in &kernel.impls {
            fixed.insert(f.index());
        }
    }

    let count = program.funcs.len();
    let mut walk = Walk {
        by: vec![Vec::new(); count + program.globals.len()],
        at: None,
        called: BitSet::new(),
        values: BitSet::new(),
        funcs: count,
    };
    read::walk_program(&mut walk, program);
    for (id, func) in program.funcs.iter_enumerated() {
        if let FuncBody::Expr(body) = &func.body {
            let gets_it = func.owner.is_none() && !fixed.contains(id.index());
            walk.at = gets_it.then_some(id.index());
            walk.expr(body);
        }
    }
    for (id, global) in program.globals.iter_enumerated() {
        walk.at = Some(count + id.index());
        walk.code(&global.value);
    }

    let mut todo: Vec<usize> = current.iter().collect();
    let mut found = BitSet::new();
    while let Some(what) = todo.pop() {
        todo.extend(walk.by[what].iter().filter(|by| found.insert(**by)));
    }
    // What nobody here calls is called by the runtime, which only knows the arguments that were written.
    let mut funcs = BitSet::new();
    for id in found.iter().filter(|i| *i < count) {
        let is_used = walk.called.contains(id) || walk.values.contains(id);
        if is_used { &mut funcs } else { &mut fixed }.insert(id);
    }
    Mentions {
        funcs,
        constants: found.iter().filter_map(|i| i.checked_sub(count)).collect(),
        called: walk.called,
        values: walk.values,
        fixed,
    }
}

struct Pass {
    fact: &'static Fact,
    /// The type of its value, such as `Locale`.
    ty: TyId,
    /// `Locale?`, for a fact with a context.
    optional: TyId,
    current: BitSet,
    mentions: Mentions,
    /// The functions that took the place of constants.
    constants: HashMap<GlobalId, FuncId>,
    /// For functions that are called and used as values too: lambdas that call them with the locale of where they are made.
    wrappers: HashMap<FuncId, FuncId>,
}

impl Pass {
    // Functions

    fn functions(&mut self, program: &mut Program) {
        for id in self.mentions.constants.iter().map(GlobalId::new) {
            let func = self.function_of(program, id);
            self.constants.insert(id, func);
        }
        let mut places = HashMap::new();
        let all: Vec<FuncId> = self.mentions.funcs.iter().map(FuncId::new).collect();
        for id in all.into_iter().chain(self.constants.values().copied()) {
            let func = &mut program.funcs[id];
            let place = if self.is_lambda(id) {
                func.captures += 1;
                func.captures
            } else {
                func.params += 1;
                if !func.defaults.is_empty() {
                    func.defaults.push(None);
                }
                func.captures + func.params
            };
            places.insert(id, self.insert_local(func, place - 1));
        }
        let bodies: Vec<FuncId> = program.funcs.indices().collect();
        for id in bodies {
            if let Some(local) = places.get(&id)
                && !self.is_lambda(id)
                && self.mentions.values.contains(id.index())
            {
                let wrapper = self.wrapper(program, id, *local);
                self.wrappers.insert(id, program.funcs.push(wrapper));
            }
        }
        for (id, local) in places {
            self.rewrite_func(program, id, ExprKind::Local(local));
        }
        for id in self.mentions.fixed.iter().map(FuncId::new) {
            self.fixed(program, id);
        }
    }

    /// Whether a function is only used as a value, so that it can capture the locale.
    fn is_lambda(&self, id: FuncId) -> bool {
        !self.mentions.called.contains(id.index()) && self.mentions.values.contains(id.index())
    }

    /// A function without parameters that gives the value of a constant.
    fn function_of(&self, program: &mut Program, id: GlobalId) -> FuncId {
        let global = &mut program.globals[id];
        let nothing = Expr::new(ExprKind::Const(Const::Void), TypeTable::VOID, global.span);
        let value = std::mem::replace(&mut global.value, Code::constant(nothing));
        let ret = std::mem::replace(&mut global.ty, TypeTable::VOID);
        let Global { name, span, .. } = *global;
        program.funcs.push(Func {
            name,
            span,
            owner: None,
            generics: Vec::new(),
            locals: value.locals,
            captures: 0,
            params: 0,
            defaults: Vec::new(),
            inout_self: false,
            ret,
            is_async: false,
            body: FuncBody::Expr(value.expr),
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: true,
        })
    }

    /// Makes room for the locale among the locals of a function.
    fn insert_local(&self, func: &mut Func, at: u32) -> LocalId {
        struct Shift(u32);
        impl VisitorMut for Shift {
            fn local(&mut self, id: &mut LocalId) {
                id.0 += u32::from(id.0 >= self.0);
            }
        }
        if let FuncBody::Expr(body) = &mut func.body {
            Shift(at).expr(body);
        }
        let local = self.new_local(func.span);
        func.locals.raw.insert(at as usize, local);
        LocalId(at)
    }

    fn new_local(&self, span: Span) -> Local {
        Local {
            name: Symbol::new(self.fact.name),
            ty: self.ty,
            mutable: false,
            span,
        }
    }

    /// `(a, b) => func(a, b, locale)`, with `locale` captured. `last` is the parameter of `func` for it.
    fn wrapper(&self, program: &mut Program, id: FuncId, last: LocalId) -> Func {
        let func = &program.funcs[id];
        let span = func.span;
        let params = &func.locals.raw[..last.index()];
        let mut locals = IndexVec::from_iter([self.new_local(span)]);
        locals.raw.extend(params.iter().cloned());
        let mut values: Vec<Expr> = (params.iter().enumerate())
            .map(|(i, p)| Expr::new(ExprKind::Local(LocalId(i as u32 + 1)), p.ty, span))
            .collect();
        values.push(Expr::new(ExprKind::Local(LocalId(0)), self.ty, span));
        let mut body = Expr::new(ExprKind::Call(id, Vec::new(), values), func.ret, span);
        if func.is_async {
            body.ty = program.types.intern(Ty::Task(func.ret));
            body = Expr::new(ExprKind::Await(Box::new(body)), func.ret, span);
        }
        Func {
            locals,
            captures: 1,
            params: params.len() as u32,
            defaults: Vec::new(),
            body: FuncBody::Expr(body),
            ..func.clone()
        }
    }

    fn rewrite_func(&self, program: &mut Program, id: FuncId, source: ExprKind) {
        let none = FuncBody::None;
        let mut body = std::mem::replace(&mut program.funcs[id].body, none);
        if let FuncBody::Expr(body) = &mut body {
            Rewrite::new(self, source).expr(body);
        }
        program.funcs[id].body = body;
    }

    /// A function that can't get an argument begins with a `let`.
    fn fixed(&self, program: &mut Program, id: FuncId) {
        let own = (self.fact.own)(program);
        let func = &mut program.funcs[id];
        let FuncBody::Expr(body) = &mut func.body else {
            return;
        };
        if !self.is_needed(|v| v.expr(body)) {
            return;
        }
        let local = func.locals.push(self.new_local(func.span));
        Rewrite::new(self, ExprKind::Local(local)).expr(body);
        // What a test gives is evaluated here once more, which nobody notices: it has no effects.
        let given = (program.tests.iter())
            .filter(|t| t.func == id)
            .flat_map(|t| &t.contexts)
            .filter(|_| self.fact.has_context)
            .find(|(_, code)| code.expr.ty == self.ty)
            .map(|(_, code)| code.clone());
        let mut value =
            given.unwrap_or_else(|| Code::constant(Expr::new(own.clone(), self.ty, func.span)));
        struct Shift(u32);
        impl VisitorMut for Shift {
            fn local(&mut self, id: &mut LocalId) {
                id.0 += self.0;
            }
        }
        Shift(func.locals.len() as u32).expr(&mut value.expr);
        Rewrite::new(self, own).expr(&mut value.expr);
        func.locals.raw.extend(value.locals.raw);
        let (ty, span) = (body.ty, body.span);
        let kind = StmtKind::Let(local, value.expr);
        let rest = std::mem::replace(body, Expr::new(ExprKind::Error, ty, span));
        body.kind = ExprKind::Block(vec![Stmt { kind, span }], Some(Box::new(rest)));
    }

    /// Whether a walk meets something that needs the locale.
    fn is_needed(&self, walk: impl FnOnce(&mut Find<'_>)) -> bool {
        let mut find = Find {
            pass: self,
            found: false,
        };
        walk(&mut find);
        find.found
    }

    // Components

    fn components(&self, program: &mut Program, context: Option<ContextId>) {
        // The functions of each component that need it, with the block whose cells they can use.
        let mut funcs: Vec<Vec<(FuncId, BlockId)>> = vec![Vec::new(); program.comps.len()];
        for (id, func) in program.funcs.iter_enumerated() {
            if let (Some((comp, block)), FuncBody::Expr(body)) = (func.owner, &func.body)
                && self.is_needed(|v| v.expr(body))
            {
                funcs[comp.index()].push((id, block));
            }
        }
        let is_provided = context.is_some_and(|id| is_provided(program, id));
        for (id, funcs) in program.comps.indices().zip(funcs) {
            let cells = self.component(
                &mut program.comps[id],
                !funcs.is_empty(),
                context,
                is_provided,
            );
            for (func, block) in funcs {
                self.rewrite_func(program, func, cells.source(Some(block)));
            }
        }
    }

    /// Makes the cells that a component needs, and lets its code read them.
    fn component(
        &self,
        comp: &mut Component,
        funcs_need_it: bool,
        context: Option<ContextId>,
        is_provided: bool,
    ) -> Cells {
        let mut cells = Cells {
            own: None,
            lets: HashMap::new(),
            parents: comp.blocks.iter().map(|b| b.parent).collect(),
        };
        if let Some(context) = context.filter(|_| is_provided) {
            self.keep_provided(comp, context, &mut cells);
        }
        let is_context = |c: &Cell| matches!(c.kind, CellKind::Context(of) if Some(of) == context);
        // The component can consume it by name, although it doesn't have to.
        let consumed = comp.cells.iter_enumerated().find(|(_, c)| is_context(c));
        let consumed = consumed.map(|(id, _)| id);
        if consumed.is_some() || funcs_need_it || self.is_needed(|v| v.component(comp)) {
            let kind = match context.filter(|_| is_provided) {
                Some(context) => self.of_context(comp, context),
                None => CellKind::Environment(Symbol::new(self.fact.name)),
            };
            cells.own = Some(match consumed {
                Some(id) => {
                    comp.cells[id].kind = kind;
                    id
                }
                None => comp.cells.push(self.cell(comp.span, None, kind, self.ty)),
            });
            let mut rewrite = Rewrite {
                pass: self,
                source: cells.source(None),
                cells: Some(&cells),
            };
            rewrite.component(comp);
        }
        cells
    }

    fn cell(&self, span: Span, block: Option<BlockId>, kind: CellKind, ty: TyId) -> Cell {
        Cell {
            name: Symbol::new(self.fact.name),
            ty,
            kind,
            block,
            span,
        }
    }

    /// The value of the context where an instance is, or the fact about the surroundings if nothing gives it.
    fn of_context(&self, comp: &mut Component, context: ContextId) -> CellKind {
        let span = comp.span;
        let mut new = |kind, ty| comp.cells.push(self.cell(span, None, kind, ty));
        let given = new(CellKind::Context(context), self.optional);
        let fact = new(CellKind::Environment(Symbol::new(self.fact.name)), self.ty);
        let local = LocalId(0);
        let arm = |pattern, body| Arm {
            pattern,
            guard: None,
            body: Expr::new(body, self.ty, span),
        };
        let some = Pattern::Some(Box::new(Pattern::Bind(PatternVar::Local(local))));
        let arms = vec![
            arm(some, ExprKind::Local(local)),
            arm(Pattern::None, ExprKind::Cell(fact)),
        ];
        let given = Expr::new(ExprKind::Cell(given), self.optional, span);
        CellKind::Computed(Code {
            locals: IndexVec::from_iter([self.new_local(span)]),
            expr: Expr::new(ExprKind::Match(Box::new(given), arms), self.ty, span),
            deps: BitSet::new(),
            needs_size: false,
        })
    }

    /// Puts the value of each `provide locale = …` into a `let` in front of it, for what is written inside.
    fn keep_provided(&self, comp: &mut Component, context: ContextId, cells: &mut Cells) {
        struct Keep<'a> {
            pass: &'a Pass,
            context: ContextId,
            cells: &'a mut Cells,
            all: &'a mut IndexVec<CellId, Cell>,
            lets: Vec<CellId>,
        }
        impl VisitorMut for Keep<'_> {
            fn view(&mut self, block: BlockId, view: &mut View) {
                write::walk_view(self, block, view);
                let View::ProvideContext {
                    context,
                    value,
                    body,
                } = view
                else {
                    return;
                };
                if *context == self.context {
                    let (pass, span) = (self.pass, value.expr.span);
                    let nothing = Expr::new(ExprKind::Error, pass.ty, span);
                    let given = std::mem::replace(value, Code::constant(nothing));
                    let kind = CellKind::Let(given);
                    let cell = self.all.push(pass.cell(span, Some(block), kind, pass.ty));
                    value.expr.kind = ExprKind::Cell(cell);
                    pass.wrap(&mut value.expr);
                    self.lets.push(cell);
                    self.cells.lets.insert(*body, cell);
                }
            }
        }
        for id in comp.blocks.indices() {
            let mut views = std::mem::take(&mut comp.blocks[id].views);
            let mut keep = Keep {
                pass: self,
                context,
                cells,
                all: &mut comp.cells,
                lets: Vec::new(),
            };
            for view in &mut views {
                keep.view(id, view);
            }
            let lets = keep.lets;
            comp.blocks[id].views = views;
            comp.blocks[id].lets.extend(lets);
        }
    }

    /// Makes a `Locale?` from a `Locale`.
    fn wrap(&self, value: &mut Expr) {
        let whole = Expr::new(ExprKind::Error, self.optional, value.span);
        let inner = std::mem::replace(value, whole);
        value.kind = ExprKind::Some(Box::new(inner));
    }

    // Everything else

    /// What has no way to get a locale gets the program's own language.
    fn everything_else(&self, program: &mut Program, context: Option<ContextId>) {
        struct Rest<'a>(Rewrite<'a>);
        impl VisitorMut for Rest<'_> {
            fn expr(&mut self, e: &mut Expr) {
                self.0.expr(e);
            }
            fn component(&mut self, _: &mut Component) {}
            fn func(&mut self, func: &mut Func) {
                let defaults = func.defaults.iter_mut().flatten();
                defaults.for_each(|d| self.code(d));
            }
        }
        let source = (self.fact.own)(program);
        // Nobody calls it any more, and no runtime has it.
        for id in self.current.iter().map(FuncId::new) {
            program.funcs[id].body =
                FuncBody::Expr(Expr::new(source.clone(), self.ty, Span::default()));
        }
        write::walk_program(&mut Rest(Rewrite::new(self, source)), program);
        if let Some(id) = context.filter(|id| is_provided(program, *id)) {
            self.make_optional(program, id);
        }
    }

    /// Where nothing gives the context a value, the fact about the surroundings counts, so there it is `none`.
    fn make_optional(&self, program: &mut Program, id: ContextId) {
        struct Renders<'a>(&'a Pass, ContextId);
        impl VisitorMut for Renders<'_> {
            fn expr(&mut self, e: &mut Expr) {
                write::walk_expr(self, e);
                if let ExprKind::Render(render) = &mut e.kind {
                    let given = render.contexts.iter_mut().filter(|(id, _)| *id == self.1);
                    given.for_each(|(_, value)| self.0.wrap(value));
                }
            }
        }
        write::walk_program(&mut Renders(self, id), program);
        let in_tests = program.tests.iter_mut().flat_map(|t| &mut t.contexts);
        for (_, code) in in_tests.filter(|(of, _)| *of == id) {
            self.wrap(&mut code.expr);
        }
        let context = &mut program.contexts[id];
        context.ty = self.optional;
        context.default = Code::constant(Expr::new(ExprKind::None, self.optional, context.span));
    }
}

/// The cells with the locale in a component.
struct Cells {
    /// For everything that isn't inside of a `provide locale`.
    own: Option<CellId>,
    /// By the block of a `provide locale`.
    lets: HashMap<BlockId, CellId>,
    /// The parent of each block.
    parents: IndexVec<BlockId, Option<BlockId>>,
}

impl Cells {
    /// What code reads that can use the cells of a block.
    fn source(&self, mut block: Option<BlockId>) -> ExprKind {
        while let Some(at) = block {
            if let Some(cell) = self.lets.get(&at) {
                return ExprKind::Cell(*cell);
            }
            // Components without views have no blocks, and their functions are in the first one.
            block = self.parents.get(at).copied().flatten();
        }
        self.own.map_or(ExprKind::Error, ExprKind::Cell)
    }
}

/// Looks for what needs the locale.
struct Find<'a> {
    pass: &'a Pass,
    found: bool,
}

impl Visitor for Find<'_> {
    fn expr(&mut self, e: &Expr) {
        let pass = self.pass;
        self.found |= match &e.kind {
            ExprKind::Call(id, ..)
            | ExprKind::CallMut(id, ..)
            | ExprKind::Closure(id, _)
            | ExprKind::Background(id, _) => {
                pass.current.contains(id.index()) || pass.mentions.funcs.contains(id.index())
            }
            ExprKind::Global(id) => pass.mentions.constants.contains(id.index()),
            _ => false,
        };
        if !self.found {
            read::walk_expr(self, e);
        }
    }
}

/// Puts an expression for the locale wherever it is needed.
struct Rewrite<'a> {
    pass: &'a Pass,
    source: ExprKind,
    /// In a component, where `source` comes from.
    cells: Option<&'a Cells>,
}

impl<'a> Rewrite<'a> {
    fn new(pass: &'a Pass, source: ExprKind) -> Self {
        Self {
            pass,
            source,
            cells: None,
        }
    }
}

impl VisitorMut for Rewrite<'_> {
    fn scope(&mut self, block: Option<BlockId>) {
        if let Some(cells) = self.cells {
            self.source = cells.source(block);
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let pass = self.pass;
        let locale = || Expr::new(self.source.clone(), pass.ty, e.span);
        match &mut e.kind {
            ExprKind::Call(id, ..) if pass.current.contains(id.index()) => {
                e.kind = self.source.clone();
            }
            ExprKind::Call(id, _, values) | ExprKind::CallMut(id, _, _, values)
                if pass.mentions.funcs.contains(id.index()) =>
            {
                values.push(locale());
            }
            ExprKind::Closure(id, captures) | ExprKind::Background(id, captures) => {
                if let Some(wrapper) = pass.wrappers.get(id) {
                    *id = *wrapper;
                    captures.push(locale());
                } else if pass.mentions.funcs.contains(id.index()) {
                    captures.push(locale());
                }
            }
            ExprKind::Global(id) => {
                if let Some(func) = pass.constants.get(id) {
                    e.kind = ExprKind::Call(*func, Vec::new(), vec![locale()]);
                }
            }
            _ => {}
        }
    }
}

/// Whether something gives the context a value.
fn is_provided(program: &Program, context: ContextId) -> bool {
    struct Given(ContextId, bool);
    impl Visitor for Given {
        fn view(&mut self, block: BlockId, view: &View) {
            self.1 |= matches!(view, View::ProvideContext { context, .. } if *context == self.0);
            read::walk_view(self, block, view);
        }
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Render(render) = &e.kind {
                self.1 |= render.contexts.iter().any(|(id, _)| *id == self.0);
            }
            read::walk_expr(self, e);
        }
    }
    let mut given = Given(context, false);
    read::walk_program(&mut given, program);
    given.1 || (program.tests.iter()).any(|t| t.contexts.iter().any(|(id, _)| *id == context))
}
