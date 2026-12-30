//! The tree that layout works on, which someone else owns.

use std::cell::Cell;

use mosaic_abi::NodeKind;

use crate::{Children, LayoutStyle, wants::Wants};

/// A width and a height in px.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Size {
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Size {
    /// Makes a size.
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// A position in px. `x` grows to the right in every writing direction.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Point {
    /// Distance from the left.
    pub x: f32,
    /// Distance from the top.
    pub y: f32,
}

impl Point {
    /// Makes a point.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// A box in px, border and padding included. `x` is the left edge in every writing direction.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
}

impl Rect {
    /// Makes a box.
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Its size.
    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    /// Right edge.
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    /// Bottom edge.
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }
}

/// How wide content can be.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Widths {
    /// Without any wrapping.
    pub natural: f32,
    /// Wrapped as much as possible: the longest word, or 0 for text that is cut instead of wrapped.
    pub least: f32,
}

/// The height of content at some width.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lines {
    /// Height of all lines.
    pub height: f32,
    /// Distance from the top to the baseline of the first line. `None` lines the bottom edge up instead.
    pub baseline: Option<f32>,
}

/// The larger one, or `v` if `limit` is not set. Unlike `f32::max`, this is one instruction.
#[inline]
pub(crate) fn at_least(v: f32, limit: f32) -> f32 {
    if limit > v { limit } else { v }
}

/// The smaller one, or `v` if `limit` is not set.
#[inline]
pub(crate) fn at_most(v: f32, limit: f32) -> f32 {
    if limit < v { limit } else { v }
}

/// `v`, or 0 for anything below that and for NaN.
#[inline]
pub(crate) fn positive(v: f32) -> f32 {
    if v > 0.0 { v } else { 0.0 }
}

/// `flags` if `on`, or else none.
#[inline]
pub(crate) fn if_so(on: bool, flags: Flags) -> Flags {
    if on { flags } else { Flags::default() }
}

/// A length that a program or a tree gives: negative ones and NaN count as 0, and nothing is larger than [`UNLIMITED`].
#[inline]
pub(crate) fn length(v: f32) -> f32 {
    if v > 0.0 { at_most(v, UNLIMITED) } else { 0.0 }
}

/// Lets layout read a tree and store its results there.
///
/// Every method takes `&self`: results go into the [`NodeCache`] of each node, which has interior mutability. A tree that shapes text while
/// measuring keeps that cache in a `RefCell`.
///
/// Children of kind [`NodeKind::Layer`] take no part in their parent's layout. Pass them to [`crate::Layout::update`] as roots of their own.
/// Children of leaves ([`NodeKind::Text`] and its spans, for example) are never looked at.
pub trait Tree {
    /// Names a node. Cheap to copy, such as an index into an arena.
    type Id: Copy + Eq;

    /// What the node is. Never changes during the life of its [`NodeCache`].
    fn kind(&self, id: Self::Id) -> NodeKind;
    /// What the node asks for.
    fn style(&self, id: Self::Id) -> &LayoutStyle;
    /// Whether start is at the right side of a node, for its padding and for what is in it. Where the node itself stands
    /// goes by its parent. `window` says the same of the window, which is the answer for nodes that have no other.
    /// Another answer than before counts as a change of the style.
    fn is_rtl(&self, _id: Self::Id, window: bool) -> bool {
        window
    }
    /// The node it is in. `None` for the root and for nodes that are not in the tree.
    fn parent(&self, id: Self::Id) -> Option<Self::Id>;
    /// The nodes in it, in order.
    fn children(&self, id: Self::Id) -> &[Self::Id];
    /// Where layout keeps what it knows about the node. A new node starts with `NodeCache::default()`.
    fn cache(&self, id: Self::Id) -> &NodeCache;

