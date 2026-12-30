//! From expressions and statements to C.
//!
//! [`Fun`] translates one body: a function, or a code of a component. It writes statements into [`Fun::out`] and gives expressions as a
//! [`Val`]. The other files of this folder add to it what each kind of expression needs.
//!
//! # Owners
//!
//! Everything that a body has to release is a [`Slot`]: a local or a temporary that owns its value. Each [`Scope`] knows its slots and its `defer`s,
//! and ends them in reverse order. A slot whose value was given away is dead, and nothing is written for it. When the branches of an `if` leave a
//! slot in different states, the branches in which it is still alive end it.
//!
//! # Several rounds
//!
//! Some decisions are only known to be wrong after more was translated: that a value given away inside of a loop is needed in the next round, or
//! that a variable has to live in the frame of an async function. Then the decision is written down in [`Choices`] and the body is translated
//! again.

pub(crate) mod args;
mod assign;
mod binary;
mod branch;
mod call;
pub(crate) mod card;
pub(crate) mod closure;
pub(crate) mod constant;
mod expr;
pub mod externs;
pub mod flow;
mod func_value;
pub mod function;
mod held;
pub(crate) mod intrinsic;
pub mod kernel;
mod lanes;
pub(crate) mod locale;
mod looping;
mod opened;
mod parts;
mod pattern;
mod place;
pub(crate) mod platform;
mod sure;
pub mod task;
pub(crate) mod testing;
mod text;
mod tidy;
pub mod value;

use crate::maps::HashSet;
use std::fmt::Write;

use mosaic_base::{Idx, IndexVec, Span};
use mosaic_ir::uses::Uses;
use mosaic_ir::{CellId, Expr, Local, LocalId, TyId};

use crate::context::Cx;
use crate::host::Host;
use crate::items::{Item, Needs};
use crate::names::{self, Names};
use crate::types::owners::address;
pub(crate) use branch::{Test, tests_of};
pub(crate) use constant::quoted;
use flow::Flow;
use value::{Fx, Own, Val, bit};

/// Something that couldn't be translated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Where.
    pub span: Span,
    /// What it is.
    pub text: String,
}

/// A variable in C, the same in every round.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Key {
    Local(LocalId),
    Temp(u32),
}

/// What was learned in earlier rounds.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub(crate) struct Choices {
    /// Locals whose value is copied, although this is its last use.
    no_move: HashSet<LocalId>,
    /// Locals that own their value, although they could point to it.
    no_borrow: HashSet<LocalId>,
    /// Variables that live in the frame of an async function.
    framed: HashSet<Key>,
}

/// How a local is there.
#[derive(Clone, Debug)]
pub(crate) struct Var {
    /// The place in C.
    pub place: String,
    /// Where its owner is, if it has one.
    pub slot: Option<usize>,
    /// Number of waits before it was declared.
    pub born: u32,
    /// It is a pointer to a place of something else.
    pub is_pointer: bool,
    /// Its value never needs an owner.
    pub is_static: bool,
}

/// Something that has to be released.
#[derive(Clone, Debug)]
pub(crate) struct Slot {
    pub ty: TyId,
    pub place: String,
    pub key: Key,
    pub born: u32,
    /// It has a value.
    pub is_live: bool,
}

/// What happens at the end of a scope.
#[derive(Clone, Copy, Debug)]
pub(crate) enum End<'p> {
    Slot(usize),
    Defer(&'p Expr),
    /// A call that goes on while the arguments of a later one wait: its number in [`task::Task::calls`].
    Call(usize),
    /// The block that a task runs in and keeps: [`Fun::frame_end`].
    Frame,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Scope<'p> {
    pub ends: Vec<End<'p>>,
    /// The body of a loop, with the slots that were alive when it started.
    pub loops: Option<Alive>,
}

/// Which slots are alive, by number.
pub(crate) type Alive = Vec<bool>;

/// Where the value of an expression goes.
#[derive(Clone, Debug)]
pub(crate) enum Dest {
    /// Nowhere.
    None,
    /// It is the result of the function.
    Return,
    /// Into a place that has no value yet.
    Init(String),
    /// Into the place of a slot, which has a value or not.
    Slot(usize),
}

