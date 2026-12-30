//! First pass up the tree: how wide content is. First pass down: how wide everything becomes.

use mosaic_abi::{Axis, Extent, NodeKind};

use crate::{
    Layout, LayoutStyle, NodeCache, SLACK, TEXT_INPUT_WIDTH, Tree, UNLIMITED, Widths,
    child::{Child, Rooms, Within, inside, part_of_room},
    custom::DEEPEST,
    flex::{self, Item},
    heights::leaf_height,
    tree::{Flags, SCENE_SIZE, at_least, at_most, if_so, length, positive},
    wants::{Main, Model, Place, align_of},
};

/// These have no children that matter to layout.
pub(crate) fn is_leaf(kind: NodeKind) -> bool {
    Model::of(kind, &LayoutStyle::default()) == Model::Leaf
}

/// How many `layout`s the children of a node are inside of.
#[inline]
pub(crate) fn around_children(kind: NodeKind, cache: &NodeCache) -> u8 {
    let around = cache.around.get();
    if kind == NodeKind::Custom {
        DEEPEST.min(around + 1)
    } else {
        around
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Finds the content widths of `top`, which is inside of this many `layout`s, and of everything inside that doesn't have them yet.
    pub(crate) fn refresh_content<T: Tree<Id = I>>(&mut self, tree: &T, top: I, around: u8) {
        tree.cache(top).around.set(around);
        let from = self.order.len();
        self.order.push((top, false));
        while self.order.len() > from {
            let Some((id, children_done)) = self.order.last_mut() else {
                break;
            };
            let id = *id;
            let kind = tree.kind(id);
            if *children_done || is_leaf(kind) {
                self.order.pop();
                self.find_content(tree, id, kind);
                continue;
            }
            *children_done = true;
            let around = around_children(kind, tree.cache(id));
            for &child in tree.children(id).iter().rev() {
                let cache = tree.cache(child);
                if cache.has(Flags::LAYER) {
                    continue;
                }
                if cache.around.replace(around) != around {
                    // It was somewhere else before.
                    cache.clear(Flags::VALID);
                }
                if cache.has(Flags::INTRINSIC) {
                    continue;
                }
                match tree.kind(child) {
                    kind if kind.is_laid_out_alone() => cache.set(Flags::LAYER),
                    kind if is_leaf(kind) => leaf_content(tree, child, kind),
                    _ => self.order.push((child, false)),
                }
            }
        }
    }

    /// Finds the content widths of one node whose children have theirs.
    fn find_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I, kind: NodeKind) {
        let style = tree.style(id);
        let cache = tree.cache(id);
        let model = Model::of(kind, style);
        let (content, mut facts) = match model {
            Model::Leaf => return leaf_content(tree, id, kind),
            Model::Grid => (
                self.grid_content(tree, id),
                crate::grid::facts(tree, id, style),
            ),
            Model::Custom => (self.custom_content(tree, id), Flags::default()),
            _ => line_content(tree, id, style, model),
        };
        facts = facts.and(if_so(model.scrolls(), Flags::SCROLLS));
        if style.aspect > 0.0 {
            facts = facts.and(Flags::RATIO);
            cache.ratio.set(sane_ratio(style.aspect));
        }
        finish_content(tree, id, content, facts);
    }

    /// Gives the children of `top`, and everything inside that changes with them, their widths, and then finds their natural heights.
    pub(crate) fn measure<T: Tree<Id = I>>(&mut self, tree: &T, top: I) {
        let from = self.order.len();
        self.order.push((top, false));
        while self.order.len() > from {
            let Some((id, children_done)) = self.order.last_mut() else {
                break;
            };
            let id = *id;
            if *children_done {
                self.order.pop();
                self.find_height(tree, id);
            } else {
                *children_done = true;
                tree.cache(id).set(Flags::WIDTHS);
                let from = self.order.len();
                self.spread_width(tree, id);
                self.order[from..].reverse();
            }
        }
    }

    /// Records the width of a node, and puts it in line if anything inside needs work.
    #[inline]
    pub(crate) fn give_width<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
        width: f32,
    ) {
        let cache = child.cache;
        if cache.width.replace(width) != width {
            cache.clear(Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED));
        }
        if !cache.has(Flags::WIDTHS) {
            if cache.has(Flags::LEAF) {
                leaf_height(tree, child.id);
            } else {
                self.order.push((child.id, false));
            }
        }
    }

    /// Divides the width of one node among its children.
    fn spread_width<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let model = Model::of(tree.kind(id), style);
        if model == Model::Leaf {
            return;
        }
        let cache = tree.cache(id);
        let mut space = cache.width.get();
        if !cache.has(Flags::BARE) {
            space = positive(space - style.inset_x());
        }
        match model {
            // `arrange` asks for sizes itself, while its height is found.
            Model::Leaf | Model::Custom => {}
            Model::Row | Model::ScrollX => {
                self.items.clear();
                let mut rooms = Rooms::NONE;
                for &id in tree.children(id) {
                    let child = Child::known(tree, id);
                    if !child.is_layer() {
                        let room = child.room();
                        rooms.add(room);
                        let item = line_item(&child, space, model.scrolls());
                        self.items.push(item.in_room(room));
                    }
                }
                let gaps = style.gap() * rooms.gaps() as f32;
                flex::resolve(&mut self.items, space - gaps);
                let mut i = 0;
                for &id in tree.children(id) {
                    let child = Child::known(tree, id);
                    if !child.is_layer() {
                        let width = self.items[i].size;
                        self.give_width(tree, &child, width);
                        i += 1;
                    }
                }
            }
            Model::Flow => self.break_lines(tree, id, space),
            Model::Grid => self.spread_columns(tree, id, space),
            Model::Column | Model::Box | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                let align = align_of(model, style);
                for &id in tree.children(id) {
                    let child = Child::known(tree, id);
                    if child.is_layer() {
                        continue;
                    }
                    let stretch = child.place_x(align) == Place::Stretch;
                    let mut width = child.cross_width(space, stretch);
                    if model == Model::ScrollBoth
                        && !matches!(child.wants.x(), Extent::Px(_) | Extent::Ratio(_))
                    {
                        let natural = child.content_widths().natural;
                        let hugs = child.wants.x() == Extent::Hug
                            || (child.wants.x() == Extent::Auto && !stretch);
                        if !child.style().min_width.is_set() {
                            width = width.max(natural);
                        } else if hugs && child.is_picture() {
                            width = child.limit_width(natural, Within::Space(space));
                        }
                    }
                    self.give_width(tree, &child, width);
                }
            }
        }
    }

    /// Divides the children of a flow into lines, and each line's width among them.
    fn break_lines<T: Tree<Id = I>>(&mut self, tree: &T, id: I, space: f32) {
        self.items.clear();
        self.items.extend(
            inside(tree, id).map(|child| line_item(&child, space, false).in_room(child.room())),
        );
        let gap = f64::from(tree.style(id).gap());
        let mut children = inside(tree, id);
        let mut line = 0;
        let mut start = 0;
        while start < self.items.len() {
            let mut end = start;
            let mut used = 0.0f64;
            let mut rooms = Rooms::NONE;
            while let Some(item) = self.items.get(end) {
                let mut with = rooms;
                with.add(item.room);
                let width = f64::from(item.clamped(item.base)) * f64::from(item.room);
                if end > start && used + width + gap * with.gaps() > f64::from(space + SLACK) {
                    break;
                }
                used += width;
                rooms = with;
                end += 1;
            }
            let gaps = (gap * rooms.gaps()) as f32;
            flex::resolve(&mut self.items[start..end], space - gaps);
            for i in start..end {
                let Some(child) = children.next() else {
                    return;
                };
                child.cache.row.set(line);
                let width = self.items[i].size;
                self.give_width(tree, &child, width);
            }
            line += 1;
            start = end;
        }
    }
}

