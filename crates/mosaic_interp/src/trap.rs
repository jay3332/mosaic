//! What stops a program.

use std::fmt;

use mosaic_base::Span;
use mosaic_ir::const_intrinsics::Stop;

/// Why a program stopped, or a test failed. The names are those of appendix E of the specification.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Code {
    /// The result of integer arithmetic doesn't fit its type.
    IntOverflow,
    /// An integer was divided by zero.
    IntDivideByZero,
    /// A shift by a negative number of bits or by too many.
    IntShift,
    /// Rounding gave a number that isn't an `int`.
    FloatToInt,
    /// `fixed` with a number of decimals below 0 or above 100.
    FloatDigits,
    /// A position that the list doesn't have.
    ListIndex,
    /// A collection or text with more than 2³¹ - 1 items.
    ListTooLong,
    /// `panic`
    Panic,
    /// Too many calls inside each other.
    TooDeep,
    /// The program uses more memory than it may.
    OutOfMemory,
    /// A turn or frame that never ends.
    TurnEndless,
    /// Two lists in a call of `over` have different counts.
    KernelCounts,
    /// Service implementations need each other to be made.
    ServiceCycle,
    /// Foreign code called a function value when it couldn't.
    ExternCallback,
    /// Something that can't be given to a foreign function.
    ExternArgument,
    /// A closed handle was given to a foreign function.
    ExternClosed,
    /// Foreign code gave a value of another type.
    ExternResult,
    /// A foreign function failed.
    ExternFailed,
    /// `expect` of something false.
    TestExpect,
    /// A view that a test looks for isn't there, or there is more than one.
    TestNotFound,
    /// A view that a test uses is gone or can't be reached.
    TestGone,
    /// A test waits for something that never happens.
    TestWaits,
    /// A test calls something outside.
    TestOutside,
    /// Whoever runs the program stopped it: a test took too many steps, or the program isn't wanted any more.
    Interrupted,
    /// This can't be done here: a handler of a test does what only its body can do, the interpreter can't do something that the program
    /// uses, or the program isn't what the checker makes.
    Unsupported,
}

impl Code {
    /// The one with this [name](Self::name).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|code| code.name() == name)
    }

    /// All of them.
    pub(crate) const ALL: [Self; 25] = [
        Self::IntOverflow,
        Self::IntDivideByZero,
        Self::IntShift,
        Self::FloatToInt,
        Self::FloatDigits,
        Self::ListIndex,
        Self::ListTooLong,
        Self::Panic,
        Self::TooDeep,
        Self::OutOfMemory,
        Self::TurnEndless,
        Self::KernelCounts,
        Self::ServiceCycle,
        Self::ExternCallback,
        Self::ExternArgument,
        Self::ExternClosed,
        Self::ExternResult,
        Self::ExternFailed,
        Self::TestExpect,
        Self::TestNotFound,
        Self::TestGone,
        Self::TestWaits,
        Self::TestOutside,
        Self::Interrupted,
        Self::Unsupported,
    ];

    /// The code as shown to people: `int.overflow`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::IntOverflow => "int.overflow",
            Self::IntDivideByZero => "int.divide_by_zero",
            Self::IntShift => "int.shift",
            Self::FloatToInt => "float.to_int",
            Self::FloatDigits => "float.digits",
            Self::ListIndex => "list.index",
            Self::ListTooLong => "list.too_long",
            Self::Panic => "program.panic",
            Self::TooDeep => "program.too_deep",
            Self::OutOfMemory => "program.out_of_memory",
            Self::TurnEndless => "turn.endless",
            Self::KernelCounts => "kernel.counts",
            Self::ServiceCycle => "service.cycle",
            Self::ExternCallback => "extern.callback",
            Self::ExternArgument => "extern.argument",
            Self::ExternClosed => "extern.closed",
            Self::ExternResult => "extern.result",
            Self::ExternFailed => "extern.failed",
            Self::TestExpect => "test.expect",
            Self::TestNotFound => "test.not_found",
            Self::TestGone => "test.gone",
            Self::TestWaits => "test.waits",
            Self::TestOutside => "test.outside",
            Self::Interrupted => "program.interrupted",
            Self::Unsupported => "program.unsupported",
        }
    }
}

/// A stop of the program: nothing of it runs afterwards.
///
/// Library functions make one with [`Trap::new`]. Who calls them adds the place in the source, and the runtime the turn.
#[derive(Clone, PartialEq)]
pub struct Trap(Box<Details>);