    /// Widths of the content of a `Text` or `Platform` node, without padding and border.
    fn content_widths(&self, id: Self::Id) -> Widths;
    /// Lines of a `Text`, `TextInput` or `Platform` node when its content is `width` wide.
    ///
    /// Widths come out of sums of `f32`, so text should allow lines to be longer than `width` by up to [`SLACK`].
    fn content_lines(&self, id: Self::Id, width: f32) -> Lines;
    /// Natural size of an `Image` or `Icon`. Zero while it isn't known.
    fn picture_size(&self, id: Self::Id) -> Size;
    /// Part of its room that the node takes up while it comes or goes: 1 is all of it. Its size along the main axis of its parent and one gap
    /// next to it are multiplied by that, or its height in a parent without one. What is inside it is laid out as if it had all of it.
    ///
    /// Call [`crate::Layout::changed_style`] when it changes.
    fn room(&self, id: Self::Id) -> f32 {
        let _ = id;
        1.0
    }
    /// Where a child of a `Column` stands if it isn't in line with the others: its distance from the top of the content box. It takes no
    /// room there. For the few items of a very long list that have to exist although they are far from those that are seen.
    ///
    /// Call [`crate::Layout::changed_style`] when it changes.
    fn apart(&self, id: Self::Id) -> Option<f32> {
        let _ = id;
        None
    }
    /// Height of one line of a `TextInput` with several lines. It scrolls what doesn't fit, so it can be less high than its content, down to that.
    /// `None` for one with a single line, which is in the middle where it's higher or lower than that.
    fn one_line(&self, id: Self::Id) -> Option<f32> {
        let _ = id;
        None
    }
    /// Whether what the node shows goes by its width. Then it takes the width that there is and asks for none: it fills, unless its style says
    /// something else, and counts for the widths of what is around it as if it were empty. Otherwise what it shows would decide the width that
    /// decides what it shows. `contain: inline-size` does the same in CSS.
    ///
    /// Call [`crate::Layout::changed_style`] when it changes.
    fn uses_width(&self, id: Self::Id) -> bool {
        let _ = id;
        false
    }
    /// The same for its height. Where a scroll can be less high than its content, it can too.
    fn uses_height(&self, id: Self::Id) -> bool {
        let _ = id;
        false
    }
    /// Runs the program's `arrange(children, limits)` for a `Custom` node. A side without a limit is [`UNLIMITED`].
    fn arrange(&self, id: Self::Id, children: &mut Children<'_, Self>, limits: Size) -> Size
    where
        Self: Sized;
}

/// How much longer than its space a line may be before it wraps, in px. Hides rounding of sums; far less than anyone can see.
pub const SLACK: f32 = 1.0 / 64.0;

/// `px.unlimited`: more than any size.
pub const UNLIMITED: f32 = 1e9;

/// Natural content width of a `TextInput`, so that typing never moves anything.
pub const TEXT_INPUT_WIDTH: f32 = 160.0;

/// Natural content size of a scene in space.
pub(crate) const SCENE_SIZE: Size = Size::new(320.0, 240.0);

/// What layout knows about one node. The tree stores one per node and otherwise leaves it alone.
#[derive(Clone, Debug, Default)]
pub struct NodeCache {
    pub(crate) flags: Cell<Flags>,
    /// See [`NodeCache::wants`].
    wants_values: Cell<(f32, f32)>,
    wants_cases: Cell<u8>,
    /// How many `layout`s it is inside of, up to 64. Known with its content widths.
    pub(crate) around: Cell<u8>,
    /// Grid column.
    pub(crate) column: Cell<u16>,
    /// Grid row, or line of a flow.
    pub(crate) row: Cell<u32>,
    /// Natural and least width from content, padding and border included, before the node's own extents and limits.
    pub(crate) widths: Cell<Widths>,
    /// Width divided by height, of the content for pictures and of the whole box for `aspect`.
    pub(crate) ratio: Cell<f32>,
    /// Width it was last given.
    pub(crate) width: Cell<f32>,
    /// Height of its content at that width, padding and border included, before the node's own extents and limits.
    pub(crate) natural_height: Cell<f32>,
    /// Distance from its top to its first baseline. That of a `layout` is its bottom edge, so there it holds the bits of a place in
    /// [`Layout::runs`](crate::Layout).
    pub(crate) baseline: Cell<f32>,
    /// Height that what is inside it was placed for. That of `rect`, unless it takes up only a part of its room.
    /// While an update looks for its path, the distance from the root of nodes on it: one more field wouldn't fit in a cache line.
    pub(crate) height: Cell<f32>,
    pub(crate) rect: Cell<Rect>,
}

impl NodeCache {
    /// That of a node that is in the tree, but that layout doesn't know, because it isn't in the window. It is never
    /// shown.
    pub fn hidden() -> Self {
        let cache = Self::default();
        cache.set(Flags::HIDDEN);
        cache
    }

