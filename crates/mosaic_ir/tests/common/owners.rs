//! Follows who owns each value while a program runs, as a backend would that uses every answer of [`mosaic_ir::uses`], and
//! finds the moment where such a program would use something that is gone, or that has changed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use mosaic_base::Idx;
use mosaic_ir::{
    uses::{Body, Calls, Uses},
    *,
};

use super::reference::{Running, V, Watcher};

/// Something that has a value and can change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Root {
    /// A local, with its frame counted from the first one.
    Local(usize, LocalId),
    Cell(CellId),
}

/// What is known about a local that was set.
#[derive(Clone, Default)]
struct Slot {
    is_here: bool,
    /// Its value was handed on to somebody else.
    is_gone: bool,
    /// Its last use is over.
    is_done: bool,
    /// The places that it points into, each with the time of its last change.
    points_to: Vec<(Root, u64)>,
    /// When it changed or was set.
    time: u64,
}

/// An expression or statement that is being evaluated.
#[derive(Default)]
struct Op {
    /// Whether the values of its parts are used together, after all of them were evaluated.
    is_joint: bool,
    /// Locals that its parts so far have read, when it is one that uses them together.
    waiting: Vec<LocalId>,
    /// Those of them that were read for numbers.
    numbers: Vec<LocalId>,
    /// For a call, how many positions of its place and how many other parts it still has to evaluate before the function begins.
    before_call: Option<(usize, usize)>,
    /// All locals that were read inside.
    read: Vec<LocalId>,
    /// How many things had changed when it began, and when its last part had ended.
    changes_before: usize,
    changes_since_part: usize,
    /// Functions made for this operation that must be gone after it.
    guests: Vec<FuncId>,
}

impl Op {
    /// The locals that are still needed. A function that began has its numbers already.
    fn waiting(&self) -> Vec<LocalId> {
        let mut waiting = self.waiting.clone();
        if self.before_call == Some((0, 0)) {
            for id in &self.numbers {
                let at = waiting.iter().position(|other| other == id);
                waiting.swap_remove(at.expect("it is one of those that wait"));
            }
        }
        waiting
    }
}

/// How many positions and other parts a call evaluates before the function begins.
fn before_call(e: &Expr) -> Option<(usize, usize)> {
    match &e.kind {
        ExprKind::Call(_, _, args) => Some((0, args.len())),
        ExprKind::CallMut(_, _, place, args) => {
            let is_field = |step: &&PlaceStep| matches!(step, PlaceStep::Field(_));
            let fields = place.path.iter().filter(is_field).count();
            Some((place.path.len() - fields, args.len()))
        }
        // The function value itself is needed as long as it runs.
        ExprKind::CallValue(_, args) => Some((1, args.len())),
        _ => None,
    }
}

struct Frame {
    comp: Option<CompId>,
    uses: usize,
    slots: Vec<Slot>,
    ops: Vec<Op>,
    /// Locals that were read for a result which waits for what is deferred.
    leaving: Vec<LocalId>,
    captures: u32,
    this: Option<LocalId>,
}

struct State<'p> {
    uses: Vec<Uses<'p>>,
    by_func: HashMap<FuncId, usize>,
    by_code: HashMap<*const Code, usize>,
    frames: Vec<Frame>,
    cells: HashMap<CellId, u64>,
    now: u64,
    /// Functions with values that may live on, so finding one later says nothing about those that shouldn't.
    kept: HashSet<FuncId>,
    /// Everything that changed, in order.
    changes: Vec<Root>,
    /// How often answers were useful: reads, last ones, sets, those that borrow, function values, those that don't live on.
    pub counts: [usize; 6],
}

impl State<'_> {
    /// A place that a local points into, and that isn't as it was then.
    fn broken(&self, frame: usize, id: LocalId) -> Option<Root> {
        let slot = &self.frames[frame].slots[id.index()];
        let is_broken = |(root, time): &&(Root, u64)| match root {
            Root::Cell(cell) => self.cells.get(cell).copied().unwrap_or(0) != *time,
            Root::Local(frame, id) => {
                let slot = &self.frames[*frame].slots[id.index()];
                slot.time != *time || slot.is_gone
            }
        };
        slot.points_to.iter().find(is_broken).map(|(root, _)| *root)
    }
}

