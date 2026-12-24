//! Checks expressions, statements and patterns.

use mosaic_abi::PropId;
use mosaic_base::{BitSet, IndexVec};

use super::{Stage, Validator, local_name};
use crate::{
    BlockId, CellId, CellKind, Code, CompId, Const, Dim, Expr, ExprKind, Func, FuncId, Iter,
    JsonOp, Local, LocalId, Pattern, PatternVar, Place, PlaceRoot, PlaceStep, Render, Stmt,
    StmtKind, Ty, TyId, TypeTable, UnaryOp, print,
    types_util::{Env, binary_type, converts, matches},
};

/// Where a piece of code runs.
#[derive(Clone, Copy)]
pub(super) struct At {
    /// The component whose cells it can use.
    pub comp: Option<CompId>,
    /// The block whose cells it can use too.
    pub block: Option<BlockId>,
    /// Number of type parameters in scope.
    pub generics: usize,
    /// In a spec or an exploration, where views can be asked about.
    pub spec: bool,
}

/// What a code in a view has to be.
#[derive(Clone, Copy)]
pub(super) enum Want<'a> {
    /// Something of a component's type, with these type arguments.
    Prop(CompId, TyId, &'a [TyId]),
    /// The value of a node's property.
    Attr(PropId),
    /// A `bool`.
    Condition,
}

/// Which locals have a value; `None` where the code can't be reached.
type Flow = Option<BitSet>;

fn join(a: Flow, b: Flow) -> Flow {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => Some(a.iter().filter(|i| b.contains(*i)).collect()),
    }
}

/// Checks one body: a function's, or a code's.
struct Body<'v, 'a> {
    v: &'v mut Validator<'a>,
    at: At,
    locals: &'a IndexVec<LocalId, Local>,
    /// The function whose body this is; codes have none and can't return.
    func: Option<&'a Func>,
    /// Locals that have been introduced anywhere so far.
    introduced: BitSet,
    /// Block cells that patterns have bound.
    bound_cells: Vec<CellId>,
    flow: Flow,
    /// For each loop around, what is set after leaving it with `break`.
    loops: Vec<Flow>,
    in_defer: bool,
}

impl<'a> Validator<'a> {
    /// Checks a code and gives the block cells its patterns bind.
    pub(super) fn code(&mut self, at: At, code: &'a Code, expected: TyId) -> Vec<CellId> {
        let mut body = Body::new(self, at, &code.locals, None);
        body.typed(&code.expr, expected, "the value");
        body.bound_cells
    }

    /// Checks a code that is a property, attribute or condition of a view.
    pub(super) fn view_code(&mut self, at: At, code: &'a Code, want: Want<'a>) {
        let mut body = Body::new(self, at, &code.locals, None);
        body.expr(&code.expr);
        body.wanted(&code.expr, want);
    }

    /// Checks an expression without locals.
    pub(super) fn plain(&mut self, at: At, expr: &'a Expr, expected: TyId) {
        static NONE: IndexVec<LocalId, Local> = IndexVec::new();
        Body::new(self, at, &NONE, None).typed(expr, expected, "the value");
    }

    /// Checks a pattern outside of code, such as that of a view `match`, and gives the block cells it binds.
    pub(super) fn view_pattern(
        &mut self,
        at: At,
        pattern: &'a Pattern,
        ty: TyId,
    ) -> Vec<CellId> {
        static NONE: IndexVec<LocalId, Local> = IndexVec::new();
        let mut body = Body::new(self, at, &NONE, None);
        body.pattern(pattern, ty);
        body.bound_cells
    }

    pub(super) fn body(&mut self, at: At, func: &'a Func, expr: &'a Expr) {
        let mut body = Body::new(self, at, &func.locals, Some(func));
        for i in 0..(func.captures + func.params) as usize {
            body.introduced.insert(i);
        }
        body.flow = Some(body.introduced.clone());
        body.typed(expr, func.ret, "the result");
    }

    /// Whether `cell` can be used where `at` is.
    pub(super) fn visible(&self, at: At, cell: CellId) -> bool {
        let Some(comp) = at.comp else { return false };
        match self.program.comps[comp].cells[cell].block {
            None => true,
            Some(block) => self.inside(comp, at.block, block),
        }
    }

    /// Whether `inner` is `outer` or nested in it.
    pub(super) fn inside(&self, comp: CompId, inner: Option<BlockId>, outer: BlockId) -> bool {
        let blocks = &self.program.comps[comp].blocks;
        let mut at = inner;
        for _ in 0..=blocks.len() {
            match at {
                Some(block) if block == outer => return true,
                Some(block) => at = blocks.get(block).and_then(|b| b.parent),
                None => return false,
            }
        }
        false
    }
}

impl<'v, 'a> Body<'v, 'a> {
    fn new(
        v: &'v mut Validator<'a>,
        at: At,
        locals: &'a IndexVec<LocalId, Local>,
        func: Option<&'a Func>,
    ) -> Self {
        Self {
            v,
            at,
            locals,
            func,
            introduced: BitSet::new(),
            bound_cells: Vec::new(),
            flow: Some(BitSet::new()),
            loops: Vec::new(),
            in_defer: false,
        }
    }

    fn error(&mut self, e: &Expr, message: impl std::fmt::Display) {
        let mut text = print::expr(self.v.program, self.at.comp, self.locals, e);
        if let Some((end, _)) = text.char_indices().nth(200) {
            text.truncate(end);
            text.push('…');
        }
        self.v.error(format!("{message}, in `{text}`"));
    }

