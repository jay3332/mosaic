//! Tracks of a `Grid`, sized as CSS grid does it.

use mosaic_abi::{Align, Extent};

use crate::{
    Layout, LayoutStyle, NodeCache, Rect, SLACK, Tracks, Tree, Widths,
    tree::Flags,
    wants::{
        Main, Place, Tall, contribution, cross_width, frame_x, frame_y, least_in_cell, own_height,
        place_y, sideways, wants,
    },
};

/// A column or a row.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Track {
    /// Its size.
    pub size: f32,
    /// Distance from the start of the first track.
    pub offset: f32,
    /// Weight for sharing what is left, for `fr` columns.
    weight: f32,
    /// Is as large as its content.
    hugs: bool,
    /// A child that covers only this track, or something larger that needed it, already set its size.
    settled: bool,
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

/// True when columns divide the width of the grid, which makes the grid fill its parent.
pub(crate) fn shares_width(tracks: &Tracks) -> bool {
    match tracks {
        Tracks::Count(_) | Tracks::Fit(_) => true,
        Tracks::List(list) => list.iter().any(|e| matches!(e, Extent::Fill(_))),
    }
}

/// Columns a child covers. In a `.fit` grid, whose number of columns isn't known in advance, more than one means all of them.
fn columns_covered(style: &LayoutStyle, tracks: &Tracks, count: usize) -> usize {
    match (tracks, usize::from(style.column_span)) {
        (_, 0 | 1) => 1,
        (Tracks::Fit(_), _) => count,
        (_, n) => n.min(count),
    }
}

