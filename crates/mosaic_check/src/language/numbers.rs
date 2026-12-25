//! Numbers in texts, and which form of a text goes with them.
//!
//! The rules of a language ask about the digits that are shown. "1.0 stars" isn't "1 star", and Danish has "0,5 stjerne". So there is a
//! function for each language, or for several with the same rules, which takes a number and gives the form of a text about it. It asks only
//! what isn't known already: with one digit after the point, English always has `other`, and there is no function at all.

use mosaic_base::{BitSet, FileId, Idx, IndexVec, Span, Symbol};
use mosaic_ir::builder::{binary, block, eq, float, if_else, int, make, mul, stmt, sub, unary};
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, IntTy, Local, LocalId,
    Stmt, StmtKind, Ty, TyId, TypeTable, UnaryOp,
};
use mosaic_locale::Form;
use mosaic_locale::compile::{self, Operand, Relation, Rule, Short};

use crate::hash::Map;

/// How a number is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Shown {
    /// All digits of a whole number, with or without marks between the thousands.
    Whole,
    /// With this many digits after the point.
    Digits(u32),
    /// Short: `1.2M`.
    Short,
}

/// The number whose text an expression is.
pub(super) fn number_in<'e>(
    types: &TypeTable,
    name: impl Fn(FuncId) -> Symbol,
    text: &'e Expr,
) -> Option<(&'e Expr, Shown)> {
    match &text.kind {
        ExprKind::Convert(Conversion::ToString, number) => {
            let is_int = matches!(types.get(number.ty), Ty::Int(_));
            is_int.then_some((number, Shown::Whole))
        }
        ExprKind::Call(id, _, values) => {
            let shown = match name(*id).as_str() {
                "int.text" | "int64.text" => Shown::Whole,
                "int.compact" | "int64.compact" | "float.compact" => Shown::Short,
                "float.text" | "float.fixed" => Shown::Digits(digits(values.get(1)?)?),
                _ => return None,
            };
            Some((values.first()?, shown))
        }
        _ => None,
    }
}

/// The number that [`number_in`] has found.
pub(super) fn number_mut(text: &mut Expr) -> Option<&mut Expr> {
    match &mut text.kind {
        ExprKind::Convert(_, number) => Some(number),
        ExprKind::Call(_, _, values) => values.first_mut(),
        _ => None,
    }
}

/// A number of digits that is known: `2`, or `2` as an `int?`.
fn digits(value: &Expr) -> Option<u32> {
    match &value.kind {
        ExprKind::Some(value) | ExprKind::Convert(Conversion::Wrap, value) => digits(value),
        ExprKind::Const(Const::Int(digits)) => u32::try_from(*digits).ok().filter(|d| *d <= 6),
        _ => None,
    }
}

/// What is known about something while the program is built.
#[derive(Clone, Debug)]
pub(super) enum Known<T> {
    /// It is always this.
    Is(T),
    /// This code tells.
    Code(Expr),
}

type Cond = Known<bool>;

impl Cond {
    fn and(self, other: Cond) -> Cond {
        match (self, other) {
            (Known::Is(false), _) | (_, Known::Is(false)) => Known::Is(false),
            (Known::Is(true), other) | (other, Known::Is(true)) => other,
            (Known::Code(a), Known::Code(b)) => Known::Code(make(
                ExprKind::And(Box::new(a), Box::new(b)),
                TypeTable::BOOL,
            )),
        }
    }

    fn or(self, other: Cond) -> Cond {
        match (self, other) {
            (Known::Is(true), _) | (_, Known::Is(true)) => Known::Is(true),
            (Known::Is(false), other) | (other, Known::Is(false)) => other,
            (Known::Code(a), Known::Code(b)) => Known::Code(make(
                ExprKind::Or(Box::new(a), Box::new(b)),
                TypeTable::BOOL,
            )),
        }
    }

    fn not(self) -> Cond {
        match self {
            Known::Is(is) => Known::Is(!is),
            Known::Code(e) => Known::Code(unary(UnaryOp::Not, e)),
        }
    }
}

