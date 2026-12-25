//! From the code of a spec to its normal form.
//!
//! Constants, functions that aren't recursive, and `computed` values are replaced by what they stand for in their own version of the program.
//! Otherwise a spec could be made weaker by changing something that it only mentions. What this doesn't look into goes by a hash of its
//! meaning, and what isn't understood at all is different from everything, also from itself, so that a person looks at it.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

use mosaic_ir::{
    BinaryOp, CellId, CellKind, Code, CompId, Const, Conversion, Dim, Expr, ExprKind, FuncBody,
    FuncId, LocalId, Pattern, PatternVar, Program, Stmt, StmtKind, Ty, TyId, UnaryOp, print,
};
use mosaic_solver::Rational;

use super::norm::{Most, Norm};
use crate::key;

/// Functions and values that stand for others, inside of each other.
const DEEPEST: usize = 32;

/// Reads the code of one version of a component.
pub(super) struct Reader<'p> {
    program: &'p Program,
    /// Where the cells in the code are from.
    comp: Option<CompId>,
    /// Tells the parts that aren't understood in the two versions apart.
    side: &'static str,
    unknown: usize,
    /// How often the current function had something that isn't understood.
    failed: usize,
    /// Names bound so far, from the outside in.
    bound: usize,
    inside: Vec<Inside>,
}

/// What is being replaced by its definition.
#[derive(PartialEq)]
enum Inside {
    Func(FuncId),
    Cell(CellId),
}

/// A value in normal form.
#[derive(Clone, Debug)]
pub(super) enum Val {
    Truth(Norm),
    Number(Sum),
    Other(String),
}

/// Named numbers times constants, and a constant.
#[derive(Clone, Default, Debug)]
pub(super) struct Sum {
    parts: BTreeMap<String, Rational>,
    constant: Rational,
}

type Names = HashMap<LocalId, Val>;

impl Sum {
    fn constant(value: Rational) -> Self {
        Self {
            parts: BTreeMap::new(),
            constant: value,
        }
    }

    fn as_constant(&self) -> Option<&Rational> {
        self.parts.is_empty().then_some(&self.constant)
    }

    fn add(mut self, other: &Self, factor: &Rational) -> Self {
        for (name, times) in &other.parts {
            let sum = self.parts.entry(name.clone()).or_default();
            *sum += &(times * factor);
            if sum.is_zero() {
                self.parts.remove(name);
            }
        }
        self.constant += &(&other.constant * factor);
        self
    }

    /// The parts that are added (`true`) or taken away, as text.
    fn half(&self, added: bool) -> String {
        let parts = self.parts.iter();
        let parts = parts.filter(|(_, times)| times.is_positive() == added);
        let parts = parts.map(|(name, times)| times_text(name, &times.abs()));
        let all: Vec<_> = parts.collect();
        if all.is_empty() {
            "0".into()
        } else {
            all.join(" + ")
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for (name, times) in &self.parts {
            let _ = write!(out, "{} + ", times_text(name, times));
        }
        let _ = write!(out, "{}", self.constant);
        if self.parts.is_empty() {
            out
        } else {
            format!("({out})")
        }
    }
}

fn times_text(name: &str, times: &Rational) -> String {
    if times.is_one() {
        name.into()
    } else {
        format!("{times}*{name}")
    }
}

impl Val {
    fn text(&self) -> String {
        match self {
            Self::Truth(norm) => format!("({norm})"),
            Self::Number(sum) => sum.text(),
            Self::Other(text) => text.clone(),
        }
    }

    pub(super) fn truth(self) -> Norm {
        match self {
            Self::Truth(norm) => norm,
            other => Norm::Fact(other.text()),
        }
    }
}

impl<'p> Reader<'p> {
    pub fn new(program: &'p Program, comp: CompId, side: &'static str) -> Self {
        Self {
            comp: Some(comp),
            ..Self::outside(program, side)
        }
    }

    /// For functions that belong to no component.
    pub fn outside(program: &'p Program, side: &'static str) -> Self {
        Self {
            program,
            comp: None,
            side,
            unknown: 0,
            failed: 0,
            bound: 0,
            inside: Vec::new(),
        }
    }

