//! Assignments.

use mosaic_ir::{BinaryOp, Expr, ExprKind, Place, PlaceRoot, PlaceStep, Stmt};

use super::args::Want;
use super::place::{Step, Target};
use super::value::{Fx, Own, Val};
use super::{Dest, Fun};
use crate::types::layout::Repr;
use crate::types::owners::address;

/// Whether an expression only reads the place, with nothing evaluated on the way.
fn reads_place(e: &Expr, place: &Place) -> bool {
    let mut e = e;
    for step in place.path.iter().rev() {
        match (step, &e.kind) {
            (PlaceStep::Field(i), ExprKind::Field(of, j)) if i == j => e = of,
            _ => return false,
        }
    }
    match (&e.kind, place.root) {
        (ExprKind::Local(a), PlaceRoot::Local(b)) => *a == b,
        (ExprKind::Cell(a), PlaceRoot::Cell(b)) => *a == b,
        _ => false,
    }
}

impl<'p> Fun<'_, 'p> {
    /// `place = e`
    pub(crate) fn assign(&mut self, place: &'p Place, e: &'p Expr) {
        // `s = "$s…"`
        if matches!(self.cx.layouts.get(place.ty).repr, Repr::Str)
            && self.is_owned_place(place.root)
            && self.extend_place(place, e)
        {
            return;
        }
        if place.path.is_empty()
            && let PlaceRoot::Local(id) = place.root
        {
            let is_block = matches!(
                e.kind,
                ExprKind::If(..) | ExprKind::Block(..) | ExprKind::Match(..)
            );
            let var = self.var(id);
            match var.slot {
                Some(slot) if is_block => self.eval_to(e, &Dest::Slot(slot)),
                Some(slot) => {
                    self.enter();
                    let val = self.wanted(e, Want::Own);
                    if !self.is_dead {
                        self.store(slot, &val);
                    }
                    self.leave();
                }
                None if is_block && !self.cx.layouts.get(place.ty).counted => {
                    self.eval_to(e, &Dest::Init(var.place))
                }
                None => {
                    self.enter();
                    let val = self.wanted(e, Want::Own);
                    self.stmt(
                        &format!("{} = {}", var.place, val.text),
                        val.fx.and(Self::root_fx(place.root)),
                    );
                    self.leave();
                }
            }
            return;
        }
        self.enter();
        let end = self.end_ty(place);
        let (target, vals) = self.target(place, &[(e, self.place_want(end))]);
        if !self.is_dead {
            self.write(
                &target,
                vals.into_iter()
                    .next()
                    .unwrap_or_else(|| Val::constant("0", Own::Plain)),
            );
        }
        self.leave();
    }

    /// Whether the place has an owner of its own that can be changed.
    fn is_owned_place(&self, root: PlaceRoot) -> bool {
        match root {
            PlaceRoot::Local(_) => self.slot_of(root).is_none_or(|slot| self.is_live(slot)),
            PlaceRoot::Cell(_) => true,
        }
    }

    /// Stores an owned value at the end of a place.
    pub(crate) fn write(&mut self, target: &Target<'p>, val: Val) {
        let fx = target.fx.and(val.fx).and(Self::root_fx(target.root));
        if let Some((Step::Key(key, key_ty), way)) = target.steps.split_last() {
            let map = Target {
                root: target.root,
                steps: way.to_vec(),
                ty: target.ty,
                fx: target.fx,
            };
            let (place, way_fx) = self.follow(&map, true);
            let val = self.before_way(val, target.ty, target, way_fx);
            let ty = self.way_ty(&map);
            let name = self.cx.ty(&mut self.needs, ty).to_owned();
            _ = key_ty;
            self.stmt(
                &format!(
                    "{name}_put({}, {}, {})",
                    address(&place),
                    key.text,
                    val.text
                ),
                fx.and(way_fx),
            );
        } else {
            let (place, way_fx) = self.follow(target, true);
            let val = self.before_way(val, target.ty, target, way_fx);
            let text = self.cx.set(&mut self.needs, target.ty, &place, &val.text);
            self.stmt(&text, fx.and(way_fx));
        }
        self.changed(target.root, target);
    }

    /// The type of the place at the end of a way.
    fn way_ty(&mut self, target: &Target<'p>) -> mosaic_ir::TyId {
        let mut ty = match target.root {
            PlaceRoot::Local(id) => self.locals[id].ty,
            PlaceRoot::Cell(_) => self.root(target.root).1,
        };
        for step in &target.steps {
            ty = self.part_ty(ty, step);
        }
        ty
    }

    /// `s = "$s…"` and `s += part`: adds to the string where it is.
    fn extend_place(&mut self, place: &'p Place, e: &'p Expr) -> bool {
        let ExprKind::Concat(_) = &e.kind else {
            return false;
        };
        if place
            .path
            .iter()
            .any(|step| !matches!(step, PlaceStep::Field(_)))
        {
            return false;
        }
        self.enter();
        let target = Target {
            root: place.root,
            steps: place
                .path
                .iter()
                .map(|s| {
                    if let PlaceStep::Field(i) = s {
                        Step::Field(*i)
                    } else {
                        Step::Field(0)
                    }
                })
                .collect(),
            ty: place.ty,
            fx: Fx::NONE,
        };
        let (text, way) = self.follow(&target, true);
        let done = self.extend(&address(&text), |first| reads_place(first, place), e);
        let is_done = done.is_some();
        if let Some((call, fx)) = done
            && !call.is_empty()
        {
            self.stmt(&call, fx.and(way).and(Self::root_fx(place.root)));
            self.changed(place.root, &target);
        }
        self.leave();
        is_done
    }

    /// `place op= e`
    pub(crate) fn assign_op(
        &mut self,
        op: BinaryOp,
        place: &'p Place,
        e: &'p Expr,
        stmt: &'p Stmt,
    ) {
        self.enter();
        let (mut target, _) = self.target(place, &[]);
        if self.cx.layouts.is_held(target.ty) {
            self.problem(stmt.span, "an operator that changes a list in its place");
            return self.leave();
        }
        self.settle_steps(&mut target, false, false);
        let Repr::Int(int) = self.cx.layouts.get(place.ty).repr else {
            return self.assign_op_float(op, target, e, stmt);
        };
        let is_bytes = !matches!(
            self.cx.program.types.get(self.cx.layouts.base(place.ty)),
            mosaic_ir::Ty::Int(_)
        );
        let whole = Expr::new(ExprKind::None, place.ty, stmt.span);
        let is_safe = self.cx.proofs.is_update_safe(stmt);
        let plain = place.path.iter().all(|s| matches!(s, PlaceStep::Field(_)));
        // The old value is read before `e`.
        let (old_text, old_fx) = self.follow(&target, false);
        let old = Val::place(old_text, Own::Plain, old_fx.and(target.fx));
        let (right, aside) = self.aside(|f| f.wanted(e, Want::Lent));
        let fx = aside.fx.and(right.fx);
        let old = if old.fx.conflicts(fx) || !aside.is_empty() && self.flow.leaves(e) {
            // `e` can also change what the indexes are made of.
            let waits = self.flow.awaits(e);
            self.settle_steps(&mut target, true, waits);
            let (text, way) = self.follow(&target, false);
            let old = Val::place(text, Own::Plain, way.and(target.fx));
            self.spill_as(old, place.ty, waits)
        } else {
            old
        };
        self.put(&aside);
        if self.is_dead {
            self.leave();
            return;
        }
        let is_one_place = plain || !old.fx.is_active() && old.is_place;
        if is_one_place && plain && !old.is_fixed() {
            // The place is a variable or a field: the same text twice.
            let (to, way) = self.follow(&target, true);
            let result = if is_bytes {
                self.operate(op, &old, place.ty, &right, e, &whole)
            } else {
                self.int_op(op, int, &old, &right, e, &whole, is_safe)
            };
            let text = short_form(&to, op, &old, &right, &result, int.bits() < 32);
            self.stmt(&text, result.fx.and(way).and(Self::root_fx(place.root)));
        } else if old.fx.is_active() || !old.is_fixed() {
            // Nothing in `e` changes the place, so it can be followed once.
            let right = if right.fx.is_active() {
                self.spill(right, e.ty)
            } else {
                right
            };
            let (to, way) = self.follow(&target, true);
            let (name, _) = self.temp();
            let c_type = self.cx.ty(&mut self.needs, place.ty).to_owned();
            self.declared += 1;
            self.stmt(
                &format!("{c_type} *{name} = {}", address(&to)),
                way.and(target.fx),
            );
            let here = Val::place(format!("*{name}"), Own::Plain, Fx::NONE);
            let result = if is_bytes {
                self.operate(op, &here, place.ty, &right, e, &whole)
            } else {
                self.int_op(op, int, &here, &right, e, &whole, is_safe)
            };
            let text = short_form(&here.text, op, &here, &right, &result, int.bits() < 32);
            self.stmt(&text, result.fx.and(Self::root_fx(place.root)));
        } else {
            let result = if is_bytes {
                self.operate(op, &old, place.ty, &right, e, &whole)
            } else {
                self.int_op(op, int, &old, &right, e, &whole, is_safe)
            };
            let result = if result.fx.is_active() {
                self.spill(result, place.ty)
            } else {
                result
            };
            let (to, way) = self.follow(&target, true);
            self.stmt(
                &format!("{to} = {}", result.text),
                result.fx.and(way).and(Self::root_fx(place.root)),
            );
        }
        self.changed(place.root, &target);
        self.leave();
    }

    /// The same for numbers that never stop the program, and for everything else.
    fn assign_op_float(
        &mut self,
        op: BinaryOp,
        mut target: Target<'p>,
        e: &'p Expr,
        stmt: &'p Stmt,
    ) {
        let ty = target.ty;
        let whole = Expr::new(ExprKind::None, ty, stmt.span);
        let own = if self.cx.layouts.get(ty).counted {
            Own::Lent
        } else {
            Own::Plain
        };
        let (old_text, old_fx) = self.follow(&target, false);
        let old = Val::place(old_text, own, old_fx.and(target.fx));
        let (right, aside) = self.aside(|f| f.wanted(e, Want::Lent));
        let fx = aside.fx.and(right.fx);
        let is_written_first = old.fx.conflicts(fx) || !aside.is_empty() && self.flow.leaves(e);
        let old = if is_written_first {
            let moved = fx.moves(old.fx);
            let waits = self.flow.awaits(e);
            self.settle_steps(&mut target, true, waits);
            let (text, way) = self.follow(&target, false);
            let old = Val::place(text, own, way.and(target.fx));
            if waits {
                self.spill_as(old, ty, true)
            } else {
                self.write_first(old, ty, Want::Lent, moved)
            }
        } else {
            old
        };
        self.put(&aside);
        if self.is_dead {
            self.leave();
            return;
        }
        let has_index = target.steps.iter().any(|s| !matches!(s, Step::Field(_)));
        if has_index && !is_written_first && !self.cx.layouts.get(ty).counted {
            let right = if right.fx.is_active() {
                self.spill(right, e.ty)
            } else {
                right
            };
            let (to, way) = self.follow(&target, true);
            let (name, _) = self.temp();
            let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
            self.declared += 1;
            self.stmt(
                &format!("{c_type} *{name} = {}", address(&to)),
                way.and(target.fx),
            );
            let here = Val::place(format!("*{name}"), Own::Plain, Fx::NONE);
            let result = self.operate(op, &here, ty, &right, e, &whole);
            let text = short_form(&here.text, op, &here, &right, &result, false);
            self.stmt(&text, result.fx.and(Self::root_fx(target.root)));
        } else {
            let result = self.operate(op, &old, ty, &right, e, &whole);
            let (to, _) = self.follow(&target, true);
            let text = if self.cx.layouts.get(ty).counted {
                self.write(&target, result);
                self.leave();
                return;
            } else if has_index {
                format!("{to} = {}", result.text)
            } else {
                short_form(&to, op, &old, &right, &result, false)
            };
            self.stmt(&text, result.fx.and(Self::root_fx(target.root)));
        }
        self.changed(target.root, &target);
        self.leave();
    }
}

/// `x += y` and `x++` where that is the same as `x = x + y`.
fn short_form(
    to: &str,
    op: BinaryOp,
    old: &Val,
    right: &Val,
    result: &Val,
    is_small: bool,
) -> String {
    let sign = match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::BitAnd => "&",
        BinaryOp::BitOr => "|",
        BinaryOp::BitXor => "^",
        _ => "",
    };
    let start = format!("{} {sign} ", old.text);
    if sign.is_empty() || is_small || !result.text.starts_with(&start) || to != old.text {
        return format!("{to} = {}", result.text);
    }
    match (op, right.text.as_str()) {
        (BinaryOp::Add, "1") => format!(
            "{}++",
            if to.starts_with('*') {
                format!("({to})")
            } else {
                to.to_owned()
            }
        ),
        (BinaryOp::Sub, "1") => format!(
            "{}--",
            if to.starts_with('*') {
                format!("({to})")
            } else {
                to.to_owned()
            }
        ),
        _ => format!("{to} {sign}= {}", right.text),
    }
}
