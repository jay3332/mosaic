//! What is known about a whole program: the results of functions, and everything that is ever stored in fields, cells and
//! parameters.
//!
//! Three steps. First every function on its own, those that are called before those that call them, with nothing known about what
//! others store: that gives results, and most answers. Then, for fields, cells and parameters that only this program writes,
//! everything that is stored in them, starting with nothing and going over the bodies that read them again until nothing new
//! comes. When that took a jump to the ends of a type, what is stored given all that is often less, and just as true. Last,
//! those bodies once more that read one of them.

use mosaic_base::{Idx, IndexVec};

use super::eval::{Walker, Ways};
use super::facts::State;
use super::record::Record;
use super::scan::{self, Scan};
use super::value::{Loose, Types, Val};
use crate::{
    BinaryOp, CellId, Code, CompId, EnumId, Expr, FuncBody, FuncId, Local, LocalId, Program,
    StructId, TyId,
};

/// A place in a program that holds values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Slot {
    /// A field of a struct, in all of its values.
    Field(StructId, u32),
    /// Something in a case of an enum.
    Payload(EnumId, u32, u32),
    Cell(CompId, CellId),
    /// A capture or parameter.
    Local(FuncId, u32),
}

/// What an intrinsic does, for those that something is known about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lib {
    /// Not an intrinsic.
    None,
    /// One that nothing is known about.
    Other,
    At,
    Get,
    Count,
    /// Gives as many items.
    SameCount,
    /// Gives as many or fewer.
    NotMore,
    Slice,
    Concat,
    Filled,
    Push,
    Insert,
    Remove,
    AddKey,
    RemoveKey,
    IndexOf,
    /// A number between these.
    Within(i32, i32),
    /// Another integer type, or `none`.
    Narrow,
    /// The nearest number of the type.
    Clamped,
    Wrapping(BinaryOp),
    Saturating(BinaryOp),
    Fixed,
    MapAsync,
    Panic,
}

impl Lib {
    fn of(name: &str) -> Self {
        match crate::intrinsics::normalized(name).as_str() {
            "list.at" => Self::At,
            "list.get" => Self::Get,
            "list.count" | "set.count" | "map.count" | "string.count" => Self::Count,
            "map.keys" | "map.values" | "set.to_list" | "string.chars" | "string.from_chars" => {
                Self::SameCount
            }
            "string.graphemes" | "string.trim" | "set.from" => Self::NotMore,
            "list.slice" | "string.slice" => Self::Slice,
            "list.concat" => Self::Concat,
            "list.filled" => Self::Filled,
            "list.push" => Self::Push,
            "list.insert" => Self::Insert,
            "list.remove" => Self::Remove,
            "set.insert" => Self::AddKey,
            "set.remove" | "map.remove" => Self::RemoveKey,
            "string.index_of" => Self::IndexOf,
            "char.code" => Self::Within(0, 0x10_FFFF),
            "color.red" | "color.green" | "color.blue" | "color.alpha" => Self::Within(0, 255),
            "int.from" | "int8.from" | "int16.from" | "int64.from" | "uint8.from"
            | "uint16.from" | "uint32.from" | "uint64.from" | "int64.to_int"
            | "uint64.to_int64" => Self::Narrow,
            "uint8.clamped" => Self::Clamped,
            "wrapping_add" => Self::Wrapping(BinaryOp::Add),
            "wrapping_sub" => Self::Wrapping(BinaryOp::Sub),
            "wrapping_mul" => Self::Wrapping(BinaryOp::Mul),
            "saturating_add" => Self::Saturating(BinaryOp::Add),
            "saturating_sub" => Self::Saturating(BinaryOp::Sub),
            "float.fixed" => Self::Fixed,
            "list.map_async" => Self::MapAsync,
            "panic" => Self::Panic,
            _ => Self::Other,
        }
    }
}

/// Bodies that are larger than this aren't looked into where they are called.
pub(super) const SMALL: u32 = 60;

/// Of a body that is never looked into.
const TOO_LARGE: u32 = u32::MAX;

/// After readers of a place had to look at more values this often, it goes straight to the ends of the type.
const PATIENCE: u8 = 8;

/// After this often, any value can be in it.
const MOST_CHANGES: u8 = 16;

/// Which of the steps it is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Alone,
    Storing,
    Shrinking,
    Last,
}