    fn ty(&self, id: TyId) -> &'a Ty {
        self.v.program.types.get(id)
    }

    fn name(&self, ty: TyId) -> String {
        self.v.ty_name(ty)
    }

    /// Whether a value of `actual` can be used where `expected` is wanted without a conversion.
    fn accepts(&self, expected: TyId, actual: TyId) -> bool {
        expected == actual
            || actual == TypeTable::NEVER
            || (self.v.stage == Stage::Checked
                && (expected == TypeTable::ERROR || actual == TypeTable::ERROR))
    }

    /// Checks an expression and that it has this type.
    fn typed(&mut self, e: &'a Expr, expected: TyId, what: &str) {
        self.expr(e);
        self.has_type(e, expected, what);
    }

    fn has_type(&mut self, e: &Expr, expected: TyId, what: &str) {
        if !self.accepts(expected, e.ty) {
            let message = format!(
                "{what} is `{}` instead of `{}`",
                self.name(e.ty),
                self.name(expected)
            );
            self.error(e, message);
        }
    }

    /// Checks that `actual` is what `pattern` means in `env`.
    fn fits(&mut self, e: &Expr, pattern: TyId, env: Env<'_>, actual: TyId, what: &str) {
        if actual == TypeTable::NEVER
            || (self.v.stage == Stage::Checked
                && (actual == TypeTable::ERROR || pattern == TypeTable::ERROR))
        {
            return;
        }
        if !matches(&self.v.program.types, pattern, env, actual) {
            let message = format!(
                "{what} is `{}` instead of `{}`",
                self.name(actual),
                self.name(pattern)
            );
            self.error(e, message);
        }
    }

    /// The type of `e` itself must be this.
    fn result(&mut self, e: &Expr, expected: TyId) {
        if e.ty != expected
            && !(self.v.stage == Stage::Checked
                && (e.ty == TypeTable::ERROR || expected == TypeTable::ERROR))
        {
            let message = format!(
                "the type is recorded as `{}` instead of `{}`",
                self.name(e.ty),
                self.name(expected)
            );
            self.error(e, message);
        }
    }

    fn condition(&mut self, e: &'a Expr) -> (Flow, Flow) {
        let split = match &e.kind {
            ExprKind::Unary(UnaryOp::Not, a) if a.ty == TypeTable::BOOL => {
                let (yes, no) = self.condition(a);
                (no, yes)
            }
            ExprKind::And(a, b) => {
                let (yes, no) = self.condition(a);
                self.flow = yes;
                let (both, second) = self.condition(b);
                (both, join(no, second))
            }
            ExprKind::Or(a, b) => {
                let (yes, no) = self.condition(a);
                self.flow = no;
                let (second, neither) = self.condition(b);
                (join(yes, second), neither)
            }
            ExprKind::Is(value, pattern) => {
                self.expr(value);
                let no = self.flow.clone();
                self.pattern(pattern, value.ty);
                (self.flow.take(), no)
            }
            ExprKind::Const(Const::Bool(true)) => (self.flow.take(), None),
            ExprKind::Const(Const::Bool(false)) => (None, self.flow.take()),
            _ => {
                self.expr(e);
                (self.flow.clone(), self.flow.take())
            }
        };
        self.has_type(e, TypeTable::BOOL, "a condition");
        split
    }

    fn exprs(&mut self, es: &'a [Expr]) {
        for e in es {
            self.expr(e);
        }
    }

    /// Checks parts against one type each.
    fn parts(&mut self, e: &Expr, parts: &'a [Expr], types: &[TyId], env: Env<'_>, what: &str) {
        self.exprs(parts);
        if parts.len() != types.len() {
            let message = format!("{} {what}s instead of {}", parts.len(), types.len());
            self.error(e, message);
            return;
        }
        for (part, ty) in parts.iter().zip(types) {
            self.fits(part, *ty, env, part.ty, what);
        }
    }

    fn expr(&mut self, e: &'a Expr) {
        let program = self.v.program;
        match &e.kind {
            ExprKind::Const(c) => self.constant(e, c),
            ExprKind::Local(id) => {
                self.result(e, self.locals[*id].ty);
                self.read_local(*id);
            }
            ExprKind::Cell(id) => match self.cell(*id) {
                Some(ty) => self.result(e, ty),
                None => self.error(e, "this cell can't be used here"),
            },
            ExprKind::Global(id) => self.result(e, program.globals[*id].ty),
            ExprKind::Token(id) => self.result(e, program.tokens[*id].ty),
            ExprKind::Unary(op, a) => {
                if *op == UnaryOp::Not && a.ty == TypeTable::BOOL {
                    let (yes, no) = self.condition(a);
                    self.flow = join(yes, no);
                } else {
                    self.expr(a);
                }
                let fine = match (op, self.ty(a.ty)) {
                    (UnaryOp::Not, Ty::Bool) => true,
                    (_, Ty::Int(_)) => true,
                    (UnaryOp::Neg, Ty::Float | Ty::Float32 | Ty::Dim(_)) => true,
                    (_, Ty::Never) => true,
                    (_, Ty::Error) => self.v.stage == Stage::Checked,
                    _ => false,
                };
                if !fine {
                    self.error(e, format!("no `{op:?}` for `{}`", self.name(a.ty)));
                }
                if a.ty != TypeTable::NEVER {
                    self.result(e, a.ty);
                }
            }
            ExprKind::Binary(op, a, b) => {
                self.expr(a);
                self.expr(b);
                let vague = |ty| {
                    ty == TypeTable::NEVER
                        || (ty == TypeTable::ERROR && self.v.stage == Stage::Checked)
                };
                if vague(a.ty) || vague(b.ty) {
                    return;
                }
                match binary_type(program, *op, a.ty, b.ty) {
                    Some(ty) => self.result(e, ty),
                    None => {
                        let message = format!(
                            "no `{}` for `{}` and `{}`",
                            print::operator(*op),
                            self.name(a.ty),
                            self.name(b.ty)
                        );
                        self.error(e, message);
                    }
                }
            }
            ExprKind::And(..) | ExprKind::Or(..) | ExprKind::Is(..) => {
                let (yes, no) = self.condition(e);
                self.flow = join(yes, no);
                self.result(e, TypeTable::BOOL);
            }
            ExprKind::Convert(c, a) => {
                self.expr(a);
                let vague = a.ty == TypeTable::NEVER
                    || (self.v.stage == Stage::Checked
                        && (a.ty == TypeTable::ERROR || e.ty == TypeTable::ERROR));
                if !vague && !converts(program, *c, a.ty, e.ty) {
                    let message = format!(
                        "{c:?} doesn't go from `{}` to `{}`",
                        self.name(a.ty),
                        self.name(e.ty)
                    );
                    self.error(e, message);
                }
            }
            ExprKind::Struct(fields) => match self.ty(e.ty) {
                Ty::Struct(id, args) => {
                    let types: Vec<TyId> = program.structs[*id].fields.iter().map(|f| f.ty).collect();
                    self.parts(e, fields, &types, Env::of(args), "field");
                }
                _ => self.wrong_kind(e, fields, "a struct"),
            },
            ExprKind::Field(a, i) => {
                self.expr(a);
                let i = *i as usize;
                let field = match self.ty(a.ty) {
                    Ty::Struct(id, args) => program.structs[*id]
                        .fields
                        .get(i)
                        .map(|f| (f.ty, Env::of(args))),
                    Ty::Tuple(parts) => parts.get(i).map(|t| (*t, Env::SAME)),
                    Ty::Error | Ty::Never => return,
                    _ => None,
                };
                match field {
                    Some((ty, env)) => self.fits(e, ty, env, e.ty, "the field"),
                    None => self.error(e, format!("no field {i} in `{}`", self.name(a.ty))),
                }
            }
            ExprKind::Tuple(parts) => match self.ty(e.ty) {
                Ty::Tuple(types) => self.parts(e, parts, types, Env::SAME, "part"),
                _ => self.wrong_kind(e, parts, "a tuple"),
            },
            ExprKind::Variant(case, payload) => match self.ty(e.ty) {
                Ty::Enum(id, args) => match program.enums[*id].cases.get(*case as usize) {
                    Some(case) => {
                        let types: Vec<TyId> = case.payload.iter().map(|(_, ty)| *ty).collect();
                        self.parts(e, payload, &types, Env::of(args), "part");
                    }
                    None => self.wrong_kind(e, payload, "an enum with this case"),
                },
                _ => self.wrong_kind(e, payload, "an enum"),
            },
            ExprKind::None => {
                if !matches!(self.ty(e.ty), Ty::Optional(_) | Ty::Error) {
                    self.wrong_kind(e, &[], "an optional");
                }
            }
            ExprKind::Some(a) => {
                self.expr(a);
                match self.ty(e.ty) {
                    Ty::Optional(inner) => self.has_type(a, *inner, "the value inside"),
                    _ => self.wrong_kind(e, &[], "an optional"),
                }
            }
            ExprKind::List(items) => {
                self.exprs(items);
                match self.ty(e.ty) {
                    Ty::List(item) | Ty::Set(item) => {
                        for i in items {
                            self.has_type(i, *item, "an item");
                        }
                    }
                    _ => self.wrong_kind(e, &[], "a list or set"),
                }
            }
            ExprKind::Map(entries) => {
                let types = match self.ty(e.ty) {
                    Ty::Map(key, value) => Some((*key, *value)),
                    _ => None,
                };
                for (key, value) in entries {
                    self.expr(key);
                    self.expr(value);
                    if let Some(types) = types {
                        self.has_type(key, types.0, "a key");
                        self.has_type(value, types.1, "a value");
                    }
                }
                if types.is_none() {
                    self.wrong_kind(e, &[], "a map");
                }
            }
            ExprKind::Concat(parts) => {
                for part in parts {
                    self.typed(part, TypeTable::STR, "a piece of text");
                }
                self.result(e, TypeTable::STR);
            }
            ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CallValue(..)
            | ExprKind::CallTrait { .. }
            | ExprKind::CallService(..)
            | ExprKind::Closure(..) => self.any_call(e),
            ExprKind::ServiceCell(service, i) => {
                match program.services[*service].cells.get(*i as usize) {
                    Some((_, ty)) => self.result(e, *ty),
                    None => self.error(e, "the service has no such value"),
                }
            }
            ExprKind::Emit(event, args) => {
                let comp = self.at.comp.map(|c| &program.comps[c]);
                match comp.and_then(|c| c.events.get(*event as usize)) {
                    Some(event) => {
                        let types: Vec<TyId> = event.params.iter().map(|(_, ty)| *ty).collect();
                        self.parts(e, args, &types, Env::SAME, "argument");
                    }
                    None => self.error(e, "the component has no such event"),
                }
                self.result(e, TypeTable::VOID);
            }
            ExprKind::Reload(cell) => {
                let kind = self.at.comp.map(|c| &program.comps[c].cells[*cell].kind);
                if !matches!(kind, Some(CellKind::Async { .. })) {
                    self.error(e, "only `async computed` cells can be reloaded");
                }
                self.result(e, TypeTable::VOID);
            }
            ExprKind::Block(stmts, value) => {
                for stmt in stmts {
                    self.stmt(stmt);
                }
                match value {
                    Some(value) => {
                        self.typed(value, e.ty, "the last value");
                    }
                    None if e.ty == TypeTable::NEVER => {
                        if self.flow.is_some() {
                            self.error(e, "this block can end, but its type is `never`");
                        }
                    }
                    None => self.result(e, TypeTable::VOID),
                }
            }
            ExprKind::If(cond, then, or_else) => {
                let (yes, no) = self.condition(cond);
                self.flow = yes;
                self.typed(then, e.ty, "a branch");
                let after = std::mem::replace(&mut self.flow, no);
                match or_else {
                    Some(or_else) => self.typed(or_else, e.ty, "a branch"),
                    None => self.result(e, TypeTable::VOID),
                }
                self.flow = join(after, self.flow.take());
            }
            ExprKind::Match(value, arms) => {
                self.expr(value);
                let mut next = self.flow.take();
                let mut after = None;
                for arm in arms {
                    self.flow = next.clone();
                    self.pattern(&arm.pattern, value.ty);
                    if let Some(guard) = &arm.guard {
                        let (yes, no) = self.condition(guard);
                        self.flow = yes;
                        // What an arm binds isn't there for the arms after it.
                        next = join(next, no);
                    }
                    self.typed(&arm.body, e.ty, "an arm");
                    after = join(after, self.flow.take());
                }
                self.flow = after;
            }
            ExprKind::Try { value, wrap } => self.try_(e, value, *wrap),
            ExprKind::Await(a) => {
                self.expr(a);
                self.may_wait(e);
                match self.ty(a.ty) {
                    Ty::Task(result) => self.result(e, *result),
                    Ty::Tuple(tasks) => {
                        let results = tasks.iter().map(|t| match self.ty(*t) {
                            Ty::Task(result) => Some(*result),
                            _ => None,
                        });
                        let results: Option<Vec<TyId>> = results.collect();
                        let fine = matches!((results, self.ty(e.ty)), (Some(a), Ty::Tuple(b)) if a == *b);
                        if !fine {
                            self.error(e, "waiting for a tuple gives the results of its tasks");
                        }
                    }
                    Ty::Error | Ty::Never => {}
                    _ => self.error(e, "only tasks can be waited for"),
                }
            }
            ExprKind::Spawn(a) => {
                self.expr(a);
                if !matches!(self.ty(a.ty), Ty::Task(_) | Ty::Error) {
                    self.error(e, "only calls of async functions can be spawned");
                }
                self.result(e, a.ty);
            }
            ExprKind::Panic(a) => {
                self.typed(a, TypeTable::STR, "the message");
                self.result(e, TypeTable::NEVER);
            }
            ExprKind::CheckRefined(id, a) => {
                self.typed(a, program.refined[*id].base, "the value to check");
                let fine = matches!(self.ty(e.ty), Ty::Optional(inner)
                    if matches!(self.ty(*inner), Ty::Refined(r) if r == id));
                if !fine {
                    self.error(e, "checking a refinement gives an optional of it");
                }
            }
            ExprKind::ViewBlock(block) => self.view_block(e, *block),
            ExprKind::MakeView(usage) => {
                self.comp_use(usage);
                self.result(e, TypeTable::VIEW);
            }
            ExprKind::MakeService(comp, props) => {
                self.props(e, *comp, &[], props);
                let service = program.comps[*comp].implements.as_ref().map(|i| i.service);
                if !matches!(self.ty(e.ty), Ty::Service(s, c) if Some(*s) == service && c == comp) {
                    self.error(e, "the type isn't that of the service made");
                }
            }
            ExprKind::Json(op, a) => {
                self.expr(a);
                match op {
                    JsonOp::Encode => self.result(e, TypeTable::STR),
                    JsonOp::Decode => {
                        self.has_type(a, TypeTable::STR, "the text to decode");
                        if self.outcome(e.ty).is_none() {
                            self.error(e, "decoding gives a `Result`");
                        }
                    }
                }
            }
            ExprKind::Render(render) => self.render(e, render),
            ExprKind::Quantifier(q) => {
                self.expr(&q.domain);
                match self.ty(q.domain.ty) {
                    Ty::List(item) | Ty::Set(item) => {
                        for name in &q.names {
                            self.introduce(*name, *item);
                        }
                    }
                    Ty::Error => {
                        for name in &q.names {
                            self.introduce(*name, TypeTable::ERROR);
                        }
                    }
                    _ => self.error(e, "only lists and sets can be gone through"),
                }
                if let Some(filter) = &q.filter {
                    self.typed(filter, TypeTable::BOOL, "the filter");
                }
                self.typed(&q.body, TypeTable::BOOL, "the statement");
                self.result(e, TypeTable::BOOL);
            }
            ExprKind::SpecAttr(a, _) => {
                self.expr(a);
                self.in_spec(e);
                self.spec_subject(a);
            }
            ExprKind::SpecCall(a, _, args) => {
                self.expr(a);
                self.exprs(args);
                self.in_spec(e);
                self.spec_subject(a);
            }
            ExprKind::SpecSelf => {
                self.in_spec(e);
                self.result(e, TypeTable::VIEW_REF);
            }
            ExprKind::SpecStateIs(state, cell, pattern) => {
                self.expr(state);
                self.in_spec(e);
                match self.at.comp {
                    Some(comp) if *self.ty(state.ty) == Ty::StateRef(comp) => {
                        self.pattern(pattern, program.comps[comp].cells[*cell].ty);
                    }
                    _ => self.error(e, "not a state of this component"),
                }
                self.result(e, TypeTable::BOOL);
            }
            ExprKind::Error => {
                if self.v.stage != Stage::Checked {
                    self.v.error("has an expression the checker reported as wrong");
                }
            }
        }
        // Whatever comes after something that doesn't return can't be reached.
        if e.ty == TypeTable::NEVER {
            self.flow = None;
        }
    }

    fn wrong_kind(&mut self, e: &Expr, parts: &'a [Expr], what: &str) {
        self.exprs(parts);
        if *self.ty(e.ty) != Ty::Error || self.v.stage != Stage::Checked {
            self.error(e, format!("`{}` isn't {what}", self.name(e.ty)));
        }
    }

    fn constant(&mut self, e: &Expr, c: &Const) {
        let fine = match (c, self.ty(e.ty)) {
            (Const::Bool(_), Ty::Bool)
            | (Const::Char(_), Ty::Char)
            | (Const::Str(_), Ty::Str)
            | (Const::Color(_), Ty::Color)
            | (Const::Void, Ty::Void) => true,
            (Const::Int(i), Ty::Int(ty)) => (ty.range().0..=ty.range().1).contains(i),
            (Const::Int(i), Ty::Dim(Dim::Bytes)) => i64::try_from(*i).is_ok(),
            (Const::Float(_), Ty::Float) => true,
            (Const::Float(_), Ty::Dim(dim)) => *dim != Dim::Bytes,
            (Const::Float(f), Ty::Float32) => f.is_nan() || f64::from(*f as f32) == *f,
            _ => false,
        };
        if !fine {
            self.error(e, format!("not a constant of type `{}`", self.name(e.ty)));
        }
    }

    // Locals, cells and places

    fn read_local(&mut self, id: LocalId) {
        if self
            .flow
            .as_ref()
            .is_some_and(|set| !set.contains(id.0 as usize))
        {
            let name = local_name(self.locals, id);
            self.v
                .error(format!("local {name} is read where it may not be set"));
        }
    }

    /// Sets a local for the first time.
    fn introduce(&mut self, id: LocalId, ty: TyId) {
        let local = &self.locals[id];
        if !self.accepts(local.ty, ty) {
            let message = format!(
                "local {} is `{}` but is set to `{}`",
                local_name(self.locals, id),
                self.name(local.ty),
                self.name(ty)
            );
            self.v.error(message);
        }
        if !self.introduced.insert(id.0 as usize) {
            let name = local_name(self.locals, id);
            self.v
                .error(format!("local {name} is introduced more than once"));
        }
        if let Some(flow) = &mut self.flow {
            flow.insert(id.0 as usize);
        }
    }

    /// The type of a cell that can be used here.
    fn cell(&self, id: CellId) -> Option<TyId> {
        let comp = self.at.comp?;
        self.v
            .visible(self.at, id)
            .then(|| self.v.program.comps[comp].cells[id].ty)
    }

    fn place(&mut self, place: &'a Place) {
        let program = self.v.program;
        let mut ty = match place.root {
            PlaceRoot::Local(id) => {
                self.read_local(id);
                let is_self = self
                    .func
                    .is_some_and(|f| f.inout_self && f.captures == id.0);
                if !self.locals[id].mutable && !is_self {
                    let name = local_name(self.locals, id);
                    self.v.error(format!("local {name} is changed but isn't `var`"));
                }
                self.locals[id].ty
            }
            PlaceRoot::Cell(id) => {
                let Some(ty) = self.cell(id) else {
                    self.v.error("a cell that can't be used here is changed");
                    return;
                };
                let kind = self.at.comp.map(|c| &program.comps[c].cells[id].kind);
                if !matches!(kind, Some(CellKind::State(_))) {
                    let name = program.comps[self.at.comp.unwrap_or(CompId(0))].cells[id].name;
                    self.v
                        .error(format!("cell `{name}` is changed but isn't `state`"));
                }
                ty
            }
        };
        for step in &place.path {
            let next = match step {
                PlaceStep::Field(i) => match self.ty(ty) {
                    Ty::Tuple(parts) => parts.get(*i as usize).copied(),
                    Ty::Struct(id, args) => {
                        let field = program.structs[*id].fields.get(*i as usize);
                        field.and_then(|f| self.instance_of(f.ty, args))
                    }
                    _ => None,
                },
                PlaceStep::Index(e) => {
                    self.typed(e, TypeTable::INT, "an index");
                    match self.ty(ty) {
                        Ty::List(item) => Some(*item),
                        _ => None,
                    }
                }
                PlaceStep::Key(e) => {
                    self.expr(e);
                    match self.ty(ty) {
                        Ty::Map(key, value) => {
                            self.has_type(e, *key, "a key");
                            Some(*value)
                        }
                        _ => None,
                    }
                }
            };
            match next {
                Some(next) => ty = next,
                None => {
                    let message = format!("`{}` has no {step:?}", self.name(ty));
                    self.v.error(message);
                    return;
                }
            }
        }
        if !self.accepts(place.ty, ty) {
            let message = format!(
                "a place of type `{}` is recorded as `{}`",
                self.name(ty),
                self.name(place.ty)
            );
            self.v.error(message);
        }
    }

    /// The type that `pattern` is with these type arguments, if it exists in the program.
    fn instance_of(&self, pattern: TyId, args: &[TyId]) -> Option<TyId> {
        let types = &self.v.program.types;
        if args.is_empty() {
            return Some(pattern);
        }
        types
            .iter()
            .map(|(id, _)| id)
            .find(|id| matches(types, pattern, Env::of(args), *id))
    }

    // Patterns

    fn pattern(&mut self, pattern: &'a Pattern, ty: TyId) {
        let wrong = match (pattern, self.ty(ty)) {
            (Pattern::Any, _) => false,
            (Pattern::Bind(PatternVar::Local(id)), _) => {
                self.introduce(*id, ty);
                false
            }
            (Pattern::Bind(PatternVar::Cell(id)), _) => {
                match self.cell(*id) {
                    Some(actual) if self.accepts(actual, ty) => {}
                    Some(actual) => {
                        let message = format!(
                            "a cell of type `{}` is bound to `{}`",
                            self.name(actual),
                            self.name(ty)
                        );
                        self.v.error(message);
                    }
                    None => self.v.error("a pattern binds a cell of another block"),
                }
                self.bound_cells.push(*id);
                false
            }
            (_, Ty::Error) => self.v.stage != Stage::Checked,
            (Pattern::Const(c), _) => !self.constant_fits(c, ty),
            (Pattern::Range(a, b, _), Ty::Int(_) | Ty::Char | Ty::Float | Ty::Float32 | Ty::Dim(_)) => {
                !self.constant_fits(a, ty) || !self.constant_fits(b, ty)
            }
            (Pattern::Variant(case, parts), Ty::Enum(id, args)) => {
                let program = self.v.program;
                match program.enums[*id].cases.get(*case as usize) {
                    Some(case) if case.payload.len() == parts.len() => {
                        for (part, (_, ty)) in parts.iter().zip(&case.payload) {
                            match self.instance_of(*ty, args) {
                                Some(ty) => self.pattern(part, ty),
                                // A type that isn't in the table has no names bound to it, but parts can be skipped.
                                None if matches!(part, Pattern::Any) => {}
                                None => self.v.error("a pattern for a type that doesn't exist"),
                            }
                        }
                        false
                    }
                    _ => true,
                }
            }
            (Pattern::None, Ty::Optional(_)) => false,
            (Pattern::Some(part), Ty::Optional(inner)) => {
                self.pattern(part, *inner);
                false
            }
            (Pattern::Tuple(parts), Ty::Tuple(types)) if parts.len() == types.len() => {
                for (part, ty) in parts.iter().zip(types) {
                    self.pattern(part, *ty);
                }
                false
            }
            (Pattern::Or(parts), _) => {
                self.or_pattern(parts, ty);
                false
            }
            _ => true,
        };
        if wrong {
            let message = format!("pattern {pattern:?} doesn't fit `{}`", self.name(ty));
            self.v.error(message);
        }
    }

    fn constant_fits(&mut self, c: &Const, ty: TyId) -> bool {
        let before = self.v.errors.len();
        self.constant(&Expr::new(ExprKind::Const(c.clone()), ty, mosaic_base::Span::default()), c);
        let fits = self.v.errors.len() == before;
        self.v.errors.truncate(before);
        fits
    }

    /// Every alternative must bind the same names.
    fn or_pattern(&mut self, parts: &'a [Pattern], ty: TyId) {
        let (introduced, flow) = (self.introduced.clone(), self.flow.clone());
        let start = self.bound_cells.len();
        let mut first: Option<(BitSet, Vec<CellId>)> = None;
        for part in parts {
            self.introduced = introduced.clone();
            self.flow = flow.clone();
            self.bound_cells.truncate(start);
            self.pattern(part, ty);
            let mut cells = self.bound_cells[start..].to_vec();
            cells.sort_unstable();
            let names = (self.introduced.clone(), cells);
            if *first.get_or_insert_with(|| names.clone()) != names {
                self.v
                    .error("alternatives of a pattern don't bind the same names");
            }
        }
    }

    // Statements

    fn stmt(&mut self, s: &'a Stmt) {
        match &s.kind {
            StmtKind::Let(id, value) => {
                self.expr(value);
                self.introduce(*id, value.ty);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                self.expr(value);
                if let Some(or_else) = or_else {
                    let before = self.flow.clone();
                    self.expr(or_else);
                    if self.flow.is_some() {
                        self.error(or_else, "`else` of a `let` must leave");
                    }
                    self.flow = before;
                }
                self.pattern(pattern, value.ty);
            }
            StmtKind::Assign(place, value) => {
                self.place(place);
                self.typed(value, place.ty, "the new value");
            }
            StmtKind::AssignOp(op, place, value) => {
                self.place(place);
                self.expr(value);
                if value.ty != TypeTable::NEVER
                    && place.ty != TypeTable::ERROR
                    && value.ty != TypeTable::ERROR
                    && binary_type(self.v.program, *op, place.ty, value.ty) != Some(place.ty)
                {
                    let message = format!(
                        "no `{}=` for `{}` and `{}`",
                        print::operator(*op),
                        self.name(place.ty),
                        self.name(value.ty)
                    );
                    self.error(value, message);
                }
            }
            StmtKind::Expr(e) => self.expr(e),
            StmtKind::Return(value) => {
                if self.in_defer {
                    self.v.error("`return` in `defer`");
                }
                let ret = self.func.map(|f| f.ret);
                match (value, ret) {
                    (Some(value), Some(ret)) => self.typed(value, ret, "the result"),
                    (None, Some(ret)) => self
                        .v
                        .ensure(ret == TypeTable::VOID || ret == TypeTable::ERROR, || {
                            "returns nothing from a function with a result".into()
                        }),
                    (_, None) => self.v.error("`return` outside of a function"),
                }
                self.flow = None;
            }
            StmtKind::Break | StmtKind::Continue => {
                let flow = self.flow.take();
                match self.loops.last_mut() {
                    Some(after) => {
                        if matches!(s.kind, StmtKind::Break) {
                            *after = join(after.take(), flow);
                        }
                    }
                    None => self.v.error("`break` or `continue` outside of a loop"),
                }
            }
            StmtKind::While(cond, body) => {
                let (yes, no) = self.condition(cond);
                self.flow = yes;
                let left = self.loop_body(body);
                self.flow = join(no, left);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let item = match iter {
                    Iter::Value(value) => {
                        self.expr(value);
                        self.v.item_type(value.ty)
                    }
                    Iter::Range { start, end, .. } => {
                        self.expr(start);
                        self.typed(end, start.ty, "the end");
                        matches!(self.ty(start.ty), Ty::Int(_) | Ty::Error).then_some(start.ty)
                    }
                };
                let before = self.flow.clone();
                match item {
                    Some(item) => self.pattern(pattern, item),
                    None => self.v.error("a `for` goes through something without items"),
                }
                let left = self.loop_body(body);
                self.flow = join(before, left);
            }
            StmtKind::Defer(e) => {
                let before = self.flow.clone();
                let loops = std::mem::take(&mut self.loops);
                let outer = std::mem::replace(&mut self.in_defer, true);
                self.expr(e);
                self.in_defer = outer;
                self.loops = loops;
                self.flow = before;
            }
            StmtKind::Expect(e) => self.typed(e, TypeTable::BOOL, "what is expected"),
        }
    }

    /// Checks the body of a loop, and gives what is set after leaving it with `break`.
    fn loop_body(&mut self, body: &'a Expr) -> Flow {
        self.loops.push(None);
        self.typed(body, TypeTable::VOID, "the body of a loop");
        self.loops.pop().flatten()
    }

}

