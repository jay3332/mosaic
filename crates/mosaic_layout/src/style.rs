//! What a node asks for.

use std::sync::Arc;

use mosaic_abi::{Align, Axis, Extent, Justify, NodeKind, Sticky};

use crate::{Limit, tree::length};

/// Lengths along the four edges of a box. `start` and `end` follow the writing direction.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Edges {
    /// Top edge.
    pub top: f32,
    /// End edge.
    pub end: f32,
    /// Bottom edge.
    pub bottom: f32,
    /// Start edge.
    pub start: f32,
}

impl Edges {
    /// Nothing on any edge.
    pub const ZERO: Self = Self::all(0.0);

    /// The same on every edge.
    pub const fn all(v: f32) -> Self {
        Self {
            top: v,
            end: v,
            bottom: v,
            start: v,
        }
    }

    /// `x` at the start and end, `y` at the top and bottom.
    pub const fn xy(x: f32, y: f32) -> Self {
        Self {
            top: y,
            end: x,
            bottom: y,
            start: x,
        }
    }

    fn map(self, x: impl Fn(f32) -> f32, y: impl Fn(f32) -> f32) -> Self {
        Self {
            top: y(self.top),
            end: x(self.end),
            bottom: y(self.bottom),
            start: x(self.start),
        }
    }
}

/// Columns of a `Grid`.
#[derive(Clone, PartialEq, Debug)]
pub enum Tracks {
    /// This many equal columns.
    Count(u16),
    /// As many equal columns as fit.
    Fit {
        /// Each is at least this wide.
        least: f32,
        /// There are never more. [`Tracks::NO_LIMIT`] is as good as no limit.
        most: u16,
        /// Those in which nothing stands are left out.
        fills: bool,
    },
    /// One entry per column: [`Extent::Px`], [`Extent::Fill`] for `fr`, and anything else for `.hug`.
    List(Arc<[Extent]>),
}

impl Tracks {
    /// The greatest number of columns that there can be.
    pub const NO_LIMIT: u16 = u16::MAX;
}

impl Default for Tracks {
    fn default() -> Self {
        Self::Count(1)
    }
}

/// Everything layout needs to know about a node besides its kind, children and content.
///
/// Lengths are in px. NaN means "not set" where a field says so. Negative lengths count as 0.
#[derive(Clone, PartialEq, Debug)]
pub struct LayoutStyle {
    /// Width.
    pub width: Extent,
    /// Height.
    pub height: Extent,
    /// Least width. When set, it also replaces the least content width as the limit for shrinking.
    pub min_width: Limit,
    /// Greatest width.
    pub max_width: Limit,
    /// Least height.
    pub min_height: Limit,
    /// Greatest height.
    pub max_height: Limit,
    /// Weight for filling the parent's main axis; 0 or NaN is off.
    pub fill: f32,
    /// Width divided by height; 0 or NaN is unset.
    pub aspect: f32,
    /// Space inside the border.
    pub pad: Edges,
    /// How much of [`Self::pad`] at the top and bottom stands for content that isn't there. As with content, the node can be less high than that.
    pub loose: f32,
    /// Thickness of the border.
    pub border: Edges,
    /// Space between children. In a `Layer`, space between the layer and its anchor, which layout ignores.
    pub gap: f32,
    /// Space between the lines of a `Flow` or the rows of a `Grid`; NaN uses `gap`.
    pub line_gap: f32,
    /// Columns of a `Grid`.
    pub columns: Tracks,
    /// The first rows of a `Grid`, with entries as in [`Tracks::List`]. Those after them hug. Hardly any view has them, so they take one word:
    /// with two, a style would be larger than 128 bytes, and those are copied by a call.
    pub rows: Option<Arc<Vec<Extent>>>,
    /// Grid columns covered. More than there are is all of them.
    pub column_span: u16,
    /// Grid rows covered.
    pub row_span: u16,
    /// Placement of children across the main axis, or both ways in a `Box`. In a `Grid` some of them are only about the height. `None` is the
    /// kind's default.
    pub align: Option<Align>,
    /// Overrides the parent's `align`.
    pub align_self: Option<Align>,
    /// Placement of children along the main axis.
    pub justify: Justify,
    /// Direction of a `Scroll`.
    pub axis: Axis,
    /// Edge of the enclosing `Scroll` to stick to.
    pub sticky: Sticky,
    /// What doesn't fit is cut, so the node can be smaller than its content. Means nothing for pictures.
    pub clip: bool,
    /// A `Layer` that belongs to a view, or to the pointer, and not to the window. Such a layer doesn't fill the window because something in it
    /// fills.
    pub beside: bool,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            width: Extent::Auto,
            height: Extent::Auto,
            min_width: Limit::NONE,
            max_width: Limit::NONE,
            min_height: Limit::NONE,
            max_height: Limit::NONE,
            fill: 0.0,
            aspect: 0.0,
            pad: Edges::ZERO,
            loose: 0.0,
            border: Edges::ZERO,
            gap: 0.0,
            line_gap: f32::NAN,
            columns: Tracks::Count(1),
            rows: None,
            column_span: 1,
            row_span: 1,
            align: None,
            align_self: None,
            justify: Justify::Start,
            axis: Axis::Vertical,
            sticky: Sticky::Off,
            clip: false,
            beside: false,
        }
    }
}

impl LayoutStyle {
    /// Padding and border at the start edge.
    #[inline]
    pub(crate) fn lead_x(&self) -> f32 {
        length(self.pad.start) + length(self.border.start)
    }

