//! Second pass down the tree: how high everything becomes, and where it is.

use mosaic_abi::{Align, Justify};

use crate::{
    Layout, NodeCache, Rect, Tree, flex,
    heights::column_item,
    tree::Flags,
    wants::{
        Main, Model, Place, Tall, align_of, limit_height, own_height, place_y, sideways,
        up_and_down, wants,
    },
};

/// Where a line starts, and what it adds to each gap, when `free` is left over for `count` views. What doesn't fit sticks out at the end.
fn spread(justify: Justify, free: f32, count: u32) -> (f32, f32) {
    if free <= 0.0 || count == 0 {
        return (0.0, 0.0);
    }
    let n = count as f32;
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::Between if count == 1 => (0.0, 0.0),
        Justify::Between => (0.0, free / (n - 1.0)),
        Justify::Around => (free / n / 2.0, free / n),
        Justify::Evenly => (free / (n + 1.0), free / (n + 1.0)),
    }
}

/// The content box of a node, for placing children in.
#[derive(Clone, Copy)]
struct Inside {
    /// Width of the node.
    outer: f32,
    /// Padding and border at the start.
    lead_x: f32,
    /// Padding and border at the top.
    lead_y: f32,
    /// Width of the content box.
    width: f32,
    /// Height of the content box.
    height: f32,
    /// Percentages of the height have a meaning.
    given: bool,
    rtl: bool,
}

impl Inside {
    /// The box of a child at a distance from the start and top of the content box.
    #[inline]
    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        let x = self.lead_x + x;
        Rect {
            x: if self.rtl { self.outer - x - width } else { x },
            y: self.lead_y + y,
            width,
            height,
        }
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Places everything inside `top`, which has its box.
    pub(crate) fn arrange<T: Tree<Id = I>>(&mut self, tree: &T, top: I) {
        let from = self.order.len();
        self.order.push(top);
        let mut i = from;
        while let Some(&id) = self.order.get(i) {
            i += 1;
            self.place_children(tree, id);
            let cache = tree.cache(id);
            cache.clear(Flags::BASELINE);
            cache.set(Flags::ARRANGED);
            cache.put(Flags::RTL, self.rtl);
        }
        self.order.truncate(from);
    }

    /// Records the box of a node. Returns true if what is inside has to be placed again.
    #[inline]
    pub(crate) fn give_box(&mut self, id: I, cache: &NodeCache, rect: Rect, given: bool) -> bool {
        let old = cache.rect.replace(rect);
        if old != rect || !cache.has(Flags::PLACED) {
            cache.set(Flags::PLACED);
            if !cache.has(Flags::MOVED) {
                cache.set(Flags::MOVED);
                self.moved.push(id);
            }
        }
        if old.width != rect.width
            || old.height != rect.height
            || cache.has(Flags::GIVEN) != given
            || cache.has(Flags::RTL) != self.rtl
        {
            cache.put(Flags::GIVEN, given);
            cache.clear(Flags::ARRANGED);
        }
        !cache.has(Flags::ARRANGED)
    }

    /// Records the box of a child, and puts it in line if what is inside has to be placed again.
    #[inline]
    fn place(&mut self, id: I, cache: &NodeCache, rect: Rect, given: bool) {
        if self.give_box(id, cache, rect, given) {
            self.order.push(id);
        }
    }

