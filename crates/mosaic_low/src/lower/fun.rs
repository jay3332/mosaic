//! One function while it is lowered: its variables and who owns what, blocks, and the ways out of them.

use std::collections::{BTreeSet, HashMap, HashSet};

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::uses::{Changes, LocalUse, Uses};
use mosaic_ir::{Expr, Local, LocalId, TyId, TypeTable};

use super::{Low, Made, Res, Stop};
use crate::core::Core;
use crate::form::{
    Arg, Binary, Call, Callee, Compare, Convert, DataId, LayoutId, Name, Num, Op, Place, Stmt,
    StmtKind, Ty, Var, VarId,
};
use crate::layout::{Part, Parts};

/// Where a value is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum At {
    /// A number.
    Num(Arg),
    /// Anything larger.
    Mem(Place),
}

/// Who owns a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Own {
    /// Nothing in it is counted, or it is static.
    Plain,
    /// Somebody else, for long enough.
    Lent,
    /// This variable, and it has no other owners in it. They can be taken over.
    Has(VarId),
}

/// A value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Val {
    pub at: At,
    pub own: Own,
    /// The local that it is a part of. When that changes, the value isn't there any more.
    pub root: Option<LocalId>,
}

impl Val {
    pub fn num(arg: Arg) -> Self {
        Self {
            at: At::Num(arg),
            own: Own::Plain,
            root: None,
        }
    }
    pub fn place(place: Place, own: Own) -> Self {
        Self {
            at: At::Mem(place),
            own,
            root: None,
        }
    }
}

/// Where the value of an expression goes.
#[derive(Clone, Copy, Debug)]
pub(super) enum Dest {
    /// Nowhere.
    Drop,
    /// To this variable, which has no value yet.
    Var(VarId),
    /// To memory without a value, whose owner is somebody else.
    Place(Place),
}

/// Where a local is.
#[derive(Clone, Copy, Debug)]
pub(super) enum Home {
    Var(VarId),
    /// In something that a register points to.
    Place(Place),
}

/// What is known about a variable.
struct Info {
    /// The type whose owners it has.
    ty: TyId,
    local: Option<LocalId>,
}

/// The variables that own something. Even in a large function, there are few at a time.
type Full = BTreeSet<VarId>;

/// A part of the code whose variables end with it.
#[derive(Default)]
struct Scope<'p> {
    /// Variables with owners.
    vars: Vec<VarId>,
    /// Pieces of the stack, which others can use afterwards.
    pieces: Vec<VarId>,
    defers: Vec<&'p Expr>,
}

/// A block that can be left.
struct Label {
    depth: u32,
    scopes: usize,
    /// For each way out, the hole before it, and which variables are full there.
    exits: Vec<(usize, Full)>,
}

struct Round {
    label: usize,
    /// Which variables are full at the start of each round.
    start: Full,
}

/// One branch: its statements, which variables are full at its end, and whether nobody gets there.
pub(super) struct Branch {
    body: Vec<Stmt>,
    full: Full,
    is_dead: bool,
}

pub(super) struct Fun<'l, 'p> {
    pub low: &'l mut Low<'p>,
    uses: Option<&'l Uses<'p>>,
    pub vars: IndexVec<VarId, Var>,
    infos: IndexVec<VarId, Info>,
    full: Full,
    out: Vec<Stmt>,
    pub at: u32,
    /// Nobody gets here.
    pub is_dead: bool,
    homes: HashMap<LocalId, Home>,
    pub locals: Option<&'p IndexVec<LocalId, Local>>,
    scopes: Vec<Scope<'p>>,
    depth: u32,
    labels: Vec<Label>,
    rounds: Vec<Round>,
    /// Statements that come before a way out, when it is known what they are. An empty block with this number stands there until then.
    holes: Vec<Vec<Stmt>>,
    /// Locals that stay where they are, because a loop needs them again.
    stays: &'l HashSet<LocalId>,
    learned: HashSet<LocalId>,
    /// Pieces of the stack that nobody uses.
    unused: HashMap<(LayoutId, u32, bool), Vec<VarId>>,
    /// What function values on the stack borrow from locals: the piece with the value, and its captures.
    pub borrowed: HashMap<VarId, Vec<(Val, TyId)>>,
    /// The type of the result, and where it goes if it is no number.
    pub result: Option<(TyId, Option<Place>)>,
}

