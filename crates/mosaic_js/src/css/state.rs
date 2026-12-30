//! A view in one state: the values that its properties have there, and their text.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_abi::PropId;
use mosaic_ir::style::Constant;
use mosaic_ir::{Expr, TokenId};

use super::length::Length;
use super::rules::Place;
use super::slot::{Format, Kinds, Part, Reading, Test, kinds, test};
use super::text::number;
use super::theme::Themes;
use super::value::{self, bare, case, float, positive};
use super::when::Marker;

/// The value of a property.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Val {
    Const(Rc<Constant>),
    /// The token of the theme in use.
    Token(TokenId),
    /// What the program computes.
    Slot {
        owner: Marker,
        slot: u8,
        /// What it is, for properties for which that matters.
        test: Option<Test>,
        /// A number stands for itself and not for the case of an enum that holds one.
        plain: bool,
    },
}

/// A text that isn't known yet: which custom property or inline style it will be.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Hole {
    Token(TokenId, Reading),
    Slot(Marker, u8, Reading),
    /// The name of `@keyframes` with this in them.
    Keyframes(String),
    /// The name of the elements that the width of this component is asked of.
    Container(Marker),
}

/// The marks around the number of a hole in a text.
pub(crate) const OPEN: char = '\u{e000}';
pub(crate) const CLOSE: char = '\u{e001}';

/// Reads values as text.
pub(crate) struct Reader<'p> {
    pub themes: Themes<'p>,
    pub address: Rc<dyn Fn(&str) -> String + 'p>,
    /// The page can be shown from right to left.
    pub can_mirror: bool,
    holes: RefCell<Vec<Hole>>,
    numbers: RefCell<HashMap<Hole, usize>>,
}

impl<'p> Reader<'p> {
    pub fn new(
        themes: Themes<'p>,
        address: Rc<dyn Fn(&str) -> String + 'p>,
        can_mirror: bool,
    ) -> Self {
        Self {
            themes,
            address,
            can_mirror,
            holes: RefCell::default(),
            numbers: RefCell::default(),
        }
    }

    pub fn hole(&self, number: usize) -> Hole {
        self.holes.borrow()[number].clone()
    }

    pub fn mark(&self, hole: Hole) -> String {
        let mut numbers = self.numbers.borrow_mut();
        let number = *numbers.entry(hole).or_insert_with_key(|hole| {
            let mut holes = self.holes.borrow_mut();
            holes.push(hole.clone());
            holes.len() - 1
        });
        format!("{OPEN}{number}{CLOSE}")
    }

    /// The text of a constant. `None` is unset.
    pub fn constant(&self, e: &Expr, reading: &Reading) -> Option<String> {
        reading.constant(e, &*self.address)
    }

    /// The text of a value, with a mark for what isn't known. `None` is unset.
    pub fn text(&self, val: &Val, reading: Reading) -> Option<String> {
        match val {
            Val::Const(constant) => self.constant(constant.expr(), &reading),
            Val::Token(id) => {
                let mut texts = self.themes.modes.iter().map(|mode| {
                    let value = self.themes.value(mode, *id)?;
                    self.constant(value, &reading)
                });
                let first = texts.next().flatten();
                if texts.all(|text| text == first) {
                    return first;
                }
                Some(self.mark(Hole::Token(*id, reading)))
            }
            Val::Slot { owner, slot, .. } => Some(self.mark(Hole::Slot(*owner, *slot, reading))),
        }
    }

    /// The number of a value that is the same in all themes.
    fn known(&self, val: &Val, part: Part) -> Option<f64> {
        match val {
            Val::Const(constant) => Some(float(part.of(constant.expr()))),
            Val::Token(id) => {
                let values = self.themes.values(*id);
                let mut numbers = values.iter().map(|e| float(part.of(e)));
                let first = numbers.next()?;
                numbers
                    .all(|n| n.to_bits() == first.to_bits())
                    .then_some(first)
            }
            Val::Slot { .. } => None,
        }
    }