/// A number that a rule asks about.
#[derive(Clone)]
enum Value {
    Is(u64),
    Code {
        value: Expr,
        /// It can be divided by this,
        unit: u64,
        /// and is at least this.
        least: u64,
    },
}

impl Value {
    fn code(value: Expr) -> Value {
        Value::Code {
            value,
            unit: 1,
            least: 0,
        }
    }

    /// Whether it is in one of the ranges, or the rest of its division is.
    fn is_in(&self, modulo: Option<u64>, ranges: &[(u64, u64)]) -> Cond {
        let has = |value: u64| {
            let is = |(low, high): &(u64, u64)| (*low..=*high).contains(&value);
            Known::Is(ranges.iter().any(is))
        };
        let (value, unit, least) = match self {
            Value::Is(value) => return has(modulo.map_or(*value, |by| value % by)),
            Value::Code { value, unit, least } => (value, *unit, *least),
        };
        let number = |number: u64| number_of(value.ty, number);
        let value = match modulo {
            Some(by) if unit % by == 0 => return has(0),
            Some(by) => binary(BinaryOp::Rem, value.clone(), number(by)),
            None if ranges.iter().all(|(_, high)| *high < least) => return Known::Is(false),
            None => value.clone(),
        };
        let within = |(low, high): &(u64, u64)| {
            let at_most = || binary(BinaryOp::Le, value.clone(), number(*high));
            match (low, high) {
                _ if low == high => Known::Code(eq(value.clone(), number(*low))),
                (0, _) => Known::Code(at_most()),
                _ => {
                    let from = binary(BinaryOp::Ge, value.clone(), number(*low));
                    Known::Code(from).and(Known::Code(at_most()))
                }
            }
        };
        ranges
            .iter()
            .map(within)
            .reduce(Cond::or)
            .unwrap_or(Known::Is(false))
    }
}

fn number_of(ty: TyId, number: u64) -> Expr {
    let number = if ty == TypeTable::FLOAT {
        Const::Float(number as f64)
    } else {
        Const::Int(number.into())
    };
    make(ExprKind::Const(number), ty)
}

/// The digits of a number as they are shown.
#[derive(Clone)]
struct Operands {
    whole: Value,
    /// How many there are after the point.
    shown: Value,
    fraction: Value,
    /// The same without zeros at the end.
    needed: Value,
    fraction_needed: Value,
    power: u64,
}

impl Operands {
    fn whole(whole: Value, power: u64) -> Operands {
        let none = Value::Is(0);
        Operands {
            whole,
            shown: none.clone(),
            fraction: none.clone(),
            needed: none.clone(),
            fraction_needed: none,
            power,
        }
    }

    fn relation(&self, relation: &Relation) -> Cond {
        let is_in = |value: &Value| value.is_in(relation.modulo, &relation.ranges);
        let found = match relation.operand {
            Operand::Number => {
                let is_whole = self.fraction.is_in(None, &[(0, 0)]);
                is_whole.and(is_in(&self.whole))
            }
            Operand::Whole => is_in(&self.whole),
            Operand::Shown => is_in(&self.shown),
            Operand::Needed => is_in(&self.needed),
            Operand::Fraction => is_in(&self.fraction),
            Operand::FractionNeeded => is_in(&self.fraction_needed),
            Operand::Power => is_in(&Value::Is(self.power)),
        };
        if relation.is { found } else { found.not() }
    }

