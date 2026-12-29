//! Turns, watches, `async computed` values and frames.

use super::tasks::TaskCode;
use super::*;

/// Rounds of a turn, and turns of a frame.
const ROUNDS: usize = 100;
/// Frames in a row in a test.
const FRAMES: usize = 100;
/// How many works in the background can arrive before nothing is left.
const WORKS: usize = 10_000;

impl<'p> Eval<'p> {
    /// Every live instance in tree order.
    fn instances(&self) -> Vec<PlaceId> {
        fn inside(eval: &Eval<'_>, x: Content, all: &mut Vec<PlaceId>) {
            if let Content::Place(place) = x
                && eval.screen.places[place].instance.is_some()
            {
                all.push(place);
            }
            for inner in eval.contents(x) {
                inside(eval, inner, all);
            }
        }
        let mut all = Vec::new();
        for top in self.tops() {
            inside(self, Content::Place(top), &mut all);
        }
        all
    }

    fn tops(&self) -> Vec<PlaceId> {
        self.screen
            .services
            .iter()
            .copied()
            .chain(self.screen.window)
            .collect()
    }

    /// Does something, and everything that follows from it.
    pub(super) fn turn(
        &mut self,
        cause: impl FnOnce(&mut Self) -> Result<(), Exit>,
    ) -> Result<(), Exit> {
        cause(self)?;
        self.settle()
    }

    fn settle(&mut self) -> Result<(), Exit> {
        for _ in 0..ROUNDS {
            self.end_removed()?;
            while !self.tasks.ready.is_empty() {
                let task = self.tasks.ready.remove(0);
                self.resume(task, None)?;
            }
            let mut has_started = false;
            for inst in self.instances() {
                for watch in 0..self.watches(inst) {
                    if self.watch_is_due(inst, watch)? {
                        self.start_watch(inst, watch)?;
                        has_started = true;
                    }
                }
            }
            for inst in self.instances() {
                for load in 0..self.loads(inst) {
                    if self.load_is_due(inst, load)? {
                        self.start_load(inst, load)?;
                        has_started = true;
                    }
                }
            }
            if !has_started {
                for top in self.tops() {
                    self.screen.there = [
                        self.screen.places.len(),
                        self.screen.nodes.len(),
                        self.screen.spots.len(),
                    ];
                    self.update(Content::Place(top))?;
                }
            }
            if !self.is_unfinished()? {
                return Ok(());
            }
        }
        Self::endless()
    }

    fn watches(&self, inst: PlaceId) -> usize {
        self.screen.places[inst]
            .instance
            .as_ref()
            .map_or(0, |i| i.watches.len())
    }

    fn loads(&self, inst: PlaceId) -> usize {
        self.screen.places[inst]
            .instance
            .as_ref()
            .map_or(0, |i| i.loads.len())
    }