    /// What a value is, if that matters for its property.
    fn test(&self, prop: PropId, val: &Val) -> Option<Test> {
        let of = |e: &Expr| test(kinds(prop)?, e);
        match val {
            Val::Const(constant) => of(constant.expr()),
            Val::Token(id) => of(self.themes.values(*id).first()?),
            Val::Slot { test, .. } => *test,
        }
    }
}

/// What a view says about its content to the views around it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Inside {
    pub fills_x: bool,
    pub fills_y: bool,
    pub holds_scroll: bool,
    /// It can be less high than what is in it.
    pub cut_short: bool,
    /// The same, if what it is in stretches it.
    pub cut_stretched: bool,
    /// Something in a `Box` doesn't fill it, and so says how wide it is.
    pub others_x: bool,
    pub others_y: bool,
}

/// How large a view is along one axis.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Size {
    Auto,
    Hug,
    /// The weight, a number without a unit.
    Fill(Length),
    Px(Length),
    /// The same part as a percentage, and as a number.
    Part(Length, Length),
}

impl Size {
    pub const fn is_own(&self) -> bool {
        matches!(self, Self::Auto | Self::Hug)
    }
}

/// Values of all properties.
pub(crate) struct State<'a, 'p> {
    pub read: &'a Reader<'p>,
    pub values: Vec<Option<&'a Val>>,
    /// What the content of the view does.
    pub inside: Inside,
    /// Whether a child fills the height. What the content of a scroll does is something else.
    pub children_fill_y: bool,
    /// Whether a child can be cut short if this view stretches it.
    pub children_cut_stretched: bool,
    /// Whether this is the root of a component that uses its own width.
    pub by_width: bool,
    /// The same for the height.
    pub by_height: bool,
    /// Whether this is a `Box` with nothing in it.
    pub is_empty: bool,
    pub place: Place,
    /// Whether the view is directly in a `Scroll`.
    pub in_scroll: bool,
    /// Whether nothing asks the view around it for its natural width. This is only found for a view with `min_width: .hug`.
    pub in_given_width: bool,
}

impl<'a, 'p> State<'a, 'p> {
    pub fn new(read: &'a Reader<'p>) -> Self {
        Self {
            read,
            values: vec![None; PropId::ALL.len()],
            inside: Inside::default(),
            children_fill_y: false,
            children_cut_stretched: false,
            by_width: false,
            by_height: false,
            is_empty: false,
            place: Place::default(),
            in_scroll: false,
            in_given_width: false,
        }
    }

    pub fn set(&mut self, prop: PropId, val: Option<&'a Val>) {
        self.values[prop as usize] = val;
    }

