//! Second pass down the tree: how high everything becomes, and where it is.

use mosaic_abi::{Align, Justify};

use crate::{
    Layout, NodeCache, Rect, Tree, UNLIMITED,
    child::{Child, Rooms, in_line, inside},
    flex,
    heights::{Line, column_item},
    tree::{Flags, at_least, if_so, positive},
    wants::{
        Model, Place, Tall, align_of, sideways, sideways_in_grid, up_and_down, up_and_down_in_box,
    },
};

/// Where a line starts, and what it adds to each gap, when `free` is left over for views with this many gaps between them. What doesn't fit sticks
/// out at the end.
fn spread(justify: Justify, free: f32, gaps: f64) -> (f32, f32) {
    if free <= 0.0 {
        return (0.0, 0.0);
    }
    let n = gaps as f32 + 1.0;
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::Between if n <= 1.0 => (0.0, 0.0),
        Justify::Between => (0.0, free / (n - 1.0)),
        Justify::Around => (free / n / 2.0, free / n),
        Justify::Evenly => (free / (n + 1.0), free / (n + 1.0)),
    }
}

/// The least that is left over across the axis for a child that is too large. Nobody can scroll to what is before the start of the content, so
/// everything in a scroll begins there at the earliest.
#[inline]
fn furthest_out(model: Model) -> f32 {
    if model.scrolls() {
        0.0
    } else {
        f32::NEG_INFINITY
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
            self.mark_arranged(tree.cache(id), tree.is_rtl(id, self.rtl));
        }
    }

    #[inline]
    fn mark_arranged(&self, cache: &NodeCache, rtl: bool) {
        let flags = cache.flags.get();
        let kept = flags.without(Flags::BASELINE.and(Flags::RTL));
        let turned = if_so(rtl, Flags::RTL);
        cache.flags.set(kept.and(Flags::ARRANGED).and(turned));
    }

    /// Records the box of a node, and the height that what is inside is placed for. Returns true if that has to be placed again.
    #[inline]
    pub(crate) fn give_box<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        id: I,
        cache: &NodeCache,
        rect: Rect,
        height: f32,
        given: bool,
    ) -> bool {
        let old = cache.rect.replace(rect);
        let old_height = cache.height.replace(height);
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
            || old_height != height
            || flags.has(Flags::GIVEN) != given
            || flags.has(Flags::RTL) != tree.is_rtl(id, self.rtl)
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
    fn place<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
        rect: Rect,
        height: f32,
        given: bool,
    ) {
        if self.give_box(tree, child.id, child.cache, rect, height, given) {
            if child.cache.has(Flags::LEAF) {
                self.mark_arranged(child.cache, tree.is_rtl(child.id, self.rtl));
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
        let full = cache.full_size();
        let mut room = Room {
            outer: cache.rect.get().width,
            lead_x: 0.0,
            lead_y: 0.0,
            width: full.width,
            height: full.height,
            given: cache.has(Flags::GIVEN) || model.scrolls(),
            rtl: tree.is_rtl(id, self.rtl),
        };
        if !cache.has(Flags::BARE) {
            room.lead_x = style.lead_x();
            room.lead_y = style.lead_y();
            room.width = positive(full.width - style.inset_x());
            room.height = positive(full.height - style.inset_y());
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
                    let own = child.align(align);
                    let places = (sideways(own), up_and_down_in_box(own));
                    self.place_in_cell(tree, &child, align, places, room, cell);
                }
            }
            Model::Grid => self.place_grid(tree, id, room),
            Model::Custom => {
                // At its own height, its children are where they were when that was found, unless it ran again since.
                if full.height != cache.natural_height.get() || cache.has(Flags::UNBOUNDED) {
                    self.run_custom(tree, id, room.width, room.height);
                } else if cache.has(Flags::RUNS_AGAIN) || cache.has(Flags::RTL) != room.rtl {
                    self.run_custom(tree, id, room.width, UNLIMITED);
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
        let folds = tree.cache(id).has(Flags::FOLDS);
        let furthest = furthest_out(model);
        if model == Model::Flow || tree.cache(id).has(Flags::LINES_UP) {
            // The only line of a row is as high as the row, whoever decided that.
            let height = (model != Model::Flow || room.given).then_some(room.height);
            self.size_lines(tree, id, model, height);
        } else {
            let mut line = Line::EMPTY;
            line.height = room.height;
            if justify == Justify::Start && !folds {
                // Then it doesn't matter how long the line is.
                line.count = u32::MAX;
                line.rooms.add(1.0);
            } else {
                for child in inside(tree, id) {
                    let room = child.room();
                    line.width += f64::from(child.cache.width.get()) * f64::from(room);
                    line.count += 1;
                    line.rooms.add(room);
                }
            }
            self.lines.clear();
            self.lines.push(line);
        }
        // What percentages of the height are a part of.
        let whole = if room.given { room.height } else { f32::NAN };
        let mut top = 0.0f64;
        let mut children = inside(tree, id);
        for i in 0..self.lines.len() {
            let line = self.lines[i];
            let gaps = line.rooms.gaps();
            let free = (f64::from(room.width) - line.width - f64::from(gap) * gaps) as f32;
            let (start, extra) = spread(justify, free, gaps);
            let gap = f64::from(gap) + f64::from(extra);
            let mut gaps = line.rooms.walk();
            let mut x = f64::from(start);
            for _ in 0..line.count {
                let Some(child) = children.next() else {
                    return;
                };
                let place = child.place_y(align);
                let (height, given) = match child.wants.y() {
                    _ if place == Place::Stretch => (child.limit_height(line.height, whole), true),
                    Tall::Part(p) if room.given => {
                        (child.limit_height(p * room.height, whole), true)
                    }
                    _ => (child.own_height_in(whole), child.wants.gives_height()),
                };
                let y = if place == Place::Baseline {
                    line.ascent - self.baseline_in_line(tree, &child)
                } else {
                    place.offset(at_least(line.height - height, furthest))
                };
                let part = child.room();
                let width = child.cache.width.get() * part;
                let (before, after) = gaps(part);
                x += before * gap;
                let rect = room.rect(x as f32, top as f32 + y, width, height);
                self.place(tree, &child, rect, height, given);
                x += f64::from(width) + after * gap;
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
        let hugs = !room.given && cache.height.get() == cache.natural_height.get();
        let mut free = 0.0;
        let mut rooms = Rooms::NONE;
        if !hugs {
            self.items.clear();
            for child in in_line(tree, id) {
                let part = child.room();
                rooms.add(part);
                let item = column_item(&child, room.height, room.given, model.scrolls());
                self.items.push(item.in_room(part));
            }
            let gaps = gap * rooms.gaps() as f32;
            free = flex::resolve(&mut self.items, room.height - gaps);
        } else if cache.has(Flags::FOLDS) {
            in_line(tree, id).for_each(|child| rooms.add(child.room()));
        } else {
            rooms.add(1.0);
        }
        let (start, extra) = spread(model.justify(style), free, rooms.gaps());
        let gap = f64::from(gap) + f64::from(extra);
        let furthest = furthest_out(model);
        let mut gaps = rooms.walk();
        let mut y = f64::from(start);
        let mut i = 0;
        for child in inside(tree, id) {
            let width = child.cache.width.get();
            let free = at_least(room.width - width, furthest);
            let x = child.place_x(align).offset(free);
            if child.is_apart() {
                let (y, height) = (tree.apart(child.id).unwrap_or(0.0), child.own_height());
                let given = child.wants.gives_height();
                self.place(tree, &child, room.rect(x, y, width, height), height, given);
                continue;
            }
            let height = if hugs {
                child.own_height()
            } else {
                self.items[i].size
            };
            let given = room.given || child.wants.gives_height();
            let part = child.room();
            let (before, after) = gaps(part);
            y += before * gap;
            let rect = room.rect(x, y as f32, width, height * part);
            self.place(tree, &child, rect, height, given);
            y += f64::from(rect.height) + after * gap;
            i += 1;
        }
    }

    /// Places a child in a box, or in a cell of a grid, given relative to the content box of the parent. `places` is what `align` means there,
    /// across and down.
    fn place_in_cell<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
        align: Align,
        (across, down): (Place, Place),
        room: Room,
        cell: Rect,
    ) {
        let stretches = child.place_y(align) == Place::Stretch;
        let (height, given) = match child.wants.y() {
            Tall::Part(p) => (child.limit_height(p * cell.height, cell.height), true),
            _ if stretches => (child.limit_height(cell.height, cell.height), true),
            _ => (child.own_height_in(cell.height), child.wants.gives_height()),
        };
        let place = match child.wants.y() {
            Tall::Auto if stretches => Place::Start,
            _ => down,
        };
        let taken = height * child.room();
        let y = place.offset(cell.height - taken);
        let width = child.cache.width.get();
        let x = across.offset(cell.width - width);
        let rect = room.rect(cell.x + x, cell.y + y, width, taken);
        self.place(tree, child, rect, height, given);
    }

    fn place_grid<T: Tree<Id = I>>(&mut self, tree: &T, id: I, room: Room) {
        let style = tree.style(id);
        let align = align_of(Model::Grid, style);
        // Rows first: finding baselines may use the tracks for something else.
        self.size_rows(tree, id);
        self.spread_rows(style, align, room.height);
        std::mem::swap(&mut self.tracks, &mut self.rows);
        self.size_columns(tree, id, Some(room.width), false);
        for child in inside(tree, id) {
            let mut cell = self.cell_of(&child, style);
            cell.y += self.shift_to_baseline(tree, &child, align);
            let own = child.align(align);
            let places = (sideways_in_grid(own), up_and_down(own));
            self.place_in_cell(tree, &child, align, places, room, cell);
        }
    }
}
