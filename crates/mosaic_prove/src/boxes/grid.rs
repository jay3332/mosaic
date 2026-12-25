//! Grids.
//!
//! The number of columns is known or one of a few, each with a condition. Children that cover one cell each get their column and row by
//! counting, which also works for the items of a list. If some cover more, they are put into their cells as the engine does it, provided
//! that it is known which children there are.

use std::rc::Rc;

use mosaic_abi::Align;
use mosaic_solver::{Formula, Rational, Term};

use super::{
    Cases, Child, Ext, Geometry, Metric, NodeId, Tracks, WIDEST, rest::What, tolerance,
    wants::Place,
};
use crate::math::{Range, is_false, is_true};

/// The most columns of a `.fit` grid that are looked at one by one.
const MOST_COLUMNS: i64 = 24;
/// The most children whose rows are followed exactly, and the most rows that are written out.
const MOST_EXACT: usize = 8;

/// The cell of a child, relative to the content box.
#[derive(Clone, Debug)]
pub(crate) struct Cell {
    pub x: Term,
    pub y: Term,
    pub width: Term,
    pub height: Term,
}

/// Where the children of a grid are.
#[derive(Clone, Debug)]
pub(crate) struct Grid {
    /// Column, row, and how many of each a child covers.
    slots: Vec<Slot>,
}

#[derive(Clone, Debug)]
struct Slot {
    id: NodeId,
    /// When it is there.
    there: Formula,
    x: Term,
    width: Term,
    row: Term,
    rows: u16,
}

/// The top and the height of the cell of each child, and the height of all rows.
pub(super) type Rows = (Vec<(Term, Term)>, Term);

/// Columns, one way there may be.
struct Columns {
    when: Formula,
    /// Weight for sharing, or size.
    tracks: Vec<Track>,
}

/// A column, or a row that is written out.
#[derive(Clone, Debug)]
enum Track {
    Px(Term),
    Share(Term),
    Hug,
}

impl Track {
    /// The tracks of a list, if each entry is known.
    fn all_of(list: &[Cases<Ext>]) -> Option<Vec<Self>> {
        let of = |cases: &Cases<Ext>| {
            Some(match cases.only()? {
                Ext::Px(v) => Self::Px(v.clone()),
                Ext::Fill(w) => Self::Share(w.clone()),
                _ => Self::Hug,
            })
        };
        list.iter().map(of).collect()
    }

    /// Its part of what is free.
    fn weight(&self) -> Term {
        match self {
            Self::Share(w) => w.clone(),
            _ => Term::zero(),
        }
    }
}

/// The cells of some children in one case: first column, row, and columns covered.
type Places = Vec<Option<(Term, Term, usize)>>;

impl Geometry {
    fn grid_columns(&mut self, id: NodeId, space: Option<&Term>) -> Option<Vec<Columns>> {
        let style = self.style(id);
        let mut all = Vec::new();
        for (when, tracks) in style.columns.iter() {
            match tracks {
                Tracks::Count(n) => all.push(Columns {
                    when: when.clone(),
                    tracks: vec![Track::Share(1.into()); usize::from((*n).max(1))],
                }),
                Tracks::Fit { least, most, fills } => {
                    let Some(space) = space else {
                        // Content alone doesn't say how many fit.
                        all.push(Columns {
                            when: when.clone(),
                            tracks: vec![Track::Share(1.into())],
                        });
                        continue;
                    };
                    let step = self.cx.max([least.clone(), 1.into()]) + &style.gap;
                    let with_gap = space + &style.gap;
                    let widest = self.cx.range(&with_gap).hi.unwrap_or(WIDEST.into());
                    let narrowest = self.cx.range(&step).lo?;
                    let limit = most.map_or(i64::MAX, |most| i64::from(most).max(1));
                    let most = (widest / narrowest).floor().to_i64()?.clamp(1, limit);
                    if most > MOST_COLUMNS {
                        return None;
                    }
                    let used = fills.then(|| self.columns_used(id));
                    let mut enough = Formula::TRUE;
                    for n in 1..=most {
                        // The engine accepts a little less than it needs, and rounds.
                        let needed = &step * (n + 1);
                        let sure = self.cx.le(&needed, &with_gap);
                        let maybe = self
                            .cx
                            .le(&needed, &(&with_gap + tolerance() * Rational::from(2)));
                        let more = if n == most || is_false(&maybe) {
                            Formula::FALSE
                        } else if is_true(&sure) {
                            Formula::TRUE
                        } else {
                            let why = self.cx.note("rounding where columns just fit");
                            let either = self.cx.loose_truth(why);
                            sure | (maybe & either)
                        };
                        let more = match &used {
                            Some((count, all)) => {
                                more & (all.clone() | self.cx.le(&(n + 1).into(), count))
                            }
                            None => more,
                        };
                        all.push(Columns {
                            when: when.clone() & &enough & !&more,
                            tracks: vec![Track::Share(1.into()); n as usize],
                        });
                        enough = enough & more;
                    }
                }
                Tracks::List(list) => {
                    let mut tracks = Track::all_of(list)?;
                    if tracks.is_empty() {
                        tracks.push(Track::Share(1.into()));
                    }
                    all.push(Columns {
                        when: when.clone(),
                        tracks,
                    });
                }
            }
        }
        all.retain(|c| !is_false(&c.when));
        Some(all)
    }