    /// Its box, relative to the top left corner of its parent's box. For a root, the position is 0.
    pub fn rect(&self) -> Rect {
        self.rect.get()
    }

    /// Size that what is inside it is laid out for. That of its box, unless [`Tree::room`] says something else.
    pub fn full_size(&self) -> Size {
        Size::new(self.width.get(), self.height.get())
    }

    /// True for children that a `layout` didn't place. They are not shown.
    pub fn is_hidden(&self) -> bool {
        self.has(Flags::HIDDEN)
    }

    /// Natural width of its content, padding and border included.
    pub fn natural_width(&self) -> f32 {
        self.widths.get().natural
    }

    /// Least width of its content, padding and border included. A narrower node overflows.
    pub fn least_width(&self) -> f32 {
        self.widths.get().least
    }

    /// Height of its content at its current width, padding and border included. A node that is less high overflows, unless it scrolls.
    pub fn natural_height(&self) -> f32 {
        self.natural_height.get()
    }

    /// Distance from the root, for nodes on the path that an update is looking for.
    pub(crate) fn depth(&self) -> u32 {
        self.height.get().to_bits()
    }

    pub(crate) fn set_depth(&self, depth: u32) {
        self.height.set(f32::from_bits(depth));
    }

    /// What the parent makes of the node's extents. Up to date once the parent knows its content widths.
    #[inline]
    pub(crate) fn wants(&self) -> Wants {
        Wants {
            cases: self.wants_cases.get(),
            values: self.wants_values.get(),
        }
    }

    #[inline]
    pub(crate) fn set_wants(&self, wants: Wants) {
        self.wants_cases.set(wants.cases);
        self.wants_values.set(wants.values);
    }

    #[inline]
    pub(crate) fn has(&self, f: Flags) -> bool {
        self.flags.get().has(f)
    }

    #[inline]
    pub(crate) fn set(&self, f: Flags) {
        self.flags.set(Flags(self.flags.get().0 | f.0));
    }

    #[inline]
    pub(crate) fn clear(&self, f: Flags) {
        self.flags.set(Flags(self.flags.get().0 & !f.0));
    }

