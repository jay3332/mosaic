//! Which elements a view consists of, and what decides that.

use mosaic_abi::{NodeKind, PropId};

use super::layout::{LIMITS, has_ratio};
use super::length::Length;
use super::state::{Limit, Size, State};

/// Which elements a view consists of. The outermost one is the view itself, as what is around it sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Form {
    /// One element, which also holds the children.
    #[default]
    One,
    /// A container in an element that has the size: a grid whose number of columns follows from its width, or one that cuts what is in it.
    Limited,
    /// Text in an element of its own, which cuts it.
    Cut,
    /// An `<input>` or `<textarea>`, which covers its padding.
    Field,
    /// What is drawn or shown, over an element that has the size.
    Over,
    /// The view, what scrolls, and what holds the children.
    Scroll3,
    /// The view, which scrolls, and what holds the children.
    Scroll2,
    /// The view, and what holds the children and scrolls.
    ScrollSelf,
    /// The view and what scrolls. The only child is a `Column` that stands for what holds the children.
    Around3,
    /// The view, which scrolls. The only child as above.
    Around2,
}

impl Form {
    /// How many elements there are.
    pub const fn count(self) -> usize {
        match self {
            Self::One | Self::Around2 => 1,
            Self::Scroll3 => 3,
            _ => 2,
        }
    }

    /// The names of the elements, where the view means nothing that needs another. A field is an `<input>`, or a `<textarea>` with `multiline`.
    pub const fn elements(self, kind: NodeKind) -> &'static [&'static str] {
        match (kind, self) {
            (NodeKind::Text, Self::Cut) => &["p", "span"],
            (NodeKind::Text, _) => &["p"],
            (NodeKind::Span, _) => &["span"],
            (NodeKind::Image, Self::One) => &["img"],
            (NodeKind::Image, _) => &["div", "img"],
            (NodeKind::Icon, Self::One) => &["svg"],
            (NodeKind::Icon, _) => &["div", "svg"],
            (NodeKind::Canvas, Self::One) => &["canvas"],
            (NodeKind::Canvas, _) => &["div", "canvas"],
            (NodeKind::TextInput, _) => &["div", "input"],
            _ => match self.count() {
                1 => &["div"],
                2 => &["div", "div"],
                _ => &["div", "div", "div"],
            },
        }
    }

    /// The number of the element that the children are in, counted from the outside.
    pub const fn content(self) -> usize {
        self.count() - 1
    }

    pub(crate) const fn is_around(self) -> bool {
        matches!(self, Self::Around2 | Self::Around3)
    }

    /// The number of the element that scrolls.
    pub const fn scroller(self) -> Option<usize> {
        match self {
            Self::Scroll2 | Self::Around2 => Some(0),
            Self::Scroll3 | Self::ScrollSelf | Self::Around3 => Some(1),
            _ => None,
        }
    }
}

/// Whether a view with this size and these limits is a plain `Column`, which can stand for what holds the children of a scroll around it.
pub(crate) fn is_plain_column(kind: NodeKind, state: &State<'_, '_>) -> bool {
    let is_free = |prop: PropId| state.limit(prop).is_none();
    let is_whole = |weight: &Length| weight.known().is_some_and(|w| w >= 1.0);
    kind == NodeKind::Column
        && matches!(state.size(PropId::Width), Size::Auto | Size::Fill(_))
        && match state.size(PropId::Height) {
            Size::Auto | Size::Hug => true,
            Size::Fill(weight) => is_whole(&weight),
            _ => false,
        }
        && !state.is_positive(PropId::Fill)
        && !state.is_positive(PropId::Aspect)
        && !state.has(PropId::AlignSelf)
        && !state.flag(PropId::Clip)
        && state.case(PropId::Sticky).unwrap_or(0) == 0
        && LIMITS.iter().all(|(_, prop)| is_free(*prop))
}

/// Whether a browser finds the number of columns from such limits, whatever the width becomes.
pub(crate) fn has_width_limits(state: &State<'_, '_>) -> bool {
    let set = |prop| state.limit(prop).is_some();
    let has_height_limit = set(PropId::MinHeight) || set(PropId::MaxHeight);
    set(PropId::MinWidth)
        || set(PropId::MaxWidth)
        || state.is_positive(PropId::Aspect) && has_height_limit
}