/// Finds the content widths of a node without children, or whose children don't matter.
fn leaf_content<T: Tree>(tree: &T, id: T::Id, kind: NodeKind) {
    let style = tree.style(id);
    let cache = tree.cache(id);
    let mut content = Widths::default();
    let mut facts = Flags::LEAF;
    let mut ratio = positive(style.aspect);
    match kind {
        NodeKind::Text | NodeKind::Platform => {
            let widths = tree.content_widths(id);
            content.natural = length(widths.natural);
            content.least = length(widths.least);
        }
        NodeKind::TextInput => {
            content.natural = TEXT_INPUT_WIDTH;
            facts = facts.and(if_so(tree.one_line(id).is_some(), Flags::SHRINKS_Y));
        }
        NodeKind::SceneView => content.natural = SCENE_SIZE.width,
        NodeKind::Image => {
            let size = tree.picture_size(id);
            let (width, height) = (length(size.width), length(size.height));
            content.natural = width;
            facts = facts.and(Flags::IMAGE);
            if ratio == 0.0 && width > 0.0 && height > 0.0 {
                facts = facts.and(Flags::PICTURE);
                ratio = sane_ratio(width / height);
            }
        }
        NodeKind::Icon => {
            content.natural = length(tree.picture_size(id).width);
            facts = facts.and(Flags::ICON);
            if ratio == 0.0 {
                facts = facts.and(Flags::PICTURE);
                ratio = 1.0;
            }
        }
        _ => {}
    }
    if ratio > 0.0 {
        facts = facts.and(Flags::RATIO);
        cache.ratio.set(sane_ratio(ratio));
    }
    finish_content(tree, id, content, facts);
}