impl<'l, 'p> Fun<'l, 'p> {
    pub fn new(
        low: &'l mut Low<'p>,
        uses: Option<&'l Uses<'p>>,
        stays: &'l HashSet<LocalId>,
    ) -> Self {
        Self {
            low,
            uses,
            vars: IndexVec::new(),
            infos: IndexVec::new(),
            full: Full::new(),
            out: Vec::new(),
            at: 0,
            is_dead: false,
            homes: HashMap::new(),
            locals: None,
            scopes: vec![Scope::default()],
            depth: 0,
            labels: Vec::new(),
            rounds: Vec::new(),
            holes: Vec::new(),
            stays,
            learned: HashSet::new(),
            unused: HashMap::new(),
            borrowed: HashMap::new(),
            result: None,
        }
    }

    /// The function, and the locals that have to stay when it is lowered again.
    pub fn end(mut self) -> (IndexVec<VarId, Var>, Vec<Stmt>, HashSet<LocalId>) {
        let mut body = std::mem::take(&mut self.out);
        fill(&mut body, &mut self.holes);
        (self.vars, body, self.learned)
    }

    pub fn missing<T>(&self, what: impl Into<String>) -> Res<T> {
        Err(Stop {
            what: what.into(),
            at: self.at,
        })
    }

    /// Sets the place in the source for what comes next, and gives the last one.
    pub fn go_to(&mut self, span: Span) -> u32 {
        let at = self.low.at(span);
        // Code that the compiler made has no place of its own.
        let at = if at == 0 { self.at } else { at };
        std::mem::replace(&mut self.at, at)
    }

    /// Makes sure that values of a type can be handled.
    pub fn known(&mut self, ty: TyId) -> Res<()> {
        match self.low.missing_in(ty) {
            Some(what) => self.missing(what),
            None => Ok(()),
        }
    }

    // What expressions use and change -------------------------------------------------------------------------------------

    pub fn changes(&self, e: &Expr) -> Changes {
        self.uses.map_or_else(Changes::everything, |u| u.changes(e))
    }
    pub fn local_use(&self, id: LocalId) -> LocalUse {
        self.uses.map_or(
            LocalUse {
                is_changed: true,
                is_captured: true,
                borrows: false,
            },
            |u| u.local(id),
        )
    }
    pub fn outlives(&self, e: &Expr) -> bool {
        self.uses.is_none_or(|u| u.outlives(e))
    }
    pub fn is_last(&self, e: &Expr, id: LocalId) -> bool {
        !self.stays.contains(&id) && self.uses.is_some_and(|u| u.is_last(e))
    }

    // Statements ---------------------------------------------------------------------------------------------------------

    pub fn push(&mut self, kind: StmtKind) {
        if !self.is_dead {
            self.out.push(Stmt { at: self.at, kind });
        }
    }

    /// The statements that `go` writes.
    fn within<R>(&mut self, go: impl FnOnce(&mut Self) -> R) -> (Vec<Stmt>, R) {
        let outer = std::mem::take(&mut self.out);
        let result = go(self);
        (std::mem::replace(&mut self.out, outer), result)
    }

    fn var(&mut self, ty: Ty, owns: bool, of: TyId) -> VarId {
        self.infos.push(Info {
            ty: of,
            local: None,
        });
        self.vars.push(Var {
            name: None,
            ty,
            owns,
        })
    }

    /// A parameter, which comes before all other variables.
    pub fn param(&mut self, ty: Ty, owns: bool, of: TyId) -> VarId {
        let var = self.var(ty, owns, of);
        if owns {
            self.full.insert(var);
            self.scope().vars.push(var);
        }
        var
    }

    /// A variable for a number that has no owner.
    pub fn register(&mut self, num: Num) -> VarId {
        self.var(Ty::Num(num), false, TypeTable::VOID)
    }

    pub fn set(&mut self, var: VarId, op: Op) {
        self.push(StmtKind::Set(var, op));
    }

    /// A number that something gives, without an owner.
    pub fn get(&mut self, num: Num, op: Op) -> Arg {
        let var = self.register(num);
        self.set(var, op);
        Arg::Var(var)
    }

    /// An owner that something gives, in a variable that ends with this part of the code.
    pub fn owned(&mut self, ty: TyId, op: Op) -> VarId {
        let num = self.low.types.num(ty).unwrap_or(Num::Ptr);
        let var = self.var(Ty::Num(num), true, ty);
        self.scope().vars.push(var);
        self.set(var, op);
        self.full.insert(var);
        var
    }

    pub fn load(&mut self, num: Num, place: Place) -> Arg {
        self.get(num, Op::Load(num, place))
    }
    pub fn store(&mut self, num: Num, place: Place, arg: Arg) {
        self.push(StmtKind::Store(num, place, arg));
    }
    pub fn compare(&mut self, how: Compare, num: Num, a: Arg, b: Arg) -> Arg {
        self.get(Num::I8, Op::Compare(how, num, a, b))
    }
    pub fn binary(&mut self, how: Binary, num: Num, a: Arg, b: Arg) -> Arg {
        self.get(num, Op::Binary(how, num, a, b))
    }
    pub fn convert(&mut self, how: Convert, from: Num, to: Num, a: Arg) -> Arg {
        self.get(to, Op::Convert(how, from, to, a))
    }
    pub fn not(&mut self, a: Arg) -> Arg {
        self.binary(Binary::Xor, Num::I8, a, Arg::Int(1))
    }