    /// How many columns the children of a grid stand in if there are enough, and when they stand in all of them because one covers the whole line.
    fn columns_used(&mut self, id: NodeId) -> (Term, Formula) {
        let mut all = Formula::FALSE;
        for node in self.nodes_inside(id) {
            let node = self.node(node);
            all = all | (node.when.clone() & node.style.column_span.is(|n| *n > 1));
        }
        let children = self.inside(id);
        (self.count_of(&children), all)
    }

    /// The nodes of a grid with the number of cells before each, if every one of them covers one cell.
    fn counted(&mut self, id: NodeId) -> Option<Vec<Term>> {
        let one = |g: &Self, n: NodeId| {
            let style = &g.node(n).style;
            let single = |span: &super::Cases<u16>| span.iter().all(|(_, n)| *n <= 1);
            single(&style.column_span) && single(&style.row_span)
        };
        if !self.nodes_inside(id).iter().all(|n| one(self, *n)) {
            return None;
        }
        let mut before = Term::zero();
        let mut all = Vec::new();
        for child in self.inside(id) {
            match child {
                Child::One(child) => {
                    all.push(before.clone());
                    let when = self.node(child).when.clone();
                    before += self.cx.only_if(&when, 1.into());
                }
                Child::Rest(rest) => {
                    let like = self.like(rest);
                    let count = self.rest(rest).count.clone();
                    let why = self.cx.note("where an item of a list is");
                    let item = self.cx.loose_int(why, Range::from(0));
                    self.cx
                        .fact(self.cx.le(&1.into(), &count).implies(item.lt(&count)));
                    let steady = like.iter().all(|(_, when)| is_true(when));
                    if !steady && !like.is_empty() {
                        return None;
                    }
                    for i in 0..like.len() {
                        all.push(&before + &item * like.len() as i64 + i as i64);
                    }
                    before += self.count_of(&[child]);
                }
            }
        }
        Some(all)
    }

    /// Puts children into cells one after another, as the engine does, if it is known which there are.
    fn filled(&self, id: NodeId, columns: &Columns, fit: bool) -> Option<Places> {
        let count = columns.tracks.len();
        let mut taken = vec![0u32; count];
        let (mut row, mut column) = (0u32, 0usize);
        let mut places = Vec::new();
        for child in self.inside(id) {
            let Child::One(child) = child else {
                return None;
            };
            let node = self.node(child);
            if !is_true(&node.when) {
                return None;
            }
            let covers = match usize::from(*node.style.column_span.only()?) {
                0 | 1 => 1,
                _ if fit => count,
                n => n.min(count),
            };
            loop {
                if column + covers > count {
                    column = 0;
                    row += 1;
                    continue;
                }
                match taken[column..column + covers]
                    .iter()
                    .rposition(|t| *t > row)
                {
                    Some(blocked) => column += blocked + 1,
                    None => break,
                }
            }
            places.push(Some((
                (column as i64).into(),
                i64::from(row).into(),
                covers,
            )));
            let bottom = row + u32::from((*node.style.row_span.only()?).max(1));
            taken[column..column + covers].fill(bottom);
            column += covers;
        }
        Some(places)
    }

