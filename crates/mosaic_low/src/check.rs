//! Finds mistakes that the lowering made: types that don't fit, variables without a value, and owners that are lost or ended twice.

use std::fmt;

use mosaic_base::{Idx, Symbol};

use crate::form::{
    Arg, Call, Callee, Func, Module, Num, Op, Pass, Place, Sign, Stmt, StmtKind, Ty, VarId,
};
use crate::stack::with_stack;

/// A mistake in a module.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wrong {
    /// The function with the mistake.
    pub func: Symbol,
    /// The place in the source, as the core's `mos_at`.
    pub at: u32,
    /// What is wrong.
    pub what: String,
}

impl fmt::Display for Wrong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, line {}: {}",
            self.func,
            self.at & 0xf_ffff,
            self.what
        )
    }
}

/// Mistakes in a module. There are none unless the lowering is wrong.
pub fn check(module: &Module) -> Vec<Wrong> {
    with_stack(|| {
        let mut wrong = Vec::new();
        for func in module.funcs.iter() {
            let mut check = Check {
                module,
                func,
                at: 0,
                state: State {
                    is_set: vec![false; func.vars.len()],
                    is_full: vec![false; func.vars.len()],
                },
                is_dead: false,
                labels: Vec::new(),
                wrong: &mut wrong,
            };
            check.function();
        }
        wrong
    })
}

/// What is known about the variables at one point.
#[derive(Clone, PartialEq)]
struct State {
    /// In a register, and it has a value.
    is_set: Vec<bool>,
    /// It has owners.
    is_full: Vec<bool>,
}

struct Label {
    is_loop: bool,
    /// What `Continue` brings along.
    rounds: Vec<State>,
    /// What `Leave` brings along.
    exits: Vec<State>,
}

struct Check<'m, 'w> {
    module: &'m Module,
    func: &'m Func,
    at: u32,
    state: State,
    is_dead: bool,
    labels: Vec<Label>,
    wrong: &'w mut Vec<Wrong>,
}

impl Check<'_, '_> {
    fn say(&mut self, what: impl Into<String>) {
        self.wrong.push(Wrong {
            func: self.func.name,
            at: self.at,
            what: what.into(),
        });
    }

    fn name(&self, var: VarId) -> String {
        crate::print::var_name(self.func, var)
    }

    fn function(&mut self) {
        for (i, pass) in self.func.sign.params.iter().enumerate() {
            let var = VarId::new(i);
            if i >= self.func.vars.len() || self.number(var) != pass.num {
                return self.say(format!("parameter {i} has the wrong type"));
            }
            if self.func.vars[var].owns != pass.owner {
                self.say(format!("parameter {i} disagrees about its owner"));
            }
            self.state.is_set[i] = true;
            self.state.is_full[i] = pass.owner;
        }
        let func = self.func;
        self.stmts(&func.body);
        if !self.is_dead {
            self.say("the end of the function without a `return`");
        }
    }

    /// The number that a variable is, or its address.
    fn number(&self, var: VarId) -> Num {
        match self.func.vars[var].ty {
            Ty::Num(num) => num,
            Ty::At(_) | Ty::In(..) => Num::Ptr,
        }
    }

    // Values -------------------------------------------------------------------------------------------------------------

    fn read(&mut self, var: VarId) {
        if !matches!(self.func.vars[var].ty, Ty::In(..)) && !self.state.is_set[var.index()] {
            self.say(format!("`{}` has no value here", self.name(var)));
        }
    }

    /// A value that isn't given away.
    fn arg(&mut self, arg: Arg, wanted: Num) {
        let has = match arg {
            Arg::Var(var) => {
                self.read(var);
                self.number(var)
            }
            Arg::Give(var) => return self.say(format!("`{}` is given to nobody", self.name(var))),
            Arg::Out(var) => return self.say(format!("`{}` isn't filled here", self.name(var))),
            Arg::Int(0) if wanted == Num::Ptr => wanted,
            Arg::Int(_) if !wanted.is_float() && wanted != Num::Ptr => wanted,
            Arg::Int(_) => Num::I64,
            Arg::Float(_) if wanted.is_float() => wanted,
            Arg::Float(_) => Num::F64,
            Arg::Of(_) => Num::Ptr,
            Arg::Here => Num::I32,
        };
        if has != wanted {
            self.say(format!("a value is {has:?} and not {wanted:?}"));
        }
    }

    /// A value whose owner goes along.
    fn given(&mut self, arg: Arg) {
        match arg {
            Arg::Give(var) => self.leaves(var),
            // They are static, or null.
            Arg::Of(_) | Arg::Int(0) => {}
            _ => self.say("a value without an owner where one is wanted"),
        }
    }