    fn is_unfinished(&mut self) -> Result<bool, Exit> {
        if !self.tasks.ready.is_empty() || !self.screen.ending.is_empty() {
            return Ok(true);
        }
        for inst in self.instances() {
            for watch in 0..self.watches(inst) {
                if self.watch_is_due(inst, watch)? {
                    return Ok(true);
                }
            }
            for load in 0..self.loads(inst) {
                if self.load_is_due(inst, load)? {
                    return Ok(true);
                }
            }
            for reaction in self.view_code(inst) {
                let reads = self.screen.reactions[reaction].reads.clone();
                if self.is_stale(&reads)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn watched(&mut self, inst: PlaceId, watch: usize) -> Result<Value, Exit> {
        let reaction = self.instance(inst).watches[watch].reaction;
        match self.evaluate(reaction)? {
            Given::Value(value) => Ok(value),
            _ => panic!("a watched value"),
        }
    }

    /// Whether the watched value differs from the one that is remembered.
    fn watch_is_due(&mut self, inst: PlaceId, watch: usize) -> Result<bool, Exit> {
        let reaction = self.instance(inst).watches[watch].reaction;
        let reads = self.screen.reactions[reaction].reads.clone();
        if !self.is_stale(&reads)? {
            return Ok(false);
        }
        let value = self.watched(inst, watch)?;
        if self.instance(inst).watches[watch]
            .known
            .is_identical(&value)
        {
            return Ok(false);
        }
        self.screen.reactions[reaction].reads = reads;
        Ok(true)
    }

    fn start_watch(&mut self, inst: PlaceId, watch: usize) -> Result<(), Exit> {
        let value = self.watched(inst, watch)?;
        let this = &mut self.instance(inst).watches[watch];
        this.known = value;
        let (run, body) = (this.run.take(), this.body);
        if let Some(run) = run {
            self.cancel(run)?;
        }
        let f = self.frame_at(inst);
        let run = self.run_block(f, body)?;
        self.instance(inst).watches[watch].run = run;
        Ok(())
    }

    /// The cells whose change starts an `async computed` again.
    fn input_cells(&mut self, inst: PlaceId, load: usize) -> Vec<CellId> {
        let call = self.instance(inst).loads[load].call;
        let part = self.instance(inst).part;
        let inputs = crate::machine::inputs::inputs(self.program, part, call);
        let f = self.frame_at(inst);
        inputs
            .into_iter()
            .map(|input| match input {
                Input::Member(id) => self.find_member(&f, id),
                Input::Shared(part, id) => {
                    let Link::Service(service) = self.link(&f, part) else {
                        panic!("a cell of a context")
                    };
                    self.cell_like(service, id)
                }
                Input::Context(part) => {
                    let Link::Context(cell) = self.link(&f, part) else {
                        panic!("a service as a value")
                    };
                    cell
                }
            })
            .collect()
    }

    fn load_is_due(&mut self, inst: PlaceId, load: usize) -> Result<bool, Exit> {
        let this = &self.instance(inst).loads[load];
        if this.is_asked {
            return Ok(true);
        }
        for (cell, value) in this.inputs.clone() {
            let (now, _) = self.tracked(|this| this.read_cell(cell))?;
            if !crate::eval::library::is_func(&now) && !now.is_identical(&value) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// "Start an async computed", in place of the run before.
    pub(super) fn start_load(&mut self, inst: PlaceId, load: usize) -> Result<(), Exit> {
        let this = &mut self.instance(inst).loads[load];
        let is_asked = std::mem::take(&mut this.is_asked);
        let (run, cell, call) = (this.run.take(), this.cell, this.call);
        if let Some(run) = run {
            // A run that only computes may still arrive, for 250 ms ("If it only computes", chapter 15). Which runs those are, this interpreter doesn't
            // find out, so it doesn't know what happens then.
            if !is_asked && self.may_arrive(run) {
                return Err(Exit::Fuel);
            }
            self.cancel(run)?;
        }
        self.set_cell(cell, Self::loading());
        let mut inputs = Vec::new();
        for cell in self.input_cells(inst, load) {
            let (value, _) = self.tracked(|this| this.read_cell(cell))?;
            inputs.push((cell, value));
        }
        self.instance(inst).loads[load].inputs = inputs;
        let mut f = self.frame_at(inst);
        let run = self.start_loading(&mut f, call, (inst, load))?;
        self.instance(inst).loads[load].run = Some(run);
        Ok(())
    }

    /// `x.reload()`.
    pub fn reload(&mut self, f: &Frame, id: Id) -> Result<Value, Exit> {
        let load = self.find_load(f, id);
        let inst = f.this.expect("an instance");
        self.outside(|this| {
            this.instance(inst).loads[load].is_asked = true;
            Ok(Value::Unit)
        })
    }

    /// `x.value`.
    pub fn last_ready(&mut self, f: &Frame, id: Id) -> Result<Value, Exit> {
        let load = self.find_load(f, id);
        let cell = self.instance(f.this.expect("an instance")).loads[load].last;
        self.outside(|this| this.read_cell(cell))
    }

    fn find_load(&mut self, f: &Frame, id: Id) -> usize {
        let cell = self.find_member(f, id);
        let loads = &self.instance(f.this.expect("an instance")).loads;
        loads
            .iter()
            .position(|l| l.cell == cell)
            .expect("an async computed")
    }

    // Frames

    fn all_in_order(&self) -> Vec<Content> {
        fn inside(eval: &Eval<'_>, x: Content, all: &mut Vec<Content>) {
            all.push(x);
            for inner in eval.contents(x) {
                inside(eval, inner, all);
            }
        }
        let mut all = Vec::new();
        for top in self.tops() {
            inside(self, Content::Place(top), &mut all);
        }
        all
    }

    /// Frames until none is needed. Only `mount` and `appear` make a difference here.
    pub(super) fn idle(&mut self) -> Result<(), Exit> {
        let (mut frames, mut works) = (0, 0);
        while frames < FRAMES {
            if self.screen.fresh.is_empty() {
                // Works in the background arrive after everything else.
                if !self.arrive()? {
                    return Ok(());
                }
                works += 1;
                if works > WORKS {
                    return Self::endless();
                }
                frames = 0;
                continue;
            }
            frames += 1;
            let mut turns = 0;
            while !self.screen.fresh.is_empty() {
                if turns == ROUNDS {
                    return Self::endless();
                }
                self.turn(Self::mount)?;
                turns += 1;
            }
        }
        Self::endless()
    }

    fn mount(&mut self) -> Result<(), Exit> {
        let order = self.all_in_order();
        let mut new = std::mem::take(&mut self.screen.fresh);
        new.sort_by_key(|x| order.iter().position(|y| x == y));
        for x in new {
            match x {
                Content::Place(inst) => {
                    let part = self.instance(inst).part;
                    for member in self.members(part) {
                        if let Member::Mount(block) = member {
                            let f = self.frame_at(inst);
                            self.start(inst, TaskCode::Mount(block), f, None)?;
                        }
                    }
                }
                Content::Node(node) => self.node_event(node, "appear", Vec::new())?,
                Content::Spot(_) => {}
            }
        }
        Ok(())
    }

    /// The start of the program.
    pub fn start_app(&mut self, app: usize) -> Result<(), Exit> {
        let scope = self.first_scopes();
        self.turn(|this| {
            let inst = this.new_instance(app, scope);
            this.screen.window = Some(inst);
            this.create(inst, &[], None)
        })?;
        self.idle()
    }

    /// The end of the test: the window goes, then the services, the last one first.
    pub fn close(&mut self) -> Result<(), Exit> {
        if let Some(window) = self.screen.window {
            self.turn(|this| {
                this.remove(window);
                this.screen.window = None;
                Ok(())
            })?;
        }
        self.turn(|this| {
            while let Some(service) = this.screen.services.last().copied() {
                this.remove(service);
                this.end_removed()?;
                this.screen.services.pop();
            }
            Ok(())
        })
    }

    /// `clock.advance(time)`.
    pub(super) fn advance(&mut self, time: f64) -> Result<(), Exit> {
        let target = self.screen.time + time;
        let mut turns = 0;
        loop {
            let first = self
                .tasks
                .timers
                .iter()
                .map(|t| t.due)
                .fold(f64::INFINITY, f64::min);
            if self.tasks.timers.is_empty() || first > target {
                break;
            }
            turns = if first <= self.screen.time {
                turns + 1
            } else {
                0
            };
            if turns > 10_000 {
                return Self::endless();
            }
            self.screen.time = self.screen.time.max(first);
            let now = self.screen.time;
            let mut due: Vec<_> = self
                .tasks
                .timers
                .iter()
                .copied()
                .filter(|t| t.due <= now)
                .collect();
            due.sort_by(|a, b| a.due.total_cmp(&b.due).then(a.number.cmp(&b.number)));
            for timer in due {
                if self.tasks.timers.iter().any(|t| t.number == timer.number) {
                    self.tasks.timers.retain(|t| t.number != timer.number);
                    self.turn(|this| this.resume(timer.task, Some(Value::Unit)))?;
                }
            }
            self.idle()?;
        }
        self.screen.time = target;
        Ok(())
    }
}
