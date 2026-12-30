//! Answers as data. Whoever shows them to a person finds the words.

use std::fmt::{self, Write as _};
use std::rc::Rc;

use mosaic_abi::{NodeKind, TEXT_SIZES};
use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_ir::{BinaryOp, CompId, Dim};
use mosaic_solver::Rational;

use crate::replay::Example;

/// Whether something that a program says about itself is right.
#[derive(Clone, Debug)]
pub enum Verdict {
    /// It holds in every run.
    Proved(Stats),
    /// There is a run in which it doesn't hold, and that run was tried.
    Refuted(Box<Refutation>),
    /// It couldn't be decided, for the first of these reasons and perhaps for others.
    Unknown(Vec<Reason>),
}

impl Verdict {
    /// The answer for all runs of which this one is about some, and `other` about the rest.
    pub(crate) fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Proved(a), Self::Proved(b)) => Self::Proved(Stats {
                variables: a.variables + b.variables,
                facts: a.facts + b.facts,
                steps: a.steps + b.steps,
            }),
            (wrong @ Self::Refuted(_), _) | (_, wrong @ Self::Refuted(_)) => wrong,
            (open @ Self::Unknown(_), _) | (_, open @ Self::Unknown(_)) => open,
        }
    }
}

/// A statement of a `spec`, with whether it is right.
#[derive(Clone, Debug)]
pub struct Answer {
    /// The component whose `spec` it is in.
    pub comp: CompId,
    /// Which of its `spec`s.
    pub spec: usize,
    /// Which statement of it, without the `given`s.
    pub index: usize,
    /// Where the statement is.
    pub span: Span,
    /// Whether it is right.
    pub verdict: Verdict,
}

/// How much work a proof was.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Stats {
    /// Numbers and conditions in the question.
    pub variables: usize,
    /// Facts about them.
    pub facts: usize,
    /// Steps of the proof.
    pub steps: usize,
}

/// A run in which something doesn't hold.
#[derive(Clone, Debug)]
pub struct Refutation {
    /// What goes in, to run it again.
    pub example: Example,
    /// The same for people: only what isn't as usual, in the order in which the program asks for it.
    pub inputs: Vec<Input>,
    /// What a person does to get there, if the example isn't about how things start.
    pub steps: Vec<String>,
    /// Every view with its box.
    pub boxes: Vec<ViewBox>,
    /// The parts of the statement that make it wrong, outermost first.
    pub parts: Vec<Part>,
}

/// The path of an [`Input`] that is the width for a component whose root doesn't take it, but has one of its own.
pub const ROOM: &str = "the width it gets";

/// A value that goes into a run.
#[derive(Clone, PartialEq, Debug)]
pub struct Input {
    /// `person.name`, `items[3].price`, `self.width`, [`ROOM`], `Button#1.hovered`, or `width of "…"`.
    pub path: String,
    /// Its value.
    pub value: Shown,
}

impl Input {
    /// Says that the person wants larger text, a step of [`TEXT_SIZES`]. Nothing for the usual size.
    pub(crate) fn text_size(step: u8) -> Option<Self> {
        (step > 0).then(|| Self {
            path: "system.text_scale".into(),
            value: Shown::Number(TEXT_SIZES[usize::from(step)], None),
        })
    }
}

/// A view in an example.
#[derive(Clone, PartialEq, Debug)]
pub struct ViewBox {
    /// Its name in paths: `Button#1/Row#1`.
    pub path: Rc<str>,
    /// What it is.
    pub kind: NodeKind,
    /// Where it is written.
    pub span: Span,
    /// The view around it, as an index in the same list.
    pub parent: Option<usize>,
    /// Distance from the start of the component, in px.
    pub left: f64,
    /// Distance from the top of the component, in px.
    pub top: f64,
    /// Width in px.
    pub width: f64,
    /// Height in px.
    pub height: f64,
    /// The width that its content would need.
    pub natural_width: f64,
    /// What it shows, if it is a text.
    pub text: Option<String>,
}

/// A part of a statement, as it is in an example.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    /// Where it is.
    pub span: Span,
    /// What it is there.
    pub fact: Fact,
}