impl<'a> Validator<'a> {
    /// The type of what `for` goes through. Maps give pairs.
    pub(super) fn item_type(&self, ty: TyId) -> Option<TyId> {
        match self.program.types.get(ty) {
            Ty::List(item) | Ty::Set(item) => Some(*item),
            Ty::Str => Some(TypeTable::CHAR),
            Ty::Map(key, value) => self
                .program
                .types
                .iter()
                .find(|(_, ty)| matches!(ty, Ty::Tuple(kv) if kv[..] == [*key, *value]))
                .map(|(id, _)| id),
            Ty::Error => Some(TypeTable::ERROR),
            _ => None,
        }
    }
}

impl<'v, 'a> Body<'v, 'a> {
    // Calls

    fn any_call(&mut self, e: &'a Expr) {
        let program = self.v.program;
        match &e.kind {
            ExprKind::Call(func, args, values) => {
                let f = &program.funcs[*func];
                if f.inout_self {
                    self.error(e, "a function that changes `self` needs a place");
                }
                self.callable(e, *func);
                self.call(e, f, args, values, 0);
            }
            ExprKind::CallMut(func, args, place, values) => {
                self.place(place);
                let f = &program.funcs[*func];
                if !f.inout_self || f.params == 0 {
                    self.exprs(values);
                    self.error(e, "this function doesn't change its `self`");
                    return;
                }
                self.callable(e, *func);
                if let Some(env) = self.env(e, f, args) {
                    let this = f.locals.raw[f.captures as usize].ty;
                    self.fits(e, this, env, place.ty, "`self`");
                }
                self.call(e, f, args, values, 1);
            }
            ExprKind::CallValue(callee, values) => {
                self.expr(callee);
                match self.ty(callee.ty) {
                    Ty::Func {
                        is_async,
                        params,
                        ret,
                    } => {
                        self.parts(e, values, params, Env::SAME, "argument");
                        self.call_result(e, *is_async, *ret, Env::SAME);
                    }
                    Ty::Error | Ty::Never => self.exprs(values),
                    _ => self.wrong_kind(callee, values, "a function"),
                }
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                if self.v.stage == Stage::Mono {
                    self.error(e, "a trait function is still called after specialization");
                }
                let of = &program.traits[*of];
                let Some(func) = of.methods.get(*method as usize) else {
                    self.error(e, "the trait has no such function");
                    return;
                };
                let f = &program.funcs[*func];
                let all: Vec<TyId> = args.iter().chain(type_args).copied().collect();
                if args.len() != of.generics.len() || f.generics.len() != all.len() {
                    self.error(e, "the wrong number of type arguments");
                }
                let env = Env {
                    self_ty: Some(*self_ty),
                    ..Env::of(&all)
                };
                let types = param_types(f, 0);
                self.parts(e, values, &types, env, "argument");
                self.call_result(e, f.is_async, f.ret, env);
            }
            ExprKind::CallService(service, method, values) => {
                match program.services[*service].methods.get(*method as usize) {
                    Some(func) => self.call(e, &program.funcs[*func], &[], values, 0),
                    None => {
                        self.exprs(values);
                        self.error(e, "the service has no such function");
                    }
                }
            }
            ExprKind::Closure(func, captures) => {
                let f = &program.funcs[*func];
                self.exprs(captures);
                self.same_instance(e, f);
                if f.generics.len() > self.at.generics {
                    self.error(e, "a closure has more type parameters than the code around it");
                }
                if captures.len() != f.captures as usize {
                    self.error(e, "the wrong number of captured values");
                    return;
                }
                for (capture, local) in captures.iter().zip(&f.locals) {
                    self.fits(capture, local.ty, Env::SAME, capture.ty, "a captured value");
                }
                let fine = matches!(self.ty(e.ty), Ty::Func { is_async, params, ret }
                    if *is_async == f.is_async && *params == param_types(f, 0) && *ret == f.ret);
                if !fine {
                    self.error(e, "the type isn't that of the function");
                }
            }
            _ => {}
        }
    }

