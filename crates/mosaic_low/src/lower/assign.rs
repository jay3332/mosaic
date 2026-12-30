//! Assignments, and the way down to a part of a variable.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{BinaryOp, Expr, ExprKind, LocalId, Place as Path, PlaceRoot, PlaceStep, TyId};

use super::Res;
use super::fun::{At, Fun, Home, Own, Val};
use crate::core::Core;
use crate::form::{Arg, Compare, Num, Op, Place, VarId};
use crate::layout::Parts;

/// A place whose indexes and keys were evaluated.
pub(super) struct Target {
    pub root: LocalId,
    steps: Vec<Step>,
}

#[derive(Clone, Copy)]
enum Step {
    Field(u32),
    Index(Arg),
    Key(Val, TyId),
}

/// The end of a way down.
#[derive(Clone, Copy)]
pub(super) enum End {
    /// A variable in a register.
    Var(VarId),
    Place(Place),
}

/// Whether evaluating an expression can do nothing except stop the program.
fn is_quiet(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::Local(_) => true,
        ExprKind::Field(of, _) | ExprKind::Unary(_, of) => is_quiet(of),
        ExprKind::Binary(_, a, b) => is_quiet(a) && is_quiet(b),
        _ => false,
    }
}

/// Whether an expression only reads a place without an index.
fn reads_place(e: &Expr, place: &Path) -> bool {
    let mut e = e;
    for step in place.path.iter().rev() {
        match (step, &e.kind) {
            (PlaceStep::Field(i), ExprKind::Field(of, j)) if i == j => e = of,
            _ => return false,
        }
    }
    matches!((&e.kind, place.root), (ExprKind::Local(a), PlaceRoot::Local(b)) if *a == b)
}

