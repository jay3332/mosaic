//! What a node asks of its parent, once the rules about content, pictures and `fill` are applied.

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind};

use crate::{LayoutStyle, NodeCache, Widths, tree::Flags};

/// How a node treats its children.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Model {
    Row,
    Column,
    Box,
    Grid,
    Flow,
    /// Scrolls sideways.
    ScrollX,
    /// Scrolls up and down.
    ScrollY,
    /// Scrolls both ways.
    ScrollBoth,
    /// A column that hugs, limited by the window.
    Layer,
    /// Placed by the program.
    Custom,
    /// No children that matter to layout.
    Leaf,
}

/// The direction in which a parent shares space among its children.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Main {
    Horizontal,
    Vertical,
    /// Each child has a cell to itself, so `fill` works in both directions.
    Cell,
    /// The program decides.
    Free,
}

impl Model {
    #[inline]
    pub fn of(kind: NodeKind, style: &LayoutStyle) -> Self {
        match kind {
            NodeKind::Row => Self::Row,
            NodeKind::Column => Self::Column,
            NodeKind::Box => Self::Box,
            NodeKind::Grid => Self::Grid,
            NodeKind::Flow => Self::Flow,
            NodeKind::Scroll => match style.axis {
                Axis::Vertical => Self::ScrollY,
                Axis::Horizontal => Self::ScrollX,
                Axis::Both => Self::ScrollBoth,
            },
            NodeKind::Layer => Self::Layer,
            NodeKind::Custom => Self::Custom,
            _ => Self::Leaf,
        }
    }

    #[inline]
    pub fn main(self) -> Main {
        match self {
            Self::Row | Self::Flow | Self::ScrollX => Main::Horizontal,
            Self::Column | Self::ScrollY | Self::ScrollBoth | Self::Layer => Main::Vertical,
            Self::Box | Self::Grid => Main::Cell,
            Self::Custom | Self::Leaf => Main::Free,
        }
    }

    /// Space between children along the main axis. In a layer, `gap` is the distance to its anchor.
    #[inline]
    pub fn gap(self, style: &LayoutStyle) -> f32 {
        if self == Self::Layer {
            0.0
        } else {
            style.gap()
        }
    }

    /// Placement of children along the main axis. Scrolls and layers start at the start.
    #[inline]
    pub fn justify(self, style: &LayoutStyle) -> Justify {
        if self == Self::Layer || self.scrolls() {
            Justify::Start
        } else {
            style.justify
        }
    }

    /// Children have unlimited space along the main axis.
    #[inline]
    pub fn scrolls(self) -> bool {
        matches!(self, Self::ScrollX | Self::ScrollY | Self::ScrollBoth)
    }
}

/// How high a node wants to be.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Tall {
    /// Content height, or the height of the parent where that stretches.
    Auto,
    /// Content height.
    Hug,
    /// Follows from the width.
    ByWidth,
    /// Share of the free space along the main axis, or all of the space across it.
    Fill(f32),
    /// Fixed.
    Px(f32),
    /// Part of the parent, if that has a height of its own.
    Part(f32),
}

/// What a node asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Wants {
    pub x: Extent,
    pub y: Tall,
    /// A picture that takes the space it is given, and has no size of its own.
    pub covers: bool,
    /// A picture that can shrink to nothing.
    pub yields: bool,
}

/// Applies the rules of the language to the extents of a node inside a parent with this main axis.
#[inline]
pub(crate) fn wants(style: &LayoutStyle, cache: &NodeCache, main: Main) -> Wants {
    let (mut x, mut y) = (style.width, style.height);
    if style.fill > 0.0 {
        if matches!(main, Main::Horizontal | Main::Cell) {
            x = Extent::Fill(style.fill);
        }
        if matches!(main, Main::Vertical | Main::Cell) {
            y = Extent::Fill(style.fill);
        }
    }
    let flags = cache.flags.get();
    let has = |f: Flags| flags.only(f) == f;
    let mut covers = false;
    let mut tall = match y {
        Extent::Auto if has(Flags::FILLS_Y) => Tall::Fill(1.0),
        Extent::Auto => Tall::Auto,
        Extent::Hug => Tall::Hug,
        Extent::Fill(w) => Tall::Fill(w.max(0.0)),
        Extent::Px(v) => Tall::Px(v.max(0.0)),
        Extent::Ratio(p) => Tall::Part(p.max(0.0)),
    };
    let own_width = matches!(x, Extent::Auto | Extent::Hug);
    if has(Flags::RATIO) {
        // A picture without `aspect` keeps its own ratio only while its height isn't decided by something else.
        let height = if has(Flags::IMAGE) { y } else { style.height };
        if let (Extent::Px(v), true) = (height, own_width) {
            x = Extent::Px(width_for(
                style,
                cache,
                limit_height(style, cache, v.max(0.0)),
            ));
        }
        if matches!(y, Extent::Auto | Extent::Hug) {
            tall = Tall::ByWidth;
        }
    }
    if has(Flags::IMAGE) && matches!(y, Extent::Fill(_) | Extent::Ratio(_)) {
        covers = true;
        if own_width {
            x = Extent::Fill(1.0);
        }
    }
    if x == Extent::Auto && has(Flags::FILLS_X) {
        x = Extent::Fill(1.0);
    } else if own_width && has(Flags::ICON) && !matches!(x, Extent::Px(_)) {
        // Icons are drawn for their size, so they keep it.
        x = Extent::Px(cache.widths.get().natural);
    }
    // CSS lets pictures shrink where a percentage limits them, and a limit in pixels takes the place of that percentage.
    let yields = is_picture(cache)
        && match x {
            Extent::Ratio(_) => true,
            Extent::Fill(_) if main != Main::Horizontal => true,
            _ => style.max_width.is_nan(),
        };
    Wants {
        x,
        y: tall,
        covers,
        yields,
    }
}

