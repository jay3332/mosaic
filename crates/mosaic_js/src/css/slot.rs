//! What the program computes for a style: how it becomes text while the program runs, and which classes depend on it.

use std::collections::BTreeSet;

use mosaic_abi::PropId;
use mosaic_ir::{Expr, ExprKind, Program, StmtKind, Ty, TyId};

use super::motion::{Motion, Motions};
use super::text::{color, number, percent, px};
use super::value::{self, Longer, bare, case, float, int, positive};

/// How a value becomes the text of a CSS value. The same text comes out while building, for constants and tokens.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// A length that isn't negative.
    Px,
    /// A length that can be.
    SignedPx,
    /// A length that is unset if it isn't a number.
    Limit,
    /// A part as a percentage that isn't negative.
    Percent,
    /// A percentage that can be.
    SignedPercent,
    /// A number that isn't negative.
    Number,
    /// A number that can be.
    SignedNumber,
    /// A whole number from 1 to 1000.
    Count,
    /// Any whole number.
    Whole,
    /// An angle in degrees.
    Degrees,
    /// Degrees of an icon that may be mirrored: it is turned the other way then.
    IconDegrees,
    /// A color.
    Color,
    /// The word with the number of an enum's case.
    Word(&'static [&'static str]),
    /// `background`. A gradient that goes outward uses the unit `cqmax`.
    Paint(Longer),
    /// `box-shadow`
    Shadow,
    /// `font`
    Font,
    /// `letter-spacing` of a font.
    Tracking,
    /// `font-variant-numeric` of a font.
    Figures,
    /// `font-variant-ligatures` of a font.
    Ligatures,
    /// `grid-template-columns`. While the program runs, it isn't asked for those of which as many as fit.
    Columns,
    /// The number of columns.
    ColumnCount,
    /// The greatest number of columns, and a large one if there is none.
    MostColumns,
    /// `grid-template-rows`
    Rows,
    /// How much wider an icon is drawn, for a `bool` that says whether it can be mirrored.
    Flip,
    /// `white-space-collapse` for a text that has something behind it.
    Spaces,
    /// Time, easing and delay.
    Motion,
    /// The same of a part of `Motions`.
    PartMotion(mosaic_abi::Part),
}

impl Format {
    /// The text of a custom property for a value that is missing. No distance is one of 0, which can also be a part of something longer.
    pub(crate) fn unset(&self) -> &'static str {
        match self {
            Self::Px | Self::SignedPx => "0px",
            Self::SignedPercent => "0%",
            // `fit` and the styles of borders begin with the first word, and in browsers with another one.
            Self::Word([first @ ("cover" | "solid"), ..]) => first,
            _ => "initial",
        }
    }
}

/// Which part of a value is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// All of it.
    Whole,
    /// What the case of an enum holds.
    Payload,
    /// The second thing that it holds.
    Second,
    /// `stroke` of an `IconData`.
    IconStroke,
    /// `fill_rule` of an `IconData`.
    IconRule,
    /// `mirrored` of an `IconData`.
    IconMirrored,
    /// `line` of a `Font`.
    FontLine,
}

/// A part of a value as text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reading {
    /// Which part.
    pub part: Part,
    /// How it is written.
    pub format: Format,
}

impl Part {
    fn script(self) -> &'static str {
        match self {
            Self::Whole => "",
            Self::Payload => "._0",
            Self::Second => "._1",
            Self::IconStroke => ".$stroke",
            Self::IconRule => ".$fill_rule",
            Self::IconMirrored => ".$mirrored",
            Self::FontLine => ".$line",
        }
    }

    /// The part of a constant.
    pub(crate) fn of(self, e: &Expr) -> &Expr {
        let e = bare(e);
        let part = match self {
            Self::Whole => None,
            Self::Payload => case(e).and_then(|(_, parts)| parts.first()),
            Self::Second => case(e).and_then(|(_, parts)| parts.get(1)),
            Self::IconStroke => value::parts(e).get(3),
            Self::IconRule => value::parts(e).get(4),
            Self::IconMirrored => value::parts(e).get(5),
            Self::FontLine => value::parts(e).get(2),
        };
        part.map_or(e, bare)
    }
}