    /// A condition of a spec.
    pub fn condition(&mut self, code: &Code) -> Norm {
        self.value(&code.expr, &mut Names::new()).truth()
    }

    /// `self.memory <= 1mb`: what is measured, and its limit.
    pub fn budget(&mut self, code: &Code) -> Option<Most> {
        match self.condition(code) {
            Norm::Most(most) if most.right == "0" => Some(most),
            _ => None,
        }
    }

    /// The condition of a property's type, if it has one.
    pub fn type_condition(&mut self, cell: CellId) -> Option<Norm> {
        let ty = self.cell_of(cell).ty;
        let Ty::Refined(id) = self.program.types.get(ty) else {
            return None;
        };
        let refined = &self.program.refined[*id];
        let value = self.cell(cell);
        let holds = self.call(refined.condition, vec![value], mosaic_ir::TypeTable::BOOL);
        Some(holds.truth())
    }

    /// Which speedups are enough for a version of a kernel.
    pub fn enough(&mut self, keep: FuncId) -> Norm {
        let speedup = self.named("speedup".into(), mosaic_ir::TypeTable::RATIO);
        self.call(keep, vec![speedup], mosaic_ir::TypeTable::BOOL)
            .truth()
    }

    /// Different from everything else. `what` tells one such part from another where an approval is about them.
    fn not_understood(&mut self, what: &str) -> Val {
        self.unknown += 1;
        self.failed += 1;
        let hash = key::hash(&[what]);
        Val::Other(format!("?{}{} {hash:x}", self.side, self.unknown))
    }

    fn cell_of(&self, id: CellId) -> &'p mosaic_ir::Cell {
        let comp = self.comp.expect("only code of a component has cells");
        &self.program.comps[comp].cells[id]
    }

