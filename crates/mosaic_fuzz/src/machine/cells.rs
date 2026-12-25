//! Cells: states, properties, computed values and names in view blocks.

use std::collections::BTreeSet;

use super::*;
use crate::eval::{Outcome, stop};

/// All cells, and what code that runs now has read.
#[derive(Default)]
pub struct Cells<'p> {
    all: Vec<Cell<'p>>,
    /// For each piece of pure code that runs, what it has read.
    pub(super) tracking: Vec<Vec<(CellId, u64)>>,
    /// How many computed values are being found out.
    depth: usize,
}

struct Cell<'p> {
    value: Value,
    /// Counts the changes: a value that is identical to the last one isn't one.
    version: u64,
    computed: Option<Computed<'p>>,
}

struct Computed<'p> {
    code: &'p Expr,
    at: PlaceId,
    reads: Vec<(CellId, u64)>,
    is_known: bool,
    /// Where its code stops: then the cell has no value, and only those who read it stop the program.
    stop: Option<&'static str>,
}

impl<'p> Eval<'p> {
    pub(super) fn new_cell(&mut self, value: Value) -> CellId {
        self.cells.all.push(Cell {
            value,
            version: 0,
            computed: None,
        });
        self.cells.all.len() - 1
    }

    pub(super) fn new_computed(&mut self, code: &'p Expr, at: PlaceId) -> CellId {
        let computed = Some(Computed {
            code,
            at,
            reads: Vec::new(),
            is_known: false,
            stop: None,
        });
        self.cells.all.push(Cell {
            value: Value::Unit,
            version: 0,
            computed,
        });
        self.cells.all.len() - 1
    }

    /// Gives a cell a value. Says whether it is another one.
    pub(super) fn set_cell(&mut self, cell: CellId, value: Value) -> bool {
        let cell = &mut self.cells.all[cell];
        let is_change = !cell.value.is_identical(&value);
        cell.version += u64::from(is_change);
        cell.value = value;
        is_change
    }

    pub(super) fn cell_value(&self, cell: CellId) -> Value {
        self.cells.all[cell].value.clone()
    }

    pub(super) fn version(&self, cell: CellId) -> u64 {
        self.cells.all[cell].version
    }

    /// Reads a cell. A computed one is brought up to date first.
    pub(super) fn read_cell(&mut self, id: CellId) -> Outcome {
        self.refresh(id)?;
        let version = self.version(id);
        if let Some(reads) = self.cells.tracking.last_mut()
            && !reads.iter().any(|(cell, _)| *cell == id)
        {
            reads.push((id, version));
        }
        let cell = &self.cells.all[id];
        match cell.computed.as_ref().and_then(|computed| computed.stop) {
            Some(code) => stop(code),
            None => Ok(cell.value.clone()),
        }
    }

    /// Brings a computed cell up to date. That its code stops is a change like another value.
    fn refresh(&mut self, id: CellId) -> Result<(), Exit> {
        let Some(computed) = &self.cells.all[id].computed else {
            return Ok(());
        };
        let (code, at, is_known) = (computed.code, computed.at, computed.is_known);
        if is_known && !self.is_stale_cell(id)? {
            return Ok(());
        }
        self.cells.depth += 1;
        if self.cells.depth > 200 {
            return Err(Exit::Fuel);
        }
        let (value, reads) = self.tracked(|this| {
            let mut f = this.frame_at(at);
            Ok(this.eval(&mut f, code))
        })?;
        self.cells.depth -= 1;
        let (value, stop) = match value {
            Ok(value) => (value, None),
            Err(Exit::Stop(code)) => (Value::Unit, Some(code)),
            Err(other) => return Err(other),
        };
        let is_change = self.set_cell(id, value);
        let cell = &mut self.cells.all[id];
        cell.version += u64::from(!is_known && !is_change);
        let computed = cell.computed.as_mut().expect("it is computed");
        (computed.reads, computed.is_known, computed.stop) = (reads, true, stop);
        Ok(())
    }

    /// Runs pure code and notes what it reads. It isn't a part of the task that runs now.
    pub(super) fn tracked<T>(
        &mut self,
        code: impl FnOnce(&mut Self) -> Result<T, Exit>,
    ) -> Result<(T, Vec<(CellId, u64)>), Exit> {
        self.cells.tracking.push(Vec::new());
        let task = self.tasks.current.take();
        let value = code(self);
        self.tasks.current = task;
        let reads = self.cells.tracking.pop().expect("one was added");
        Ok((value?, reads))
    }

    fn is_stale_cell(&mut self, id: CellId) -> Result<bool, Exit> {
        let reads = self.cells.all[id]
            .computed
            .as_ref()
            .expect("it is computed")
            .reads
            .clone();
        self.is_stale(&reads)
    }

