//! First pass up the tree: how wide content is. First pass down: how wide everything becomes.

use mosaic_abi::{Extent, NodeKind};

use crate::{
    Layout, LayoutStyle, NodeCache, SLACK, TEXT_INPUT_WIDTH, Tree, UNLIMITED, Widths,
    flex::{self, Item},
    tree::Flags,
    wants::{
        Main, Model, Place, Tall, Wants, align_of, content_widths, contribution, cross_width,
        frame_x, is_picture, least_in_cell, limit_width, sideways, wants,
    },
};

impl<I: Copy + Eq> Layout<I> {
    /// Finds the content widths of `top` and of everything inside that doesn't have them yet.
    pub(crate) fn refresh_content<T: Tree<Id = I>>(&mut self, tree: &T, top: I) {
        let from = self.order.len();
        self.order.push(top);
        let mut i = from;
        while let Some(&id) = self.order.get(i) {
            i += 1;
            if Model::of(tree.kind(id), tree.style(id)) == Model::Leaf {
                continue;
            }
            for &child in tree.children(id) {
                let cache = tree.cache(child);
                if cache.has(Flags::INTRINSIC) || cache.has(Flags::LAYER) {
                    continue;
                }
                if tree.kind(child) == NodeKind::Layer {
                    cache.set(Flags::LAYER);
                } else {
                    self.order.push(child);
                }
            }
        }
        while self.order.len() > from {
            let Some(id) = self.order.pop() else { break };
            self.find_content(tree, id);
            tree.cache(id).set(Flags::INTRINSIC);
        }
    }

