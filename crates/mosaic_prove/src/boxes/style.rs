//! Styles whose values are terms, and which may be one of several.

use mosaic_abi::{Align, Anchor, Axis, Justify, Sticky};
use mosaic_solver::{Formula, Term};

use crate::math::{Cx, is_false, is_true};

/// Alternatives with their conditions, of which exactly one holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Cases<T>(Vec<(FormulaKey, T)>);

/// A formula that can be compared where that matters: only constants are equal.
#[derive(Clone, Debug)]
struct FormulaKey(Formula);

impl PartialEq for FormulaKey {
    fn eq(&self, other: &Self) -> bool {
        matches!((&self.0, &other.0), (Formula::Const(a), Formula::Const(b)) if a == b)
    }
}

impl<T> Cases<T> {
    /// Always the same.
    pub fn one(value: T) -> Self {
        Self(vec![(FormulaKey(Formula::TRUE), value)])
    }

    /// Alternatives, without those that can't be. Their conditions must exclude each other, and one must always hold.
    pub fn new(cases: impl IntoIterator<Item = (Formula, T)>) -> Self {
        let mut kept = Vec::new();
        for (when, case) in cases {
            if is_true(&when) {
                return Self::one(case);
            }
            if !is_false(&when) {
                kept.push((FormulaKey(when), case));
            }
        }
        if let [(when, _)] = &mut kept[..] {
            // The only one that is left.
            when.0 = Formula::TRUE;
        }
        Self(kept)
    }

    /// One of two values.
    pub fn either(when: &Formula, then: T, otherwise: T) -> Self {
        Self::new([(when.clone(), then), (!when, otherwise)])
    }

    /// The alternatives of one of two lists. The one that can't be isn't made.
    pub fn split(
        when: &Formula,
        then: impl FnOnce() -> Self,
        otherwise: impl FnOnce() -> Self,
    ) -> Self {
        if is_true(when) {
            return then();
        }
        if is_false(when) {
            return otherwise();
        }
        let with = |all: Self, when: Formula| {
            all.0
                .into_iter()
                .map(move |(inner, value)| (when.clone() & inner.0, value))
        };
        Self::new(with(then(), when.clone()).chain(with(otherwise(), !when)))
    }

    /// Every alternative with its condition.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&Formula, &T)> + ExactSizeIterator {
        self.0.iter().map(|(when, case)| (&when.0, case))
    }

    /// The only alternative, if there is just one.
    pub fn only(&self) -> Option<&T> {
        match &self.0[..] {
            [(_, value)] => Some(value),
            _ => None,
        }
    }

    /// The same conditions with other values.
    pub fn map<U>(&self, mut f: impl FnMut(&T) -> U) -> Cases<U> {
        Cases(
            self.0
                .iter()
                .map(|(when, case)| (when.clone(), f(case)))
                .collect(),
        )
    }

    /// Alternatives inside alternatives as one list.
    pub fn then<U>(&self, mut f: impl FnMut(&T) -> Cases<U>) -> Cases<U> {
        let mut all = Vec::new();
        for (when, case) in &self.0 {
            for (inner, value) in f(case).0 {
                all.push((when.0.clone() & inner.0, value));
            }
        }
        Cases::new(all)
    }

    /// Whether the alternative that holds is one of these.
    pub fn is(&self, f: impl Fn(&T) -> bool) -> Formula {
        if self.0.iter().all(|(_, case)| f(case)) {
            return Formula::TRUE;
        }
        Formula::or(
            self.0
                .iter()
                .filter(|(_, case)| f(case))
                .map(|(when, _)| when.0.clone()),
        )
    }
}

impl<T: PartialEq> Cases<T> {
    /// Merges alternatives with the same value.
    pub fn merged(self) -> Self {
        let mut kept: Vec<(Formula, T)> = Vec::new();
        for (when, case) in self.0 {
            match kept.iter_mut().find(|(_, old)| *old == case) {
                Some((old, _)) => *old = old.clone() | when.0,
                None => kept.push((when.0, case)),
            }
        }
        Self::new(kept)
    }
}

impl<T: Default> Default for Cases<T> {
    fn default() -> Self {
        Self::one(T::default())
    }
}

/// How large something wants to be along one axis. Numbers are never negative.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Ext {
    /// Follows from the parent or the content.
    #[default]
    Auto,
    /// As large as its content.
    Hug,
    /// A share of the space.
    Fill(Term),
    /// Fixed, in px.
    Px(Term),
    /// A part of the parent.
    Part(Term),
}

/// `min_width` and its relatives: a number that may be unset.
///
/// A limit of a width can also be a part of the space, or as large as the content. [`super::Geometry::limit_x`] makes a length of it.
#[derive(Clone, Debug)]
pub struct Limit {
    /// It is set, whatever it is.
    pub set: Formula,
    /// Its value where it is: a length, or the part.
    pub value: Term,
    /// It is a part of the space. Never for heights.
    pub part: Formula,
    /// It is as large as the content. Never for heights.
    pub hug: Formula,
}

/// The space in which a limit of a width counts.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Within<'a> {
    /// This much.
    Space(&'a Term),
    /// Without end: for the natural width.
    Unlimited,
    /// None: for the least width.
    Nothing,
}

impl Within<'_> {
    /// For the natural or the least width.
    pub fn asked(natural: bool) -> Self {
        if natural {
            Self::Unlimited
        } else {
            Self::Nothing
        }
    }
}

impl Limit {
    /// No limit.
    pub fn unset() -> Self {
        Self::length(Formula::FALSE, Term::zero())
    }

    /// Always this.
    pub fn always(value: Term) -> Self {
        Self::length(Formula::TRUE, value)
    }

