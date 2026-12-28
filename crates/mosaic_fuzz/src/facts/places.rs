//! What facts are about: refinement types, variables, and the expressions that read them.

use crate::rng::Rng;

/// What a refinement type narrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Base {
    Int,
    Float,
    Char,
    /// A `List<int>`, by its count.
    List,
    /// A `Stock`, by its field `left`.
    Stock,
    /// A `List<Tab>`, by its count. A `Tab` has a function.
    Tabs,
    /// A `string`, by its count.
    Text,
    Px,
    /// A `Duration` in milliseconds.
    Time,
    /// A `float32`.
    Thin,
    /// A `uint8`.
    Byte,
    /// An `int64`.
    Big,
}

impl Base {
    /// Its name as a part of other names.
    pub fn word(self) -> &'static str {
        match self {
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Char => "Char",
            Self::List => "List",
            Self::Stock => "Stock",
            Self::Tabs => "Tabs",
            Self::Text => "Text",
            Self::Px => "Px",
            Self::Time => "Time",
            Self::Thin => "Thin",
            Self::Byte => "Byte",
            Self::Big => "Big",
        }
    }

    /// Whether a refinement type of it is about a count.
    pub fn is_counted(self) -> bool {
        matches!(self, Self::List | Self::Tabs | Self::Text)
    }

    /// Whether a value can be none, so that the opposite of a condition says less.
    pub fn can_be_none(self) -> bool {
        matches!(self, Self::Float | Self::Px | Self::Time | Self::Thin)
    }

    /// A value made of an `int`, for all that a condition compares itself.
    pub fn made_of(self, n: &str) -> String {
        match self {
            Self::Float => format!("real({n})"),
            Self::Char => format!("letter({n})"),
            Self::Px => format!("wide({n})"),
            Self::Time => format!("long({n})"),
            Self::Thin => format!("thin({n})"),
            Self::Byte => format!("byte({n})"),
            Self::Big => format!("big({n})"),
            _ => n.to_string(),
        }
    }

    /// A value that is none, for those that have one.
    pub fn none(self) -> &'static str {
        match self {
            Self::Px => "1px * (real(0) / real(0))",
            Self::Time => "1ms * (real(0) / real(0))",
            Self::Thin => "thin(0) / thin(0)",
            _ => "real(0) / real(0)",
        }
    }

    /// Whether its numbers can stand in the pattern of a `match`.
    pub fn is_matched(self) -> bool {
        !self.is_counted() && self != Self::Stock
    }

    /// A number as it is written. For a `float` or `float32` they count halves, and for a `char` they are codes.
    pub fn literal(self, n: i64) -> String {
        match self {
            Self::Float | Self::Thin => format!("{:?}", n as f64 / 2.0),
            Self::Px => format!("{n}px"),
            Self::Time => format!("{n}ms"),
            Self::Char => format!("{:?}", char::from_u32(n as u32).unwrap_or('?')),
            _ => n.to_string(),
        }
    }
}

/// A refinement type with a first number, a last one or both. For a `float` they count halves, and for a `char` they are codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Refined {
    pub base: Base,
    pub first: Option<i64>,
    pub last: Option<i64>,
    /// Whether it is declared as a refinement of another refinement type, which has the first number.
    pub is_in_two: bool,
}

impl Refined {
    pub fn random(rng: &mut Rng, base: Base) -> Self {
        let code = |c| Some(i64::from(u32::from(c)));
        let (first, last) = match base {
            Base::Int | Base::Stock | Base::Px | Base::Big => *rng.pick(&[
                (None, Some(9)),
                (Some(0), Some(9)),
                (Some(1), None),
                (Some(0), None),
                (Some(-3), Some(5)),
                (Some(1), Some(1)),
                (None, Some(-1)),
            ]),
            Base::Float | Base::Thin => *rng.pick(&[
                (Some(0), Some(2)),
                (None, Some(9)),
                (Some(0), None),
                (Some(-1), Some(5)),
            ]),
            Base::Char => {
                *rng.pick(&[(code('a'), code('z')), (None, code('m')), (code('b'), None)])
            }
            Base::List => *rng.pick(&[(Some(1), None), (Some(1), Some(3)), (Some(2), None)]),
            Base::Tabs | Base::Text => {
                *rng.pick(&[(Some(1), None), (Some(1), Some(3)), (None, Some(3))])
            }
            Base::Time | Base::Byte => *rng.pick(&[
                (None, Some(9)),
                (Some(1), None),
                (Some(1), Some(9)),
                (Some(2), Some(5)),
            ]),
        };
        Self {
            base,
            first,
            last,
            is_in_two: first.is_some() && last.is_some() && rng.chance(25),
        }
    }