    /// Finds the content widths of one node whose children have theirs.
    fn find_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let cache = tree.cache(id);
        let kind = tree.kind(id);
        let model = Model::of(kind, style);
        let mut facts = Flags::default();
        let mut content = Widths::default();
        if style.aspect > 0.0 {
            facts = facts.and(Flags::RATIO);
            cache.ratio.set(style.aspect);
        }
        match model {
            Model::Leaf => match kind {
                NodeKind::Text | NodeKind::Platform => content = tree.content_widths(id),
                NodeKind::TextInput => content.natural = TEXT_INPUT_WIDTH,
                NodeKind::Image => {
                    let size = tree.picture_size(id);
                    content.natural = size.width.max(0.0);
                    facts = facts.and(Flags::IMAGE);
                    if !(style.aspect > 0.0) && size.width > 0.0 && size.height > 0.0 {
                        facts = facts.and(Flags::RATIO).and(Flags::PICTURE);
                        cache.ratio.set(size.width / size.height);
                    }
                }
                NodeKind::Icon => {
                    content.natural = tree.picture_size(id).width.max(0.0);
                    facts = facts.and(Flags::ICON).and(Flags::RATIO);
                    if !(style.aspect > 0.0) {
                        cache.ratio.set(1.0);
                    }
                }
                _ => {}
            },
            Model::Grid => {
                content = self.grid_content(tree, id);
                if crate::grid::shares_width(&style.columns) {
                    facts = facts.and(Flags::FILLS_X);
                }
            }
            Model::Custom => content = self.custom_content(tree, id),
            _ => {
                let (widths, inside) = line_content(tree, id, style, model);
                content = widths;
                facts = facts.and(inside);
                if model.scrolls() {
                    facts = facts.and(Flags::SCROLLS);
                }
            }
        }
        let inset = style.inset_x();
        cache.widths.set(Widths {
            natural: content.natural + inset,
            least: match model {
                Model::ScrollX | Model::ScrollBoth => style.border_x(),
                _ => content.least + inset,
            },
        });
        cache.clear(Flags::CONTENT);
        cache.set(facts);
    }

    /// Gives the children of `top`, and everything inside that changes with them, their widths, and then finds their natural heights.
    pub(crate) fn measure<T: Tree<Id = I>>(&mut self, tree: &T, top: I) {
        let from = self.order.len();
        self.order.push(top);
        let mut i = from;
        while let Some(&id) = self.order.get(i) {
            i += 1;
            self.spread_width(tree, id);
            tree.cache(id).set(Flags::WIDTHS);
        }
        while self.order.len() > from {
            let Some(id) = self.order.pop() else { break };
            self.find_height(tree, id);
        }
    }

    /// Records the width of a node, and puts it in line if anything inside needs work.
    #[inline]
    pub(crate) fn give_width(&mut self, id: I, cache: &NodeCache, width: f32) {
        if cache.width.get() != width {
            cache.width.set(width);
            cache.clear(Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED));
        }
        if !cache.has(Flags::WIDTHS) {
            self.order.push(id);
        }
    }

    /// Divides the width of one node among its children.
    fn spread_width<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let model = Model::of(tree.kind(id), style);
        if model == Model::Leaf {
            return;
        }
        let space = (tree.cache(id).width.get() - style.inset_x()).max(0.0);
        match model {
            // `arrange` asks for sizes itself, while its height is found.
            Model::Leaf | Model::Custom => {}
            Model::Row | Model::ScrollX => {
                self.items.clear();
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if !cache.has(Flags::LAYER) {
                        self.items.push(line_item(
                            tree.style(child),
                            cache,
                            space,
                            model.scrolls(),
                        ));
                    }
                }
                let gaps = style.gap() * self.items.len().saturating_sub(1) as f32;
                flex::resolve(&mut self.items, space - gaps);
                let mut i = 0;
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if !cache.has(Flags::LAYER) {
                        let width = self.items[i].size;
                        self.give_width(child, cache, width);
                        i += 1;
                    }
                }
            }
            Model::Flow => self.break_lines(tree, id, space),
            Model::Grid => self.spread_columns(tree, id, space),
            Model::Column | Model::Box | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                let align = align_of(model, style);
                let main = model.main();
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if cache.has(Flags::LAYER) {
                        continue;
                    }
                    let style = tree.style(child);
                    let wants = wants(style, cache, main);
                    let stretch = sideways(style.align_self.unwrap_or(align)) == Place::Stretch;
                    let mut width = cross_width(style, cache, wants, space, stretch);
                    if model == Model::ScrollBoth
                        && !matches!(wants.x, Extent::Px(_) | Extent::Ratio(_))
                    {
                        let natural = content_widths(style, cache, wants).natural;
                        let hugs = wants.x == Extent::Hug || (wants.x == Extent::Auto && !stretch);
                        if style.min_width.is_nan() {
                            width = width.max(natural);
                        } else if hugs && is_picture(cache) {
                            width = limit_width(style, cache, natural);
                        }
                    }
                    self.give_width(child, cache, width);
                }
            }
        }
    }

    /// Divides the children of a flow into lines, and each line's width among them.
    fn break_lines<T: Tree<Id = I>>(&mut self, tree: &T, id: I, space: f32) {
        self.items.clear();
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if !cache.has(Flags::LAYER) {
                self.items
                    .push(line_item(tree.style(child), cache, space, false));
            }
        }
        let gap = f64::from(tree.style(id).gap());
        let mut children = tree.children(id).iter().copied();
        let mut line = 0;
        let mut start = 0;
        while start < self.items.len() {
            let mut end = start;
            let mut used = 0.0f64;
            while let Some(item) = self.items.get(end) {
                let width = f64::from(item.clamped(item.base));
                let with = if end == start {
                    width
                } else {
                    used + gap + width
                };
                if end > start && with > f64::from(space + SLACK) {
                    break;
                }
                used = with;
                end += 1;
            }
            let gaps = gap as f32 * (end - start - 1) as f32;
            flex::resolve(&mut self.items[start..end], space - gaps);
            let mut i = start;
            while i < end {
                let Some(child) = children.next() else { return };
                let cache = tree.cache(child);
                if !cache.has(Flags::LAYER) {
                    cache.row.set(line);
                    let width = self.items[i].size;
                    self.give_width(child, cache, width);
                    i += 1;
                }
            }
            line += 1;
            start = end;
        }
    }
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
    let mut count = 0u32;
    let (mut fills_x, mut fills_y, mut shrinks) = (false, false, false);
    for &child in tree.children(id) {
        let cache = tree.cache(child);
        if cache.has(Flags::LAYER) {
            continue;
        }
        let style = tree.style(child);
        let wants = wants(style, cache, main);
        let mut widths = contribution(style, cache, wants);
        // In unlimited space nothing is narrower than its content, whatever its limit is.
        let whole = match model {
            Model::ScrollX => matches!(wants.x, Extent::Fill(_)),
            Model::ScrollBoth => !matches!(wants.x, Extent::Px(_) | Extent::Ratio(_)),
            _ => false,
        };
        if whole && style.min_width.is_nan() {
            widths.natural = content_widths(style, cache, wants).natural;
        }
        if model == Model::Box {
            widths.least = least_in_cell(style, cache, wants, widths);
        }
        count += 1;
        sum.0 += f64::from(widths.natural);
        sum.1 += f64::from(widths.least);
        most.natural = most.natural.max(widths.natural);
        most.least = most.least.max(widths.least);
        // A picture that covers its parent doesn't make the parent larger, except along a line it takes part in.
        fills_x |=
            matches!(wants.x, Extent::Fill(_)) && (!wants.covers || main == Main::Horizontal);
        fills_y |= matches!(wants.y, Tall::Fill(_)) && (!wants.covers || main == Main::Vertical);
        shrinks |= can_shrink(cache, wants);
    }
    let gaps = f64::from(model.gap(style)) * f64::from(count.saturating_sub(1));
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
    let mut facts = Flags::default();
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
    if matches!(model, Model::ScrollY | Model::ScrollBoth) || (shrinks && model != Model::Flow) {
        facts = facts.and(Flags::SHRINKS_Y);
    }
    (widths, facts)
}