/// Space from the first to the last of `tracks`.
fn extent_of(tracks: &[Track], gap: f32) -> f32 {
    let sum: f64 = tracks.iter().map(|t| f64::from(t.size)).sum();
    (sum + f64::from(gap) * tracks.len().saturating_sub(1) as f64) as f32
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
            for (track, extra) in tracks.iter_mut().zip(&mut *extra) {
                track.size += std::mem::take(extra);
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
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let style = tree.style(child);
            let wide = columns_covered(style, tracks, columns);
            loop {
                if column + wide > columns {
                    column = 0;
                    row += 1;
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
            cache.column.set(column as u16);
            cache.row.set(row);
            let bottom = row + u32::from(style.row_span.max(1));
            self.taken[column..column + wide].fill(bottom);
            column += wide;
        }
    }

    /// Sizes the columns for a content width, or for content alone, in which case `fr` columns are as narrow as content allows.
    pub(crate) fn size_columns<T: Tree<Id = I>>(&mut self, tree: &T, id: I, space: Option<f32>) {
        let style = tree.style(id);
        let gap = style.gap();
        let shared = Track {
            weight: 1.0,
            ..Track::default()
        };
        self.tracks.clear();
        match &style.columns {
            Tracks::Count(n) => self.tracks.resize(usize::from(*n).max(1), shared),
            Tracks::Fit(least) => {
                // Content alone doesn't say how many fit: one.
                let count = space.map_or(1.0, |space| {
                    let least = least.max(1.0).min(space.max(1.0));
                    ((space + gap + SLACK) / (least + gap)).floor()
                });
                self.tracks
                    .resize((count as usize).clamp(1, usize::from(u16::MAX)), shared);
            }
            Tracks::List(list) => {
                self.tracks.extend(list.iter().map(|e| match e {
                    Extent::Px(v) => Track {
                        size: v.max(0.0),
                        ..Track::default()
                    },
                    Extent::Fill(w) => Track {
                        weight: w.max(0.0),
                        ..Track::default()
                    },
                    _ => Track {
                        hugs: true,
                        ..Track::default()
                    },
                }));
                if self.tracks.is_empty() {
                    self.tracks.push(shared);
                }
            }
        }
        let count = self.tracks.len();
        self.fill_cells(tree, id, count);

        if self.tracks.iter().any(|t| t.hugs) {
            self.spanning.clear();
            for &child in tree.children(id) {
                let cache = tree.cache(child);
                if cache.has(Flags::LAYER) {
                    continue;
                }
                let child_style = tree.style(child);
                let first = usize::from(cache.column.get());
                let count = columns_covered(child_style, &style.columns, count);
                let covered = &mut self.tracks[first..first + count];
                // Columns that share space give way, so what covers one never widens the others.
                if covered.iter().any(|t| t.weight > 0.0) || !covered.iter().any(|t| t.hugs) {
                    continue;
                }
                let wants = wants(child_style, cache, Main::Cell);
                let Widths { natural, least } = contribution(child_style, cache, wants);
                if let [track] = covered {
                    track.size = track.size.max(natural);
                    track.settled = true;
                } else {
                    let given = match wants.x {
                        Extent::Px(_) => least,
                        _ => child_style.min_width.max(frame_x(child_style, cache)),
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
            let weight: f32 = self.tracks.iter().map(|t| t.weight).sum();
            let unit = (space - extent_of(&self.tracks, gap)).max(0.0) / weight.max(1.0);
            for track in self.tracks.iter_mut().filter(|t| t.weight > 0.0) {
                track.size = unit * track.weight;
            }
            line_up(&mut self.tracks, gap);
        }
    }

    /// Natural and least width of a grid's content.
    pub(crate) fn grid_content<T: Tree<Id = I>>(&mut self, tree: &T, id: I) -> Widths {
        self.size_columns(tree, id, None);
        let style = tree.style(id);
        let gap = style.gap();
        let fit = matches!(style.columns, Tracks::Fit(_));
        let mut least = extent_of(&self.tracks, gap);
        // Width of `1fr` with which every child that touches such a column has its natural width.
        let mut unit = 0.0f32;
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let child_style = tree.style(child);
            let first = usize::from(cache.column.get());
            let count = columns_covered(child_style, &style.columns, self.tracks.len());
            let covered = &self.tracks[first..first + count];
            let weight: f32 = covered.iter().map(|t| t.weight).sum();
            if weight > 0.0 {
                let wants = wants(child_style, cache, Main::Cell);
                let widths = contribution(child_style, cache, wants);
                let missing = widths.natural - extent_of(covered, gap);
                unit = unit.max(missing / weight.max(1.0));
                if fit {
                    least = least.max(least_in_cell(child_style, cache, wants, widths));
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
        self.size_columns(tree, id, Some(space));
        let style = tree.style(id);
        let align = style.align.unwrap_or(Align::Stretch);
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let child_style = tree.style(child);
            let first = usize::from(cache.column.get());
            let count = columns_covered(child_style, &style.columns, self.tracks.len());
            let cell = extent_of(&self.tracks[first..first + count], style.gap());
            let stretch = sideways(child_style.align_self.unwrap_or(align)) == Place::Stretch;
            let wants = wants(child_style, cache, Main::Cell);
            let width = cross_width(child_style, cache, wants, cell, stretch);
            self.give_width(child, cache, width);
        }
    }

    /// Sizes the rows, which hug their content. The children are in their cells and know their heights.
    pub(crate) fn size_rows<T: Tree<Id = I>>(&mut self, tree: &T, id: I) {
        let style = tree.style(id);
        let align = style.align.unwrap_or(Align::Stretch);
        let rows = tree
            .children(id)
            .iter()
            .filter(|&&c| !tree.cache(c).has(Flags::LAYER))
            .map(|&c| tree.cache(c).row.get() as usize + usize::from(tree.style(c).row_span.max(1)))
            .max()
            .unwrap_or(0);
        // Finding baselines places what is inside those children, which may size other tracks meanwhile.
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            let child_style = tree.style(child);
            let wants = wants(child_style, cache, Main::Cell);
            if !cache.has(Flags::LAYER)
                && place_y(align, child_style, cache, wants) == Place::Baseline
            {
                self.settled_baseline(tree, child, child_style, cache, wants);
            }
        }
        self.tracks.clear();
        self.tracks.resize(
            rows,
            Track {
                hugs: true,
                ..Track::default()
            },
        );
        self.spanning.clear();
        self.ascents.clear();
        // Below any real distance: a baseline can be above the view it belongs to.
        self.ascents.resize(rows, f32::NEG_INFINITY);
        // Views that line up need the longest distance above the baseline before anything else.
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let child_style = tree.style(child);
            let wants = wants(child_style, cache, Main::Cell);
            if place_y(align, child_style, cache, wants) == Place::Baseline {
                let baseline = self.baseline_of(tree, child);
                let ascent = &mut self.ascents[cache.row.get() as usize];
                *ascent = ascent.max(baseline);
            }
        }
        for &child in tree.children(id) {
            let cache = tree.cache(child);
            if cache.has(Flags::LAYER) {
                continue;
            }
            let child_style = tree.style(child);
            let wants = wants(child_style, cache, Main::Cell);
            let first = cache.row.get() as usize;
            let count = usize::from(child_style.row_span.max(1));
            let shift = self.shift_to_baseline(tree, child, align);
            let need = own_height(child_style, cache, wants) + shift;
            if count == 1 {
                let track = &mut self.tracks[first];
                track.size = track.size.max(need);
                track.settled = true;
            } else {
                let given = match wants.y {
                    Tall::Px(_) => need,
                    _ => child_style.min_height.max(frame_y(child_style, cache)) + shift,
                };
                self.spanning.push(Spanning {
                    first,
                    count,
                    needs: [given, need, need],
                });
            }
        }
        widen(
            &mut self.tracks,
            &mut self.spanning,
            &mut self.extra,
            style.line_gap(),
        );
    }

    /// Height of all rows together.
    pub(crate) fn rows_height(&self, style: &LayoutStyle) -> f32 {
        extent_of(&self.tracks, style.line_gap())
    }

    /// How far a child moves down so that its baseline lines up with the others in its row. Needs the rows.
    pub(crate) fn shift_to_baseline<T: Tree<Id = I>>(
        &mut self,
        tree: &T,
        child: I,
        align: Align,
    ) -> f32 {
        let cache = tree.cache(child);
        let style = tree.style(child);
        let wants = wants(style, cache, Main::Cell);
        if place_y(align, style, cache, wants) == Place::Baseline {
            self.ascents[cache.row.get() as usize] - self.baseline_of(tree, child)
        } else {
            0.0
        }
    }

    /// Divides the height that rows don't need among them, unless the grid places its children itself, and finds where they start.
    pub(crate) fn stretch_rows(&mut self, style: &LayoutStyle, align: Align, space: f32) {
        let free = space - self.rows_height(style);
        if free > 0.0 && align == Align::Stretch {
            let share = free / self.tracks.len() as f32;
            for track in &mut self.tracks {
                track.size += share;
            }
        }
        line_up(&mut self.tracks, style.line_gap());
    }

    /// The cell of a child, relative to the content box. Needs `rows` and, in `tracks`, the columns.
    pub(crate) fn cell_of(
        &self,
        child: &LayoutStyle,
        cache: &NodeCache,
        grid: &LayoutStyle,
    ) -> Rect {
        let first = usize::from(cache.column.get());
        let count = columns_covered(child, &grid.columns, self.tracks.len());
        let columns = &self.tracks[first..first + count];
        let first = cache.row.get() as usize;
        let rows = &self.rows[first..first + usize::from(child.row_span.max(1))];
        Rect::new(
            columns[0].offset,
            rows[0].offset,
            extent_of(columns, grid.gap()),
            extent_of(rows, grid.line_gap()),
        )
    }
}