/// Whether something but the text says how high a text is.
pub(crate) fn has_own_height(state: &State<'_, '_>) -> bool {
    !state.size(PropId::Height).is_own()
        || state.is_positive(PropId::Aspect)
        || state.is_positive(PropId::Fill)
        || state.limit(PropId::MinHeight).is_some()
        || state.limit(PropId::MaxHeight).is_some()
}

/// Whether the limits of the width are lengths, as far as there are any.
pub(crate) fn has_width_in_px(state: &State<'_, '_>) -> bool {
    [PropId::MinWidth, PropId::MaxWidth]
        .iter()
        .all(|prop| matches!(state.limit(*prop), None | Some(Limit::Length(_))))
}

/// Whether the height of an icon is a length whatever is around it. A browser finds others only for an element with an icon in it.
pub(crate) fn has_plain_height(state: &State<'_, '_>) -> bool {
    let height = state.size(PropId::Height);
    let width = state.size(PropId::Width);
    let is_known = (width.is_own() || matches!(width, Size::Px(_))) && has_width_in_px(state);
    !state.is_positive(PropId::Fill)
        && (matches!(height, Size::Px(_)) || height.is_own() && is_known)
}

/// Whether the height of a picture or canvas comes from its cell in a grid, but isn't just that of the cell. Only a row that is written out can be lower
/// than what stands in it.
pub(crate) fn asks_cell(state: &State<'_, '_>, in_written_row: bool) -> bool {
    let height = state.size(PropId::Height);
    let filled = state.is_positive(PropId::Fill);
    let is_whole = filled || matches!(height, Size::Fill(_));
    let has_limit = |prop| state.limit(prop).is_some();
    let has_least = || {
        let mut frame = FRAME.iter().map(|prop| state.length(*prop));
        has_limit(PropId::MinHeight) || frame.any(|length| !length.is_zero())
    };
    is_whole && (has_limit(PropId::MaxHeight) || in_written_row && has_least())
        || !filled && matches!(height, Size::Part(..))
}

/// What is above and below the content of a view.
const FRAME: [PropId; 4] = [
    PropId::PadTop,
    PropId::PadBottom,
    PropId::BorderTop,
    PropId::BorderBottom,
];

/// Whether an image is as large as it is by nature along some axis, so that it can't be over something else.
pub(crate) fn has_own_size(state: &State<'_, '_>) -> bool {
    let height = state.size(PropId::Height);
    match height {
        _ if state.is_positive(PropId::Fill) => false,
        Size::Fill(_) | Size::Part(..) => false,
        Size::Px(_) => !matches!(state.size(PropId::Width), Size::Px(_)),
        Size::Auto | Size::Hug => true,
    }
}

/// Whether the size of the picture in an image says how wide or how high the image is.
pub(crate) fn is_as_large_as_it_is(state: &State<'_, '_>) -> bool {
    let is_given = |prop| {
        matches!(
            state.size(prop),
            Size::Px(_) | Size::Fill(_) | Size::Part(..)
        )
    };
    let sides = [PropId::Width, PropId::Height].map(is_given);
    let known = sides.into_iter().filter(|is_given| *is_given).count();
    let has_ratio = state.is_positive(PropId::Aspect);
    let hugs = LIMITS
        .iter()
        .any(|(_, prop)| state.limit(*prop) == Some(Limit::Hug));
    let is_whole =
        known + usize::from(has_ratio) >= 2 || has_ratio && state.is_positive(PropId::Fill);
    hugs || !is_whole
}

/// Whether the height of a view follows from a width that may be larger than the visible part of a scroll.
pub(crate) fn follows_wide(kind: NodeKind, state: &State<'_, '_>) -> bool {
    has_ratio(kind, state)
        && kind != NodeKind::Icon
        && state.size(PropId::Height).is_own()
        && !state.is_positive(PropId::Fill)
        && matches!(
            state.size(PropId::Width),
            Size::Auto | Size::Hug | Size::Fill(_)
        )
        && !state.has(PropId::AlignSelf)
        && state.limit(PropId::MinWidth).is_none()
        && state.case(PropId::Sticky).unwrap_or(0) == 0
}
