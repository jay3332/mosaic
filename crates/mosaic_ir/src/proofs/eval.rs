//! Goes through a body the way a program does, with what is known instead of values.

use std::rc::Rc;

use mosaic_base::{Idx, IndexVec};

use super::facts::{Delta, Lin, Mark, State, Sym};
use super::record::Record;
use super::value::{Loose, MOST_ITEMS, Shape, Types, Val};
use super::whole::{SMALL, Slot, Whole};
use crate::{
    BinaryOp, CompId, CompUse, Const, Conversion, Expr, ExprKind, JsonOp, Local, LocalId, Program,
    TyId, UnaryOp,
};

/// A way through some code: what is different at its end, and the value there.
pub(super) type Outcome = (Delta, Val);

/// The ways through an expression, each from the state as it is now, which can be different from what it was before the
/// expression.
#[derive(Default)]
pub(super) struct Ways {
    pub list: Vec<Outcome>,
    /// How many symbols there were where they parted.
    pub parted: Sym,
}

impl Ways {
    pub fn one(value: Val) -> Self {
        Self {
            list: vec![(Delta::default(), value)],
            parted: 0,
        }
    }
}

/// More ways than this are not kept apart.
pub(super) const MOST_WAYS: usize = 6;

/// How deep functions are looked into where they are called.
pub(super) const DEEPEST: usize = 4;

/// A function or code being gone through.
pub(super) struct Frame<'p> {
    /// Where its locals start among the variables.
    pub base: u32,
    /// Where they end.
    pub end: u32,
    pub locals: &'p IndexVec<LocalId, Local>,
    /// What it gives.
    pub ret: TyId,
    /// Where it started.
    pub start: Mark,
    /// Ways that left it early.
    pub returns: Vec<Outcome>,
    pub loops: Vec<Loop>,
    /// What runs when the blocks that are open are left.
    pub defers: Vec<&'p Expr>,
    /// Function values among its parameters can have effects even if their types say no: a lambda that is written where a pure
    /// function is called may.
    pub lambdas_act: bool,
}

/// A loop being gone through.
pub(super) struct Loop {
    pub start: Mark,
    pub breaks: Vec<Outcome>,
    pub continues: Vec<Outcome>,
    /// How many blocks with something to run were open outside of it.
    pub defers: usize,
}

/// Goes through one body at a time.
pub(super) struct Walker<'p> {
    pub types: Types<'p>,
    pub state: State,
    pub whole: Whole,
    pub record: Record<'p>,
    /// Whether what is found counts for the answers.
    pub is_recording: bool,
    /// Whose cells are the first variables.
    pub comp: Option<CompId>,
    pub frames: Vec<Frame<'p>>,
    /// How much more code of other functions may be looked into from this body.
    pub budget: u32,
    pub(super) nothing: Rc<Loose>,
}

impl<'p> Walker<'p> {
    pub fn new(program: &'p Program) -> Self {
        let types = Types::new(program);
        Self {
            whole: Whole::new(program, &types),
            types,
            state: State::new(),
            record: Record::default(),
            is_recording: false,
            comp: None,
            frames: Vec::new(),
            budget: 0,
            nothing: Rc::new(Loose::Any),
        }
    }