    fn place_children<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let model = Model::of(tree.kind(id), style);
        if model == Model::Leaf || tree.children(id).is_empty() {
            return;
        }
        let cache = tree.cache(id);
        let rect = cache.rect.get();
        let inside = Inside {
            outer: rect.width,
            lead_x: style.lead_x(),
            lead_y: style.lead_y(),
            width: (rect.width - style.inset_x()).max(0.0),
            height: (rect.height - style.inset_y()).max(0.0),
            given: cache.has(Flags::GIVEN) || model.scrolls(),
            rtl: self.rtl,
        };
        match model {
            Model::Leaf => {}
            Model::Row | Model::ScrollX | Model::Flow => self.place_lines(tree, id, model, inside),
            Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                self.place_column(tree, id, model, inside);
            }
            Model::Box => {
                let align = align_of(model, style);
                let cell = Rect::new(0.0, 0.0, inside.width, inside.height);
                for &child in tree.children(id) {
                    if !tree.cache(child).has(Flags::LAYER) {
                        self.place_in_cell(tree, child, align, inside, cell, 0.0);
                    }
                }
            }
            Model::Grid => self.place_grid(tree, id, inside),
            Model::Custom => {
                if rect.height != cache.natural_height.get() || cache.has(Flags::RTL) != self.rtl {
                    self.run_custom(tree, id, inside.width, inside.height);
                }
                for &child in tree.children(id) {
                    let cache = tree.cache(child);
                    if !cache.has(Flags::ARRANGED) && !cache.has(Flags::LAYER) && !cache.is_hidden()
                    {
                        self.order.push(child);
                    }
                }
            }
        }
    }

    fn place_lines<T: Tree<Id = I>>(&mut self, tree: &T, id: I, model: Model, inside: Inside) {
        let style = tree.style(id);
        let align = align_of(model, style);
        let justify = model.justify(style);
        let gap = style.gap();
        self.size_lines(tree, id, model, inside.given.then_some(inside.height));
        if model != Model::Flow {
            // The only line is as high as the row.
            self.lines[0].height = inside.height;
        }
        let mut top = 0.0f64;
        let mut children = tree.children(id).iter().copied();
        for i in 0..self.lines.len() {
            let line = self.lines[i];
            let gaps = f64::from(gap) * f64::from(line.count.saturating_sub(1));
            let free = (f64::from(inside.width) - line.width - gaps) as f32;
            let (start, extra) = spread(justify, free, line.count);
            let mut x = f64::from(start);
            let mut left = line.count;
            while left > 0 {
                let Some(child) = children.next() else { return };
                let cache = tree.cache(child);
                if cache.has(Flags::LAYER) {
                    continue;
                }
                left -= 1;
                let style = tree.style(child);
                let wants = wants(style, cache, model.main());
                let place = place_y(align, style, cache, wants);
                let (height, given) = match wants.y {
                    _ if place == Place::Stretch => (limit_height(style, cache, line.height), true),
                    Tall::Part(p) if inside.given => {
                        (limit_height(style, cache, p * inside.height), true)
                    }
                    Tall::Px(_) | Tall::ByWidth => (own_height(style, cache, wants), true),
                    _ => (own_height(style, cache, wants), false),
                };
                let y = if place == Place::Baseline {
                    line.ascent - self.baseline_of(tree, child)
                } else {
                    place.offset(line.height - height)
                };
                let width = cache.width.get();
                let rect = inside.rect(x as f32, top as f32 + y, width, height);
                self.place(child, cache, rect, given);
                x += f64::from(width) + f64::from(gap) + f64::from(extra);
            }
            top += f64::from(line.height) + f64::from(style.line_gap());
        }
    }

    fn place_column<T: Tree<Id = I>>(&mut self, tree: &T, id: I, model: Model, inside: Inside) {
        let style = tree.style(id);
        let align = align_of(model, style);
        let gap = model.gap(style);
        self.items.clear();
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if !cache.has(Flags::LAYER) {
                let style = tree.style(child);
                let wants = wants(style, cache, model.main());
                self.items.push(column_item(
                    style,
                    cache,
                    wants,
                    inside.height,
                    inside.given,
                    model.scrolls(),
                ));
            }
        }
        let count = self.items.len() as u32;
        let gaps = gap * count.saturating_sub(1) as f32;
        let free = flex::resolve(&mut self.items, inside.height - gaps);
        let (start, extra) = spread(model.justify(style), free, count);
        let mut y = f64::from(start);
        let mut i = 0;
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let height = self.items[i].size;
            i += 1;
            let style = tree.style(child);
            let wants = wants(style, cache, model.main());
            let given = inside.given || matches!(wants.y, Tall::Px(_) | Tall::ByWidth);
            let width = cache.width.get();
            let x = sideways(style.align_self.unwrap_or(align)).offset(inside.width - width);
            self.place(child, cache, inside.rect(x, y as f32, width, height), given);
            y += f64::from(height) + f64::from(gap) + f64::from(extra);
        }
    }

    /// Places a child in a box, or in a cell of a grid, given relative to the content box of the parent.
    fn place_in_cell<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: I,
        align: Align,
        inside: Inside,
        cell: Rect,
        baseline_shift: f32,
    ) {
        let cache = tree.cache(child);
        let style = tree.style(child);
        let wants = wants(style, cache, Main::Cell);
        let align_child = style.align_self.unwrap_or(align);
        let stretches = place_y(align, style, cache, wants) == Place::Stretch;
        let (height, given) = match wants.y {
            Tall::Part(p) => (limit_height(style, cache, p * cell.height), true),
            _ if stretches => (limit_height(style, cache, cell.height), true),
            Tall::Px(_) | Tall::ByWidth => (own_height(style, cache, wants), true),
            _ => (own_height(style, cache, wants), false),
        };
        let place = match wants.y {
            Tall::Auto if stretches => Place::Start,
            _ => up_and_down(align_child),
        };
        let y = place.offset(cell.height - height) + baseline_shift;
        let width = cache.width.get();
        let x = sideways(align_child).offset(cell.width - width);
        let rect = inside.rect(cell.x + x, cell.y + y, width, height);
        self.place(child, cache, rect, given);
    }

    fn place_grid<T: Tree<Id = I>>(&mut self, tree: &T, id: I, inside: Inside) {
        let style = tree.style(id);
        let align = align_of(Model::Grid, style);
        // Rows first: finding baselines may use the tracks for something else.
        self.size_rows(tree, id);
        self.stretch_rows(style, align, inside.height);
        std::mem::swap(&mut self.tracks, &mut self.rows);
        self.size_columns(tree, id, Some(inside.width));
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let cell = self.cell_of(tree.style(child), cache, style);
            let shift = self.shift_to_baseline(tree, child, align);
            self.place_in_cell(tree, child, align, inside, cell, shift);
        }
    }
}