/// Where the slots of everything start in one list.
struct Layout {
    structs: Vec<u32>,
    /// For each enum, for each case.
    enums: Vec<Vec<u32>>,
    comps: Vec<u32>,
    funcs: Vec<u32>,
    count: usize,
}

impl Layout {
    fn new(program: &Program) -> Self {
        let mut count = 0;
        let mut take = |n: usize| {
            let first = count;
            count += n as u32;
            first
        };
        let structs = program
            .structs
            .iter()
            .map(|s| take(s.fields.len()))
            .collect();
        let cases = |e: &crate::Enum, take: &mut dyn FnMut(usize) -> u32| {
            e.cases.iter().map(|c| take(c.payload.len())).collect()
        };
        let enums = program.enums.iter().map(|e| cases(e, &mut take)).collect();
        let comps = program.comps.iter().map(|c| take(c.cells.len())).collect();
        let params = |f: &crate::Func| (f.captures + f.params) as usize;
        let funcs = program.funcs.iter().map(|f| take(params(f))).collect();
        Self {
            structs,
            enums,
            comps,
            funcs,
            count: count as usize,
        }
    }

    fn at(&self, slot: Slot) -> usize {
        let at = match slot {
            Slot::Field(id, i) => self.structs[id.index()] + i,
            Slot::Payload(id, case, i) => self.enums[id.index()][case as usize] + i,
            Slot::Cell(comp, cell) => self.comps[comp.index()] + cell.0,
            Slot::Local(func, i) => self.funcs[func.index()] + i,
        };
        at as usize
    }
}

/// What is known about a whole program so far.
pub(super) struct Whole {
    /// By function.
    pub libs: Vec<Lib>,
    /// How much a function is to look into, by function.
    pub sizes: Vec<u32>,
    pub globals: Vec<Loose>,
    /// How much code it is, by component and cell.
    cell_sizes: Vec<Vec<u32>>,
    layout: Layout,
    step: Step,
    /// What the program stores, by slot; [`Loose::Any`] for those that others can write.
    values: Vec<Loose>,
    /// What is stored when `values` is what can be read. For [`Step::Shrinking`].
    stored: Vec<Loose>,
    /// How often there was more than what a body had read, by slot.
    changes: Vec<u8>,
    has_jumped: bool,
    /// Bodies that read it, by slot.
    readers: Vec<Vec<u32>>,
    results: Vec<Loose>,
    /// What functions leave in the argument that they change.
    these: Vec<Loose>,
    /// The body being looked at.
    body: u32,
    /// Whether it reads or stores something that is followed.
    is_reading: bool,
    is_storing: bool,
    /// Bodies to look at again.
    again: Vec<u32>,
}

impl Whole {
    pub fn new(program: &Program, types: &Types<'_>) -> Self {
        let layout = Layout::new(program);
        let lib = |f: &crate::Func| match &f.body {
            FuncBody::Expr(_) => Lib::None,
            FuncBody::Intrinsic(name) => Lib::of(name.as_str()),
            FuncBody::Extern(..) | FuncBody::Kernel(_) | FuncBody::None => Lib::Other,
        };
        let mut values = vec![Loose::Never; layout.count];
        let scan = Scan::of(program);
        let types_open = scan.open_types();
        let mut open = |slot: Slot, ty: TyId, is_open: bool| {
            if is_open || !types.is_followed(ty) {
                values[layout.at(slot)] = Loose::Any;
            }
        };
        for (id, s) in program.structs.iter_enumerated() {
            for (i, field) in s.fields.iter().enumerate() {
                open(
                    Slot::Field(id, i as u32),
                    field.ty,
                    types_open.structs[id.index()],
                );
            }
        }
        for (id, e) in program.enums.iter_enumerated() {
            for (case, c) in e.cases.iter().enumerate() {
                for (i, (_, ty)) in c.payload.iter().enumerate() {
                    let slot = Slot::Payload(id, case as u32, i as u32);
                    open(slot, *ty, types_open.enums[id.index()]);
                }
            }
        }
        for (id, comp) in program.comps.iter_enumerated() {
            for (cell, decl) in comp.cells.iter_enumerated() {
                open(Slot::Cell(id, cell), decl.ty, scan.is_open_cell(id, cell));
            }
        }
        for (id, f) in program.funcs.iter_enumerated() {
            for (i, local) in f
                .locals
                .iter()
                .take((f.captures + f.params) as usize)
                .enumerate()
            {
                let is_open = if i < f.captures as usize {
                    scan.open_captures[id.index()]
                } else {
                    scan.open_funcs[id.index()]
                };
                open(Slot::Local(id, i as u32), local.ty, is_open);
            }
        }
        let size = |code: &Code| scan::size(&code.expr);
        let cell_sizes = program.comps.iter().map(|comp| {
            let sizes = comp.cells.iter().map(|cell| match &cell.kind {
                crate::CellKind::Computed(code) | crate::CellKind::Let(code) => size(code),
                _ => TOO_LARGE,
            });
            sizes.collect()
        });
        Self {
            libs: program.funcs.iter().map(lib).collect(),
            sizes: vec![TOO_LARGE; program.funcs.len()],
            globals: vec![Loose::Any; program.globals.len()],
            cell_sizes: cell_sizes.collect(),
            step: Step::Alone,
            stored: Vec::new(),
            changes: vec![0; layout.count],
            has_jumped: false,
            readers: vec![Vec::new(); layout.count],
            layout,
            values,
            results: vec![Loose::Any; program.funcs.len()],
            these: vec![Loose::Any; program.funcs.len()],
            body: 0,
            is_reading: false,
            is_storing: false,
            again: Vec::new(),
        }
    }