    /// This length where it is set.
    pub fn length(set: Formula, value: Term) -> Self {
        Self {
            set,
            value,
            part: Formula::FALSE,
            hug: Formula::FALSE,
        }
    }

    /// Whether it is a length wherever it is set.
    pub fn is_length(&self) -> bool {
        is_false(&self.part) && is_false(&self.hug)
    }

    /// Only where it is a length. A ratio goes by nothing else.
    pub fn lengths(&self) -> Self {
        if self.is_length() {
            return self.clone();
        }
        let other = self.part.clone() | &self.hug;
        Self::length(self.set.clone() & !other, self.value.clone())
    }

    /// The limit where it is set, and `otherwise` elsewhere.
    pub fn or(&self, cx: &mut Cx, otherwise: Term) -> Term {
        cx.ite(&self.set, self.value.clone(), otherwise)
    }

    /// `term`, but at most this.
    pub fn at_most(&self, cx: &mut Cx, term: Term) -> Term {
        if is_false(&self.set) {
            return term;
        }
        let limited = cx.min([term.clone(), self.value.clone()]);
        cx.ite(&self.set, limited, term)
    }

    /// `term`, but at least this.
    pub fn at_least(&self, cx: &mut Cx, term: Term) -> Term {
        if is_false(&self.set) {
            return term;
        }
        let limited = cx.max([term.clone(), self.value.clone()]);
        cx.ite(&self.set, limited, term)
    }
}

impl Default for Limit {
    fn default() -> Self {
        Self::unset()
    }
}

/// A distance on each side. Never negative.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(missing_docs)]
pub struct Sides {
    pub top: Term,
    pub end: Term,
    pub bottom: Term,
    pub start: Term,
}

/// The columns of a grid.
#[derive(Clone, Debug, PartialEq)]
pub enum Tracks {
    /// This many, all equal.
    Count(u16),
    /// As many equal ones as fit.
    Fit {
        /// Each is at least this wide.
        least: Term,
        /// There are never more.
        most: Option<u16>,
        /// Those in which nothing stands are left out.
        fills: bool,
    },
    /// One after another.
    List(Vec<Cases<Ext>>),
}

impl Default for Tracks {
    fn default() -> Self {
        Self::Count(1)
    }
}

/// Everything about a node that layout looks at, as in `mosaic_layout::LayoutStyle`.
#[derive(Clone, Debug)]
#[allow(missing_docs)]
pub struct Style {
    pub width: Cases<Ext>,
    pub height: Cases<Ext>,
    pub min_width: Limit,
    pub max_width: Limit,
    pub min_height: Limit,
    pub max_height: Limit,
    /// 0 without.
    pub fill: Term,
    /// Width divided by height. 0 without.
    pub aspect: Term,
    pub pad: Sides,
    pub border: Sides,
    pub gap: Term,
    pub line_gap: Limit,
    pub columns: Cases<Tracks>,
    /// The first rows of a grid. Those after them are as high as their content.
    pub rows: Cases<Vec<Cases<Ext>>>,
    pub column_span: Cases<u16>,
    pub row_span: Cases<u16>,
    pub align: Cases<Option<Align>>,
    pub align_self: Cases<Option<Align>>,
    pub justify: Cases<Justify>,
    pub axis: Cases<Axis>,
    pub anchor: Cases<Anchor>,
    pub sticky: Cases<Sticky>,
    /// What doesn't fit is cut, so the node can be smaller than its content.
    pub clip: Formula,
    /// A layer that belongs to a view or the pointer, and so doesn't fill the window because something in it fills.
    pub beside: Formula,
    /// Moves the node and what is inside, after layout.
    pub offset_x: Term,
    pub offset_y: Term,
    /// The same as parts of its own size, which are added.
    pub offset_x_part: Term,
    pub offset_y_part: Term,
    /// The view has a direction of its own, and that is from right to left.
    pub rtl: Option<[Formula; 2]>,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            width: Cases::default(),
            height: Cases::default(),
            min_width: Limit::unset(),
            max_width: Limit::unset(),
            min_height: Limit::unset(),
            max_height: Limit::unset(),
            fill: Term::zero(),
            aspect: Term::zero(),
            pad: Sides::default(),
            border: Sides::default(),
            gap: Term::zero(),
            line_gap: Limit::unset(),
            columns: Cases::default(),
            rows: Cases::default(),
            column_span: Cases::one(1),
            row_span: Cases::one(1),
            align: Cases::one(None),
            align_self: Cases::one(None),
            justify: Cases::one(Justify::Start),
            axis: Cases::one(Axis::Vertical),
            anchor: Cases::one(Anchor::Window),
            sticky: Cases::one(Sticky::Off),
            clip: Formula::FALSE,
            beside: Formula::FALSE,
            offset_x: Term::zero(),
            rtl: None,
            offset_y: Term::zero(),
            offset_x_part: Term::zero(),
            offset_y_part: Term::zero(),
        }
    }
}

impl Style {
    /// Padding and border at the start.
    pub fn lead_x(&self) -> Term {
        &self.pad.start + &self.border.start
    }
    /// Padding and border at the top.
    pub fn lead_y(&self) -> Term {
        &self.pad.top + &self.border.top
    }
    /// Padding and border, start and end.
    pub fn inset_x(&self) -> Term {
        self.lead_x() + &self.pad.end + &self.border.end
    }
    /// Padding and border, top and bottom.
    pub fn inset_y(&self) -> Term {
        self.lead_y() + &self.pad.bottom + &self.border.bottom
    }
    pub(crate) fn border_x(&self) -> Term {
        &self.border.start + &self.border.end
    }
    pub(crate) fn border_y(&self) -> Term {
        &self.border.top + &self.border.bottom
    }
}
