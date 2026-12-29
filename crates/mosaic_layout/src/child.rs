//! A node as its parent sees it: what it asks for, and how large that makes it.

use mosaic_abi::{Align, Extent, NodeKind};

use crate::heights::above_line;
use crate::{
    LayoutStyle, NodeCache, Tree, UNLIMITED, Widths,
    tree::{Flags, at_least, at_most, length},
    wants::{Main, Place, Tall, Wants, sideways, up_and_down},
};

/// Most nodes have no limits, border, padding or `align_self`. Their cache says so, which saves loading their style.
pub(crate) struct Child<'a, T: Tree> {
    tree: &'a T,
    pub id: T::Id,
    pub cache: &'a NodeCache,
    pub wants: Wants,
    /// What was known when its parent came by. Facts about content don't change after that.
    flags: Flags,
}

/// What there is for a node where its width is limited. Percentages are only a part of a space, and content is as wide as there is room for it.
#[derive(Clone, Copy)]
pub(crate) enum Within {
    /// It counts how narrow the node can be.
    Nothing,
    /// It counts how wide it would like to be.
    Unlimited,
    /// It gets its width in this space.
    Space(f32),
}

/// The nodes that take part in the layout of `id`, which knows its content widths.
#[inline]
pub(crate) fn inside<T: Tree>(tree: &T, id: T::Id) -> impl Iterator<Item = Child<'_, T>> + Clone {
    tree.children(id)
        .iter()
        .map(|&id| Child::known(tree, id))
        .filter(|child| !child.is_layer())
}

/// The same without the children of a column that stand at places of their own.
#[inline]
pub(crate) fn in_line<T: Tree>(tree: &T, id: T::Id) -> impl Iterator<Item = Child<'_, T>> + Clone {
    inside(tree, id).filter(|child| !child.is_apart())
}

impl<'a, T: Tree> Child<'a, T> {
    /// A node whose parent looked at it before.
    #[inline]
    pub fn known(tree: &'a T, id: T::Id) -> Self {
        let cache = tree.cache(id);
        Self {
            tree,
            id,
            cache,
            wants: cache.wants(),
            flags: cache.flags.get(),
        }
    }

    /// A node inside a parent with this main axis. It knows its content widths.
    #[inline]
    pub fn new(tree: &'a T, id: T::Id, main: Main) -> Self {
        let mut child = Self::known(tree, id);
        child.wants = child.decide(main);
        child
    }

    /// Keeps `wants` for later. Another parent may have hidden the node before.
    #[inline]
    pub fn adopt(&self) {
        self.cache.set_wants(self.wants);
        if self.has(Flags::HIDDEN) {
            self.cache.clear(Flags::HIDDEN);
        }
    }