    /// Whether a cell that was read has another version now.
    pub(super) fn is_stale(&mut self, reads: &[(CellId, u64)]) -> Result<bool, Exit> {
        for (cell, version) in reads {
            // Looking isn't reading.
            self.refresh(*cell)?;
            if self.version(*cell) != *version {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a computed cell reads another one, directly or not.
    pub(super) fn follows(&self, computed: CellId, cell: CellId) -> bool {
        (self.cells.all[computed].computed.as_ref()).is_some_and(|c| {
            c.reads
                .iter()
                .any(|(read, _)| *read == cell || self.follows(*read, cell))
        })
    }

    /// The cell of a member. In another implementation of a service, it is found by its text.
    pub(super) fn find_member(&self, f: &Frame, id: Id) -> CellId {
        self.cell_like(f.this.expect("code of a component has an instance"), id)
    }

    /// The value of a member of the component or service around the code.
    pub fn member(&mut self, f: &Frame, id: Id) -> Outcome {
        let cell = self.find_member(f, id);
        self.outside(|this| this.read_cell(cell))
    }

    /// Gives a state another value.
    pub fn set_member(&mut self, f: &Frame, id: Id, value: Value) -> Result<(), Exit> {
        let cell = self.find_member(f, id);
        self.outside(|this| {
            this.set_cell(cell, value);
            Ok(Value::Unit)
        })?;
        Ok(())
    }

    /// A name that a view block binds.
    pub fn block_var(&mut self, f: &Frame, id: Id) -> Outcome {
        let mut at = f.block;
        while let Some(place) = at {
            let place = &self.screen.places[place];
            if let Some((_, cell)) = place.cells.iter().find(|(name, _)| *name == id) {
                let cell = *cell;
                return self.outside(|this| this.read_cell(cell));
            }
            at = place.outer;
        }
        panic!("no name `{}`", self.program.name(id))
    }

    /// The names of the view blocks around a lambda that it uses, whose values it keeps.
    pub fn block_names(
        &mut self,
        f: &Frame,
        used: &BTreeSet<Id>,
    ) -> Result<Vec<(Id, Value)>, Exit> {
        let mut found = Vec::new();
        let mut at = f.block;
        while let Some(place) = at {
            let place = &self.screen.places[place];
            found.extend(
                place
                    .cells
                    .iter()
                    .filter(|(name, _)| used.contains(name))
                    .copied(),
            );
            // Around a component are names that it doesn't see.
            at = if place.instance.is_some() {
                None
            } else {
                place.outer
            };
        }
        found
            .into_iter()
            .rev()
            .map(|(name, cell)| Ok((name, self.outside(|this| this.read_cell(cell))?)))
            .collect()
    }

    /// The value of a context.
    pub fn consumed(&mut self, f: &Frame, part: usize) -> Outcome {
        match self.link(f, part) {
            Link::Context(cell) => self.outside(|this| this.read_cell(cell)),
            Link::Service(_) | Link::Clock => panic!("a service as a value"),
        }
    }

    /// A cell of a service.
    pub fn shared(&mut self, f: &Frame, part: usize, id: Id) -> Outcome {
        let Link::Service(service) = self.link(f, part) else {
            panic!("a context has no cells")
        };
        let cell = self.cell_like(service, id);
        self.outside(|this| this.read_cell(cell))
    }

    /// The cell of a service, or the one with this name in another implementation.
    pub(super) fn cell_like(&self, service: PlaceId, id: Id) -> CellId {
        let cells = &self.screen.places[service].cells;
        let name = self.program.name(id);
        let found = cells
            .iter()
            .find(|(other, _)| *other == id || self.program.name(*other) == name);
        found.unwrap_or_else(|| panic!("no member `{name}`")).1
    }

    pub(super) fn link(&self, f: &Frame, part: usize) -> Link {
        let this = f.this.expect("code that uses services has an instance");
        let links = &self.screen.places[this]
            .instance
            .as_ref()
            .expect("an instance")
            .links;
        links
            .iter()
            .find(|(of, _)| *of == part)
            .unwrap_or_else(|| panic!("nothing is consumed as {part}"))
            .1
    }

    /// `print`.
    pub fn print(&mut self, text: &str) -> Result<(), Exit> {
        self.outside(|this| {
            if this.output.len() > 5000 {
                return Err(Exit::Fuel);
            }
            this.output.push(text.to_string());
            Ok(Value::Unit)
        })?;
        Ok(())
    }

    /// The end of a program that takes too many rounds.
    pub(super) fn endless<T>() -> Result<T, Exit> {
        stop("turn.endless")
    }
}
