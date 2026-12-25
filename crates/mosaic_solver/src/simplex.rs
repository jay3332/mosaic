//! Feasibility of bounds on linear sums: the general simplex method of Dutertre and de Moura.
//!
//! Every tracked quantity is a variable or a sum of variables. At any time some quantities are *basic*: they have a row
//! that expresses them through the *nonbasic* ones. Nonbasic quantities always respect their bounds; pivoting moves
//! basic ones back within theirs, or finds a row that shows it can't be done.
//!
//! Most bounds of most problems never matter. So a sum only gets a row once a bound of it is violated, and loses it when
//! backtracking takes its bounds away. Until then it is *dormant*: its value is added up when it is needed.

use std::borrow::Cow;

use crate::delta::Delta;
use crate::literal::Lit;
use crate::rational::Rational;

/// A variable or a sum of variables.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct Quantity(pub(crate) u32);

impl Quantity {
    pub(crate) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Side {
    Lower,
    Upper,
}

/// A limit, and the literal that set it.
#[derive(Clone, Debug)]
pub(crate) struct Bound {
    pub(crate) value: Delta,
    pub(crate) reason: Lit,
}

#[derive(Clone, Copy, Debug)]
enum Place {
    /// Defined by this row.
    Row(u32),
    /// Nonbasic, in this column.
    Column(u32),
    /// A sum without a row.
    Dormant,
}

#[derive(Clone)]
struct State {
    place: Place,
    /// Out of date while it is dormant.
    value: Delta,
    lower: Option<Bound>,
    upper: Option<Bound>,
    /// What it adds up, as start and length of a part of [`Simplex::parts`]. Empty for variables.
    sum: (u32, u32),
    /// Whether it is in [`Simplex::bounded`].
    is_listed: bool,
}

/// Why no values were found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The bounds can't all hold; [`Simplex::explanation`] says why.
    Infeasible,
    /// [`Simplex::work`] reached [`Simplex::limit`], or the table can't get any larger.
    Limit,
}

/// Result of minimizing a quantity.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Lowest {
    /// It can't get any lower than its value now.
    Reached,
    /// There is no limit.
    Unbounded,
}

/// Pivots in one check after which the choice of the entering quantity becomes cautious, which rules out cycling.
const EAGER_PIVOTS: usize = 64;

/// How many cells the table may have, which take 256 MB. There can be several copies of it, and a program can have several solvers at once.
const MOST_CELLS: usize = 1 << 24;

#[derive(Clone, Default)]
pub(crate) struct Simplex {
    states: Vec<State>,
    /// What sums add up.
    parts: Vec<(Quantity, Rational)>,
    /// Coefficients by row, then column. Dense: problems are small, and elimination touches cells by position.
    cells: Vec<Rational>,
    /// Cells reserved per row.
    stride: usize,
    /// The quantity each row defines.
    rows: Vec<Quantity>,
    /// The quantity in each column.
    columns: Vec<Quantity>,
    /// Nonzero cells per column.
    column_sizes: Vec<u32>,
    /// Quantities that may be out of bounds, as a bit set.
    suspects: Vec<u64>,
    /// Dormant quantities with bounds, and possibly others.
    bounded: Vec<Quantity>,
    /// How many of those are known to be within their bounds.
    satisfied: usize,
    /// Replaced bounds, for backtracking.
    trail: Vec<(Quantity, Side, Option<Bound>)>,
    /// After [`Stop::Infeasible`]: literals that can't hold together, and the factors with which their bounds add up to a
    /// contradiction.
    pub(crate) explanation: Vec<(Lit, Rational)>,
    /// Cells touched so far.
    pub(crate) work: u64,
    /// Where [`check`](Self::check) gives up.
    pub(crate) limit: u64,
    /// Another limit than [`MOST_CELLS`].
    most_cells: Option<usize>,
    pivot_row: Vec<(u32, Rational)>,
}

impl Simplex {
    /// How many cells the table has.
    pub(crate) fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// Adds a variable without bounds.
    pub(crate) fn add_variable(&mut self) -> Quantity {
        let column = self.columns.len();
        if column == self.stride {
            self.widen();
        }
        let quantity = self.add_quantity(Place::Column(column as u32), &[]);
        self.columns.push(quantity);
        self.column_sizes.push(0);
        quantity
    }