impl Reading {
    pub(crate) const fn new(part: Part, format: Format) -> Self {
        Self { part, format }
    }

    /// How the color in `Paint.solid(color)` is written where this writes a paint. A color alone needs none of what knows gradients and
    /// pictures.
    pub(crate) fn of_solid(&self) -> Option<Self> {
        let is_paint = matches!((self.part, &self.format), (Part::Whole, Format::Paint(_)));
        is_paint.then(|| Self::new(Part::Whole, Format::Color))
    }

    /// The text for a constant. `None` is unset.
    pub(crate) fn constant(&self, e: &Expr, address: &dyn Fn(&str) -> String) -> Option<String> {
        if matches!(bare(e).kind, ExprKind::None) {
            return None;
        }
        let e = self.part.of(e);
        Some(match &self.format {
            Format::Px => px(positive(float(e))),
            Format::SignedPx => px(float(e)),
            Format::Limit => {
                if float(e).is_nan() {
                    return None;
                }
                px(positive(float(e)))
            }
            Format::Percent => percent(positive(float(e))),
            Format::SignedPercent => percent(float(e)),
            Format::Number => number(positive(float(e))),
            Format::SignedNumber => number(float(e)),
            Format::Count => int(e).clamp(1, 1000).to_string(),
            Format::Whole => int(e).to_string(),
            Format::Degrees => match number(float(e)).as_str() {
                "0" => "0deg".into(),
                n => format!("{n}deg"),
            },
            Format::IconDegrees => match number(float(e)).as_str() {
                "0" => "0deg".into(),
                n => icon_degrees(n),
            },
            Format::Color => color(value::rgba(e)),
            Format::Word(words) => {
                let case = case(e).map_or(0, |(case, _)| case as usize);
                (*words.get(case)?).into()
            }
            Format::Paint(longer) => value::paint(e, *longer, address),
            Format::Shadow => value::shadow(e),
            Format::Font => value::font(e),
            Format::Tracking => value::tracking(e),
            Format::Figures => figures(value::tabular(e)).into(),
            Format::Ligatures => ligatures(value::ligatures(e)).into(),
            Format::Columns => value::columns(e).0,
            Format::ColumnCount => value::columns(e).1.to_string(),
            Format::MostColumns => value::most_columns(e)
                .unwrap_or(value::NO_LIMIT)
                .to_string(),
            Format::Rows => value::rows(e),
            Format::Flip => if value::boolean(e) { FLIPPED } else { "1" }.into(),
            Format::Spaces => {
                let text = value::string(e);
                if !text.contains(' ') {
                    return None;
                }
                spaces(has_own_spaces(text)).into()
            }
            Format::Motion => Motion::new(e).text(),
            Format::PartMotion(part) => Motions::new(e, None).of(*part).text(),
        })
    }

    /// The text as JavaScript, for a value that is in `value`: a name, or an expression that can stand in front of a dot. `uses` is called with
    /// the name of each function of the runtime that is needed.
    pub fn script(&self, value: &str, uses: &mut dyn FnMut(&'static str)) -> String {
        let v = format!("{value}{}", self.part.script());
        let mut call = |name: &'static str, more: &str| {
            uses(name);
            format!("{name}({v}{more})")
        };
        match &self.format {
            Format::Px => call("lengthText", ""),
            Format::Limit => call("limitText", ""),
            Format::SignedPx => format!("{v}+'px'"),
            Format::Percent => call("partText", ""),
            Format::SignedPercent => format!("{v}*100+'%'"),
            Format::Number => format!("{v}>0?{v}:0"),
            Format::SignedNumber | Format::Whole => v,
            Format::Count => format!("Math.min(Math.max({v},1),1e3)"),
            Format::Degrees => format!("{v}+'deg'"),
            Format::IconDegrees => format!("'{}'", icon_degrees(&format!("'+{v}+'"))),
            Format::Color => call("hex", ""),
            Format::Word(words) => {
                let apart = if words.iter().any(|w| w.contains(' ')) {
                    "|"
                } else {
                    " "
                };
                format!("'{}'.split('{apart}')[{v}]", words.join(apart))
            }
            Format::Paint(longer) => match longer {
                Longer::Px(side) => call("paintText", &format!(",{}", f32::from_bits(*side))),
                Longer::Asked => call("paintText", ""),
                Longer::Guessed => call("paintText", ",0"),
            },
            Format::Shadow => call("shadowText", ""),
            Format::Font => call("fontText", ""),
            Format::Tracking => format!("{v}.$tracking+'px'"),
            Format::Figures => format!("{v}.$tabular?'tabular-nums':'normal'"),
            Format::Ligatures => format!("{v}.$ligatures?'normal':'none'"),
            Format::Columns => call("columnsText", ""),
            Format::ColumnCount => call("columnCount", ""),
            Format::MostColumns => format!("{v}>0?Math.min({v},{n}):{n}", n = value::NO_LIMIT),
            Format::Rows => call("rowsText", ""),
            Format::Flip => format!("{v}?'{FLIPPED}':1"),
            Format::Spaces => {
                format!(
                    "/{OWN_SPACES}/.test({v})?'{}':'{}'",
                    spaces(true),
                    spaces(false)
                )
            }
            Format::Motion => call("motionText", ""),
            Format::PartMotion(part) => call("motionText", &format!(",{}", *part as u8)),
        }
    }
}

