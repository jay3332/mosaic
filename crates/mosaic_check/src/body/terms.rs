//! What lowered expressions mean in proofs: [`Reader`] turns them into terms of [`crate::refine`].

use std::fmt::{Debug, Display};

use mosaic_ir::{
    Arm, BinaryOp, CellId, Const, Conversion, Expr, ExprKind, FuncBody, FuncId, Iter, LocalId,
    Pattern, PatternVar, PlaceRoot, Quantifier, RefinedId, Stmt, StmtKind, Ty, TyId, TypeTable,
    UnaryOp,
};

use super::proof::{has_errors, is_never};
use crate::checker::Checker;
use crate::hash::Map;
use crate::refine::{
    COUNTED, Compare, HIDDEN, ITEMS, Kind, RANGE, RANGE_WITH_END, Refinement, Term,
};

/// Reads lowered expressions.
pub(super) struct Reader<'r, 'a> {
    pub c: &'r mut Checker<'a>,
    pub locals: &'r mut Map<LocalId, Term>,
    pub cells: &'r Map<CellId, Term>,
}

/// Something that a pattern is held against.
#[derive(Clone, Copy)]
pub(super) struct Subject<'e> {
    /// The expression, whose parts are better known than those of an unknown value.
    pub expr: Option<&'e Expr>,
    pub term: Term,
    pub ty: TyId,
}

/// The name of an operation in facts: what messages say, and behind it what tells it apart from others that are written the same.
fn named(shown: impl Display, what: impl Debug) -> String {
    format!("{shown}{HIDDEN}{what:?}")
}

impl<'a> Checker<'a> {
    /// The kind of the values of a type.
    pub(super) fn kind_of(&self, ty: TyId) -> Kind {
        Kind::of(self.kind(self.underlying(ty)))
    }

    /// The refinement type of the values of a type, if it is one and its condition has no mistakes.
    pub(super) fn refinement_of(&mut self, ty: TyId) -> Option<Refinement> {
        match *self.kind(ty) {
            Ty::Refined(id) => self.refinement(id),
            _ => None,
        }
    }

    pub(super) fn refinement(&mut self, id: RefinedId) -> Option<Refinement> {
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
    pub(super) fn arithmetic(&self, func: FuncId) -> Option<&'static str> {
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
    /// A value of a type that nothing is known about.
    pub(super) fn fresh(&mut self, ty: TyId) -> Term {
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        self.c.terms.fresh(kind, refinement)
    }

    fn unknown(&mut self, operation: &str, operands: &[Term], ty: TyId) -> Term {
        let kind = self.c.kind_of(ty);
        let refinement = self.c.refinement_of(ty);
        self.c.terms.unknown(operation, operands, kind, refinement)
    }

    /// What is written as `[a, b]`: a list, or something else that has parts.
    pub(super) fn items(&mut self, items: &[Term], ty: TyId) -> Term {
        let name = match self.c.kind(self.c.underlying(ty)) {
            Ty::List(_) => ITEMS.to_owned(),
            _ => named(self.c.show(ty), ty),
        };
        self.unknown(&name, items, ty)
    }

    /// The same for what a function gives back.
    fn result(&mut self, operation: &str, operands: &[Term], ty: TyId) -> Term {
        let term = self.unknown(operation, operands, ty);
        self.c.terms.is_given_back(term);
        term
    }

    /// Whether a function may be in one of these values.
    fn may_hold_function(&self, values: &[Expr]) -> bool {
        values
            .iter()
            .any(|value| self.c.may_hold_function(value.ty))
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
            Const::Str(text) => terms.unknown(
                format!("{:?}", text.as_str()).as_str(),
                &[],
                Kind::Other,
                None,
            ),
            Const::Color(c) => terms.unknown(format!("#{c:08x}").as_str(), &[], Kind::Other, None),
            Const::Void => terms.unknown("()", &[], Kind::Other, None),
            Const::Bytes(_) => terms.fresh(Kind::Other, None),
        }
    }