    pub const fn core(to: Core, args: Vec<Arg>) -> Call {
        Call {
            to: Callee::Core(to),
            args,
        }
    }
    /// Calls a function of the core that gives nothing.
    pub fn run(&mut self, to: Core, args: Vec<Arg>) {
        self.push(StmtKind::Call(Self::core(to, args)));
    }
    /// Calls a function of the core that gives a number.
    pub fn ask(&mut self, to: Core, args: Vec<Arg>) -> Arg {
        let num = to.sign().and_then(|s| s.result).map_or(Num::Ptr, |r| r.num);
        self.get(num, Op::Call(Self::core(to, args)))
    }
    /// Calls a function that is made here.
    pub fn made(&mut self, made: Made, args: Vec<Arg>) -> Call {
        let to = Callee::Func(self.low.make(made));
        Call { to, args }
    }

    /// Stops the program if a condition holds, or always.
    pub fn stop(&mut self, when: Option<Arg>, how: Core, args: Vec<Arg>) {
        self.push(StmtKind::Stop {
            when,
            how: Self::core(how, args),
        });
        self.is_dead |= when.is_none();
    }

    pub const fn data(id: DataId) -> Arg {
        Arg::Of(Name::Data(id))
    }
    pub const fn of_core(core: Core) -> Arg {
        Arg::Of(Name::Core(core))
    }

    /// The address of a place, in a register.
    pub fn address(&mut self, place: Place) -> Arg {
        if place.at == 0 && place.index.is_none() {
            return place.base;
        }
        self.get(Num::Ptr, Op::Address(place))
    }

    // Scopes and pieces of the stack -------------------------------------------------------------------------------------