impl<'p> Fun<'_, 'p> {
    /// Evaluates the indexes and keys of a place, and then other values.
    pub fn target(
        &mut self,
        place: &'p Path,
        others: &[(&'p Expr, bool)],
    ) -> Res<(Target, Vec<Val>)> {
        let PlaceRoot::Local(root) = place.root else {
            return self.missing("functions of components");
        };
        let mut parts: Vec<(&'p Expr, bool)> = Vec::new();
        for step in &place.path {
            if let PlaceStep::Index(e) | PlaceStep::Key(e) = step {
                parts.push((e, false));
            }
        }
        let count = parts.len();
        parts.extend_from_slice(others);
        let mut vals = self.operands(&parts)?;
        let rest = vals.split_off(count);
        let mut vals = vals.into_iter();
        let mut next = || vals.next().expect("one for each index");
        let steps = (place.path.iter())
            .map(|step| match step {
                PlaceStep::Field(i) => Step::Field(*i),
                PlaceStep::Index(_) => Step::Index(Self::number(next())),
                PlaceStep::Key(e) => Step::Key(next(), e.ty),
            })
            .collect();
        Ok((Target { root, steps }, rest))
    }

    /// The end of a place that something changes.
    pub fn end_of(&mut self, target: &Target) -> Res<(End, TyId)> {
        self.follow(target.root, &target.steps, true)
    }

    /// Follows a place to its end, for reading or for changing it. Lists on the way get a single owner when they are changed.
    fn follow(&mut self, root: LocalId, steps: &[Step], changes: bool) -> Res<(End, TyId)> {
        let mut ty = self.local_ty(root);
        let mut end = match self.home(root) {
            Home::Var(var) if self.low.types.num(ty).is_some() => End::Var(var),
            Home::Var(var) => End::Place(Place::new(Arg::Var(var), 0)),
            Home::Place(place) => End::Place(place),
        };
        for step in steps {
            match (step, self.low.types.repr(ty), end) {
                (Step::Field(i), _, End::Place(place)) => {
                    let Parts::All(parts) = self.low.types.parts(ty) else {
                        return self.missing("this place");
                    };
                    let part = parts[*i as usize];
                    (end, ty) = (End::Place(place.plus(part.at)), part.ty);
                }
                (Step::Index(index), &Repr::List(of), _) => {
                    let block = self.block_at(end);
                    let count = self.load(Num::I32, Place::new(block, 4));
                    let is_in = self.compare(Compare::LessUnsigned, Num::I32, *index, count);
                    let is_out = self.not(is_in);
                    let args = vec![*index, count, Arg::Here];
                    self.stop(Some(is_out), Core::mos_stop_index, args);
                    let block = if changes {
                        self.make_own(end, ty, of)?
                    } else {
                        block
                    };
                    let place = Place {
                        base: block,
                        at: 16,
                        index: Some((*index, self.low.types.size(of).0)),
                    };
                    let place = Place::new(self.address(place), 0);
                    (end, ty) = (End::Place(place), of);
                }
                _ => return self.missing("this place"),
            }
        }
        Ok((end, ty))
    }

    /// The address of the block at the end of a way.
    pub fn block_at(&mut self, end: End) -> Arg {
        match end {
            End::Var(var) => Arg::Var(var),
            End::Place(place) => self.load(Num::Ptr, place),
        }
    }

    /// Makes sure that nobody else has the list at the end of a way, and gives its address.
    pub fn make_own(&mut self, end: End, ty: TyId, of: TyId) -> Res<Arg> {
        let block = self.block_at(end);
        let owners = self.load(Num::I32, Place::new(block, 0));
        let is_shared = self.compare(Compare::NotEqual, Num::I32, owners, Arg::Int(1));
        self.when(is_shared, |f| {
            f.own_list(end, ty, of, 0);
            Ok(())
        })?;
        Ok(self.block_at(end))
    }

    /// Replaces the list at the end of a way by one that nobody else has, with room for `more` items.
    pub fn own_list(&mut self, end: End, ty: TyId, of: TyId, more: i64) {
        self.with_owner(end, ty, |f, given| {
            let kind = Self::data(f.low.kind(of));
            let args = vec![given, Arg::Int(more), kind];
            Op::Call(Self::core(Core::mos_list_own, args))
        });
    }

    /// Replaces a block by what `go` makes out of it.
    pub fn with_owner(&mut self, end: End, ty: TyId, go: impl FnOnce(&mut Self, Arg) -> Op) {
        match end {
            End::Var(var) => {
                let given = self.fresh(var);
                let given = self.take(given, ty);
                let op = go(self, given);
                self.refill(var, op);
            }
            End::Place(place) => {
                let var = self.owned(ty, Op::Load(Num::Ptr, place));
                let given = self.fresh(var);
                let given = self.take(given, ty);
                let op = go(self, given);
                self.refill(var, op);
                let new = self.fresh(var);
                let new = self.take(new, ty);
                self.store(Num::Ptr, place, new);
            }
        }
    }

    /// Replaces the value at the end of a way.
    fn replace(&mut self, end: End, val: Val, ty: TyId) {
        match end {
            End::Var(var) => {
                let arg = self.take(val, ty);
                // Whoever has the old value can only be this variable now.
                self.release(var);
                self.refill(var, Op::Is(arg));
            }
            End::Place(place) => {
                // The value goes away from what ends here first.
                let val = match (val.at, val.own) {
                    (At::Num(_), Own::Lent) => self.hold(val, ty),
                    _ => val,
                };
                self.drop_at(place, ty);
                self.put(place, val, ty);
            }
        }
    }

    /// `place = e`
    pub fn assign(&mut self, place: &'p Path, e: &'p Expr) -> Res<()> {
        self.known(place.ty)?;
        if self.extend(place, e)? {
            return Ok(());
        }
        if place.path.is_empty() {
            let PlaceRoot::Local(id) = place.root else {
                return self.missing("functions of components");
            };
            let val = self.expr(e)?;
            if self.is_dead {
                return Ok(());
            }
            let val = self.apart(val, e.ty, id);
            match self.home(id) {
                Home::Var(var) if self.low.types.num(place.ty).is_none() => {
                    let is_same = matches!(val.own, Own::Has(owner) if owner == var);
                    let val = if is_same { self.hold(val, e.ty) } else { val };
                    // It can be given away already.
                    self.release(var);
                    self.fill_var(var, val, place.ty);
                }
                Home::Var(var) => self.replace(End::Var(var), val, place.ty),
                Home::Place(to) => self.replace(End::Place(to), val, place.ty),
            }
            return Ok(());
        }
        let (target, vals) = self.target(place, &[(e, true)])?;
        if self.is_dead {
            return Ok(());
        }
        let val = self.apart(vals[0], e.ty, target.root);
        if let Some((Step::Key(key, k), way)) = target.steps.split_last() {
            let key = self.apart(*key, *k, target.root);
            let (end, ty) = self.follow(target.root, way, true)?;
            let key = self.pointer(key, *k);
            let value = self.given_pointer(val, e.ty);
            self.with_owner(end, ty, |f, given| {
                let kind = Self::data(f.low.map_kind(ty));
                Op::Call(Self::core(
                    Core::mosc_map_put,
                    vec![given, key, value, kind],
                ))
            });
            return Ok(());
        }
        let (end, _) = self.end_of(&target)?;
        self.replace(end, val, place.ty);
        Ok(())
    }

    /// A value that isn't a part of a local, so that it stays when the local changes.
    pub fn apart(&mut self, val: Val, ty: TyId, id: LocalId) -> Val {
        let is_part = val.root == Some(id) && !matches!(val.own, Own::Has(_));
        self.keep_captures(val, |_, root| root == id);
        if is_part { self.hold(val, ty) } else { val }
    }

    /// `place op= e`
    pub fn assign_op(&mut self, op: BinaryOp, place: &'p Path, e: &'p Expr) -> Res<()> {
        self.known(place.ty)?;
        let Some(num) =
            (self.low.types.num(place.ty)).filter(|_| !self.low.types.counted(place.ty))
        else {
            return self.missing("an operator for this type");
        };
        let (target, _) = self.target(place, &[])?;
        if self.is_dead {
            return Ok(());
        }
        // The old value is read before `e`.
        let is_quiet = is_quiet(e);
        let (end, _) = self.follow(target.root, &target.steps, is_quiet)?;
        let old = match end {
            End::Var(var) => Op::Is(Arg::Var(var)),
            End::Place(place) => Op::Load(num, place),
        };
        let old = Val::num(self.get(num, old));
        let val = self.expr(e)?;
        if self.is_dead {
            return Ok(());
        }
        let new = self.calculate(op, old, place.ty, val, e.ty)?;
        let end = if is_quiet || target.steps.is_empty() {
            end
        } else {
            self.end_of(&target)?.0
        };
        match end {
            End::Var(var) => self.set(var, Op::Is(Self::number(new))),
            End::Place(place) => self.store(num, place, Self::number(new)),
        }
        Ok(())
    }

    /// `s = "$s…"`: adds to the text where it is. False if this isn't such an assignment.
    fn extend(&mut self, place: &'p Path, e: &'p Expr) -> Res<bool> {
        let (ExprKind::Concat(parts), PlaceRoot::Local(root)) = (&e.kind, place.root) else {
            return Ok(false);
        };
        let mut steps = Vec::new();
        for step in &place.path {
            match step {
                PlaceStep::Field(i) => steps.push(Step::Field(*i)),
                _ => return Ok(false),
            }
        }
        let parts = self.text_parts(parts);
        let Some((first, rest)) = parts.split_first() else {
            return Ok(false);
        };
        let is_changed = (rest.iter()).any(|part| self.changes(part).local(root));
        if !reads_place(first, place) || is_changed {
            return Ok(false);
        }
        let (table, count) = match rest {
            [] => return Ok(true),
            _ => self.part_table(rest)?,
        };
        if self.is_dead {
            return Ok(true);
        }
        let (end, ty) = self.follow(root, &steps, true)?;
        self.with_owner(end, ty, |_, given| {
            Op::Call(Self::core(Core::mosc_str_extend, vec![given, table, count]))
        });
        Ok(true)
    }

    /// Runs `go` with the address of a place that something changes.
    pub fn changing(
        &mut self,
        target: &Target,
        go: impl FnOnce(&mut Self, Arg, TyId) -> Res<Val>,
    ) -> Res<Val> {
        let (end, ty) = self.end_of(target)?;
        let var = match end {
            End::Place(place) => {
                let address = self.address(place);
                return go(self, address, ty);
            }
            End::Var(var) => var,
        };
        let num = self.low.types.num(ty).expect("a number");
        let slot = self.slot(num);
        let place = Place::new(Arg::Var(slot), 0);
        let val = self.fresh(var);
        let arg = self.take(val, ty);
        self.store(num, place, arg);
        let result = go(self, Arg::Var(slot), ty)?;
        self.refill(var, Op::Load(num, place));
        Ok(result)
    }
}