/// Least width of a node whatever is inside it: its border and padding, except that the padding of a scroll scrolls.
#[inline]
pub(crate) fn frame_x(style: &LayoutStyle, cache: &NodeCache) -> f32 {
    if cache.has(Flags::SCROLLS) {
        style.border_x()
    } else {
        style.inset_x()
    }
}

/// Least height of a node whatever is inside it.
#[inline]
pub(crate) fn frame_y(style: &LayoutStyle, cache: &NodeCache) -> f32 {
    if cache.has(Flags::SCROLLS) {
        style.border_y()
    } else {
        style.inset_y()
    }
}

/// Limits a width, border and padding included. A minimum beats a maximum.
#[inline]
pub(crate) fn limit_width(style: &LayoutStyle, cache: &NodeCache, w: f32) -> f32 {
    w.min(style.max_width)
        .max(style.min_width)
        .max(frame_x(style, cache))
}

/// Limits a height, border and padding included. A minimum beats a maximum.
#[inline]
pub(crate) fn limit_height(style: &LayoutStyle, cache: &NodeCache, h: f32) -> f32 {
    h.min(style.max_height)
        .max(style.min_height)
        .max(frame_y(style, cache))
}

/// An `Image` or an `Icon`.
#[inline]
pub(crate) fn is_picture(cache: &NodeCache) -> bool {
    cache.has(Flags::IMAGE) || cache.has(Flags::ICON)
}

/// Width that goes with a height, for a node with a ratio.
pub(crate) fn width_for(style: &LayoutStyle, cache: &NodeCache, height: f32) -> f32 {
    if cache.has(Flags::PICTURE) {
        (height - style.inset_y()).max(0.0) * cache.ratio.get() + style.inset_x()
    } else {
        height * cache.ratio.get()
    }
}

/// Height that goes with a width, for a node with a ratio.
pub(crate) fn height_for(style: &LayoutStyle, cache: &NodeCache, width: f32) -> f32 {
    if cache.has(Flags::PICTURE) {
        (width - style.inset_x()).max(0.0) / cache.ratio.get() + style.inset_y()
    } else {
        width / cache.ratio.get()
    }
}

/// Natural and least width of a node's content, border and padding included, before `min_width` and `max_width`.
#[inline]
pub(crate) fn content_widths(style: &LayoutStyle, cache: &NodeCache, wants: Wants) -> Widths {
    if wants.covers {
        return Widths {
            natural: style.inset_x(),
            least: style.inset_x(),
        };
    }
    let mut w = cache.widths.get();
    if cache.has(Flags::IMAGE.and(Flags::RATIO)) && matches!(wants.y, Tall::Px(_)) {
        w.natural = width_for(style, cache, own_height(style, cache, wants));
    }
    if is_picture(cache) && !wants.yields {
        w.least = w.natural;
    }
    if wants.y != Tall::ByWidth {
        return w;
    }
    // Limits of the height are limits of the width, so that the ratio survives them. Border and padding are such a limit too.
    let mut most = f32::INFINITY;
    if !style.max_height.is_nan() {
        most = width_for(style, cache, style.max_height.max(0.0));
    }
    let floor = width_for(style, cache, style.min_height.max(frame_y(style, cache)));
    Widths {
        natural: w.natural.min(most).max(floor),
        least: if wants.yields {
            w.least
        } else {
            w.least.min(most).max(floor)
        },
    }
}