    pub fn get(&self, prop: PropId) -> Option<&'a Val> {
        self.values[prop as usize]
    }

    pub fn part(&self, prop: PropId, part: Part, format: Format) -> Option<String> {
        self.read.text(self.get(prop)?, Reading::new(part, format))
    }

    pub fn text(&self, prop: PropId, format: Format) -> Option<String> {
        self.part(prop, Part::Whole, format)
    }

    pub fn has(&self, prop: PropId) -> bool {
        self.get(prop).is_some()
    }

    pub fn test(&self, prop: PropId) -> Option<Test> {
        self.read.test(prop, self.get(prop)?)
    }

    /// The number of an enum's case.
    pub fn case(&self, prop: PropId) -> Option<u8> {
        match self.test(prop)? {
            Test::Case(case) => Some(case),
            _ => None,
        }
    }

    pub fn flag(&self, prop: PropId) -> bool {
        self.test(prop) == Some(Test::True)
    }

    /// Whether a number is above 0.
    pub fn is_positive(&self, prop: PropId) -> bool {
        self.test(prop) == Some(Test::Positive)
    }

    /// Whether a view is across more than one column.
    pub fn is_wide(&self) -> bool {
        self.test(PropId::ColumnSpan) == Some(Test::Many)
    }

    /// Whether a view is across all columns, however many there are.
    pub fn is_across_all(&self) -> bool {
        let span = self.get(PropId::ColumnSpan);
        let span = span.and_then(|val| self.read.known(val, Part::Whole));
        span.is_some_and(|n| n >= f64::from(i32::MAX))
    }

    /// The distance between columns is a part of their text.
    pub fn has_limited_columns(val: &Val) -> bool {
        match val {
            Val::Const(constant) => case(constant.expr())
                .is_some_and(|(_, parts)| parts.get(1).and_then(value::most_columns).is_some()),
            Val::Token(_) | Val::Slot { .. } => true,
        }
    }

    fn measure(&self, val: &Val, part: Part, format: Format) -> Length {
        match self.read.known(val, part) {
            Some(v) if format == Format::Percent => Length::Part(positive(v)),
            Some(v) => Length::Px(positive(v)),
            None => {
                let text = self.read.text(val, Reading::new(part, format));
                text.map_or(Length::ZERO, Length::Text)
            }
        }
    }

    /// A length that isn't negative, 0 if it isn't set.
    pub fn length(&self, prop: PropId) -> Length {
        let measure = |val| self.measure(val, Part::Whole, Format::Px);
        self.get(prop).map_or(Length::ZERO, measure)
    }

    /// A number that isn't negative, without a unit.
    pub fn number(&self, prop: PropId) -> Option<Length> {
        Some(self.measure(self.get(prop)?, Part::Whole, Format::Number))
    }

    /// `max_lines`
    pub fn number_of_lines(&self) -> Option<Length> {
        let val = self.get(PropId::MaxLines)?;
        Some(match self.read.known(val, Part::Whole) {
            Some(n) => Length::Px(n.clamp(1.0, 1000.0)),
            None => Length::Text(self.text(PropId::MaxLines, Format::Count)?),
        })
    }

    /// A length that can be missing. For a limit see also [`State::limit`].
    pub fn limit_in_px(&self, prop: PropId) -> Option<Length> {
        (self.test(prop)? == Test::Some).then(|| self.length(prop))
    }

    /// `min_width`, `max_width`, `min_height` or `max_height`, whatever it is. What isn't a length is in a property of its own.
    pub fn limit(&self, prop: PropId) -> Option<Limit> {
        if let Some(length) = self.limit_in_px(prop) {
            return Some(Limit::Length(length));
        }
        match self.size(other_limit(prop)?) {
            Size::Part(percent, part) => Some(Limit::Part(percent, part)),
            Size::Hug => Some(Limit::Hug),
            Size::Px(length) => Some(Limit::Length(length)),
            Size::Auto | Size::Fill(_) => None,
        }
    }

    pub fn size(&self, prop: PropId) -> Size {
        let Some(val) = self.get(prop) else {
            return Size::Auto;
        };
        let plain = match val {
            Val::Slot { plain, .. } => *plain,
            Val::Const(constant) => case(constant.expr()).is_none(),
            Val::Token(id) => {
                let values = self.read.themes.values(*id);
                values.first().is_some_and(|e| case(e).is_none())
            }
        };
        let part = if plain { Part::Whole } else { Part::Payload };
        match self.test(prop) {
            Some(Test::Tag(1)) => Size::Hug,
            Some(Test::Tag(2)) => Size::Fill(self.measure(val, part, Format::Number)),
            Some(Test::Tag(3)) => Size::Px(self.measure(val, part, Format::Px)),
            Some(Test::Tag(4)) => Size::Part(
                self.measure(val, part, Format::Percent),
                self.measure(val, part, Format::Number),
            ),
            _ => Size::Auto,
        }
    }

    /// The columns of a grid, and how many there are if that is given.
    pub fn columns(&self) -> Option<(String, Columns)> {
        let val = self.get(PropId::Columns)?;
        if let Some(Test::Tag(case)) = self.test(PropId::Columns) {
            return Some((
                self.columns_that_fit(val, case == value::FILL),
                Columns::Fit,
            ));
        }
        let text = self
            .read
            .text(val, Reading::new(Part::Whole, Format::Columns))?;
        let known = |e: &Expr| Columns::Count(value::columns(e).1);
        let columns = match val {
            Val::Const(constant) => known(constant.expr()),
            Val::Token(id) => {
                let mut all: Vec<Columns> =
                    self.read.themes.values(*id).iter().map(known).collect();
                all.dedup();
                if all.len() == 1 {
                    all[0]
                } else {
                    Columns::Unknown
                }
            }
            Val::Slot { .. } => Columns::Unknown,
        };
        Some((text, columns))
    }

    /// As many equal columns as fit. `fills` leaves out those in which nothing stands.
    fn columns_that_fit(&self, val: &Val, fills: bool) -> String {
        let least = self.measure(val, Part::Payload, Format::Px);
        let most = match self.read.known(val, Part::Second) {
            Some(n) if n <= 0.0 => None,
            _ => {
                let reading = Reading::new(Part::Second, Format::MostColumns);
                let most = self.read.text(val, reading);
                most.map(|n| match n.parse::<u32>() {
                    Ok(n) => format!("{n}.5"),
                    Err(_) => format!("({n} + .5)"),
                })
            }
        };
        value::as_many(&least, most, &self.length(PropId::Gap), fills)
    }

    /// The rows of a grid that are written out.
    pub fn rows(&self) -> Option<String> {
        let rows = self.text(PropId::Rows, Format::Rows);
        rows.filter(|rows| rows != "none")
    }

    /// Whether a row of a grid takes what is free.
    pub fn rows_fill(&self) -> bool {
        self.test(PropId::Rows) == Some(Test::Sharing)
    }

    /// Whether a column of a grid takes what is free.
    pub fn columns_fill(&self) -> bool {
        match self.get(PropId::Columns) {
            Some(Val::Const(constant)) => value::columns_fill(constant.expr()),
            Some(Val::Token(id)) => self.read.themes.values(*id).iter().any(value::columns_fill),
            Some(Val::Slot { test, .. }) => *test != Some(Test::Fixed),
            None => true,
        }
    }
}

