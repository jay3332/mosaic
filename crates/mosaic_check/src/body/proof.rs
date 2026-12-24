//! What is known at each place, for refinement types.
//!
//! [`Flow`] holds the facts of the path that is being checked, and [`Reader`] says what they are about: it turns lowered
//! expressions into terms of [`crate::refine`]. Nothing of this runs in projects without refinement types.

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    BinaryOp, CellId, Const, Conversion, Expr, ExprKind, FuncBody, FuncId, Iter, LocalId, Pattern,
    PatternVar, Place, PlaceRoot, PlaceStep, RefinedId, StmtKind, Ty, TyId, TypeTable, UnaryOp,
};

use super::assigned::Assigned;
use super::call::unit_word;
use super::instance::Change;
use super::{Body, LocalName, VarId};
use crate::checker::Checker;
use crate::consts::PendingProof;
use crate::hash::Map;
use crate::refine::{
    Compare, Facts, Kind, Misfit, Number, Refinement, Repair, Stability, Term, Verdict, fits,
};

/// The facts at the place that is being checked.
pub(super) struct Flow {
    on: bool,
    facts: Facts,
    vars: Map<VarId, Term>,
    cells: Map<CellId, Term>,
}

impl Flow {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            facts: Facts::new(),
            vars: Map::default(),
            cells: Map::default(),
        }
    }

    /// Whether anything asks for facts.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// The facts, to come back to them.
    pub fn fork(&self) -> Facts {
        self.facts.clone()
    }

    /// Goes on with other facts, and gives those that held so far.
    pub fn back(&mut self, facts: Facts) -> Facts {
        std::mem::replace(&mut self.facts, facts)
    }

    /// Goes on after branches that started with `before`. Only those whose end is reached are given.
    pub fn join(&mut self, before: Facts, branches: &[Facts]) {
        self.facts = before.join(branches);
    }
}

/// Reads lowered expressions.
struct Reader<'r, 'a> {
    c: &'r mut Checker<'a>,
    locals: &'r mut Map<LocalId, Term>,
    cells: &'r Map<CellId, Term>,
}

/// Something that a pattern is held against.
#[derive(Clone, Copy)]
struct Subject<'e> {
    /// The expression, whose parts are better known than those of an unknown value.
    expr: Option<&'e Expr>,
    term: Term,
    ty: TyId,
}

impl<'a> Checker<'a> {
    /// The kind of the values of a type.
    fn kind_of(&self, ty: TyId) -> Kind {
        Kind::of(self.kind(self.underlying(ty)))
    }

    /// The refinement type of the values of a type, if it is one and its condition has no mistakes.
    fn refinement_of(&mut self, ty: TyId) -> Option<Refinement> {
        match *self.kind(ty) {
            Ty::Refined(id) => self.refinement(id),
            _ => None,
        }
    }

    fn refinement(&mut self, id: RefinedId) -> Option<Refinement> {
        if let Some(known) = self.refinements.get(&id) {
            return *known;
        }
        // Its own condition can mention values of the type.
        self.refinements.insert(id, None);
        let (base, condition) = {
            let refined = &self.program.refined[id];
            (refined.base, refined.condition)
        };
        self.function_body(condition);
        let FuncBody::Expr(body) = self.program.funcs[condition].body.clone() else {
            return None;
        };
        if has_errors(&body) {
            return None;
        }
        let outer = self.refinement_of(base);
        let kind = self.kind_of(base);
        let subject = self.terms.subject(kind);
        let mut locals = Map::default();
        locals.insert(LocalId(0), subject);
        let condition = Reader {
            c: self,
            locals: &mut locals,
            cells: &Map::default(),
        }
        .term(&body);
        let refinement = self.terms.refinement(outer, subject, condition);
        self.refinements.insert(id, Some(refinement));
        Some(refinement)
    }

    /// What a function of the library means in arithmetic, by its name.
    fn arithmetic(&self, func: FuncId) -> Option<&'static str> {
        if !self.is_std_func(func) {
            return None;
        }
        let name = self.program.funcs[func].name.as_str();
        let (_, last) = name.rsplit_once('.').unwrap_or(("", name));
        ["min", "max", "clamp", "abs", "count"]
            .into_iter()
            .find(|n| *n == last)
    }
}

impl Reader<'_, '_> {
    fn fresh(&mut self, ty: TyId) -> Term {
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        self.c.terms.fresh(kind, refinement)
    }

    fn unknown(&mut self, operation: &str, operands: &[Term], ty: TyId) -> Term {
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        self.c.terms.unknown(operation, operands, kind, refinement)
    }