/// The translation of one body.
pub struct Fun<'c, 'p> {
    /// Everything about the program.
    pub cx: &'c Cx<'p>,
    /// Views, if this body belongs to them.
    pub host: &'c dyn Host,
    /// What the text needs before it.
    pub needs: Needs,
    /// What couldn't be translated.
    pub problems: Vec<Problem>,
    /// The statements so far.
    pub out: String,
    indent: usize,
    uses: &'c Uses<'c>,
    locals: &'p IndexVec<LocalId, Local>,
    flow: Flow<'p>,
    /// The bits of all locals that change.
    changing: u64,
    ret: TyId,
    span: Span,
    /// What everything that was written since someone looked does.
    fx: Fx,
    /// Nothing that would be written now ever runs.
    pub(crate) is_dead: bool,
    vars: IndexVec<LocalId, Option<Var>>,
    slots: Vec<Slot>,
    scopes: Vec<Scope<'p>>,
    temps: u32,
    names: Names,
    waits: u32,
    /// Declarations since someone looked.
    declared: u32,
    choices: Choices,
    learned: Choices,
    task: Option<task::Task>,
    /// Ends the owner that a task has of the block it runs in.
    frame_end: Option<String>,
    /// A function value that is the argument of a call, and can be on the stack until that is done.
    on_stack: Option<*const Expr>,
    /// What function values on the stack borrow: the text of the value, and its captures with what reading each of them needed.
    borrowed: Vec<(String, Vec<Val>, Vec<TyId>)>,
    /// Lists that a loop around this opened.
    opened: Vec<opened::Opened>,
    /// Numbers of the instance that a loop around this has read before, with their names in C.
    numbers: Vec<(CellId, String)>,
    /// How many locals at the start are parameters or captured.
    given: usize,
    /// Operations whose checks may be done before the loop that is being written: see `sure.rs`.
    sure: Option<std::collections::HashSet<*const Expr>>,
    has_defer: bool,
    /// A work on another thread can reach it, so its loops look whether anybody waits for that.
    looks: bool,
    /// How the loop that is written next does that.
    look: looping::Look,
    /// Inside of a `defer`, where a `return` isn't allowed and the scopes around it are being ended.
    ending: bool,
}

impl<'c, 'p> Fun<'c, 'p> {
    fn new(
        cx: &'c Cx<'p>,
        host: &'c dyn Host,
        uses: &'c Uses<'c>,
        locals: &'p IndexVec<LocalId, Local>,
        body: &Expr,
        ret: TyId,
    ) -> Self {
        let flow = Flow::of(cx.program, body);
        let has_defer = flow.get(body) & flow::DEFERS != 0;
        Self {
            cx,
            host,
            needs: Needs::default(),
            problems: Vec::new(),
            out: String::new(),
            indent: 1,
            uses,
            locals,
            changing: looping::changing(&flow, locals.len()),
            flow,
            ret,
            span: body.span,
            fx: Fx::NONE,
            is_dead: false,
            vars: locals.iter().map(|_| None).collect(),
            slots: Vec::new(),
            scopes: Vec::new(),
            temps: 0,
            names: Names::default(),
            waits: 0,
            declared: 0,
            choices: Choices::default(),
            learned: Choices::default(),
            task: None,
            frame_end: None,
            on_stack: None,
            borrowed: Vec::new(),
            opened: Vec::new(),
            numbers: Vec::new(),
            given: 0,
            sure: None,
            has_defer,
            looks: false,
            look: looping::Look::Never,
            ending: false,
        }
    }

    /// Forgets everything that was written, to start again with what was learned. False when nothing new was learned.
    fn again(&mut self) -> bool {
        let learned = std::mem::take(&mut self.learned);
        let is_new = !learned.no_move.is_subset(&self.choices.no_move)
            || !learned.no_borrow.is_subset(&self.choices.no_borrow);
        if !is_new && learned.framed.is_subset(&self.choices.framed) {
            return false;
        }
        self.choices.no_move.extend(learned.no_move);
        self.choices.no_borrow.extend(learned.no_borrow);
        if is_new {
            // Temporaries can have other numbers now.
            self.choices.framed.clear();
        } else {
            self.choices.framed.extend(learned.framed);
        }
        self.needs = Needs::default();
        self.problems.clear();
        self.out.clear();
        self.indent = 1;
        self.fx = Fx::NONE;
        self.is_dead = false;
        self.vars = self.locals.iter().map(|_| None).collect();
        self.slots.clear();
        self.scopes.clear();
        self.opened.clear();
        self.numbers.clear();
        self.temps = 0;
        self.names = Names::default();
        self.waits = 0;
        self.declared = 0;
        if let Some(task) = &mut self.task {
            task.again();
        }
        true
    }