    fn cells(&mut self, id: NodeId, columns: &Columns) -> Places {
        let count = Rational::from(columns.tracks.len() as i64);
        if let Some(counted) = self.counted(id) {
            let one_column = columns.tracks.len() == 1;
            return counted
                .into_iter()
                .map(|index| {
                    if one_column {
                        return Some((Term::zero(), index, 1));
                    }
                    let (row, column) = self.cx.div_rem(&index, &count);
                    Some((column, row, 1))
                })
                .collect();
        }
        let fit = self
            .node(id)
            .style
            .columns
            .iter()
            .any(|(_, t)| matches!(t, Tracks::Fit { .. }));
        self.filled(id, columns, fit)
            .unwrap_or_else(|| vec![None; self.nodes_inside(id).len()])
    }

    /// `f` of the one track that `column` names.
    fn by_column(
        &mut self,
        column: &Term,
        count: usize,
        mut f: impl FnMut(&mut Self, usize) -> Term,
    ) -> Term {
        if let Some(known) = column.as_constant().and_then(Rational::to_i64) {
            return f(self, (known as usize).min(count - 1));
        }
        let mut result = f(self, count - 1);
        for k in (0..count - 1).rev() {
            let term = f(self, k);
            let here = self.cx.eq(column, &(k as i64).into());
            result = self.cx.ite(&here, term, result);
        }
        result
    }

    /// Sizes of the columns by content alone, where shared ones are 0.
    fn hugging_columns(&mut self, id: NodeId, columns: &Columns, cells: &Places) -> Vec<Term> {
        let nodes = self.nodes_inside(id);
        let has_group = self.singles(id).len() < self.inside(id).len();
        let mut sizes = Vec::new();
        for (k, track) in columns.tracks.iter().enumerate() {
            sizes.push(match track {
                Track::Px(v) => v.clone(),
                Track::Share(_) => Term::zero(),
                Track::Hug => {
                    let mut most = vec![Term::zero()];
                    let mut loose = has_group;
                    for (node, cell) in nodes.iter().zip(cells) {
                        let natural = self.contribution(*node, true);
                        let when = self.node(*node).when.clone() & self.in_group(id, *node);
                        match cell {
                            Some((column, _, 1)) => {
                                let here = self.cx.eq(column, &(k as i64).into());
                                most.push(self.cx.only_if(&(here & when), natural));
                            }
                            _ => loose = true,
                        }
                    }
                    let known = self.cx.max(most);
                    if loose {
                        let why = self
                            .cx
                            .note("the width of a column that several things share");
                        let size = self.cx.loose_real(why, Range::from(0));
                        self.cx.fact(size.ge(&known));
                        size
                    } else {
                        known
                    }
                }
            });
        }
        sizes
    }