    fn all(&mut self, exprs: &[Expr]) -> Vec<Term> {
        exprs.iter().map(|e| self.term(e)).collect()
    }

    fn local(&mut self, local: LocalId, ty: TyId) -> Term {
        if let Some(term) = self.locals.get(&local) {
            return *term;
        }
        let term = self.fresh(ty);
        self.locals.insert(local, term);
        term
    }

    fn constant(&mut self, c: &Const, kind: Kind) -> Term {
        let terms = &mut self.c.terms;
        match c {
            Const::Bool(b) => terms.bool(*b),
            Const::Int(n) => terms.whole(*n, kind),
            Const::Char(c) => terms.whole(i128::from(u32::from(*c)), Kind::Char),
            Const::Float(f) => {
                let float = terms.float(*f);
                terms.convert(float, kind)
            }
            Const::Str(text) => terms.unknown(format!("{text:?}").as_str(), &[], Kind::Other, None),
            Const::Color(c) => {
                terms.unknown(format!("#{c:08x}").as_str(), &[], Kind::Other, None)
            }
            Const::Void => terms.unknown("()", &[], Kind::Other, None),
        }
    }

    /// The term of an expression that was just evaluated.
    fn term(&mut self, e: &Expr) -> Term {
        let ty = e.ty;
        let kind = self.c.kind_of(ty);
        match &e.kind {
            ExprKind::Const(c) => self.constant(c, kind),
            ExprKind::Local(local) => self.local(*local, ty),
            ExprKind::Cell(cell) => match self.cells.get(cell) {
                Some(term) => *term,
                None => self.fresh(ty),
            },
            ExprKind::Global(id) => {
                let global = &self.c.program.globals[*id];
                let name = global.name;
                // Numbers and choices between them; what they are made of isn't needed for others.
                if kind == Kind::Other {
                    return self.unknown(name.as_str(), &[], ty);
                }
                let value = global.value.expr.clone();
                if has_errors(&value) || value.ty != ty {
                    return self.unknown(name.as_str(), &[], ty);
                }
                Reader {
                    c: self.c,
                    locals: &mut Map::default(),
                    cells: &Map::default(),
                }
                .term(&value)
            }
            ExprKind::ServiceCell(service, cell) => {
                let states = self.c.terms.states();
                let name = format!("{service:?}.{cell}");
                self.unknown(&name, &[states], ty)
            }
            ExprKind::Convert(how, a) => {
                let term = self.term(a);
                match how {
                    Conversion::IntToInt
                    | Conversion::IntToFloat
                    | Conversion::FloatToFloat
                    | Conversion::Retag => self.c.terms.convert(term, kind),
                    Conversion::Refine => term,
                    _ => self.unknown("value", &[term], ty),
                }
            }
            ExprKind::Unary(op, a) => {
                let a = self.term(a);
                match op {
                    UnaryOp::Neg => self.c.terms.neg(a, kind),
                    UnaryOp::Not if kind == Kind::Bool => self.c.terms.not(a),
                    UnaryOp::Not => self.unknown("!", &[a], ty),
                }
            }
            ExprKind::Binary(op, a, b) => {
                let (left, right) = (self.term(a), self.term(b));
                self.binary(*op, left, right, a.ty, ty)
            }
            ExprKind::And(a, b) => {
                let (a, b) = (self.term(a), self.term(b));
                self.c.terms.and(a, b)
            }
            ExprKind::Or(a, b) => {
                let (a, b) = (self.term(a), self.term(b));
                self.c.terms.or(a, b)
            }
            ExprKind::If(c, a, Some(b)) if kind != Kind::Other && !is_never(a) && !is_never(b) => {
                let (c, a, b) = (self.term(c), self.term(a), self.term(b));
                self.c.terms.choose(c, a, b)
            }
            ExprKind::Is(value, pattern) => {
                let subject = Subject {
                    expr: Some(value),
                    term: self.term(value),
                    ty: value.ty,
                };
                self.pattern(subject, pattern, &mut Vec::new())
            }
            ExprKind::Field(of, i) => {
                let name = match self.c.kind(of.ty) {
                    Ty::Struct(id, _) => {
                        let field = &self.c.program.structs[*id].fields[*i as usize];
                        format!(".{}", field.name)
                    }
                    _ => format!(".{i}"),
                };
                let of = self.term(of);
                self.unknown(&name, &[of], ty)
            }
            ExprKind::Tuple(parts)
            | ExprKind::Struct(parts)
            | ExprKind::List(parts)
            | ExprKind::Concat(parts) => {
                let parts = self.all(parts);
                let name = self.c.show(ty);
                self.unknown(&name, &parts, ty)
            }
            ExprKind::Variant(case, parts) => {
                let parts = self.all(parts);
                let name = format!("{}.{case}", self.c.show(ty));
                self.unknown(&name, &parts, ty)
            }
            ExprKind::None => self.unknown("none", &[], ty),
            ExprKind::Some(a) => {
                let a = self.term(a);
                self.unknown("value", &[a], ty)
            }
            ExprKind::Call(func, type_args, args) => {
                if self.c.may_change_state(*func) {
                    return self.fresh(ty);
                }
                let args = self.all(args);
                self.call(*func, type_args, &args, ty)
            }
            ExprKind::CallTrait {
                of,
                method,
                self_ty,
                values,
                ..
            } => {
                let func = self.c.program.traits[*of].methods[*method as usize];
                if self.c.may_change_state(func) {
                    return self.fresh(ty);
                }
                let values = self.all(values);
                let name = format!("{}.{}", self.c.show(*self_ty), self.c.func_name(func));
                self.unknown(&name, &values, ty)
            }
            ExprKind::CallValue(f, args)
                if matches!(self.c.kind(f.ty), Ty::Func { is_async: false, ret, .. } if *ret != TypeTable::VOID) =>
            {
                let mut parts = vec![self.term(f)];
                parts.extend(self.all(args));
                self.unknown("call", &parts, ty)
            }
            ExprKind::CheckRefined(id, a) => {
                let a = self.term(a);
                let name = format!("{}.from", self.c.program.refined[*id].name);
                self.unknown(&name, &[a], ty)
            }
            ExprKind::Block(stmts, Some(value)) => {
                for stmt in stmts {
                    let StmtKind::Let(local, value) = &stmt.kind else {
                        return self.fresh(ty);
                    };
                    let term = self.term(value);
                    self.locals.entry(*local).or_insert(term);
                }
                self.term(value)
            }
            _ => self.fresh(ty),
        }
    }

