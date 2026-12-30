//! The kinds of parents, and what a node asks of its parent.

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind};

use crate::LayoutStyle;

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
            NodeKind::Layer | NodeKind::Pin | NodeKind::Backdrop => Self::Layer,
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
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Tall {
    /// Content height, or the height of the parent where that stretches.
    #[default]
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

/// What a node asks for, packed: this is read more often than anything else.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Wants {
    /// The case of the width in the lowest 3 bits, that of the height in the next 3, and then two facts.
    pub cases: u8,
    /// The numbers that go with the cases.
    pub values: (f32, f32),
}

const X: u8 = 7;
const Y: u8 = 7 << 3;
const X_FILL: u8 = 2;
const X_PX: u8 = 3;
const Y_FILL: u8 = 2 << 3;
/// Set in the cases of heights that don't depend on content.
const Y_OWN: u8 = 4 << 3;
const COVERS: u8 = 1 << 6;
const YIELDS: u8 = 1 << 7;

impl Wants {
    /// `covers` is a picture that takes the space it is given, and has no size of its own. `yields` is a picture that can shrink to nothing.
    #[inline]
    pub fn new(x: Extent, y: Tall, covers: bool, yields: bool) -> Self {
        let (x_case, x) = match x {
            Extent::Auto => (0, 0.0),
            Extent::Hug => (1, 0.0),
            Extent::Fill(v) => (2, v),
            Extent::Px(v) => (3, v),
            Extent::Ratio(v) => (4, v),
        };
        let (y_case, y) = match y {
            Tall::Auto => (0, 0.0),
            Tall::Hug => (1, 0.0),
            Tall::Fill(v) => (2, v),
            Tall::Part(v) => (3, v),
            Tall::Px(v) => (4, v),
            Tall::ByWidth => (5, 0.0),
        };
        let facts = if covers { COVERS } else { 0 } | if yields { YIELDS } else { 0 };
        Self {
            cases: x_case | y_case << 3 | facts,
            values: (x, y),
        }
    }

    /// `.auto` both ways, where something inside fills or not.
    #[inline]
    pub fn content(fills_x: bool, fills_y: bool) -> Self {
        Self {
            cases: if fills_x { X_FILL } else { 0 } | if fills_y { Y_FILL } else { 0 },
            values: (1.0, 1.0),
        }
    }

    /// Width.
    #[inline]
    pub fn x(self) -> Extent {
        match self.cases & X {
            0 => Extent::Auto,
            1 => Extent::Hug,
            2 => Extent::Fill(self.values.0),
            3 => Extent::Px(self.values.0),
            _ => Extent::Ratio(self.values.0),
        }
    }

    /// Height.
    #[inline]
    pub fn y(self) -> Tall {
        match (self.cases & Y) >> 3 {
            0 => Tall::Auto,
            1 => Tall::Hug,
            2 => Tall::Fill(self.values.1),
            3 => Tall::Part(self.values.1),
            4 => Tall::Px(self.values.1),
            _ => Tall::ByWidth,
        }
    }

    /// The width is [`Extent::Fill`].
    #[inline]
    pub fn fills_x(self) -> bool {
        self.cases & X == X_FILL
    }

    /// The height is [`Tall::Fill`].
    #[inline]
    pub fn fills_y(self) -> bool {
        self.cases & Y == Y_FILL
    }

    /// `.auto` both ways.
    #[inline]
    pub fn is_content(self) -> bool {
        self.cases == 0
    }

    /// The width is [`Extent::Px`].
    #[inline]
    pub fn is_px_wide(self) -> bool {
        self.cases & X == X_PX
    }

    /// The height is [`Tall::Auto`], [`Tall::Hug`] or [`Tall::Fill`].
    #[inline]
    pub fn is_flexible_height(self) -> bool {
        self.cases & Y <= Y_FILL
    }

    /// The height is [`Tall::Px`] or [`Tall::ByWidth`]: one that percentages inside can refer to.
    #[inline]
    pub fn gives_height(self) -> bool {
        self.cases & Y_OWN != 0
    }

    /// The height, before limits, is the natural height of the content.
    #[inline]
    pub fn hugs_height(self) -> bool {
        self.cases & (Y_OWN | COVERS) == 0
    }

    #[inline]
    pub fn covers(self) -> bool {
        self.cases & COVERS != 0
    }

    #[inline]
    pub fn yields(self) -> bool {
        self.cases & YIELDS != 0
    }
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

/// The same in a `Box`, where `Start` and `End` are the middle of those sides and the corners have names of their own.
#[inline]
pub(crate) fn up_and_down_in_box(align: Align) -> Place {
    match align {
        Align::Start | Align::End => Place::Center,
        _ => up_and_down(align),
    }
}

/// The part that places things sideways in a `Grid`, where only the names of corners and edges say something about that.
#[inline]
pub(crate) fn sideways_in_grid(align: Align) -> Place {
    match align {
        Align::Start | Align::Center | Align::End | Align::Baseline => Place::Stretch,
        _ => sideways(align),
    }
}

/// `align` of a container, with the default of its kind.
#[inline]
pub(crate) fn align_of(model: Model, style: &LayoutStyle) -> Align {
    match model {
        // Scrolls have no `align`.
        Model::ScrollX | Model::ScrollY | Model::ScrollBoth => Align::Stretch,
        Model::Row | Model::Flow => style.align.unwrap_or(Align::Center),
        _ => style.align.unwrap_or(Align::Stretch),
    }
}
