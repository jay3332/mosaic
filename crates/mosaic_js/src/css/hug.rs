//! `.hug` as a limit, said in another way. Firefox doesn't know a height of the content as a limit at all, and the others not everywhere. But 300px high and
//! at most as high as the content is the same as: as high as the content, and at most 300px.

use mosaic_abi::{Align, NodeKind, PropId};

use super::layout::{LINE, has_ratio};
use super::length::Length;
use super::rules::Classes as C;
use super::state::{Limit, Size, State};

/// The size of a view along an axis, and its limits.
#[derive(Clone, Debug)]
pub(crate) struct Along {
    pub size: Size,
    pub least: Option<Limit>,
    pub most: Option<Limit>,
}

/// How large a layer is along an axis, inside of the window.
pub(crate) struct Inside {
    pub along: Along,
    /// Whether it is as large as its content now, in place of the size that it asks for.
    pub hugs: bool,
}

/// How high a view is.
pub(crate) struct Upright {
    pub along: Along,
    /// Whether it is as high as its content now, in place of the height that it asks for.
    pub hugs: bool,
    /// Whether it has to be told that it is at the top.
    pub is_at_top: bool,
    /// Whether it can get less high than its content, if what is in it can.
    pub shrinks: bool,
}

/// All of the room.
pub(crate) fn all() -> Limit {
    Limit::Part(Length::Part(1.0), Length::Px(1.0))
}

fn is_hug(limit: &Option<Limit>) -> bool {
    *limit == Some(Limit::Hug)
}

impl Along {
    fn hugs(&self) -> bool {
        is_hug(&self.least) || is_hug(&self.most)
    }

    /// The same if the content is so large.
    fn known(self, content: Length) -> Self {
        let known = |limit: Option<Limit>| match limit {
            Some(Limit::Hug) => Some(Limit::Length(content.clone())),
            limit => limit,
        };
        Self {
            size: self.size,
            least: known(self.least),
            most: known(self.most),
        }
    }

    /// As large as the content, with what the view asks for as a limit in place of `.hug`. That is `given`, or none if it is the content anyway.
    pub fn swapped(self, given: Option<Limit>) -> Self {
        let (least, most) = match (is_hug(&self.least), is_hug(&self.most)) {
            (false, false) => return self,
            (true, true) => (None, None),
            (false, true) => (self.least, given),
            // A minimum beats a maximum, so there is nothing left that is one.
            (true, false) => (smaller(given, self.most), None),
        };
        Self {
            size: Size::Hug,
            least,
            most,
        }
    }

    fn without(self) -> Self {
        Self {
            size: self.size,
            least: self.least.filter(|limit| *limit != Limit::Hug),
            most: self.most.filter(|limit| *limit != Limit::Hug),
        }
    }
}

/// `given`, but not more than `most`.
fn smaller(given: Option<Limit>, most: Option<Limit>) -> Option<Limit> {
    let given = given?;
    let Some(most) = most.and_then(Limit::in_function) else {
        return Some(given);
    };
    Some(Limit::Length(Length::min([given.in_function()?, most])))
}

fn given(size: &Size) -> Option<Limit> {
    match size {
        Size::Px(length) => Some(Limit::Length(length.clone())),
        Size::Part(percent, part) => Some(Limit::Part(percent.clone(), part.clone())),
        Size::Auto | Size::Hug | Size::Fill(_) => None,
    }
}

/// The width or height of a layer. For a browser `fit-content` goes by the room beside it, wherever it is put. A layer goes by the window.
pub(crate) fn layer(along: Along, fills: bool) -> Inside {
    if !along.hugs() {
        return Inside { along, hugs: false };
    }
    let given = if fills {
        Some(all())
    } else {
        given(&along.size)
    };
    Inside {
        along: along.swapped(given),
        hugs: true,
    }
}