    fn binary(&mut self, op: BinaryOp, a: Term, b: Term, side: TyId, ty: TyId) -> Term {
        let kind = self.c.kind_of(ty);
        let compared = match op {
            BinaryOp::Eq => Some(Compare::Eq),
            BinaryOp::Ne => Some(Compare::Ne),
            BinaryOp::Lt => Some(Compare::Lt),
            BinaryOp::Le => Some(Compare::Le),
            BinaryOp::Gt => Some(Compare::Gt),
            BinaryOp::Ge => Some(Compare::Ge),
            _ => None,
        };
        if let Some(how) = compared {
            if self.c.kind_of(side) != Kind::Other {
                return self.c.terms.compare(how, a, b);
            }
            if how == Compare::Ne {
                let same = self.unknown("==", &[a, b], ty);
                return self.c.terms.not(same);
            }
            return self.unknown(how.text(), &[a, b], ty);
        }
        let terms = &mut self.c.terms;
        match op {
            BinaryOp::Add => terms.plus(a, b, kind),
            BinaryOp::Sub => terms.minus(a, b, kind),
            BinaryOp::Mul => terms.times(a, b, kind),
            BinaryOp::Div => terms.over(a, b, kind),
            BinaryOp::Rem => terms.rem(a, b, kind),
            BinaryOp::BitAnd => self.unknown("&", &[a, b], ty),
            BinaryOp::BitOr => self.unknown("|", &[a, b], ty),
            BinaryOp::BitXor => self.unknown("^", &[a, b], ty),
            BinaryOp::Shl => self.unknown("<<", &[a, b], ty),
            BinaryOp::Shr => self.unknown(">>", &[a, b], ty),
            _ => self.fresh(ty),
        }
    }

    fn call(&mut self, func: FuncId, type_args: &[TyId], args: &[Term], ty: TyId) -> Term {
        let is_number = self.c.kind_of(ty).is_number();
        if self.c.lang.list_at == Some(func) {
            return self.unknown("[]", args, ty);
        }
        let known = self.c.arithmetic(func);
        let terms = &mut self.c.terms;
        match (known, args) {
            (Some("count"), [of]) => return terms.count(*of),
            (Some("abs"), [a]) if is_number => return terms.abs(*a),
            (Some("min"), [a, b]) if is_number => return terms.min(*a, *b),
            (Some("max"), [a, b]) if is_number => return terms.max(*a, *b),
            (Some("clamp"), [v, low, high]) if is_number => return terms.clamp(*v, *low, *high),
            _ => {}
        }
        let name = self.c.func_name(func);
        let is_member = self.c.funcs[func].sig.as_ref().is_some_and(|s| s.this.is_some());
        let mut name = match name.as_str().rsplit_once('.') {
            Some((_, last)) if is_member => format!(".{last}"),
            _ => name.to_string(),
        };
        // `decode<int>` and `decode<string>` of the same text are different.
        if !type_args.is_empty() && !is_member {
            let shown: Vec<String> = type_args.iter().map(|t| self.c.show(*t)).collect();
            name = format!("{name}<{}>", shown.join(", "));
        }
        self.unknown(&name, args, ty)
    }