    /// The form by some rules.
    fn form(&self, rules: &[Rule]) -> Known<Form> {
        let mut arms: Vec<(Expr, Form)> = Vec::new();
        let mut last = Form::Other;
        for rule in rules {
            let all = |all: &Vec<Relation>| {
                let all = all.iter().map(|one| self.relation(one));
                all.reduce(Cond::and).unwrap_or(Known::Is(true))
            };
            let taken = rule.any.iter().map(all).reduce(Cond::or);
            match taken.unwrap_or(Known::Is(false)) {
                Known::Is(false) => {}
                Known::Is(true) => {
                    last = rule.form;
                    break;
                }
                Known::Code(taken) => arms.push((taken, rule.form)),
            }
        }
        while arms.last().is_some_and(|(_, form)| *form == last) {
            arms.pop();
        }
        if arms.is_empty() {
            return Known::Is(last);
        }
        let arms = arms.into_iter().rev();
        Known::Code(arms.fold(code(last), |or_else, (taken, form)| {
            if_else(taken, code(form), or_else)
        }))
    }
}

/// A form as a number in the program.
pub(super) fn code(form: Form) -> Expr {
    int(form as i32)
}

/// Functions that a program gets.
pub(super) struct Made {
    /// The id of the first one.
    pub first: usize,
    pub funcs: Vec<Func>,
}

impl Made {
    pub fn push(&mut self, func: Func) -> FuncId {
        self.funcs.push(func);
        FuncId::new(self.first + self.funcs.len() - 1)
    }
}

/// Functions of the standard library, by their names.
#[derive(Default)]
pub(super) struct Library(Map<&'static str, FuncId>);

impl Library {
    pub fn add(&mut self, name: &str, id: FuncId) {
        const NAMES: [&str; 4] = [
            "float.abs",
            "float.rounded",
            "float.floored",
            "string.slice",
        ];
        if let Some(name) = NAMES.iter().find(|own| **own == name) {
            self.0.entry(name).or_insert(id);
        }
    }

    pub fn call(&self, name: &str, values: Vec<Expr>, ret: TyId) -> Expr {
        // The library isn't there in some tests of the compiler, and neither are programs with languages.
        self.0.get(name).map_or(make(ExprKind::Error, ret), |id| {
            make(ExprKind::Call(*id, Vec::new(), values), ret)
        })
    }

    fn float(&self, name: &str, value: Expr) -> Expr {
        self.call(name, vec![value], TypeTable::FLOAT)
    }

    /// Exactly the digits that are shown.
    pub fn rounded(&self, value: Expr, digits: u32) -> Expr {
        let digits = int(digits as i32);
        self.call("float.rounded", vec![value, digits], TypeTable::FLOAT)
    }
}

/// What the same function can be used for.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    rules: String,
    short: Vec<(u32, u32)>,
    shown: Shown,
    ty: TyId,
    is_whole: bool,
}

/// The functions that a program has got.
#[derive(Default)]
pub(super) struct Plural {
    made: Map<Key, Known<Form>>,
}

impl Plural {
    /// The form of a text about a number, in a language.
    pub fn form(
        &mut self,
        types: &TypeTable,
        library: &Library,
        funcs: &mut Made,
        language: &str,
        (number, shown): (Expr, Shown),
    ) -> Known<Form> {
        let is_whole = matches!(types.get(number.ty), Ty::Int(_));
        let number = prepared(types, number, shown);
        let rules = compile::forms(language);
        let steps = match shown {
            Shown::Short => compile::short(language),
            _ => Vec::new(),
        };
        let key = Key {
            rules: format!("{rules:?}"),
            short: steps.iter().map(|step| (step.power, step.digits)).collect(),
            shown,
            ty: number.ty,
            is_whole,
        };
        if !self.made.contains_key(&key) {
            let mut making = Making {
                library,
                locals: vec![number.ty],
                stmts: Vec::new(),
            };
            let form = match shown {
                Shown::Whole => making.whole(&rules),
                Shown::Digits(digits) => making.digits(&rules, digits),
                Shown::Short => making.short(&rules, &steps, is_whole),
            };
            let form = match form {
                Known::Is(form) => Known::Is(form),
                Known::Code(value) => {
                    let id = funcs.push(making.func(value));
                    // Its argument comes with each call.
                    Known::Code(make(
                        ExprKind::Call(id, Vec::new(), Vec::new()),
                        TypeTable::INT,
                    ))
                }
            };
            self.made.insert(key.clone(), form);
        }
        match &self.made[&key] {
            Known::Is(form) => Known::Is(*form),
            Known::Code(call) => {
                let mut call = call.clone();
                if let ExprKind::Call(_, _, values) = &mut call.kind {
                    values.push(number);
                }
                Known::Code(call)
            }
        }
    }
}

