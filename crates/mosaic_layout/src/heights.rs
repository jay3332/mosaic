//! Second pass up the tree: how high content is at the width it was given.

use mosaic_abi::NodeKind;

use crate::{
    Layout, LayoutStyle, NodeCache, Tree, UNLIMITED,
    child::{Child, Rooms, in_line, inside},
    flex::Item,
    tree::{Flags, SCENE_SIZE, at_most, length, positive},
    wants::{Model, Place, Tall, align_of},
};

/// One line of a flow, or the only line of a row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    /// Height of the highest view, or of the text lined up in it.
    pub height: f32,
    /// Longest distance from the top of a view to its baseline, among the views that line up baselines.
    pub ascent: f32,
    /// Longest distance from the baseline to the bottom of such a view.
    pub descent: f32,
    /// Width of the views without gaps.
    pub width: f64,
    /// Number of views.
    pub count: u32,
    /// How much of its room each takes up.
    pub rooms: Rooms,
}

impl Line {
    pub const EMPTY: Self = Self {
        height: 0.0,
        // Below any real distance: text that ends above the bottom of the others makes the line lower.
        ascent: f32::NEG_INFINITY,
        descent: f32::NEG_INFINITY,
        width: 0.0,
        count: 0,
        rooms: Rooms::NONE,
    };
}