    pub const fn program(&self) -> &'p Program {
        self.types.program
    }

    pub fn frame(&mut self) -> &mut Frame<'p> {
        self.frames
            .last_mut()
            .expect("a body is being gone through")
    }

    // Ways

    /// Goes on where several ways meet.
    pub fn settle(&mut self, ways: Ways) -> Val {
        let Some((delta, value)) = self.combine(ways) else {
            self.state.is_reached = false;
            return Val::Any;
        };
        self.state.apply(&delta);
        self.state.is_reached = true;
        value
    }

    /// Several ways from here as one.
    pub fn combine(&mut self, ways: Ways) -> Option<Outcome> {
        let mut list = ways.list.into_iter();
        let mut all = list.next()?;
        for next in list {
            let joined = self
                .state
                .join(ways.parted, (&all.0, &all.1), (&next.0, &next.1), None);
            let mark = self.state.mark();
            let value = self.state.adopt(&joined);
            all = (self.state.take(mark), value);
        }
        Some(all)
    }

    /// Ends a way that started at `mark`, if it got here, and goes back.
    pub fn end_way(&mut self, mark: Mark, value: Val) -> Option<Outcome> {
        let delta = self.state.take(mark);
        let is_reached = std::mem::replace(&mut self.state.is_reached, true);
        is_reached.then_some((delta, value))
    }

    // Expressions

    /// Evaluates an expression.
    pub fn eval(&mut self, e: &'p Expr) -> Val {
        if !self.state.is_reached {
            self.skip(e);
            return Val::Any;
        }
        self.see(e);
        let value = match &e.kind {
            ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Block(..)
            | ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CheckRefined(..) => {
                let ways = self.ways(e);
                self.settle(ways)
            }
            _ => self.one(e),
        };
        if self.state.is_reached {
            self.note(e, &value);
        }
        value
    }

    /// Says that an expression isn't evaluated here.
    pub fn skip(&mut self, e: &'p Expr) {
        if self.is_recording {
            self.record.skip(e);
        }
    }

    /// Says that an expression is evaluated here.
    pub fn see(&mut self, e: &'p Expr) {
        if self.is_recording {
            self.record.see(e);
        }
    }

    /// Writes down what came out for an expression.
    pub fn note(&mut self, e: &'p Expr, value: &Val) {
        if !self.is_recording || matches!(e.kind, ExprKind::Const(_)) {
            return;
        }
        match value {
            Val::Num(x) => {
                if let Some(limit) = self.types.int(e.ty) {
                    let range = (self.state.lo(*x), self.state.hi(*x));
                    self.record.range(e, range, limit);
                }
            }
            Val::Items { count, .. } => {
                let range = (self.state.lo(*count), self.state.hi(*count));
                self.record.range(e, range, (0, MOST_ITEMS));
            }
            Val::Truth(b) => self.record.choice(e, !b, *b),
            Val::Cases(cases) if matches!(self.types.shape(e.ty), Shape::Optional(_)) => {
                self.record
                    .choice(e, cases[0].is_some(), cases[1].is_some());
            }
            Val::Any => match self.types.shape(e.ty) {
                Shape::Bool | Shape::Optional(_) => self.record.choice(e, true, true),
                _ => {}
            },
            _ => {}
        }
    }

    pub fn note_safe(&mut self, e: &'p Expr, is_safe: bool) {
        if self.is_recording {
            self.record.safe(e, is_safe);
        }
    }

    /// The ways through an expression: what each changes, and the value.
    pub fn ways(&mut self, e: &'p Expr) -> Ways {
        if !self.state.is_reached {
            self.skip(e);
            return Ways::default();
        }
        self.see(e);
        let value = match &e.kind {
            ExprKind::If(cond, then, or_else) => {
                let (yes, no) = self.cond(cond);
                let mut ways = Ways {
                    list: Vec::new(),
                    parted: self.state.mark().symbols,
                };
                for (way, body) in [(yes, Some(&**then)), (no, or_else.as_deref())] {
                    let Some(way) = way else {
                        if let Some(body) = body {
                            self.skip(body);
                        }
                        continue;
                    };
                    self.branch(&way, body, e.ty, &mut ways.list);
                }
                return ways;
            }
            ExprKind::Match(value, arms) => return self.match_ways(e, value, arms),
            ExprKind::Block(stmts, value) => {
                let defers = self.frame().defers.len();
                for s in stmts {
                    self.step(s);
                }
                if self.frame().defers.len() == defers
                    && let Some(value) = value
                {
                    let ways = self.ways(value);
                    self.note_ways(value, &ways);
                    return ways;
                }
                let value = value.as_ref().map_or(Val::Any, |value| self.eval(value));
                self.run_defers(defers);
                self.frame().defers.truncate(defers);
                value
            }
            ExprKind::Call(func, _, args) => return self.call(e, *func, args),
            ExprKind::CallMut(func, _, place, args) => {
                return self.call_mut(e, *func, place, args);
            }
            ExprKind::CheckRefined(id, value) => return self.check_refined(e, *id, value),
            ExprKind::And(..) | ExprKind::Or(..) | ExprKind::Is(..) => return self.truth_ways(e),
            ExprKind::Unary(UnaryOp::Not, a) if self.types.shape(a.ty) == Shape::Bool => {
                return self.truth_ways(e);
            }
            ExprKind::Binary(op, ..) if op.compares() => return self.truth_ways(e),
            _ => self.one(e),
        };
        if self.state.is_reached {
            Ways::one(value)
        } else {
            Ways::default()
        }
    }

    /// Goes one of several ways: from here with `way`, then through `body`. Adds what comes out, and goes back.
    pub fn branch(
        &mut self,
        way: &Delta,
        body: Option<&'p Expr>,
        ty: TyId,
        out: &mut Vec<Outcome>,
    ) {
        let mark = self.state.mark();
        self.state.apply(way);
        // For these, which value goes with which state can matter to who asked.
        let is_apart = matches!(
            self.types.shape(ty),
            Shape::Bool | Shape::Optional(_) | Shape::Enum(_)
        );
        let Some(body) = body else {
            out.extend(self.end_way(mark, Val::Any));
            return;
        };
        if !is_apart || out.len() >= MOST_WAYS {
            let value = self.eval(body);
            out.extend(self.end_way(mark, value));
            return;
        }
        let mut ways = self.ways(body);
        self.note_ways(body, &ways);
        if ways.list.len() > MOST_WAYS {
            let parted = ways.parted;
            let list = self.combine(ways).into_iter().collect();
            ways = Ways { list, parted };
        } else if ways.list.len() == 1 {
            let (delta, value) = ways.list.remove(0);
            self.state.apply(&delta);
            self.state.is_reached = true;
            out.extend(self.end_way(mark, value));
            return;
        }
        for (delta, value) in ways.list {
            let inner = self.state.mark();
            self.state.apply(&delta);
            out.push((self.state.since(mark), value));
            self.state.undo(inner);
        }
        self.state.undo(mark);
        self.state.is_reached = true;
    }

    /// Writes down what comes out for an expression whose ways are kept apart.
    pub fn note_ways(&mut self, e: &'p Expr, ways: &Ways) {
        if !self.is_recording {
            return;
        }
        for (delta, value) in &ways.list {
            let mark = self.state.mark();
            self.state.apply(delta);
            self.note(e, value);
            self.state.undo(mark);
        }
    }

    pub fn eval_all(&mut self, list: &'p [Expr]) -> Vec<Val> {
        list.iter().map(|e| self.eval(e)).collect()
    }

    /// Evaluates one of the kinds of expressions that don't have several ways.
    fn one(&mut self, e: &'p Expr) -> Val {
        match &e.kind {
            ExprKind::Const(c) => self.constant(c),
            ExprKind::Local(_) => {
                let path = self.path(e).expect("a local is a variable");
                self.load(path, e.ty)
            }
            ExprKind::Cell(id) => self.read_cell(*id),
            ExprKind::Global(id) => {
                let value = self.whole.globals[id.index()].clone();
                self.firm(&value, e.ty)
            }
            ExprKind::Field(of, index) => self.read_field(e, of, *index),
            ExprKind::Unary(op, a) if self.types.int(e.ty).is_some() => {
                let value = self.eval(a);
                let x = self.number(&value, a.ty);
                self.unary(e, *op, x)
            }
            ExprKind::Binary(op, a, b)
                if [a.ty, b.ty, e.ty]
                    .iter()
                    .all(|ty| self.types.int(*ty).is_some()) =>
            {
                let (x, y) = (self.eval(a), self.eval(b));
                if !self.state.is_reached {
                    return Val::Any;
                }
                let (x, y) = (self.number(&x, a.ty), self.number(&y, b.ty));
                Val::Num(self.checked(e, *op, x, y, e.ty))
            }
            ExprKind::Unary(UnaryOp::Not, _)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Is(..) => self.truth(e),
            ExprKind::Binary(op, a, b) => {
                let (x, y) = (self.eval(a), self.eval(b));
                match self.compare(*op, a, &x, &y) {
                    Some(b) => Val::Truth(b),
                    None => self.unknown(e.ty),
                }
            }
            ExprKind::Unary(_, a) => {
                self.eval(a);
                Val::Any
            }
            ExprKind::Convert(conversion, a) => {
                let value = self.eval(a);
                self.convert(e, *conversion, value)
            }

            ExprKind::Struct(parts) => {
                let values = self.eval_all(parts);
                if let Shape::Struct(id) = self.types.shape(e.ty) {
                    for (i, value) in values.iter().enumerate() {
                        self.write_slot(Slot::Field(id, i as u32), value);
                    }
                }
                Val::Parts(values.into())
            }
            ExprKind::Tuple(parts) => Val::Parts(self.eval_all(parts).into()),
            ExprKind::Variant(case, parts) => {
                let values = self.eval_all(parts);
                if let Shape::Enum(id) = self.types.shape(e.ty) {
                    for (i, value) in values.iter().enumerate() {
                        self.write_slot(Slot::Payload(id, *case, i as u32), value);
                    }
                }
                self.one_case(e.ty, *case as usize, &values)
            }
            ExprKind::None => self.one_case(e.ty, 0, &[]),
            ExprKind::Some(a) => {
                let value = self.eval(a);
                self.one_case(e.ty, 1, &[value])
            }
            ExprKind::List(parts) => {
                let mut item = Loose::Never;
                for part in parts {
                    let value = self.eval(part);
                    let value = self.state.loosen(&value);
                    if item != Loose::Any {
                        item = item.or(&value);
                    }
                }
                let count = parts.len() as i128;
                let is_list = matches!(
                    self.program()
                        .types
                        .get(crate::types_util::underlying(self.program(), e.ty)),
                    crate::Ty::List(_)
                );
                let least = if is_list { count } else { count.min(1) };
                Val::Items {
                    count: self.state.fresh(least, count),
                    item: Rc::new(item),
                }
            }
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.eval(key);
                    self.eval(value);
                }
                let count = entries.len() as i128;
                let count = self.state.fresh(count.min(1), count);
                self.items(count)
            }
            ExprKind::Concat(parts) => {
                let mut count = Lin::constant(0);
                for part in parts {
                    let value = self.eval(part);
                    let (more, _) = self.count_of(&value);
                    count = self.state.sum(count, more);
                }
                self.state.assume_within(count, 0, MOST_ITEMS);
                self.items(count)
            }

            ExprKind::CallValue(callee, args) => {
                self.eval(callee);
                self.eval_all(args);
                if self.may_act(callee) {
                    self.forget_cells();
                }
                self.unknown(e.ty)
            }
            ExprKind::CallTrait { values, .. } => {
                self.eval_all(values);
                self.forget_cells();
                self.unknown(e.ty)
            }
            ExprKind::CallService(service, method, args) => {
                self.call_service(e, *service, *method, args)
            }
            ExprKind::ServiceCell(..)
            | ExprKind::Token(_)
            | ExprKind::Known(_)
            | ExprKind::ViewBlock(_) => self.unknown(e.ty),
            ExprKind::Emit(_, args) => {
                self.eval_all(args);
                self.forget_cells();
                Val::Any
            }
            ExprKind::Reload(cell) => {
                if self.comp.is_some() {
                    self.state.set(cell.0, Val::Any);
                }
                Val::Any
            }
            ExprKind::Closure(func, captures) | ExprKind::Background(func, captures) => {
                let values = self.eval_all(captures);
                for (i, value) in values.iter().enumerate() {
                    self.write_slot(Slot::Local(*func, i as u32), value);
                }
                Val::Any
            }
            ExprKind::Try { value, .. } => self.try_value(e, value),
            ExprKind::Await(task) => {
                let value = self.await_task(task);
                self.waited();
                if value == Val::Any {
                    self.unknown(e.ty)
                } else {
                    value
                }
            }
            ExprKind::Spawn(call) => {
                self.eval(call);
                self.forget_cells();
                Val::Any
            }
            ExprKind::Panic(message) => {
                self.eval(message);
                self.state.is_reached = false;
                Val::Any
            }
            ExprKind::MakeView(usage) => {
                self.later(|walker| walker.comp_use(usage));
                Val::Any
            }
            ExprKind::MakeService(comp, props) => {
                for (cell, value) in props {
                    let value = self.eval(value);
                    self.write_slot(Slot::Cell(*comp, *cell), &value);
                }
                // Its first values can come from outside.
                self.forget_cells();
                Val::Any
            }
            ExprKind::Json(op, value) => {
                self.eval(value);
                match op {
                    JsonOp::Encode => self.unknown(e.ty),
                    JsonOp::Decode => Val::Any,
                }
            }
            ExprKind::Render(render) => {
                for (cell, value) in &render.props {
                    let value = self.eval(value);
                    self.write_slot(Slot::Cell(render.comp, *cell), &value);
                }
                for (_, value) in &render.services {
                    self.eval(value);
                }
                for (_, value) in &render.contexts {
                    self.eval(value);
                }
                if let Some((width, height)) = &render.size {
                    self.eval(width);
                    self.eval(height);
                }
                self.forget_cells();
                Val::Any
            }
            ExprKind::Quantifier(q) => {
                self.eval(&q.domain);
                self.later(|walker| {
                    if let Some(filter) = &q.filter {
                        walker.eval(filter);
                    }
                    walker.eval(&q.body);
                });
                Val::Any
            }
            ExprKind::SpecAttr(a, _) | ExprKind::SpecStateIs(a, ..) => {
                self.eval(a);
                self.unknown(e.ty)
            }
            ExprKind::SpecCall(a, _, args) => {
                self.eval(a);
                self.eval_all(args);
                self.unknown(e.ty)
            }
            ExprKind::SpecSelf | ExprKind::Error => Val::Any,
            ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Block(..)
            | ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CheckRefined(..) => self.eval(e),
        }
    }

    pub fn constant(&mut self, c: &Const) -> Val {
        match c {
            Const::Int(value) => Val::Num(self.state.fresh(*value, *value)),
            Const::Bool(b) => Val::Truth(*b),
            Const::Str(s) => {
                let count = s.as_str().chars().count() as i64;
                self.items(Lin::constant(count))
            }
            Const::Bytes(bytes) => self.items(Lin::constant(bytes.len() as i64)),
            _ => Val::Any,
        }
    }

    /// An optional or enum that is one case for sure.
    pub fn one_case(&self, ty: TyId, case: usize, parts: &[Val]) -> Val {
        let mut cases = vec![None; self.types.case_count(ty)];
        if let Some(found) = cases.get_mut(case) {
            *found = Some(parts.iter().map(|p| self.state.loosen(p)).collect());
            Val::Cases(cases.into())
        } else {
            Val::Any
        }
    }

    fn read_field(&mut self, e: &'p Expr, of: &'p Expr, index: u32) -> Val {
        if let Some(path) = self.path(e) {
            // The root, evaluated for its cell and its own checks.
            let mut root = of;
            while let ExprKind::Field(of, _) = &root.kind {
                root = of;
            }
            self.eval(root);
            if !self.state.is_reached {
                return Val::Any;
            }
            return self.load(path, root.ty);
        }
        let value = self.eval(of);
        match value {
            Val::Parts(parts) if parts.get(index as usize).is_some_and(|p| *p != Val::Any) => {
                parts[index as usize].clone()
            }
            _ if self.types.shape(of.ty) == Shape::Plain => self.unknown(e.ty),
            _ => self.field(of.ty, index),
        }
    }

    fn unary(&mut self, e: &'p Expr, op: UnaryOp, x: Lin) -> Val {
        let limit = self.types.int(e.ty).unwrap_or((0, 0));
        let (lo, hi) = (self.state.lo(x), self.state.hi(x));
        Val::Num(match op {
            UnaryOp::Neg => {
                self.note_safe(e, limit.0 <= -hi && -lo <= limit.1);
                let value = self.state.difference(Lin::constant(0), x);
                self.state.assume_within(value, limit.0, limit.1);
                value
            }
            // Every bit is the other one: the numbers of the type in the opposite order.
            UnaryOp::Not => {
                let all = limit.0 + limit.1;
                self.state.fresh(all - hi, all - lo)
            }
        })
    }

    /// An operation that stops the program when the result doesn't fit, and is recorded for `e`.
    fn checked(&mut self, e: &'p Expr, op: BinaryOp, x: Lin, y: Lin, ty: TyId) -> Lin {
        let (value, is_safe) = self.operate(op, x, y, ty);
        self.note_safe(e, is_safe);
        value
    }

    /// The result of an operation that goes on, and whether it does for sure.
    pub fn operate(&mut self, op: BinaryOp, x: Lin, y: Lin, ty: TyId) -> (Lin, bool) {
        let limit = self.types.int(ty).unwrap_or((0, 0));
        let bits = 128 - (limit.1 - limit.0).leading_zeros();
        let (value, is_safe) = self.state.calculate(op, x, y, bits, limit);
        let fits = limit.0 <= self.state.lo(value) && self.state.hi(value) <= limit.1;
        self.state.assume_within(value, limit.0, limit.1);
        (value, is_safe && fits)
    }

    fn convert(&mut self, e: &'p Expr, conversion: Conversion, value: Val) -> Val {
        match conversion {
            Conversion::Wrap => self.one_case(e.ty, 1, &[value]),
            Conversion::Refine | Conversion::IntToInt => {
                let known = self.state.loosen(&value);
                self.firm(&known, e.ty)
            }
            Conversion::FromNever => {
                self.state.is_reached = false;
                Val::Any
            }
            _ => self.unknown(e.ty),
        }
    }

    /// Code that runs some time later, any number of times: with variables that never change as they are, and nothing known
    /// about others.
    pub fn later(&mut self, run: impl FnOnce(&mut Self)) {
        let mark = self.state.mark();
        self.forget_cells();
        let (base, locals) = (self.frame().base, self.frame().locals);
        for (id, local) in locals.iter_enumerated() {
            if local.mutable {
                self.state.set(base + id.0, Val::Any);
            }
        }
        run(self);
        self.state.undo(mark);
        self.state.is_reached = true;
    }

    /// The codes of an instance.
    pub fn comp_use(&mut self, usage: &'p CompUse) {
        let mut codes = Vec::new();
        super::views::comp_use(self.comp, usage, &mut |_, code, goes| {
            codes.push((code, goes))
        });
        for (code, goes) in codes {
            // Each on its own: which ones run, and in which order, is up to the backend.
            let mark = self.state.mark();
            let value = self.eval(&code.expr);
            self.hand_on(goes, &value, code.expr.ty);
            self.state.undo(mark);
            self.state.is_reached = true;
        }
    }

    /// Remembers a value as one of those that are stored somewhere.
    pub fn write_slot(&mut self, slot: Slot, value: &Val) {
        if self.frames.len() == 1 && self.state.is_reached && self.whole.wants(slot) {
            let value = self.state.loosen(value).closed(3);
            self.whole.write(slot, &value);
        }
    }

    /// The variable of a local.
    pub fn var(&self, id: LocalId) -> u32 {
        self.frames.last().map_or(0, |f| f.base) + id.0
    }

    /// Whether something of this size can be looked into from here.
    pub const fn has_room(&self, size: u32) -> bool {
        self.frames.len() < DEEPEST && size <= self.budget && size <= SMALL
    }
}
