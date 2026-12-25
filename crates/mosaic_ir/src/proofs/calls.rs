//! Calls: of functions that are looked into, of others, and of what backends implement.

use std::rc::Rc;

use super::eval::{Frame, MOST_WAYS, Walker, Ways};
use super::facts::{Delta, INF, Lin};
use super::value::{Loose, MOST_ITEMS, Shape, Val};
use super::whole::{Lib, Slot};
use crate::{
    Code, Expr, ExprKind, FuncBody, FuncId, Local, LocalId, Place, RefinedId, ServiceId, Ty, TyId,
    stops::can_stop,
};
use mosaic_base::{Idx, IndexVec};

impl<'p> Walker<'p> {
    /// A call, by the ways through the function when it can be looked into.
    pub fn call(&mut self, e: &'p Expr, func: FuncId, args: &'p [Expr]) -> Ways {
        let values = self.eval_all(args);
        if !self.state.is_reached {
            return Ways::default();
        }
        let f = &self.program().funcs[func];
        let has_instance = args.len() > f.params as usize;
        let given = if has_instance {
            &values[1..]
        } else {
            &values[..]
        };
        self.give(func, given);
        if f.is_async || has_instance {
            if !f.is_pure {
                self.forget_cells();
            }
            return self.one_way(e.ty, Val::Any);
        }
        let acts = args.iter().any(|a| self.may_act(a));
        match self.whole.libs[func.index()] {
            Lib::None => self.run(func, values, e.ty, acts),
            lib => {
                let ways = self.library(e, lib, args, &values);
                if !f.is_pure || acts {
                    self.forget_cells();
                }
                ways
            }
        }
    }

    /// The value, or whatever its type can be.
    fn one_way(&mut self, ty: TyId, value: Val) -> Ways {
        let value = match value {
            Val::Any => self.unknown(ty),
            value => value,
        };
        if self.state.is_reached {
            Ways::one(value)
        } else {
            Ways::default()
        }
    }

    /// Remembers arguments as values that a function gets.
    fn give(&mut self, func: FuncId, values: &[Val]) {
        let first = self.program().funcs[func].captures;
        for (i, value) in values.iter().enumerate() {
            self.write_slot(Slot::Local(func, first + i as u32), value);
        }
    }

    /// Runs a function written in Mosaic, or what is known about its result.
    fn run(&mut self, func: FuncId, values: Vec<Val>, ty: TyId, acts: bool) -> Ways {
        if let Some(body) = self.body_to_look_into(func) {
            return self.look_into(func, body, values, acts);
        }
        let f = &self.program().funcs[func];
        if !f.is_pure || acts {
            self.forget_cells();
        }
        let result = self.whole.result(func);
        if result == Loose::Never {
            self.state.is_reached = false;
            return Ways::default();
        }
        let result = self.firm(&result, ty);
        if f.inout_self {
            let this = self.whole.this(func);
            let this = self.firm(&this, f.locals[LocalId(f.captures)].ty);
            return self.one_way(ty, Val::Parts([result, this].into()));
        }
        self.one_way(ty, result)
    }

