//! Tracks of a `Grid`, sized as CSS grid does it.

use mosaic_abi::{Align, Extent};

use crate::{
    Layout, LayoutStyle, Rect, SLACK, Tracks, Tree, Widths,
    child::{Child, Within, inside},
    tree::{Flags, if_so, length},
    wants::{Main, Model, Place, Tall, align_of, sideways_in_grid},
};

/// A column or a row.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Track {
    /// Its size.
    pub size: f32,
    /// Distance from the start of the first track.
    pub offset: f32,
    /// Has a weight, which may be 0, so it gives way to its content.
    shares: bool,
    /// Weight for sharing what is left, for `fr` columns.
    weight: f32,
    /// Is as large as its content.
    hugs: bool,
    /// A child that covers only this track, or something larger that needed it, already set its size.
    settled: bool,
}

impl Track {
    /// One that shares the free space.
    fn share(weight: f32) -> Self {
        Self {
            shares: true,
            weight,
            ..Self::default()
        }
    }

    /// One that is as large as its content.
    fn hugging() -> Self {
        Self {
            hugs: true,
            ..Self::default()
        }
    }

    /// One that is written in a list.
    fn of(extent: Extent) -> Self {
        match extent {
            Extent::Px(v) => Self {
                size: length(v),
                ..Self::default()
            },
            Extent::Fill(w) => Self::share(length(w)),
            _ => Self::hugging(),
        }
    }
}

/// Something covering several tracks.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spanning {
    first: usize,
    count: usize,
    /// What it asks for in each step.
    needs: [f32; STEPS],
}

/// CSS sizes tracks in steps: first for the sizes things are given, then for the least size of content, then for its natural size.
const STEPS: usize = 3;

#[inline]
fn shares(list: &[Extent]) -> bool {
    list.iter().any(|e| matches!(e, Extent::Fill(_)))
}

/// What a grid tells its parent. Columns that divide its width make it fill the parent. With a row that gives way it can be lower than its content
/// if something inside can. The children know what they want.
pub(crate) fn facts<T: Tree>(tree: &T, id: T::Id, style: &LayoutStyle) -> Flags {
    let fills = match &style.columns {
        Tracks::Count(_) | Tracks::Fit { .. } => true,
        Tracks::List(list) => shares(list),
    };
    let mut facts = if_so(fills, Flags::FILLS_X);
    if shares(style.rows()) {
        let align = align_of(Model::Grid, style);
        for child in inside(tree, id) {
            let scrolls = child.holds_scroll();
            let shrinks = scrolls || child.can_shrink() && child.place_y(align) == Place::Stretch;
            facts = facts.and(if_so(scrolls, Flags::HOLDS_SCROLL));
            facts = facts.and(if_so(shrinks, Flags::SHRINKS_Y));
        }
    }
    facts
}

/// Columns a child covers. Where their number isn't known in advance, more than one means all of them.
fn columns_covered(style: &LayoutStyle, tracks: &Tracks, count: usize) -> usize {
    match (tracks, usize::from(style.column_span)) {
        (_, 0 | 1) => 1,
        (Tracks::Fit { .. }, _) => count,
        (_, n) => n.min(count),
    }
}

/// How many of `count` equal columns something stands in. One child that covers all of them keeps them all.
fn columns_used<T: Tree>(tree: &T, id: T::Id, count: usize) -> usize {
    let mut used = 0;
    for child in inside(tree, id) {
        if child.style().column_span > 1 {
            return count;
        }
        used += 1;
        if used == count {
            break;
        }
    }
    used.max(1)
}

/// Space from the first to the last of `tracks`.
fn extent_of(tracks: &[Track], gap: f32) -> f32 {
    let sum: f64 = tracks.iter().map(|t| f64::from(t.size)).sum();
    (sum + f64::from(gap) * tracks.len().saturating_sub(1) as f64) as f32
}

/// The size of `1fr` with which `covered` has room for something that needs this much.
#[inline]
fn unit_for(covered: &[Track], need: f32, gap: f32) -> f32 {
    let weight: f32 = covered.iter().map(|t| t.weight).sum();
    (need - extent_of(covered, gap)) / weight.max(1.0)
}

/// Divides what the other tracks leave of `space` among those that share it.
#[inline]
fn share_out(tracks: &mut [Track], space: f32, gap: f32) {
    let weight: f32 = tracks.iter().map(|t| t.weight).sum();
    let unit = (space - extent_of(tracks, gap)).max(0.0) / weight.max(1.0);
    for track in tracks.iter_mut().filter(|t| t.shares) {
        track.size = unit * track.weight;
    }
}