impl<I: Copy + Eq> Layout<I> {
    /// Finds the natural height of one node whose children have theirs.
    pub(crate) fn find_height<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let cache = tree.cache(id);
        let model = Model::of(tree.kind(id), style);
        let height = match model {
            Model::Leaf => return leaf_height(tree, id),
            Model::Row | Model::ScrollX | Model::Flow => {
                self.size_lines(tree, id, model, None);
                let sum: f64 = self.lines.iter().map(|l| f64::from(l.height)).sum();
                let gaps = self.lines.len().saturating_sub(1) as f64;
                (sum + f64::from(style.line_gap()) * gaps) as f32
            }
            Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                let mut total = 0.0f64;
                let mut rooms = Rooms::NONE;
                for child in in_line(tree, id) {
                    let room = child.room();
                    total += f64::from(child.own_height()) * f64::from(room);
                    rooms.add(room);
                }
                (total + f64::from(model.gap(style)) * rooms.gaps()) as f32
            }
            Model::Box => {
                // What fills is as high as the others make the box, if there are others.
                let has_others = inside(tree, id).any(|child| !child.wants.fills_y());
                inside(tree, id)
                    .map(|child| {
                        let height = if has_others && child.wants.fills_y() {
                            child.limit_height(0.0, f32::NAN)
                        } else {
                            child.own_height()
                        };
                        height * child.room()
                    })
                    .fold(0.0, f32::max)
            }
            Model::Grid => self.size_rows(tree, id),
            Model::Custom => {
                let space = (cache.width.get() - style.inset_x()).max(0.0);
                let height = self.run_custom(tree, id, space, UNLIMITED).height;
                let is_unbounded = height >= UNLIMITED / 2.0;
                cache.put(Flags::UNBOUNDED, is_unbounded);
                if is_unbounded {
                    inside(tree, id)
                        .filter(|child| !child.cache.is_hidden())
                        .map(|child| child.own_height() * child.room())
                        .fold(0.0, f32::max)
                } else {
                    height
                }
            }
        };
        finish_height(style, cache, height);
    }

    /// Finds the size of each line of a flow, or of the one line of a row. Percentages are parts of `height` if that is known, and then the
    /// height of the line of a row is not looked for: it is `height`.
    pub(crate) fn size_lines<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        id: I,
        model: Model,
        height: Option<f32>,
    ) {
        let align = align_of(model, tree.style(id));
        let line_of = |cache: &NodeCache| {
            if model == Model::Flow {
                cache.row.get() as usize
            } else {
                0
            }
        };
        self.lines.clear();
        if model != Model::Flow {
            self.lines.push(Line::EMPTY);
        }
        let mut lines_up = false;
        for child in inside(tree, id) {
            let index = line_of(child.cache);
            if index >= self.lines.len() {
                self.lines.resize(index + 1, Line::EMPTY);
            }
            let line = &mut self.lines[index];
            let room = child.room();
            line.width += f64::from(child.cache.width.get()) * f64::from(room);
            line.count += 1;
            line.rooms.add(room);
            if child.place_y(align) == Place::Baseline {
                lines_up = true;
            } else {
                let height = match (child.wants.y(), height) {
                    (_, Some(_)) if model != Model::Flow => 0.0,
                    (Tall::Part(p), Some(height)) => child.limit_height(p * height, height),
                    (_, height) => child.own_height_in(height.unwrap_or(f32::NAN)),
                };
                line.height = line.height.max(height);
            }
        }
        if let (Some(line), Some(height)) = (self.lines.first_mut(), height)
            && model != Model::Flow
        {
            line.height = height;
        }
        tree.cache(id).put(Flags::LINES_UP, lines_up);
        if !lines_up {
            return;
        }
        // Finding baselines places what is inside those children, which may size other lines meanwhile.
        let mut lines = std::mem::take(&mut self.lines);
        for child in inside(tree, id) {
            if child.place_y(align) == Place::Baseline {
                let baseline = self.settled_baseline(tree, &child);
                let line = &mut lines[line_of(child.cache)];
                line.ascent = line.ascent.max(baseline);
                let own = child.own_height_in(height.unwrap_or(f32::NAN));
                line.descent = line.descent.max(own - baseline);
                if model == Model::Flow || height.is_none() {
                    line.height = line.height.max(line.ascent + line.descent);
                }
            }
        }
        self.lines = lines;
    }

    /// Places everything inside a view whose size nothing around it can change, and returns the distance from its top to its baseline.
    pub(crate) fn settled_baseline<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
    ) -> f32 {
        if let Some(baseline) = child.text_baseline() {
            return baseline;
        }
        let mut rect = child.cache.rect.get();
        let height = child.own_height();
        rect.width = child.cache.width.get();
        rect.height = height;
        self.trying += 1;
        let given = child.wants.gives_height();
        if self.give_box(tree, child.id, child.cache, rect, height, given) {
            self.arrange(tree, child.id);
        }
        self.trying -= 1;
        self.baseline_of(tree, child.id)
    }

    /// Distance from the top of a child to its baseline, once what is inside it has its place.
    #[inline]
    pub(crate) fn baseline_in_line<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
    ) -> f32 {
        let text = child.text_baseline();
        text.unwrap_or_else(|| self.baseline_of(tree, child.id))
    }

    /// Distance from the top of a view to its first baseline, or to its bottom edge if it has no text. The view has to be arranged.
    pub(crate) fn baseline_of<T: Tree<Id = I>>(&mut self, tree: &T, top: I) -> f32 {
        // Goes from first child to first child until something knows the answer, then comes back adding positions.
        let from = self.order.len();
        let mut id = top;
        let mut baseline = loop {
            let cache = tree.cache(id);
            cache.set(Flags::BASELINE_USED);
            if cache.has(Flags::BASELINE) {
                break cache.baseline.get();
            }
            let model = Model::of(tree.kind(id), tree.style(id));
            if model == Model::Leaf {
                let baseline = cache.baseline.get();
                let height = cache.rect.get().height;
                break if baseline.is_nan() {
                    height
                } else if tree.one_line(id).is_some() {
                    // It scrolls its lines.
                    baseline.min(bottom_of_scroll(tree.style(id), cache))
                } else {
                    baseline + above_line(tree, id, || cache.height.get())
                };
            }
            match first_of_baseline(tree, id, model) {
                Some(child) => {
                    self.order.push((id, true));
                    id = child;
                }
                None if model.scrolls() => break bottom_of_scroll(tree.style(id), cache),
                None => break cache.rect.get().height,
            }
        };
        while self.order.len() > from {
            let Some((parent, _)) = self.order.pop() else {
                break;
            };
            let cache = tree.cache(parent);
            baseline += tree.cache(id).rect.get().y;
            if Model::of(tree.kind(parent), tree.style(parent)).scrolls() {
                // Content that is scrolled out of sight has no say.
                let style = tree.style(parent);
                baseline = baseline
                    .min(bottom_of_scroll(style, cache))
                    .max(length(style.border.top));
            }
            cache.baseline.set(baseline);
            cache.set(Flags::BASELINE);
            id = parent;
        }
        baseline
    }
}

