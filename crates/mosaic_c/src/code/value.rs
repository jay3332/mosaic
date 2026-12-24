//! Expressions in C that are not written into a statement yet.
//!
//! While the parts of an expression are translated, each is a [`Val`]: its text, who owns the value, and its [`Fx`]. Two values can stand in one C
//! expression when the order in which C evaluates them can't be noticed. That is what [`Fx::conflicts`] decides.

/// How tightly the outermost operator of a C expression binds.
pub mod prec {
    /// `a ? b : c`
    pub const COND: u8 = 3;
    /// `||`
    pub const OR: u8 = 4;
    /// `&&`
    pub const AND: u8 = 5;
    /// `|`, `^` and `&`. Operands get parentheses unless they are single things.
    pub const BITS: u8 = 6;
    /// `==` and `!=`
    pub const EQUAL: u8 = 9;
    /// `<` and others
    pub const LESS: u8 = 10;
    /// `<<`
    pub const SHIFT: u8 = 11;
    /// `+`
    pub const ADD: u8 = 12;
    /// `*`
    pub const MUL: u8 = 13;
    /// `-a`, `*a`, `&a`, `(T)a`
    pub const UNARY: u8 = 14;
    /// Names, calls, `a.b`
    pub const ONE: u8 = 15;
}

/// Who ends an owner of the value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own {
    /// Nobody: nothing in it is counted.
    Plain,
    /// Nobody: it is counted, but everything in it is static.
    Static,
    /// Somebody else, who keeps it at least until the statement ends if nothing changes the place.
    Lent,
    /// Whoever gets this value.
    Given,
    /// A slot, and this is the last use of what is in it, so it can be taken from there.
    Slot(usize),
}

/// How an expression can stop the program.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stops {
    /// It can't.
    #[default]
    No,
    /// With one code and message, at one line.
    One(&'static str, u32),
    /// In several ways.
    Any,
}

/// What evaluating an expression does and depends on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Fx {
    /// How it can stop.
    pub stops: Stops,
    /// Something happens that is seen outside of the program.
    pub acts: bool,
    /// Reads cells and other things that calls may change.
    pub sees: bool,
    /// Changes such things.
    pub changes: bool,
    /// Locals that it reads: one bit for each, and the same bit for every 64th.
    pub reads: u64,
    /// Locals that it changes.
    pub writes: u64,
}

impl Fx {
    /// Nothing to think about.
    pub const NONE: Self = Self { stops: Stops::No, acts: false, sees: false, changes: false, reads: 0, writes: 0 };

    /// Can stop with this code.
    pub const fn stop(code: &'static str, line: u32) -> Self {
        Self { stops: Stops::One(code, line), ..Self::NONE }
    }

    /// Both, one after the other.
    pub fn and(self, other: Self) -> Self {
        let stops = match (self.stops, other.stops) {
            (Stops::No, stops) | (stops, Stops::No) => stops,
            (a, b) if a == b => a,
            _ => Stops::Any,
        };
        Self {
            stops,
            acts: self.acts || other.acts,
            sees: self.sees || other.sees,
            changes: self.changes || other.changes,
            reads: self.reads | other.reads,
            writes: self.writes | other.writes,
        }
    }

    /// Whether something happens when it is evaluated.
    pub fn is_active(self) -> bool {
        self.stops != Stops::No || self.acts || self.changes || self.writes != 0
    }

    /// Whether it makes a difference in which order this and `later` are evaluated.
    pub fn conflicts(self, later: Self) -> bool {
        let stops = |fx: Self| fx.stops != Stops::No;
        let happens = |fx: Self| fx.acts || fx.changes;
        let differently = stops(self) && stops(later) && self.stops.and(later.stops) == Stops::Any;
        differently
            || (happens(self) && (stops(later) || happens(later)))
            || (stops(self) && happens(later))
            || self.moves(later)
            || later.moves(self)
            || self.writes & later.writes != 0
    }

    /// Whether this changes something that `other` reads.
    pub fn moves(self, other: Self) -> bool {
        self.writes & other.reads != 0 || (self.changes && other.sees)
    }
}

impl Stops {
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::No, stops) | (stops, Self::No) => stops,
            (a, b) if a == b => a,
            _ => Self::Any,
        }
    }
}

/// A C expression that is still to be written.
#[derive(Clone, Debug)]
pub struct Val {
    /// The text.
    pub text: String,
    /// How tightly it binds: one of [`prec`].
    pub prec: u8,
    /// Who owns it.
    pub own: Own,
    /// It stands for a place in memory, so its address can be taken.
    pub is_place: bool,
    /// What evaluating it does.
    pub fx: Fx,
    /// For an optional: a pointer to the value, or null. Asking that is better than making the optional.
    pub pointer: Option<String>,
}

impl Val {
    /// A plain value.
    pub fn new(text: impl Into<String>, prec: u8, fx: Fx) -> Self {
        Self { text: text.into(), prec, own: Own::Plain, is_place: false, fx, pointer: None }
    }
    /// A name, a call or something else that needs no parentheses.
    pub fn one(text: impl Into<String>, fx: Fx) -> Self {
        Self::new(text, prec::ONE, fx)
    }
    /// A value that whoever gets it owns.
    pub fn given(text: impl Into<String>, fx: Fx) -> Self {
        Self { own: Own::Given, ..Self::one(text, fx) }
    }
    /// A place in memory, given as text such as `x`, `*x` or `x->name`.
    pub fn place(text: impl Into<String>, own: Own, fx: Fx) -> Self {
        let text = text.into();
        let prec = if text.starts_with('*') { prec::UNARY } else { prec::ONE };
        Self { text, prec, own, is_place: true, fx, pointer: None }
    }
    /// A constant that has no address of its own.
    pub fn constant(text: impl Into<String>, own: Own) -> Self {
        let text = text.into();
        let prec = if text.starts_with('-') { prec::UNARY } else { prec::ONE };
        Self { text, prec, own, is_place: false, fx: Fx::NONE, pointer: None }
    }
    /// The same with another owner.
    pub fn owned_by(self, own: Own) -> Self {
        Self { own, ..self }
    }
    /// The text as an operand of an operator that needs at least this.
    pub fn at(&self, least: u8) -> String {
        if self.prec < least { format!("({})", self.text) } else { self.text.clone() }
    }
    /// `x.name` or `x->name`: a part of this one.
    pub fn member(&self, name: &str) -> String {
        member(&self.text, name)
    }
    /// Whether nothing that happens can change what it gives.
    pub fn is_fixed(&self) -> bool {
        self.fx == Fx::NONE
    }
}

/// `x.name`, and `x->name` when the place is `*x`.
pub fn member(place: &str, name: &str) -> String {
    match place.strip_prefix('*') {
        Some(pointer) => format!("{pointer}->{name}"),
        None => format!("{place}.{name}"),
    }
}

/// A number with one bit for a local.
pub fn bit(local: mosaic_ir::LocalId) -> u64 {
    1 << (local.0 % 64)
}