    /// The type that it narrows.
    pub fn base_type(self) -> &'static str {
        match self.base {
            Base::Int => "int",
            Base::Float => "float",
            Base::Char => "char",
            Base::List => "List<int>",
            Base::Stock => "Stock",
            Base::Tabs => "List<Tab>",
            Base::Text => "string",
            Base::Px => "px",
            Base::Time => "Duration",
            Base::Thin => "float32",
            Base::Byte => "uint8",
            Base::Big => "int64",
        }
    }

    /// What the condition compares, for a value that is written like this.
    pub fn subject(self, value: &str) -> String {
        match self.base {
            _ if self.base.is_counted() => format!("{value}.count"),
            Base::Stock => format!("{value}.left"),
            _ => value.to_string(),
        }
    }

    /// One of the numbers that are compared, as it is written.
    pub fn literal(self, n: i64) -> String {
        self.base.literal(n)
    }

    /// The declaration.
    pub fn declared(self, name: &str) -> String {
        let (base, this) = (self.base_type(), self.subject("self"));
        let first = self.first.map(|n| format!("{this} >= {}", self.literal(n)));
        let last = self.last.map(|n| format!("{this} <= {}", self.literal(n)));
        match (first, last) {
            (Some(first), Some(last)) if self.is_in_two => {
                format!(
                    "type {name}Wide = {base} where {first}\ntype {name} = {name}Wide where {last}\n"
                )
            }
            (first, last) => {
                let both: Vec<String> = first.into_iter().chain(last).collect();
                format!("type {name} = {base} where {}\n", both.join(" && "))
            }
        }
    }

    /// The numbers from the first to the last, if there are both.
    pub fn range(self) -> Option<String> {
        let (first, last) = (self.first?, self.last?);
        Some(format!("{}..{}", self.literal(first), self.literal(last)))
    }

    pub fn fits(self, n: i64) -> bool {
        self.first.is_none_or(|first| n >= first) && self.last.is_none_or(|last| n <= last)
    }

    /// A number that fits.
    pub fn good(self, rng: &mut Rng) -> i64 {
        let first = self.first.unwrap_or(self.last.unwrap_or(0) - 4);
        rng.range(first, self.last.unwrap_or(first + 4))
    }

    /// A number that doesn't fit, just beside those that do or far away.
    pub fn bad(self, rng: &mut Rng) -> i64 {
        let away = match self.base {
            _ if rng.chance(40) => 1,
            Base::Char => rng.range(5, 20),
            _ if self.base.is_counted() => rng.range(1, 6),
            _ => 90,
        };
        let n = match (self.first, self.last) {
            (Some(first), Some(last)) if rng.chance(50) => (first - away).min(last - away),
            (_, Some(last)) => last + away,
            (first, None) => first.unwrap_or(0) - away,
        };
        if self.base == Base::Byte { n.max(0) } else { n }
    }

    /// A value of the base whose condition is about this number.
    pub fn value(self, n: i64) -> String {
        match self.base {
            Base::List => format!("[{}]", vec!["1"; n.max(0) as usize].join(", ")),
            Base::Tabs => format!("[{}]", vec!["tab(1)"; n.max(0) as usize].join(", ")),
            Base::Text => format!("{:?}", "x".repeat(n.max(0) as usize)),
            Base::Stock => format!("Stock({n}, [1, {n}], 0.5, 'c', Inner({n}))"),
            _ => self.literal(n),
        }
    }

    /// A value that fits.
    pub fn certain(self) -> String {
        self.value(self.first.or(self.last).unwrap_or(0))
    }
}

/// The parts of a `Safe`: where each is, what it is, and the first and the last number of its own refinement type.
pub(super) const SAFE: [(&str, Base, [i64; 2]); 3] = [
    (".one", Base::Int, [0, 9]),
    (".all[0]", Base::Float, [0, 2]),
    (".map[\"a\"]", Base::Char, ['a' as i64, 'z' as i64]),
];