    /// The owners of a variable go somewhere else.
    fn leaves(&mut self, var: VarId) {
        if !self.func.vars[var].owns {
            self.say(format!("`{}` has no owner to give", self.name(var)));
        } else if !std::mem::take(&mut self.state.is_full[var.index()]) {
            self.say(format!("`{}` is empty here", self.name(var)));
        }
    }

    fn fills(&mut self, var: VarId) {
        if self.func.vars[var].owns && std::mem::replace(&mut self.state.is_full[var.index()], true)
        {
            self.say(format!("`{}` is full already", self.name(var)));
        }
    }

    fn place(&mut self, place: Place, bytes: u32) {
        self.arg(place.base, Num::Ptr);
        if let Some((index, _)) = place.index {
            return self.arg(index, Num::I32);
        }
        let Arg::Var(var) = place.base else { return };
        let (Ty::At(layout) | Ty::In(layout, 1)) = self.func.vars[var].ty else {
            return;
        };
        let size = self.module.layouts[layout].size;
        if place.at < 0 || place.at as u32 + bytes > size {
            let name = self.name(var);
            self.say(format!(
                "{} bytes at {} are outside of `{name}`",
                bytes, place.at
            ));
        }
    }

    fn call(&mut self, call: &Call) -> Option<Pass> {
        let sign: Sign = match &call.to {
            Callee::Func(id) => self.module.funcs[*id].sign.clone(),
            Callee::Core(core) => match core.sign() {
                Some(sign) => sign,
                None => {
                    self.say(format!("`{}` is no function", core.name()));
                    return None;
                }
            },
            Callee::Value(code, sign) => {
                self.arg(*code, Num::Ptr);
                sign.clone()
            }
        };
        if sign.params.len() != call.args.len() {
            self.say("a call with the wrong number of arguments");
            return sign.result;
        }
        let mut filled = Vec::new();
        for (pass, arg) in sign.params.iter().zip(&call.args) {
            match arg {
                Arg::Out(var) if pass.num == Num::Ptr && !pass.owner => filled.push(*var),
                _ if pass.owner => self.given(*arg),
                _ => self.arg(*arg, pass.num),
            }
        }
        filled.into_iter().for_each(|var| self.fills(var));
        sign.result
    }

    // Statements ---------------------------------------------------------------------------------------------------------

    fn set(&mut self, var: VarId, op: &Op) {
        let owns = self.func.vars[var].owns;
        let Ty::Num(num) = self.func.vars[var].ty else {
            if let (Ty::At(_), Op::Address(place)) = (self.func.vars[var].ty, op) {
                self.place(*place, 0);
                self.state.is_set[var.index()] = true;
            } else {
                self.say(format!("`{}` isn't in a register", self.name(var)));
            }
            return;
        };
        let has = match op {
            Op::Is(arg) => {
                if owns {
                    self.given(*arg);
                } else {
                    self.arg(*arg, num);
                }
                num
            }
            Op::Address(place) => {
                self.place(*place, 0);
                Num::Ptr
            }
            Op::Load(num, place) => {
                self.place(*place, num.size());
                *num
            }
            Op::Unary(_, num, a) => {
                self.arg(*a, *num);
                *num
            }
            Op::Binary(_, num, a, b) => {
                self.arg(*a, *num);
                self.arg(*b, *num);
                *num
            }
            Op::Checked(_, int, a, b) => {
                self.arg(*a, Num::of(*int));
                self.arg(*b, Num::of(*int));
                Num::of(*int)
            }
            Op::Compare(_, num, a, b) => {
                self.arg(*a, *num);
                self.arg(*b, *num);
                Num::I8
            }
            Op::Choose(test, a, b) => {
                self.arg(*test, Num::I8);
                self.arg(*a, num);
                self.arg(*b, num);
                num
            }
            Op::Convert(_, from, to, a) => {
                self.arg(*a, *from);
                *to
            }
            Op::Keep { block, .. } => {
                self.arg(*block, Num::Ptr);
                if !owns {
                    self.say(format!("`{}` doesn't end what it keeps", self.name(var)));
                }
                Num::Ptr
            }
            Op::Call(call) => {
                let result = self.call(call);
                if result.is_some_and(|r| r.owner) != owns {
                    self.say(format!(
                        "`{}` and the call disagree about the owner",
                        self.name(var)
                    ));
                }
                result.map_or(Num::I8, |r| r.num)
            }
            Op::Frame => Num::Ptr,
        };
        if has != num {
            self.say(format!("`{}` is {num:?} and gets {has:?}", self.name(var)));
        }
        self.state.is_set[var.index()] = true;
        self.fills(var);
    }