/// Fewer types, so that fewer functions are needed.
fn prepared(types: &TypeTable, number: Expr, shown: Shown) -> Expr {
    let to =
        |conversion, ty, number: Expr| make(ExprKind::Convert(conversion, Box::new(number)), ty);
    let is_int = matches!(types.get(number.ty), Ty::Int(_));
    match types.get(number.ty) {
        _ if shown == Shown::Short && is_int => {
            to(Conversion::IntToFloat, TypeTable::FLOAT, number)
        }
        Ty::Int(IntTy::I8 | IntTy::I16 | IntTy::U8 | IntTy::U16) => {
            to(Conversion::IntToInt, TypeTable::INT, number)
        }
        Ty::Float32 => to(Conversion::FloatToFloat, TypeTable::FLOAT, number),
        _ => number,
    }
}

/// A function that is being made. Its parameter is the number.
struct Making<'l> {
    library: &'l Library,
    locals: Vec<TyId>,
    stmts: Vec<Stmt>,
}

impl Making<'_> {
    fn number(&self) -> Expr {
        make(ExprKind::Local(LocalId(0)), self.locals[0])
    }

    fn name(&mut self, value: Expr) -> Expr {
        let local = LocalId(self.locals.len() as u32);
        let ty = value.ty;
        self.locals.push(ty);
        self.stmts.push(stmt(StmtKind::Let(local, value)));
        make(ExprKind::Local(local), ty)
    }

    fn func(self, value: Expr) -> Func {
        let locals = self.locals.into_iter().map(|ty| Local {
            name: Symbol::EMPTY,
            ty,
            mutable: false,
            span: Span::default(),
        });
        let body = if self.stmts.is_empty() {
            value
        } else {
            block(self.stmts, value)
        };
        made("plural_form", locals.collect(), body)
    }

    fn whole(&mut self, rules: &[Rule]) -> Known<Form> {
        let number = self.number();
        let ty = number.ty;
        // The smallest number has no positive one. A large one has other digits in front, which no rule asks about.
        let limit = |n: i128| make(ExprKind::Const(Const::Int(n)), ty);
        let large = sub(
            limit(1_000_000_000),
            binary(BinaryOp::Rem, number.clone(), limit(1_000_000)),
        );
        let positive = if_else(
            binary(BinaryOp::Gt, number.clone(), limit(-1_000_000_000)),
            unary(UnaryOp::Neg, number.clone()),
            large,
        );
        let is_negative = binary(BinaryOp::Lt, number.clone(), limit(0));
        let whole = self.name(if_else(is_negative, positive, number));
        Operands::whole(Value::code(whole), 0).form(rules)
    }

    /// The digits of a positive number with a certain number of digits after the point.
    fn parts(&mut self, number: Expr, digits: u32) -> Operands {
        if digits == 0 {
            return Operands::whole(Value::code(number), 0);
        }
        let all = 10_u64.pow(digits);
        let whole = self.name(self.library.float("float.floored", number.clone()));
        let after = mul(sub(number, whole.clone()), float(all as f64));
        let fraction = self.name(self.library.rounded(after, 0));
        // Without zeros at the end: `50` is `5`, and one digit.
        let (mut needed, mut count) = (fraction.clone(), int(digits as i32));
        for zeros in 1..=digits {
            let by = || number_of(TypeTable::FLOAT, 10_u64.pow(zeros));
            let rest = binary(BinaryOp::Rem, fraction.clone(), by());
            let has_zeros = eq(rest, number_of(TypeTable::FLOAT, 0));
            let shorter = binary(BinaryOp::Div, fraction.clone(), by());
            needed = if_else(has_zeros.clone(), shorter, needed);
            count = if_else(has_zeros, int((digits - zeros) as i32), count);
        }
        Operands {
            whole: Value::code(whole),
            shown: Value::Is(digits.into()),
            fraction: Value::code(fraction),
            needed: Value::code(count),
            fraction_needed: Value::code(needed),
            power: 0,
        }
    }

    fn digits(&mut self, rules: &[Rule], digits: u32) -> Known<Form> {
        let rounded = self.library.rounded(self.number(), digits);
        let number = self.library.float("float.abs", rounded);
        let number = self.name(number);
        self.parts(number, digits).form(rules)
    }

    /// Short numbers are rounded to two digits, or to those before the point.
    fn short(&mut self, rules: &[Rule], steps: &[Short], is_whole: bool) -> Known<Form> {
        let mut number = self.library.float("float.abs", self.number());
        if !is_whole {
            // The library shows no more than three digits, and rounds again from there.
            number = self.library.rounded(number, 3);
        }
        let number = self.name(number);
        let mut found = Known::Is(Form::Other);
        for (magnitude, step) in steps.iter().enumerate().skip(3).rev() {
            let least = 10_u64.pow(magnitude as u32);
            // What the last digit stands for: 100 in `1.2K`.
            let unit = 10_u64.pow(step.power - step.digits.min(step.power));
            let short = binary(BinaryOp::Div, number.clone(), float(unit as f64));
            let value = mul(self.library.rounded(short, 0), float(unit as f64));
            let whole = Value::Code { value, unit, least };
            let form = Operands::whole(whole, step.power.into()).form(rules);
            found = if magnitude + 1 == steps.len() {
                form
            } else {
                // Rounding can make a digit more: 999,999 is a million.
                let limit = (least * 10) as f64 - unit as f64 / 2.0;
                below(&number, limit, form, found)
            };
        }
        let small = if is_whole {
            Operands::whole(Value::code(number.clone()), 0).form(rules)
        } else {
            self.below_a_thousand(&number, rules)
        };
        below(&number, 999.5, small, found)
    }

    /// Under a thousand all digits are shown that there are, up to two in all or those before the point.
    fn below_a_thousand(&mut self, number: &Expr, rules: &[Rule]) -> Known<Form> {
        let rounded = |digits| self.library.rounded(number.clone(), digits);
        let limit = |limit| binary(BinaryOp::Lt, number.clone(), float(limit));
        let shown = if_else(
            limit(0.995),
            rounded(2),
            if_else(limit(9.95), rounded(1), rounded(0)),
        );
        let shown = self.name(shown);
        let parts = self.parts(shown, 2);
        let short = Operands {
            shown: parts.needed.clone(),
            fraction: parts.fraction_needed.clone(),
            ..parts
        };
        short.form(rules)
    }
}

/// The form of a number that is below a limit, and that of others.
fn below(number: &Expr, limit: f64, form: Known<Form>, or_else: Known<Form>) -> Known<Form> {
    let value = |form| match form {
        Known::Is(form) => code(form),
        Known::Code(form) => form,
    };
    match (form, or_else) {
        (Known::Is(a), Known::Is(b)) if a == b => Known::Is(a),
        (form, or_else) => {
            let is_below = binary(BinaryOp::Lt, number.clone(), float(limit));
            Known::Code(if_else(is_below, value(form), value(or_else)))
        }
    }
}

/// A function with only parameters that are numbers or texts, of which the first is given.
pub(super) fn made(name: &str, locals: IndexVec<LocalId, Local>, body: Expr) -> Func {
    Func {
        name: Symbol::new(name),
        span: Span::new(FileId(0), 0, 0),
        owner: None,
        generics: Vec::new(),
        locals,
        captures: 0,
        params: 1,
        defaults: Vec::new(),
        inout_self: false,
        ret: body.ty,
        is_async: false,
        body: FuncBody::Expr(body),
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: true,
    }
}