/// See [`Part`].
#[derive(Clone, PartialEq, Debug)]
pub enum Fact {
    /// `forall name in …`: the item for which it is wrong.
    Named(String, Shown),
    /// A comparison, with both sides, and whether it holds.
    Compared(BinaryOp, Shown, Shown, bool),
    /// `v.inside(w)`, `v.overlaps(w)`, `v.handles(click)`: the view, the question, what it is asked about, and whether it is so.
    Related(Shown, String, Vec<Shown>, bool),
    /// `v.inside(w)` isn't so: the views, the edge of `w` over which `v` sticks out most, and by how many px.
    SticksOut(Rc<str>, Rc<str>, Side, f64),
    /// Another condition, and whether it holds.
    Is(bool),
    /// The code of the statement stops here.
    Stops(String),
}

/// An edge of a view.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    /// Where reading starts: left, except in languages that are written from right to left.
    Start,
    /// The other one.
    End,
    /// Above.
    Top,
    /// Below.
    Bottom,
}

/// A value of an example.
#[derive(Clone, PartialEq, Debug)]
pub enum Shown {
    /// Nothing that can be shown.
    Nothing,
    /// `bool`
    Truth(bool),
    /// A number, and its unit if it has one.
    Number(f64, Option<Dim>),
    /// `string`
    Text(String),
    /// A color as `0xrrggbbaa`.
    Color(u32),
    /// A view, by its path.
    View(Rc<str>),
    /// A case of an enum with its payload. `none` is one, and `some(x)` is just `x`.
    Case(String, Vec<Shown>),
    /// A struct or tuple.
    Parts(Vec<Shown>),
    /// A struct with its name and fields, in what services answer and what cells are.
    Struct(String, Vec<Input>),
    /// A list.
    List(Vec<Shown>),
    /// A state of a component: the values of its cells.
    State(Vec<Input>),
    /// A turn: the state before, what brings it about, such as `click button "Pay"`, and the state after.
    Turn(Vec<Input>, String, Vec<Input>),
}

/// Why something couldn't be decided.
#[derive(Clone, PartialEq, Debug)]
pub struct Reason {
    /// Where.
    pub span: Span,
    /// What.
    pub why: Why,
}

/// See [`Reason`].
#[derive(Clone, PartialEq, Debug)]
pub enum Why {
    /// The model says less about this than the program does: `the product of two values`.
    Loose(String),
    /// The program does something here that the model doesn't follow, if it gets here.
    Outside(String),
    /// The question took too long.
    TooHard,
    /// It is wrong in a state that may not be possible. The inputs say which.
    MaybeUnreachable(Vec<Input>),
    /// It talks about more items of a list at once than are looked at.
    TooManyAtOnce(usize),
    /// Something in this example can't be checked by running it.
    NotReplayed(String),
}

impl Verdict {
    /// It holds in every run.
    pub fn is_proved(&self) -> bool {
        matches!(self, Self::Proved(_))
    }

    /// The run in which it doesn't hold.
    pub fn refutation(&self) -> Option<&Refutation> {
        match self {
            Self::Refuted(refutation) => Some(refutation),
            _ => None,
        }
    }

    /// `proved`, `refuted` or `unknown`.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Proved(_) => "proved",
            Self::Refuted(_) => "refuted",
            Self::Unknown(_) => "unknown",
        }
    }

    /// For tools and the cache. Spans aren't part of it where the program can say them, so that it stays right when code moves.
    pub fn to_json(&self) -> Json {
        match self {
            Self::Proved(stats) => obj! {
                "answer" => self.name(),
                "variables" => stats.variables,
                "facts" => stats.facts,
                "steps" => stats.steps,
            },
            Self::Refuted(r) => obj! {
                "answer" => self.name(),
                "inputs" => r.inputs.iter().map(Input::to_json).collect::<Vec<_>>(),
                "steps" => r.steps.clone(),
                "views" => r.boxes.iter().map(ViewBox::to_json).collect::<Vec<_>>(),
                "parts" => r.parts.iter().map(Part::to_json).collect::<Vec<_>>(),
            },
            Self::Unknown(reasons) => obj! {
                "answer" => self.name(),
                "reasons" => reasons.iter().map(Reason::to_json).collect::<Vec<_>>(),
            },
        }
    }
}

/// A comparison as in source.
pub fn symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        _ => "?",
    }
}

