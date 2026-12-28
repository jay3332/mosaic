//! Lists `T[4]` that lie in a struct: `s.m[i]`, `s.m.count` and `for x in s.m` look at them where they are, and a struct with one is made
//! without a list. See `types/fixed.rs` for how they look in C.
//!
//! Everything else that reads such a field goes through [`Fun::expr`], and gets a list of its own with the same items.

use mosaic_ir::{Const, Conversion, Expr, ExprKind, TyId};

use super::Fun;
use super::args::Want;
use super::parts::Part;
use super::value::{Fx, Own, Stops, Val, member, prec};
use crate::types::layout::Repr;
use crate::types::owners::address;

/// An expression without the steps between a type and what it refines, which are nothing in C.
pub(super) fn plain(mut e: &Expr) -> &Expr {
    while let ExprKind::Convert(Conversion::Refine, of) = &e.kind {
        e = of;
    }
    e
}

impl<'p> Fun<'_, 'p> {
    /// The items of a list that lies in a struct, and their number.
    pub(super) fn held_items(&self, ty: TyId) -> Option<(TyId, u32)> {
        match self.cx.layouts.get(ty).repr {
            Repr::Fixed { item, count, .. } => Some((item, count)),
            _ => None,
        }
    }

    /// Whether an expression reads a list where it lies in a struct, and the type that it has there.
    pub(super) fn held(&self, e: &Expr) -> Option<TyId> {
        let ty = match &plain(e).kind {
            ExprKind::Field(of, field) => match self.cx.layouts.get(of.ty).repr {
                Repr::Struct(id) => self.cx.layouts.field_ty(id, *field),
                _ => return None,
            },
            ExprKind::Call(func, _, args) if self.cx.is_intrinsic(*func, "list.at") => {
                self.held_items(self.held(args.first()?)?)?.0
            }
            _ => return None,
        };
        self.cx.layouts.is_held(ty).then_some(ty)
    }

    /// The same for a list whose items are no such lists themselves, so that they look as in any list.
    pub(super) fn held_flat(&self, e: &Expr) -> Option<TyId> {
        let ty = self.held(e)?;
        let (item, _) = self.held_items(ty)?;
        (!self.cx.layouts.is_held(item)).then_some(ty)
    }

    /// The place of what [`Self::held`] has found.
    pub(super) fn held_place(&mut self, e: &'p Expr) -> Val {
        let e = plain(e);
        let Some(ty) = self.held(e) else {
            return self.expr(e);
        };
        match &e.kind {
            ExprKind::Field(of, field) => self.field_of(of, *field, ty),
            ExprKind::Call(_, _, args) => self.held_at(args, e),
            _ => self.expr(e),
        }
    }

    /// A list with the items of one that lies in a struct.
    pub(super) fn listed(&mut self, val: &Val, ty: TyId) -> Val {
        let name = self.cx.ty(&mut self.needs, ty).to_owned();
        Val::given(format!("{name}_list({})", address(&val.text)), val.fx)
    }

    /// The other way, for a list that has an owner here.
    pub(super) fn taken(&mut self, val: &Val, ty: TyId) -> Val {
        let name = self.cx.ty(&mut self.needs, ty).to_owned();
        Val::one(format!("{name}_take({})", val.text), val.fx)
    }

    /// `s.m[i]`, for a list that lies in a struct.
    pub(super) fn held_at(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let vals = self.operands(&[(&args[0], self.look(&args[0])), (&args[1], Want::Lent)]);
        let Some(ty) = self.held(&args[0]) else {
            return Val::constant("0", Own::Plain);
        };
        let at = (!self.cx.proofs.is_safe(e)).then(|| self.cx.at(e.span));
        let (item, fx) = self.held_item(ty, &vals[0].text, &vals[1].text, at, e);
        Val::place(item, Own::Plain, vals[0].fx.and(vals[1].fx).and(fx))
    }

    /// An item of such a list, and what asking for it does. `at` says where, when the index can be wrong, and `access` is what a loop may have
    /// checked before.
    pub(super) fn held_item(
        &self,
        ty: TyId,
        list: &str,
        index: &str,
        at: Option<String>,
        access: &Expr,
    ) -> (String, Fx) {
        let count = self.held_items(ty).map_or(0, |(_, count)| count);
        let sure = if self.is_sure(access) { "sure_" } else { "" };
        match at {
            None => (member(list, &format!("at[{index}]")), Fx::RELIES),
            Some(at) => (
                member(
                    list,
                    &format!("at[mos_{sure}index({index}, {count}, {at})]"),
                ),
                Fx {
                    stops: Stops::Any,
                    ..Fx::NONE
                },
            ),
        }
    }

    /// `s.m.count`: a number, but what stands in front of the field still happens.
    pub(super) fn held_count(&mut self, list: &'p Expr, count: u32) -> Val {
        let val = self.held_place(list);
        if val.fx.is_active() {
            Val::one(format!("((void){}, {count})", address(&val.text)), val.fx)
        } else {
            Val::constant(count.to_string(), Own::Plain)
        }
    }

    /// `s.m.get(i)`: a pointer to the item, or null.
    pub(super) fn held_get(&mut self, args: &'p [Expr], ty: TyId) -> (String, Val, Fx) {
        let vals = self.operands(&[(&args[0], Want::Held(ty)), (&args[1], Want::Lent)]);
        let mut vals = vals.into_iter();
        let nothing = || Val::constant("0", Own::Plain);
        let (list, index) = (
            vals.next().unwrap_or_else(nothing),
            vals.next().unwrap_or_else(nothing),
        );
        let is_simple = index.is_apart() && !index.text.contains(' ');
        let index = if is_simple {
            index
        } else {
            self.spill(index, args[1].ty)
        };
        let list = self.source(list, ty, false, false);
        let count = self.held_items(ty).map_or(0, |(_, count)| count);
        // The same number in both places, or GCC warns about the one that is far below 0.
        let index_text = format!("(uint32_t){}", index.at(prec::UNARY));
        let item = member(&list.text, &format!("at[{index_text}]"));
        let fx = list.fx.and(index.fx);
        (format!("{index_text} < {count} ? &{item} : NULL"), list, fx)
    }

    /// The items for a loop. `keeps`: the struct could change meanwhile.
    pub(super) fn held_part(&mut self, val: Val, ty: TyId, keeps: bool) -> Part {
        let from = if keeps {
            self.spill(val, ty)
        } else {
            self.source(val, ty, false, false)
        };
        let count = self.held_items(ty).map_or(0, |(_, count)| count);
        Part {
            first: member(&from.text, "at"),
            count: count.to_string(),
            from,
        }
    }

    /// How to ask for a list whose items are only looked at.
    pub(super) fn look(&self, list: &Expr) -> Want {
        self.held(list).map_or(Want::Lent, Want::Held)
    }

    /// How to ask for a value that goes into a field, or into an item of a list that lies in a struct.
    pub(super) fn place_want(&self, ty: TyId) -> Want {
        if self.cx.layouts.is_held(ty) {
            Want::Held(ty)
        } else {
            Want::Own
        }
    }

    /// Whether a list certainly has as many items as one of this type.
    pub(super) fn fits(&self, e: &Expr, ty: TyId) -> bool {
        let Repr::Fixed { of, count, .. } = self.cx.layouts.get(ty).repr else {
            return false;
        };
        let inner = plain(e);
        match &inner.kind {
            ExprKind::List(items) => items.len() == count as usize,
            ExprKind::Const(Const::Bytes(bytes)) => bytes.len() == count as usize,
            _ => e.ty == of || inner.ty == of || self.held(inner) == Some(ty),
        }
    }

    /// Evaluates a list as it lies in a struct. The type of `e` says that it has the right number of items.
    pub(super) fn held_value(&mut self, e: &'p Expr, ty: TyId) -> Val {
        let e = plain(e);
        if self.held(e) == Some(ty) {
            return self.held_place(e);
        }
        let Some((item, count)) = self.held_items(ty) else {
            return self.expr(e);
        };
        let name = self.cx.ty(&mut self.needs, ty).to_owned();
        let of_items = |texts: &[String], fx| Val {
            is_place: true,
            ..Val::one(format!("({name}){{{{{}}}}}", texts.join(", ")), fx)
        };
        match &e.kind {
            ExprKind::List(items) if items.len() == count as usize => {
                let want = self.place_want(item);
                let wants: Vec<_> = items.iter().map(|item| (item, want)).collect();
                let vals = self.operands(&wants);
                let fx = vals.iter().fold(Fx::NONE, |fx, val| fx.and(val.fx));
                let texts: Vec<String> = vals.into_iter().map(|val| val.text).collect();
                of_items(&texts, fx)
            }
            ExprKind::Const(Const::Bytes(bytes)) if bytes.len() == count as usize => {
                let texts: Vec<String> = bytes.iter().map(u8::to_string).collect();
                of_items(&texts, Fx::NONE)
            }
            ExprKind::Call(func, _, args)
                if self.cx.is_intrinsic(*func, "list.filled")
                    && matches!(&plain(&args[0]).kind, ExprKind::Const(Const::Int(n)) if *n == i128::from(count)) =>
            {
                let val = self.wanted(&args[1], self.place_want(item));
                if ["0", "0u", "0.0", "0.0f", "false"].contains(&&*val.text) {
                    return of_items(&["0".to_owned()], Fx::NONE);
                }
                Val::one(format!("{name}_filled({})", val.text), val.fx)
            }
            _ => {
                let val = self.expr(e);
                if val.own == Own::Given {
                    return self.taken(&val, ty);
                }
                let val = self.lent(val, e.ty);
                Val::one(format!("{name}_of({})", val.text), val.fx)
            }
        }
    }
}