    /// The term of an expression that was just evaluated.
    pub(super) fn term(&mut self, e: &Expr) -> Term {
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
                let name = named(global.name, id);
                // Numbers and choices between them; what they are made of isn't needed for others.
                if kind == Kind::Other {
                    return self.unknown(&name, &[], ty);
                }
                let value = global.value.expr.clone();
                if has_errors(&value) || value.ty != ty {
                    return self.unknown(&name, &[], ty);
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
                let of = &self.c.program.services[*service];
                let shown = match of.cells.get(*cell as usize) {
                    Some((name, _)) => format!("{}.{name}", of.name),
                    None => of.name.to_string(),
                };
                let name = named(shown, (service, cell));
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
                    Conversion::Wrap => self.unknown("value", &[term], ty),
                    // `50%` and `0.5` are the same number, and other texts.
                    _ => {
                        let from = self.c.underlying(a.ty);
                        self.unknown(&named("value", (how, from)), &[term], ty)
                    }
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
            ExprKind::If(c, a, Some(b))
                if self.is_looked_into(ty) && !is_never(a) && !is_never(b) =>
            {
                let (c, a, b) = (self.term(c), self.term(a), self.term(b));
                self.choose(c, a, b, ty)
            }
            ExprKind::Match(value, arms) if self.is_looked_into(ty) => self.arms(value, arms, ty),
            ExprKind::Quantifier(q) => self.quantifier(q, ty),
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
            ExprKind::List(items) => {
                let items = self.all(items);
                self.items(&items, ty)
            }
            ExprKind::Tuple(parts) | ExprKind::Struct(parts) | ExprKind::Concat(parts) => {
                let parts = self.all(parts);
                let name = named(self.c.show(ty), ty);
                self.unknown(&name, &parts, ty)
            }
            ExprKind::Variant(case, parts) => {
                let parts = self.all(parts);
                let name = named(format!("{}.{case}", self.c.show(ty)), ty);
                self.unknown(&name, &parts, ty)
            }
            ExprKind::None => self.unknown("none", &[], ty),
            ExprKind::Some(a) => {
                let a = self.term(a);
                self.unknown("value", &[a], ty)
            }
            ExprKind::Call(func, type_args, args) => {
                if self.c.call_changes(*func) || self.c.asks_foreign(*func) {
                    return self.fresh(ty);
                }
                // It reads states without naming them, if it is one of a component or is given a function that does, as `() => left`.
                // Those that the solver knows, and `xs[i]`, call nothing.
                let calls_none =
                    self.c.arithmetic(*func).is_some() || self.c.lang.list_at == Some(*func);
                let reads =
                    self.c.may_change_state(*func) || !calls_none && self.may_hold_function(args);
                let mut args = self.all(args);
                if reads {
                    args.push(self.c.terms.states());
                }
                self.call(*func, type_args, &args, ty)
            }
            ExprKind::CallTrait {
                of,
                args,
                method,
                self_ty,
                type_args,
                values,
            } => {
                let func = self.c.program.traits[*of].methods[*method as usize];
                if self.c.may_change_state(func) {
                    return self.fresh(ty);
                }
                let reads = self.may_hold_function(values);
                let mut values = self.all(values);
                if reads {
                    values.push(self.c.terms.states());
                }
                let shown = format!("{}.{}", self.c.show(*self_ty), self.c.func_name(func));
                let name = named(shown, (func, args, self_ty, type_args));
                self.result(&name, &values, ty)
            }
            ExprKind::CallValue(f, args) if matches!(self.c.kind(f.ty), Ty::Func { is_async: false, ret, .. } if *ret != TypeTable::VOID) =>
            {
                let mut parts = vec![self.term(f)];
                parts.extend(self.all(args));
                // It reads states without naming them, as `() => left` does.
                parts.push(self.c.terms.states());
                self.result("call", &parts, ty)
            }
            ExprKind::CheckRefined(id, a) => {
                let a = self.term(a);
                let name = named(format!("{}.from", self.c.program.refined[*id].name), id);
                self.unknown(&name, &[a], ty)
            }
            ExprKind::Block(stmts, Some(value)) => {
                if let Some(range) = self.range(stmts, value) {
                    return range;
                }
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

    /// The same `forall` about the same values is the same condition, whatever its names are. What it says about each item isn't known here.
    fn quantifier(&mut self, q: &Quantifier, ty: TyId) -> Term {
        let domain = self.term(&q.domain);
        // The names of an inner one are others than those around it.
        let mut inside = 0;
        let mut count = |e: &Expr| {
            mosaic_ir::visit::each_expr(e, &mut |e| {
                inside += u32::from(matches!(e.kind, ExprKind::Quantifier(_)));
            });
        };
        count(&q.body);
        q.filter.iter().for_each(&mut count);
        let item = match self.c.kind(self.c.underlying(q.domain.ty)) {
            Ty::List(item) | Ty::Set(item) => *item,
            _ => return self.fresh(ty),
        };
        let kind = self.c.kind_of(item);
        let before: Vec<Option<Term>> = (q.names.iter().enumerate())
            .map(|(i, name)| {
                let shown = named("", (inside, i, item));
                let term = self.c.terms.unknown(shown.as_str(), &[], kind, None);
                self.locals.insert(*name, term)
            })
            .collect();
        let mut parts = vec![domain];
        parts.extend(q.filter.as_ref().map(|filter| self.term(filter)));
        parts.push(self.term(&q.body));
        for (name, term) in q.names.iter().zip(before) {
            match term {
                Some(term) => self.locals.insert(*name, term),
                None => self.locals.remove(name),
            };
        }
        let word = if q.exists { "exists" } else { "forall" };
        self.unknown(&named(word, q.names.len()), &parts, ty)
    }

    /// The value of a `match`, or of `a ?? b`, which is one: that of the first arm whose pattern matches.
    fn arms(&mut self, value: &Expr, arms: &[Arm], ty: TyId) -> Term {
        // With more of them, a proof would have too many cases.
        const MOST: usize = 8;
        let is_plain = |arm: &Arm| arm.guard.is_none() && !is_never(&arm.body);
        if arms.is_empty() || arms.len() > MOST || !arms.iter().all(is_plain) {
            return self.fresh(ty);
        }
        let of = self.term(value);
        let mut found = Vec::new();
        for arm in arms {
            let subject = Subject {
                expr: Some(value),
                term: of,
                ty: value.ty,
            };
            let mut bound = Vec::new();
            let matches = self.pattern(subject, &arm.pattern, &mut bound);
            for (var, term) in bound {
                if let PatternVar::Local(local) = var {
                    self.locals.insert(local, term);
                }
            }
            found.push((matches, self.term(&arm.body)));
        }
        // Some arm matches always, so the last one does if no other has.
        let (_, last) = found.pop().expect("there is an arm");
        let arms = found.into_iter().rev();
        arms.fold(last, |other, (matches, body)| {
            self.choose(matches, body, other, ty)
        })
    }

    /// Whether something is known about the values of a type by how they are made: numbers, `bool`, and lists, for their count.
    fn is_looked_into(&self, ty: TyId) -> bool {
        let of = self.c.underlying(ty);
        self.c.kind_of(ty) != Kind::Other || matches!(self.c.kind(of), Ty::List(_))
    }

    fn choose(&mut self, condition: Term, then: Term, other: Term, ty: TyId) -> Term {
        let chosen = self.c.terms.choose(condition, then, other);
        if self.c.kind_of(ty) != Kind::Other || chosen == then || chosen == other {
            return chosen;
        }
        self.unknown("if", &[condition, then, other], ty)
    }

    /// `a..<b` or `a..b` as a list: [`Body::range_list`](super::Body::range_list) makes a loop of it.
    fn range(&mut self, stmts: &[Stmt], value: &Expr) -> Option<Term> {
        let [first, second] = stmts else {
            return None;
        };
        let (
            StmtKind::Let(out, empty),
            StmtKind::For {
                pattern,
                iter,
                body,
            },
        ) = (&first.kind, &second.kind)
        else {
            return None;
        };
        let (
            ExprKind::List(items),
            Pattern::Bind(PatternVar::Local(item)),
            Iter::Range {
                start,
                end,
                exclusive,
            },
            ExprKind::Block(steps, None),
        ) = (&empty.kind, pattern, iter, &body.kind)
        else {
            return None;
        };
        let [step] = &steps[..] else {
            return None;
        };
        let StmtKind::Expr(step) = &step.kind else {
            return None;
        };
        let ExprKind::CallMut(push, _, place, values) = &step.kind else {
            return None;
        };
        let is = |e: &Expr, local: &LocalId| matches!(&e.kind, ExprKind::Local(l) if l == local);
        let adds_each = self.c.is_std_func(*push)
            && self.c.func_name(*push).as_str() == "List.push"
            && matches!(place.root, PlaceRoot::Local(local) if local == *out)
            && place.path.is_empty()
            && matches!(&values[..], [value] if is(value, item));
        // The distance of two of them always fits into the numbers that counts are added in.
        let is_small = match self.c.kind_of(start.ty) {
            Kind::Int(int) => int.range().0 >= -(1 << 32) && int.range().1 <= 1 << 32,
            _ => false,
        };
        if !items.is_empty() || !is(value, out) || !adds_each || !is_small {
            return None;
        }
        let name = if *exclusive { RANGE } else { RANGE_WITH_END };
        let ends = [self.term(start), self.term(end)];
        Some(self.unknown(name, &ends, value.ty))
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
            BinaryOp::BitAnd => self.result("&", &[a, b], ty),
            BinaryOp::BitOr => self.result("|", &[a, b], ty),
            BinaryOp::BitXor => self.result("^", &[a, b], ty),
            BinaryOp::Shl => self.result("<<", &[a, b], ty),
            BinaryOp::Shr => self.result(">>", &[a, b], ty),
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
        if self.c.is_std_func(func) && COUNTED.contains(&name.as_str()) {
            return self.result(name.as_str(), args, ty);
        }
        let is_member = self.c.funcs[func]
            .sig
            .as_ref()
            .is_some_and(|s| s.this.is_some());
        let mut name = match name.as_str().rsplit_once('.') {
            Some((_, last)) if is_member => format!(".{last}"),
            _ => name.to_string(),
        };
        if self.c.lang.map_get == Some(func) {
            // As it is written: `m[key]`.
            name = "[]".to_owned();
        } else if !type_args.is_empty() && !is_member {
            // `decode<int>` and `decode<string>` of the same text are different.
            let shown: Vec<String> = type_args.iter().map(|t| self.c.show(*t)).collect();
            name = format!("{name}<{}>", shown.join(", "));
        }
        self.result(&named(name, (func, type_args)), args, ty)
    }

    /// The condition for a value to match a pattern. Names in the pattern go to `bound` with their values.
    pub(super) fn pattern(
        &mut self,
        subject: Subject<'_>,
        pattern: &Pattern,
        bound: &mut Vec<(PatternVar, Term)>,
    ) -> Term {
        let value = subject.term;
        let kind = self.c.kind_of(subject.ty);
        match pattern {
            Pattern::Any => self.c.terms.bool(true),
            Pattern::Bind(var) => {
                bound.push((*var, value));
                self.c.terms.bool(true)
            }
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
                    let part = self.pattern(
                        Subject {
                            expr: None,
                            term,
                            ty,
                        },
                        part,
                        bound,
                    );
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
                let inner = self.pattern(
                    Subject {
                        expr: None,
                        term,
                        ty,
                    },
                    inner,
                    bound,
                );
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