pub(crate) fn span_json(span: Span) -> Json {
    obj! { "file" => span.file.0, "start" => span.start, "end" => span.end }
}

impl Input {
    fn to_json(&self) -> Json {
        obj! { "path" => self.path.as_str(), "value" => self.value.to_json() }
    }
}

impl ViewBox {
    fn to_json(&self) -> Json {
        let mut json = obj! {
            "path" => &*self.path,
            "kind" => self.kind.name(),
            "span" => span_json(self.span),
            "left" => self.left,
            "top" => self.top,
            "width" => self.width,
            "height" => self.height,
            "natural_width" => self.natural_width,
        };
        if let Json::Obj(entries) = &mut json {
            if let Some(parent) = self.parent {
                entries.push(("parent".into(), parent.into()));
            }
            if let Some(text) = &self.text {
                entries.push(("text".into(), text.as_str().into()));
            }
        }
        json
    }
}

impl Part {
    fn to_json(&self) -> Json {
        let span = span_json(self.span);
        match &self.fact {
            Fact::Named(name, value) => {
                obj! { "span" => span, "name" => name.as_str(), "value" => value.to_json() }
            }
            Fact::Compared(op, a, b, holds) => obj! {
                "span" => span,
                "op" => symbol(*op),
                "left" => a.to_json(),
                "right" => b.to_json(),
                "holds" => *holds,
            },
            Fact::Related(of, name, args, holds) => obj! {
                "span" => span,
                "of" => of.to_json(),
                "relation" => name.as_str(),
                "arguments" => args.iter().map(Shown::to_json).collect::<Vec<_>>(),
                "holds" => *holds,
            },
            Fact::SticksOut(view, around, side, by) => obj! {
                "span" => span,
                "view" => &**view,
                "sticks_out_of" => &**around,
                "at" => side.name(),
                "by" => *by,
            },
            Fact::Is(holds) => obj! { "span" => span, "holds" => *holds },
            Fact::Stops(why) => obj! { "span" => span, "stops" => why.as_str() },
        }
    }
}

impl Side {
    /// `start`, `end`, `top` or `bottom`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

impl Reason {
    pub(crate) fn to_json(&self) -> Json {
        let (kind, what) = match &self.why {
            Why::Loose(what) => ("loose", Json::from(what.as_str())),
            Why::Outside(what) => ("outside", what.as_str().into()),
            Why::TooHard => ("too_hard", Json::Null),
            Why::MaybeUnreachable(inputs) => (
                "maybe_unreachable",
                inputs.iter().map(Input::to_json).collect::<Vec<_>>().into(),
            ),
            Why::TooManyAtOnce(count) => ("too_many_at_once", (*count).into()),
            Why::NotReplayed(what) => ("not_replayed", what.as_str().into()),
        };
        obj! { "span" => span_json(self.span), "kind" => kind, "what" => what }
    }
}

impl Shown {
    /// A length.
    pub(crate) fn px(value: &Rational) -> Self {
        Self::Number(value.to_f64(), Some(Dim::Px))
    }