    pub(crate) fn grid_content_width(&mut self, id: NodeId, natural: bool) -> Term {
        let style = self.style(id);
        let children = self.inside(id);
        let nodes = self.nodes_inside(id);
        let why = self.cx.note("the columns of a grid");
        let Some(all) = self.grid_columns(id, None) else {
            let width = self.cx.loose_real(why, Range::from(0));
            if natural {
                let least = self.least_width(id) - style.inset_x();
                self.cx.fact(width.ge(least));
            }
            return width;
        };
        let fit = style.columns.is(|t| matches!(t, Tracks::Fit { .. }));
        let mut result = Term::zero();
        for columns in all.iter().rev() {
            let gaps = &style.gap * (columns.tracks.len() as i64 - 1);
            let equal = columns.tracks.iter().all(
                |t| matches!(t, Track::Share(w) if w.as_constant().is_some_and(|w| w.is_one())),
            );
            let single = nodes
                .iter()
                .all(|n| self.node(*n).style.column_span.iter().all(|(_, n)| *n <= 1));
            let width = if equal && (single || columns.tracks.len() == 1) {
                if natural {
                    let most = self.most_of(&children, What::Natural);
                    most * columns.tracks.len() as i64 + gaps
                } else {
                    let mut least = vec![gaps];
                    for node in &nodes {
                        let adds = self.contribution(*node, false);
                        let in_cell = self.least_in_cell(*node, adds);
                        let when = self.node(*node).when.clone() & self.in_group(id, *node) & &fit;
                        least.push(self.cx.only_if(&when, in_cell));
                    }
                    let known = self.cx.max(least);
                    if nodes.len() > self.singles(id).len() && !is_false(&fit) {
                        let width = self.cx.loose_real(why, Range::from(0));
                        self.cx.fact(width.ge(known));
                        width
                    } else {
                        known
                    }
                }
            } else {
                let cells = self.cells(id, columns);
                let sizes = self.hugging_columns(id, columns, &cells);
                let fixed = sizes.iter().sum::<Term>() + gaps;
                if natural {
                    self.with_shares(id, columns, &cells, &sizes, fixed)
                } else {
                    fixed
                }
            };
            result = if is_true(&columns.when) {
                width
            } else {
                self.cx.ite(&columns.when, width, result)
            };
        }
        result
    }

    /// Natural width of a grid with shared columns, as wide as the most demanding child in one of them makes them.
    fn with_shares(
        &mut self,
        id: NodeId,
        columns: &Columns,
        cells: &Places,
        sizes: &[Term],
        fixed: Term,
    ) -> Term {
        let weights: Vec<Term> = columns.tracks.iter().map(Track::weight).collect();
        let total: Term = weights.iter().sum();
        if total.as_constant().is_some_and(Rational::is_zero) {
            return fixed;
        }
        let gap = self.style(id).gap.clone();
        let nodes = self.nodes_inside(id);
        let mut loose = nodes.len() > self.singles(id).len();
        let mut units = vec![Term::zero()];
        for (node, cell) in nodes.iter().zip(cells) {
            let Some((column, _, covers)) = cell else {
                loose = true;
                continue;
            };
            let natural = self.contribution(*node, true);
            let when = self.node(*node).when.clone() & self.in_group(id, *node);
            let count = columns.tracks.len() - (covers - 1);
            let unit = self.by_column(column, count, |g, first| {
                let covered = first..first + covers;
                let weight: Term = weights[covered.clone()].iter().sum();
                if weight.as_constant().is_some_and(Rational::is_zero) {
                    return Term::zero();
                }
                let own = sizes[covered].iter().sum::<Term>() + &gap * (*covers as i64 - 1);
                let divisor = g.cx.max([weight, 1.into()]);
                g.cx.div(&(&natural - own), &divisor)
            });
            units.push(self.cx.only_if(&when, unit));
        }
        let mut unit = self.cx.max(units);
        if loose {
            let why = self.cx.note("the columns of a grid");
            let more = self.cx.loose_real(why, Range::from(0));
            self.cx.fact(more.ge(&unit));
            unit = more;
        }
        fixed + self.cx.mul(&unit, &total)
    }

