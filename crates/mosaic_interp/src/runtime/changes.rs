//! What changed when, and what has to be looked at because of it.
//!
//! Time is counted in *stamps*: each change of a cell gets the next one. Code remembers the stamp at which it ran, so it is out of date if
//! something that it reads has a later one. To find such code without looking at everything, changes leave flags in the instances and blocks
//! whose code reads the cell, and in everything around those.

use std::cell::Cell;
use std::rc::Rc;

use mosaic_base::Idx;
use mosaic_ir::answers::NAME;
use mosaic_ir::{BlockId, CellId, CellKind};

use super::Runtime;
use super::trace::Log;
use crate::exec::is_same;
use crate::instance::{Due, Flags, GIVEN, NO_VALUE, Scope};
use crate::plan::{CompPlan, Dep, Environment, Readers};
use crate::value::identical_in;
use crate::{Trap, Value};

/// Counts changes.
pub(crate) struct Changes {
    /// The last one.
    stamp: Cell<u64>,
    /// While code of the program runs that can neither make views nor look at flags, what one change of a cell has flagged needn't be flagged
    /// again for the next. This is the number of such a time, or 0.
    epoch: Cell<u64>,
    epochs: Cell<u64>,
    /// When something changed last that functions read which cells keep: see [`mosaic_ir::answers`].
    answers: Cell<u64>,
    /// The last such change of which everyone knows who calls those functions.
    answers_told: Cell<u64>,
    /// Code of the program has run since the views were updated last. See [`Self::given`].
    has_run: Cell<bool>,
    log: Log,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            stamp: Cell::new(1),
            epoch: Cell::new(0),
            epochs: Cell::new(0),
            answers: Cell::new(0),
            answers_told: Cell::new(0),
            has_run: Cell::new(true),
            log: Log::default(),
        }
    }
}

impl Changes {
    pub(crate) fn now(&self) -> u64 {
        self.stamp.get()
    }

    pub(crate) fn next(&self) -> u64 {
        self.stamp.set(self.stamp.get() + 1);
        self.stamp.get()
    }

    /// From now on, only handlers and tasks run.
    pub(crate) fn begin_code(&self) {
        self.epochs.set(self.epochs.get() + 1);
        self.epoch.set(self.epochs.get());
    }

    pub(crate) fn end_code(&self) {
        self.epoch.set(0);
    }

    /// Something else reads cells that may have been flagged already.
    pub(crate) fn has_reader(&self) {
        if self.epoch.get() != 0 {
            self.begin_code();
        }
    }

    /// Sets a cell while code runs.
    pub(crate) fn write(&self, block: &Rc<Scope>, index: u16, value: Value) {
        let slot = &block.cells[index as usize];
        let old = {
            let mut place = slot.value.borrow_mut();
            if is_same(&place, &value, || block.is_opaque(index)) {
                return;
            }
            std::mem::replace(&mut *place, value)
        };
        drop(old);
        self.changed(block, index);
        self.answers_change(readers_of(block, index).answers);
    }

    /// Notes that something has changed, which functions that cells keep may read.
    pub(crate) fn answers_change(&self, is_read: bool) {
        if is_read {
            self.answers.set(self.now());
        }
    }

    /// The same for something that got its value because views were updated. If that can't be compared, it counts only in the first update after
    /// code of the program ran: `Child(show: chosen(kept()))` gives `Child` another function whenever `kept` is asked again, which would never end.
    pub(crate) fn given(&self, is_read: bool, is_opaque: bool) {
        self.answers_change(is_read && (!is_opaque || self.has_run.get()));
    }

    pub(crate) fn answers(&self) -> u64 {
        self.answers.get()
    }

    /// Whether somebody still has to hear that functions which cells keep may give other answers.
    pub(crate) fn has_answers(&self) -> bool {
        self.answers.get() > self.answers_told.get()
    }

    /// They hear of it now, so it counts from now on: also for code that has run since, as in other backends, which only know that it is out of date.
    pub(crate) fn tell_answers(&self) {
        let now = self.next();
        self.answers.set(now);
        self.answers_told.set(now);
    }

    /// Code of the program ran, or else the views were updated.
    pub(crate) fn ran(&self, has_run: bool) {
        self.has_run.set(has_run);
    }

    /// What tools hear of changes.
    #[inline]
    pub(crate) fn log(&self) -> &Log {
        &self.log
    }