/// Keeps sizes that follow from a ratio finite.
fn sane_ratio(ratio: f32) -> f32 {
    ratio.clamp(1e-6, 1e6)
}

/// Records what is known once the content widths of a node are.
#[inline]
fn finish_content<T: Tree>(tree: &T, id: T::Id, mut content: Widths, mut facts: Flags) {
    let style = tree.style(id);
    let cache = tree.cache(id);
    // What goes by a size has no say in it. So these facts are the same whatever is inside.
    let (uses_width, uses_height) = (tree.uses_width(id), tree.uses_height(id));
    if uses_width {
        facts = facts.and(Flags::FILLS_X);
    }
    if uses_height {
        let like_a_scroll = Flags::SHRINKS_Y.and(Flags::HOLDS_SCROLL);
        facts = facts.and(Flags::FILLS_Y).and(like_a_scroll);
    }
    facts = facts.and(if_so(
        style.is_free() && !facts.any(Flags::SPECIAL) && !uses_height,
        Flags::FREE,
    ));
    facts = facts.and(if_so(tree.apart(id).is_some(), Flags::APART));
    if style.is_bare() {
        facts = facts.and(Flags::BARE);
    } else {
        let inset = style.inset_x();
        content.natural += inset;
        content.least += inset;
    }
    facts = facts.and(if_so(part_of_room(tree, id) != 1.0, Flags::FOLDED));
    let scrolls = facts.has(Flags::SCROLLS);
    let clips = style.clip && !facts.any(Flags::IMAGE.and(Flags::ICON));
    facts = facts.and(if_so(clips, Flags::SHRINKS_Y));
    if uses_width || clips || (scrolls && style.axis != Axis::Vertical) {
        // The padding of a scroll is part of what scrolls.
        content.least = if scrolls {
            style.border_x()
        } else {
            style.inset_x()
        };
        if uses_width {
            content.natural = content.least;
        }
    }
    cache.widths.set(Widths {
        natural: at_most(content.natural, UNLIMITED),
        least: at_most(content.least, UNLIMITED),
    });
    let kept = cache.flags.get().without(Flags::CONTENT);
    cache.flags.set(kept.and(Flags::INTRINSIC).and(facts));
}

