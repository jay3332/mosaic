//! Second pass down the tree: how high everything becomes, and where it is.

use mosaic_abi::{Align, Justify};

use crate::{
    Layout, NodeCache, Rect, Tree,
    child::{Child, inside},
    flex,
    heights::{Line, column_item},
    tree::{Flags, if_so, positive},
    wants::{Model, Place, Tall, align_of, up_and_down_in_cell},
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
struct Room {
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

impl Room {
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
        self.order.push((top, false));
        while self.order.len() > from {
            let Some((id, _)) = self.order.pop() else {
                break;
            };
            let children_from = self.order.len();
            self.place_children(tree, id);
            self.order[children_from..].reverse();
            self.mark_arranged(tree.cache(id));
        }
    }

    #[inline]
    fn mark_arranged(&self, cache: &NodeCache) {
        let flags = cache.flags.get();
        let kept = flags.without(Flags::BASELINE.and(Flags::RTL));
        let rtl = if_so(self.rtl, Flags::RTL);
        cache.flags.set(kept.and(Flags::ARRANGED).and(rtl));
    }

    /// Records the box of a node. Returns true if what is inside has to be placed again.
    #[inline]
    pub(crate) fn give_box(&mut self, id: I, cache: &NodeCache, rect: Rect, given: bool) -> bool {
        let old = cache.rect.replace(rect);
        let mut flags = cache.flags.get();
        if (old != rect || !flags.has(Flags::PLACED)) && !flags.has(Flags::MOVED) {
            if self.trying > 0 {
                // It may end up where it was.
                self.tried
                    .push((id, flags.has(Flags::PLACED).then_some(old)));
                flags = flags.and(Flags::MOVED);
            } else {
                self.moved.push(id);
            }
            flags = flags.and(Flags::PLACED);
        }
        if old.width != rect.width
            || old.height != rect.height
            || flags.has(Flags::GIVEN) != given
            || flags.has(Flags::RTL) != self.rtl
        {
            flags = flags
                .without(Flags::ARRANGED.and(Flags::GIVEN))
                .and(if_so(given, Flags::GIVEN));
        }
        cache.flags.set(flags);
        !flags.has(Flags::ARRANGED)
    }

    /// Records the box of a child, and puts it in line if what is inside has to be placed again.
    #[inline]
    fn place<T: Tree<Id = I>>(&mut self, child: &Child<'_, T>, rect: Rect, given: bool) {
        if self.give_box(child.id, child.cache, rect, given) {
            if child.cache.has(Flags::LEAF) {
                self.mark_arranged(child.cache);
            } else {
                self.order.push((child.id, false));
            }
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
        let mut room = Room {
            outer: rect.width,
            lead_x: 0.0,
            lead_y: 0.0,
            width: rect.width,
            height: rect.height,
            given: cache.has(Flags::GIVEN) || model.scrolls(),
            rtl: self.rtl,
        };
        if !cache.has(Flags::BARE) {
            room.lead_x = style.lead_x();
            room.lead_y = style.lead_y();
            room.width = positive(rect.width - style.inset_x());
            room.height = positive(rect.height - style.inset_y());
        }
        match model {
            Model::Leaf => {}
            Model::Row | Model::ScrollX | Model::Flow => self.place_lines(tree, id, model, room),
            Model::Column | Model::ScrollY | Model::ScrollBoth | Model::Layer => {
                self.place_column(tree, id, model, room);
            }
            Model::Box => {
                let align = align_of(model, style);
                let cell = Rect::new(0.0, 0.0, room.width, room.height);
                for child in inside(tree, id) {
                    self.place_in_cell(&child, align, room, cell, 0.0);
                }
            }
            Model::Grid => self.place_grid(tree, id, room),
            Model::Custom => {
                if rect.height != cache.natural_height.get() || cache.has(Flags::RTL) != self.rtl {
                    self.run_custom(tree, id, room.width, room.height);
                }
                for child in inside(tree, id) {
                    if !child.cache.has(Flags::ARRANGED) && !child.cache.is_hidden() {
                        self.order.push((child.id, false));
                    }
                }
            }
        }
    }

    fn place_lines<T: Tree<Id = I>>(&mut self, tree: &T, id: I, model: Model, room: Room) {
        let style = tree.style(id);
        let align = align_of(model, style);
        let justify = model.justify(style);
        let gap = style.gap();
        if model == Model::Flow || tree.cache(id).has(Flags::LINES_UP) {
            // The only line of a row is as high as the row, whoever decided that.
            let height = (model != Model::Flow || room.given).then_some(room.height);
            self.size_lines(tree, id, model, height);
        } else {
            let mut line = Line::EMPTY;
            line.height = room.height;
            if justify == Justify::Start {
                // Then it doesn't matter how long the line is.
                line.count = u32::MAX;
            } else {
                for child in inside(tree, id) {
                    line.width += f64::from(child.cache.width.get());
                    line.count += 1;
                }
            }
            self.lines.clear();
            self.lines.push(line);
        }
        let mut top = 0.0f64;
        let mut children = inside(tree, id);
        for i in 0..self.lines.len() {
            let line = self.lines[i];
            let gaps = f64::from(gap) * f64::from(line.count.saturating_sub(1));
            let free = (f64::from(room.width) - line.width - gaps) as f32;
            let (start, extra) = spread(justify, free, line.count);
            let mut x = f64::from(start);
            for _ in 0..line.count {
                let Some(child) = children.next() else {
                    return;
                };
                let place = child.place_y(align);
                let (height, given) = match child.wants.y() {
                    _ if place == Place::Stretch => (child.limit_height(line.height), true),
                    Tall::Part(p) if room.given => (child.limit_height(p * room.height), true),
                    _ => (child.own_height(), child.wants.gives_height()),
                };
                let y = if place == Place::Baseline {
                    let baseline = child.text_baseline();
                    line.ascent - baseline.unwrap_or_else(|| self.baseline_of(tree, child.id))
                } else {
                    place.offset(line.height - height)
                };
                let width = child.cache.width.get();
                let rect = room.rect(x as f32, top as f32 + y, width, height);
                self.place(&child, rect, given);
                x += f64::from(width) + f64::from(gap) + f64::from(extra);
            }
            top += f64::from(line.height) + f64::from(style.line_gap());
        }
    }

    fn place_column<T: Tree<Id = I>>(&mut self, tree: &T, id: I, model: Model, room: Room) {
        let style = tree.style(id);
        let align = align_of(model, style);
        let gap = model.gap(style);
        let cache = tree.cache(id);
        // As high as its content, so everything has its own height.
        let hugs = !room.given && cache.rect.get().height == cache.natural_height.get();
        let (mut free, mut count) = (0.0, 0);
        if !hugs {
            self.items.clear();
            self.items.extend(
                inside(tree, id)
                    .map(|child| column_item(&child, room.height, room.given, model.scrolls())),
            );
            count = self.items.len() as u32;
            let gaps = gap * count.saturating_sub(1) as f32;
            free = flex::resolve(&mut self.items, room.height - gaps);
        }
        let (start, extra) = spread(model.justify(style), free, count);
        let mut y = f64::from(start);
        let mut i = 0;
        for &id in tree.children(id) {
            let child = Child::known(tree, id);
            if child.is_layer() {
                continue;
            }
            let height = if hugs {
                child.own_height()
            } else {
                self.items[i].size
            };
            let given = room.given || child.wants.gives_height();
            let width = child.cache.width.get();
            let x = child.place_x(align).offset(room.width - width);
            self.place(&child, room.rect(x, y as f32, width, height), given);
            y += f64::from(height) + f64::from(gap) + f64::from(extra);
            i += 1;
        }
    }

    /// Places a child in a box, or in a cell of a grid, given relative to the content box of the parent.
    fn place_in_cell<T: Tree<Id = I>>(
        &mut self,
        child: &Child<'_, T>,
        align: Align,
        room: Room,
        cell: Rect,
        baseline_shift: f32,
    ) {
        let stretches = child.place_y(align) == Place::Stretch;
        let (height, given) = match child.wants.y() {
            Tall::Part(p) => (child.limit_height(p * cell.height), true),
            _ if stretches => (child.limit_height(cell.height), true),
            _ => (child.own_height(), child.wants.gives_height()),
        };
        let place = match child.wants.y() {
            Tall::Auto if stretches => Place::Start,
            _ => up_and_down_in_cell(child.align(align)),
        };
        let y = place.offset(cell.height - height) + baseline_shift;
        let width = child.cache.width.get();
        let x = child.place_x(align).offset(cell.width - width);
        let rect = room.rect(cell.x + x, cell.y + y, width, height);
        self.place(child, rect, given);
    }

    fn place_grid<T: Tree<Id = I>>(&mut self, tree: &T, id: I, room: Room) {
        let style = tree.style(id);
        let align = align_of(Model::Grid, style);
        // Rows first: finding baselines may use the tracks for something else.
        self.size_rows(tree, id);
        self.stretch_rows(style, align, room.height);
        std::mem::swap(&mut self.tracks, &mut self.rows);
        self.size_columns(tree, id, Some(room.width), false);
        for child in inside(tree, id) {
            let cell = self.cell_of(&child, style);
            let shift = self.shift_to_baseline(tree, &child, align);
            self.place_in_cell(&child, align, room, cell, shift);
        }
    }
}