    /// What is known about everything that is stored somewhere.
    pub fn read(&mut self, slot: Slot) -> Loose {
        let at = self.layout.at(slot);
        if self.values[at] == Loose::Any {
            return Loose::Any;
        }
        match self.step {
            Step::Alone => {
                self.is_reading = true;
                Loose::Any
            }
            Step::Storing => {
                let readers = &mut self.readers[at];
                if readers.last() != Some(&self.body) && !readers.contains(&self.body) {
                    readers.push(self.body);
                }
                self.values[at].clone()
            }
            Step::Shrinking => self.values[at].clone(),
            // Nothing is ever stored there, so this isn't reached in any run.
            Step::Last if self.values[at] == Loose::Never => Loose::Any,
            Step::Last => self.values[at].clone(),
        }
    }

    /// Whether what is stored there makes a difference now.
    pub fn wants(&mut self, slot: Slot) -> bool {
        let is_open = self.values[self.layout.at(slot)] == Loose::Any;
        self.is_storing |= !is_open;
        !is_open && matches!(self.step, Step::Storing | Step::Shrinking)
    }

    pub fn write(&mut self, slot: Slot, value: &Loose) {
        let at = self.layout.at(slot);
        if self.step == Step::Shrinking {
            if !State::is_within(value, &self.stored[at]) {
                self.stored[at] = self.stored[at].or(value);
            }
            return;
        }
        if State::is_within(value, &self.values[at]) {
            return;
        }
        let new = self.values[at].or(value);
        if self.readers[at].is_empty() {
            // Nobody has to look at it again.
            self.values[at] = new;
            return;
        }
        let changes = &mut self.changes[at];
        *changes += 1;
        self.values[at] = if *changes <= PATIENCE {
            new
        } else if *changes <= MOST_CHANGES {
            self.has_jumped = true;
            new.beyond(&self.values[at])
        } else {
            Loose::Any
        };
        self.again.append(&mut self.readers[at]);
    }

    /// Takes what is stored for what can be there, where that is less.
    fn shrink(&mut self) {
        for (value, stored) in self.values.iter_mut().zip(std::mem::take(&mut self.stored)) {
            if *value != Loose::Any && State::is_within(&stored, value) {
                *value = stored;
            }
        }
    }

    pub fn result(&self, func: FuncId) -> Loose {
        self.results[func.index()].clone()
    }

    pub fn this(&self, func: FuncId) -> Loose {
        self.these[func.index()].clone()
    }

    pub fn cell_size(&self, comp: CompId, cell: CellId) -> u32 {
        self.cell_sizes[comp.index()][cell.index()]
    }
}

/// Something with code to go through.
#[derive(Clone, Copy)]
struct Body<'p> {
    comp: Option<CompId>,
    locals: &'p IndexVec<LocalId, Local>,
    expr: &'p Expr,
    /// The function it is, with how many of the locals have values from the start.
    func: Option<(FuncId, u32)>,
    ret: TyId,
    /// Where its value goes.
    slot: Option<Slot>,
}