#[derive(Clone, PartialEq)]
struct Details {
    code: Code,
    message: String,
    span: Option<Span>,
    callers: Vec<Span>,
    shown: Vec<Span>,
    turn: Option<String>,
    sides: Option<[String; 2]>,
    items: Option<Items>,
    asked: Option<Asked>,
}

/// The call that gave the wrong answer in an `expect`, such as `text.contains(part)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The name of the function in its type: `contains`.
    pub func: String,
    /// What it was given, the value before the dot first. What nobody can read, such as a view, isn't here.
    pub given: Vec<Given>,
}

/// A value that a call was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// Where it is written.
    pub span: Span,
    /// As it would be written in the program.
    pub value: String,
    /// It is written like this in the program.
    pub is_constant: bool,
}

/// For which items something isn't true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Items {
    /// It should be true for every item, and isn't for these: one of each `forall`, the outermost first.
    For(Vec<Item>),
    /// It should be true for one, and is for none.
    NoneOf {
        /// How many there are.
        count: usize,
        /// The first ones, at most [`Items::SHOWN`].
        first: Vec<String>,
    },
}

/// An item that breaks what should be true for all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// What the program calls it.
    pub name: Option<String>,
    /// As it would be written in the program.
    pub value: String,
    /// Its position in a list. Sets have none.
    pub at: Option<usize>,
}

impl Items {
    /// How many items are written out where nothing fits.
    pub const SHOWN: usize = 3;

    /// `` `x` is -3, at position 1 ``, a line for each. `short` makes long values shorter.
    pub fn lines(&self, short: impl Fn(&str) -> String) -> Vec<String> {
        match self {
            Self::For(items) => (items.iter())
                .map(|item| {
                    let name = match &item.name {
                        Some(name) if !name.is_empty() && name != "_" => format!("`{name}`"),
                        _ => "the item".to_owned(),
                    };
                    let place = item.at.map(|at| format!(", at position {at}"));
                    let value = short(&item.value);
                    format!("{name} is {value}{}", place.unwrap_or_default())
                })
                .collect(),
            Self::NoneOf { count: 0, .. } => vec!["there are no items".to_owned()],
            Self::NoneOf { count, first } => {
                let which = match count {
                    1 => "the only item doesn't fit".to_owned(),
                    _ => format!("none of the {count} items fits"),
                };
                let first: Vec<_> = first.iter().map(|value| short(value)).collect();
                let more = if *count > first.len() { ", …" } else { "" };
                vec![format!("{which}: {}{more}", first.join(", "))]
            }
        }
    }
}