/// Checks the answers about a program while it runs.
pub struct Owners<'p> {
    program: &'p Program,
    calls: &'p Calls<'p>,
    state: RefCell<State<'p>>,
    pub wrong: RefCell<Option<String>>,
}

impl<'p> Owners<'p> {
    pub fn new(program: &'p Program, calls: &'p Calls<'p>) -> Self {
        Self {
            program,
            calls,
            state: RefCell::new(State {
                uses: Vec::new(),
                by_func: HashMap::new(),
                by_code: HashMap::new(),
                frames: Vec::new(),
                cells: HashMap::new(),
                now: 1,
                kept: HashSet::new(),
                changes: Vec::new(),
                counts: [0; 6],
            }),
            wrong: RefCell::new(None),
        }
    }

    pub fn counts(&self) -> [usize; 6] {
        self.state.borrow().counts
    }

    /// A run was stopped somewhere in the middle.
    pub fn forget(&self) {
        self.state.borrow_mut().frames.clear();
    }

    fn say(&self, what: impl FnOnce() -> String) {
        let mut wrong = self.wrong.borrow_mut();
        if wrong.is_none() {
            *wrong = Some(what());
        }
    }

    /// Checks that a local has a value that can be used.
    fn check(&self, state: &State<'_>, frame: usize, id: LocalId, why: &str) {
        let slot = &state.frames[frame].slots[id.index()];
        if !slot.is_here {
            self.say(|| format!("{id:?} has no value, {why}"));
        }
        if slot.is_done {
            self.say(|| format!("{id:?} was used for the last time, {why}"));
        }
        self.check_places(state, frame, id, why);
    }

    /// Checks that everything that a local points to is as it was.
    fn check_places(&self, state: &State<'_>, frame: usize, id: LocalId, why: &str) {
        if let Some(root) = state.broken(frame, id) {
            self.say(|| format!("{id:?} points into {root:?}, which changed or is gone, {why}"));
        }
    }

    fn read(&self, state: &mut State<'p>, id: LocalId, e: Option<&Expr>, value: Option<&V>) {
        let at = state.frames.len() - 1;
        // Numbers have no owner.
        let is_plain = matches!(value, Some(V::Int(_) | V::Bool(_) | V::Float(_)));
        self.check(state, at, id, "when it is read");
        state.counts[0] += 1;
        let is_last = e.is_some_and(|e| state.uses[state.frames[at].uses].is_last(e));
        let frame = &mut state.frames[at];
        if is_last {
            state.counts[1] += 1;
            if !is_plain && frame.ops.iter().any(|op| op.waiting.contains(&id)) {
                self.say(|| format!("{id:?} is given away while an operand before still needs it"));
            }
            if id.0 < frame.captures {
                self.say(|| format!("the capture {id:?} is given away"));
            }
            let slot = &mut frame.slots[id.index()];
            (slot.is_gone, slot.is_done) = (!is_plain, true);
        }
        if let Some(op) = frame.ops.last_mut() {
            op.read.push(id);
            if op.is_joint {
                op.waiting.push(id);
            }
        }
        if is_last {
            // Whoever borrows from it and is being used needs it too.
            self.check_waiting(state);
        }
    }

    /// Checks all borrowers that are being used, in every frame.
    fn check_waiting(&self, state: &State<'p>) {
        for (i, frame) in state.frames.iter().enumerate() {
            let waiting = frame.ops.iter().flat_map(Op::waiting);
            for id in waiting.chain(frame.leaving.iter().copied()) {
                let slot = &frame.slots[id.index()];
                if slot.is_here && !slot.points_to.is_empty() {
                    self.check_places(state, i, id, "while it is being used");
                }
            }
        }
    }