/// The height of a view that isn't a layer. `frame` is its padding and border.
pub(crate) fn upright(
    kind: NodeKind,
    state: &State<'_, '_>,
    along: Along,
    frame: Length,
) -> Upright {
    let parent = state.place.parent;
    let mut out = Upright {
        along,
        hugs: false,
        is_at_top: false,
        shrinks: true,
    };
    if !out.along.hugs() {
        return out;
    }
    let height = out.along.size.clone();
    let (in_row, in_cell) = (parent.has(C::ROW), parent.has(C::CELLS));
    let filled = state.is_positive(PropId::Fill) && !in_row;
    let by_width = has_ratio(kind, state) && height.is_own() && !filled;
    let line = || Length::sum([LINE, frame.clone()]);
    let covers = filled || matches!(height, Size::Fill(_) | Size::Part(..));
    let content = match kind {
        _ if by_width => None,
        NodeKind::Image if covers => Some(frame.clone()),
        NodeKind::Canvas => Some(frame.clone()),
        NodeKind::Icon => Some(line()),
        NodeKind::TextInput if !state.flag(PropId::Multiline) => Some(line()),
        _ => None,
    };
    if let Some(content) = content {
        out.along = out.along.known(content);
        return out;
    }
    let is_natural = kind == NodeKind::Image
        && state.size(PropId::Width).is_own()
        && !state.is_positive(PropId::Aspect);
    if is_natural && !by_width {
        // Its width follows from the height, so the content is as high as the view.
        out.along = out.along.without();
        return out;
    }
    let align = state.case(PropId::AlignSelf);
    let is_free = !parent.has(C::REL) && !by_width;
    let fills = is_free
        && (filled
            || matches!(height, Size::Fill(_))
            || height == Size::Auto && state.inside.fills_y);
    let is_stretched = is_free
        && height == Size::Auto
        && match align {
            Some(align) => (in_row || in_cell) && align == Align::Stretch as u8,
            None if in_row => parent.has(C::STR) || parent.has(C::X),
            None => in_cell && !parent.has(C::AL) && !parent.has(C::AV),
        };
    let (is_least, is_most) = (is_hug(&out.along.least), is_hug(&out.along.most));
    if fills && parent.has(C::OY) && !is_least {
        // It has no say in how high the box is, so nothing can go by how high it would be.
        out.along = out.along.without();
        return out;
    }
    if (fills || is_stretched) && !in_cell {
        if !is_most {
            // It takes a part of what is free, and only the browser knows how much that is.
            return out;
        }
        // The lines of a flow are as high as what is in them.
        let room = (in_row && !parent.has(C::FLOW)).then(all);
        out.along = out.along.swapped(room);
        out.hugs = true;
        out.is_at_top = fills && in_row;
        out.shrinks = !is_least;
    } else if fills || is_stretched {
        out.along = out.along.swapped(Some(all()));
        out.hugs = true;
        let is_low = match align {
            Some(align) => align == Align::Baseline as u8,
            None => parent.has(C::BL),
        };
        out.is_at_top = fills && is_low;
    } else {
        let given = given(&height);
        out.hugs = given.is_some();
        out.shrinks = given.is_none() && !is_least;
        out.along = out.along.swapped(given);
    }
    out
}

/// The width of a view, and whether it can't get narrower in a row. Only pictures are said in another way: for a browser their least width is that of the
/// picture where it is asked for the width of the content, and otherwise 0.
pub(crate) fn across(
    kind: NodeKind,
    state: &State<'_, '_>,
    along: Along,
    frame: Length,
) -> (Along, bool) {
    if !along.hugs() {
        return (along, false);
    }
    let in_row = state.place.parent.has(C::ROW);
    let filled = state.is_positive(PropId::Fill);
    let height = state.size(PropId::Height);
    match kind {
        NodeKind::Icon => {
            let own = Length::sum([LINE, frame]);
            let content = Length::min([Length::Part(1.0), own]);
            return (along.known(content), false);
        }
        NodeKind::Image => {}
        _ => return (along, false),
    }
    let fills_down = filled && !in_row;
    if fills_down || matches!(height, Size::Fill(_) | Size::Part(..)) {
        return (along.known(frame), false);
    }
    let is_least = is_hug(&along.least);
    if in_row && (filled || matches!(along.size, Size::Fill(_))) {
        return (along, false);
    }
    if along.size.is_own() {
        if is_least && !is_hug(&along.most) && matches!(height, Size::Px(_)) {
            // It is as wide as that anyway.
            return (along.without(), false);
        }
        let least = along.least.filter(|_| !is_least);
        let most = Some(all());
        let size = along.size;
        return (Along { size, least, most }, is_least && in_row);
    }
    if !is_least {
        let most = Some(all());
        return (Along { most, ..along }, false);
    }
    let given = given(&along.size).unwrap_or_else(all);
    let along = along.swapped(Some(given));
    let most = Some(all());
    (Along { most, ..along }, false)
}
