//! Second pass up the tree: how high content is at the width it was given.

use mosaic_abi::NodeKind;

use crate::{
    Layout, LayoutStyle, NodeCache, Tree, UNLIMITED,
    flex::Item,
    tree::Flags,
    wants::{
        Main, Model, Place, Tall, Wants, align_of, content_height, frame_y, limit_height,
        own_height, place_y, wants,
    },
    widths::can_shrink,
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
}

impl Line {
    const EMPTY: Self = Self {
        height: 0.0,
        // Below any real distance: text that ends above the bottom of the others makes the line lower.
        ascent: f32::NEG_INFINITY,
        descent: f32::NEG_INFINITY,
        width: 0.0,
        count: 0,
    };
}

impl<I: Copy + Eq> Layout<I> {
    /// Finds the natural height of one node whose children have theirs.
    pub(crate) fn find_height<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let cache = tree.cache(id);
        let kind = tree.kind(id);
        let model = Model::of(kind, style);
        let height = match model {
            Model::Leaf => match kind {
                NodeKind::Text | NodeKind::TextInput | NodeKind::Platform => {
                    let space = (cache.width.get() - style.inset_x()).max(0.0);
                    let lines = tree.content_lines(id, space);
                    let baseline = lines.baseline.map_or(f32::NAN, |b| b + style.lead_y());
                    cache.baseline.set(baseline);
                    lines.height
                }
                NodeKind::Image => {
                    cache.baseline.set(f32::NAN);
                    if cache.has(Flags::PICTURE) {
                        (cache.width.get() - style.inset_x()).max(0.0) / cache.ratio.get()
                    } else {
                        tree.picture_size(id).height.max(0.0)
                    }
                }
                NodeKind::Icon => {
                    cache.baseline.set(f32::NAN);
                    tree.picture_size(id).width.max(0.0)
                }
                _ => {
                    cache.baseline.set(f32::NAN);
                    0.0
                }
            },
            Model::Row | Model::ScrollX | Model::Flow => {
                self.size_lines(tree, id, model, None);
                let sum: f64 = self.lines.iter().map(|l| f64::from(l.height)).sum();
                let gaps = self.lines.len().saturating_sub(1) as f64;
                (sum + f64::from(style.line_gap()) * gaps) as f32
            }
            Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                let mut total = 0.0f64;
                let mut count = 0u32;
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if !cache.has(Flags::LAYER) {
                        let style = tree.style(child);
                        let wants = wants(style, cache, model.main());
                        total += f64::from(own_height(style, cache, wants));
                        count += 1;
                    }
                }
                let gaps = f64::from(count.saturating_sub(1));
                (total + f64::from(model.gap(style)) * gaps) as f32
            }
            Model::Box => {
                let mut most = 0.0f32;
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if !cache.has(Flags::LAYER) {
                        let style = tree.style(child);
                        let wants = wants(style, cache, model.main());
                        most = most.max(own_height(style, cache, wants));
                    }
                }
                most
            }
            Model::Grid => {
                self.size_rows(tree, id);
                self.rows_height(style)
            }
            Model::Custom => {
                let space = (cache.width.get() - style.inset_x()).max(0.0);
                self.run_custom(tree, id, space, UNLIMITED).height
            }
        };
        cache.natural_height.set(height + style.inset_y());
        cache.set(Flags::HEIGHT);
        cache.clear(Flags::ARRANGED);
    }

    /// Finds the size of each line of a flow, or of the one line of a row. Percentages are parts of `height` if that is known.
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
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let style = tree.style(child);
            let wants = wants(style, cache, Main::Horizontal);
            let index = line_of(cache);
            if index >= self.lines.len() {
                self.lines.resize(index + 1, Line::EMPTY);
            }
            let line = &mut self.lines[index];
            line.width += f64::from(cache.width.get());
            line.count += 1;
            if place_y(align, style, cache, wants) == Place::Baseline {
                lines_up = true;
            } else {
                let height = match (wants.y, height) {
                    (Tall::Part(p), Some(height)) => limit_height(style, cache, p * height),
                    _ => own_height(style, cache, wants),
                };
                line.height = line.height.max(height);
            }
        }
        if !lines_up {
            return;
        }
        // Finding baselines places what is inside those children, which may size other lines meanwhile.
        let mut lines = std::mem::take(&mut self.lines);
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let style = tree.style(child);
            let wants = wants(style, cache, Main::Horizontal);
            if place_y(align, style, cache, wants) == Place::Baseline {
                let baseline = self.settled_baseline(tree, child, style, cache, wants);
                let line = &mut lines[line_of(cache)];
                line.ascent = line.ascent.max(baseline);
                line.descent = line.descent.max(own_height(style, cache, wants) - baseline);
                line.height = line.height.max(line.ascent + line.descent);
            }
        }
        self.lines = lines;
    }

    /// Places everything inside a view whose size nothing around it can change, and returns the distance from its top to its baseline.
    pub(crate) fn settled_baseline<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        id: I,
        style: &LayoutStyle,
        cache: &NodeCache,
        wants: Wants,
    ) -> f32 {
        let mut rect = cache.rect.get();
        rect.width = cache.width.get();
        rect.height = own_height(style, cache, wants);
        let given = matches!(wants.y, Tall::Px(_) | Tall::ByWidth);
        if self.give_box(id, cache, rect, given) {
            self.arrange(tree, id);
        }
        self.baseline_of(tree, id)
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
                break if baseline.is_nan() {
                    cache.rect.get().height
                } else {
                    baseline
                };
            }
            match first_of_baseline(tree, id, model) {
                Some(child) => {
                    self.order.push(id);
                    id = child;
                }
                None if model.scrolls() => break bottom_of_scroll(tree.style(id), cache),
                None => break cache.rect.get().height,
            }
        };
        while self.order.len() > from {
            let Some(parent) = self.order.pop() else {
                break;
            };
            let cache = tree.cache(parent);
            baseline += tree.cache(id).rect.get().y;
            if Model::of(tree.kind(parent), tree.style(parent)).scrolls() {
                // Content that is scrolled out of sight has no say.
                let style = tree.style(parent);
                baseline = baseline
                    .min(bottom_of_scroll(style, cache))
                    .max(style.border.top);
            }
            cache.baseline.set(baseline);
            cache.set(Flags::BASELINE);
            id = parent;
        }
        baseline
    }
}

