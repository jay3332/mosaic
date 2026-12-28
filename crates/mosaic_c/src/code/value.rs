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
    /// Leaves out a check, because one that comes before has shown that it can't fail. What can stop before it has to do so first.
    pub relies: bool,
    /// Locals that it reads: one bit for each, and the same bit for every 64th.
    pub reads: u64,
    /// Locals that it changes.
    pub writes: u64,
}

impl Fx {
    /// Nothing to think about.
    pub const NONE: Self = Self {
        stops: Stops::No,
        acts: false,
        sees: false,
        changes: false,
        relies: false,
        reads: 0,
        writes: 0,
    };

    /// Is only right after the checks before it.
    pub const RELIES: Self = Self {
        relies: true,
        ..Self::NONE
    };

    /// Can stop with this code.
    pub const fn stop(code: &'static str, line: u32) -> Self {
        Self {
            stops: Stops::One(code, line),
            ..Self::NONE
        }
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
            relies: self.relies || other.relies,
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
            || (stops(self) && (happens(later) || later.relies))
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
        Self {
            text: text.into(),
            prec,
            own: Own::Plain,
            is_place: false,
            fx,
            pointer: None,
        }
    }
    /// A name, a call or something else that needs no parentheses.
    pub fn one(text: impl Into<String>, fx: Fx) -> Self {
        Self::new(text, prec::ONE, fx)
    }
    /// A value that whoever gets it owns.
    pub fn given(text: impl Into<String>, fx: Fx) -> Self {
        Self {
            own: Own::Given,
            ..Self::one(text, fx)
        }
    }
    /// A place in memory, given as text such as `x`, `*x` or `x->name`.
    pub fn place(text: impl Into<String>, own: Own, fx: Fx) -> Self {
        let text = text.into();
        let prec = if text.starts_with('*') {
            prec::UNARY
        } else {
            prec::ONE
        };
        Self {
            text,
            prec,
            own,
            is_place: true,
            fx,
            pointer: None,
        }
    }
    /// A constant that has no address of its own.
    pub fn constant(text: impl Into<String>, own: Own) -> Self {
        let mut text = text.into();
        let mut prec = if text.starts_with('-') {
            prec::UNARY
        } else {
            prec::ONE
        };
        // `((List_int)&mos_no_items)` can stand anywhere in data. Here it is known where parentheses are needed.
        if text.starts_with("((")
            && [")&mos_no_items)", ")&mos_no_entries)"]
                .iter()
                .any(|end| text.ends_with(end))
        {
            (text, prec) = (text[1..text.len() - 1].to_owned(), prec::UNARY);
        }
        Self {
            text,
            prec,
            own,
            is_place: false,
            fx: Fx::NONE,
            pointer: None,
        }
    }
    /// The same with another owner.
    pub fn owned_by(self, own: Own) -> Self {
        Self { own, ..self }
    }
    /// The text as an operand of an operator that needs at least this.
    pub fn at(&self, least: u8) -> String {
        if self.prec < least {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }
    /// `x` for `!x`, without the parentheses of `!(a == b)`. Clang takes `if ((a == b))` for an assignment that somebody has silenced.
    pub fn without_not(&self) -> Option<Self> {
        let inner = self.text.strip_prefix('!')?;
        if self.prec != prec::UNARY {
            return None;
        }
        Some(match in_parentheses(inner) {
            Some(whole) => Self::new(whole, prec::COND, self.fx),
            None => Self::new(inner, prec::UNARY, self.fx),
        })
    }
    /// `x.name` or `x->name`: a part of this one.
    pub fn member(&self, name: &str) -> String {
        if self.prec < prec::ONE && !self.text.starts_with('*') {
            format!("({}).{name}", self.text)
        } else {
            member(&self.text, name)
        }
    }
    /// Whether nothing that happens can change what it gives.
    pub fn is_fixed(&self) -> bool {
        self.fx.and(Fx::RELIES) == Fx::RELIES
    }
    /// Whether it is fixed and also needs no memory that others own, so that it can be evaluated after these are gone. It costs nothing to
    /// evaluate it several times: there are no calls in it.
    pub fn is_apart(&self) -> bool {
        self.is_fixed() && !self.reads_memory()
    }
    /// Whether evaluating it calls something or follows a pointer.
    pub fn reads_memory(&self) -> bool {
        reads_memory(&self.text)
    }
}

/// What is in the parentheses that are around a whole text. A text with quotes isn't looked at, because any sign can be in there.
fn in_parentheses(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    if inner.contains(['"', '\'']) {
        return None;
    }
    let mut open = 0u32;
    for c in inner.chars() {
        match c {
            '(' => open += 1,
            ')' => open = open.checked_sub(1)?,
            _ => {}
        }
    }
    (open == 0).then_some(inner)
}

/// Whether a text calls something, or follows a pointer. Casts and multiplications don't.
fn reads_memory(text: &str) -> bool {
    let bytes = text.as_bytes();
    let is_name = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    (0..bytes.len()).any(|i| match bytes[i] {
        b'[' => true,
        b'-' => bytes.get(i + 1) == Some(&b'>'),
        b'*' => bytes.get(i + 1).is_some_and(|b| is_name(*b) || *b == b'('),
        b'(' if i > 0 && is_name(bytes[i - 1]) => {
            let start = text[..i]
                .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .map_or(0, |at| at + 1);
            !matches!(
                &text[start..i],
                "MOS_STR" | "MOS_AT" | "INT64_C" | "UINT64_C" | "return"
            )
        }
        _ => false,
    })
}

/// A text as an argument of a macro, where only parentheses keep a comma from starting the next argument.
pub fn in_macro(text: &str) -> std::borrow::Cow<'_, str> {
    let mut depth = 0u32;
    let is_split = text.bytes().any(|b| {
        match b {
            b'(' => depth += 1,
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        b == b',' && depth == 0
    });
    if is_split {
        format!("({text})").into()
    } else {
        text.into()
    }
}

/// `x.name`, and `x->name` when the place is `*x`.
pub fn member(place: &str, name: &str) -> String {
    match place.strip_prefix('*') {
        Some(pointer) if is_cast(pointer) => format!("({pointer})->{name}"),
        Some(pointer) => format!("{pointer}->{name}"),
        None => format!("{place}.{name}"),
    }
}

/// `(Size *)&t1`: something stands behind the first brackets that isn't a part of what they give.
fn is_cast(text: &str) -> bool {
    if !text.starts_with('(') {
        return false;
    }
    let mut depth = 0;
    let end = text.find(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        depth == 0
    });
    let rest = &text[end.map_or(text.len(), |end| end + 1)..];
    !(rest.is_empty() || rest.starts_with(['-', '.', '[', '(']))
}

