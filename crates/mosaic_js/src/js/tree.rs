//! A small tree for JavaScript: what the generator makes, and what the runtime's sources are read into.
//!
//! Variables are numbers in a table and not names, so that moving code never changes what a name means. The [printer](super::print) chooses
//! the names.

use mosaic_base::{Span, Symbol};

/// A variable. Its readable name is in [`Vars`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Var(pub u32);

/// The variables of a program.
#[derive(Clone, Debug, Default)]
pub struct Vars {
    names: Vec<Symbol>,
}

impl Vars {
    /// A new variable. Its name is only a wish: another one is used where it would mean something else.
    pub fn add(&mut self, name: Symbol) -> Var {
        self.names.push(name);
        Var(self.names.len() as u32 - 1)
    }

    /// The name that was wished for.
    pub fn name(&self, var: Var) -> Symbol {
        self.names[var.0 as usize]
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

/// An expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// `undefined`
    Undefined,
    /// `null`
    Null,
    /// `true`, `false`
    Bool(bool),
    /// A number.
    Num(f64),
    /// `12n`, as decimal digits.
    Big(Symbol),
    /// `'text'`
    Str(Symbol),
    /// `/x/g`, as it is written.
    Regex(Symbol),
    /// `` `a${b}c` ``: one text more than expressions.
    Template(Box<(Vec<Symbol>, Vec<Expr>)>),
    /// JavaScript that was written by the author of the program.
    Raw(Symbol),
    /// A variable.
    Var(Var),
    /// A name that belongs to the browser.
    Global(Symbol),
    /// `import.meta`, `new.target` and the like aren't needed; `this` is, in what the runtime gives to the browser.
    This,
    /// `[a, , ...b]`
    Array(Vec<Expr>),
    /// Nothing between two commas of an array.
    Hole,
    /// `{ a: 1, ...b }`
    Object(Vec<Prop>),
    /// `(a, b) => …`, `function* () { … }`
    Func(Box<Func>),
    /// `!a`
    Unary(Unary, Box<Expr>),
    /// `a++`, `--a`
    Update {
        /// `++` and not `--`.
        up: bool,
        /// Before the variable: gives the new value.
        prefix: bool,
        /// What is changed.
        of: Box<Expr>,
    },
    /// `a + b`, `a && b`
    Binary(Binary, Box<(Expr, Expr)>),
    /// `a = b`, or with an operation `a += b`.
    Assign(Option<Binary>, Box<(Expr, Expr)>),
    /// `a ? b : c`
    Cond(Box<(Expr, Expr, Expr)>),
    /// `f(a)`
    Call(Box<Call>),
    /// `new F(a)`
    New(Box<Call>),
    /// `a.b`, `a?.b`
    Member(Box<Expr>, Name, bool),
    /// `a[b]`, `a?.[b]`
    Index(Box<(Expr, Expr)>, bool),
    /// `a, b`
    Seq(Vec<Expr>),
    /// `...a`
    Spread(Box<Expr>),
    /// `yield a`
    Yield(Option<Box<Expr>>),
    /// `yield* a`
    YieldAll(Box<Expr>),
    /// `await a`
    Await(Box<Expr>),
}

/// A call.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// What is called.
    pub callee: Expr,
    /// Its arguments.
    pub args: Vec<Expr>,
    /// `f?.()`
    pub optional: bool,
    /// The place in the source, for source maps: where the program is said to stop when this call does it.
    pub at: Span,
}

/// The name of a property.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Name {
    /// As it is written in readable code.
    pub text: Symbol,
    /// It belongs to the program or the runtime, and gets a short name in release builds.
    pub ours: bool,
}

impl Name {
    /// `_x` and `$x` are ours, everything else belongs to the browser.
    pub fn new(text: &str) -> Self {
        let mut chars = text.chars();
        let ours = matches!(chars.next(), Some('_' | '$'))
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        Self {
            text: Symbol::new(text),
            ours,
        }
    }

    /// The case of an enum, a value inside of it, or that of an optional. These never change.
    pub fn is_fixed(&self) -> bool {
        match self.text.as_str() {
            "_tag" | "_v" => true,
            text => {
                let number = text.strip_prefix('_').unwrap_or_default();
                !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
            }
        }
    }

    /// A field or member of the program: `$name`.
    pub fn field(name: &str) -> Self {
        Self {
            text: Symbol::new(&format!("${name}")),
            ours: true,
        }
    }
}

/// A part of an object.
#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    /// `a: 1`
    Named(Name, Expr),
    /// `'a b': 1`, `1: 1`
    Text(Symbol, Expr),
    /// `[a]: 1`
    Computed(Expr, Expr),
    /// `...a`
    Spread(Expr),
    /// `get a() { … }`
    Getter(Name, Func),
}

/// A function.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Func {
    /// How it is written.
    pub kind: FuncKind,
    /// `async`
    pub is_async: bool,
    /// Parameters with defaults.
    pub params: Vec<(Binding, Option<Expr>)>,
    /// `...rest`
    pub rest: Option<Var>,
    /// What it does.
    pub body: Vec<Stmt>,
}