    /// Padding and border at the top edge.
    #[inline]
    pub(crate) fn lead_y(&self) -> f32 {
        length(self.pad.top) + length(self.border.top)
    }

    /// Padding and border at the start and end edges together.
    #[inline]
    pub(crate) fn inset_x(&self) -> f32 {
        self.lead_x() + length(self.pad.end) + length(self.border.end)
    }

    /// Padding and border at the top and bottom edges together.
    #[inline]
    pub(crate) fn inset_y(&self) -> f32 {
        self.lead_y() + length(self.pad.bottom) + length(self.border.bottom)
    }

    /// Space between children.
    #[inline]
    pub(crate) fn gap(&self) -> f32 {
        length(self.gap)
    }

    /// Space between lines or rows.
    #[inline]
    pub(crate) fn line_gap(&self) -> f32 {
        if self.line_gap.is_nan() {
            self.gap()
        } else {
            length(self.line_gap)
        }
    }

    /// The rows of a `Grid` that are written out.
    #[inline]
    pub(crate) fn rows(&self) -> &[Extent] {
        self.rows.as_ref().map_or(&[], |rows| rows.as_slice())
    }

    /// The width of the border alone.
    #[inline]
    pub(crate) fn border_x(&self) -> f32 {
        length(self.border.start) + length(self.border.end)
    }

    /// The height of the border alone.
    #[inline]
    pub(crate) fn border_y(&self) -> f32 {
        length(self.border.top) + length(self.border.bottom)
    }

    /// Has no limits and no `align_self`.
    #[inline]
    pub(crate) fn is_free(&self) -> bool {
        // Without branches, because this is asked for every node.
        let limits = [
            self.min_width,
            self.max_width,
            self.min_height,
            self.max_height,
        ];
        limits.iter().fold(true, |all, v| all & !v.is_set()) & self.align_self.is_none()
    }

    /// Has no border and no padding.
    #[inline]
    pub(crate) fn is_bare(&self) -> bool {
        let edges = [
            self.pad.top,
            self.pad.end,
            self.pad.bottom,
            self.pad.start,
            self.border.top,
            self.border.end,
            self.border.bottom,
            self.border.start,
        ];
        edges.iter().fold(0, |bits, v| bits | v.to_bits()) == 0
    }

    /// The style with every length rounded to whole cells, for terminals. Apply it before giving the style to layout.
    ///
    /// Lengths round to the nearest cell, halves up. A border that is there at all takes at least one cell, because
    /// a terminal draws it with characters. A size that isn't 0 doesn't become 0 either, so nothing disappears.
    #[must_use]
    pub fn quantized(&self, kind: NodeKind, cell: Cell) -> Self {
        let space_x = |v: f32| (v / cell.width + 0.5).floor() * cell.width;
        let space_y = |v: f32| (v / cell.height + 0.5).floor() * cell.height;
        let size_x = |v: f32| cell.whole_width(v);
        let size_y = |v: f32| whole(v, cell.height);
        let gap_is_vertical = match kind {
            NodeKind::Column => true,
            NodeKind::Scroll => self.axis != Axis::Horizontal,
            _ => false,
        };
        let limit = |limit: Limit, size: &dyn Fn(f32) -> f32| {
            let length = limit.length();
            if length.is_nan() {
                limit
            } else {
                Limit::px(size(length))
            }
        };
        let extent = |e: Extent, size: &dyn Fn(f32) -> f32| match e {
            Extent::Px(v) => Extent::Px(size(v)),
            other => other,
        };
        Self {
            width: extent(self.width, &size_x),
            height: extent(self.height, &size_y),
            min_width: limit(self.min_width, &size_x),
            max_width: limit(self.max_width, &size_x),
            min_height: limit(self.min_height, &size_y),
            max_height: limit(self.max_height, &size_y),
            pad: self.pad.map(space_x, space_y),
            loose: space_y(self.loose),
            border: self.border.map(size_x, size_y),
            gap: if gap_is_vertical {
                space_y(self.gap)
            } else {
                space_x(self.gap)
            },
            line_gap: space_y(self.line_gap()),
            columns: match &self.columns {
                Tracks::Count(n) => Tracks::Count(*n),
                Tracks::Fit { least, most, fills } => Tracks::Fit {
                    least: size_x(*least),
                    most: *most,
                    fills: *fills,
                },
                Tracks::List(list) => {
                    Tracks::List(list.iter().map(|e| extent(*e, &size_x)).collect())
                }
            },
            rows: (self.rows.as_ref())
                .map(|rows| Arc::new(rows.iter().map(|e| extent(*e, &size_y)).collect())),
            ..self.clone()
        }
    }
}

/// Size of one terminal cell in px.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    /// Width of a cell.
    pub width: f32,
    /// Height of a cell.
    pub height: f32,
}

impl Cell {
    /// The cell every Mosaic terminal program uses.
    pub const TERMINAL: Self = Self {
        width: 8.0,
        height: 16.0,
    };

    /// A width in whole cells: the nearest, halves up, and not 0 if something is there.
    #[must_use]
    pub fn whole_width(self, width: f32) -> f32 {
        whole(width, self.width)
    }
}

fn whole(v: f32, unit: f32) -> f32 {
    if v > 0.0 {
        (v / unit + 0.5).floor().max(1.0) * unit
    } else {
        v
    }
}