    fn body_to_look_into(&mut self, func: FuncId) -> Option<&'p Expr> {
        let f = &self.program().funcs[func];
        let size = self.whole.sizes[func.index()];
        let FuncBody::Expr(body) = &f.body else {
            return None;
        };
        let owner = f.owner.map(|(comp, _)| comp);
        let is_here = owner.is_none() || owner == self.comp;
        if !is_here || !self.has_room(size) {
            return None;
        }
        self.budget -= size;
        Some(body)
    }

    /// Goes through a function with these arguments. When it changes the first one in place, what that is in the end comes with
    /// the result.
    pub fn look_into(
        &mut self,
        func: FuncId,
        body: &'p Expr,
        values: Vec<Val>,
        lambdas_act: bool,
    ) -> Ways {
        let f = &self.program().funcs[func];
        let this = f.inout_self.then_some(f.captures);
        let frame = self.new_frame(&f.locals, f.ret, lambdas_act);
        self.inside(frame, f.captures, values, body, this)
    }

    pub fn new_frame(
        &self,
        locals: &'p IndexVec<LocalId, Local>,
        ret: TyId,
        lambdas_act: bool,
    ) -> Frame<'p> {
        let base = self.state.vars.len() as u32;
        Frame {
            base,
            end: base + locals.len() as u32,
            locals,
            ret,
            start: self.state.mark(),
            returns: Vec::new(),
            loops: Vec::new(),
            defers: Vec::new(),
            lambdas_act,
        }
    }

    /// Whether calling this value, or a function value in it, can change cells.
    pub fn may_act(&self, e: &Expr) -> bool {
        if self.types.acts(e.ty) {
            return true;
        }
        if !matches!(self.program().types.get(e.ty), Ty::Func { .. }) {
            return false;
        }
        match &e.kind {
            ExprKind::Closure(func, captures) => {
                !self.program().funcs[*func].is_pure || captures.iter().any(|c| self.may_act(c))
            }
            // Only a lambda can break the promise of its type, and only on its way through parameters.
            ExprKind::Cell(_)
            | ExprKind::Field(..)
            | ExprKind::Global(_)
            | ExprKind::Call(..)
            | ExprKind::ViewBlock(_) => false,
            _ => self.frames.last().is_none_or(|frame| frame.lambdas_act),
        }
    }

    /// Goes through the code of a cell that is computed.
    pub fn look_into_code(&mut self, code: &'p Code) -> Val {
        let frame = self.new_frame(&code.locals, code.expr.ty, false);
        let ways = self.inside(frame, 0, Vec::new(), &code.expr, None);
        self.settle(ways)
    }

    /// Goes through a body with locals of its own. Nothing is recorded about it, since that is done for all calls at once.
    fn inside(
        &mut self,
        frame: Frame<'p>,
        first: u32,
        values: Vec<Val>,
        body: &'p Expr,
        this: Option<u32>,
    ) -> Ways {
        let (base, ret, start) = (frame.base, frame.ret, frame.start);
        self.state.vars.resize(frame.end as usize, Val::Any);
        for (i, value) in values.into_iter().enumerate() {
            self.state.vars[(base + first) as usize + i] = value;
        }
        self.frames.push(frame);
        let was_recording = std::mem::replace(&mut self.is_recording, false);
        let mut list = self.whole_ways(body, ret);
        self.is_recording = was_recording;
        if let Some(this) = this {
            let var = base + this;
            for (delta, value) in &mut list {
                let now = delta.vars.iter().find(|(v, _)| *v == var);
                let this = now.map_or(&self.state.vars[var as usize], |(_, now)| now);
                *value = Val::Parts([value.clone(), this.clone()].into());
            }
        }
        for (delta, _) in &mut list {
            delta.vars.retain(|(var, _)| *var < base);
        }
        self.frames.pop();
        self.state.vars.truncate(base as usize);
        let ways = Ways {
            list,
            parted: start.symbols,
        };
        if ways.list.len() > MOST_WAYS {
            let parted = ways.parted;
            return Ways {
                list: self.combine(ways).into_iter().collect(),
                parted,
            };
        }
        ways
    }

    /// Every way through a body from where its frame starts, and goes back there.
    pub fn whole_ways(&mut self, body: &'p Expr, ty: TyId) -> Vec<super::eval::Outcome> {
        let mut list = Vec::new();
        self.branch(&Delta::default(), Some(body), ty, &mut list);
        list.append(&mut self.frame().returns);
        list
    }

    /// `place.func(args)` for a function that changes the place.
    pub fn call_mut(
        &mut self,
        e: &'p Expr,
        func: FuncId,
        place: &'p Place,
        args: &'p [Expr],
    ) -> Ways {
        let at = self.positions(place);
        let mut values = self.eval_all(args);
        if !self.state.is_reached {
            return Ways::default();
        }
        let old = self.follow(place, &at);
        if !self.state.is_reached {
            return Ways::default();
        }
        values.insert(0, old);
        self.give(func, &values);
        let acts = args.iter().any(|a| self.may_act(a));
        let mut ways = match self.whole.libs[func.index()] {
            Lib::None => self.run(func, values, e.ty, acts),
            lib => {
                let ways = self.library_mut(e, lib, args, &values, place.ty);
                if !self.program().funcs[func].is_pure || acts {
                    self.forget_cells();
                }
                ways
            }
        };
        let mark = self.state.mark();
        let mut list = Vec::new();
        for (delta, value) in ways.list {
            self.state.apply(&delta);
            let (result, this) = match value {
                Val::Parts(parts) if parts.len() == 2 => (parts[0].clone(), parts[1].clone()),
                _ => (Val::Any, Val::Any),
            };
            let known = |walker: &mut Self, value: Val, ty| match value {
                Val::Any => walker.unknown(ty),
                value => value,
            };
            let this = known(self, this, place.ty);
            self.write(place, &at, this);
            let result = known(self, result, e.ty);
            if self.state.is_reached {
                list.push((self.state.since(mark), result));
            }
            self.state.undo(mark);
            self.state.is_reached = true;
        }
        self.state.is_reached = !list.is_empty();
        ways.list = list;
        ways
    }

    pub fn call_service(
        &mut self,
        e: &'p Expr,
        _service: ServiceId,
        _method: u32,
        args: &'p [Expr],
    ) -> Val {
        self.eval_all(args);
        // It can lead back here, by an event or something watched.
        self.forget_cells();
        if self.state.is_reached {
            self.unknown(e.ty)
        } else {
            Val::Any
        }
    }

    /// `value?`
    pub fn try_value(&mut self, e: &'p Expr, value: &'p Expr) -> Val {
        let ways = self.ways(value);
        self.note_ways(value, &ways);
        let parted = ways.parted;
        let good = usize::from(matches!(self.types.shape(value.ty), Shape::Optional(_)));
        let ret = self.frame().ret;
        let mark = self.state.mark();
        let mut list = Vec::new();
        for (delta, known) in ways.list {
            self.state.apply(&delta);
            let (yes, no) = self.test_case(&known, value.ty, good, &[]);
            if let Some((_, known)) = yes {
                let inner = self.state.mark();
                self.narrow(value, &known);
                let part = match &known {
                    Val::Cases(cases) => cases[good].as_ref().and_then(|parts| parts.first()),
                    _ => None,
                };
                let part = part.cloned().unwrap_or(Loose::Any);
                let part = self.firm(&part, e.ty);
                if self.state.is_reached {
                    list.push((self.state.since(mark), part));
                }
                self.state.undo(inner);
                self.state.is_reached = true;
            }
            if no.is_some() {
                let value = match self.types.shape(ret) {
                    Shape::Optional(_) => self.one_case(ret, 0, &[]),
                    _ => Val::Any,
                };
                self.leave(Ways::one(value));
            }
            self.state.undo(mark);
            self.state.is_reached = true;
        }
        self.settle(Ways { list, parted })
    }

    /// The result of a task, with what it was started with evaluated here.
    pub fn await_task(&mut self, task: &'p Expr) -> Val {
        match &task.kind {
            ExprKind::Tuple(parts) => {
                self.see(task);
                Val::Parts(parts.iter().map(|part| self.await_task(part)).collect())
            }
            ExprKind::Call(func, _, args)
                if args.len() == self.program().funcs[*func].params as usize =>
            {
                self.see(task);
                let values = self.eval_all(args);
                if !self.state.is_reached {
                    return Val::Any;
                }
                self.give(*func, &values);
                match self.whole.libs[func.index()] {
                    // One result for each item.
                    Lib::MapAsync => {
                        let (count, _) = self.count_of(&values[0]);
                        self.items(count)
                    }
                    Lib::None => {
                        let result = self.whole.result(*func);
                        self.state.is_reached &= result != Loose::Never;
                        self.firm(&result, self.program().funcs[*func].ret)
                    }
                    _ => Val::Any,
                }
            }
            _ => {
                self.eval(task);
                Val::Any
            }
        }
    }

    /// Whether a value is one of a refinement type: `none`, or the value.
    pub fn check_refined(&mut self, e: &'p Expr, id: RefinedId, value: &'p Expr) -> Ways {
        let known = self.eval(value);
        if !self.state.is_reached {
            return Ways::default();
        }
        let holds = self.refine(id, &known);
        let mark = self.state.mark();
        let mut list = Vec::new();
        // Where the condition stops, there is no value, and nothing of what it would have shown is certain.
        let condition = self.program().refined[id].condition;
        if can_stop(self.program(), condition, &|_| false) {
            list.push((Delta::default(), self.one_case(e.ty, 0, &[])));
        }
        for (delta, truth) in holds.list {
            for is_some in [false, true] {
                if truth == Val::Truth(!is_some) {
                    continue;
                }
                self.state.apply(&delta);
                let value = if is_some {
                    self.one_case(e.ty, 1, std::slice::from_ref(&known))
                } else {
                    self.one_case(e.ty, 0, &[])
                };
                list.push((self.state.since(mark), value));
                self.state.undo(mark);
            }
        }
        Ways {
            list,
            parted: holds.parted,
        }
    }

    /// The ways through the condition of a refinement type.
    pub fn refine(&mut self, id: RefinedId, value: &Val) -> Ways {
        let condition = self.program().refined[id].condition;
        match self.body_to_look_into(condition) {
            Some(body) => self.look_into(condition, body, vec![value.clone()], false),
            None => Ways::one(Val::Any),
        }
    }

    // What backends implement

    fn library(&mut self, e: &'p Expr, lib: Lib, args: &'p [Expr], values: &[Val]) -> Ways {
        let ty = e.ty;
        let value = match lib {
            Lib::At => {
                let (count, item) = self.count_of(&values[0]);
                let x = self.number(&values[1], args[1].ty);
                let is_safe = self.state.lo(x) >= 0 && self.state.gap(x, count) < 0;
                self.note_safe(e, is_safe);
                self.state.assume_within(x, 0, INF);
                self.state.assume_le(x, count, -1);
                self.firm(&item, ty)
            }
            Lib::Get => return self.get(args, values, ty),
            Lib::Count | Lib::SameCount => {
                let (count, item) = self.count_of(&values[0]);
                match self.types.shape(ty) {
                    Shape::Int(..) => Val::Num(count),
                    // The items of a set are those of the list; the characters of a string aren't followed.
                    _ if lib == Lib::SameCount => Val::Items { count, item },
                    _ => Val::Any,
                }
            }
            Lib::NotMore => {
                let (count, item) = self.count_of(&values[0]);
                let (lo, hi) = (self.state.lo(count), self.state.hi(count));
                let new = self
                    .state
                    .fresh(if lo > 0 && item_stays(e, args) { 1 } else { 0 }, hi);
                self.state.assume_le(new, count, 0);
                Val::Items { count: new, item }
            }
            Lib::Slice => {
                let (count, item) = self.count_of(&values[0]);
                let from = self.number(&values[1], args[1].ty);
                let to = self.number(&values[2], args[2].ty);
                let count = self.slice_count(count, from, to);
                Val::Items { count, item }
            }
            Lib::Concat => {
                let ((a, item), (b, more)) = (self.count_of(&values[0]), self.count_of(&values[1]));
                let count = self.state.sum(a, b);
                self.state.assume_within(count, 0, MOST_ITEMS);
                Val::Items {
                    count,
                    item: Rc::new(item.or(&more)),
                }
            }
            Lib::Filled => {
                let n = self.number(&values[0], args[0].ty);
                let count = if self.state.lo(n) >= 0 {
                    n
                } else {
                    let count = self.state.fresh(0, self.state.hi(n).max(0));
                    self.state.assume_le(n, count, 0);
                    count
                };
                self.note_safe(e, false);
                let item = Rc::new(self.state.loosen(&values[1]));
                Val::Items { count, item }
            }
            Lib::IndexOf => return self.index_of(args, values, ty),
            Lib::Within(lo, hi) => Val::Num(self.state.fresh(lo.into(), hi.into())),
            Lib::Narrow if self.types.int(args[0].ty).is_some() => {
                let x = self.number(&values[0], args[0].ty);
                return self.narrowed(x, ty);
            }
            Lib::Clamped | Lib::Saturating(_) | Lib::Wrapping(_) => {
                let x = self.number(&values[0], args[0].ty);
                let x = match (lib, args) {
                    (Lib::Saturating(op) | Lib::Wrapping(op), [_, b]) => {
                        let y = self.number(&values[1], b.ty);
                        self.state.calculate(op, x, y, 64, (-INF, INF)).0
                    }
                    _ => x,
                };
                let (lo, hi) = self.types.int(ty).unwrap_or((-INF, INF));
                let range = (self.state.lo(x), self.state.hi(x));
                Val::Num(if lo <= range.0 && range.1 <= hi {
                    x
                } else if matches!(lib, Lib::Wrapping(_)) {
                    self.state.fresh(lo, hi)
                } else {
                    self.state
                        .fresh(range.0.clamp(lo, hi), range.1.clamp(lo, hi))
                })
            }
            Lib::Fixed => {
                let digits = self.number(&values[1], args[1].ty);
                let is_safe = self.state.lo(digits) >= 0 && self.state.hi(digits) <= 100;
                self.note_safe(e, is_safe);
                self.state.assume_within(digits, 0, 100);
                Val::Any
            }
            Lib::Panic => {
                self.state.is_reached = false;
                Val::Any
            }
            _ => Val::Any,
        };
        self.one_way(ty, value)
    }

    fn slice_count(&mut self, count: Lin, from: Lin, to: Lin) -> Lin {
        let state = &mut self.state;
        let is_from_inside = state.lo(from) >= 0 && state.gap(from, count) <= 0;
        if is_from_inside && state.gap(count, to) <= 0 {
            return state.difference(count, from);
        }
        if is_from_inside && state.gap(to, count) <= 0 && state.gap(from, to) <= 0 {
            return state.difference(to, from);
        }
        let new = state.fresh(0, state.hi(count));
        state.assume_le(new, count, 0);
        if state.lo(to) >= 0 {
            state.assume_le(new, to, 0);
        }
        if is_from_inside {
            let rest = state.difference(count, from);
            state.assume_le(new, rest, 0);
        }
        new
    }

    /// `list.get`: an item, or `none` when there is no such position.
    fn get(&mut self, args: &'p [Expr], values: &[Val], ty: TyId) -> Ways {
        let (count, item) = self.count_of(&values[0]);
        let x = self.number(&values[1], args[1].ty);
        let mark = self.state.mark();
        let mut list = Vec::new();
        self.state.assume_within(x, 0, INF);
        self.state.assume_le(x, count, -1);
        let inner = self.item_type(args[0].ty).unwrap_or(ty);
        let item = self.firm(&item, inner);
        let some = self.one_case(ty, 1, &[item]);
        list.extend(self.end_way(mark, some));
        if self.state.lo(x) >= 0 {
            self.state.assume_le(count, x, 0);
        } else if self.state.gap(x, count) < 0 {
            self.state.assume_within(x, -INF, -1);
        }
        let none = self.one_case(ty, 0, &[]);
        list.extend(self.end_way(mark, none));
        Ways {
            list,
            parted: mark.symbols,
        }
    }

    /// `string.index_of`
    fn index_of(&mut self, args: &'p [Expr], values: &[Val], ty: TyId) -> Ways {
        let ((count, _), (part, _)) = (self.count_of(&values[0]), self.count_of(&values[1]));
        let from = self.number(&values[2], args[2].ty);
        let mark = self.state.mark();
        let mut list = Vec::new();
        let at = self.state.fresh(0, self.state.hi(count));
        self.state.assume_le(from, at, 0);
        self.state.assume_le(at, count, -self.state.lo(part));
        let some = self.one_case(ty, 1, &[Val::Num(at)]);
        list.extend(self.end_way(mark, some));
        let none = self.one_case(ty, 0, &[]);
        list.extend(self.end_way(mark, none));
        Ways {
            list,
            parted: mark.symbols,
        }
    }

    /// A number as one of a smaller type, or `none`.
    fn narrowed(&mut self, x: Lin, ty: TyId) -> Ways {
        let Shape::Optional(inner) = self.types.shape(ty) else {
            return self.one_way(ty, Val::Any);
        };
        let (lo, hi) = self.types.int(inner).unwrap_or((-INF, INF));
        let mark = self.state.mark();
        let mut list = Vec::new();
        self.state.assume_within(x, lo, hi);
        let some = self.one_case(ty, 1, &[Val::Num(x)]);
        list.extend(self.end_way(mark, some));
        if self.state.lo(x) >= lo {
            self.state.assume_within(x, hi + 1, INF);
        } else if self.state.hi(x) <= hi {
            self.state.assume_within(x, -INF, lo - 1);
        }
        let none = self.one_case(ty, 0, &[]);
        list.extend(self.end_way(mark, none));
        Ways {
            list,
            parted: mark.symbols,
        }
    }

    /// Those that change their first argument: the result, and what that is afterwards.
    fn library_mut(
        &mut self,
        e: &'p Expr,
        lib: Lib,
        args: &'p [Expr],
        values: &[Val],
        ty: TyId,
    ) -> Ways {
        let (count, item) = self.count_of(&values[0]);
        let (result, this) = match lib {
            Lib::Push | Lib::Insert => {
                if lib == Lib::Insert {
                    let at = self.number(&values[2], args[1].ty);
                    let is_safe = self.state.lo(at) >= 0 && self.state.gap(at, count) <= 0;
                    self.note_safe(e, is_safe);
                    self.state.assume_within(at, 0, INF);
                    self.state.assume_le(at, count, 0);
                }
                let new = self.state.loosen(&values[1]);
                let count = self.state.sum(count, Lin::constant(1));
                self.state.assume_within(count, 1, MOST_ITEMS);
                let item = Rc::new(item.or(&new));
                (Val::Any, Val::Items { count, item })
            }
            Lib::Remove => {
                let at = self.number(&values[1], args[0].ty);
                let is_safe = self.state.lo(at) >= 0 && self.state.gap(at, count) < 0;
                self.note_safe(e, is_safe);
                self.state.assume_within(at, 0, INF);
                self.state.assume_le(at, count, -1);
                let result = self.firm(&item, e.ty);
                let count = self.state.sum(count, Lin::constant(-1));
                (result, Val::Items { count, item })
            }
            // One more or less than before, or the same.
            Lib::AddKey => {
                let new = self.state.fresh(1, MOST_ITEMS);
                self.state.assume_le(count, new, 0);
                self.state.assume_le(new, count, 1);
                let more = self.state.loosen(&values[1]);
                let item = Rc::new(item.or(&more));
                (Val::Any, Val::Items { count: new, item })
            }
            Lib::RemoveKey => {
                let new = self.state.fresh(0, MOST_ITEMS);
                self.state.assume_le(new, count, 0);
                self.state.assume_le(count, new, 1);
                (Val::Any, Val::Items { count: new, item })
            }
            _ => (Val::Any, self.unknown(ty)),
        };
        if self.state.is_reached {
            Ways::one(Val::Parts([result, this].into()))
        } else {
            Ways::default()
        }
    }
}

/// Whether something with items still has one after what is left out of it: a set of a list does, a string without spaces doesn't.
fn item_stays(e: &Expr, args: &[Expr]) -> bool {
    e.ty != args[0].ty && e.ty != crate::TypeTable::STR
}