    /// The condition for a value to match a pattern. Names in the pattern go to `bound` with their values.
    fn pattern(
        &mut self,
        subject: Subject<'_>,
        pattern: &Pattern,
        bound: &mut Vec<(LocalId, Term)>,
    ) -> Term {
        let value = subject.term;
        let kind = self.c.kind_of(subject.ty);
        match pattern {
            Pattern::Any => self.c.terms.bool(true),
            Pattern::Bind(PatternVar::Local(local)) => {
                bound.push((*local, value));
                self.c.terms.bool(true)
            }
            Pattern::Bind(PatternVar::Cell(_)) => self.c.terms.bool(true),
            Pattern::Const(c) => {
                let c = self.constant(c, kind);
                if kind == Kind::Other {
                    self.unknown("==", &[value, c], TypeTable::BOOL)
                } else {
                    self.c.terms.compare(Compare::Eq, value, c)
                }
            }
            Pattern::Range(low, high, exclusive) => {
                let (low, high) = (self.constant(low, kind), self.constant(high, kind));
                let terms = &mut self.c.terms;
                let above = terms.compare(Compare::Ge, value, low);
                let how = if *exclusive { Compare::Lt } else { Compare::Le };
                let below = terms.compare(how, value, high);
                terms.and(above, below)
            }
            Pattern::Variant(case, parts) => {
                let types = self.payload(subject.ty, *case);
                let mut all = self.unknown(&format!(".is_{case}"), &[value], TypeTable::BOOL);
                for (i, part) in parts.iter().enumerate() {
                    let ty = types.get(i).copied().unwrap_or(TypeTable::ERROR);
                    let term = self.unknown(&format!(".{case}_{i}"), &[value], ty);
                    let part = self.pattern(Subject { expr: None, term, ty }, part, bound);
                    all = self.c.terms.and(all, part);
                }
                all
            }
            Pattern::None => {
                let some = self.unknown(".is_some", &[value], TypeTable::BOOL);
                self.c.terms.not(some)
            }
            Pattern::Some(inner) => {
                let ty = match self.c.kind(subject.ty) {
                    Ty::Optional(inner) => *inner,
                    _ => TypeTable::ERROR,
                };
                let is_some = self.unknown(".is_some", &[value], TypeTable::BOOL);
                let term = self.unknown(".some", &[value], ty);
                let inner = self.pattern(Subject { expr: None, term, ty }, inner, bound);
                self.c.terms.and(is_some, inner)
            }
            Pattern::Tuple(parts) => {
                let mut all = self.c.terms.bool(true);
                let types = match self.c.kind(subject.ty) {
                    Ty::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                let exprs = match subject.expr.map(|e| &e.kind) {
                    Some(ExprKind::Tuple(exprs)) => Some(exprs),
                    _ => None,
                };
                for (i, part) in parts.iter().enumerate() {
                    let ty = types.get(i).copied().unwrap_or(TypeTable::ERROR);
                    let expr = exprs.and_then(|e| e.get(i));
                    let term = match expr {
                        Some(expr) => self.term(expr),
                        None => self.unknown(&format!(".{i}"), &[value], ty),
                    };
                    let part = self.pattern(Subject { expr, term, ty }, part, bound);
                    all = self.c.terms.and(all, part);
                }
                all
            }
            Pattern::Or(all) => {
                let mut any = self.c.terms.bool(false);
                for one in all {
                    let one = self.pattern(subject, one, &mut Vec::new());
                    any = self.c.terms.or(any, one);
                }
                any
            }
        }
    }

    fn payload(&mut self, ty: TyId, case: u32) -> Vec<TyId> {
        let Ty::Enum(id, args) = self.c.kind(self.c.underlying(ty)).clone() else {
            return Vec::new();
        };
        let parts = self.c.program.enums[id].cases[case as usize].payload.iter();
        let parts: Vec<TyId> = parts.map(|(_, ty)| *ty).collect();
        self.c.subst_all(&parts, &args, None)
    }
}

impl<'a> Body<'_, 'a> {
    fn reader(&mut self) -> Reader<'_, 'a> {
        let frame = self.frames.last_mut().expect("code is in a function");
        Reader {
            c: self.c,
            locals: &mut frame.terms,
            cells: &self.flow.cells,
        }
    }

