//! Several values that are used together, evaluated in their order.

use mosaic_ir::{Expr, ExprKind, TyId};

use super::value::{Own, Val};
use super::{Fun, Key};
use crate::types::owners::address;

/// What the user of a value does with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Want {
    /// Looks at it.
    Lent,
    /// Takes over an owner.
    Own,
    /// Gives it to a function, or takes its address in another way.
    Pass,
    /// Puts a list into a field in which it lies, or looks at one there. This is the type of the field.
    Held(TyId),
}

impl Want {
    /// The type of the value that is there then.
    pub fn ty(self, e: &Expr) -> TyId {
        match self {
            Self::Held(ty) => ty,
            _ => e.ty,
        }
    }
}

impl<'p> Fun<'_, 'p> {
    /// Evaluates one value for a use.
    pub(crate) fn wanted(&mut self, e: &'p Expr, want: Want) -> Val {
        if want != Want::Own && matches!(e.kind, ExprKind::Closure(..)) {
            self.on_stack = Some(e);
        }
        if let Want::Held(ty) = want {
            return self.held_value(e, ty);
        }
        let val = self.expr(e);
        self.want(val, e.ty, want)
    }

    pub(crate) fn want(&mut self, val: Val, ty: TyId, want: Want) -> Val {
        match want {
            Want::Lent => self.lent(val, ty),
            Want::Own => self.owned(val, ty),
            Want::Pass if self.cx.layouts.get(ty).by_pointer() => self.placed(val, ty),
            Want::Pass => self.lent(val, ty),
            // Nothing in it is counted.
            Want::Held(_) => val,
        }
    }

    /// The text of an argument for a function that borrows it.
    pub(crate) fn passed(&self, val: &Val, ty: TyId) -> String {
        if self.cx.layouts.get(ty).by_pointer() {
            address(&val.text)
        } else {
            val.text.clone()
        }
    }

    /// Evaluates values from the first to the last. What they give can stand in one C expression, in any order.
    pub(crate) fn operands(&mut self, parts: &[(&'p Expr, Want)]) -> Vec<Val> {
        let mut vals: Vec<Val> = Vec::with_capacity(parts.len());
        for (i, (e, want)) in parts.iter().enumerate() {
            if self.is_dead {
                vals.push(Val::constant("0", Own::Plain));
                continue;
            }
            let leaves = self.flow.leaves(e);
            if !leaves && vals.iter().all(Val::is_fixed) || matches!(e.kind, ExprKind::Const(_)) {
                // Nothing before it has to be written first.
                vals.push(self.wanted(e, *want));
                continue;
            }
            if leaves {
                let waits = self.flow.awaits(e);
                for (val, (before, want)) in vals.iter_mut().zip(parts) {
                    if !self.is_ready(val, before, waits) {
                        *val = self.keep_ready(val.clone(), want.ty(before), *want, waits);
                    }
                }
            }
            let (val, aside) = self.aside(|f| f.wanted(e, *want));
            for (val_before, (before, want)) in vals.iter_mut().zip(parts).take(i) {
                if val_before.fx.conflicts(aside.fx) || val_before.fx.conflicts(val.fx) {
                    let moved = aside.fx.and(val.fx).moves(val_before.fx);
                    *val_before =
                        self.write_first(val_before.clone(), want.ty(before), *want, moved);
                }
            }
            self.put(&aside);
            vals.push(val);
        }
        for (val, (e, want)) in vals.iter_mut().zip(parts) {
            if *want == Want::Own && matches!(val.own, Own::Slot(_)) {
                // It waited in a slot in case that something after it leaves this code.
                *val = self.owned(val.clone(), e.ty);
            }
        }
        vals
    }

    /// Writes a value into a variable because of what comes after it. `moved`: that can change the place where the value is.
    pub(crate) fn write_first(&mut self, val: Val, ty: TyId, want: Want, moved: bool) -> Val {
        if moved && val.own == Own::Lent && want != Want::Own {
            let val = self.hold(val, ty, false);
            return Val {
                own: Own::Lent,
                ..val
            };
        }
        self.spill(val, ty)
    }

    /// Whether nothing has to be done with a value before something that leaves this code, or waits.
    fn is_ready(&mut self, val: &Val, e: &Expr, waits: bool) -> bool {
        if matches!(e.kind, ExprKind::Const(_)) {
            return true;
        }
        if !val.is_fixed() || val.own == Own::Given {
            return false;
        }
        // Variables of C are gone after a wait.
        let key = match (val.own, &e.kind) {
            _ if !waits => return true,
            (Own::Slot(id), _) if self.slots[id].place == val.text => self.slots[id].key,
            (_, ExprKind::Local(id)) => Key::Local(*id),
            _ => return false,
        };
        self.is_kept(&val.text, key)
    }

    /// Whether a variable is there after a wait. If it isn't yet, this function is translated once more, and then it is, unless it can't be.
    pub(crate) fn is_kept(&mut self, place: &str, key: Key) -> bool {
        place.starts_with("f->")
            || !self.choices.framed.contains(&key) && {
                self.learned.framed.insert(key);
                true
            }
    }

    /// Writes a value into a variable that is released when what comes next leaves this code.
    fn keep_ready(&mut self, val: Val, ty: TyId, want: Want, waits: bool) -> Val {
        if !self.cx.layouts.get(ty).counted || val.own == Own::Static {
            let val = if val.is_place {
                Val {
                    is_place: false,
                    ..val
                }
            } else {
                val
            };
            return self.spill_as(val, ty, waits);
        }
        if val.own == Own::Lent && !waits && !val.fx.is_active() && !val.fx.sees {
            return val;
        }
        let held = self.hold(val, ty, waits);
        match want {
            Want::Own => held,
            _ => Val {
                own: Own::Lent,
                ..held
            },
        }
    }
}