/// An icon is turned first and mirrored then. A browser does it the other way round, so there it is turned the other way.
pub(crate) fn icon_degrees(degrees: &str) -> String {
    format!("calc(var(--flip,1)*{degrees}deg)")
}

/// -1 where the page runs from right to left.
const FLIPPED: &str = "var(--dir,1)";

const fn figures(tabular: bool) -> &'static str {
    if tabular { "tabular-nums" } else { "normal" }
}

const fn ligatures(on: bool) -> &'static str {
    if on { "normal" } else { "none" }
}

/// Finds a text that would be another one if a browser left out spaces at the ends of lines, because it also does that at both ends of the text,
/// and makes one of several and of a tab.
const OWN_SPACES: &str = r"^ | $|\t| [ \n]|\n ";

/// The same as [`OWN_SPACES`].
fn has_own_spaces(text: &str) -> bool {
    let has = |part| text.contains(part);
    text.starts_with(' ') || text.ends_with(' ') || ["\t", "  ", " \n", "\n "].into_iter().any(has)
}

const fn spaces(are_kept: bool) -> &'static str {
    if are_kept {
        "preserve"
    } else {
        "preserve-breaks"
    }
}

/// Something about a value that decides which rules apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Test {
    /// It is there and true.
    True,
    /// It is a `bool`, and false.
    False,
    /// It is `none`.
    None,
    /// It is a number above 0.
    Positive,
    /// It is a number that isn't above 0, or not a number.
    Zero,
    /// It is a number above 1.
    Many,
    /// It is a number that isn't.
    One,
    /// It is this case of an enum whose cases hold something.
    Tag(u8),
    /// It is this case of an enum whose cases hold nothing.
    Case(u8),
    /// It is there, whatever it is.
    Some,
    /// It is a color that can be seen.
    Seen,
    /// It is one that can't.
    Clear,
    /// `Tracks`: a list of columns none of which takes what is free. As many as fit are `Tag(1)` and `Tag(3)`.
    Fixed,
    /// Anything else, but those.
    Shared,
    /// Rows of which one takes what is free.
    Sharing,
    /// Rows of which none does.
    Hugging,
    /// The stroke of an `IconData` is above 0.
    Stroked,
    /// It isn't.
    Filled,
}

impl Test {
    /// Whether the two can't be true for the same value.
    pub(crate) fn excludes(self, other: Self) -> bool {
        let is_pair = |a: Self, b: Self| (self, other) == (a, b) || (self, other) == (b, a);
        match (self, other) {
            (Self::Tag(a), Self::Tag(b)) | (Self::Case(a), Self::Case(b)) => a != b,
            // `none` isn't above 0 either.
            (Self::None, Self::Zero) | (Self::Zero, Self::None) => false,
            (Self::None, other) | (other, Self::None) => other != Self::None,
            _ => {
                is_pair(Self::True, Self::False)
                    || is_pair(Self::Positive, Self::Zero)
                    || is_pair(Self::Many, Self::One)
                    || is_pair(Self::Seen, Self::Clear)
                    || is_pair(Self::Stroked, Self::Filled)
                    || is_pair(Self::Fixed, Self::Shared)
                    || is_pair(Self::Fixed, Self::Tag(value::FIT))
                    || is_pair(Self::Shared, Self::Tag(value::FIT))
                    || is_pair(Self::Fixed, Self::Tag(value::FILL))
                    || is_pair(Self::Shared, Self::Tag(value::FILL))
                    || is_pair(Self::Sharing, Self::Hugging)
            }
        }
    }