    /// Gives a new variable a name in the facts.
    pub(super) fn track(&mut self, var: VarId) {
        if !self.flow.on {
            return;
        }
        let variable = &self.vars[var];
        let (name, ty, local, frame) = (variable.name, variable.ty, variable.local, variable.frame);
        let stability = if variable.kind.is_mutable() {
            Stability::Variable
        } else {
            Stability::Fixed
        };
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        let term = self.c.terms.declare(name, kind, stability, refinement);
        self.flow.vars.insert(var, term);
        self.frames[frame].terms.insert(local, term);
    }

    /// A variable of an outer function is used in an inner one, where `local` has its value.
    pub(super) fn track_copy(&mut self, var: VarId, frame: usize, local: LocalId) {
        if let Some(term) = self.flow.vars.get(&var) {
            self.frames[frame].terms.insert(local, *term);
        }
    }

    /// Gives a cell of the component a name in the facts.
    pub(super) fn track_cell(&mut self, cell: CellId, name: mosaic_base::Symbol, ty: TyId, change: Change) {
        if !self.flow.on || self.flow.cells.contains_key(&cell) {
            return;
        }
        let stability = match change {
            Change::Never => Stability::Fixed,
            Change::Derived => Stability::Derived,
            Change::Assigned => Stability::State,
        };
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        let term = self.c.terms.declare(name, kind, stability, refinement);
        self.flow.cells.insert(cell, term);
    }

    /// After `let x = value`.
    pub(super) fn has_value(&mut self, var: VarId, value: &Expr) {
        if !self.flow.on {
            return;
        }
        let term = self.reader().term(value);
        if let Some(place) = self.flow.vars.get(&var) {
            self.flow.facts.set(&mut self.c.terms, *place, term);
        }
    }

    /// From here on, a condition has this value.
    pub(super) fn assume(&mut self, condition: &Expr, holds: bool) {
        if !self.flow.on || has_errors(condition) {
            return;
        }
        // The names that patterns in it bind have values too.
        if holds {
            self.bind_in(condition);
        }
        let term = self.reader().term(condition);
        if holds {
            self.flow.facts.assume(&mut self.c.terms, term);
        } else {
            self.flow.facts.assume_not(&mut self.c.terms, term);
        }
    }

    fn bind_in(&mut self, condition: &Expr) {
        match &condition.kind {
            ExprKind::And(a, b) => {
                self.bind_in(a);
                self.bind_in(b);
            }
            ExprKind::Is(value, pattern) => self.matched(value, pattern, false),
            _ => {}
        }
    }

    /// From here on, a value matches a pattern.
    pub(super) fn matched(&mut self, value: &Expr, pattern: &Pattern, assume: bool) {
        if !self.flow.on || has_errors(value) {
            return;
        }
        let mut bound = Vec::new();
        let mut reader = self.reader();
        let subject = Subject {
            expr: Some(value),
            term: reader.term(value),
            ty: value.ty,
        };
        let condition = reader.pattern(subject, pattern, &mut bound);
        for (local, term) in bound {
            let name = self.frame().terms.get(&local).copied();
            if let Some(name) = name {
                self.flow.facts.set(&mut self.c.terms, name, term);
            }
        }
        if assume {
            self.flow.facts.assume(&mut self.c.terms, condition);
        }
    }

    /// `value` was not matched by `pattern`.
    pub(super) fn not_matched(&mut self, value: &Expr, pattern: &Pattern) {
        if !self.flow.on || has_errors(value) {
            return;
        }
        let kind = ExprKind::Is(Box::new(value.clone()), Box::new(pattern.clone()));
        self.assume(&Expr::new(kind, TypeTable::BOOL, value.span), false);
    }