    #[inline]
    pub fn style(&self) -> &'a LayoutStyle {
        self.tree.style(self.id)
    }

    #[inline]
    fn has(&self, f: Flags) -> bool {
        self.flags.has(f)
    }

    /// Takes no part in the layout of its parent.
    #[inline]
    pub fn is_layer(&self) -> bool {
        self.has(Flags::LAYER)
    }

    /// Isn't in line with the others: see [`Tree::apart`].
    #[inline]
    pub fn is_apart(&self) -> bool {
        self.has(Flags::APART)
    }

    /// No limits, `align_self` or ratio, not a picture, and nothing in it goes by its height.
    #[inline]
    pub fn is_free(&self) -> bool {
        self.has(Flags::FREE)
    }

    /// An `Image` or `Icon`, or something with a ratio.
    #[inline]
    fn is_special(&self) -> bool {
        self.flags.any(Flags::SPECIAL)
    }

    /// Part of its room that it takes up.
    #[inline]
    pub fn room(&self) -> f32 {
        if self.has(Flags::FOLDED) {
            part_of_room(self.tree, self.id)
        } else {
            1.0
        }
    }

    /// Applies the rules of the language to the extents of the node.
    #[inline]
    fn decide(&self, main: Main) -> Wants {
        let style = self.style();
        let auto = |e: Extent| matches!(e, Extent::Auto);
        let filled = style.fill > 0.0;
        if auto(style.width) && auto(style.height) && !filled && !self.is_special() {
            // By far the most common.
            Wants::content(self.has(Flags::FILLS_X), self.has(Flags::FILLS_Y))
        } else {
            self.decide_by_style(main)
        }
    }

    // These fast paths with a function for the rest keep the loops over children small, which halves the time of a layout.
    #[inline(never)]
    fn decide_by_style(&self, main: Main) -> Wants {
        let style = self.style();
        let (mut x, mut y) = (self.with_frame(style.width, true), self.height_asked());
        if style.fill > 0.0 {
            if matches!(main, Main::Horizontal | Main::Cell) {
                x = Extent::Fill(style.fill);
            }
            if matches!(main, Main::Vertical | Main::Cell) {
                y = Extent::Fill(style.fill);
            }
        }
        let x = match x {
            Extent::Auto if self.has(Flags::FILLS_X) => Extent::Fill(1.0),
            Extent::Fill(w) => Extent::Fill(length(w)),
            Extent::Px(v) => Extent::Px(length(v)),
            Extent::Ratio(p) => Extent::Ratio(length(p)),
            other => other,
        };
        let tall = match y {
            Extent::Auto if self.has(Flags::FILLS_Y) => Tall::Fill(1.0),
            Extent::Auto => Tall::Auto,
            Extent::Hug => Tall::Hug,
            Extent::Fill(w) => Tall::Fill(length(w)),
            Extent::Px(v) => Tall::Px(length(v)),
            Extent::Ratio(p) => Tall::Part(length(p)),
        };
        if self.is_special() {
            self.decide_with_ratio(x, y, tall, main)
        } else {
            Wants::new(x, tall, false, false)
        }
    }

    /// `height` as the style says it.
    fn height_asked(&self) -> Extent {
        self.with_frame(self.style().height, false)
    }

    /// A length of an `Icon` is that of its drawing. Padding and border come on top of it.
    fn with_frame(&self, extent: Extent, is_width: bool) -> Extent {
        match extent {
            Extent::Px(v) if self.has(Flags::ICON) => {
                let style = self.style();
                let inset = if is_width {
                    style.inset_x()
                } else {
                    style.inset_y()
                };
                Extent::Px(length(v) + inset)
            }
            other => other,
        }
    }

    /// The rules for `aspect` and pictures. `y` is the height asked for, and `tall` what it means.
    fn decide_with_ratio(&self, mut x: Extent, mut y: Extent, mut tall: Tall, main: Main) -> Wants {
        let style = self.style();
        let filled = matches!(main, Main::Horizontal | Main::Cell) && style.fill > 0.0;
        // A height that goes by the width doesn't decide it.
        let own_width = !filled
            && matches!(style.width, Extent::Auto | Extent::Hug)
            && !self.tree.uses_width(self.id);
        // Nor does a picture decide the height that it goes by, and it asks for the same before it is there.
        let has_aspect = style.aspect > 0.0;
        if matches!(y, Extent::Auto | Extent::Hug)
            && self.has(Flags::IMAGE)
            && !has_aspect
            && self.tree.uses_height(self.id)
        {
            (y, tall) = (Extent::Fill(1.0), Tall::Fill(1.0));
        }
        if self.has(Flags::RATIO) {
            // A picture without `aspect` keeps its own ratio only while its height isn't decided by something else.
            let height = if self.has(Flags::IMAGE) {
                y
            } else {
                self.height_asked()
            };
            if let (Extent::Px(v), true) = (height, own_width) {
                x = Extent::Px(self.width_for(self.limit_height_by_lengths(length(v))));
            }
            if matches!(y, Extent::Auto | Extent::Hug) {
                tall = Tall::ByWidth;
            }
        }
        let covers = self.has(Flags::IMAGE) && matches!(y, Extent::Fill(_) | Extent::Ratio(_));
        if covers && own_width {
            x = Extent::Fill(1.0);
        }
        if self.has(Flags::ICON) && matches!(x, Extent::Auto | Extent::Hug) {
            // Icons are drawn for their size, so they keep it.
            x = Extent::Px(self.cache.widths.get().natural);
        }
        // CSS lets pictures shrink where a percentage limits them, and a limit in pixels takes the place of that percentage.
        let yields = self.is_picture()
            && match x {
                Extent::Ratio(_) => true,
                Extent::Fill(_) if main != Main::Horizontal => true,
                _ => style.max_width.length().is_nan(),
            };
        Wants::new(x, tall, covers, yields)
    }

    /// Least width of the node whatever is inside it: its border and padding, except that the padding of a scroll scrolls.
    #[inline]
    pub fn frame_x(&self) -> f32 {
        if self.has(Flags::BARE) {
            0.0
        } else if self.has(Flags::SCROLLS) {
            self.style().border_x()
        } else {
            self.style().inset_x()
        }
    }

    /// Least height of the node whatever is inside it.
    #[inline]
    pub fn frame_y(&self) -> f32 {
        if self.has(Flags::BARE) {
            0.0
        } else if self.has(Flags::SCROLLS) {
            self.style().border_y()
        } else {
            self.style().inset_y() - self.style().loose
        }
    }

    /// `min_width` and `max_width`, or NaN.
    #[inline]
    pub fn limits_x(&self, within: Within) -> (f32, f32) {
        if self.is_free() {
            (f32::NAN, f32::NAN)
        } else {
            let style = self.style();
            let (space, room) = match within {
                Within::Nothing => (f32::NAN, 0.0),
                Within::Unlimited => (f32::NAN, UNLIMITED),
                Within::Space(space) => (space, space),
            };
            let content = || {
                let widths = self.content_widths();
                at_most(widths.natural, at_least(room, widths.least))
            };
            (
                style.min_width.resolve(space, content),
                style.max_width.resolve(space, content),
            )
        }
    }

    /// `min_height` and `max_height`, or NaN. `space` is what percentages are a part of, or NaN where they don't count. The width of the node has
    /// to be known.
    #[inline]
    pub fn limits_y(&self, space: f32) -> (f32, f32) {
        if self.is_free() {
            (f32::NAN, f32::NAN)
        } else {
            let style = self.style();
            let content = || self.content_height();
            (
                style.min_height.resolve(space, content),
                style.max_height.resolve(space, content),
            )
        }
    }

    /// The same as far as they are lengths. A ratio only goes by those.
    #[inline]
    pub fn lengths_y(&self) -> (f32, f32) {
        if self.is_free() {
            (f32::NAN, f32::NAN)
        } else {
            let style = self.style();
            (style.min_height.length(), style.max_height.length())
        }
    }

    fn limit_height_by_lengths(&self, h: f32) -> f32 {
        self.between(h, self.lengths_y())
    }

    /// Limits a width, border and padding included. A minimum beats a maximum.
    #[inline]
    pub fn limit_width(&self, w: f32, within: Within) -> f32 {
        if self.has(Flags::PLAIN) {
            at_most(w, UNLIMITED)
        } else {
            self.limit_width_by_style(w, within)
        }
    }

    #[inline(never)]
    fn limit_width_by_style(&self, w: f32, within: Within) -> f32 {
        let (min, max) = self.limits_x(within);
        at_least(
            at_least(at_most(at_most(w, max), UNLIMITED), min),
            self.frame_x(),
        )
    }

    /// Limits a height, border and padding included. A minimum beats a maximum. For `space` see [`Self::limits_y`].
    #[inline]
    pub fn limit_height(&self, h: f32, space: f32) -> f32 {
        if self.has(Flags::PLAIN) {
            at_most(h, UNLIMITED)
        } else {
            self.limit_height_by_style(h, space)
        }
    }

    #[inline(never)]
    fn limit_height_by_style(&self, h: f32, space: f32) -> f32 {
        self.between(h, self.limits_y(space))
    }

    fn between(&self, h: f32, (min, max): (f32, f32)) -> f32 {
        at_least(
            at_least(at_most(at_most(h, max), UNLIMITED), min),
            self.frame_y(),
        )
    }

    /// An `Image` or an `Icon`.
    #[inline]
    pub fn is_picture(&self) -> bool {
        self.flags.any(Flags::IMAGE.and(Flags::ICON))
    }

    /// Whether it is never wider than the line it is in, unless its style says so. A picture is made smaller, which matters where a flow breaks
    /// its lines, and a `Text` breaks a word that is longer than that.
    #[inline]
    pub fn keeps_to_its_line(&self) -> bool {
        self.has(Flags::IMAGE) || self.tree.kind(self.id) == NodeKind::Text
    }

    /// Width that goes with a height, for a node with a ratio.
    pub fn width_for(&self, height: f32) -> f32 {
        let ratio = self.cache.ratio.get();
        let width = if self.has(Flags::PICTURE) {
            at_least(height - self.style().inset_y(), 0.0) * ratio + self.style().inset_x()
        } else {
            height * ratio
        };
        at_most(width, UNLIMITED)
    }

    /// Height that goes with a width, for a node with a ratio.
    pub fn height_for(&self, width: f32) -> f32 {
        let ratio = self.cache.ratio.get();
        let height = if self.has(Flags::PICTURE) {
            at_least(width - self.style().inset_x(), 0.0) / ratio + self.style().inset_y()
        } else {
            width / ratio
        };
        at_most(height, UNLIMITED)
    }

    /// Natural and least width of the node's content, border and padding included, before `min_width` and `max_width`.
    #[inline]
    pub fn content_widths(&self) -> Widths {
        if self.is_special() {
            self.content_widths_with_ratio()
        } else {
            self.cache.widths.get()
        }
    }

    fn content_widths_with_ratio(&self) -> Widths {
        let style = self.style();
        if self.tree.uses_width(self.id) {
            // Not by a height either, because that may go by the width.
            return self.cache.widths.get();
        }
        if self.wants.covers() {
            return Widths {
                natural: style.inset_x(),
                least: style.inset_x(),
            };
        }
        let mut w = self.cache.widths.get();
        if self.has(Flags::IMAGE.and(Flags::RATIO)) && matches!(self.wants.y(), Tall::Px(_)) {
            w.natural = self.width_for(self.height_by_lengths());
        }
        if self.is_picture() && !self.wants.yields() {
            w.least = w.natural;
        }
        if self.wants.y() != Tall::ByWidth {
            return w;
        }
        // Limits of the height are limits of the width, so that the ratio survives them. Border and padding are such a limit too.
        let (min_height, max_height) = self.lengths_y();
        let mut most = UNLIMITED;
        if !max_height.is_nan() {
            most = self.width_for(max_height);
        }
        let floor = self.width_for(min_height.max(self.frame_y()));
        Widths {
            natural: w.natural.min(most).max(floor),
            least: if self.wants.yields() {
                w.least
            } else {
                w.least.min(most).max(floor)
            },
        }
    }

    /// What the node adds to the natural and least width of its parent.
    #[inline]
    pub fn contribution(&self) -> Widths {
        if self.is_free() && !self.wants.is_px_wide() {
            self.cache.widths.get()
        } else {
            self.contribution_by_style()
        }
    }

    #[inline(never)]
    fn contribution_by_style(&self) -> Widths {
        let w = match self.wants.x() {
            Extent::Px(v) => Widths {
                natural: v,
                least: v,
            },
            _ => self.content_widths(),
        };
        Widths {
            natural: self.limit_width(w.natural, Within::Unlimited),
            least: self.limit_width(w.least, Within::Nothing),
        }
    }

    /// What the node adds to the least width of a cell that is as narrow as its content allows. There, a least width that is set takes the
    /// place of that of the content, and pictures give way.
    #[inline]
    pub fn least_in_cell(&self, adds: Widths) -> f32 {
        if self.is_free() {
            adds.least
        } else if self.is_picture() || self.style().min_width.is_set() {
            match self.wants.x() {
                Extent::Px(_) => adds.least,
                _ => self.limits_x(Within::Nothing).0.max(self.frame_x()),
            }
        } else {
            adds.least
        }
    }

    /// Height of the node's content at its current width, border and padding included, before `min_height` and `max_height`. The least there is if
    /// the content goes by the height.
    #[inline]
    pub fn content_height(&self) -> f32 {
        if self.is_free() {
            self.cache.natural_height.get()
        } else {
            self.content_height_by_style()
        }
    }

    #[inline(never)]
    fn content_height_by_style(&self) -> f32 {
        if self.wants.y() == Tall::ByWidth {
            self.height_for(self.cache.width.get())
        } else if self.wants.covers() || self.tree.uses_height(self.id) {
            self.frame_y()
        } else {
            self.cache.natural_height.get()
        }
    }

    /// Height of the node when nothing around it has a say.
    #[inline]
    pub fn own_height(&self) -> f32 {
        self.own_height_in(f32::NAN)
    }

    /// The same where a percentage that limits it is a part of this, unless that is NaN.
    #[inline]
    pub fn own_height_in(&self, space: f32) -> f32 {
        if self.is_free() && self.wants.hugs_height() {
            self.cache.natural_height.get()
        } else {
            self.own_height_by_style(space)
        }
    }

    #[inline(never)]
    fn own_height_by_style(&self, space: f32) -> f32 {
        let height = match self.wants.y() {
            Tall::Px(v) => v,
            _ => self.content_height(),
        };
        self.limit_height(height, space)
    }

    /// The same for an `Image` with a height in px, as far as its width goes by that. This is before the width is known.
    fn height_by_lengths(&self) -> f32 {
        match self.wants.y() {
            Tall::Px(v) => self.limit_height_by_lengths(v),
            _ => self.frame_y(),
        }
    }

    /// Width of the node when it doesn't share its line: in a column, or in a cell.
    #[inline]
    pub fn cross_width(&self, space: f32, stretch: bool) -> f32 {
        if stretch && self.wants.is_content() && self.has(Flags::PLAIN) {
            space
        } else {
            self.cross_width_by_style(space, stretch)
        }
    }

    #[inline(never)]
    fn cross_width_by_style(&self, space: f32, stretch: bool) -> f32 {
        let width = match self.wants.x() {
            Extent::Px(v) => v,
            Extent::Ratio(p) => p * space,
            Extent::Fill(_) => space,
            Extent::Auto if stretch => space,
            // A word that is longer than its place breaks.
            _ if self.tree.kind(self.id) == NodeKind::Text => {
                at_most(self.content_widths().natural, space)
            }
            _ => {
                let w = self.content_widths();
                at_most(w.natural, at_least(space, w.least))
            }
        };
        self.limit_width(width, Within::Space(space))
    }

    /// `align_self`, or else the `align` of the parent.
    #[inline]
    pub fn align(&self, align: Align) -> Align {
        if self.is_free() {
            align
        } else {
            self.style().align_self.unwrap_or(align)
        }
    }

    /// Placement in the width of its column or cell.
    #[inline]
    pub fn place_x(&self, align: Align) -> Place {
        sideways(self.align(align))
    }

    /// Placement in the height of its row or cell.
    #[inline]
    pub fn place_y(&self, align: Align) -> Place {
        if self.wants.fills_y() || self.stretches_for_scroll() {
            return Place::Stretch;
        }
        match up_and_down(self.align(align)) {
            Place::Stretch if self.wants.y() != Tall::Auto => Place::Start,
            // Its height, and so its baseline, may depend on the height of the row.
            Place::Baseline if matches!(self.wants.y(), Tall::Part(_)) => Place::Start,
            place => place,
        }
    }

    /// The baseline of a text, which is known before the text has a place. That of a field with several lines depends on its height.
    #[inline]
    pub fn text_baseline(&self) -> Option<f32> {
        let baseline = self.cache.baseline.get();
        if self.has(Flags::LEAF) && !baseline.is_nan() && self.tree.one_line(self.id).is_none() {
            self.cache.set(Flags::BASELINE_USED);
            Some(baseline + above_line(self.tree, self.id, || self.own_height()))
        } else {
            None
        }
    }

    /// A scroll shows more by being as high as possible, and nothing else in CSS keeps it from being higher than its row.
    #[inline]
    fn stretches_for_scroll(&self) -> bool {
        self.has(Flags::HOLDS_SCROLL)
            && self.wants.y() == Tall::Auto
            && self.style().align_self.is_none()
            && !self.style().max_height.is_set()
    }

    /// Can be less high than its content where its parent says so.
    #[inline]
    pub fn can_shrink(&self) -> bool {
        self.has(Flags::SHRINKS_Y) && self.wants.is_flexible_height()
    }

    /// A scroll, or something that holds one, whose height depends on its content or surroundings.
    #[inline]
    pub fn holds_scroll(&self) -> bool {
        self.has(Flags::HOLDS_SCROLL) && self.wants.is_flexible_height()
    }

    /// Its least height in a column if it can shrink, before its limits and without its frame.
    #[inline]
    pub fn least_height(&self) -> f32 {
        if self.has(Flags::LEAF) && !self.tree.uses_height(self.id) {
            self.tree
                .one_line(self.id)
                .map_or(0.0, |line| length(line) + self.frame_y())
        } else {
            0.0
        }
    }

    /// What it adds to the widths of a `Box` that it fills, where something else says how wide that is.
    #[inline]
    pub fn narrowest(&self) -> Widths {
        Widths {
            natural: self.limit_width(0.0, Within::Unlimited),
            least: self.limit_width(0.0, Within::Nothing),
        }
    }
}