    fn grid(&mut self, id: NodeId) -> Rc<Grid> {
        if let Some(grid) = self.grids.get(&id) {
            return grid.clone();
        }
        let style = self.style(id);
        let space = self.room_x(id);
        let gap = style.gap.clone();
        let nodes = self.nodes_inside(id);
        let columns = self.grid_columns(id, Some(&space));
        let mut slots: Vec<Slot> = Vec::new();
        for node in &nodes {
            let there = self.node(*node).when.clone() & self.in_group(id, *node);
            let rows = self.node(*node).style.row_span.iter();
            slots.push(Slot {
                id: *node,
                there,
                x: Term::zero(),
                width: Term::zero(),
                row: Term::zero(),
                rows: rows.map(|(_, n)| (*n).max(1)).max().unwrap_or(1),
            });
        }
        let lost = |g: &mut Self| {
            let why = g.cx.note("the cells of a grid");
            let x = g.cx.loose_real(why, Range::from(0));
            let width = g.cx.loose_real(why, Range::from(0));
            let row = g.cx.loose_int(why, Range::from(0));
            (x, width, row)
        };
        match columns {
            None => {
                for slot in &mut slots {
                    (slot.x, slot.width, slot.row) = lost(self);
                    self.cx.fact((&slot.x + &slot.width).le(&space));
                }
            }
            Some(all) => {
                for columns in all.iter().rev() {
                    let cells = self.cells(id, columns);
                    let sizes = self.sized_columns(id, columns, &cells, &space, &gap);
                    let mut offsets = Vec::new();
                    let mut at = Term::zero();
                    for size in &sizes {
                        offsets.push(at.clone());
                        at += size + &gap;
                    }
                    for (slot, cell) in slots.iter_mut().zip(&cells) {
                        let (x, width, row) = match cell {
                            Some((column, row, covers)) => {
                                let count = sizes.len() - (covers - 1);
                                let x = self.by_column(column, count, |_, k| offsets[k].clone());
                                let width = self.by_column(column, count, |_, k| {
                                    sizes[k..k + covers].iter().sum::<Term>()
                                        + &gap * (*covers as i64 - 1)
                                });
                                (x, width, row.clone())
                            }
                            None => {
                                let (x, width, row) = lost(self);
                                let end = &at - &gap;
                                self.cx.fact((&x + &width).le(end));
                                (x, width, row)
                            }
                        };
                        let when = &columns.when;
                        slot.x = self.cx.ite(when, x, slot.x.clone());
                        slot.width = self.cx.ite(when, width, slot.width.clone());
                        slot.row = self.cx.ite(when, row, slot.row.clone());
                    }
                }
            }
        }
        let grid = Rc::new(Grid { slots });
        self.grids.insert(id, grid.clone());
        grid
    }

    fn sized_columns(
        &mut self,
        id: NodeId,
        columns: &Columns,
        cells: &Places,
        space: &Term,
        gap: &Term,
    ) -> Vec<Term> {
        let mut sizes = if columns.tracks.iter().any(|t| matches!(t, Track::Hug)) {
            self.hugging_columns(id, columns, cells)
        } else {
            let own = |t: &Track| match t {
                Track::Px(v) => v.clone(),
                _ => Term::zero(),
            };
            columns.tracks.iter().map(own).collect()
        };
        let weight: Term = columns.tracks.iter().map(Track::weight).sum();
        let fixed = sizes.iter().sum::<Term>() + gap * (sizes.len() as i64 - 1);
        let free = self.cx.positive(space - fixed);
        let divisor = self.cx.max([weight, 1.into()]);
        let unit = self.cx.div(&free, &divisor);
        for (size, track) in sizes.iter_mut().zip(&columns.tracks) {
            if let Track::Share(weight) = track {
                *size = self.cx.mul(&unit, weight);
            }
        }
        sizes
    }

    /// Width of a child of a grid.
    pub(crate) fn grid_width(&mut self, id: NodeId) -> Term {
        let parent = self.node(id).parent.expect("in a grid");
        let grid = self.grid(parent);
        let slot = grid.slots.iter().find(|s| s.id == id);
        let cell = slot.expect("every child has a cell").width.clone();
        self.cross_width(id, &cell)
    }

    /// What a child needs of the height of its row.
    fn need(&mut self, id: NodeId) -> Term {
        let own = self.own_height(id);
        own + self.grid_shift(id)
    }

    /// How far a child moves down so that its baseline lines up with the others in its row.
    fn grid_shift(&mut self, id: NodeId) -> Term {
        self.remember(id, Metric::Shift, |g| {
            let lines_up = g.place_y(id).is(|p| *p == Place::Baseline);
            if is_false(&lines_up) {
                return Term::zero();
            }
            let why = g.cx.note("the baselines in a row of a grid");
            let shift = g.cx.loose_real(why, Range::from(0));
            g.cx.only_if(&lines_up, shift)
        })
    }