/// How a function is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FuncKind {
    /// `() => …`
    #[default]
    Arrow,
    /// `function* () { … }`
    Generator,
    /// `function () { … }`
    Function,
}

/// What a declaration names.
#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
    /// `a`
    Var(Var),
    /// `[a, , b = 1, ...c]`
    Array(Vec<Option<(Binding, Option<Expr>)>>, Option<Var>),
    /// `{ a: b = 1 }`
    Object(Vec<(Name, Binding, Option<Expr>)>),
}

/// `!`, `-`, …
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Unary {
    Not,
    Neg,
    Plus,
    BitNot,
    Typeof,
    Void,
    Delete,
}

/// Operators with two sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    UShr,
    Eq,
    Ne,
    LooseEq,
    LooseNe,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    InstanceOf,
    And,
    Or,
    /// `??`
    Else,
}

/// A statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    /// What it does.
    pub kind: StmtKind,
    /// The place in the source, for source maps.
    pub at: Span,
}

/// The kinds of [`Stmt`].
#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `a;`
    Expr(Expr),
    /// `const a = 1, b = 2;`
    Let(Let, Vec<(Binding, Option<Expr>)>),
    /// `return a;`
    Return(Option<Expr>),
    /// `throw a;`
    Throw(Expr),
    /// `if (a) b else c`
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    /// `{ … }`
    Block(Vec<Stmt>),
    /// `for (a; b; c) d`
    For(Box<For>),
    /// `for (const a of b) c`, or `in`
    ForOf(Box<ForOf>),
    /// `while (a) b`
    While(Expr, Vec<Stmt>),
    /// `do a while (b)`
    DoWhile(Vec<Stmt>, Expr),
    /// `break a;`
    Break(Option<Var>),
    /// `continue a;`
    Continue(Option<Var>),
    /// `a: …`. Labels are variables of their own.
    Label(Var, Box<Stmt>),
    /// `try { … } catch (e) { … } finally { … }`
    Try(Box<Try>),
}

/// How a variable is declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Let {
    /// `const`
    Const,
    /// `let`
    Let,
}

/// `for (a; b; c) d`
#[derive(Clone, Debug, PartialEq)]
pub struct For {
    /// A declaration or expression.
    pub first: Option<Stmt>,
    /// As long as this holds.
    pub test: Option<Expr>,
    /// After each round.
    pub next: Option<Expr>,
    /// What is repeated.
    pub body: Vec<Stmt>,
}

/// `for (const a of b) c`
#[derive(Clone, Debug, PartialEq)]
pub struct ForOf {
    /// How it is declared.
    pub kind: Let,
    /// What each item is called.
    pub item: Binding,
    /// What is gone through.
    pub items: Expr,
    /// `in` instead of `of`.
    pub keys: bool,
    /// `for await`
    pub waits: bool,
    /// What is repeated.
    pub body: Vec<Stmt>,
}

/// `try { … } catch (e) { … } finally { … }`
#[derive(Clone, Debug, PartialEq)]
pub struct Try {
    /// What may fail.
    pub body: Vec<Stmt>,
    /// What is done then, with the name of the exception.
    pub catch: Option<(Option<Binding>, Vec<Stmt>)>,
    /// What is always done.
    pub finally: Option<Vec<Stmt>>,
}

/// Something at the top of a program: a variable that never changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Its variable.
    pub var: Var,
    /// Its value.
    pub value: Expr,
    /// Where it comes from.
    pub at: Span,
    /// The value has no effects, so it can be left out when nobody needs it, and may stand anywhere before its first use.
    pub pure: bool,
}

impl Expr {
    /// A text.
    pub fn str(text: &str) -> Self {
        Self::Str(Symbol::new(text))
    }

    /// A name of the browser.
    pub fn global(name: &str) -> Self {
        Self::Global(Symbol::new(name))
    }

    /// A whole number.
    pub fn int(value: i64) -> Self {
        Self::Num(value as f64)
    }

    /// `f(…)`
    pub fn call(callee: Self, args: Vec<Self>, at: Span) -> Self {
        Self::Call(Box::new(Call {
            callee,
            args,
            optional: false,
            at,
        }))
    }

    /// `a.name(…)`, with a name of the browser.
    pub fn method(of: Self, name: &str, args: Vec<Self>) -> Self {
        Self::call(of.member(name), args, Span::default())
    }

    /// `a.name`
    #[must_use]
    pub fn member(self, name: &str) -> Self {
        Self::Member(Box::new(self), Name::new(name), false)
    }

    /// `a.$name` or `a._name`
    #[must_use]
    pub fn named(self, name: Name) -> Self {
        Self::Member(Box::new(self), name, false)
    }

    /// `a[b]`
    #[must_use]
    pub fn index(self, index: Self) -> Self {
        Self::Index(Box::new((self, index)), false)
    }