    /// What the type parameters of `f` are for a call with these type arguments.
    fn env<'e>(&mut self, e: &Expr, f: &Func, args: &'e [TyId]) -> Option<Env<'e>> {
        let env = Env::for_use(f.generics.len(), args, self.at.generics);
        if env.is_none() {
            self.error(e, "the wrong number of type arguments");
        }
        env
    }

    /// Checks arguments, after `skip` parameters that are given otherwise, and the result.
    fn call(&mut self, e: &Expr, f: &Func, args: &[TyId], values: &'a [Expr], skip: usize) {
        match self.env(e, f, args) {
            Some(env) => {
                self.parts(e, values, &param_types(f, skip), env, "argument");
                self.call_result(e, f.is_async, f.ret, env);
            }
            None => self.exprs(values),
        }
    }

    fn call_result(&mut self, e: &Expr, is_async: bool, ret: TyId, env: Env<'_>) {
        if !is_async {
            // `never` is accepted anywhere, but a call must say when it doesn't return.
            if e.ty == TypeTable::NEVER && ret != TypeTable::NEVER {
                self.result(e, ret);
            }
            self.fits(e, ret, env, e.ty, "the result");
            return;
        }
        match self.ty(e.ty) {
            Ty::Task(result) => self.fits(e, ret, env, *result, "the task's result"),
            Ty::Error if self.v.stage == Stage::Checked => {}
            _ => self.error(e, "calling an async function gives a task"),
        }
    }

    fn callable(&mut self, e: &Expr, id: FuncId) {
        let f = &self.v.program.funcs[id];
        if f.captures > 0 {
            self.error(e, "a function with captured values is called directly");
        }
        if matches!(f.body, crate::FuncBody::None) {
            self.error(e, "a function without behavior is called directly");
        }
        self.same_instance(e, f);
    }

    /// A function that runs in an instance can only be used from that instance, where its cells exist.
    fn same_instance(&mut self, e: &Expr, f: &Func) {
        if let Some((comp, block)) = f.owner {
            let fine = self.at.comp == Some(comp)
                && (block == BlockId(0) || self.v.inside(comp, self.at.block, block));
            if !fine {
                self.error(e, "this function belongs to another instance or block");
            }
        }
    }

    fn try_(&mut self, e: &'a Expr, value: &'a Expr, wrap: Option<u32>) {
        self.expr(value);
        if self.in_defer {
            self.error(e, "`?` in `defer`");
        }
        let Some(func) = self.func else {
            self.error(e, "`?` outside of a function");
            return;
        };
        match self.ty(value.ty) {
            Ty::Error | Ty::Never => return,
            Ty::Optional(inner) => {
                self.result(e, *inner);
                if wrap.is_some() || !matches!(self.ty(func.ret), Ty::Optional(_) | Ty::Error) {
                    self.error(e, "`?` on an optional in a function that doesn't return one");
                }
                return;
            }
            _ => {}
        }
        let Some((ok, error)) = self.outcome(value.ty) else {
            self.error(e, "`?` on something else than an optional or `Result`");
            return;
        };
        self.result(e, ok);
        let Some((_, wanted)) = self.outcome(func.ret) else {
            if func.ret != TypeTable::ERROR {
                self.error(e, "`?` on a `Result` in a function that doesn't return one");
            }
            return;
        };
        let fine = match (wrap, self.ty(wanted)) {
            (None, _) => self.accepts(wanted, error),
            (Some(case), Ty::Enum(id, args)) => {
                let case = self.v.program.enums[*id].cases.get(case as usize);
                case.is_some_and(|c| {
                    matches!(c.payload[..], [(_, ty)]
                        if matches(&self.v.program.types, ty, Env::of(args), error))
                })
            }
            _ => false,
        };
        if !fine {
            self.error(e, "the error doesn't fit the function's error type");
        }
    }

    /// The types inside a `Result`: value and error.
    fn outcome(&self, ty: TyId) -> Option<(TyId, TyId)> {
        let program = self.v.program;
        let Ty::Enum(id, args) = self.ty(ty) else {
            return None;
        };
        let known = |(name, e): &(mosaic_base::Symbol, crate::EnumId)| *name == "Result" && e == id;
        if !program.lang.enums.iter().any(known) {
            return None;
        }
        let [ok, error] = &program.enums[*id].cases[..] else {
            return None;
        };
        let part = |case: &crate::Case| self.instance_of(case.payload.first()?.1, args);
        Some((part(ok)?, part(error)?))
    }

    fn may_wait(&mut self, e: &Expr) {
        if !self.func.is_some_and(|f| f.is_async) {
            self.error(e, "`await` outside of an async function");
        }
    }

    // Views and specs

    fn view_block(&mut self, e: &Expr, block: BlockId) {
        let Some(comp) = self.at.comp else {
            self.error(e, "a view block outside of a component");
            return;
        };
        let decl = &self.v.program.comps[comp];
        let Some(b) = decl.blocks.get(block) else {
            self.error(e, "a view block that doesn't exist");
            return;
        };
        if let Some(parent) = b.parent
            && parent != BlockId(0)
            && !self.v.inside(comp, self.at.block, parent)
        {
            self.error(e, "a view block nested in a block that isn't around this");
        }
        let params: Vec<TyId> = b.params.iter().map(|c| decl.cells[*c].ty).collect();
        let fine = match self.ty(e.ty) {
            Ty::View => params.is_empty(),
            Ty::Func {
                is_async: false,
                params: types,
                ret,
            } => *types == params && *ret == TypeTable::VIEW,
            _ => false,
        };
        if !fine {
            self.error(e, "the type isn't that of the view block");
        }
    }

    /// Checks a use of a component inside of an expression. Its codes use the locals here.
    fn comp_use(&mut self, usage: &'a crate::CompUse) {
        self.v.comp_use(self.at, usage);
        let mut codes = Vec::new();
        self.v.codes_of_use(usage, &mut codes);
        for (code, want) in codes {
            self.v.ensure(code.locals.is_empty(), || {
                "code inside of an expression has its own locals".into()
            });
            self.expr(&code.expr);
            self.wanted(&code.expr, want);
        }
    }

    fn wanted(&mut self, e: &Expr, want: Want<'_>) {
        match want {
            Want::Prop(comp, ty, args) => {
                let declared = self.v.program.comps[comp].generics.len();
                match Env::for_use(declared, args, self.at.generics) {
                    Some(env) => self.fits(e, ty, env, e.ty, "a property"),
                    None => self.error(e, "the wrong number of type arguments"),
                }
            }
            Want::Attr(prop) => {
                let vague = matches!(self.ty(e.ty), Ty::Never | Ty::Error);
                if !vague && !self.v.encodes(prop.kind(), e.ty) {
                    let message = format!("`{}` is given a `{}`", prop.name(), self.name(e.ty));
                    self.error(e, message);
                }
            }
            Want::Condition => self.has_type(e, TypeTable::BOOL, "a condition"),
        }
    }

    /// Checks properties given to a component as expressions.
    fn props(&mut self, e: &Expr, comp: CompId, args: &[TyId], props: &'a [(CellId, Expr)]) {
        let program = self.v.program;
        let decl = &program.comps[comp];
        // Rendering a generic component leaves its type arguments to be found from the properties.
        let known = args.len() == decl.generics.len();
        for (cell, value) in props {
            self.expr(value);
            if known {
                self.fits(value, decl.cells[*cell].ty, Env::of(args), value.ty, "a property");
            }
        }
        let given: Vec<CellId> = props.iter().map(|(cell, _)| *cell).collect();
        if let Some(problem) = self.v.given_props(comp, &given) {
            self.error(e, problem);
        }
    }

    fn render(&mut self, e: &'a Expr, render: &'a Render) {
        let program = self.v.program;
        self.props(e, render.comp, &[], &render.props);
        for (service, value) in &render.services {
            self.expr(value);
            if !matches!(self.ty(value.ty), Ty::Service(s, _) if s == service) {
                self.error(value, "not an implementation of the service it replaces");
            }
        }
        for (context, value) in &render.contexts {
            self.typed(value, program.contexts[*context].ty, "a context");
        }
        if let Some((width, height)) = &render.size {
            self.typed(width, TypeTable::PX, "the width");
            self.typed(height, TypeTable::PX, "the height");
        }
        if *self.ty(e.ty) != Ty::Rendered(render.comp) {
            self.error(e, "the type isn't that of what is rendered");
        }
    }

    fn in_spec(&mut self, e: &Expr) {
        if !self.at.spec {
            self.error(e, "only specs can ask about views and states");
        }
    }

    fn spec_subject(&mut self, e: &Expr) {
        let fine = matches!(
            self.ty(e.ty),
            Ty::ViewRef | Ty::StateRef(_) | Ty::TransitionRef(_) | Ty::Error
        );
        if !fine {
            self.error(e, "not a view, state or transition");
        }
    }
}

/// Types of the parameters after the first `skip`.
pub(super) fn param_types(f: &Func, skip: usize) -> Vec<TyId> {
    f.locals.raw[f.captures as usize..(f.captures + f.params) as usize]
        .iter()
        .skip(skip)
        .map(|l| l.ty)
        .collect()
}