    /// The rows of a grid: the top and the height of the cell of each child, and the height of all rows as their content makes them. With
    /// `stretched`, tops and heights are those in the room that the grid has.
    fn rows(&mut self, id: NodeId, stretched: bool) -> Rows {
        let key = (id, stretched);
        if let Some(known) = self.rows.get(&key) {
            return (**known).clone();
        }
        let grid = self.grid(id);
        let slots = &grid.slots;
        let style = self.style(id);
        let gap = style.line_gap.or(&mut self.cx, style.gap.clone());
        let single = self.singles(id).len() == self.inside(id).len();
        let exact = single && slots.len() <= MOST_EXACT && slots.iter().all(|s| s.rows == 1);
        // The rows that are written out, one way there may be after another.
        let known = |(when, list): (&Formula, &Vec<Cases<Ext>>)| {
            let list = Track::all_of(list).filter(|list| list.len() <= MOST_EXACT)?;
            Some((when.clone(), list))
        };
        let written: Option<Vec<_>> = style.rows.iter().map(known).collect();
        let result = match written.filter(|_| exact) {
            Some(written) => {
                let mut ways = written.into_iter().rev();
                let last = ways.next().map(|(_, list)| list).unwrap_or_default();
                let mut result = self.exact_rows(id, slots, &gap, &last, stretched);
                for (when, written) in ways {
                    let (cells, total) = self.exact_rows(id, slots, &gap, &written, stretched);
                    for ((top, height), other) in cells.into_iter().zip(&mut result.0) {
                        other.0 = self.cx.ite(&when, top, other.0.clone());
                        other.1 = self.cx.ite(&when, height, other.1.clone());
                    }
                    result.1 = self.cx.ite(&when, total, result.1);
                }
                result
            }
            None => self.loose_rows(id, slots, &gap, stretched),
        };
        self.rows.insert(key, Rc::new(result.clone()));
        result
    }

    /// When the rows of a grid grow with it.
    fn stretches_rows(&self, id: NodeId) -> Formula {
        let align = &self.node(id).style.align;
        align.is(|a| matches!(a, None | Some(Align::Stretch)))
    }

    /// `written` are the rows that are written out.
    fn exact_rows(
        &mut self,
        id: NodeId,
        slots: &[Slot],
        gap: &Term,
        written: &[Track],
        stretched: bool,
    ) -> Rows {
        let needs: Vec<Term> = slots.iter().map(|s| self.need(s.id)).collect();
        if written.is_empty() {
            return self.hugging_rows(id, slots, gap, &needs, stretched);
        }
        // Rows after those that are written out hug.
        let count = written.len() as i64;
        let later: Vec<Formula> = (slots.iter())
            .map(|slot| self.cx.le(&count.into(), &slot.row))
            .collect();
        let others: Vec<Slot> = (slots.iter().zip(&later))
            .map(|(slot, later)| Slot {
                there: slot.there.clone() & later,
                row: self.cx.positive(&slot.row - count),
                ..slot.clone()
            })
            .collect();
        let any = Formula::or(others.iter().map(|slot| slot.there.clone()));
        let (mut cells, more) = self.hugging_rows(id, &others, gap, &needs, false);
        let more = self.cx.only_if(&any, more + gap);
        let mut sizes = Vec::new();
        for (k, track) in written.iter().enumerate() {
            sizes.push(match track {
                Track::Px(v) => v.clone(),
                Track::Share(_) => Term::zero(),
                Track::Hug => self.most_in_row(slots, &needs, k),
            });
        }
        let fixed = sizes.iter().sum::<Term>() + gap * (count - 1) + &more;
        let weights: Vec<Term> = written.iter().map(Track::weight).collect();
        let weight: Term = weights.iter().sum();
        let mut units = vec![Term::zero()];
        for (k, track) in written.iter().enumerate() {
            if let Track::Share(own) = track {
                let need = self.most_in_row(slots, &needs, k);
                let divisor = self.cx.max([own.clone(), 1.into()]);
                units.push(self.cx.div(&need, &divisor));
            }
        }
        let unit = self.cx.max(units);
        let total = &fixed + self.cx.mul(&unit, &weight);
        if !stretched {
            // Only the height of all of them is asked for.
            return (cells, total);
        }
        let room = self.room_y(Some(id));
        let mut free = self.cx.positive(room - fixed);
        if written.iter().any(|track| matches!(track, Track::Share(_))) {
            let divisor = self.cx.max([weight, 1.into()]);
            let unit = self.cx.div(&free, &divisor);
            for (size, weight) in sizes.iter_mut().zip(&weights) {
                let share = self.cx.mul(&unit, weight);
                free = free - &share;
                *size += share;
            }
        }
        let stretches = self.stretches_rows(id) & &any;
        let share = if is_false(&stretches) {
            Term::zero()
        } else {
            let mut last = Term::zero();
            for slot in &others {
                last = self.cx.ite(&slot.there, slot.row.clone(), last);
            }
            let free = self.cx.positive(free);
            let free = self.cx.only_if(&stretches, free);
            self.divided(&free, &(last + 1), slots.len())
        };
        let mut offsets = Vec::new();
        let mut at = Term::zero();
        for size in &sizes {
            offsets.push(at.clone());
            at += size + gap;
        }
        for (j, (top, height)) in cells.iter_mut().enumerate() {
            let moved = self.times(&share, &others[j].row, slots.len());
            let row = &slots[j].row;
            let written_top = self.by_column(row, sizes.len(), |_, k| offsets[k].clone());
            let written_height = self.by_column(row, sizes.len(), |_, k| sizes[k].clone());
            *top = (self.cx).ite(&later[j], &at + &*top + moved, written_top);
            *height = self.cx.ite(&later[j], &*height + &share, written_height);
        }
        (cells, total)
    }