/// Part of its room that a node takes up. A little more than 1 where a movement goes too far and comes back.
pub(crate) fn part_of_room<T: Tree>(tree: &T, id: T::Id) -> f32 {
    let room = tree.room(id);
    if room.is_nan() {
        1.0
    } else {
        room.clamp(0.0, 16.0)
    }
}

/// The gaps on a line where some views take up only a part of their room.
///
/// The view that takes up the most has none of its own, and each other one has that part of the gap on the side toward
/// that view. So one gap goes away with each view, and there is none before the first or after the last.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rooms {
    sum: f64,
    most: f32,
}

impl Rooms {
    pub const NONE: Self = Self {
        sum: 0.0,
        most: 0.0,
    };

    #[inline]
    pub fn add(&mut self, room: f32) {
        self.sum += f64::from(room);
        self.most = at_least(self.most, room);
    }

    /// How many gaps there are.
    #[inline]
    pub fn gaps(&self) -> f64 {
        self.sum - f64::from(self.most)
    }

    /// Goes along the line, to find how much of a gap comes before and after each view.
    pub fn walk(&self) -> impl FnMut(f32) -> (f64, f64) + use<> {
        let most = self.most;
        let mut passed = false;
        move |room| {
            let gap = f64::from(room);
            if passed {
                (gap, 0.0)
            } else if room >= most {
                passed = true;
                (0.0, 0.0)
            } else {
                (0.0, gap)
            }
        }
    }
}