/// What a node adds to the natural and least width of its parent.
#[inline]
pub(crate) fn contribution(style: &LayoutStyle, cache: &NodeCache, wants: Wants) -> Widths {
    let w = match wants.x {
        Extent::Px(v) => Widths {
            natural: v,
            least: v,
        },
        _ => content_widths(style, cache, wants),
    };
    Widths {
        natural: limit_width(style, cache, w.natural),
        least: limit_width(style, cache, w.least),
    }
}

/// What a node adds to the least width of a cell that is as narrow as its content allows. There, a least width that is set takes the
/// place of that of the content, and pictures give way.
#[inline]
pub(crate) fn least_in_cell(
    style: &LayoutStyle,
    cache: &NodeCache,
    wants: Wants,
    adds: Widths,
) -> f32 {
    if matches!(wants.x, Extent::Px(_)) {
        adds.least
    } else if !style.min_width.is_nan() || is_picture(cache) {
        style.min_width.max(frame_x(style, cache))
    } else {
        adds.least
    }
}

/// Height of a node's content at its current width, border and padding included, before `min_height` and `max_height`.
#[inline]
pub(crate) fn content_height(style: &LayoutStyle, cache: &NodeCache, wants: Wants) -> f32 {
    match wants.y {
        Tall::ByWidth => height_for(style, cache, cache.width.get()),
        _ if wants.covers => style.inset_y(),
        _ => cache.natural_height.get(),
    }
}

/// Height of a node when nothing around it has a say.
#[inline]
pub(crate) fn own_height(style: &LayoutStyle, cache: &NodeCache, wants: Wants) -> f32 {
    limit_height(
        style,
        cache,
        match wants.y {
            Tall::Px(v) => v,
            _ => content_height(style, cache, wants),
        },
    )
}

/// Width of a node that doesn't share its line: in a column, or in a cell.
#[inline]
pub(crate) fn cross_width(
    style: &LayoutStyle,
    cache: &NodeCache,
    wants: Wants,
    space: f32,
    stretch: bool,
) -> f32 {
    let width = match wants.x {
        Extent::Px(v) => v,
        Extent::Ratio(p) => p.max(0.0) * space,
        Extent::Fill(_) => space,
        Extent::Auto if stretch => space,
        _ => {
            let w = content_widths(style, cache, wants);
            w.natural.min(w.least.max(space))
        }
    };
    limit_width(style, cache, width)
}

/// Placement along one axis.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Start,
    Center,
    End,
    Stretch,
    Baseline,
}

impl Place {
    /// Distance from the start edge when `free` is left over; a negative `free` sticks out.
    #[inline]
    pub fn offset(self, free: f32) -> f32 {
        match self {
            Self::Center => free / 2.0,
            Self::End => free,
            _ => 0.0,
        }
    }
}

/// The part of an [`Align`] that places things sideways.
#[inline]
pub(crate) fn sideways(align: Align) -> Place {
    match align {
        Align::Center | Align::Top | Align::Bottom => Place::Center,
        Align::End | Align::TopEnd | Align::BottomEnd => Place::End,
        Align::Stretch => Place::Stretch,
        _ => Place::Start,
    }
}

/// The part of an [`Align`] that places things up and down.
#[inline]
pub(crate) fn up_and_down(align: Align) -> Place {
    match align {
        Align::Center => Place::Center,
        Align::End | Align::BottomStart | Align::Bottom | Align::BottomEnd => Place::End,
        Align::Stretch => Place::Stretch,
        Align::Baseline => Place::Baseline,
        _ => Place::Start,
    }
}

/// `align` of a container, with the default of its kind.
#[inline]
pub(crate) fn align_of(model: Model, style: &LayoutStyle) -> Align {
    match model {
        // Scrolls and layers have no `align`.
        Model::ScrollX | Model::ScrollY | Model::ScrollBoth | Model::Layer => Align::Stretch,
        Model::Row | Model::Flow => style.align.unwrap_or(Align::Center),
        _ => style.align.unwrap_or(Align::Stretch),
    }
}

/// Placement of a child in the height of its row or cell.
#[inline]
pub(crate) fn place_y(align: Align, child: &LayoutStyle, cache: &NodeCache, wants: Wants) -> Place {
    match wants.y {
        Tall::Fill(_) => Place::Stretch,
        // A scroll shows more by being as high as possible, and nothing else in CSS keeps it from being higher than its row.
        Tall::Auto
            if cache.has(Flags::SHRINKS_Y)
                && child.align_self.is_none()
                && child.max_height.is_nan() =>
        {
            Place::Stretch
        }
        y => match up_and_down(child.align_self.unwrap_or(align)) {
            Place::Stretch if y != Tall::Auto => Place::Start,
            // Its height, and so its baseline, may depend on the height of the row.
            Place::Baseline if matches!(y, Tall::Part(_)) => Place::Start,
            place => place,
        },
    }
}