    /// Adds the sum of variables times coefficients.
    pub(crate) fn add_sum(&mut self, parts: &[(Quantity, Rational)]) -> Quantity {
        self.add_quantity(Place::Dormant, parts)
    }

    fn add_quantity(&mut self, place: Place, parts: &[(Quantity, Rational)]) -> Quantity {
        let quantity = Quantity(self.states.len() as u32);
        self.states.push(State {
            place,
            value: Delta::default(),
            lower: None,
            upper: None,
            sum: (self.parts.len() as u32, parts.len() as u32),
            is_listed: false,
        });
        self.parts.extend_from_slice(parts);
        if quantity.index() / 64 == self.suspects.len() {
            self.suspects.push(0);
        }
        quantity
    }

    fn sum(&self, quantity: Quantity) -> &[(Quantity, Rational)] {
        let (first, count) = self.states[quantity.index()].sum;
        &self.parts[first as usize..][..count as usize]
    }

    /// Whether the table may get so many more rows.
    fn has_room(&self, rows: usize) -> bool {
        (self.rows.len() + rows) * self.stride <= self.most_cells.unwrap_or(MOST_CELLS)
    }

    /// Gives a dormant quantity a row.
    fn wake(&mut self, quantity: Quantity) {
        let (row, width) = (self.rows.len(), self.columns.len());
        let start = row * self.stride;
        self.cells.resize(start + self.stride, Rational::ZERO);
        let (older, cells) = self.cells.split_at_mut(start);
        let (first, count) = self.states[quantity.index()].sum;
        let mut value = Delta::default();
        for (part, coefficient) in &self.parts[first as usize..][..count as usize] {
            value.add_product(coefficient, &self.states[part.index()].value);
            match self.states[part.index()].place {
                Place::Column(column) => cells[column as usize] += coefficient,
                Place::Row(row) => {
                    let source = &older[row as usize * self.stride..][..width];
                    for (cell, other) in cells.iter_mut().zip(source) {
                        if !other.is_zero() {
                            cell.add_product(coefficient, other);
                        }
                    }
                }
                Place::Dormant => {
                    unreachable!("sums consist of variables, which are never dormant")
                }
            }
        }
        for (cell, size) in cells.iter().zip(&mut self.column_sizes) {
            *size += u32::from(!cell.is_zero());
            self.work += cell.extra_work();
        }
        self.work += (count as usize * width) as u64 + value.extra_work();
        self.states[quantity.index()].value = value;
        self.states[quantity.index()].place = Place::Row(row as u32);
        self.rows.push(quantity);
        self.suspect(quantity);
    }

    /// Takes the row away from a sum that has no bounds left, if it has one.
    fn rest(&mut self, quantity: Quantity) {
        let i = quantity.index();
        let Place::Row(row) = self.states[i].place else {
            return;
        };
        if self.states[i].sum.1 == 0
            || self.states[i].lower.is_some()
            || self.states[i].upper.is_some()
        {
            return;
        }
        self.states[i].place = Place::Dormant;
        let row = row as usize;
        let last = self.rows.len() - 1;
        for (cell, size) in self.cells[row * self.stride..][..self.stride]
            .iter()
            .zip(&mut self.column_sizes)
        {
            *size -= u32::from(!cell.is_zero());
        }
        if row != last {
            let (cells, last_cells) = self.cells.split_at_mut(last * self.stride);
            cells[row * self.stride..][..self.stride]
                .swap_with_slice(&mut last_cells[..self.stride]);
            self.states[self.rows[last].index()].place = Place::Row(row as u32);
        }
        self.cells.truncate(last * self.stride);
        self.rows.swap_remove(row);
    }

    fn widen(&mut self) {
        let stride = (self.stride * 2).max(8);
        let mut cells = Vec::with_capacity(self.rows.len() * stride);
        let mut old = std::mem::take(&mut self.cells).into_iter();
        for _ in 0..self.rows.len() {
            cells.extend(old.by_ref().take(self.stride));
            cells.resize(cells.len() + stride - self.stride, Rational::ZERO);
        }
        self.cells = cells;
        self.stride = stride;
    }