    #[inline]
    pub(crate) fn put(&self, f: Flags, on: bool) {
        if on {
            self.set(f);
        } else {
            self.clear(f);
        }
    }
}

/// Facts about a node.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Flags(pub(crate) u32);

impl Flags {
    /// `widths`, `ratio` and the facts below about content are up to date.
    pub const INTRINSIC: Self = Self(1);
    /// The widths of the children fit `width`.
    pub const WIDTHS: Self = Self(1 << 1);
    /// `natural_height` fits `width` and the children.
    pub const HEIGHT: Self = Self(1 << 2);
    /// The children are placed for the size of `rect`.
    pub const ARRANGED: Self = Self(1 << 3);
    /// Something inside fills the width.
    pub const FILLS_X: Self = Self(1 << 4);
    /// Something inside fills the height.
    pub const FILLS_Y: Self = Self(1 << 5);
    /// It can take less height than its content: it cuts or scrolls what doesn't fit, or holds something that does.
    pub const SHRINKS_Y: Self = Self(1 << 6);
    /// Takes no part in its parent's layout.
    pub const LAYER: Self = Self(1 << 7);
    /// Its height was given from outside, so percentages inside it have a meaning.
    pub const GIVEN: Self = Self(1 << 8);
    /// `baseline` is up to date.
    pub const BASELINE: Self = Self(1 << 9);
    /// Some ancestor used `baseline`.
    pub const BASELINE_USED: Self = Self(1 << 10);
    /// The width follows from the height or the other way around.
    pub const RATIO: Self = Self(1 << 11);
    /// `ratio` is that of a picture.
    pub const PICTURE: Self = Self(1 << 12);
    /// An `Image`.
    pub const IMAGE: Self = Self(1 << 13);
    /// An `Icon`.
    pub const ICON: Self = Self(1 << 14);
    /// Not placed by the `layout` it is in.
    pub const HIDDEN: Self = Self(1 << 15);
    /// Has been given a box.
    pub const PLACED: Self = Self(1 << 16);
    /// On the way from a changed node to its root, during an update.
    pub const ON_PATH: Self = Self(1 << 17);
    /// Its own style, content or list of children changed.
    pub const CHANGED: Self = Self(1 << 18);
    /// Its box changed in this update.
    pub const MOVED: Self = Self(1 << 19);
    /// A `Scroll`: its padding is part of what scrolls.
    pub const SCROLLS: Self = Self(1 << 20);
    /// The children were last placed from right to left.
    pub const RTL: Self = Self(1 << 21);
    /// Passed to the running update as a root.
    pub const ROOT: Self = Self(1 << 22);
    /// Has no limits, `align_self` or ratio, is not a picture, and nothing in it goes by its height.
    pub const FREE: Self = Self(1 << 23);
    /// Has no border and no padding.
    pub const BARE: Self = Self(1 << 27);
    /// Both, so nothing about the node itself needs a look at its style.
    pub const PLAIN: Self = Self(Self::FREE.0 | Self::BARE.0);
    /// Has no children that matter to layout.
    pub const LEAF: Self = Self(1 << 24);
    /// A row or flow in which something lines up baselines.
    pub const LINES_UP: Self = Self(1 << 25);
    /// A `layout` that asked for unlimited height. Shares its bit with rows, which have no program.
    pub const UNBOUNDED: Self = Self::LINES_UP;

    /// Takes up only a part of its room.
    pub const FOLDED: Self = Self(1 << 28);
    /// A child on its line has `FOLDED`.
    pub const FOLDS: Self = Self(1 << 29);
    /// The children of a `layout` aren't where they were when it found its own height: it last ran for another one, or has been hidden since.
    pub const RUNS_AGAIN: Self = Self(1 << 30);
    /// It is, or holds, a `Scroll` that can take less height than its content.
    pub const HOLDS_SCROLL: Self = Self(1 << 26);
    /// Has a place of its own: see [`Tree::apart`].
    pub const APART: Self = Self(1 << 31);
    /// Pictures, and whatever has a ratio.
    pub const SPECIAL: Self = Self(Self::RATIO.0 | Self::IMAGE.0 | Self::ICON.0);
    /// Everything that depends on the node's children.
    pub const VALID: Self =
        Self(Self::INTRINSIC.0 | Self::WIDTHS.0 | Self::HEIGHT.0 | Self::ARRANGED.0);
    /// Facts about the node itself and its content that a parent looks at.
    pub const CONTENT: Self = Self(
        Self::FILLS_X.0
            | Self::FILLS_Y.0
            | Self::SHRINKS_Y.0
            | Self::RATIO.0
            | Self::PICTURE.0
            | Self::SCROLLS.0
            | Self::HOLDS_SCROLL.0
            | Self::IMAGE.0
            | Self::ICON.0
            | Self::PLAIN.0
            | Self::LEAF.0
            | Self::FOLDED.0
            | Self::FOLDS.0
            | Self::APART.0,
    );

    pub const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn only(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn has(self, all: Self) -> bool {
        self.0 & all.0 == all.0
    }

    pub const fn any(self, of: Self) -> bool {
        self.0 & of.0 != 0
    }
}