    fn base(&self, ty: TyId) -> &'p Ty {
        match self.program.types.get(ty) {
            Ty::Refined(id) => self.base(self.program.refined[*id].base),
            other => other,
        }
    }

    fn is_exact(&self, ty: TyId) -> bool {
        matches!(self.base(ty), Ty::Int(_) | Ty::Dim(_))
    }

    /// Something that only has a name.
    fn named(&self, name: String, ty: TyId) -> Val {
        match self.base(ty) {
            Ty::Bool => Val::Truth(Norm::Fact(name)),
            Ty::Int(_) | Ty::Dim(_) | Ty::Float | Ty::Float32 => Val::Number(Sum {
                parts: [(name, Rational::ONE)].into(),
                constant: Rational::ZERO,
            }),
            _ => Val::Other(name),
        }
    }

    fn constant(&mut self, value: &Const, ty: TyId) -> Val {
        match value {
            Const::Bool(value) => Val::Truth(Norm::Truth(*value)),
            Const::Int(value) => match i64::try_from(*value) {
                Ok(value) => Val::Number(Sum::constant(value.into())),
                Err(_) => Val::Other(value.to_string()),
            },
            Const::Float(value) => match Rational::from_f64(*value) {
                Some(value) => Val::Number(Sum::constant(value)),
                None => Val::Other(format!("{value}")),
            },
            Const::Str(text) => Val::Other(format!("{:?}", text.as_str())),
            other => Val::Other(format!("{other:?}:{}", print::ty(self.program, ty))),
        }
    }

    fn cell(&mut self, id: CellId) -> Val {
        let cell = self.cell_of(id);
        let definition = match &cell.kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            _ => None,
        };
        if let Some(code) = definition
            && !self.inside.contains(&Inside::Cell(id))
            && self.inside.len() < DEEPEST
        {
            self.inside.push(Inside::Cell(id));
            let value = self.value(&code.expr, &mut Names::new());
            self.inside.pop();
            return value;
        }
        let name = match &cell.kind {
            CellKind::SelfWidth => "self.width".into(),
            CellKind::SelfHeight => "self.height".into(),
            CellKind::Environment(name) => name.to_string(),
            CellKind::Context(id) => self.program.contexts[*id].name.to_string(),
            CellKind::Service(id, index) => {
                let service = &self.program.services[*id];
                format!("{}.{}", service.name, service.cells[*index as usize].0)
            }
            CellKind::Computed(_) | CellKind::Let(_) => {
                return self.not_understood(cell.name.as_str());
            }
            _ => cell.name.to_string(),
        };
        self.named(name, cell.ty)
    }

    fn texts(&mut self, parts: &[Expr], names: &mut Names) -> String {
        let parts: Vec<_> = parts.iter().map(|e| self.value(e, names).text()).collect();
        parts.join(", ")
    }

    fn value(&mut self, e: &Expr, names: &mut Names) -> Val {
        let program = self.program;
        match &e.kind {
            ExprKind::Const(value) => self.constant(value, e.ty),
            ExprKind::Local(id) => match names.get(id) {
                Some(value) => value.clone(),
                None => self.not_understood("a local"),
            },
            ExprKind::Cell(id) => self.cell(*id),
            ExprKind::Global(id) => self.value(&program.globals[*id].value.expr, &mut Names::new()),
            ExprKind::Token(id) => self.named(program.tokens[*id].name.to_string(), e.ty),
            ExprKind::Unary(op, inner) => {
                let value = self.value(inner, names);
                match (op, value) {
                    (UnaryOp::Not, Val::Truth(norm)) => Val::Truth(norm.negated()),
                    (UnaryOp::Neg, Val::Number(sum)) => {
                        Val::Number(Sum::default().add(&sum, &(-Rational::ONE)))
                    }
                    (op, value) => self.named(format!("{op:?} {}", value.text()), e.ty),
                }
            }
            ExprKind::Binary(op, a, b) => self.binary(*op, a, b, e.ty, names),
            ExprKind::And(a, b) => {
                let a = self.value(a, names).truth();
                Val::Truth(Norm::all([a, self.value(b, names).truth()]))
            }
            ExprKind::Or(a, b) => {
                let a = self.value(a, names).truth();
                Val::Truth(Norm::any([a, self.value(b, names).truth()]))
            }
            ExprKind::Convert(how, inner) => {
                let value = self.value(inner, names);
                match (how, &value) {
                    (Conversion::Refine | Conversion::FromNever | Conversion::Retag, _) => value,
                    (Conversion::IntToInt | Conversion::IntToFloat, Val::Number(sum))
                        if sum.as_constant().is_some() =>
                    {
                        value
                    }
                    (Conversion::Wrap, _) => Val::Other(format!("some({})", value.text())),
                    _ => self.named(format!("{how:?}({})", value.text()), e.ty),
                }
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                let ty = print::ty(program, e.ty);
                Val::Other(format!("{ty}({})", self.texts(parts, names)))
            }
            ExprKind::Field(of, index) => {
                let value = self.value(of, names).text();
                let name = match self.base(of.ty) {
                    Ty::Struct(id, _) => program.structs[*id].fields[*index as usize]
                        .name
                        .to_string(),
                    _ => index.to_string(),
                };
                self.named(format!("{value}.{name}"), e.ty)
            }
            ExprKind::Variant(tag, parts) => {
                let case = self.case(e.ty, *tag);
                Val::Other(format!("{case}({})", self.texts(parts, names)))
            }
            ExprKind::None => Val::Other("none".into()),
            ExprKind::Some(inner) => {
                Val::Other(format!("some({})", self.value(inner, names).text()))
            }
            ExprKind::List(items) => Val::Other(format!("[{}]", self.texts(items, names))),
            ExprKind::Concat(parts) => Val::Other(format!("text({})", self.texts(parts, names))),
            ExprKind::Call(func, _, args) => {
                let args = args.iter().map(|e| self.value(e, names)).collect();
                self.call(*func, args, e.ty)
            }
            ExprKind::CallTrait {
                of,
                method,
                self_ty,
                values,
                ..
            } => {
                let mut impls = program.impls.iter();
                let found = impls.find(|i| i.of == *of && i.ty == *self_ty);
                let args = values.iter().map(|e| self.value(e, names)).collect();
                match found {
                    Some(found) => self.call(found.methods[*method as usize], args, e.ty),
                    None => self.not_understood(&self.printed(e)),
                }
            }
            ExprKind::Closure(func, captures) => {
                let captures = self.texts(captures, names);
                let hash = key::meaning_of(program, *func);
                Val::Other(format!("func {hash:x}({captures})"))
            }
            ExprKind::CallValue(func, args) => {
                let func = self.value(func, names).text();
                let args = self.texts(args, names);
                self.named(format!("({func})({args})"), e.ty)
            }
            ExprKind::ServiceCell(id, index) => {
                let service = &program.services[*id];
                let name = &service.cells[*index as usize].0;
                self.named(format!("{}.{name}", service.name), e.ty)
            }
            ExprKind::If(cond, then, Some(or_else)) => {
                let cond = self.value(cond, names).truth();
                let then = self.value(then, names);
                let or_else = self.value(or_else, names);
                match (&cond, &then, &or_else) {
                    (Norm::Truth(true), ..) => then,
                    (Norm::Truth(false), ..) => or_else,
                    (_, Val::Truth(a), Val::Truth(b)) => Val::Truth(Norm::any([
                        Norm::all([cond.clone(), a.clone()]),
                        Norm::all([cond.negated(), b.clone()]),
                    ])),
                    _ => {
                        let text = format!("if {cond} {} else {}", then.text(), or_else.text());
                        self.named(format!("({text})"), e.ty)
                    }
                }
            }
            ExprKind::Match(value, arms) => {
                let mut text = format!("(match {}", self.value(value, names).text());
                let before = self.bound;
                for arm in arms {
                    let pattern = self.pattern(&arm.pattern, value.ty, names);
                    let _ = write!(text, ", {pattern}");
                    if let Some(guard) = &arm.guard {
                        let _ = write!(text, " if {}", self.value(guard, names).truth());
                    }
                    let _ = write!(text, " => {}", self.value(&arm.body, names).text());
                    self.bound = before;
                }
                self.named(text + ")", e.ty)
            }
            ExprKind::Is(value, pattern) => {
                let text = self.value(value, names).text();
                let pattern = self.pattern(pattern, value.ty, names);
                Val::Truth(Norm::Fact(format!("{text} is {pattern}")))
            }
            ExprKind::SpecStateIs(of, cell, pattern) => {
                let cell = self.cell_of(*cell);
                let of = self.value(of, names).text();
                let pattern = self.pattern(pattern, cell.ty, names);
                Val::Truth(Norm::Fact(format!("{of}.{} is {pattern}", cell.name)))
            }
            ExprKind::Block(stmts, value) => self.block(stmts, value.as_deref(), names),
            ExprKind::Quantifier(q) => {
                let domain = self.value(&q.domain, names).text();
                let before = self.bound;
                let ty = match self.base(q.domain.ty) {
                    Ty::List(item) | Ty::Set(item) => *item,
                    _ => mosaic_ir::TypeTable::ERROR,
                };
                for name in &q.names {
                    self.name(*name, ty, names);
                }
                let filter = q.filter.as_ref().map(|e| self.value(e, names).truth());
                let mut body = self.value(&q.body, names).truth();
                if let Some(filter) = filter {
                    body = if q.exists {
                        Norm::all([filter, body])
                    } else {
                        Norm::any([filter.negated(), body])
                    };
                }
                self.bound = before;
                for _ in &q.names {
                    body = Norm::Each {
                        exists: q.exists,
                        domain: domain.clone(),
                        body: Box::new(body),
                    };
                }
                Val::Truth(body)
            }
            ExprKind::SpecSelf => Val::Other("self".into()),
            ExprKind::SpecAttr(of, name) => {
                let of = self.value(of, names).text();
                self.named(format!("{of}.{name}"), e.ty)
            }
            ExprKind::SpecCall(of, name, args) => {
                let of = self.value(of, names).text();
                let args = self.texts(args, names);
                self.named(format!("{of}.{name}({args})"), e.ty)
            }
            _ => self.not_understood(&self.printed(e)),
        }
    }

    fn printed(&self, e: &Expr) -> String {
        print::expr(self.program, None, &Default::default(), e)
    }

    /// Gives a local that a quantifier or pattern binds its number.
    fn name(&mut self, local: LocalId, ty: TyId, names: &mut Names) -> String {
        let name = format!("#{}", self.bound);
        self.bound += 1;
        let value = self.named(name.clone(), ty);
        names.insert(local, value);
        name
    }

    fn case(&self, ty: TyId, tag: u32) -> String {
        match self.base(ty) {
            Ty::Enum(id, _) => {
                let of = &self.program.enums[*id];
                format!("{}.{}", of.name, of.cases[tag as usize].name)
            }
            _ => format!("case {tag}"),
        }
    }

    fn pattern(&mut self, pattern: &Pattern, ty: TyId, names: &mut Names) -> String {
        let base = self.base(ty);
        match pattern {
            Pattern::Any => "_".into(),
            Pattern::Bind(PatternVar::Local(local)) => self.name(*local, ty, names),
            Pattern::Bind(PatternVar::Cell(_)) => self.not_understood("a cell").text(),
            Pattern::Const(value) => self.constant(value, ty).text(),
            Pattern::Range(from, to, exclusive) => {
                let (from, to) = (self.constant(from, ty), self.constant(to, ty));
                let dots = if *exclusive { "..<" } else { ".." };
                format!("{}{dots}{}", from.text(), to.text())
            }
            Pattern::Variant(tag, parts) => {
                let case = self.case(ty, *tag);
                let tys: Vec<TyId> = match base {
                    Ty::Enum(id, _) => {
                        let case = &self.program.enums[*id].cases[*tag as usize];
                        case.payload.iter().map(|(_, ty)| *ty).collect()
                    }
                    _ => vec![mosaic_ir::TypeTable::ERROR; parts.len()],
                };
                let parts = parts.iter().zip(tys);
                let parts: Vec<_> = parts.map(|(p, ty)| self.pattern(p, ty, names)).collect();
                format!("{case}({})", parts.join(", "))
            }
            Pattern::None => "none".into(),
            Pattern::Some(inner) => {
                let ty = match base {
                    Ty::Optional(inner) => *inner,
                    _ => mosaic_ir::TypeTable::ERROR,
                };
                format!("some({})", self.pattern(inner, ty, names))
            }
            Pattern::Tuple(parts) => {
                let tys = match base {
                    Ty::Tuple(tys) => tys.clone(),
                    _ => vec![mosaic_ir::TypeTable::ERROR; parts.len()],
                };
                let parts = parts.iter().zip(tys);
                let parts: Vec<_> = parts.map(|(p, ty)| self.pattern(p, ty, names)).collect();
                format!("({})", parts.join(", "))
            }
            Pattern::Or(all) => {
                let all: Vec<_> = all.iter().map(|p| self.pattern(p, ty, names)).collect();
                all.join(" | ")
            }
        }
    }

    /// A body that only names values before its result.
    fn block(&mut self, stmts: &[Stmt], value: Option<&Expr>, names: &mut Names) -> Val {
        for (i, stmt) in stmts.iter().enumerate() {
            match &stmt.kind {
                StmtKind::Let(local, e) => {
                    let value = self.value(e, names);
                    names.insert(*local, value);
                }
                StmtKind::Return(Some(e)) if value.is_none() && i + 1 == stmts.len() => {
                    return self.value(e, names);
                }
                _ => return self.not_understood("a statement"),
            }
        }
        match value {
            Some(value) => self.value(value, names),
            None => self.not_understood("no value"),
        }
    }

    fn call(&mut self, id: FuncId, args: Vec<Val>, ty: TyId) -> Val {
        let func = &self.program.funcs[id];
        let texts: Vec<_> = args.iter().map(Val::text).collect();
        let texts = texts.join(", ");
        let body = match &func.body {
            FuncBody::Expr(body) => body,
            FuncBody::Intrinsic(name) => return self.named(format!("{name}({texts})"), ty),
            _ => {
                let hash = key::meaning_of(self.program, id);
                return self.named(format!("{}:{hash:x}({texts})", func.name), ty);
            }
        };
        let is_inside = self.inside.contains(&Inside::Func(id)) || self.inside.len() >= DEEPEST;
        // Only what is as simple as an expression is replaced. The rest is the same if its code is.
        if !is_inside && !has_steps(body) {
            let mut names: Names = (0u32..).map(LocalId).zip(args).collect();
            let failed = self.failed;
            self.inside.push(Inside::Func(id));
            let value = self.value(body, &mut names);
            self.inside.pop();
            if self.failed == failed {
                return value;
            }
            self.failed = failed;
        }
        let hash = key::meaning_of(self.program, id);
        self.named(format!("{}:{hash:x}({texts})", func.name), ty)
    }

    fn binary(&mut self, op: BinaryOp, a: &Expr, b: &Expr, ty: TyId, names: &mut Names) -> Val {
        use BinaryOp::*;
        let of = a.ty;
        let (a, b) = (self.value(a, names), self.value(b, names));
        if let (Gt | Ge, _) = (op, &a) {
            let op = if op == Gt { Lt } else { Le };
            return self.combined(op, b, a, of, ty);
        }
        self.combined(op, a, b, of, ty)
    }

    fn combined(&mut self, op: BinaryOp, a: Val, b: Val, of: TyId, ty: TyId) -> Val {
        use BinaryOp::*;
        let exact = self.is_exact(of);
        match (op, &a, &b) {
            (Lt | Le, Val::Number(x), Val::Number(y)) => {
                return Val::Truth(compared(x, y, op == Lt, exact));
            }
            (Eq | Ne, _, _) => {
                let mut sides = [a.text(), b.text()];
                sides.sort();
                let same = match (&a, &b) {
                    (Val::Number(x), Val::Number(y)) => x
                        .as_constant()
                        .and_then(|x| Some(Norm::Truth(x == y.as_constant()?))),
                    (Val::Truth(x), Val::Truth(Norm::Truth(value)))
                    | (Val::Truth(Norm::Truth(value)), Val::Truth(x)) => Some(if *value {
                        x.clone()
                    } else {
                        x.clone().negated()
                    }),
                    _ => None,
                };
                let same = same.unwrap_or_else(|| Norm::Fact(sides.join(" == ")));
                return Val::Truth(if op == Eq { same } else { same.negated() });
            }
            (Add | Sub, Val::Number(x), Val::Number(y)) => {
                // Sums of `float` are rounded, so what is added and taken away again leaves something.
                let apart = x.parts.keys().all(|name| !y.parts.contains_key(name));
                if exact || apart {
                    let sign = if op == Add {
                        Rational::ONE
                    } else {
                        -Rational::ONE
                    };
                    return Val::Number(x.clone().add(y, &sign));
                }
            }
            (Mul, Val::Number(x), Val::Number(y)) => {
                for (x, y) in [(x, y), (y, x)] {
                    if let Some(times) = y.as_constant()
                        && (exact || x.as_constant().is_some())
                    {
                        return Val::Number(Sum::default().add(x, times));
                    }
                }
            }
            (Div, Val::Number(x), Val::Number(y)) => {
                if let Some(by) = y.as_constant()
                    && !by.is_zero()
                    && matches!(self.base(of), Ty::Dim(dim) if *dim != Dim::Bytes)
                {
                    return Val::Number(Sum::default().add(x, &by.recip()));
                }
            }
            _ => {}
        }
        self.named(format!("({} {op:?} {})", a.text(), b.text()), ty)
    }
}