/// Gives each track its place after the ones before it.
fn line_up(tracks: &mut [Track], gap: f32) {
    let mut at = 0.0f64;
    for track in tracks {
        track.offset = at as f32;
        at += f64::from(track.size) + f64::from(gap);
    }
}

/// Makes tracks large enough for the things that cover several of them, narrowest things first.
///
/// What is missing is divided equally among the covered tracks that nothing has sized yet, or else among all of them that hug.
/// Things that cover the same number of tracks are looked at together, and each track gets the most that any of them asks for.
fn widen(tracks: &mut [Track], spanning: &mut [Spanning], extra: &mut Vec<f32>, gap: f32) {
    spanning.sort_by_key(|s| s.count);
    extra.clear();
    extra.resize(tracks.len(), 0.0);
    for group in spanning.chunk_by(|a, b| a.count == b.count) {
        for step in 0..STEPS {
            for s in group {
                let covered = &tracks[s.first..s.first + s.count];
                let missing = s.needs[step] - extent_of(covered, gap);
                let open = covered.iter().filter(|t| t.hugs && !t.settled).count();
                let hugging = covered.iter().filter(|t| t.hugs).count();
                if missing <= 0.0 || hugging == 0 {
                    continue;
                }
                let share = missing / if open > 0 { open } else { hugging } as f32;
                for (track, extra) in covered.iter().zip(&mut extra[s.first..]) {
                    if track.hugs && (open == 0 || !track.settled) {
                        *extra = extra.max(share);
                    }
                }
            }
            for s in group {
                let covered = s.first..s.first + s.count;
                for (track, extra) in tracks[covered.clone()].iter_mut().zip(&mut extra[covered]) {
                    track.size += std::mem::take(extra);
                }
            }
        }
        for s in group {
            for track in &mut tracks[s.first..s.first + s.count] {
                track.settled = true;
            }
        }
    }
}

impl<I: Copy + Eq> Layout<I> {
    /// Puts each child into the first free cell after the one before it.
    fn fill_cells<T: Tree<Id = I>>(&mut self, tree: &T, id: I, columns: usize) {
        let tracks = &tree.style(id).columns;
        // How many rows from the top each column is taken.
        self.taken.clear();
        self.taken.resize(columns, 0);
        let (mut row, mut column) = (0u32, 0usize);
        for child in inside(tree, id) {
            let wide = columns_covered(child.style(), tracks, columns);
            let mut whole_row = false;
            loop {
                if column + wide > columns {
                    // Where the whole row has no room, those below don't either until something in it ends.
                    let ends = self.taken.iter().copied().filter(|&t| whole_row && t > row);
                    row = ends.min().unwrap_or(row + 1);
                    column = 0;
                    whole_row = true;
                    continue;
                }
                match self.taken[column..column + wide]
                    .iter()
                    .rposition(|&t| t > row)
                {
                    Some(blocked) => column += blocked + 1,
                    None => break,
                }
            }
            child.cache.column.set(column as u16);
            child.cache.row.set(row);
            let bottom = row + u32::from(child.style().row_span.max(1));
            self.taken[column..column + wide].fill(bottom);
            column += wide;
        }
    }