    // Writing ------------------------------------------------------------------------------------------------------------

    /// Reports something that can't be translated.
    pub fn problem(&mut self, span: Span, text: impl Into<String>) {
        self.problems.push(Problem {
            span,
            text: text.into(),
        });
    }

    /// Writes one line.
    pub(crate) fn line(&mut self, text: &str) {
        if self.is_dead {
            return;
        }
        self.mark();
        self.raw(text);
    }

    /// Writes a line that needs no mark of where it comes from.
    fn raw(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// Says which line of the source the next C line comes from.
    fn mark(&mut self) {
        if self.cx.options.develop
            && let Some((file, line)) = self.cx.line(self.span)
        {
            _ = writeln!(self.out, "\u{1}{file} {line}");
        }
    }

    /// Writes a statement that does `fx`.
    pub(crate) fn stmt(&mut self, text: &str, fx: Fx) {
        if self.is_dead {
            return;
        }
        self.fx = self.fx.and(fx);
        // `x = x` does nothing.
        if text.split_once(" = ").is_none_or(|(to, from)| to != from) {
            self.line(&format!("{text};"));
        }
    }

    /// Runs `write`, and gives what it wrote instead of keeping it, with what that does and whether it ends.
    pub(crate) fn aside<R>(&mut self, write: impl FnOnce(&mut Self) -> R) -> (R, Aside) {
        let out = std::mem::take(&mut self.out);
        let fx = std::mem::take(&mut self.fx);
        let is_dead = self.is_dead;
        let declared = std::mem::take(&mut self.declared);
        let result = write(self);
        let aside = Aside {
            indent: self.indent,
            text: std::mem::replace(&mut self.out, out),
            fx: std::mem::replace(&mut self.fx, fx),
            is_dead: std::mem::replace(&mut self.is_dead, is_dead),
            declares: std::mem::replace(&mut self.declared, declared) > 0,
        };
        (result, aside)
    }

    /// Writes what was held back.
    pub(crate) fn put(&mut self, aside: &Aside) {
        if self.is_dead {
            return;
        }
        self.out.push_str(&aside.text);
        self.fx = self.fx.and(aside.fx);
        self.is_dead |= aside.is_dead;
        self.declared += u32::from(aside.declares);
    }

    /// Writes `head { … }`, or `head …` on one line.
    pub(crate) fn braces(&mut self, head: &str, body: &Aside) {
        if self.is_dead {
            return;
        }
        match body.single() {
            Some(line) if head.len() + line.len() + 2 * self.indent < 140 => {
                self.line(&format!("{head} {line}"))
            }
            _ => {
                let space = if head.is_empty() { "" } else { " " };
                self.line(&format!("{head}{space}{{"));
                self.out.push_str(&body.text);
                self.raw("}");
            }
        }
        self.fx = self.fx.and(body.fx);
    }

    /// Translates something that is one level deeper.
    pub(crate) fn inside<R>(&mut self, write: impl FnOnce(&mut Self) -> R) -> (R, Aside) {
        self.indent += 1;
        let result = self.aside(write);
        self.indent -= 1;
        result
    }

    // Variables ----------------------------------------------------------------------------------------------------------

    /// A new name for a temporary, and its key.
    pub(crate) fn temp(&mut self) -> (String, Key) {
        self.temps += 1;
        (format!("t{}", self.temps), Key::Temp(self.temps))
    }

    /// Declares a variable: gives its place, and what has to stand in front of that where it gets its first value.
    pub(crate) fn declare(&mut self, name: &str, key: Key, ty: &str) -> (String, String) {
        if self.choices.framed.contains(&key) {
            let place = format!("f->{name}");
            if let Some(task) = &mut self.task {
                task.fields.push((ty.to_owned(), name.to_owned()));
            }
            return (place, String::new());
        }
        self.declared += 1;
        let space = if ty.ends_with('*') { "" } else { " " };
        (name.to_owned(), format!("{ty}{space}"))
    }

    /// Whether a variable is in the frame of a task.
    pub(crate) fn is_framed(&self, key: Key) -> bool {
        self.choices.framed.contains(&key)
    }

    /// Notes that a variable is used now. When the body waited since it was made, it has to be in the frame.
    pub(crate) fn touch(&mut self, key: Key, born: u32) {
        if self.waits > born && !self.choices.framed.contains(&key) {
            self.learned.framed.insert(key);
        }
    }

    /// Makes something that has to be released at the end of the innermost scope.
    pub(crate) fn add_slot(&mut self, ty: TyId, place: String, key: Key, is_live: bool) -> usize {
        let id = self.slots.len();
        self.slots.push(Slot {
            ty,
            place,
            key,
            born: self.waits,
            is_live,
        });
        if let Some(scope) = self.scopes.last_mut() {
            scope.ends.push(End::Slot(id));
        }
        id
    }

    /// Writes a value into a new variable, to go on with that. The owner goes along.
    pub(crate) fn spill(&mut self, val: Val, ty: TyId) -> Val {
        self.spill_as(val, ty, false)
    }

    /// The same for a value that is used after waiting.
    pub(crate) fn spill_as(&mut self, val: Val, ty: TyId, waits: bool) -> Val {
        let layout = self.cx.layouts.get(ty);
        if val.own != Own::Lent && self.temp_key(&val, waits).is_some() {
            return val;
        }
        let (name, key) = self.temp();
        if waits {
            self.learned.framed.insert(key);
        }
        // What a lent value points to can still change.
        let fx = match val.own {
            Own::Lent | Own::Slot(_) => Fx {
                reads: val.fx.reads,
                sees: val.fx.sees,
                ..Fx::NONE
            },
            _ => Fx::NONE,
        };
        let points = val.own == Own::Lent && layout.is_aggregate() && val.is_place;
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        if points {
            let (place, head) = self.declare(&name, key, &format!("const {c_type} *"));
            self.stmt(&format!("{head}{place} = {}", address(&val.text)), val.fx);
            return Val::place(format!("*{place}"), Own::Lent, fx);
        }
        let (place, head) = self.declare(&name, key, &c_type);
        self.stmt(&format!("{head}{place} = {}", val.text), val.fx);
        let own = if let Own::Slot(_) = val.own {
            Own::Lent
        } else {
            val.own
        };
        Val::place(place, own, fx)
    }

    /// Writes a value into a variable that owns it and releases it at the end of the innermost scope, unless it is taken from there.
    pub(crate) fn hold(&mut self, val: Val, ty: TyId, waits: bool) -> Val {
        let layout = self.cx.layouts.get(ty);
        if matches!(val.own, Own::Given | Own::Plain)
            && let Some(key) = self.temp_key(&val, waits)
        {
            if !layout.counted {
                return val;
            }
            let slot = self.add_slot(ty, val.text.clone(), key, true);
            return Val {
                own: Own::Slot(slot),
                ..val
            };
        }
        let (name, key) = self.temp();
        if waits {
            self.learned.framed.insert(key);
        }
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        let val = self.owned(val, ty);
        let (place, head) = self.declare(&name, key, &c_type);
        self.stmt(&format!("{head}{place} = {}", val.text), val.fx);
        if !layout.counted {
            return Val::place(place, Own::Plain, Fx::NONE);
        }
        let slot = self.add_slot(ty, place.clone(), key, true);
        Val::place(place, Own::Slot(slot), Fx::NONE)
    }

    /// The key of the temporary that the value is in already, if it is one that nothing else uses.
    fn temp_key(&mut self, val: &Val, waits: bool) -> Option<Key> {
        if !val.is_place || !val.is_fixed() {
            return None;
        }
        let name = val.text.strip_prefix("f->").unwrap_or(&val.text);
        let key = Key::Temp(name.strip_prefix('t')?.parse().ok()?);
        (!waits || self.is_kept(&val.text, key)).then_some(key)
    }

    // Owners -------------------------------------------------------------------------------------------------------------

    /// Makes the value one that whoever gets it owns: takes it from its slot when it can, and otherwise adds an owner.
    pub(crate) fn owned(&mut self, val: Val, ty: TyId) -> Val {
        match val.own {
            Own::Plain | Own::Static | Own::Given => val,
            Own::Slot(id) if self.can_move(id) => {
                self.slots[id].is_live = false;
                Val {
                    own: Own::Given,
                    ..val
                }
            }
            Own::Slot(_) | Own::Lent => {
                let val = if self.cx.layouts.get(ty).is_aggregate() && !val.is_place {
                    self.spill(val, ty)
                } else {
                    val
                };
                let text = self.cx.copy(&mut self.needs, ty, &val.text);
                Val::given(text, val.fx)
            }
        }
    }

    fn can_move(&self, slot: usize) -> bool {
        let slot = &self.slots[slot];
        slot.is_live && !matches!(slot.key, Key::Local(id) if self.choices.no_move.contains(&id))
    }

    /// Makes the value one that is only looked at. A new value gets a variable that releases it at the end of the statement.
    pub(crate) fn lent(&mut self, val: Val, ty: TyId) -> Val {
        match val.own {
            Own::Given => {
                let val = self.hold(val, ty, false);
                Val {
                    own: Own::Lent,
                    ..val
                }
            }
            Own::Slot(_) => Val {
                own: Own::Lent,
                ..val
            },
            _ => val,
        }
    }

    /// Makes sure that the value has an address.
    pub(crate) fn placed(&mut self, val: Val, ty: TyId) -> Val {
        let val = self.lent(val, ty);
        if val.is_place {
            val
        } else {
            self.spill(val, ty)
        }
    }

    /// The same for a value that is asked more than once: what chooses or makes it runs only once.
    pub(crate) fn settled(&mut self, val: Val, ty: TyId) -> Val {
        let val = self.placed(val, ty);
        let is_made = [" ? ", "){"].iter().any(|part| val.text.contains(part));
        if val.pointer.is_none() && (is_made || val.fx.is_active()) {
            self.spill(val, ty)
        } else {
            val
        }
    }

    // Scopes -------------------------------------------------------------------------------------------------------------

    pub(crate) fn enter(&mut self) {
        self.scopes.push(Scope::default());
    }

    /// Ends the innermost scope: writes what has to happen then.
    pub(crate) fn leave(&mut self) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        if !self.is_dead {
            self.end(&scope.ends);
        }
        for end in &scope.ends {
            if let End::Slot(id) = end {
                self.slots[*id].is_live = false;
            }
        }
    }