    /// The locals and cells that a value can be a part of. `None` when it is a new one.
    fn places(&self, e: &Expr) -> Option<Vec<ExprKind>> {
        let either = |ways: Vec<&Expr>| {
            let ways: Option<Vec<_>> = ways.into_iter().map(|e| self.places(e)).collect();
            Some(ways?.concat())
        };
        match &e.kind {
            ExprKind::Local(_) | ExprKind::Cell(_) => Some(vec![e.kind.clone()]),
            ExprKind::Global(_) | ExprKind::Panic(_) => Some(vec![]),
            ExprKind::Field(e, _)
            | ExprKind::Some(e)
            | ExprKind::CheckRefined(_, e)
            | ExprKind::Convert(_, e)
            | ExprKind::Try { value: e, .. }
            | ExprKind::Block(_, Some(e)) => self.places(e),
            ExprKind::Block(_, None) => Some(vec![]),
            ExprKind::Call(f, _, args) => match &self.program.funcs[*f].body {
                FuncBody::Intrinsic(name) if ["list.at", "list.get"].contains(&name.as_str()) => {
                    self.places(&args[0])
                }
                _ => None,
            },
            ExprKind::If(_, a, Some(b)) => either(vec![a, b]),
            ExprKind::Match(_, arms) => either(arms.iter().map(|arm| &arm.body).collect()),
            _ => None,
        }
    }

    fn change(&self, state: &mut State<'p>, root: Root) {
        state.now += 1;
        let now = state.now;
        state.changes.push(root);
        match root {
            Root::Local(frame, id) => {
                let slot = &mut state.frames[frame].slots[id.index()];
                slot.time = now;
                if !state.uses[state.frames[frame].uses].local(id).is_changed {
                    self.say(|| format!("{id:?} changed"));
                }
            }
            Root::Cell(id) => {
                state.cells.insert(id, now);
            }
        }
        self.check_waiting(state);
    }

    /// Whether what changed since `from` is among these changes.
    fn check_changes(&self, state: &State<'p>, from: usize, known: &uses::Changes, what: &str) {
        let frame = state.frames.len() - 1;
        for root in &state.changes[from..] {
            let is_known = match root {
                Root::Local(at, id) => *at != frame || known.local(*id),
                Root::Cell(id) => known.cell(*id),
            };
            if !is_known {
                self.say(|| format!("{what} changed {root:?}, and only {known:?} is known"));
            }
        }
    }
}

fn holds(v: &V, func: FuncId) -> bool {
    match v {
        V::Func(f, captures) => *f == func || captures.iter().any(|v| holds(v, func)),
        V::Parts(vs) | V::Variant(_, vs) | V::List(vs) => vs.iter().any(|v| holds(v, func)),
        V::Some(v) => holds(v, func),
        _ => false,
    }
}

/// Whether values of a type point nowhere.
fn is_number(program: &Program, ty: TyId) -> bool {
    match program.types.get(ty) {
        Ty::Bool | Ty::Char | Ty::Color | Ty::Int(_) | Ty::Float32 | Ty::Float | Ty::Dim(_) => true,
        Ty::Enum(id, _) => (program.enums[*id].cases.iter()).all(|case| case.payload.is_empty()),
        _ => false,
    }
}

/// Whether an operation uses the values of its parts together.
fn is_joint(e: &Expr) -> bool {
    !matches!(
        e.kind,
        ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Block(..)
    )
}