    /// Goes on with what holds on all paths that meet here.
    fn meet(&mut self, states: Vec<State>) {
        let mut states = states.into_iter();
        let Some(mut all) = states.next() else {
            self.is_dead = true;
            return;
        };
        for state in states {
            for i in 0..all.is_set.len() {
                all.is_set[i] &= state.is_set[i];
                if all.is_full[i] != state.is_full[i] {
                    let name = self.name(VarId::new(i));
                    self.say(format!("`{name}` is full on one path and empty on another"));
                    all.is_full[i] = false;
                }
            }
        }
        self.state = all;
        self.is_dead = false;
    }

    /// The state behind some statements, if the program gets there.
    fn after(&mut self, start: &State, stmts: &[Stmt]) -> Option<State> {
        self.state.clone_from(start);
        self.is_dead = false;
        self.stmts(stmts);
        (!self.is_dead).then(|| self.state.clone())
    }

    fn inside(&mut self, is_loop: bool, stmts: &[Stmt]) -> (Option<State>, Label) {
        self.labels.push(Label {
            is_loop,
            rounds: Vec::new(),
            exits: Vec::new(),
        });
        let start = self.state.clone();
        let end = self.after(&start, stmts);
        (end, self.labels.pop().expect("the label from above"))
    }

    fn stmts(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            self.at = stmt.at;
            if self.is_dead {
                return self.say("a statement that nobody gets to");
            }
            self.stmt(stmt);
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Set(var, op) => self.set(*var, op),
            StmtKind::Store(num, place, arg) => {
                self.place(*place, num.size());
                match arg {
                    Arg::Give(var) if *num == Num::Ptr => self.leaves(*var),
                    _ => self.arg(*arg, *num),
                }
            }
            StmtKind::Copy { to, from, of } => {
                let size = self.module.layouts[*of].size;
                self.place(*to, size);
                self.place(*from, size);
            }
            StmtKind::Full(var) => self.fills(*var),
            StmtKind::Empty(var) => self.leaves(*var),
            StmtKind::Call(call) => {
                if self.call(call).is_some_and(|r| r.owner) {
                    self.say("nobody owns what a call gives");
                }
            }
            StmtKind::Stop { when, how } => {
                if let Some(when) = when {
                    self.arg(*when, Num::I8);
                }
                self.call(how);
                self.is_dead = when.is_none();
            }
            StmtKind::Release { block, free, .. } => {
                self.leaves(*block);
                self.call(free);
            }
            StmtKind::If(test, a, b) => {
                self.arg(*test, Num::I8);
                let start = self.state.clone();
                let ends = [self.after(&start, a), self.after(&start, b)];
                self.meet(ends.into_iter().flatten().collect());
            }
            StmtKind::Switch(on, num, cases, other) => {
                self.arg(*on, *num);
                let start = self.state.clone();
                let mut ends = Vec::new();
                for (_, body) in cases {
                    ends.extend(self.after(&start, body));
                }
                ends.extend(self.after(&start, other));
                self.meet(ends);
            }
            StmtKind::Block(body) => {
                let (end, label) = self.inside(false, body);
                self.meet(end.into_iter().chain(label.exits).collect());
            }
            StmtKind::Loop { body, next } => {
                let start = self.state.clone();
                let (end, label) = self.inside(true, body);
                self.meet(end.into_iter().chain(label.rounds).collect());
                if !self.is_dead {
                    self.stmts(next);
                    for i in 0..start.is_full.len() {
                        if self.state.is_full[i] != start.is_full[i] {
                            let name = self.name(VarId::new(i));
                            self.say(format!("`{name}` is different after a round"));
                        }
                    }
                }
                self.meet(label.exits);
            }
            StmtKind::Leave(depth) | StmtKind::Continue(depth) => {
                let is_leave = matches!(stmt.kind, StmtKind::Leave(_));
                let count = self.labels.len();
                let state = self.state.clone();
                match count.checked_sub(*depth as usize + 1) {
                    Some(i) if is_leave => self.labels[i].exits.push(state),
                    Some(i) if self.labels[i].is_loop => self.labels[i].rounds.push(state),
                    _ => self.say("a jump to nowhere"),
                }
                self.is_dead = true;
            }
            StmtKind::Return(arg) => {
                match (self.func.sign.result, arg) {
                    (Some(pass), Some(arg)) if pass.owner => self.given(*arg),
                    (Some(pass), Some(arg)) => self.arg(*arg, pass.num),
                    (None, None) => {}
                    _ => self.say("a `return` with the wrong number of values"),
                }
                for i in 0..self.state.is_full.len() {
                    if self.state.is_full[i] {
                        let name = self.name(VarId::new(i));
                        self.say(format!("`{name}` still has owners at a `return`"));
                    }
                }
                self.is_dead = true;
            }
        }
    }
}