    /// In the body of a `for`.
    pub(super) fn going_through(&mut self, iter: &Iter, pattern: &Pattern) {
        if !self.flow.on {
            return;
        }
        let (local, low, high, how) = match (iter, pattern) {
            (
                Iter::Range {
                    start,
                    end,
                    exclusive,
                },
                Pattern::Bind(PatternVar::Local(local)),
            ) => {
                let mut reader = self.reader();
                let (low, high) = (reader.term(start), reader.term(end));
                let how = if *exclusive { Compare::Lt } else { Compare::Le };
                (*local, low, high, how)
            }
            (Iter::Value(items), Pattern::Tuple(parts)) => {
                let (ExprKind::Call(func, _, args), [Pattern::Bind(PatternVar::Local(local)), _]) =
                    (&items.kind, &parts[..])
                else {
                    return;
                };
                let name = self.c.func_name(*func);
                if !self.c.is_std_func(*func) || !name.as_str().ends_with(".enumerated") {
                    return;
                }
                let [list] = &args[..] else {
                    return;
                };
                let list = self.reader().term(list);
                let count = self.c.terms.count(list);
                (*local, self.c.terms.int(0), count, Compare::Lt)
            }
            _ => return,
        };
        let Some(name) = self.frame().terms.get(&local).copied() else {
            return;
        };
        let terms = &mut self.c.terms;
        let above = terms.compare(Compare::Ge, name, low);
        let below = terms.compare(how, name, high);
        self.flow.facts.assume(terms, above);
        self.flow.facts.assume(terms, below);
    }

    /// A place got a new value, or one that nothing is known about.
    pub(super) fn assigned(&mut self, place: &Place, value: Option<&Expr>) {
        if !self.flow.on {
            return;
        }
        let mut reader = self.reader();
        let root = match place.root {
            PlaceRoot::Local(local) => reader.locals.get(&local).copied(),
            PlaceRoot::Cell(cell) => reader.cells.get(&cell).copied(),
        };
        let Some(root) = root else {
            return;
        };
        let value = value.map(|v| reader.term(v));
        // Only paths of fields have a type that is known here; an item is found by its position.
        let mut target = root;
        let mut is_exact = true;
        for step in &place.path {
            match step {
                PlaceStep::Field(i) => {
                    target = reader.c.terms.unknown(format!(".{i}").as_str(), &[target], Kind::Other, None);
                    is_exact = false;
                }
                PlaceStep::Index(at) | PlaceStep::Key(at) => {
                    let at = reader.term(at);
                    target = reader.c.terms.unknown("[]", &[target, at], Kind::Other, None);
                    is_exact = false;
                }
            }
        }
        let terms = &mut self.c.terms;
        match value {
            Some(value) if is_exact => self.flow.facts.set(terms, target, value),
            _ => self.flow.facts.forget(terms, root),
        }
    }

    /// After `x.part = e`: the same as [`Self::assigned`], with the expression that reads the place.
    pub(super) fn assigned_part(&mut self, place: &Place, read: &Expr, value: &Expr) {
        if !self.flow.on {
            return;
        }
        if place.path.is_empty() || place.path.iter().any(|s| matches!(s, PlaceStep::Key(_))) {
            self.assigned(place, Some(value));
            return;
        }
        let mut reader = self.reader();
        let (target, value) = (reader.term(read), reader.term(value));
        self.flow.facts.set(&mut self.c.terms, target, value);
    }

    /// Every state may have changed.
    pub(super) fn states_changed(&mut self) {
        if self.flow.on {
            self.flow.facts.effect(&self.c.terms);
        }
    }

    /// What the start of a loop, or the end of a block with a `defer`, says about variables that code there assigns.
    pub(super) fn forget_assigned(&mut self, assigned: &Assigned) {
        if !self.flow.on {
            return;
        }
        let mut others = false;
        for name in &assigned.names {
            let found = self.names.iter().rev().find(|(n, _)| n == name);
            match found {
                Some((_, LocalName::Var(var))) => {
                    if let Some(term) = self.flow.vars.get(var) {
                        self.flow.facts.forget(&self.c.terms, *term);
                    }
                }
                Some(_) => {}
                None => others = true,
            }
        }
        if others || assigned.is_self {
            if let Some(term) = self.self_var.and_then(|v| self.flow.vars.get(&v)) {
                self.flow.facts.forget(&self.c.terms, *term);
            }
            if self.instance.is_some() {
                self.flow.facts.effect(&self.c.terms);
            }
        }
        if self.instance.is_some() && (assigned.waits || self.calls_may_change(assigned)) {
            self.flow.facts.effect(&self.c.terms);
        }
    }

    fn calls_may_change(&mut self, assigned: &Assigned) -> bool {
        let Some(instance) = self.instance.clone() else {
            return false;
        };
        assigned.calls.iter().any(|name| {
            if instance.members.contains_key(name) || self.names.iter().any(|(n, _)| n == name) {
                return true;
            }
            match self.c.lookup(self.env.module, *name).map(|e| e.def) {
                Some(crate::decl::Def::Func(func)) => self.c.may_change_state(func),
                _ => false,
            }
        })
    }

    // Proofs