/// What a variable is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Int,
    /// An `int` that is always a position in the lists.
    Index,
    Float,
    Char,
    Stock,
    List,
    Tuple,
    Map,
    /// A struct with a field, a list and a map of refinement types.
    Safe,
    /// A list of structs with a function.
    Tabs,
    Text,
    Px,
    Time,
    Thin,
    Byte,
    Big,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Int => "n",
            Self::Index => "at",
            Self::Float => "x",
            Self::Char => "c",
            Self::Stock => "stock",
            Self::List => "xs",
            Self::Tuple => "pair",
            Self::Map => "map",
            Self::Safe => "safe",
            Self::Tabs => "tabs",
            Self::Text => "s",
            Self::Px => "w",
            Self::Time => "t",
            Self::Thin => "y",
            Self::Byte => "u",
            Self::Big => "g",
        }
    }

    pub fn type_name(self) -> &'static str {
        match self {
            Self::Int | Self::Index => "int",
            Self::Float => "float",
            Self::Char => "char",
            Self::Stock => "Stock",
            Self::List => "List<int>",
            Self::Tuple => "(int, float)",
            Self::Map => "Map<string, int>",
            Self::Safe => "Safe",
            Self::Tabs => "List<Tab>",
            Self::Text => "string",
            Self::Px => "px",
            Self::Time => "Duration",
            Self::Thin => "float32",
            Self::Byte => "uint8",
            Self::Big => "int64",
        }
    }

    /// A value to start with, made of two numbers.
    pub fn start(self, rng: &mut Rng, [one, two]: [&str; 2]) -> String {
        match self {
            Self::Int => one.to_string(),
            Self::Index => rng.below(2).to_string(),
            Self::Float => format!("real({one})"),
            Self::Char => format!("letter({one})"),
            Self::Stock => {
                format!("Stock({one}, [1, {two}], real({one}), letter({two}), Inner({two}))")
            }
            Self::List => format!("[{}, {one}, {two}]", rng.pick(&[0, 0, 1, 2])),
            Self::Tuple => format!("({one}, real({two}))"),
            Self::Map => format!("[\"a\": {one}, \"b\": {two}]"),
            Self::Safe => format!(
                "Safe(Digit.clamp({one}), [Share.clamp(real({two}))], [\"a\": Small.clamp(letter({one}))])"
            ),
            Self::Tabs => format!("tabs_of({one})"),
            Self::Text => format!("word({one})"),
            Self::Px => Base::Px.made_of(one),
            Self::Time => Base::Time.made_of(one),
            Self::Thin => Base::Thin.made_of(one),
            Self::Byte => Base::Byte.made_of(one),
            Self::Big => Base::Big.made_of(one),
        }
    }

    /// The places in a variable of this kind on which its own functions can be called, with their kinds.
    pub fn parts(self) -> &'static [(&'static str, Self)] {
        match self {
            Self::Index => &[("", Self::Index)],
            Self::Int => &[("", Self::Int)],
            Self::Float => &[("", Self::Float)],
            Self::Char => &[("", Self::Char)],
            Self::Stock => &[
                ("", Self::Stock),
                (".left", Self::Int),
                (".inner.level", Self::Int),
                (".rows[0]", Self::Int),
                (".rows", Self::List),
                (".part", Self::Float),
                (".sign", Self::Char),
            ],
            Self::List => &[("", Self::List), ("[0]", Self::Int), ("[1]", Self::Int)],
            Self::Tuple => &[(".0", Self::Int), (".1", Self::Float)],
            Self::Map => &[("", Self::Map)],
            Self::Safe => &[("", Self::Safe)],
            Self::Tabs => &[("", Self::Tabs)],
            Self::Text => &[("", Self::Text)],
            Self::Px => &[("", Self::Px)],
            Self::Time => &[("", Self::Time)],
            Self::Thin => &[("", Self::Thin)],
            Self::Byte => &[("", Self::Byte)],
            Self::Big => &[("", Self::Big)],
        }
    }
}

/// Where a variable is declared, which says how it can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    /// In the function.
    Local,
    /// In the struct whose function it is.
    Field,
    /// In the component or service whose function it is.
    State,
}

#[derive(Clone, Debug)]
pub(super) struct Var {
    pub name: String,
    pub kind: Kind,
    pub home: Home,
    /// How often something may have changed it in the text so far.
    pub changes: u32,
}

/// What stands before the state of a service in a component that uses it.
pub(super) const DEPOT: &str = "depot.";

impl Var {
    /// Its name where it is declared.
    pub fn plain(&self) -> &str {
        self.name.strip_prefix(DEPOT).unwrap_or(&self.name)
    }
}