/// A number with one bit for a local.
pub fn bit(local: mosaic_ir::LocalId) -> u64 {
    1 << (local.0 % 64)
}

#[cfg(test)]
mod tests {
    use super::{Fx, Val, in_macro, prec, reads_memory};

    #[test]
    fn a_negation_goes_with_its_parentheses() {
        let inner = |text: &str| {
            let not = Val::new(text, prec::UNARY, Fx::NONE).without_not()?;
            Some((not.text, not.prec))
        };
        let of = |text: &str, prec| Some((text.to_owned(), prec));
        assert_eq!(inner("!(a == b)"), of("a == b", prec::COND));
        assert_eq!(inner("!f(a)"), of("f(a)", prec::UNARY));
        assert_eq!(inner("!(a)->b(c)"), of("(a)->b(c)", prec::UNARY));
        assert_eq!(inner("!(a == ')')"), of("(a == ')')", prec::UNARY));
        assert_eq!(inner("-a"), None);
    }

    #[test]
    fn members_of_what_a_pointer_leads_to() {
        assert_eq!(super::member("*self->sizes", "width"), "self->sizes->width");
        assert_eq!(
            super::member("*(Size *)&t1", "width"),
            "((Size *)&t1)->width"
        );
        assert_eq!(
            super::member("*((Size *)&t1)", "width"),
            "((Size *)&t1)->width"
        );
        assert_eq!(super::member("t1", "width"), "t1.width");
    }

    #[test]
    fn commas_stay_in_arguments() {
        assert_eq!(in_macro("(T){1, 2}.a"), "((T){1, 2}.a)");
        assert_eq!(in_macro("f(x, y) + 1"), "f(x, y) + 1");
    }

    #[test]
    fn what_reads_memory_is_known() {
        for text in [
            "x",
            "-1",
            "(int32_t)x",
            "a * b",
            "(Row){.name = MOS_STR(s_a), .n = t1.value}",
            "x == INT32_MIN",
        ] {
            assert!(!reads_memory(text), "{text}");
        }
        for text in [
            "x->n",
            "*x",
            "f(x)",
            "MOS_FORMAT(MOS_S(t1))",
            "x[1]",
            "a + (*x)",
            "-*(x)",
        ] {
            assert!(reads_memory(text), "{text}");
        }
    }
}
