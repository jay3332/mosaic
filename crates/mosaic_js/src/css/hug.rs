//! `.hug` as a limit, said in another way. Firefox doesn't know a height of the content as a limit at all, and the others not everywhere. But 300px high and
//! at most as high as the content is the same as: as high as the content, and at most 300px.

use mosaic_abi::{Align, NodeKind, PropId};

use super::layout::{LINE, has_ratio};
use super::length::Length;
use super::rules::Classes as C;
use super::state::{Limit, Size, State};

/// How large a scene is by nature, in px, as in `mosaic_layout`.
pub(crate) const SCENE: (f64, f64) = (320.0, 240.0);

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

/// How wide a view is.
pub(crate) struct Across {
    pub along: Along,
    /// Whether it is as wide as its content now, in place of the width that it asks for.
    pub hugs: bool,
    /// Whether it can't get narrower in a row.
    pub is_rigid: bool,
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
pub(crate) fn layer(mut along: Along, fills: bool, is_across: bool) -> Inside {
    let is_all = |limit: &Limit| matches!(limit, Limit::Part(_, part) if part.known().is_some_and(|part| part >= 1.0));
    let is_free = along.most.as_ref().is_none_or(is_all);
    if is_across && fills && is_hug(&along.least) && is_free {
        // As wide as there is room, and wider if the content can't be so narrow.
        along.most = None;
        return Inside { along, hugs: false };
    }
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
        NodeKind::SceneView => Some(Length::sum([Length::Px(SCENE.1), frame.clone()])),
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

/// The width of a view that isn't a layer. `frame` is its padding and border.
pub(crate) fn across(kind: NodeKind, state: &State<'_, '_>, along: Along, frame: Length) -> Across {
    let parent = state.place.parent;
    let in_row = parent.has(C::ROW);
    let filled = state.is_positive(PropId::Fill);
    let height = state.size(PropId::Height);
    let is_image = kind == NodeKind::Image;
    let covers =
        is_image && (filled && !in_row || matches!(height, Size::Fill(_) | Size::Part(..)));
    let same = |along| Across {
        along,
        hugs: false,
        is_rigid: false,
    };
    if !along.hugs() {
        return same(along);
    }
    if kind == NodeKind::Icon {
        let own = Length::sum([LINE, frame]);
        return same(along.known(Length::min([Length::Part(1.0), own])));
    }
    if covers {
        return same(along.known(frame));
    }
    let (is_least, is_most) = (is_hug(&along.least), is_hug(&along.most));
    let fills = filled
        || matches!(along.size, Size::Fill(_))
        || along.size == Size::Auto && state.inside.fills_x;
    if fills && parent.has(C::OX) && is_most {
        // `width: 100%` would hide how wide the content is from the box. This way the box makes room for it, which it wouldn't have to.
        let most = (!is_least).then(all);
        return Across {
            along: Along {
                size: Size::Hug,
                least: along.least.filter(|_| !is_least),
                most,
            },
            hugs: true,
            is_rigid: false,
        };
    }
    if in_row && fills {
        return same(along);
    }
    // All of the room, which is without end in a horizontal scroll.
    let room = (!parent.has(C::X)).then(all);
    if is_image {
        let in_wide = parent.has(C::Z) && !along.size.is_own();
        let mut out = picture(along, &height, in_row, room);
        if in_wide && out.along.least.is_none() {
            // What isn't given a width in a scroll both ways is as wide as its content at least.
            out.along.least = Some(Limit::Length(Length::ZERO));
        }
        return out;
    }
    if in_row
        && is_least
        && !state.in_given_width
        && let Some(given) = given(&along.size)
    {
        // While a row looks for its natural width, a browser doesn't count such a limit of what is in it. This way it does, but then the view is as
        // wide as its content also where there is no room for that.
        return Across {
            along: along.swapped(Some(given)),
            hugs: true,
            is_rigid: true,
        };
    }
    same(along)
}

/// For a browser the least width of a picture is that of the picture where it is asked for the width of the content, and otherwise 0.
fn picture(along: Along, height: &Size, in_row: bool, room: Option<Limit>) -> Across {
    let (is_least, is_most) = (is_hug(&along.least), is_hug(&along.most));
    let mut out = Across {
        along,
        hugs: false,
        is_rigid: false,
    };
    if out.along.size.is_own() {
        if is_least && !is_most && matches!(height, Size::Px(_)) {
            // It is as wide as that anyway.
            out.along = out.along.without();
            return out;
        }
        out.is_rigid = is_least && in_row;
        out.along = out.along.without();
        if is_most {
            out.along.size = Size::Hug;
        }
        out.along.most = room;
        return out;
    }
    let given = given(&out.along.size).unwrap_or_else(all);
    if is_least {
        out.along = out.along.swapped(Some(given));
        out.along.most = room;
    } else {
        out.along = out.along.swapped(None);
        out.along.most = match room {
            Some(room) => smaller(Some(given), Some(room)),
            None => Some(given),
        };
    }
    out
}