/// Bottom of the part of a scroll that shows content. It is at least as high as its padding, even where that sticks out.
fn bottom_of_scroll(style: &LayoutStyle, cache: &NodeCache) -> f32 {
    let height = cache.rect.get().height - style.border_y();
    style.lead_y() - style.pad.top.max(0.0) + height.max(style.inset_y() - style.border_y())
}

/// The child whose baseline is that of its parent: the first one on the first line that lines up baselines, or else the first one.
fn first_of_baseline<T: Tree>(tree: &T, id: T::Id, model: Model) -> Option<T::Id> {
    let mut inside = tree
        .children(id)
        .iter()
        .copied()
        .filter(|&c| !tree.cache(c).has(Flags::LAYER));
    let first = inside.clone().next();
    let on_first_line = |cache: &NodeCache| match model {
        Model::Row => true,
        Model::Flow | Model::Grid => cache.row.get() == 0,
        _ => false,
    };
    if matches!(model, Model::Custom) {
        return None;
    }
    if !matches!(model, Model::Row | Model::Flow | Model::Grid) {
        return first;
    }
    let align = align_of(model, tree.style(id));
    inside
        .find(|&child| {
            let (style, cache) = (tree.style(child), tree.cache(child));
            on_first_line(cache)
                && place_y(align, style, cache, wants(style, cache, model.main()))
                    == Place::Baseline
        })
        .or(first)
}

/// A child of a column or a vertical scroll, before sharing a height of `space`.
pub(crate) fn column_item(
    style: &LayoutStyle,
    cache: &NodeCache,
    wants: Wants,
    space: f32,
    given: bool,
    scrolls: bool,
) -> Item {
    let inset = frame_y(style, cache);
    let natural = content_height(style, cache, wants);
    let limit = |otherwise: f32| {
        if style.min_height.is_nan() {
            otherwise
        } else {
            style.min_height
        }
    };
    // Only what holds a scroll can be less high than its content, and not where there is unlimited space.
    let shrinks = !scrolls && can_shrink(cache, wants);
    let least = if shrinks || cache.has(Flags::ICON) {
        0.0
    } else {
        natural.min(style.max_height)
    };
    match wants.y {
        Tall::Px(v) => Item::new(v, inset, limit(0.0), style.max_height),
        Tall::Part(p) if given => Item::new(p * space, inset, limit(0.0), style.max_height),
        Tall::Part(_) | Tall::ByWidth => Item::new(natural, inset, limit(0.0), style.max_height),
        Tall::Auto | Tall::Hug => {
            Item::new(natural, inset, limit(least), style.max_height).flexible(0.0, shrinks)
        }
        // A column that is as high as its content gives everything its natural height first.
        Tall::Fill(weight) => {
            let base = if given { 0.0 } else { natural };
            Item::new(base, inset, limit(least), style.max_height).flexible(weight, !scrolls)
        }
    }
}