    /// The most that something in a row needs.
    fn most_in_row(&mut self, slots: &[Slot], needs: &[Term], row: usize) -> Term {
        let mut most = vec![Term::zero()];
        for (slot, need) in slots.iter().zip(needs) {
            let here = self.cx.eq(&slot.row, &(row as i64).into()) & &slot.there;
            most.push(self.cx.only_if(&here, need.clone()));
        }
        self.cx.max(most)
    }

    /// Rows that are as high as their content.
    fn hugging_rows(
        &mut self,
        id: NodeId,
        slots: &[Slot],
        gap: &Term,
        needs: &[Term],
        stretched: bool,
    ) -> Rows {
        let mut heights = Vec::new();
        let mut first = Vec::new();
        for (j, slot) in slots.iter().enumerate() {
            let mut same = Vec::new();
            let mut is_first = slot.there.clone();
            for (i, other) in slots.iter().enumerate() {
                let here = if i == j {
                    Formula::TRUE
                } else {
                    self.cx.eq(&other.row, &slot.row) & &other.there
                };
                if i < j {
                    is_first = is_first & !&here;
                }
                same.push(self.cx.only_if(&here, needs[i].clone()));
            }
            heights.push(self.cx.max(same));
            first.push(is_first);
        }
        let mut total = Term::zero();
        let mut last_row = Term::zero();
        let mut any = Formula::FALSE;
        for (j, slot) in slots.iter().enumerate() {
            total += self.cx.only_if(&first[j], heights[j].clone());
            last_row = self.cx.ite(&slot.there, slot.row.clone(), last_row);
            any = any | &slot.there;
        }
        total += self.cx.mul(&last_row, gap);
        let stretches = self.stretches_rows(id);
        let share = if stretched && !is_false(&stretches) {
            let room = self.room_y(Some(id));
            let free = self.cx.positive(room - &total);
            let free = self.cx.only_if(&(stretches & any), free);
            let rows = last_row + 1;
            if free.as_constant().is_some_and(Rational::is_zero) {
                free
            } else {
                self.divided(&free, &rows, slots.len())
            }
        } else {
            Term::zero()
        };
        let mut cells = Vec::new();
        for (j, slot) in slots.iter().enumerate() {
            let mut top = Term::zero();
            for i in 0..j {
                let above = first[i].clone() & self.cx.lt(&slots[i].row, &slot.row);
                top += self.cx.only_if(&above, &heights[i] + gap);
            }
            let moved = self.times(&share, &slot.row, slots.len());
            cells.push((top + moved, &heights[j] + &share));
        }
        (cells, total)
    }