    /// Whether a constant passes. `None` if that can't be seen, as for tokens.
    pub(crate) fn holds(self, e: &Expr) -> Option<bool> {
        let e = bare(e);
        if matches!(e.kind, ExprKind::None) {
            return Some(self == Self::None);
        }
        if let (Some((case, _)), Self::Tag(tag)) = (value::token_in(e), self) {
            return Some(case == u32::from(tag));
        }
        mosaic_ir::style::Constant::new(e)?;
        let stroke = || float(Part::IconStroke.of(e)) > 0.0;
        Some(match self {
            Self::None => is_no_length(e),
            Self::Some => !is_no_length(e),
            Self::True => value::boolean(e),
            Self::False => !value::boolean(e),
            Self::Positive => float(e) > 0.0,
            Self::Zero => float(e).is_nan() || float(e) <= 0.0,
            Self::Many => value::int(e) > 1,
            Self::One => value::int(e) <= 1,
            Self::Seen => value::rgba(e) & 0xff != 0,
            Self::Clear => value::rgba(e) & 0xff == 0,
            Self::Tag(tag) | Self::Case(tag) => case(e)?.0 == u32::from(tag),
            Self::Fixed => !value::columns_fill(e),
            Self::Shared => value::columns_fill(e) && !matches!(case(e), Some((1 | 3, _))),
            Self::Sharing => value::rows_fill(e),
            Self::Hugging => !value::rows_fill(e),
            Self::Stroked => stroke(),
            Self::Filled => !stroke(),
        })
    }

    /// The test as JavaScript, for a value as in [`Reading::script`].
    pub fn script(self, value: &str) -> String {
        match self {
            Self::True => value.into(),
            Self::False => format!("{value}===false"),
            Self::None => format!("{value}===void 0"),
            Self::Some => format!("{value}!==void 0"),
            Self::Positive => format!("{value}>0"),
            Self::Zero => format!("!({value}>0)"),
            Self::Many => format!("{value}>1"),
            Self::One => format!("{value}<=1"),
            // Neither of them is true for `undefined`.
            Self::Seen => format!("{value}%256>0"),
            Self::Clear => format!("{value}%256===0"),
            Self::Tag(tag) => format!("{value}?._tag==={tag}"),
            Self::Case(case) => format!("{value}==={case}"),
            Self::Fixed => {
                format!("{value}?._tag===2&&{value}._0[0]&&{value}._0.every(c=>c._tag-2)")
            }
            Self::Shared => {
                format!("{value}?._tag===0||{value}?._tag===2&&{value}._0.some(c=>c._tag===2)")
            }
            Self::Sharing => format!("{value}?._0.some(c=>c._tag===2)"),
            Self::Hugging => format!("{value}?._0.some(c=>c._tag===2)===false"),
            Self::Stroked => format!("{value}.$stroke>0"),
            Self::Filled => format!("!({value}.$stroke>0)"),
        }
    }
}

/// Along which lines the values of a property differ in what they mean for the classes of a view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kinds {
    /// `Extent`
    Extent,
    /// `Tracks`
    Tracks,
    /// `Tracks`, for rows.
    Rows,
    /// Enums whose cases hold nothing.
    Cases,
    Bool,
    /// Numbers for which 0 means that there is none.
    Positive,
    /// How many columns something is across.
    Many,
    /// Limits, which can be missing.
    Optional,
    /// Colors, which can be missing, or leave nothing on the screen.
    Color,
    Stroke,
}