/// Finds out everything about a program.
pub(super) fn analyze(program: &Program) -> Record<'_> {
    let mut walker = Walker::new(program);
    let mut bodies = Vec::new();
    // Functions first, those that are called before those that call them.
    let groups = scan::groups(program);
    let mut last = Vec::new();
    for group in &groups {
        for func in group {
            let f = &program.funcs[*func];
            if let FuncBody::Expr(expr) = &f.body {
                bodies.push(Body {
                    comp: f.owner.map(|(comp, _)| comp),
                    locals: &f.locals,
                    expr,
                    func: Some((*func, f.captures + f.params)),
                    ret: f.ret,
                    slot: None,
                });
            }
        }
        last.push(bodies.len());
    }
    let funcs = bodies.len();
    for global in &program.globals {
        bodies.push(Body {
            comp: None,
            locals: &global.value.locals,
            expr: &global.value.expr,
            func: None,
            ret: global.ty,
            slot: None,
        });
    }
    super::views::each_code(program, &mut |comp, code, slot| {
        bodies.push(Body {
            comp,
            locals: &code.locals,
            expr: &code.expr,
            func: None,
            ret: code.expr.ty,
            slot,
        });
    });

    for i in 0..program.globals.len() {
        let (value, _) = walker.go(funcs + i, bodies[funcs + i], true);
        walker.whole.globals[i] = value;
    }
    walker.learn_refinements();

    // On their own.
    let mut is_reading = vec![false; bodies.len()];
    let mut is_storing = vec![false; bodies.len()];
    let mut first = 0;
    for (group, end) in groups.iter().zip(last) {
        let members = first..end;
        first = end;
        let is_recursive = scan::is_recursive(program, group);
        if is_recursive {
            walker.fix(&bodies, members.clone());
        }
        for i in members {
            let (value, this) = walker.go(i, bodies[i], true);
            let Some((func, _)) = bodies[i].func else {
                continue;
            };
            if !is_recursive {
                walker.set_result(func, value, this);
                let f = &program.funcs[func];
                let size = scan::size(bodies[i].expr);
                if size <= SMALL && !f.is_async {
                    walker.whole.sizes[func.index()] = size;
                }
            }
            (is_reading[i], is_storing[i]) = (walker.whole.is_reading, walker.whole.is_storing);
        }
    }
    for i in funcs..bodies.len() {
        walker.go(i, bodies[i], true);
        (is_reading[i], is_storing[i]) = (walker.whole.is_reading, walker.whole.is_storing);
    }

    // What they store.
    walker.whole.step = Step::Storing;
    let mut waiting: Vec<bool> = is_storing.clone();
    // Taken from the end: first the codes, then functions before what they call.
    let mut next: Vec<u32> = (0..bodies.len() as u32).collect();
    next.retain(|i| waiting[*i as usize]);
    while let Some(i) = next.pop() {
        let i = i as usize;
        waiting[i] = false;
        walker.go(i, bodies[i], false);
        for reader in std::mem::take(&mut walker.whole.again) {
            if is_storing[reader as usize]
                && !std::mem::replace(&mut waiting[reader as usize], true)
            {
                next.push(reader);
            }
        }
    }

    if walker.whole.has_jumped {
        walker.whole.step = Step::Shrinking;
        walker.whole.stored = vec![Loose::Never; walker.whole.values.len()];
        for i in (0..bodies.len()).filter(|i| is_storing[*i]) {
            walker.go(i, bodies[i], false);
        }
        walker.whole.shrink();
    }

    // With all of that.
    walker.whole.step = Step::Last;
    for i in (0..bodies.len()).filter(|i| is_reading[*i]) {
        let (value, this) = walker.go(i, bodies[i], true);
        if let Some((func, _)) = bodies[i].func {
            walker.set_result(func, value, this);
        }
    }
    walker.record
}