    /// Reports a value whose fit into a refinement type can't be shown.
    pub(super) fn prove(&mut self, id: RefinedId, value: &Expr, span: Span) {
        if has_errors(value) {
            return;
        }
        let Some(refinement) = self.c.refinement(id) else {
            return;
        };
        let term = self.reader().term(value);
        let Err(misfit) = fits(&mut self.c.terms, &self.flow.facts, term, refinement) else {
            return;
        };
        let diagnostic = self.unproved(id, &misfit, value, span);
        if is_constant(value) {
            let mut conditions = Vec::new();
            let mut at = Some(id);
            while let Some(id) = at {
                let refined = &self.c.program.refined[id];
                conditions.push(refined.condition);
                at = match self.c.kind(refined.base) {
                    Ty::Refined(base) => Some(*base),
                    _ => None,
                };
            }
            self.c.pending_proofs.push(PendingProof {
                conditions,
                value: value.clone(),
                otherwise: diagnostic,
                wrong: self.not_one(id, value),
            });
        } else {
            self.report(diagnostic);
        }
    }

    /// What to say about a constant for which the condition is false.
    fn not_one(&self, id: RefinedId, value: &Expr) -> String {
        let name = self.c.program.refined[id].name;
        let condition = self.c.refined[id].ast.condition.as_ref();
        let condition = condition.map_or("", |c| self.c.text(c.span));
        let text = self.c.text(value.span);
        let text = if text.contains('\n') { "this" } else { &format!("`{text}`") };
        format!("{text} isn't a `{name}`, which is only for `{condition}`")
    }

    fn unproved(&self, id: RefinedId, misfit: &Misfit, value: &Expr, span: Span) -> Diagnostic {
        let refined = &self.c.program.refined[id];
        let name = refined.name;
        let condition = self.c.refined[id].ast.condition.as_ref();
        let condition = condition.map_or("", |c| self.c.text(c.span));
        let text = self.c.text(span);
        let unit = self.unit_of(value.ty);
        let is_same = matches!(
            misfit.known,
            Some(range) if range.low.is_some() && range.low == range.high
        );
        let message = match (&misfit.known, misfit.verdict) {
            (Some(known), Verdict::Never) if is_same => {
                format!("{known}{unit} isn't a `{name}`, which is only for `{condition}`")
            }
            (Some(known), Verdict::Never) => {
                format!("this is never a `{name}`: it is {known}{unit}, and `{name}` is only for `{condition}`")
            }
            (Some(known), _) if known.low.is_some() || known.high.is_some() => {
                format!("this can be {known}{unit}, and `{name}` is only for `{condition}`")
            }
            _ => format!("nothing here shows that this is a `{name}`, which is only for `{condition}`"),
        };
        let mut diagnostic = Diagnostic::error("refine.unproved", span, message);
        if let (Some(wrong), Verdict::Sometimes) = (misfit.value, misfit.verdict) {
            let when: Vec<String> = misfit
                .example
                .iter()
                .map(|(term, number)| format!("`{}` is {number}", self.c.terms.show(*term)))
                .filter(|w| !w.contains('…'))
                .collect();
            let note = if when.is_empty() || matches!(value.kind, ExprKind::Local(_)) {
                format!("for example, {wrong}{unit} doesn't fit")
            } else {
                format!("for example, it is {wrong}{unit} when {}", when.join(" and "))
            };
            diagnostic = diagnostic.note(note);
        }
        let literal = |n: Number| self.number_literal(n, value.ty);
        let mut can_check = false;
        for repair in &misfit.repairs {
            let (title, new) = match repair {
                Repair::Clamp(low, high) => match (literal(*low), literal(*high)) {
                    (Some(low), Some(high)) => (
                        format!("bring it into the range from {low} to {high}"),
                        format!("clamp({text}, {low}, {high})"),
                    ),
                    _ => continue,
                },
                Repair::AtLeast(low) => match literal(*low) {
                    Some(low) => (format!("use at least {low}"), format!("max({text}, {low})")),
                    None => continue,
                },
                Repair::AtMost(high) => match literal(*high) {
                    Some(high) => (format!("use at most {high}"), format!("min({text}, {high})")),
                    None => continue,
                },
                Repair::From => {
                    can_check = true;
                    continue;
                }
            };
            diagnostic = diagnostic.fix(FixStatus::Likely, title, span, new);
        }
        if can_check {
            diagnostic = diagnostic.note(format!(
                "`{name}.from({text})` gives a `{name}?`, which is `none` for other values; an `if` with the condition shows it too"
            ));
        }
        diagnostic
    }