pub(crate) const fn kinds(prop: PropId) -> Option<Kinds> {
    use PropId as P;
    Some(match prop {
        P::Width | P::Height => Kinds::Extent,
        P::MinWidthSize | P::MaxWidthSize | P::MinHeightSize | P::MaxHeightSize => Kinds::Extent,
        P::Columns => Kinds::Tracks,
        P::Rows => Kinds::Rows,
        P::AlignSelf
        | P::Align
        | P::Sticky
        | P::Overflow
        | P::Axis
        | P::Wrap
        | P::TextDirection
        | P::Anchor
        | P::BorderTopStyle
        | P::BorderEndStyle
        | P::BorderBottomStyle
        | P::BorderStartStyle => Kinds::Cases,
        P::Clip
        | P::Underline
        | P::Strikethrough
        | P::Selectable
        | P::HoverOnly
        | P::Mirror
        | P::Multiline
        | P::Lazy => Kinds::Bool,
        P::Fill | P::Aspect | P::MaxLines => Kinds::Positive,
        P::ColumnSpan => Kinds::Many,
        P::MinWidth | P::MaxWidth | P::MinHeight | P::MaxHeight | P::LineGap => Kinds::Optional,
        // Without one the lines are those of the data.
        P::StrokeWidth => Kinds::Optional,
        // Without one it is that of the view around, which a custom property that isn't valid wouldn't be.
        P::FocusRing => Kinds::Color,
        P::Data => Kinds::Stroke,
        _ => return None,
    })
}

/// The number of cases of enums that properties have, as far as [`Kinds::Cases`] needs them.
fn cases(prop: PropId) -> u8 {
    match prop {
        PropId::AlignSelf | PropId::Align => 11,
        PropId::Sticky => 5,
        PropId::Anchor => 15,
        PropId::TextDirection => 2,
        _ => 3,
    }
}

/// What a value can be.
pub(crate) fn tests(
    program: &Program,
    prop: PropId,
    kinds: Kinds,
    e: &Expr,
    token: &dyn Fn(mosaic_ir::TokenId) -> Vec<Expr>,
) -> BTreeSet<Test> {
    let mut out = BTreeSet::new();
    each_result(e, &mut |e| match &e.kind {
        ExprKind::Token(id) => {
            for value in token(*id) {
                out.extend(test(kinds, &value));
            }
        }
        _ => match test(kinds, e) {
            Some(test) => {
                out.insert(test);
            }
            None => any(program, prop, kinds, e.ty, &mut out),
        },
    });
    // The class for a `bool` needs no opposite one.
    out
}

/// What a constant is, or something that shows as much of itself. `None` if that isn't known.
pub(crate) fn test(kinds: Kinds, e: &Expr) -> Option<Test> {
    let inner = bare(e);
    if matches!(inner.kind, ExprKind::None) {
        return Some(Test::None);
    }
    let is_constant = mosaic_ir::style::Constant::new(inner).is_some();
    let positive = |test: bool| if test { Test::Positive } else { Test::Zero };
    Some(match kinds {
        Kinds::Extent => match &inner.kind {
            ExprKind::Variant(case, _) => Test::Tag(*case as u8),
            _ if is_constant => Test::Tag(LENGTH),
            _ => return None,
        },
        Kinds::Tracks => match &inner.kind {
            ExprKind::Variant(tag @ (1 | 3), _) => Test::Tag(*tag as u8),
            ExprKind::Variant(2, parts) => match &parts[0].kind {
                ExprKind::List(columns) if columns.iter().all(|c| case(c).is_some()) => {
                    if value::columns_fill(inner) {
                        Test::Shared
                    } else {
                        Test::Fixed
                    }
                }
                _ => return None,
            },
            ExprKind::Variant(..) => Test::Shared,
            _ if is_constant => Test::Shared,
            _ => return None,
        },
        Kinds::Rows => match &inner.kind {
            ExprKind::Variant(_, parts) => match &parts.first()?.kind {
                ExprKind::List(rows) if rows.iter().all(|r| case(r).is_some()) => {
                    if value::rows_fill(inner) {
                        Test::Sharing
                    } else {
                        Test::Hugging
                    }
                }
                _ => return None,
            },
            _ => return None,
        },
        Kinds::Cases => Test::Case(case(inner)?.0 as u8),
        _ if !is_constant => return None,
        Kinds::Bool => {
            if value::boolean(inner) {
                Test::True
            } else {
                Test::False
            }
        }
        Kinds::Positive => positive(float(inner) > 0.0),
        Kinds::Many if value::int(inner) > 1 => Test::Many,
        Kinds::Many => Test::One,
        Kinds::Optional if is_no_length(inner) => Test::None,
        Kinds::Optional => Test::Some,
        Kinds::Color if value::rgba(inner) & 0xff == 0 => Test::Clear,
        Kinds::Color => Test::Seen,
        Kinds::Stroke => {
            if float(Part::IconStroke.of(inner)) > 0.0 {
                Test::Stroked
            } else {
                Test::Filled
            }
        }
    })
}