/// Finds the natural height and the baseline of a node without children, or whose children don't matter.
pub(crate) fn leaf_height<T: Tree>(tree: &T, id: T::Id) {
    let style = tree.style(id);
    let cache = tree.cache(id);
    let mut baseline = f32::NAN;
    let height = match tree.kind(id) {
        NodeKind::Text | NodeKind::TextInput | NodeKind::Platform => {
            let (inset, lead) = if cache.has(Flags::BARE) {
                (0.0, 0.0)
            } else {
                (style.inset_x(), style.lead_y())
            };
            let lines = tree.content_lines(id, positive(cache.width.get() - inset));
            baseline = match lines.baseline {
                Some(b) if !b.is_nan() => b.clamp(-UNLIMITED, UNLIMITED) + lead,
                _ => f32::NAN,
            };
            length(lines.height)
        }
        NodeKind::Image if cache.has(Flags::PICTURE) => {
            positive(cache.width.get() - style.inset_x()) / cache.ratio.get()
        }
        NodeKind::Image => length(tree.picture_size(id).height),
        NodeKind::Icon => length(tree.picture_size(id).width),
        NodeKind::SceneView => SCENE_SIZE.height,
        _ => 0.0,
    };
    cache.baseline.set(baseline);
    finish_height(style, cache, height);
}

/// How much further down the line of a `TextInput` is than it would be in one that is as high as that line: it stays in the
/// middle. With several lines it's at the top, as in every other view.
#[inline]
pub(crate) fn above_line<T: Tree>(tree: &T, id: T::Id, height: impl FnOnce() -> f32) -> f32 {
    if tree.kind(id) == NodeKind::TextInput && tree.one_line(id).is_none() {
        (height() - tree.cache(id).natural_height.get()) / 2.0
    } else {
        0.0
    }
}

/// Records what is known once the height of the content of a node is.
#[inline]
fn finish_height(style: &LayoutStyle, cache: &NodeCache, mut height: f32) {
    if !cache.has(Flags::BARE) {
        height += style.inset_y();
    }
    cache.natural_height.set(at_most(height, UNLIMITED));
    let kept = cache.flags.get().without(Flags::ARRANGED);
    cache.flags.set(kept.and(Flags::WIDTHS.and(Flags::HEIGHT)));
}

/// Bottom of the part of a scroll that shows content. It is at least as high as its padding, even where that sticks out.
fn bottom_of_scroll(style: &LayoutStyle, cache: &NodeCache) -> f32 {
    let height = cache.rect.get().height - style.border_y();
    length(style.border.top) + height.max(style.inset_y() - style.border_y())
}

/// The child whose baseline is that of its parent: the first one on the first line that lines up baselines, or else the first one.
fn first_of_baseline<T: Tree>(tree: &T, id: T::Id, model: Model) -> Option<T::Id> {
    let mut children = inside(tree, id);
    let first = children.clone().next().map(|child| child.id);
    match model {
        Model::Custom => return None,
        Model::Row | Model::ScrollX | Model::Flow | Model::Grid => {}
        _ => return first,
    }
    let align = align_of(model, tree.style(id));
    let one_line = matches!(model, Model::Row | Model::ScrollX);
    let first_line = |cache: &NodeCache| one_line || cache.row.get() == 0;
    children
        .find(|child| first_line(child.cache) && child.place_y(align) == Place::Baseline)
        .map(|child| child.id)
        .or(first)
}

/// A child of a column or a vertical scroll, before sharing a height of `space`.
#[inline]
pub(crate) fn column_item<T: Tree>(
    child: &Child<'_, T>,
    space: f32,
    given: bool,
    scrolls: bool,
) -> Item {
    let inset = child.frame_y();
    let natural = child.content_height();
    let (min_height, max_height) = child.limits_y(if given { space } else { f32::NAN });
    let limit = |otherwise: f32| {
        if min_height.is_nan() {
            otherwise
        } else {
            min_height
        }
    };
    // Only what cuts or scrolls something can be less high than its content, and not where there is unlimited space.
    let shrinks = !scrolls && child.can_shrink();
    let least = if shrinks {
        child.least_height().min(max_height)
    } else if child.cache.has(Flags::ICON) {
        0.0
    } else {
        natural.min(max_height)
    };
    match child.wants.y() {
        Tall::Px(v) => Item::new(v, inset, limit(0.0), max_height),
        Tall::Part(p) if given => Item::new(p * space, inset, limit(0.0), max_height),
        Tall::Part(_) | Tall::ByWidth => Item::new(natural, inset, limit(0.0), max_height),
        Tall::Auto | Tall::Hug => {
            Item::new(natural, inset, limit(least), max_height).flexible(0.0, shrinks)
        }
        // A column that is as high as its content gives everything its natural height first.
        Tall::Fill(weight) => {
            // `min_height` says how high it is at least, and not that its content may stick out where all of it can be scrolled to.
            let from_content = !given || (scrolls && !min_height.is_nan());
            let base = if from_content { natural } else { 0.0 };
            Item::new(base, inset, limit(least), max_height).flexible(weight, !scrolls)
        }
    }
}