    fn to_json(&self) -> Json {
        let all = |items: &[Self]| Json::Arr(items.iter().map(Self::to_json).collect());
        match self {
            Self::Nothing => Json::Null,
            Self::Truth(value) => (*value).into(),
            Self::Number(value, None) => (*value).into(),
            Self::Text(text) => text.as_str().into(),
            Self::Number(..) | Self::Color(_) => self.to_string().into(),
            Self::View(path) => obj! { "view" => &**path },
            Self::Case(name, parts) if parts.is_empty() => format!(".{name}").into(),
            Self::Case(name, parts) => obj! { name => all(parts) },
            Self::Parts(parts) | Self::List(parts) => all(parts),
            Self::Struct(_, cells) | Self::State(cells) => cells_json(cells),
            Self::Turn(from, by, to) => {
                obj! { "from" => cells_json(from), "by" => by.as_str(), "to" => cells_json(to) }
            }
        }
    }
}

fn cells_json(cells: &[Input]) -> Json {
    let cells = cells.iter();
    Json::Obj(
        cells
            .map(|cell| (cell.path.clone(), cell.value.to_json()))
            .collect(),
    )
}

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = |f: &mut fmt::Formatter<'_>, items: &[Self]| {
            for (i, item) in items.iter().enumerate() {
                write!(f, "{}{item}", if i > 0 { ", " } else { "" })?;
            }
            Ok(())
        };
        match self {
            Self::Nothing => f.write_str("…"),
            Self::Truth(value) => write!(f, "{value}"),
            Self::Number(value, None) => write!(f, "{value}"),
            Self::Number(value, Some(dim)) => f.write_str(
                &mosaic_ir::const_intrinsics::dimension_to_string(*dim, *value),
            ),
            Self::Text(text) => write!(f, "{text:?}"),
            Self::Color(color) => f.write_str(&mosaic_ir::const_intrinsics::color_hex(*color)),
            Self::View(path) => f.write_str(path),
            Self::Case(name, parts) => {
                write!(f, ".{name}")?;
                if parts.is_empty() {
                    return Ok(());
                }
                f.write_char('(')?;
                all(f, parts)?;
                f.write_char(')')
            }
            Self::Parts(parts) => {
                f.write_char('(')?;
                all(f, parts)?;
                f.write_char(')')
            }
            Self::Struct(name, fields) => {
                write!(f, "{name}(")?;
                for (i, field) in fields.iter().enumerate() {
                    let comma = if i > 0 { ", " } else { "" };
                    write!(f, "{comma}{}: {}", field.path, field.value)?;
                }
                f.write_char(')')
            }
            Self::List(items) => {
                f.write_char('[')?;
                all(f, items)?;
                f.write_char(']')
            }
            Self::State(cells) => {
                f.write_char('{')?;
                for (i, cell) in cells.iter().enumerate() {
                    let comma = if i > 0 { ", " } else { "" };
                    write!(f, "{comma}{}: {}", cell.path, cell.value)?;
                }
                f.write_char('}')
            }
            Self::Turn(from, by, to) => {
                let [from, to] = [from, to].map(|cells| Self::State(cells.clone()));
                write!(f, "{by} from {from} to {to}")
            }
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.why {
            Why::Loose(what) => write!(f, "{what} isn't known exactly"),
            Why::Outside(what) => write!(f, "{what} isn't modelled"),
            Why::TooHard => f.write_str("it takes too long to decide"),
            Why::MaybeUnreachable(inputs) => {
                f.write_str("it is wrong in a state that may not be possible: ")?;
                for (i, input) in inputs.iter().enumerate() {
                    let comma = if i > 0 { ", " } else { "" };
                    write!(f, "{comma}{} = {}", input.path, input.value)?;
                }
                Ok(())
            }
            Why::TooManyAtOnce(count) => write!(f, "it is about {count} items of a list at once"),
            Why::NotReplayed(what) => write!(f, "an example can't be tried because {what}"),
        }
    }
}

impl fmt::Display for Fact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(name, value) => write!(f, "{name} is {value}"),
            Self::Compared(op, a, b, holds) => {
                write!(f, "{a} {} {b} is {holds}", symbol(*op))
            }
            Self::Related(of, name, args, holds) => {
                write!(f, "{of}.{name}")?;
                write!(f, "{} is {holds}", Shown::Parts(args.clone()))
            }
            Self::SticksOut(view, around, side, by) => {
                let side = side.name();
                write!(f, "{view} sticks out of {around} by {by}px at the {side}")
            }
            Self::Is(holds) => write!(f, "{holds}"),
            Self::Stops(why) => write!(f, "stops: {why}"),
        }
    }
}

/// A plain form for tests and logs. Tools have their own words.
impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())?;
        match self {
            Self::Proved(stats) => write!(
                f,
                ", {} variables, {} facts, {} steps",
                stats.variables, stats.facts, stats.steps
            ),
            Self::Unknown(reasons) => reasons.iter().try_for_each(|r| write!(f, "\n  {r}")),
            Self::Refuted(r) => {
                for input in &r.inputs {
                    write!(f, "\n  {} = {}", input.path, input.value)?;
                }
                for step in &r.steps {
                    write!(f, "\n  then {step}")?;
                }
                for part in &r.parts {
                    write!(f, "\n  where {}", part.fact)?;
                }
                for view in &r.boxes {
                    write!(
                        f,
                        "\n  {}: {} by {} at ({}, {})",
                        view.path, view.width, view.height, view.left, view.top
                    )?;
                }
                Ok(())
            }
        }
    }
}