    fn scope(&mut self) -> &mut Scope<'p> {
        self.scopes.last_mut().expect("a scope")
    }

    /// Runs `go`, and ends the variables that it made.
    pub fn scoped<R>(&mut self, go: impl FnOnce(&mut Self) -> Res<R>) -> Res<R> {
        self.scopes.push(Scope::default());
        let result = go(self)?;
        self.finish(self.scopes.len() - 1)?;
        let scope = self.scopes.pop().expect("the scope from above");
        for piece in scope.pieces {
            if let Ty::In(layout, count) = self.vars[piece].ty {
                self.infos[piece].local = None;
                (self
                    .unused
                    .entry((layout, count, self.vars[piece].owns))
                    .or_default())
                .push(piece);
            }
        }
        Ok(result)
    }

    /// Runs what a scope has to do at its end.
    fn finish(&mut self, scope: usize) -> Res<()> {
        for i in (0..self.scopes[scope].defers.len()).rev() {
            if self.is_dead {
                return Ok(());
            }
            let defer = self.scopes[scope].defers[i];
            let at = self.at;
            self.scoped(|f| f.eval_to(defer, Dest::Drop))?;
            self.at = at;
        }
        for i in (0..self.scopes[scope].vars.len()).rev() {
            let var = self.scopes[scope].vars[i];
            self.release(var);
        }
        Ok(())
    }

    pub fn defer(&mut self, e: &'p Expr) {
        // The scope of the statement is inside of that of the block.
        let block = self.scopes.len() - 2;
        self.scopes[block].defers.push(e);
    }

    /// Ends all scopes from the innermost up to one, before something leaves them.
    pub fn unwind(&mut self, to: usize) -> Res<()> {
        (to..self.scopes.len())
            .rev()
            .try_for_each(|i| self.finish(i))
    }

    /// `return`, with a result that was taken already.
    pub fn give_back(&mut self, result: Option<Arg>) -> Res<()> {
        self.unwind(0)?;
        self.push(StmtKind::Return(result));
        self.is_dead = true;
        Ok(())
    }

    /// A piece of the stack for some values in a row.
    pub fn piece_of(&mut self, layout: LayoutId, count: u32, owns: bool, of: TyId) -> VarId {
        let reused = (self.unused.get_mut(&(layout, count, owns))).and_then(Vec::pop);
        let var = match reused {
            Some(var) => {
                self.infos[var].ty = of;
                var
            }
            None => self.var(Ty::In(layout, count), owns, of),
        };
        self.scope().pieces.push(var);
        if owns {
            self.scope().vars.push(var);
        }
        var
    }

    /// A piece of the stack for a value, which has no owners yet.
    pub fn piece(&mut self, ty: TyId) -> VarId {
        let layout = self.low.types.of(ty);
        let owns = self.low.types.counted(ty);
        self.piece_of(layout, 1, owns, ty)
    }

    /// Room for a number that something changes by its address.
    pub fn slot(&mut self, num: Num) -> VarId {
        let layout = self.low.types.of_num(num);
        self.piece_of(layout, 1, false, TypeTable::VOID)
    }

    pub fn full(&mut self, var: VarId) {
        if self.vars[var].owns && !self.is_dead {
            self.push(StmtKind::Full(var));
            self.full.insert(var);
        }
    }
    /// Notes that a call filled a variable.
    pub fn filled(&mut self, var: VarId) {
        if self.vars[var].owns && !self.is_dead {
            self.full.insert(var);
        }
    }
    pub fn empty(&mut self, var: VarId) {
        if self.vars[var].owns && !self.is_dead {
            self.push(StmtKind::Empty(var));
            self.full.remove(&var);
        }
    }

    // Branches and ways out ----------------------------------------------------------------------------------------------

    /// Lowers one branch from the state that is there now, which stays as it is.
    pub fn branch(&mut self, go: impl FnOnce(&mut Self) -> Res<()>) -> Res<Branch> {
        let (start, was_dead, at) = (self.full.clone(), self.is_dead, self.at);
        let (body, result) = self.within(go);
        result?;
        let branch = Branch {
            body,
            full: std::mem::replace(&mut self.full, start),
            is_dead: self.is_dead,
        };
        (self.is_dead, self.at) = (was_dead, at);
        Ok(branch)
    }

    /// Goes on behind branches, with what is full after all of them. The others release it.
    fn join(&mut self, branches: &mut [Branch]) {
        let mut target: Option<Full> = None;
        for branch in branches.iter().filter(|b| !b.is_dead) {
            target = Some(match target {
                None => branch.full.clone(),
                Some(all) => &all & &branch.full,
            });
        }
        let Some(target) = target else {
            self.is_dead = true;
            return;
        };
        for branch in branches.iter_mut().filter(|b| !b.is_dead) {
            if branch.full == target {
                continue;
            }
            self.full = std::mem::take(&mut branch.full);
            let body = std::mem::take(&mut branch.body);
            let (body, ()) = self.within(|f| {
                f.out = body;
                f.release_beside(&target);
            });
            branch.body = body;
        }
        self.full = target;
    }

    /// Releases every variable that isn't full in `target`.
    fn release_beside(&mut self, target: &Full) {
        let others = &self.full - target;
        for var in others.into_iter().rev() {
            self.release(var);
        }
    }

    /// `if test { a } else { b }`
    pub fn choose(&mut self, test: Arg, mut a: Branch, mut b: Branch) {
        if self.is_dead {
            return;
        }
        let mut both = [
            std::mem::replace(&mut a, Branch::EMPTY),
            std::mem::replace(&mut b, Branch::EMPTY),
        ];
        self.join(&mut both);
        let [a, b] = both;
        let is_dead = std::mem::take(&mut self.is_dead);
        if !a.body.is_empty() || !b.body.is_empty() {
            self.push(StmtKind::If(test, a.body, b.body));
        }
        self.is_dead = is_dead;
    }

    pub fn if_else(
        &mut self,
        test: Arg,
        a: impl FnOnce(&mut Self) -> Res<()>,
        b: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        let a = self.branch(a)?;
        let b = self.branch(b)?;
        self.choose(test, a, b);
        Ok(())
    }
    pub fn when(&mut self, test: Arg, a: impl FnOnce(&mut Self) -> Res<()>) -> Res<()> {
        self.if_else(test, a, |_| Ok(()))
    }

    /// The branch behind the number that `on` is, or else the last one. Without a last one, the number is always there.
    pub fn switch(&mut self, on: Arg, num: Num, cases: Vec<(Vec<i64>, Branch)>, other: Branch) {
        if self.is_dead {
            return;
        }
        let (numbers, mut branches): (Vec<_>, Vec<_>) = cases.into_iter().unzip();
        branches.push(other);
        self.join(&mut branches);
        let is_dead = std::mem::take(&mut self.is_dead);
        let other = branches.pop().expect("the last one").body;
        let cases = numbers
            .into_iter()
            .zip(branches.into_iter().map(|b| b.body))
            .collect();
        self.push(StmtKind::Switch(on, num, cases, other));
        self.is_dead = is_dead;
    }

    /// Statements that can be left through the label that `go` gets.
    pub fn block(&mut self, go: impl FnOnce(&mut Self, usize) -> Res<()>) -> Res<()> {
        if self.is_dead {
            return Ok(());
        }
        let label = self.open();
        let (body, result) = self.within(|f| go(f, label));
        result?;
        let rest = Branch {
            body,
            full: self.full.clone(),
            is_dead: self.is_dead,
        };
        let body = self.close(rest);
        let is_dead = std::mem::take(&mut self.is_dead);
        if !body.is_empty() {
            self.push(StmtKind::Block(body));
        }
        self.is_dead = is_dead;
        Ok(())
    }

    fn open(&mut self) -> usize {
        self.depth += 1;
        self.labels.push(Label {
            depth: self.depth,
            scopes: self.scopes.len(),
            exits: Vec::new(),
        });
        self.labels.len() - 1
    }

    /// Goes on behind the innermost label. `rest` comes there without leaving. Gives its statements.
    fn close(&mut self, rest: Branch) -> Vec<Stmt> {
        self.depth -= 1;
        let label = self.labels.pop().expect("a label");
        let (mut holes, mut branches) = (Vec::new(), vec![rest]);
        for (hole, full) in label.exits {
            holes.push(hole);
            branches.push(Branch {
                body: Vec::new(),
                full,
                is_dead: false,
            });
        }
        self.is_dead = false;
        self.join(&mut branches);
        let mut bodies = branches.into_iter().map(|b| b.body);
        let rest = bodies.next().expect("the rest");
        for (hole, body) in holes.into_iter().zip(bodies) {
            self.holes[hole] = body;
        }
        rest
    }

    /// Goes to the end of a block or loop.
    pub fn leave(&mut self, label: usize) -> Res<()> {
        self.unwind(self.labels[label].scopes)?;
        if self.is_dead {
            return Ok(());
        }
        let hole = self.holes.len();
        self.holes.push(Vec::new());
        self.out.push(Stmt {
            at: hole as u32,
            kind: StmtKind::Block(Vec::new()),
        });
        let full = self.full.clone();
        self.labels[label].exits.push((hole, full));
        self.push(StmtKind::Leave(self.depth - self.labels[label].depth));
        self.is_dead = true;
        Ok(())
    }

    /// Runs `go` with the numbers from 0 to one less than `count`.
    pub fn count_to(&mut self, count: Arg, go: impl FnOnce(&mut Self, Arg) -> Res<()>) -> Res<()> {
        let i = self.register(Num::I32);
        self.set(i, Op::Is(Arg::Int(0)));
        self.repeat(
            |f, label| {
                let is_more = f.compare(Compare::LessUnsigned, Num::I32, Arg::Var(i), count);
                f.unless(is_more, label)?;
                go(f, Arg::Var(i))
            },
            |f| {
                f.set(
                    i,
                    Op::Binary(Binary::Add, Num::I32, Arg::Var(i), Arg::Int(1)),
                );
                Ok(())
            },
        )
    }

    /// Goes to the end of a block unless a condition holds.
    pub fn unless(&mut self, test: Arg, label: usize) -> Res<()> {
        self.if_else(test, |_| Ok(()), |f| f.leave(label))
    }

    /// Statements that run until something leaves them through the label that `body` gets, and `next` after each round.
    pub fn repeat(
        &mut self,
        body: impl FnOnce(&mut Self, usize) -> Res<()>,
        next: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        if self.is_dead {
            return Ok(());
        }
        let label = self.open();
        let start = self.full.clone();
        self.rounds.push(Round {
            label,
            start: start.clone(),
        });
        let (body, result) = self.within(|f| {
            body(f, label)?;
            f.end_round();
            Ok(())
        });
        result?;
        self.rounds.pop();
        self.full.clone_from(&start);
        self.is_dead = false;
        let (next, result) = self.within(next);
        result?;
        self.is_dead = true;
        self.close(Branch {
            body: Vec::new(),
            full: start,
            is_dead: true,
        });
        let is_dead = std::mem::take(&mut self.is_dead);
        self.push(StmtKind::Loop { body, next });
        self.is_dead = is_dead;
        Ok(())
    }

    /// Brings the variables from outside of the loop into the state that they had before its first round.
    fn end_round(&mut self) {
        if self.is_dead {
            return;
        }
        let start = self.rounds.last().expect("a loop").start.clone();
        for var in start.difference(&self.full) {
            let local = self.infos[*var].local;
            self.learned
                .insert(local.expect("only locals are given away in a loop"));
        }
        self.release_beside(&start);
    }

    /// `break`
    pub fn break_loop(&mut self) -> Res<()> {
        let label = self.rounds.last().expect("a loop").label;
        self.leave(label)
    }

    /// `continue`
    pub fn next_round(&mut self) -> Res<()> {
        let label = self.rounds.last().expect("a loop").label;
        self.unwind(self.labels[label].scopes)?;
        self.end_round();
        self.push(StmtKind::Continue(self.depth - self.labels[label].depth));
        self.is_dead = true;
        Ok(())
    }

    // Owners -------------------------------------------------------------------------------------------------------------

    /// What frees a block that has no owner any more.
    fn free(&mut self, block: Arg, ty: TyId) -> Call {
        use mosaic_c::types::layout::Repr;
        match *self.low.types.repr(ty) {
            Repr::OptPointer(of) => self.free(block, of),
            Repr::Str => Self::core(Core::mosc_str_free, vec![block]),
            Repr::List(of) => {
                let kind = Self::data(self.low.kind(of));
                Self::core(Core::mos_list_free, vec![block, kind])
            }
            Repr::Map(..) | Repr::Set(_) => {
                let kind = Self::data(self.low.map_kind(ty));
                Self::core(Core::mos_map_free, vec![block, kind])
            }
            Repr::OptBox(of) => self.free_box(block, of),
            _ => Self::core(Core::mos_fn_free, vec![block]),
        }
    }
    fn free_box(&mut self, block: Arg, of: TyId) -> Call {
        let free = Arg::Of(Name::Func(self.low.make(Made::FreeBox(of))));
        Self::core(Core::mos_free_deep, vec![block, Arg::Int(0), free])
    }

    /// Ends what a variable owns, if there is something.
    pub fn release(&mut self, var: VarId) {
        if self.is_dead || !self.full.contains(&var) {
            return;
        }
        let ty = self.infos[var].ty;
        if let Ty::Num(_) = self.vars[var].ty {
            let free = self.free(Arg::Var(var), ty);
            self.push(StmtKind::Release {
                block: var,
                may_be_null: self.low.types.may_be_null(ty),
                free,
            });
            self.full.remove(&var);
        } else {
            self.drop_at(Place::new(Arg::Var(var), 0), ty);
            self.empty(var);
        }
    }

    /// Ends the owners of a value in memory.
    pub fn drop_at(&mut self, place: Place, ty: TyId) {
        if !self.low.types.counted(ty) {
            return;
        }
        if let Some(num) = self.low.types.num(ty) {
            let block = self.owned(ty, Op::Load(num, place));
            self.release(block);
        } else {
            let address = self.address(place);
            let call = self.made(Made::Drop(ty), vec![address]);
            self.push(StmtKind::Call(call));
        }
    }

    /// An owner in a variable that somebody takes over at once.
    pub fn block_of(&mut self, op: Op) -> VarId {
        let var = self.var(Ty::Num(Num::Ptr), true, TypeTable::VOID);
        self.set(var, op);
        var
    }

    /// Ends the owner of a box in memory.
    pub fn drop_box(&mut self, place: Place, of: TyId) {
        let block = self.block_of(Op::Load(Num::Ptr, place));
        let free = self.free_box(Arg::Var(block), of);
        self.push(StmtKind::Release {
            block,
            may_be_null: false,
            free,
        });
    }

    /// Adds an owner to a block, which goes to a place that has it already.
    pub fn keep_block(&mut self, block: Arg, may_be_null: bool) {
        let var = self.block_of(Op::Keep { block, may_be_null });
        self.push(StmtKind::Empty(var));
    }

    /// Adds an owner to everything in a value in memory.
    pub fn keep_at(&mut self, place: Place, ty: TyId) {
        if !self.low.types.counted(ty) {
            return;
        }
        if let Some(num) = self.low.types.num(ty) {
            let block = self.load(num, place);
            self.keep_block(block, self.low.types.may_be_null(ty));
        } else {
            let address = self.address(place);
            let call = self.made(Made::Keep(ty), vec![address]);
            self.push(StmtKind::Call(call));
        }
    }

    /// What a value of a type in memory is.
    pub fn read(&mut self, place: Place, ty: TyId, own: Own) -> Val {
        let own = if self.low.types.counted(ty) {
            own
        } else {
            Own::Plain
        };
        match self.low.types.num(ty) {
            Some(num) => {
                let arg = self.load(num, place);
                Val {
                    at: At::Num(arg),
                    own,
                    root: None,
                }
            }
            None => Val::place(place, own),
        }
    }

    /// A value that has just been made in a variable.
    pub fn fresh(&self, var: VarId) -> Val {
        let own = if self.vars[var].owns || matches!(self.vars[var].ty, Ty::In(..)) {
            Own::Has(var)
        } else {
            Own::Plain
        };
        Val {
            at: match self.vars[var].ty {
                Ty::Num(_) => At::Num(Arg::Var(var)),
                _ => At::Mem(Place::new(Arg::Var(var), 0)),
            },
            own,
            root: None,
        }
    }

    /// A number together with an owner of it, for whoever wants one.
    pub fn take(&mut self, val: Val, ty: TyId) -> Arg {
        let At::Num(arg) = val.at else {
            unreachable!("only numbers are taken")
        };
        // What isn't counted here is static. It gets an owner anyway if nobody can see that.
        let own = match (val.own, arg) {
            (Own::Plain, Arg::Var(_)) if self.low.types.counted(ty) => Own::Lent,
            (own, _) => own,
        };
        match own {
            Own::Plain => arg,
            Own::Has(var) if !self.vars[var].owns => arg,
            Own::Has(var) => {
                self.full.remove(&var);
                Arg::Give(var)
            }
            Own::Lent => {
                let may_be_null = self.low.types.may_be_null(ty);
                let var = self.owned(
                    ty,
                    Op::Keep {
                        block: arg,
                        may_be_null,
                    },
                );
                self.full.remove(&var);
                Arg::Give(var)
            }
        }
    }

    /// The address of a value whose owners go to whoever gets it.
    pub fn give(&mut self, var: VarId) -> Arg {
        self.full.remove(&var);
        if self.vars[var].owns {
            Arg::Give(var)
        } else {
            Arg::Var(var)
        }
    }

    /// Writes a value with its owners to memory that has none.
    pub fn put(&mut self, place: Place, val: Val, ty: TyId) {
        match (val.at, self.low.types.num(ty)) {
            (At::Num(_), Some(num)) => {
                let arg = self.take(val, ty);
                self.store(num, place, arg);
            }
            (At::Mem(from), _) => {
                let of = self.low.types.of(ty);
                self.push(StmtKind::Copy {
                    to: place,
                    from,
                    of,
                });
                match val.own {
                    Own::Has(var) => self.empty(var),
                    Own::Lent => self.keep_at(place, ty),
                    Own::Plain => {}
                }
            }
            (At::Num(_), None) => unreachable!("a large value in a register"),
        }
    }

    /// Gives a variable its value.
    pub fn fill_var(&mut self, var: VarId, val: Val, ty: TyId) {
        if let Ty::Num(_) = self.vars[var].ty {
            let arg = self.take(val, ty);
            self.set(var, Op::Is(arg));
            self.filled(var);
        } else {
            self.put(Place::new(Arg::Var(var), 0), val, ty);
            self.full(var);
        }
    }

    /// Gives a variable, whose value was given away, what `op` made out of it.
    pub fn refill(&mut self, var: VarId, op: Op) {
        self.set(var, op);
        self.filled(var);
    }

    /// The same value in a variable of its own, with its owners.
    pub fn hold(&mut self, val: Val, ty: TyId) -> Val {
        if let (At::Num(_), Own::Plain) = (val.at, val.own) {
            return Val { root: None, ..val };
        }
        let var = self.new_var(ty);
        self.fill_var(var, val, ty);
        self.fresh(var)
    }

    /// A variable for a value of a type, which has none yet.
    pub fn new_var(&mut self, ty: TyId) -> VarId {
        match self.low.types.num(ty) {
            Some(num) => {
                let owns = self.low.types.counted(ty);
                let var = self.var(Ty::Num(num), owns, ty);
                if owns {
                    self.scope().vars.push(var);
                }
                var
            }
            None => self.piece(ty),
        }
    }

    /// The value in a piece of the stack that `at` is the address of: that of a value in memory, or of a copy of a number.
    pub fn pointer(&mut self, val: Val, ty: TyId) -> Arg {
        match val.at {
            At::Mem(place) => self.address(place),
            At::Num(arg) => {
                let num = self.low.types.num(ty).expect("a number");
                let slot = self.slot(num);
                self.store(num, Place::new(Arg::Var(slot), 0), arg);
                Arg::Var(slot)
            }
        }
    }

    /// Gives a value to a place.
    pub fn deliver(&mut self, val: Val, ty: TyId, dest: Dest) {
        match dest {
            Dest::Drop => {}
            Dest::Var(var) => self.fill_var(var, val, ty),
            Dest::Place(place) => self.put(place, val, ty),
        }
    }

    // Locals -------------------------------------------------------------------------------------------------------------

    pub fn local_ty(&self, id: LocalId) -> TyId {
        self.locals.expect("a function with locals")[id].ty
    }

    fn name_local(&mut self, var: VarId, id: LocalId) {
        let name = self.locals.expect("a function with locals")[id].name;
        self.infos[var].local = Some(id);
        if self.vars[var].name.is_none() && name != Symbol::EMPTY {
            self.vars[var].name = Some(name);
        }
    }

    pub fn set_home(&mut self, id: LocalId, home: Home) {
        if let Home::Var(var) = home {
            self.name_local(var, id);
        }
        self.homes.insert(id, home);
    }
    pub fn home(&self, id: LocalId) -> Home {
        self.homes[&id]
    }

    /// Gives a new local its value. Its variable belongs to the scope with the number `scope`. `stays` says that nothing takes the value away
    /// as long as [`LocalUse::borrows`] promises.
    pub fn bind(&mut self, id: LocalId, val: Val, scope: usize, stays: bool) {
        let ty = self.local_ty(id);
        if let Own::Has(var) = val.own
            && self.infos[var].local.is_none()
            && self.fresh(var).at == val.at
        {
            // It is the only one that uses this variable from now on. If one of the two types can be `none`, the variable can.
            if self.low.types.may_be_null(ty) {
                self.infos[var].ty = ty;
            }
            for from in scope..self.scopes.len() {
                let of = &mut self.scopes[from];
                if let Some(i) = of.vars.iter().position(|v| *v == var) {
                    of.vars.remove(i);
                    self.scopes[scope].vars.push(var);
                }
                let of = &mut self.scopes[from];
                if let Some(i) = of.pieces.iter().position(|v| *v == var) {
                    of.pieces.remove(i);
                    self.scopes[scope].pieces.push(var);
                }
            }
            return self.set_home(id, Home::Var(var));
        }
        let has_no_owner = !matches!(val.own, Own::Has(_));
        if stays && has_no_owner && self.local_use(id).borrows && !self.local_use(id).is_changed {
            match val.at {
                At::Num(arg) if val.own == Own::Lent => {
                    let var = self.register(Num::Ptr);
                    self.set(var, Op::Is(arg));
                    return self.set_home(id, Home::Var(var));
                }
                At::Mem(place) => {
                    let layout = self.low.types.of(ty);
                    let var = self.var(Ty::At(layout), false, ty);
                    self.set(var, Op::Address(place));
                    return self.set_home(id, Home::Var(var));
                }
                At::Num(_) => {}
            }
        }
        let var = self.declare(id, scope);
        self.fill_var(var, val, ty);
    }

    /// Makes the variable of a local that gets its value later.
    pub fn declare(&mut self, id: LocalId, scope: usize) -> VarId {
        let ty = self.local_ty(id);
        let inner = self.scopes.split_off(scope + 1);
        let var = self.new_var(ty);
        self.scopes.extend(inner);
        self.set_home(id, Home::Var(var));
        var
    }

    /// The number of the scope around the innermost one.
    pub fn around(&self) -> usize {
        self.scopes.len() - 2
    }
    pub fn innermost(&self) -> usize {
        self.scopes.len() - 1
    }

    // Parts of values ----------------------------------------------------------------------------------------------------

    /// A part of a value in memory, without its owner.
    pub fn part(&mut self, whole: Place, part: Part, own: Own, root: Option<LocalId>) -> Val {
        let mut place = whole.plus(part.at);
        if part.boxed {
            let block = self.load(Num::Ptr, place);
            place = Place::new(block, self.low.types.boxed(part.ty).0 as i32);
        }
        let own = if own == Own::Plain { own } else { Own::Lent };
        let val = self.read(place, part.ty, own);
        Val { root, ..val }
    }

    /// The parts of an enum's case.
    pub fn case_parts(&self, ty: TyId, case: u32) -> Vec<Part> {
        match self.low.types.parts(ty) {
            Parts::Cases(_, mut cases) => cases.swap_remove(case as usize),
            _ => Vec::new(),
        }
    }
}

impl Branch {
    pub const EMPTY: Self = Self {
        body: Vec::new(),
        full: Full::new(),
        is_dead: false,
    };
}

/// Puts the statements where their holes are.
fn fill(stmts: &mut Vec<Stmt>, holes: &mut [Vec<Stmt>]) {
    let mut i = 0;
    while i < stmts.len() {
        let hole = match &mut stmts[i].kind {
            StmtKind::Block(body) if body.is_empty() => Some(stmts[i].at as usize),
            StmtKind::Block(body) => {
                fill(body, holes);
                None
            }
            StmtKind::If(_, a, b) | StmtKind::Loop { body: a, next: b } => {
                fill(a, holes);
                fill(b, holes);
                None
            }
            StmtKind::Switch(_, _, cases, other) => {
                cases.iter_mut().for_each(|(_, body)| fill(body, holes));
                fill(other, holes);
                None
            }
            _ => None,
        };
        match hole {
            Some(hole) => {
                let body = std::mem::take(&mut holes[hole]);
                let count = body.len();
                stmts.splice(i..=i, body);
                i += count;
            }
            None => i += 1,
        }
    }
}