    pub(crate) fn value(&self, quantity: Quantity) -> Cow<'_, Delta> {
        if !matches!(self.states[quantity.index()].place, Place::Dormant) {
            return Cow::Borrowed(&self.states[quantity.index()].value);
        }
        let mut value = Delta::default();
        for (part, coefficient) in self.sum(quantity) {
            value.add_product(coefficient, &self.states[part.index()].value);
        }
        Cow::Owned(value)
    }

    pub(crate) fn bound(&self, quantity: Quantity, side: Side) -> Option<&Bound> {
        match side {
            Side::Lower => self.states[quantity.index()].lower.as_ref(),
            Side::Upper => self.states[quantity.index()].upper.as_ref(),
        }
    }

    /// Whether the bounds leave a single value.
    pub(crate) fn is_fixed(&self, quantity: Quantity) -> bool {
        match (
            self.bound(quantity, Side::Lower),
            self.bound(quantity, Side::Upper),
        ) {
            (Some(lower), Some(upper)) => lower.value == upper.value,
            _ => false,
        }
    }

    pub(crate) fn quantities(&self) -> impl Iterator<Item = Quantity> + use<> {
        (0..self.states.len() as u32).map(Quantity)
    }

    /// Each basic quantity, with the row that defines it as nonzero coefficients of nonbasic ones.
    pub(crate) fn definitions(
        &self,
    ) -> impl Iterator<Item = (Quantity, impl Iterator<Item = (Quantity, &Rational)>)> {
        self.rows.iter().enumerate().map(|(row, quantity)| {
            let cells = self.cells[row * self.stride..].iter();
            let parts = self.columns.iter().copied().zip(cells);
            (
                *quantity,
                parts.filter(|(_, coefficient)| !coefficient.is_zero()),
            )
        })
    }

    /// The nonbasic quantities in the row of a basic one, or the variables that a dormant one adds up, with factors.
    pub(crate) fn dependencies(
        &self,
        quantity: Quantity,
    ) -> impl Iterator<Item = (Quantity, &Rational)> {
        let (cells, parts) = match self.states[quantity.index()].place {
            Place::Row(row) => (
                &self.cells[row as usize * self.stride..][..self.columns.len()],
                &[][..],
            ),
            Place::Column(_) => (&[][..], &[][..]),
            Place::Dormant => (&[][..], self.sum(quantity)),
        };
        let cells = self
            .columns
            .iter()
            .copied()
            .zip(cells)
            .filter(|(_, factor)| !factor.is_zero());
        cells.chain(parts.iter().map(|(part, factor)| (*part, factor)))
    }

    /// Where [`undo_to`](Self::undo_to) comes back to.
    pub(crate) fn mark(&self) -> usize {
        self.trail.len()
    }

    /// Restores the bounds of an earlier time. Values can stay: they only have to respect fewer bounds.
    pub(crate) fn undo_to(&mut self, mark: usize) {
        while self.trail.len() > mark {
            let Some((quantity, side, bound)) = self.trail.pop() else {
                break;
            };
            match side {
                Side::Lower => self.states[quantity.index()].lower = bound,
                Side::Upper => self.states[quantity.index()].upper = bound,
            }
            self.rest(quantity);
        }
    }

    /// Requires the quantity to stay on one side of `value`.
    pub(crate) fn set_bound(
        &mut self,
        quantity: Quantity,
        side: Side,
        value: Delta,
        reason: Lit,
    ) -> Result<(), Stop> {
        let i = quantity.index();
        let (known, opposite) = match side {
            Side::Lower => (&self.states[i].lower, &self.states[i].upper),
            Side::Upper => (&self.states[i].upper, &self.states[i].lower),
        };
        let excludes = |limit: &Delta| match side {
            Side::Lower => value > *limit,
            Side::Upper => value < *limit,
        };
        if known.as_ref().is_some_and(|known| !excludes(&known.value)) {
            return Ok(());
        }
        if let Some(opposite) = opposite
            .as_ref()
            .filter(|opposite| excludes(&opposite.value))
        {
            self.explanation.clear();
            self.explanation.push((reason, Rational::ONE));
            self.explanation.push((opposite.reason, Rational::ONE));
            return Err(Stop::Infeasible);
        }
        let slot = match side {
            Side::Lower => &mut self.states[i].lower,
            Side::Upper => &mut self.states[i].upper,
        };
        let bound = Bound {
            value: value.clone(),
            reason,
        };
        self.trail.push((quantity, side, slot.replace(bound)));
        match self.states[i].place {
            Place::Row(_) => self.suspect(quantity),
            Place::Column(column) if excludes(&self.states[i].value) => {
                let step = value.sub(&self.states[i].value);
                self.move_column(column as usize, &step);
            }
            Place::Column(_) => {}
            // Integer reasoning looks for equations among the rows.
            Place::Dormant if self.is_fixed(quantity) && self.has_room(1) => self.wake(quantity),
            Place::Dormant if self.states[i].is_listed => self.satisfied = 0,
            Place::Dormant => {
                self.states[i].is_listed = true;
                self.bounded.push(quantity);
            }
        }
        Ok(())
    }

    /// Gives a row to every dormant quantity that is out of bounds. False if there are none.
    fn wake_violated(&mut self) -> Result<bool, Stop> {
        let mut found = false;
        let mut at = self.satisfied;
        while let Some(&quantity) = self.bounded.get(at) {
            let i = quantity.index();
            let (lower, upper) = (&self.states[i].lower, &self.states[i].upper);
            let dormant = matches!(self.states[i].place, Place::Dormant)
                && (lower.is_some() || upper.is_some());
            if dormant {
                let value = self.value(quantity);
                if lower.as_ref().is_none_or(|bound| *value >= bound.value)
                    && upper.as_ref().is_none_or(|bound| *value <= bound.value)
                {
                    at += 1;
                    self.work += self.states[i].sum.1 as u64 + value.extra_work();
                    continue;
                }
                if !self.has_room(1) {
                    self.satisfied = at;
                    return Err(Stop::Limit);
                }
                self.wake(quantity);
                found = true;
            }
            self.states[i].is_listed = false;
            self.bounded.swap_remove(at);
        }
        self.satisfied = at;
        Ok(found)
    }

    fn suspect(&mut self, quantity: Quantity) {
        self.suspects[quantity.index() / 64] |= 1 << (quantity.index() % 64);
    }

    /// Changes a nonbasic quantity by `step`, and with it every basic one that depends on it.
    fn move_column(&mut self, column: usize, step: &Delta) {
        let quantity = self.columns[column];
        self.states[quantity.index()]
            .value
            .add_product(&Rational::ONE, step);
        // The caller may be about to make it basic, wherever this puts it.
        self.suspect(quantity);
        for row in 0..self.rows.len() {
            let cell = &self.cells[row * self.stride + column];
            if !cell.is_zero() {
                let basic = self.rows[row];
                let value = &mut self.states[basic.index()].value;
                value.add_product(cell, step);
                self.work += value.extra_work();
                self.suspect(basic);
            }
        }
        self.work += self.rows.len() as u64;
        self.satisfied = 0;
    }

    /// Whether the quantity is part of the rows, as opposed to one that nothing depends on now.
    pub(crate) fn has_place(&self, quantity: Quantity) -> bool {
        !matches!(self.states[quantity.index()].place, Place::Dormant)
    }

    /// Gives nonbasic quantities new values, even beyond their bounds, and returns the old ones. The other quantities
    /// follow from those, so values for them have no effect.
    pub(crate) fn shift(
        &mut self,
        values: impl Iterator<Item = (Quantity, Delta)>,
    ) -> Vec<(Quantity, Delta)> {
        let mut old = Vec::new();
        for (quantity, value) in values {
            if let Place::Column(column) = self.states[quantity.index()].place {
                let before = self.states[quantity.index()].value.clone();
                if value != before {
                    self.move_column(column as usize, &value.sub(&before));
                    old.push((quantity, before));
                }
            }
        }
        old
    }

    pub(crate) fn is_within_bounds(&self) -> bool {
        self.quantities().all(|quantity| {
            let value = self.value(quantity);
            self.bound(quantity, Side::Lower)
                .is_none_or(|bound| *value >= bound.value)
                && self
                    .bound(quantity, Side::Upper)
                    .is_none_or(|bound| *value <= bound.value)
        })
    }

    /// The first basic quantity that is out of bounds, its row, and the side on which it is.
    fn first_violation(&mut self) -> Option<(Quantity, usize, Side)> {
        for word in 0..self.suspects.len() {
            while self.suspects[word] != 0 {
                let bit = self.suspects[word].trailing_zeros();
                let quantity = Quantity(word as u32 * 64 + bit);
                let i = quantity.index();
                if let Place::Row(row) = self.states[i].place {
                    if self.states[i]
                        .lower
                        .as_ref()
                        .is_some_and(|bound| self.states[i].value < bound.value)
                    {
                        return Some((quantity, row as usize, Side::Lower));
                    }
                    if self.states[i]
                        .upper
                        .as_ref()
                        .is_some_and(|bound| self.states[i].value > bound.value)
                    {
                        return Some((quantity, row as usize, Side::Upper));
                    }
                }
                self.suspects[word] &= !(1 << bit);
            }
        }
        None
    }

    fn can_move(&self, quantity: Quantity, up: bool) -> bool {
        let i = quantity.index();
        if up {
            self.states[i]
                .upper
                .as_ref()
                .is_none_or(|bound| self.states[i].value < bound.value)
        } else {
            self.states[i]
                .lower
                .as_ref()
                .is_none_or(|bound| self.states[i].value > bound.value)
        }
    }

    /// Finds values within all bounds.
    pub(crate) fn check(&mut self) -> Result<(), Stop> {
        loop {
            self.repair_rows()?;
            if !self.wake_violated()? {
                return Ok(());
            }
        }
    }

    /// Finds values for which every quantity with a row is within its bounds.
    fn repair_rows(&mut self) -> Result<(), Stop> {
        let mut pivots = 0;
        while let Some((quantity, row, side)) = self.first_violation() {
            if self.work >= self.limit {
                return Err(Stop::Limit);
            }
            let up = side == Side::Lower;
            let cells = &self.cells[row * self.stride..][..self.columns.len()];
            // Always repairing the first violation and, eventually, always using the first suitable quantity is
            // Bland's rule, which never cycles. Until then, short columns make cheap pivots.
            let mut entering: Option<(usize, (u32, Quantity))> = None;
            for (column, cell) in cells.iter().enumerate() {
                if cell.is_zero() || !self.can_move(self.columns[column], cell.is_positive() == up)
                {
                    continue;
                }
                let size = if pivots < EAGER_PIVOTS {
                    self.column_sizes[column]
                } else {
                    0
                };
                let cost = (size, self.columns[column]);
                if entering.is_none_or(|(_, best)| cost < best) {
                    entering = Some((column, cost));
                }
            }
            self.work += cells.len() as u64;
            let Some((column, _)) = entering else {
                self.explain(row, side);
                return Err(Stop::Infeasible);
            };
            let target = self.bound(quantity, side).expect("a violated bound exists");
            let gap = target.value.sub(&self.states[quantity.index()].value);
            let step = gap.div(&self.cells[row * self.stride + column]);
            let entering = self.columns[column];
            self.move_column(column, &step);
            self.pivot(row, column);
            self.rest(entering);
            pivots += 1;
        }
        Ok(())
    }

    /// No nonbasic quantity in the row can move the way its basic one has to go, so their bounds imply the opposite.
    fn explain(&mut self, row: usize, side: Side) {
        let up = side == Side::Lower;
        let reason = |bound: Option<&Bound>| {
            bound
                .expect("a quantity that can't move has a bound")
                .reason
        };
        let mut explanation = std::mem::take(&mut self.explanation);
        explanation.clear();
        explanation.push((reason(self.bound(self.rows[row], side)), Rational::ONE));
        for (column, cell) in self.cells[row * self.stride..][..self.columns.len()]
            .iter()
            .enumerate()
        {
            if !cell.is_zero() {
                let blocking = if cell.is_positive() == up {
                    Side::Upper
                } else {
                    Side::Lower
                };
                let bound = self.bound(self.columns[column], blocking);
                explanation.push((reason(bound), cell.abs()));
            }
        }
        self.explanation = explanation;
    }

    /// Swaps the roles of a basic and a nonbasic quantity.
    fn pivot(&mut self, row: usize, column: usize) {
        let width = self.columns.len();
        let start = row * self.stride;
        let mut pivot_row = std::mem::take(&mut self.pivot_row);
        pivot_row.clear();
        let inverse = self.cells[start + column].recip();
        let factor = -&inverse;
        for (i, cell) in self.cells[start..start + width].iter_mut().enumerate() {
            if i == column {
                *cell = inverse.clone();
            } else if !cell.is_zero() {
                *cell *= &factor;
                pivot_row.push((i as u32, cell.clone()));
            }
        }
        for other in 0..self.rows.len() {
            if other == row {
                continue;
            }
            let cells = &mut self.cells[other * self.stride..][..width];
            if cells[column].is_zero() {
                continue;
            }
            let factor = &cells[column] * &inverse;
            // The new cell in this column would be `factor`; the others gain `old * -cell / pivot`.
            let old = std::mem::replace(&mut cells[column], factor);
            for (i, coefficient) in &pivot_row {
                let cell = &mut cells[*i as usize];
                let was_zero = cell.is_zero();
                cell.add_product(&old, coefficient);
                match (was_zero, cell.is_zero()) {
                    (true, false) => self.column_sizes[*i as usize] += 1,
                    (false, true) => self.column_sizes[*i as usize] -= 1,
                    _ => {}
                }
                self.work += cell.extra_work();
            }
            self.work += pivot_row.len() as u64;
        }
        self.pivot_row = pivot_row;
        let (leaving, entering) = (self.rows[row], self.columns[column]);
        self.rows[row] = entering;
        self.columns[column] = leaving;
        self.states[entering.index()].place = Place::Row(row as u32);
        self.states[leaving.index()].place = Place::Column(column as u32);
    }

    /// Lowers a quantity as far as the bounds allow. All bounds must hold already, and still hold afterwards. `None` if that takes too much
    /// work or room.
    pub(crate) fn minimize(&mut self, goal: Quantity, limit: u64) -> Option<Lowest> {
        let is_dormant =
            |quantity: &&Quantity| matches!(self.states[quantity.index()].place, Place::Dormant);
        let dormant = self.bounded.iter().chain([&goal]).filter(is_dormant);
        if !self.has_room(dormant.count()) {
            return None;
        }
        // From here on, values move away from where all bounds were checked, so all of them need rows.
        for quantity in std::mem::take(&mut self.bounded).into_iter().chain([goal]) {
            self.states[quantity.index()].is_listed = false;
            if matches!(self.states[quantity.index()].place, Place::Dormant) {
                self.wake(quantity);
            }
        }
        self.satisfied = 0;
        let result = self.lower(goal, limit);
        self.rest(goal);
        result
    }

    fn lower(&mut self, goal: Quantity, limit: u64) -> Option<Lowest> {
        while self.work < limit {
            // The nonbasic quantity to move, and whether it moves up.
            let mover = match self.states[goal.index()].place {
                Place::Column(column) => self
                    .can_move(goal, false)
                    .then_some((column as usize, false)),
                Place::Row(row) => {
                    let cells = &self.cells[row as usize * self.stride..][..self.columns.len()];
                    let useful = cells.iter().enumerate().filter_map(|(column, cell)| {
                        let up = cell.is_negative();
                        let quantity = self.columns[column];
                        (!cell.is_zero() && self.can_move(quantity, up))
                            .then_some((quantity, column, up))
                    });
                    let first = useful.min_by_key(|(quantity, ..)| *quantity);
                    self.work += self.columns.len() as u64;
                    first.map(|(_, column, up)| (column, up))
                }
                Place::Dormant => unreachable!("`minimize` gave it a row"),
            };
            let Some((column, up)) = mover else {
                return Some(Lowest::Reached);
            };
            // How far until something hits a bound: the mover itself, or the first basic quantity.
            let quantity = self.columns[column];
            let own = self.bound(quantity, if up { Side::Upper } else { Side::Lower });
            let mut room = own.map(|bound| distance(&bound.value, &self.value(quantity)));
            let mut blocking: Option<usize> = None;
            for row in 0..self.rows.len() {
                let cell = &self.cells[row * self.stride + column];
                if cell.is_zero() {
                    continue;
                }
                let basic = self.rows[row];
                let side = if cell.is_positive() == up {
                    Side::Upper
                } else {
                    Side::Lower
                };
                let Some(bound) = self.bound(basic, side) else {
                    continue;
                };
                let steps = distance(&bound.value, &self.value(basic)).div(&cell.abs());
                self.work += steps.extra_work();
                let better = match (&room, blocking) {
                    (None, _) => true,
                    (Some(room), Some(row)) if steps == *room => basic < self.rows[row],
                    (Some(room), _) => steps < *room,
                };
                if better {
                    room = Some(steps);
                    blocking = Some(row);
                }
            }
            self.work += self.rows.len() as u64;
            let Some(room) = room else {
                return Some(Lowest::Unbounded);
            };
            self.move_column(column, &if up { room } else { room.negated() });
            if let Some(row) = blocking {
                self.pivot(row, column);
                if quantity != goal {
                    self.rest(quantity);
                }
            }
        }
        None
    }
}

fn distance(a: &Delta, b: &Delta) -> Delta {
    if a > b { a.sub(b) } else { b.sub(a) }
}

#[cfg(test)]
mod tests;