/// `x <= y` or `x < y`, with all constants on one side. Numbers that are exact can go from one side to the other.
fn compared(x: &Sum, y: &Sum, strict: bool, exact: bool) -> Norm {
    let limit = &y.constant - &x.constant;
    if x.parts.is_empty() && y.parts.is_empty() {
        let holds = if strict {
            limit.is_positive()
        } else {
            !limit.is_negative()
        };
        return Norm::Truth(holds);
    }
    let (left, right) = if exact {
        let apart = x.clone().add(y, &(-Rational::ONE));
        (apart.half(true), apart.half(false))
    } else {
        let sides = [x, y].map(|sum| Sum {
            constant: Rational::ZERO,
            ..sum.clone()
        });
        (sides[0].text(), sides[1].text())
    };
    Norm::Most(Most {
        left,
        right,
        limit,
        strict,
    })
}

/// Whether code does more than name values and give one.
fn has_steps(e: &Expr) -> bool {
    let ExprKind::Block(stmts, value) = &e.kind else {
        return false;
    };
    let last = stmts.len().saturating_sub(1);
    let is_plain = |(i, stmt): (usize, &Stmt)| match &stmt.kind {
        StmtKind::Let(_, value) => !has_steps(value),
        StmtKind::Return(Some(_)) => value.is_none() && i == last,
        _ => false,
    };
    !stmts.iter().enumerate().all(is_plain)
}