    /// Notes that a cell has another value.
    pub(crate) fn changed(&self, block: &Rc<Scope>, index: u16) {
        let slot = &block.cells[index as usize];
        slot.changed.set(self.next());
        if self.log.is_on() {
            self.log.written(block, index);
        }
        let epoch = self.epoch.get();
        if epoch != 0 && slot.marked.replace(epoch) == epoch {
            return;
        }
        mark(block, readers_of(block, index));
        touch(block.instance());
    }
}

/// What reads a cell of a block or instance.
fn readers_of(block: &Scope, index: u16) -> &Readers {
    &block.plan.readers[block.plan.cells[block.block][index as usize]]
}

/// Flags what reads something in a block or instance.
pub(crate) fn mark(block: &Rc<Scope>, readers: &Readers) {
    let instance = block.instance();
    if instance.gone.get() {
        return;
    }
    let mut flags = Flags::NONE;
    if readers.watches {
        flags = flags.and(Flags::WATCHES);
    }
    if readers.loads {
        flags = flags.and(Flags::LOADS);
    }
    if !readers.blocks.is_empty() {
        descend(block, readers);
        flags = flags.and(Flags::BEGIN);
    }
    if flags != Flags::NONE {
        instance.flag(flags);
    }
}

/// Goes through the instances of the blocks inside that read something.
fn descend(block: &Rc<Scope>, readers: &Readers) {
    if readers.blocks.contains(block.block.index()) && !block.flags.get().has(Flags::VIEWS) {
        block.flags.set(block.flags.get().and(Flags::VIEWS));
        block.inst().dirty.borrow_mut().push(block.clone());
    }
    for inner in &*block.inner.borrow() {
        if readers.through.contains(inner.block.index()) {
            descend(inner, readers);
        }
    }
}

/// Flags what uses a service in which something changed. Nothing if it isn't one.
pub(crate) fn touch(instance: &Rc<Scope>) {
    let (inst, Some(service)) = (instance.inst(), instance.plan.implements) else {
        return;
    };
    if inst.users.is_empty() {
        return;
    }
    for user in inst.users.living() {
        if let Some(readers) = CompPlan::readers_of(&user.plan.service_readers, service) {
            mark(&user, readers);
        }
        touch(&user);
    }
}

impl Runtime {
    /// Whether anything of this may have changed since a stamp. No code of the program runs to find that out, since it may only be right to
    /// run it if something else that was read before is still the same.
    pub(crate) fn any_since(&self, scope: &Rc<Scope>, deps: &[Dep], seen: u64) -> bool {
        deps.iter().any(|dep| self.since(scope, *dep, seen))
    }

    fn since(&self, scope: &Rc<Scope>, dep: Dep, seen: u64) -> bool {
        match dep {
            Dep::Cell { hops, index } => scope.slot(hops, index).changed.get() > seen,
            Dep::Lazy(cell) => self.cell_since(scope, cell, seen),
            Dep::Service(service) => {
                let instance = scope.instance();
                let services = instance.inst().services.borrow();
                services
                    .iter()
                    .any(|(s, at)| *s == service && self.service_since(at, seen))
            }
            Dep::Theme => self.theme_changed(scope) > seen,
            Dep::State => scope.inst().state_changed.get() > seen,
            Dep::Size => {
                let inst = scope.inst();
                inst.size_changed.get() > seen
                    || !inst.is_sized.get() && self.environment_changed(inst.window) > seen
            }
        }
    }

    /// Whether anything that functions of a service could read has changed.
    fn service_since(&self, instance: &Rc<Scope>, seen: u64) -> bool {
        let inst = instance.inst();
        instance.cells.iter().any(|slot| slot.changed.get() > seen)
            || inst
                .services
                .borrow()
                .iter()
                .any(|(_, used)| self.service_since(used, seen))
            || inst
                .contexts
                .borrow()
                .iter()
                .any(|(_, cell)| cell.changed.get() > seen)
            || self.environment_changed(inst.window) > seen
            || self.theme_changed(instance) > seen
    }