/// Whether a constant says that a limit isn't a length, but a percentage, the size of the content or nothing.
fn is_no_length(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Const(mosaic_ir::Const::Float(length)) if length.is_nan())
}

/// The case of `Extent` that a number is.
const LENGTH: u8 = 3;

/// Everything that a value of a type can be.
fn any(program: &Program, prop: PropId, kinds: Kinds, ty: TyId, out: &mut BTreeSet<Test>) {
    let ty = underlying(program, ty);
    if let Ty::Optional(inner) = program.types.get(ty) {
        out.insert(Test::None);
        any(program, prop, kinds, *inner, out);
        return;
    }
    match kinds {
        Kinds::Extent if !matches!(program.types.get(ty), Ty::Enum(..)) => {
            out.insert(Test::Tag(LENGTH));
        }
        Kinds::Extent => out.extend((0..5).map(Test::Tag)),
        Kinds::Tracks if !matches!(program.types.get(ty), Ty::Enum(..)) => {
            out.insert(Test::Shared);
        }
        Kinds::Tracks => out.extend([
            Test::Shared,
            Test::Tag(value::FIT),
            Test::Tag(value::FILL),
            Test::Fixed,
        ]),
        Kinds::Rows => out.extend([Test::Sharing, Test::Hugging]),
        Kinds::Cases => out.extend((0..cases(prop)).map(Test::Case)),
        Kinds::Bool => out.extend([Test::True, Test::False]),
        Kinds::Positive => out.extend([Test::Positive, Test::Zero]),
        Kinds::Many => out.extend([Test::Many, Test::One]),
        Kinds::Optional => {
            out.insert(Test::Some);
        }
        Kinds::Color => out.extend([Test::Seen, Test::Clear]),
        Kinds::Stroke => out.extend([Test::Stroked, Test::Filled]),
    }
}

/// The type that a refinement is of.
pub(crate) fn underlying(program: &Program, mut ty: TyId) -> TyId {
    while let Ty::Refined(id) = program.types.get(ty) {
        ty = program.refined[*id].base;
    }
    ty
}

/// Calls `f` with every expression whose value can be that of `e`: both sides of an `if`, the ends of a `match`.
pub fn each_result<'e>(e: &'e Expr, f: &mut dyn FnMut(&'e Expr)) {
    match &e.kind {
        ExprKind::If(_, then, Some(or_else)) => {
            each_result(then, f);
            each_result(or_else, f);
        }
        ExprKind::Match(_, arms) if !arms.is_empty() => {
            arms.iter().for_each(|arm| each_result(&arm.body, f));
        }
        ExprKind::Block(stmts, Some(value))
            if !stmts.iter().any(|s| matches!(s.kind, StmtKind::Return(_))) =>
        {
            each_result(value, f);
        }
        ExprKind::Some(inner)
        | ExprKind::Convert(mosaic_ir::Conversion::Wrap | mosaic_ir::Conversion::Refine, inner) => {
            each_result(inner, f);
        }
        _ => f(e),
    }
}

#[cfg(test)]
mod tests {
    use mosaic_ir::builder::float;

    use super::*;

    /// The style sheet has a class for a limit that is a length. The script may not set it where the limit is `.auto` or a percentage, which would
    /// make the limit 0.
    #[test]
    fn a_limit_that_is_no_length_is_none() {
        for (length, is_there) in [(f64::NAN, false), (0.0, true), (90.0, true)] {
            let limit = float(length);
            assert_eq!(Test::Some.holds(&limit), Some(is_there), "{length}");
            assert_eq!(Test::None.holds(&limit), Some(!is_there), "{length}");
            let wanted = if is_there { Test::Some } else { Test::None };
            assert_eq!(test(Kinds::Optional, &limit), Some(wanted), "{length}");
        }
    }
}