/// An expression that reads variables, and maybe can be assigned to.
#[derive(Clone, Debug)]
pub(super) struct Place {
    pub text: String,
    pub base: Base,
    /// The variables that it reads.
    pub vars: Vec<usize>,
    /// The first and the last number of its own refinement type, if it has one. Nothing brings it out of that.
    pub within: Option<[i64; 2]>,
    pub is_target: bool,
    /// Whether an assignment to it can change where it is.
    pub is_own_index: bool,
    pub is_function_value: bool,
    /// Whether somebody else calls that function value.
    pub is_handed_on: bool,
    /// For the checker of today it may read any state.
    pub is_computed: bool,
    /// Whether the checker sees that it is the same value twice.
    pub is_same: bool,
    /// Whether it may not see that, though the value is the same. Then the program doesn't count on it.
    pub is_unsure: bool,
    /// A call of another function with the same name.
    pub twin: Option<String>,
}

impl Place {
    pub fn new(text: String, base: Base, vars: Vec<usize>) -> Self {
        Self {
            text,
            base,
            vars,
            within: None,
            is_target: true,
            is_own_index: false,
            is_function_value: false,
            is_handed_on: false,
            is_computed: false,
            is_same: true,
            is_unsure: false,
            twin: None,
        }
    }

    /// What another expression makes of it.
    pub fn read_by(self, write: impl FnOnce(&str) -> String) -> Self {
        Self {
            text: write(&self.text),
            within: None,
            is_target: false,
            ..self
        }
    }
}

/// One of the ways to read a variable.
pub(super) fn read(rng: &mut Rng, vars: &[Var], var: usize) -> Place {
    let name = &vars[var].name;
    let place = |text: &str, base| Place::new(format!("{name}{text}"), base, vec![var]);
    let count = |text: &str| Place {
        is_target: false,
        ..place(text, Base::Int)
    };
    let own = |text: String| Place {
        is_own_index: true,
        ..place(&text, Base::Int)
    };
    // A generic function doesn't know what is in the list. If there may be a function in it, the checker takes it for one that is called.
    let count_of = |is_unsure| Place {
        is_unsure,
        ..count("").read_by(|name| format!("count_of({name})"))
    };
    match vars[var].kind {
        Kind::Int | Kind::Index => place("", Base::Int),
        Kind::Float => place("", Base::Float),
        Kind::Char => place("", Base::Char),
        Kind::Tuple if rng.chance(60) => place(".0", Base::Int),
        Kind::Tuple => place(".1", Base::Float),
        Kind::Map if rng.chance(50) => count(".count"),
        // The checker doesn't see that this is the same value twice (4.40).
        Kind::Map => Place {
            text: format!("({name}[\"a\"] ?? 0)"),
            is_same: false,
            ..count("")
        },
        Kind::Safe => {
            let (part, base, within) = *rng.pick(&SAFE);
            // An entry of a map may be missing, and the checker doesn't see that it is the same value twice (4.40).
            let is_entry = base == Base::Char;
            let text = match is_entry {
                true => format!("({name}{part} ?? 'c')"),
                false => format!("{name}{part}"),
            };
            Place {
                within: Some(within),
                is_target: !is_entry,
                is_same: !is_entry,
                ..Place::new(text, base, vec![var])
            }
        }
        Kind::Stock => match rng.weighted([8, 3, 3, 2, 6, 2, 2, 2, 3]) {
            0 => place(".left", Base::Int),
            1 => place(".inner.level", Base::Int),
            2 => place(".rows[0]", Base::Int),
            3 => count(".rows.count"),
            4 => count(".size()"),
            5 => place(".part", Base::Float),
            6 => place(".sign", Base::Char),
            7 => place("", Base::Stock),
            _ => own(format!(".rows[{name}.rows[0]]")),
        },
        Kind::Px => place("", Base::Px),
        Kind::Time => place("", Base::Time),
        Kind::Thin => place("", Base::Thin),
        Kind::Byte => place("", Base::Byte),
        Kind::Big => place("", Base::Big),
        Kind::Text if rng.chance(50) => count(".count"),
        Kind::Text => place("", Base::Text),
        Kind::Tabs => match rng.weighted([4, 3, 3]) {
            0 => count(".count"),
            1 => place("", Base::Tabs),
            _ => count_of(true),
        },
        Kind::List => {
            let index = vars.iter().position(|var| var.kind == Kind::Index);
            match (rng.weighted([6, 2, 4, 3, 2, 4, 2]), index) {
                (1, _) => place(&format!("[{name}.count - 1]"), Base::Int),
                (2, _) => own(format!("[{name}[0]]")),
                (3, _) => count(".count"),
                (4, _) => place("", Base::List),
                (6, _) => count_of(false),
                (5, Some(index)) => Place {
                    vars: vec![var, index],
                    ..place(&format!("[{}]", vars[index].name), Base::Int)
                },
                _ => place(if rng.chance(50) { "[0]" } else { "[1]" }, Base::Int),
            }
        }
    }
}