impl<'p> Walker<'p> {
    /// Goes through one body from its start. Gives what is known about its value, and about what it leaves in what it changes
    /// in place.
    fn go(&mut self, at: usize, body: Body<'p>, is_recording: bool) -> (Loose, Loose) {
        self.whole.body = at as u32;
        (self.whole.is_reading, self.whole.is_storing) = (false, false);
        self.budget = 1000;
        self.comp = body.comp;
        self.state.clear();
        self.frames.clear();
        self.is_recording = is_recording;
        let cells = body
            .comp
            .map_or(0, |comp| self.program().comps[comp].cells.len()) as u32;
        self.state.vars.resize(cells as usize, Val::Any);
        let frame = self.new_frame(body.locals, body.ret, true);
        self.state.vars.resize(frame.end as usize, Val::Any);
        self.frames.push(frame);
        let mut this = None;
        if let Some((func, given)) = body.func {
            for i in 0..given {
                let value = self.whole.read(Slot::Local(func, i));
                if value == Loose::Never {
                    return (Loose::Never, Loose::Never);
                }
                let ty = body.locals[LocalId(i)].ty;
                let value = self.firm(&value, ty);
                self.state.set(cells + i, value);
            }
            let f = &self.program().funcs[func];
            this = f.inout_self.then_some(cells + f.captures);
        }
        let start = self.state.mark();
        self.frame().start = start;
        let mut list = self.whole_ways(body.expr, body.ret);
        if let Some(var) = this {
            for (delta, value) in &mut list {
                let now = delta.vars.iter().find(|(v, _)| *v == var);
                let this = now.map_or(&self.state.vars[var as usize], |(_, now)| now);
                *value = Val::Parts([value.clone(), this.clone()].into());
            }
        }
        let ways = Ways {
            list,
            parted: start.symbols,
        };
        let value = self.settle(ways);
        if let Some(slot) = body.slot {
            self.write_slot(slot, &value);
        }
        if is_recording {
            self.record.finish();
        }
        if !self.state.is_reached {
            return (Loose::Never, Loose::Never);
        }
        match (&value, this) {
            (Val::Parts(parts), Some(_)) => {
                let closed = |value: &Val| self.state.loosen(value).closed(3);
                (closed(&parts[0]), closed(&parts[1]))
            }
            _ => (self.state.loosen(&value).closed(3), Loose::Any),
        }
    }

    fn set_result(&mut self, func: FuncId, value: Loose, this: Loose) {
        self.whole.results[func.index()] = value;
        self.whole.these[func.index()] = this;
    }

    /// Results of functions that call each other: from none, until they stay as they are.
    fn fix(&mut self, bodies: &[Body<'p>], members: std::ops::Range<usize>) {
        const ROUNDS: u32 = 8;
        let funcs: Vec<(usize, FuncId)> = members
            .filter_map(|i| Some((i, bodies[i].func?.0)))
            .collect();
        for (_, func) in &funcs {
            self.set_result(*func, Loose::Never, Loose::Never);
        }
        for round in 1..=ROUNDS {
            let mut is_done = true;
            for (i, func) in &funcs {
                let (value, this) = self.go(*i, bodies[*i], false);
                let mut grow = |old: &Loose, new: Loose| {
                    if State::is_within(&new, old) {
                        return old.clone();
                    }
                    is_done = false;
                    let all = old.or(&new);
                    if round > 2 { all.beyond(old) } else { all }
                };
                let value = grow(&self.whole.results[func.index()], value);
                let this = grow(&self.whole.these[func.index()], this);
                self.set_result(*func, value, this);
            }
            if !is_done {
                continue;
            }
            // What they give when the others give that is just as true, and often less.
            for (i, func) in &funcs {
                let (value, this) = self.go(*i, bodies[*i], false);
                let less = |new: Loose, old: &Loose| {
                    if State::is_within(&new, old) {
                        new
                    } else {
                        old.clone()
                    }
                };
                let value = less(value, &self.whole.results[func.index()]);
                let this = less(this, &self.whole.these[func.index()]);
                self.set_result(*func, value, this);
            }
            return;
        }
        for (_, func) in &funcs {
            self.set_result(*func, Loose::Any, Loose::Any);
        }
    }

    /// What refinement types say about their values.
    fn learn_refinements(&mut self) {
        // Twice, for those that stand on others.
        for _ in 0..2 {
            for (id, refined) in self.program().refined.iter_enumerated() {
                let condition = &self.program().funcs[refined.condition];
                let FuncBody::Expr(body) = &condition.body else {
                    continue;
                };
                self.state.clear();
                self.frames.clear();
                self.comp = None;
                self.is_recording = false;
                self.budget = 1000;
                self.whole.step = Step::Alone;
                let value = self.unknown(refined.base);
                let start = self.state.mark();
                let ways = self.look_into(refined.condition, body, vec![value.clone()], false);
                let list = ways.list.into_iter();
                let list = list.filter(|(_, truth)| *truth != Val::Truth(false));
                let holds = Ways {
                    list: list.map(|(delta, _)| (delta, value.clone())).collect(),
                    parted: start.symbols,
                };
                let value = self.settle(holds);
                if self.state.is_reached {
                    self.types.refined[id.index()] = self.state.loosen(&value).closed(3);
                }
            }
        }
    }
}