impl Trap {
    /// A stop without a place.
    #[cold]
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self(Box::new(Details {
            code,
            message: message.into(),
            span: None,
            callers: Vec::new(),
            shown: Vec::new(),
            turn: None,
            sides: None,
            items: None,
            asked: None,
        }))
    }

    /// A stop by arithmetic.
    #[cold]
    pub fn arithmetic(stop: Stop) -> Self {
        let code = match stop {
            Stop::Overflow => Code::IntOverflow,
            Stop::DivisionByZero => Code::IntDivideByZero,
            Stop::ShiftAmount => Code::IntShift,
        };
        Self::new(code, stop.message())
    }

    /// `index` isn't a position in a list of `count` items.
    #[cold]
    pub fn index(index: i64, count: usize) -> Self {
        let items = if count == 1 { "item" } else { "items" };
        Self::new(
            Code::ListIndex,
            format!("position {index} is outside of a list with {count} {items}"),
        )
    }

    /// Why.
    pub fn code(&self) -> Code {
        self.0.code
    }

    /// For people.
    pub fn message(&self) -> &str {
        &self.0.message
    }

    /// Where, if known.
    pub fn span(&self) -> Option<Span> {
        self.0.span
    }

    /// Where that was called, the innermost call first, and then where the components are called that it happened in. Each place is there once.
    pub fn callers(&self) -> impl Iterator<Item = Span> {
        self.0.callers.iter().chain(&self.0.shown).copied()
    }

    /// Where to look for the mistake: the innermost place for which `is_own` holds, as the library does only what it is told. If that isn't
    /// where it happened, that place comes second. Without an own place, there is only the one where it happened.
    pub fn places(&self, is_own: impl Fn(Span) -> bool) -> Option<(Span, Option<Span>)> {
        let is_known = |span: &Span| *span != Span::default();
        let inside = self.span().filter(is_known);
        let mut all = inside.into_iter().chain(self.callers());
        match all.find(|span| is_known(span) && is_own(*span)) {
            Some(own) => Some((own, inside.filter(|span| *span != own))),
            None => Some((inside?, None)),
        }
    }

    /// The cause of the turn in which it happened, such as `click`.
    pub fn turn(&self) -> Option<&str> {
        self.0.turn.as_deref()
    }

    /// Both sides of the comparison that wasn't true, as they would be written in the program.
    pub fn sides(&self) -> Option<&[String; 2]> {
        self.0.sides.as_ref()
    }

    /// The items for which it wasn't true, if it was said about items.
    pub fn items(&self) -> Option<&Items> {
        self.0.items.as_ref()
    }

    /// The call that gave the wrong answer, if the test is one.
    pub fn asked(&self) -> Option<&Asked> {
        self.0.asked.as_ref()
    }

    /// The same with the call that gave the wrong answer.
    pub(crate) fn with_asked(mut self, asked: Asked) -> Self {
        self.0.asked = Some(asked);
        self
    }

    /// The same with the sides of a comparison.
    pub(crate) fn with_sides(mut self, sides: [String; 2]) -> Self {
        let [a, b] = &sides;
        self.0.message += &format!(": the left side is {a}, the right side is {b}");
        self.0.sides = Some(sides);
        self
    }

    /// The same with the items that break it.
    pub(crate) fn with_items(mut self, items: Items) -> Self {
        for line in items.lines(str::to_owned) {
            self.0.message += &format!("; {line}");
        }
        self.0.items = Some(items);
        self
    }

    /// The same for another reason.
    pub(crate) fn with_code(mut self, code: Code) -> Self {
        self.0.code = code;
        self
    }

    /// The same with other words.
    pub(crate) fn with_message(mut self, message: String) -> Self {
        self.0.message = message;
        self
    }

    /// The same with every text as `hide` gives it.
    pub(crate) fn without(mut self, hide: &dyn Fn(&str) -> String) -> Self {
        let of = &mut *self.0;
        let mut texts = vec![&mut of.message];
        texts.extend(&mut of.turn);
        texts.extend(of.sides.iter_mut().flatten());
        if let Some(asked) = &mut of.asked {
            texts.extend(asked.given.iter_mut().map(|given| &mut given.value));
        }
        match &mut of.items {
            Some(Items::For(items)) => texts.extend(items.iter_mut().map(|item| &mut item.value)),
            Some(Items::NoneOf { first, .. }) => texts.extend(first),
            None => {}
        }
        for text in texts {
            *text = hide(text);
        }
        self
    }

    /// Says where it happened. If something further inside has said so, that was called here.
    #[must_use]
    pub fn at(mut self, span: Span) -> Self {
        match self.0.span {
            None => self.0.span = Some(span),
            Some(_) => self.called_at(span),
        }
        self
    }

    /// Says where the code was called in which it happened.
    pub(crate) fn called_at(&mut self, span: Span) {
        // Calls inside each other come from the same few places, however many they are.
        if self.0.span != Some(span) && !self.0.callers.contains(&span) {
            self.0.callers.push(span);
        }
    }

    /// Says where the component of the code is called, and the one around it, unless something further inside has said so.
    pub(crate) fn shown_at(&mut self, places: impl FnOnce() -> Vec<Span>) {
        if self.0.shown.is_empty() {
            self.0.shown = places();
        }
    }

    /// Says in which turn it happened, unless that is known.
    #[must_use]
    pub fn in_turn(mut self, cause: impl FnOnce() -> String) -> Self {
        self.0.turn.get_or_insert_with(cause);
        // Whoever began the turn is further away than the components in it.
        for span in std::mem::take(&mut self.0.shown) {
            self.called_at(span);
        }
        self
    }
}

impl From<Stop> for Trap {
    fn from(stop: Stop) -> Self {
        Self::arithmetic(stop)
    }
}

impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.0.code.name(), self.0.message)
    }
}

impl fmt::Debug for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)?;
        if let Some(span) = self.0.span {
            write!(f, " at {span:?}")?;
        }
        if let Some(turn) = &self.0.turn {
            write!(f, " in {turn}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Trap {}