    /// `term / count`, where `count` is a whole number from 1 to `most`.
    fn divided(&mut self, term: &Term, count: &Term, most: usize) -> Term {
        if let Some(count) = count.as_constant() {
            return term * count.recip();
        }
        let mut result = term * Rational::new(1, most as i64);
        for n in (1..most as i64).rev() {
            let here = self.cx.eq(count, &n.into());
            result = self.cx.ite(&here, term * Rational::new(1, n), result);
        }
        result
    }

    /// `term * index`, where `index` is a whole number from 0 to below `most`.
    fn times(&mut self, term: &Term, index: &Term, most: usize) -> Term {
        if term.as_constant().is_some() || index.as_constant().is_some() {
            return self.cx.mul(term, index);
        }
        self.by_column(index, most.max(1), |_, k| term * k as i64)
    }

    fn loose_rows(&mut self, id: NodeId, slots: &[Slot], gap: &Term, stretched: bool) -> Rows {
        let why = self.cx.note("the rows of a grid whose length isn't known");
        let children = self.inside(id);
        // What stands in a row that is written out can be higher than that.
        let written = self.node(id).style.rows.map(|rows| rows.len() as i64);
        let hug_all = written.is(|count| *count == 0);
        let written = self.pick(&written, |_, count| (*count).into());
        let total = if stretched {
            self.rows(id, false).1
        } else {
            self.cx.loose_real(why, Range::from(0))
        };
        let grows = self.stretches_rows(id) | !&hug_all;
        let end = if stretched && !is_false(&grows) {
            let room = self.room_y(Some(id));
            self.cx.max([room, total.clone()])
        } else {
            total.clone()
        };
        let mut cells: Vec<(Term, Term)> = Vec::new();
        for (j, slot) in slots.iter().enumerate() {
            let need = self.need(slot.id);
            let top = self.cx.loose_real(why, Range::from(0));
            let height = self.cx.loose_real(why, Range::from(0));
            let hugs = hug_all.clone() | self.cx.le(&written, &slot.row);
            self.cx.fact(hugs.clone().implies(height.ge(&need)));
            self.cx.fact(slot.row.eq(0).implies(top.eq(0)));
            self.cx
                .fact(slot.there.clone().implies((&top + &height).le(&end)));
            if !stretched {
                self.cx
                    .fact((slot.there.clone() & hugs).implies(total.ge(&need)));
            }
            for (other, (other_top, other_height)) in slots[..j].iter().zip(&cells) {
                let both = slot.there.clone() & &other.there;
                let after = self.cx.le(&(&other.row + i64::from(other.rows)), &slot.row);
                let below = (other_top + other_height + gap).le(&top);
                self.cx.fact((both.clone() & after).implies(below));
                let same = self.cx.eq(&other.row, &slot.row);
                let equal = if other.rows == 1 && slot.rows == 1 {
                    other_top.eq(&top) & other_height.eq(&height)
                } else {
                    other_top.eq(&top)
                };
                self.cx.fact((both & same).implies(equal));
            }
            cells.push((top, height));
        }
        // All rows together are never higher than all children on top of each other.
        if !stretched && is_true(&hug_all) && slots.iter().all(|s| s.rows == 1) {
            let shifts = slots.iter().any(|s| {
                let align = self.align_in(s.id);
                align.iter().any(|(_, a)| *a == Align::Baseline)
            });
            if !shifts {
                let sum = self.sum_of(&children, What::OwnHeight) + self.gaps(&children, gap);
                self.cx.fact(total.le(sum));
            }
        }
        (cells, total)
    }

    pub(crate) fn grid_height(&mut self, id: NodeId) -> Term {
        self.rows(id, false).1
    }

    /// The cell of a child.
    pub(crate) fn grid_cell(&mut self, id: NodeId, parent: NodeId) -> Cell {
        let grid = self.grid(parent);
        let index = grid.slots.iter().position(|s| s.id == id);
        let index = index.expect("every child has a cell");
        let slot = &grid.slots[index];
        let (cells, _) = self.rows(parent, true);
        let (top, height) = cells[index].clone();
        let shift = self.grid_shift(id);
        Cell {
            x: slot.x.clone(),
            y: top + shift,
            width: slot.width.clone(),
            height,
        }
    }
}