    /// Whether the innermost scope has anything to do at its end.
    pub(crate) fn has_ends(&self) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| self.is_needed(&scope.ends))
    }

    fn is_needed(&self, ends: &[End]) -> bool {
        ends.iter().any(|end| match end {
            End::Slot(id) => self.slots[*id].is_live,
            End::Defer(_) | End::Frame => true,
            End::Call(_) => false,
        })
    }

    /// Writes what has to happen at the end of a scope, last first, without ending it.
    fn end(&mut self, ends: &[End<'p>]) {
        for end in ends.iter().rev() {
            match end {
                End::Slot(id) if self.slots[*id].is_live => self.release(*id),
                End::Slot(_) => {}
                End::Defer(body) => self.run_defer(body),
                End::Call(id) => self.drop_call(*id),
                End::Frame => {
                    let text = self.frame_end.clone().unwrap_or_default();
                    self.line(&text);
                }
            }
        }
    }

    /// Writes the end of a slot.
    fn release(&mut self, id: usize) {
        let slot = self.slots[id].clone();
        self.touch(slot.key, slot.born);
        if let Some(drop) = self.cx.drop(&mut self.needs, slot.ty, &slot.place) {
            self.line(&format!("{drop};"));
        }
    }

    fn run_defer(&mut self, body: &'p Expr) {
        let before = (
            self.slots.clone(),
            std::mem::replace(&mut self.ending, true),
            std::mem::take(&mut self.scopes),
        );
        let ((), aside) = self.inside(|f| f.eval_to(body, &Dest::None));
        self.ending = before.1;
        self.scopes = before.2;
        // A variable that had given its value away can have a new one now, which ends with its own scope.
        let after = std::mem::replace(&mut self.slots, before.0);
        for (slot, after) in self.slots.iter_mut().zip(after) {
            slot.is_live |= after.is_live;
        }
        let is_dead = aside.is_dead;
        if aside.declares {
            self.braces("", &aside);
        } else {
            let text = outdent(&aside.text);
            self.put(&Aside { text, ..aside });
        }
        self.is_dead |= is_dead;
    }

    /// Writes the ends of every scope from the innermost up to, but not including, the one at `depth`. What is alive then is only for what is
    /// written on this way out.
    pub(crate) fn end_until(&mut self, depth: usize) {
        for i in (depth..self.scopes.len()).rev() {
            let ends = self.scopes[i].ends.clone();
            self.end(&ends);
        }
    }

    /// Whether anything has to happen before the function is left.
    pub(crate) fn needs_end(&self, depth: usize) -> bool {
        self.scopes[depth..]
            .iter()
            .any(|scope| self.is_needed(&scope.ends))
    }

    /// Evaluates something whose temporaries end right behind it, unless the result needs them, which then gets a variable of its own.
    pub(crate) fn complete(&mut self, ty: TyId, evaluate: impl FnOnce(&mut Self) -> Val) -> Val {
        self.enter();
        let val = evaluate(self);
        self.settle(val, ty)
    }

    /// Whether a value is the same after the scopes from `depth` on have ended.
    pub(crate) fn survives(&self, val: &Val, depth: usize) -> bool {
        // Numbers in variables stay when what others own is released, but a `defer` can change them.
        let is_kept = || {
            val.own == Own::Plain
                && !val.fx.is_active()
                && !val.fx.sees
                && !self.scopes[depth..]
                    .iter()
                    .any(|s| s.ends.iter().any(|e| matches!(e, End::Defer(_))))
        };
        !val.reads_memory() && (val.is_fixed() || is_kept())
    }

    /// Ends the innermost scope, but not `val`.
    pub(crate) fn settle(&mut self, val: Val, ty: TyId) -> Val {
        if self.is_dead {
            self.leave();
            return val;
        }
        let mine = |f: &Self, id: usize| {
            f.scopes
                .last()
                .is_some_and(|s| s.ends.iter().any(|e| matches!(e, End::Slot(s) if *s == id)))
        };
        let val = match val.own {
            Own::Slot(id) if mine(self, id) => self.owned(val, ty),
            _ => val,
        };
        if !self.has_ends() {
            self.leave();
            return val;
        }
        let val = match val.own {
            Own::Lent | Own::Slot(_) => {
                let val = self.owned(val, ty);
                self.spill(val, ty)
            }
            _ if self.survives(&val, self.scopes.len().saturating_sub(1)) => val,
            _ => self.spill(val, ty),
        };
        self.leave();
        val
    }

    // Branches -----------------------------------------------------------------------------------------------------------

    /// Which slots are alive.
    pub(crate) fn alive(&self) -> Alive {
        self.slots.iter().map(|s| s.is_live).collect()
    }

    /// Goes back to an earlier state. Slots that were made since are over.
    pub(crate) fn set_alive(&mut self, alive: &Alive) {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            slot.is_live = alive.get(i) == Some(&true);
        }
    }

    /// Ends in each branch the slots that another branch gave away, so that they are in the same state behind all of them. Each branch is what it
    /// wrote and the slots that were alive at its end. `before` is how many slots there were before the branches.
    pub(crate) fn join(&mut self, before: usize, branches: &mut [(Aside, Alive)]) {
        let mut common: Option<Alive> = None;
        for (_, alive) in branches.iter().filter(|(aside, _)| !aside.is_dead) {
            common = Some(match common {
                None => alive[..before].to_vec(),
                Some(both) => both.iter().zip(alive).map(|(a, b)| *a && *b).collect(),
            });
        }
        let Some(common) = common else {
            self.is_dead = true;
            return;
        };
        for (aside, alive) in branches.iter_mut().filter(|(aside, _)| !aside.is_dead) {
            let extra: Vec<usize> = (0..before).filter(|i| alive[*i] && !common[*i]).collect();
            if !extra.is_empty() {
                let around = self.indent;
                self.indent = if aside.indent == 0 {
                    around + 1
                } else {
                    aside.indent
                };
                let ((), more) = self.aside(|f| extra.iter().rev().for_each(|id| f.release(*id)));
                self.indent = around;
                aside.text.push_str(&more.text);
            }
        }
        self.set_alive(&common);
    }

    /// Checks that a slot which was there before a loop is in the same state in each of its rounds. If not, its value isn't given away in the next
    /// round of the translation.
    pub(crate) fn same_as_before_loop(&mut self) {
        if self.is_dead {
            return;
        }
        let Some(before) = self.scopes.iter().rev().find_map(|s| s.loops.as_ref()) else {
            return;
        };
        for (slot, was_live) in self.slots.iter().zip(before) {
            if slot.is_live != *was_live
                && let Key::Local(id) = slot.key
            {
                self.learned.no_move.insert(id);
            }
        }
    }

    // Locals -------------------------------------------------------------------------------------------------------------

    /// A name for a local that no other variable of this body has.
    pub(crate) fn local_name(&mut self, id: LocalId) -> String {
        let name = self.locals[id].name.as_str();
        let name = if name.is_empty() {
            "it".into()
        } else {
            names::local(name)
        };
        self.names.unique(name)
    }

    /// The place of a local.
    pub(crate) fn var(&mut self, id: LocalId) -> Var {
        match &self.vars[id] {
            Some(var) => {
                let var = var.clone();
                self.touch_local(id, &var);
                var
            }
            None => {
                self.problem(
                    self.span,
                    format!("local {} is used before it is set", id.index()),
                );
                Var {
                    place: "0".into(),
                    slot: None,
                    born: self.waits,
                    is_pointer: false,
                    is_static: false,
                }
            }
        }
    }

    fn touch_local(&mut self, id: LocalId, var: &Var) {
        if self.waits <= var.born || self.choices.framed.contains(&Key::Local(id)) {
            return;
        }
        if var.is_pointer {
            // The frame can move, and nothing may point into it.
            self.learned.no_borrow.insert(id);
        } else {
            self.learned.framed.insert(Key::Local(id));
        }
    }

    /// Reads a local.
    pub(crate) fn read_local(&mut self, id: LocalId, e: &Expr) -> Val {
        if self.vars[id].is_none()
            && let Some(list) = self.part_as_list(id, self.locals[id].ty)
        {
            return list;
        }
        let var = self.var(id);
        let ty = self.locals[id].ty;
        let fx = Fx {
            reads: bit(id),
            ..Fx::NONE
        };
        let own = match var.slot {
            _ if !self.cx.layouts.get(ty).counted => Own::Plain,
            _ if var.is_static => Own::Static,
            Some(slot) if self.uses.is_last(e) && self.can_move(slot) => Own::Slot(slot),
            _ => Own::Lent,
        };
        Val::place(var.place, own, fx)
    }

    /// Asks for an item, for text that names it.
    pub fn need(&mut self, item: Item) {
        self.needs.add(item);
    }
}

/// Statements that were written aside.
#[derive(Clone, Debug, Default)]
pub(crate) struct Aside {
    /// How deep they stand; 0 when nothing was written.
    pub indent: usize,
    pub text: String,
    pub fx: Fx,
    /// What comes after them never runs.
    pub is_dead: bool,
    /// There are variables in them.
    pub declares: bool,
}

impl Aside {
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// The statement, when there is exactly one that can stand behind an `if` without braces.
    fn single(&self) -> Option<&str> {
        if self.declares {
            return None;
        }
        let mut lines = self.text.lines().filter(|line| !line.starts_with('\u{1}'));
        let line = lines.next()?.trim_start();
        let is_simple = !["if ", "for ", "while ", "case ", "else", "MOS_", "{"]
            .iter()
            .any(|start| line.starts_with(start));
        (lines.next().is_none() && is_simple).then_some(line)
    }
}

/// Takes one level of space away from each line.
fn outdent(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| line.strip_prefix("  ").unwrap_or(line))
        .collect()
}