    /// The unit that numbers of a type are written with.
    fn unit_of(&self, ty: TyId) -> &'static str {
        match self.c.underlying(ty) {
            TypeTable::RATIO => "x",
            ty if matches!(self.c.kind(ty), Ty::Dim(_)) && ty != TypeTable::BYTES => {
                unit_word(ty).trim_start_matches('1')
            }
            TypeTable::BYTES => " bytes",
            _ => "",
        }
    }

    /// How a number of a type is written in the program.
    fn number_literal(&self, number: Number, ty: TyId) -> Option<String> {
        let ty = self.c.underlying(ty);
        match (number, self.c.kind(ty)) {
            (Number::Whole(n), Ty::Int(_)) => Some(n.to_string()),
            (Number::Whole(n), Ty::Char) => {
                let c = char::from_u32(u32::try_from(n).ok()?)?;
                (!c.is_control() && c != '\'' && c != '\\').then(|| format!("'{c}'"))
            }
            (Number::Whole(n), Ty::Dim(_)) if n % 1000 == 0 => Some(format!("{}kb", n / 1000)),
            (Number::Float(f), Ty::Float | Ty::Float32) if f.is_finite() => Some(format!("{f:?}")),
            (Number::Float(f), Ty::Dim(_)) if f.is_finite() => {
                Some(format!("{f}{}", self.unit_of(ty)))
            }
            _ => None,
        }
    }

    /// The least and greatest value of a refinement type, if everything between them is one.
    pub(super) fn limits(&mut self, id: RefinedId) -> Option<(Option<Const>, Option<Const>)> {
        let refinement = self.c.refinement(id)?;
        let base = self.c.program.refined[id].base;
        let kind = self.c.kind_of(base);
        if !kind.is_number() {
            return None;
        }
        let terms = &mut self.c.terms;
        let value = terms.fresh(kind, None);
        let Err(misfit) = fits(terms, &Facts::new(), value, refinement) else {
            return Some((None, None));
        };
        let range = misfit.allowed?;
        if range.above_low && range.low.is_some() || range.below_high && range.high.is_some() {
            return None;
        }
        let mut facts = Facts::new();
        for (how, limit) in [(Compare::Ge, range.low), (Compare::Le, range.high)] {
            if let Some(limit) = limit {
                let limit = match limit {
                    Number::Whole(n) => terms.whole(n, kind),
                    Number::Float(f) => {
                        let f = terms.float(f);
                        terms.convert(f, kind)
                    }
                };
                let condition = terms.compare(how, value, limit);
                facts.assume(terms, condition);
            }
        }
        if fits(terms, &facts, value, refinement).is_err() {
            return None;
        }
        let constant = |limit: Option<Number>| {
            limit.map(|limit| match limit {
                Number::Whole(n) if kind == Kind::Char => {
                    Const::Char(u32::try_from(n).ok().and_then(char::from_u32).unwrap_or('\0'))
                }
                Number::Whole(n) => Const::Int(n),
                Number::Float(f) => Const::Float(f),
            })
        };
        Some((constant(range.low), constant(range.high)))
    }
}

fn is_never(e: &Expr) -> bool {
    e.ty == TypeTable::NEVER || matches!(e.kind, ExprKind::Convert(Conversion::FromNever, _))
}

/// Whether something in an expression was reported.
pub(super) fn has_errors(e: &Expr) -> bool {
    let mut found = false;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        found |= matches!(e.kind, ExprKind::Error);
    });
    found
}

/// Whether an expression only has constants, pure operations on them, and names for parts of it.
fn is_constant(e: &Expr) -> bool {
    let mut own = Vec::new();
    let mut used = Vec::new();
    let mut constant = true;
    mosaic_ir::visit::each_expr(e, &mut |e| match &e.kind {
        ExprKind::Local(local) => used.push(*local),
        ExprKind::Block(stmts, _) => {
            for stmt in stmts {
                match &stmt.kind {
                    StmtKind::Let(local, _) => own.push(*local),
                    _ => constant = false,
                }
            }
        }
        ExprKind::Cell(_)
        | ExprKind::Token(_)
        | ExprKind::ServiceCell(..)
        | ExprKind::CallService(..)
        | ExprKind::CallMut(..)
        | ExprKind::Emit(..)
        | ExprKind::Reload(_)
        | ExprKind::Await(_)
        | ExprKind::Spawn(_)
        | ExprKind::Try { .. }
        | ExprKind::Match(..)
        | ExprKind::Closure(..)
        | ExprKind::Error => constant = false,
        _ => {}
    });
    constant && used.iter().all(|l| own.contains(l))
}