    /// Sizes the columns for a content width, or for content alone, in which case `fr` columns are as narrow as content allows. Unless they
    /// are in the right cells already, `fill` puts the children there.
    pub(crate) fn size_columns<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        id: I,
        space: Option<f32>,
        fill: bool,
    ) {
        let style = tree.style(id);
        let gap = style.gap();
        let shared = Track::share(1.0);
        self.tracks.clear();
        match &style.columns {
            Tracks::Count(n) => self.tracks.resize(usize::from(*n).max(1), shared),
            Tracks::Fit { least, most, fills } => {
                // Content alone doesn't say how many fit: one.
                let count = space.map_or(1.0, |space| {
                    let least = length(*least).max(1.0).min(space.max(1.0));
                    ((space + gap + SLACK) / (least + gap)).floor()
                });
                let mut count = (count as usize).clamp(1, usize::from(*most).max(1));
                if *fills {
                    count = columns_used(tree, id, count);
                }
                self.tracks.resize(count, shared);
            }
            Tracks::List(list) => {
                // The number of a column has 16 bits.
                let list = &list[..list.len().min(usize::from(u16::MAX))];
                self.tracks.extend(list.iter().map(|e| Track::of(*e)));
                if self.tracks.is_empty() {
                    self.tracks.push(shared);
                }
            }
        }
        let count = self.tracks.len();
        if fill {
            self.fill_cells(tree, id, count);
        }

        if self.tracks.iter().any(|t| t.hugs) {
            self.spanning.clear();
            for child in inside(tree, id) {
                let first = usize::from(child.cache.column.get());
                let count = columns_covered(child.style(), &style.columns, count);
                let covered = &mut self.tracks[first..first + count];
                // Columns that share space give way, so what covers one never widens the others.
                if covered.iter().any(|t| t.shares) || !covered.iter().any(|t| t.hugs) {
                    continue;
                }
                let Widths { natural, least } = child.contribution();
                if let [track] = covered {
                    track.size = track.size.max(natural);
                    track.settled = true;
                } else {
                    let given = match child.wants.x() {
                        Extent::Px(_) => least,
                        _ => child.limits_x(Within::Nothing).0.max(child.frame_x()),
                    };
                    self.spanning.push(Spanning {
                        first,
                        count,
                        needs: [given, least, natural],
                    });
                }
            }
            widen(&mut self.tracks, &mut self.spanning, &mut self.extra, gap);
        }

        if let Some(space) = space {
            share_out(&mut self.tracks, space, gap);
            line_up(&mut self.tracks, gap);
        }
    }

    /// Natural and least width of a grid's content.
    pub(crate) fn grid_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) -> Widths {
        for &id in tree.children(id) {
            let cache = tree.cache(id);
            if !cache.has(Flags::LAYER) {
                Child::new(tree, id, Main::Cell).adopt();
            }
        }
        self.size_columns(tree, id, None, true);
        let style = tree.style(id);
        let gap = style.gap();
        let fit = matches!(style.columns, Tracks::Fit { .. });
        let mut least = extent_of(&self.tracks, gap);
        // Width of `1fr` with which every child that touches such a column has its natural width.
        let mut unit = 0.0f32;
        for child in inside(tree, id) {
            let first = usize::from(child.cache.column.get());
            let count = columns_covered(child.style(), &style.columns, self.tracks.len());
            let covered = &self.tracks[first..first + count];
            if covered.iter().any(|t| t.shares) {
                let widths = child.contribution();
                unit = unit.max(unit_for(covered, widths.natural, gap));
                if fit {
                    least = least.max(child.least_in_cell(widths));
                }
            }
        }
        let weight: f32 = self.tracks.iter().map(|t| t.weight).sum();
        Widths {
            natural: extent_of(&self.tracks, gap) + unit * weight,
            least,
        }
    }

    /// Gives the children of a grid their widths.
    pub(crate) fn spread_columns<T: Tree<Id = I>>(&mut self, tree: &T, id: I, space: f32) {
        self.size_columns(tree, id, Some(space), true);
        let style = tree.style(id);
        let align = align_of(Model::Grid, style);
        for child in inside(tree, id) {
            let first = usize::from(child.cache.column.get());
            let count = columns_covered(child.style(), &style.columns, self.tracks.len());
            let cell = extent_of(&self.tracks[first..first + count], style.gap());
            let stretch = sideways_in_grid(child.align(align)) == Place::Stretch;
            let width = child.cross_width(cell, stretch);
            self.give_width(tree, &child, width);
        }
    }

    /// Sizes the rows that don't share the height, and returns how high all of them have to be together. The children are in their cells and know
    /// their heights.
    pub(crate) fn size_rows<T: Tree<Id = I>>(&mut self, tree: &T, id: I) -> f32 {
        let style = tree.style(id);
        let align = align_of(Model::Grid, style);
        let gap = style.line_gap();
        let written = style.rows();
        let shares = shares(written);
        let mut rows = written.len();
        for child in inside(tree, id) {
            let bottom =
                child.cache.row.get() as usize + usize::from(child.style().row_span.max(1));
            rows = rows.max(bottom);
            // Finding baselines places what is inside those children, which may size other tracks meanwhile.
            if child.place_y(align) == Place::Baseline {
                self.settled_baseline(tree, &child);
            }
        }
        self.tracks.clear();
        self.tracks.extend(written.iter().map(|e| Track::of(*e)));
        self.tracks.resize(rows, Track::hugging());
        self.spanning.clear();
        self.ascents.clear();
        // Below any real distance: a baseline can be above the view it belongs to.
        self.ascents.resize(rows, f32::NEG_INFINITY);
        // Views that line up need the longest distance above the baseline before anything else.
        for child in inside(tree, id) {
            if child.place_y(align) == Place::Baseline {
                let baseline = self.baseline_in_line(tree, &child);
                let ascent = &mut self.ascents[child.cache.row.get() as usize];
                *ascent = ascent.max(baseline);
            }
        }
        for child in inside(tree, id) {
            let first = child.cache.row.get() as usize;
            let count = usize::from(child.style().row_span.max(1));
            if shares && self.tracks[first..first + count].iter().any(|t| t.shares) {
                // Rows that share the height give way, so what covers one never makes the others higher.
                continue;
            }
            let shift = self.shift_to_baseline(tree, &child, align);
            let need = child.own_height() * child.room() + shift;
            if count == 1 {
                let track = &mut self.tracks[first];
                if track.hugs {
                    track.size = track.size.max(need);
                    track.settled = true;
                }
            } else {
                let given = match child.wants.y() {
                    Tall::Px(_) => need,
                    _ => child.limits_y(f32::NAN).0.max(child.frame_y()) + shift,
                };
                self.spanning.push(Spanning {
                    first,
                    count,
                    needs: [given, need, need],
                });
            }
        }
        widen(&mut self.tracks, &mut self.spanning, &mut self.extra, gap);
        let height = extent_of(&self.tracks, gap);
        if shares {
            height + self.height_to_share(tree, id, align, gap)
        } else {
            height
        }
    }

    /// The height that the rows with a weight need together, so that every child that touches one has its own height. Needs the others.
    fn height_to_share<T: Tree<Id = I>>(&mut self, tree: &T, id: I, align: Align, gap: f32) -> f32 {
        let mut unit = 0.0f32;
        for child in inside(tree, id) {
            let first = child.cache.row.get() as usize;
            let count = usize::from(child.style().row_span.max(1));
            if self.tracks[first..first + count].iter().any(|t| t.shares) {
                let shift = self.shift_to_baseline(tree, &child, align);
                let need = child.own_height() * child.room() + shift;
                unit = unit.max(unit_for(&self.tracks[first..first + count], need, gap));
            }
        }
        unit * self.tracks.iter().map(|t| t.weight).sum::<f32>()
    }

    /// How far a child moves down so that its baseline lines up with the others in its row. Needs the rows.
    pub(crate) fn shift_to_baseline<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: &Child<'_, T>,
        align: Align,
    ) -> f32 {
        if child.place_y(align) == Place::Baseline {
            let baseline = self.baseline_in_line(tree, child);
            self.ascents[child.cache.row.get() as usize] - baseline
        } else {
            0.0
        }
    }

    /// Divides the height that is left: first among the rows that share it, and then, unless the grid places its children itself, among those that
    /// aren't written out. Finds where the rows start.
    pub(crate) fn spread_rows(&mut self, style: &LayoutStyle, align: Align, space: f32) {
        let gap = style.line_gap();
        let written = style.rows();
        if shares(written) {
            share_out(&mut self.tracks, space, gap);
        }
        if align == Align::Stretch && self.tracks.len() > written.len() {
            let free = space - extent_of(&self.tracks, gap);
            let others = &mut self.tracks[written.len()..];
            if free > 0.0 {
                let share = free / others.len() as f32;
                for track in others {
                    track.size += share;
                }
            }
        }
        line_up(&mut self.tracks, gap);
    }

    /// The cell of a child, relative to the content box. Needs `rows` and, in `tracks`, the columns.
    pub(crate) fn cell_of<T: Tree<Id = I>>(
        &self,
        child: &Child<'_, T>,
        grid: &LayoutStyle,
    ) -> Rect {
        let first = usize::from(child.cache.column.get());
        let count = columns_covered(child.style(), &grid.columns, self.tracks.len());
        let columns = &self.tracks[first..first + count];
        let first = child.cache.row.get() as usize;
        let rows = &self.rows[first..first + usize::from(child.style().row_span.max(1))];
        Rect::new(
            columns[0].offset,
            rows[0].offset,
            extent_of(columns, grid.gap()),
            extent_of(rows, grid.line_gap()),
        )
    }
}