/// A scroll, or something that holds one, whose height depends on its content or surroundings.
#[inline]
pub(crate) fn can_shrink(cache: &NodeCache, wants: Wants) -> bool {
    cache.has(Flags::SHRINKS_Y) && matches!(wants.y, Tall::Auto | Tall::Hug | Tall::Fill(_))
}

/// `set`, unless it is unset.
#[inline]
fn or(set: f32, otherwise: f32) -> f32 {
    if set.is_nan() { otherwise } else { set }
}

/// A child of a row, a flow or a sideways scroll, before sharing.
#[inline]
fn line_item(style: &LayoutStyle, cache: &NodeCache, space: f32, scrolls: bool) -> Item {
    let wants = wants(style, cache, Main::Horizontal);
    let inset = frame_x(style, cache);
    match wants.x {
        Extent::Px(v) => Item::new(v, inset, or(style.min_width, 0.0), style.max_width),
        Extent::Ratio(p) => Item::new(
            p.max(0.0) * space,
            inset,
            or(style.min_width, 0.0),
            style.max_width,
        ),
        fill_or_content => {
            let widths = content_widths(style, cache, wants);
            let max = if cache.has(Flags::IMAGE) && style.max_width.is_nan() && !scrolls {
                // Matters where a flow breaks its lines.
                space.min(style.max_width)
            } else {
                style.max_width
            };
            // These say what they need to the outside, and still give way if there is less.
            let min = if is_picture(cache) {
                0.0
            } else {
                widths.least.min(max)
            };
            let min = or(style.min_width, min);
            if let Extent::Fill(weight) = fill_or_content {
                // In unlimited space nothing is narrower than its content.
                let min = if scrolls {
                    or(style.min_width, widths.natural)
                } else {
                    min
                };
                Item::new(0.0, inset, min, max).flexible(weight.max(0.0), !scrolls)
            } else {
                Item::new(widths.natural, inset, min, max).flexible(0.0, !scrolls)
            }
        }
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Natural and least width of a program's own layout: what it returns when it may be as wide as it wants.
    fn custom_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) -> Widths {
        let mut most = Widths::default();
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if !cache.has(Flags::LAYER) {
                let style = tree.style(child);
                let widths = {
                    let wants = wants(style, cache, Main::Free);
                    contribution(style, cache, wants)
                };
                most.natural = most.natural.max(widths.natural);
                most.least = most.least.max(widths.least);
            }
        }
        let size = self.run_custom(tree, id, UNLIMITED, UNLIMITED);
        // Trying it out moved the children around.
        tree.cache(id)
            .clear(Flags::WIDTHS.and(Flags::HEIGHT).and(Flags::ARRANGED));
        if size.width < UNLIMITED / 2.0 {
            most.natural = size.width.max(most.least);
        }
        most
    }
}