/// A limit of the size of a view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Limit {
    Length(Length),
    /// As a percentage, and as a number.
    Part(Length, Length),
    /// As large as the content where there is room for it.
    Hug,
}

impl Limit {
    /// The value of a property of CSS that limits a size.
    pub fn text(&self) -> String {
        match self {
            Self::Length(length) | Self::Part(length, _) => length.text(),
            Self::Hug => "fit-content".into(),
        }
    }

    /// The same for a function that calculates, which can't take the size of the content.
    pub fn in_function(self) -> Option<Length> {
        match self {
            Self::Length(length) | Self::Part(length, _) => Some(length),
            Self::Hug => None,
        }
    }
}

/// The property for a limit that isn't a length.
pub(crate) const fn other_limit(prop: PropId) -> Option<PropId> {
    Some(match prop {
        PropId::MinWidth => PropId::MinWidthSize,
        PropId::MaxWidth => PropId::MaxWidthSize,
        PropId::MinHeight => PropId::MinHeightSize,
        PropId::MaxHeight => PropId::MaxHeightSize,
        _ => return None,
    })
}

/// What is known about the columns of a grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Columns {
    Fit,
    Count(u32),
    /// The program knows it.
    Unknown,
}

/// A number without a unit as text.
pub(crate) fn plain(length: &Length) -> String {
    match length {
        Length::Px(v) => number(*v),
        other => other.text(),
    }
}

/// Whether a constant is there at all.
pub(crate) fn is_none(e: &Expr) -> bool {
    matches!(bare(e).kind, mosaic_ir::ExprKind::None)
}

/// Whether what a value is matters for the classes of a view.
pub(crate) const fn matters(prop: PropId) -> Option<Kinds> {
    kinds(prop)
}