    /// `a op b`
    pub fn binary(op: Binary, a: Self, b: Self) -> Self {
        Self::Binary(op, Box::new((a, b)))
    }

    /// `!a`, or the opposite comparison.
    #[must_use]
    pub fn negated(self) -> Self {
        match self {
            Self::Bool(b) => Self::Bool(!b),
            Self::Binary(op, sides) if op.opposite().is_some() => {
                Self::Binary(op.opposite().expect("it was looked at"), sides)
            }
            Self::Unary(Unary::Not, a) if a.is_bool() => *a,
            other => Self::Unary(Unary::Not, Box::new(other)),
        }
    }

    /// `a = b`
    pub fn assign(to: Self, value: Self) -> Self {
        Self::Assign(None, Box::new((to, value)))
    }

    /// `a ? b : c`. For `a !== undefined ? a : b`, this is `a ?? b`: no value of a program is `null`.
    pub fn cond(test: Self, then: Self, or_else: Self) -> Self {
        let is_same = |value: &Self| {
            matches!(&test, Self::Binary(Binary::Ne, sides)
                if sides.1 == Self::Undefined && sides.0 == *value && value.is_place())
        };
        if is_same(&then) {
            return if or_else == Self::Undefined {
                then
            } else {
                Self::binary(Binary::Else, then, or_else)
            };
        }
        Self::Cond(Box::new((test, then, or_else)))
    }

    /// Whether evaluating it twice gives the same and does nothing: a variable, or a property of one.
    pub fn is_place(&self) -> bool {
        match self {
            Self::Var(_) => true,
            Self::Member(of, _, false) => of.is_place(),
            Self::Index(sides, false) => sides.0.is_place() && sides.1.is_place(),
            _ => false,
        }
    }

    /// `a, b`; just `a` when it is alone.
    pub fn seq(mut parts: Vec<Self>) -> Self {
        if parts.len() == 1 {
            parts.pop().expect("one")
        } else {
            Self::Seq(parts)
        }
    }

    /// Whether the value is `true` or `false` and nothing else.
    pub fn is_bool(&self) -> bool {
        match self {
            Self::Bool(_) | Self::Unary(Unary::Not | Unary::Delete, _) => true,
            Self::Binary(op, sides) => {
                op.compares()
                    || matches!(op, Binary::And | Binary::Or)
                        && sides.0.is_bool()
                        && sides.1.is_bool()
            }
            Self::Cond(parts) => parts.1.is_bool() && parts.2.is_bool(),
            _ => false,
        }
    }
}

impl From<Var> for Expr {
    fn from(var: Var) -> Self {
        Self::Var(var)
    }
}

impl Binary {
    /// The result is `true` or `false`.
    pub const fn compares(self) -> bool {
        matches!(
            self,
            Self::Eq
                | Self::Ne
                | Self::LooseEq
                | Self::LooseNe
                | Self::Lt
                | Self::Le
                | Self::Gt
                | Self::Ge
                | Self::In
                | Self::InstanceOf
        )
    }

    /// What `!(a op b)` is. Only for equality: with NaN, `!(a < b)` isn't `a >= b`.
    pub const fn opposite(self) -> Option<Self> {
        Some(match self {
            Self::Eq => Self::Ne,
            Self::Ne => Self::Eq,
            Self::LooseEq => Self::LooseNe,
            Self::LooseNe => Self::LooseEq,
            _ => return None,
        })
    }

    /// Doesn't always run its right side.
    pub const fn is_short(self) -> bool {
        matches!(self, Self::And | Self::Or | Self::Else)
    }
}

impl Stmt {
    /// A statement without a place.
    pub fn new(kind: StmtKind) -> Self {
        Self {
            kind,
            at: Span::default(),
        }
    }

    /// `a;`
    pub fn expr(e: Expr) -> Self {
        Self::new(StmtKind::Expr(e))
    }

    /// `const a = …;`
    pub fn constant(var: Var, value: Expr) -> Self {
        Self::new(StmtKind::Let(
            Let::Const,
            vec![(Binding::Var(var), Some(value))],
        ))
    }

    /// `let a = …;`
    pub fn variable(var: Var, value: Option<Expr>) -> Self {
        Self::new(StmtKind::Let(Let::Let, vec![(Binding::Var(var), value)]))
    }
}

impl Func {
    /// An arrow function with plain parameters.
    pub fn arrow(params: Vec<Var>, body: Vec<Stmt>) -> Self {
        let params = params.into_iter().map(|p| (Binding::Var(p), None));
        Self {
            params: params.collect(),
            body,
            ..Self::default()
        }
    }

    /// `(…) => value`
    pub fn giving(params: Vec<Var>, value: Expr) -> Self {
        Self::arrow(params, vec![Stmt::new(StmtKind::Return(Some(value)))])
    }
}

impl From<Func> for Expr {
    fn from(func: Func) -> Self {
        Self::Func(Box::new(func))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_small() {
        assert!(size_of::<Expr>() <= 32, "{}", size_of::<Expr>());
    }
}