impl<'p> Watcher<'p> for Owners<'p> {
    fn enter(&self, body: Running<'p>) {
        let mut state = self.state.borrow_mut();
        let next = state.uses.len();
        let (comp, index, locals, given, captures, this) = match body {
            Running::Func(id) => {
                let f = &self.program.funcs[id];
                let index = *state.by_func.entry(id).or_insert(next);
                let this = f.inout_self.then_some(LocalId(f.captures));
                let comp = f.owner.map(|(comp, _)| comp);
                (
                    comp,
                    index,
                    f.locals.len(),
                    f.captures + f.params,
                    f.captures,
                    this,
                )
            }
            Running::Code(comp, code) => {
                let index = *state.by_code.entry(code).or_insert(next);
                (comp, index, code.locals.len(), 0, 0, None)
            }
        };
        if index == next {
            let body = match body {
                Running::Func(id) => Body::Func(id),
                Running::Code(comp, code) => Body::Code(comp, code),
            };
            state.uses.push(Uses::of(self.calls, body));
        }
        let mut slots = vec![Slot::default(); locals];
        for slot in &mut slots[..given as usize] {
            slot.is_here = true;
        }
        state.frames.push(Frame {
            comp,
            uses: index,
            slots,
            ops: vec![Op::default()],
            leaving: Vec::new(),
            captures,
            this,
        });
    }

    fn leave(&self, is_stopped: bool) {
        let mut state = self.state.borrow_mut();
        let at = state.frames.len() - 1;
        if let Some(this) = state.frames[at].this.filter(|_| !is_stopped) {
            self.check(&state, at, this, "when the function ends");
        }
        state.frames.pop();
    }

    fn begin(&self, e: &Expr) {
        let mut state = self.state.borrow_mut();
        let changes = state.changes.len();
        let frame = state.frames.last_mut().unwrap();
        frame.ops.push(Op {
            is_joint: is_joint(e),
            before_call: before_call(e),
            changes_before: changes,
            changes_since_part: changes,
            ..Op::default()
        });
    }

    fn end(&self, e: &Expr, value: Option<&V>, locals: &[Option<V>], cells: &[Option<V>]) {
        let mut state = self.state.borrow_mut();
        let at = state.frames.len() - 1;
        if let ExprKind::Local(id) = e.kind {
            self.read(&mut state, id, Some(e), value);
        }
        let op = state.frames[at].ops.pop().unwrap();
        let count = state.changes.len();
        let uses = state.frames[at].uses;
        if count > op.changes_before {
            let known = state.uses[uses].changes(e);
            self.check_changes(
                &state,
                op.changes_before,
                &known,
                "evaluating an expression",
            );
            let is_call = matches!(
                e.kind,
                ExprKind::Call(..) | ExprKind::CallMut(..) | ExprKind::CallValue(..)
            );
            if is_call {
                let known = state.uses[uses].changes_of_call(e);
                self.check_changes(&state, op.changes_since_part, &known, "a call");
            }
        }
        let is_kept = |func| {
            let mut others = locals.iter().chain(cells).flatten().chain(value);
            others.any(|v| holds(v, func))
        };
        for func in &op.guests {
            if !state.kept.contains(func) && is_kept(*func) {
                self.say(|| format!("the function value of {func:?} lives on"));
            }
        }
        let mut guest = None;
        if let ExprKind::Closure(func, _) = &e.kind {
            state.counts[4] += 1;
            if !state.uses[uses].outlives(e) {
                state.counts[5] += 1;
                guest = Some(*func);
            } else {
                state.kept.insert(*func);
            }
        }
        // What the part used before something in it changed is over.
        let mut waiting = op.read.clone();
        waiting.retain(|id| state.broken(at, *id).is_none());
        let mut numbers = match &e.kind {
            _ if is_number(self.program, e.ty) => waiting.clone(),
            ExprKind::Struct(_) | ExprKind::Tuple(_) | ExprKind::Variant(..) => op.numbers,
            _ => Vec::new(),
        };
        numbers.retain(|id| state.broken(at, *id).is_none());
        let parent = state.frames[at].ops.last_mut().unwrap();
        parent.changes_since_part = count;
        parent.guests.extend(guest);
        parent.read.extend(&op.read);
        if parent.is_joint {
            parent.waiting.extend(waiting);
            let is_position = matches!(parent.before_call, Some((1.., _)));
            if !is_position {
                parent.numbers.extend(numbers);
            }
        }
        match &mut parent.before_call {
            Some((positions @ 1.., _)) => *positions -= 1,
            Some((_, args @ 1..)) => *args -= 1,
            _ => {}
        }
    }

    fn begin_stmt(&self, s: &Stmt) {
        let mut state = self.state.borrow_mut();
        let changes = state.changes.len();
        let is_joint = matches!(
            s.kind,
            StmtKind::Assign(..)
                | StmtKind::AssignOp(..)
                | StmtKind::Return(_)
                | StmtKind::For { .. }
        );
        let frame = state.frames.last_mut().unwrap();
        frame.ops.push(Op {
            is_joint,
            changes_before: changes,
            changes_since_part: changes,
            ..Op::default()
        });
    }

    fn end_stmt(&self, s: &Stmt) {
        let mut state = self.state.borrow_mut();
        let frame = state.frames.last_mut().unwrap();
        let op = frame.ops.pop().unwrap();
        if matches!(s.kind, StmtKind::Return(_)) {
            frame.leaving.clone_from(&op.read);
        }
        let parent = frame.ops.last_mut().unwrap();
        parent.read.extend(&op.read);
    }

    fn set(&self, names: &[LocalId], from: Option<&Expr>) {
        let mut state = self.state.borrow_mut();
        let at = state.frames.len() - 1;
        let places = from.and_then(|e| self.places(e));
        state.now += 1;
        // The rounds of a loop don't wait for each other.
        if let Some(op) = state.frames[at].ops.last_mut() {
            op.is_joint = false;
            if from.is_none() {
                // Of a range, only its two numbers are left.
                op.waiting.clear();
                op.numbers.clear();
            }
        }
        for id in names {
            let borrows = state.uses[state.frames[at].uses].local(*id).borrows;
            state.counts[2] += 1;
            state.counts[3] += usize::from(borrows);
            let mut slot = Slot {
                is_here: true,
                is_gone: false,
                is_done: false,
                points_to: Vec::new(),
                time: state.now,
            };
            if borrows {
                for place in places.iter().flatten() {
                    match place {
                        ExprKind::Local(from) => {
                            // Its value stays there when somebody borrows from it, also after its last use.
                            let root = &mut state.frames[at].slots[from.index()];
                            root.is_gone = false;
                            slot.points_to.push((Root::Local(at, *from), root.time));
                            slot.points_to.extend(root.points_to.iter().copied());
                        }
                        ExprKind::Cell(cell) => {
                            let time = state.cells.get(cell).copied().unwrap_or(0);
                            slot.points_to.push((Root::Cell(*cell), time));
                            // Computed cells follow the others.
                            let comp = state.frames[at].comp.expect("an instance");
                            for time in self.behind(&state, comp, *cell) {
                                slot.points_to.push(time);
                            }
                        }
                        _ => {}
                    }
                }
            }
            state.frames[at].slots[id.index()] = slot;
        }
    }

    fn read_place(&self, place: &Place) {
        if let PlaceRoot::Local(id) = place.root {
            self.read(&mut self.state.borrow_mut(), id, None, None);
        }
    }

    fn changed(&self, place: &Place) {
        let mut state = self.state.borrow_mut();
        let at = state.frames.len() - 1;
        match place.root {
            PlaceRoot::Local(id) => {
                if place.path.is_empty() {
                    let slot = &mut state.frames[at].slots[id.index()];
                    (slot.is_here, slot.is_gone, slot.is_done) = (true, false, false);
                } else {
                    self.check(&state, at, id, "when a part of it changes");
                }
                self.change(&mut state, Root::Local(at, id));
            }
            PlaceRoot::Cell(id) => self.change(&mut state, Root::Cell(id)),
        }
    }
}

impl<'p> Owners<'p> {
    /// The states that a computed cell follows.
    fn behind(&self, state: &State<'p>, comp: CompId, cell: CellId) -> Vec<(Root, u64)> {
        let deps = match &self.program.comps[comp].cells[cell].kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(&code.deps),
            _ => None,
        };
        let cells = deps
            .into_iter()
            .flat_map(|deps| deps.iter())
            .map(|i| CellId(i as u32));
        cells
            .map(|id| (Root::Cell(id), state.cells.get(&id).copied().unwrap_or(0)))
            .collect()
    }
}