    /// The same for a cell that is more than a value which is there.
    pub(super) fn cell_since(&self, scope: &Rc<Scope>, cell: CellId, seen: u64) -> bool {
        let plan = &scope.plan;
        match &self.program.comps[plan.comp].cells[cell].kind {
            CellKind::Service(service, index) => {
                let instance = scope.instance();
                let services = instance.inst().services.borrow();
                let Some((_, at)) = services.iter().find(|(s, _)| s == service) else {
                    return true;
                };
                let Some(implements) = &self.program.comps[at.plan.comp].implements else {
                    return true;
                };
                self.cell_since(at, implements.cells[*index as usize], seen)
            }
            CellKind::Context(context) => {
                let instance = scope.instance();
                let contexts = instance.inst().contexts.borrow();
                contexts
                    .iter()
                    .any(|(c, cell)| c == context && cell.changed.get() > seen)
            }
            CellKind::Environment(name) if *name == NAME => self.now.answers() > seen,
            CellKind::Environment(name) => {
                self.environment_changed(scope.inst().window) > seen
                    || Environment::named(*name) == Some(Environment::Dark)
                        && self.theme_changed(scope) > seen
            }
            CellKind::SelfWidth | CellKind::SelfHeight => self.since(scope, Dep::Size, seen),
            CellKind::SelfIs(_) => self.since(scope, Dep::State, seen),
            _ => {
                let place = self.facts.places[plan.comp][cell];
                let home = scope.at_block(place.block.unwrap_or(BlockId(0)));
                let slot = &home.cells[place.index as usize];
                let ran = slot.seen.get();
                // Nobody can have read one whose code never ran.
                if ran != 0
                    && ran != GIVEN
                    && slot.checked.get() & !NO_VALUE != self.now.now()
                    && let Some(lazy) = &plan.lazy[cell]
                {
                    if self.any_since(home, &lazy.piece.deps, ran) {
                        return true;
                    }
                    // Its value is still the right one, or there is still none.
                    let no_value = slot.checked.get() & NO_VALUE;
                    slot.checked.set(self.now.now() | no_value);
                }
                slot.changed.get() > seen
            }
        }
    }

    /// Whether anything of this has changed since a stamp. Runs the code of computed values to find out whether they are others now. That they
    /// have no value any more, because their code stops, is a change like others.
    pub(crate) fn has_changed(
        &mut self,
        scope: &Rc<Scope>,
        deps: &[Dep],
        seen: u64,
    ) -> Result<bool, Trap> {
        for dep in deps {
            if let Dep::Lazy(cell) = dep {
                self.refresh(scope, *cell)?;
            }
            if self.since(scope, *dep, seen) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a piece of code in a block has to run now. If so, it is expected to run.
    pub(crate) fn is_due(&mut self, scope: &Rc<Scope>, at: u16) -> Result<bool, Trap> {
        let Some(ran) = scope.ran.get(at as usize) else {
            return Ok(false);
        };
        match ran.due.replace(Due::No) {
            Due::No => Ok(false),
            Due::Yes => Ok(true),
            Due::Maybe => {
                let plan = scope.plan.clone();
                let deps = &plan.blocks[scope.block].reactions[at as usize].deps;
                let changed = self.has_changed(scope, deps, ran.seen.get())?;
                if !changed {
                    ran.seen.set(self.now.now());
                }
                Ok(changed)
            }
        }
    }

    /// Sets a cell of a block or instance while views are updated or made. True if the value is another one.
    pub(crate) fn replace(&self, scope: &Rc<Scope>, index: u16, value: Value) -> bool {
        let slot = &scope.cells[index as usize];
        if identical_in(scope.is_opaque(index), &slot.value.borrow(), &value) {
            return false;
        }
        let old = slot.value.replace(value);
        drop(old);
        true
    }

    /// Sets names that a block binds, while the walk is at it. Code that depends on them runs in this pass.
    pub(crate) fn rebind(&self, block: &Rc<Scope>, values: impl IntoIterator<Item = (u16, Value)>) {
        for (index, value) in values {
            if self.replace(block, index, value) {
                block.cells[index as usize].changed.set(self.now.next());
                let cell = block.plan.cells[block.block][index as usize];
                let readers = &block.plan.readers[cell];
                self.now.given(readers.answers, block.is_opaque(index));
                expect(block, cell, readers);
            }
        }
    }
}

/// Notes code that depends on a cell, in the blocks inside of the one that has it.
fn expect(block: &Rc<Scope>, cell: CellId, readers: &Readers) {
    if readers.blocks.contains(block.block.index()) {
        let reactions = &block.plan.blocks[block.block].reactions;
        for (ran, reaction) in block.ran.iter().zip(reactions) {
            if reaction.cells.contains(cell.index()) && ran.due.get() == Due::No {
                ran.due.set(Due::Maybe);
            }
        }
        block.flag(Flags::DUE);
    }
    for inner in &*block.inner.borrow() {
        if readers.through.contains(inner.block.index()) {
            expect(inner, cell, readers);
        }
    }
}