/// Content widths of containers whose children lie on a line or in one place, and what their children say about filling and shrinking.
fn line_content<T: Tree>(
    tree: &T,
    id: T::Id,
    style: &LayoutStyle,
    model: Model,
) -> (Widths, Flags) {
    let main = model.main();
    let mut sum = (0.0f64, 0.0f64);
    let mut most = Widths::default();
    let mut rooms = Rooms::NONE;
    let (mut fills_x, mut fills_y, mut shrinks, mut folds) = (false, false, false, false);
    let mut holds_scroll = false;
    // In a `Box`: the widths without the content of what fills, and whether something doesn't fill.
    let mut others = Widths::default();
    let (mut others_x, mut others_y) = (false, false);
    let align = align_of(model, style);
    for &id in tree.children(id) {
        let child = Child::new(tree, id, main);
        if child.is_layer() {
            continue;
        }
        child.adopt();
        let mut widths = child.contribution();
        if !child.is_free() {
            // In unlimited space nothing is narrower than its content, whatever its limit is.
            let whole = match model {
                Model::ScrollX => child.wants.fills_x(),
                Model::ScrollBoth => !matches!(child.wants.x(), Extent::Px(_) | Extent::Ratio(_)),
                _ => false,
            };
            if whole && !child.style().min_width.is_set() {
                widths.natural = child.content_widths().natural;
            }
            if model == Model::Box {
                widths.least = child.least_in_cell(widths);
            }
        }
        let room = child.room();
        folds |= room != 1.0;
        rooms.add(room);
        sum.0 += f64::from(widths.natural) * f64::from(room);
        sum.1 += f64::from(widths.least) * f64::from(room);
        most.natural = at_least(most.natural, widths.natural);
        most.least = at_least(most.least, widths.least);
        if model == Model::Box {
            let widths = if child.wants.fills_x() {
                child.narrowest()
            } else {
                others_x = true;
                widths
            };
            others.natural = at_least(others.natural, widths.natural);
            others.least = at_least(others.least, widths.least);
            others_y |= !child.wants.fills_y();
        }
        // A picture that covers its parent doesn't make the parent larger, except along a line it takes part in.
        fills_x |= child.wants.fills_x() && (!child.wants.covers() || main == Main::Horizontal);
        fills_y |= child.wants.fills_y() && (!child.wants.covers() || main == Main::Vertical);
        holds_scroll |= child.holds_scroll();
        // In a row or a cell, only what is stretched becomes less high with its parent.
        shrinks |= child.can_shrink()
            && (main == Main::Vertical
                || child.holds_scroll()
                || child.place_y(align) == Place::Stretch);
    }
    if others_x {
        most = others;
    }
    // Otherwise what fills is as large as the others make the box, or as the content of a layer beside a view.
    let is_beside = model == Model::Layer && style.beside;
    fills_x &= !others_x && !is_beside;
    fills_y &= !others_y && !is_beside;
    let gaps = f64::from(model.gap(style)) * rooms.gaps();
    let widths = match model {
        Model::Row => Widths {
            natural: (sum.0 + gaps) as f32,
            least: (sum.1 + gaps) as f32,
        },
        Model::Flow => Widths {
            natural: (sum.0 + gaps) as f32,
            least: most.least,
        },
        Model::ScrollX => Widths {
            natural: (sum.0 + gaps) as f32,
            least: 0.0,
        },
        Model::ScrollBoth => Widths {
            natural: most.natural,
            least: 0.0,
        },
        _ => most,
    };
    let mut facts = if_so(folds, Flags::FOLDS);
    if fills_x && !matches!(model, Model::ScrollX | Model::ScrollBoth) {
        facts = facts.and(Flags::FILLS_X);
    }
    if fills_y
        && matches!(
            model,
            Model::Row | Model::Column | Model::Box | Model::ScrollX | Model::Layer
        )
    {
        facts = facts.and(Flags::FILLS_Y);
    }
    let scrolls_y = matches!(model, Model::ScrollY | Model::ScrollBoth);
    if scrolls_y || (shrinks && model != Model::Flow) {
        facts = facts.and(Flags::SHRINKS_Y);
    }
    if scrolls_y || (holds_scroll && model != Model::Flow) {
        facts = facts.and(Flags::HOLDS_SCROLL);
    }
    (widths, facts)
}

/// `set`, unless it is unset.
#[inline]
fn or(set: f32, otherwise: f32) -> f32 {
    if set.is_nan() { otherwise } else { set }
}

/// A child of a row, a flow or a sideways scroll, before sharing.
#[inline]
fn line_item<T: Tree>(child: &Child<'_, T>, space: f32, scrolls: bool) -> Item {
    let inset = child.frame_x();
    let (min_width, max_width) = child.limits_x(Within::Space(space));
    match child.wants.x() {
        Extent::Px(v) => Item::new(v, inset, or(min_width, 0.0), max_width),
        Extent::Ratio(p) => Item::new(p.max(0.0) * space, inset, or(min_width, 0.0), max_width),
        fill_or_content => {
            let widths = child.content_widths();
            let max = if max_width.is_nan() && !scrolls && child.keeps_to_its_line() {
                space
            } else {
                max_width
            };
            // Pictures say what they need to the outside, and still give way if there is less.
            let least = if child.is_picture() {
                0.0
            } else {
                widths.least.min(max)
            };
            if let Extent::Fill(weight) = fill_or_content {
                // In unlimited space nothing is narrower than its content.
                let least = if scrolls { widths.natural } else { least };
                let base = if scrolls && !min_width.is_nan() {
                    widths.natural
                } else {
                    0.0
                };
                Item::new(base, inset, or(min_width, least), max)
                    .flexible(weight.max(0.0), !scrolls)
            } else {
                Item::new(widths.natural, inset, or(min_width, least), max).flexible(0.0, !scrolls)
            }
        }
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Natural and least width of a program's own layout: what it returns when it may be as wide as it wants.
    fn custom_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) -> Widths {
        let mut most = Widths::default();
        for &id in tree.children(id) {
            let cache = tree.cache(id);
            if !cache.has(Flags::LAYER) {
                let child = Child::new(tree, id, Main::Free);
                child.adopt();
                let widths = child.contribution();
                most.natural = most.natural.max(widths.natural);
                most.least = most.least.max(widths.least);
            }
        }
        self.forget_run(tree, id);
        let size = self.run_custom(tree, id, UNLIMITED, UNLIMITED);
        // Trying it out moved the children around.
        let cache = tree.cache(id);
        cache.clear(Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED));
        if cache.around.get() >= DEEPEST {
            return Widths::default();
        }
        if size.width < UNLIMITED / 2.0 {
            most.natural = size.width.max(most.least);
        }
        most
    }
}
