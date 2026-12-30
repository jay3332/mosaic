//! Patterns: what has to be true for a value to match, and what gets a name then.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{BinaryOp, LocalId, Pattern, PatternVar, TyId};

use super::Res;
use super::fun::{At, Fun, Home, Own, Val};
use crate::form::{Arg, Compare, Num, Op, Place, StmtKind};
use crate::layout::{Part, Parts};

/// Whether every value matches.
pub(super) fn always(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Any | Pattern::Bind(_) => true,
        Pattern::Tuple(parts) => parts.iter().all(always),
        Pattern::Or(parts) => parts.iter().any(always) && !has_names(pattern),
        _ => false,
    }
}

/// Whether a pattern gives names to anything.
pub(super) fn has_names(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind(_) => true,
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) | Pattern::Or(parts) => {
            parts.iter().any(has_names)
        }
        Pattern::Some(inner) => has_names(inner),
        _ => false,
    }
}

/// Whether there is something to find out or to name in several alternatives.
fn asks(pattern: &Pattern, is_sure: bool) -> bool {
    match pattern {
        Pattern::Any | Pattern::Bind(_) => false,
        Pattern::Tuple(parts) => parts.iter().any(|p| asks(p, is_sure)),
        Pattern::Variant(_, parts) => !is_sure || parts.iter().any(|p| asks(p, is_sure)),
        Pattern::Some(inner) => !is_sure || asks(inner, is_sure),
        Pattern::Or(_) => !is_sure || has_names(pattern),
        _ => !is_sure,
    }
}

impl<'p> Fun<'_, 'p> {
    /// Goes to the end of the block `other` unless a value matches. Without `other` it is known that it does. Names in alternatives are given
    /// here, and those of the others by `name_parts`.
    pub fn test(
        &mut self,
        val: Val,
        ty: TyId,
        pattern: &'p Pattern,
        other: Option<usize>,
        scope: usize,
    ) -> Res<()> {
        if !asks(pattern, other.is_none()) || self.is_dead {
            return Ok(());
        }
        match pattern {
            Pattern::Any | Pattern::Bind(_) => {}
            Pattern::Const(value) => {
                if let Some(other) = other {
                    let is_it = self.is_constant(val, ty, value)?;
                    self.unless(is_it, other)?;
                }
            }
            Pattern::Range(first, last, exclusive) => {
                if let Some(other) = other {
                    let (first, last) = (self.constant(ty, first), self.constant(ty, last));
                    let is_after = self.calculate(BinaryOp::Ge, val, ty, first, ty)?;
                    self.unless(Self::number(is_after), other)?;
                    let how = if *exclusive {
                        BinaryOp::Lt
                    } else {
                        BinaryOp::Le
                    };
                    let is_before = self.calculate(how, val, ty, last, ty)?;
                    self.unless(Self::number(is_before), other)?;
                }
            }
            Pattern::Variant(case, patterns) => {
                let Repr::Enum(_) = self.low.types.repr(ty) else {
                    if let Some(other) = other {
                        let num = self.low.types.num(ty).expect("a number");
                        let case = Arg::Int(i64::from(*case));
                        let is_it = self.compare(Compare::Equal, num, Self::number(val), case);
                        self.unless(is_it, other)?;
                    }
                    return Ok(());
                };
                let (At::Mem(place), Parts::Cases(tag, cases)) = (val.at, self.low.types.parts(ty))
                else {
                    unreachable!("an enum with payloads")
                };
                if let Some(other) = other
                    && cases.len() > 1
                {
                    let on = self.load(tag, place);
                    let case = Arg::Int(i64::from(*case));
                    let is_it = self.compare(Compare::Equal, tag, on, case);
                    self.unless(is_it, other)?;
                }
                self.test_parts(val, place, &cases[*case as usize], patterns, other, scope)?;
            }
            Pattern::None => {
                if let Some(other) = other {
                    let is_none = self.is_none(val, ty);
                    self.unless(is_none, other)?;
                }
            }
            Pattern::Some(inner) => {
                if let Some(other) = other {
                    let is_none = self.is_none(val, ty);
                    let is_some = self.not(is_none);
                    self.unless(is_some, other)?;
                }
                if asks(inner, other.is_none()) {
                    let of = self.inner_type(ty);
                    let lent = Self::lent(val);
                    let value = self.unwrapped(lent, ty);
                    self.test(value, of, inner, other, scope)?;
                }
            }
            Pattern::Tuple(patterns) => {
                let (At::Mem(place), Parts::All(parts)) = (val.at, self.low.types.parts(ty)) else {
                    return self.missing("this pattern");
                };
                self.test_parts(val, place, &parts, patterns, other, scope)?;
            }
            Pattern::Or(choices) => self.test_choices(val, ty, choices, other, scope)?,
        }
        Ok(())
    }

    fn test_parts(
        &mut self,
        val: Val,
        place: Place,
        parts: &[Part],
        patterns: &'p [Pattern],
        other: Option<usize>,
        scope: usize,
    ) -> Res<()> {
        for (part, pattern) in parts.iter().zip(patterns) {
            if asks(pattern, other.is_none()) {
                let of = self.part(place, *part, val.own, val.root);
                self.test(of, part.ty, pattern, other, scope)?;
            }
        }
        Ok(())
    }

    /// Any of several patterns, which all give the same names.
    fn test_choices(
        &mut self,
        val: Val,
        ty: TyId,
        choices: &'p [Pattern],
        other: Option<usize>,
        scope: usize,
    ) -> Res<()> {
        let mut names = Vec::new();
        name_list(&choices[0], &mut names);
        for id in &names {
            self.declare(*id, scope);
        }
        let val = Self::lent(val);
        let last = choices.len() - 1;
        self.block(|f, found| {
            for (i, choice) in choices.iter().enumerate() {
                if f.is_dead {
                    break;
                }
                if i == last {
                    f.test(val, ty, choice, other, scope)?;
                    f.fill_names(val, ty, choice)?;
                } else {
                    f.block(|f, next| {
                        f.test(val, ty, choice, Some(next), scope)?;
                        f.fill_names(val, ty, choice)?;
                        f.leave(found)
                    })?;
                }
            }
            Ok(())
        })
    }

    /// The same value without its owners.
    pub fn lent(val: Val) -> Val {
        Val {
            own: match val.own {
                Own::Has(_) => Own::Lent,
                own => own,
            },
            ..val
        }
    }

    /// The type of the value in an optional.
    pub fn inner_type(&self, ty: TyId) -> TyId {
        let base = self.low.cx.layouts.base(ty);
        match self.low.cx.program.types.get(base) {
            mosaic_ir::Ty::Optional(of) => *of,
            _ => ty,
        }
    }

    /// The parts of a value that a pattern looks at one by one.
    fn parts_in(&self, ty: TyId, pattern: &'p Pattern) -> Option<(Vec<Part>, &'p [Pattern])> {
        match pattern {
            Pattern::Variant(case, patterns) => Some((self.case_parts(ty, *case), patterns)),
            Pattern::Tuple(patterns) => match self.low.types.parts(ty) {
                Parts::All(parts) => Some((parts, patterns)),
                _ => None,
            },
            _ => None,
        }
    }

    /// Gives the names of an alternative their values.
    fn fill_names(&mut self, val: Val, ty: TyId, pattern: &'p Pattern) -> Res<()> {
        if self.is_dead || !has_names(pattern) {
            return Ok(());
        }
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => {
                if let Home::Var(var) = self.home(*id) {
                    self.fill_var(var, val, ty);
                }
                Ok(())
            }
            Pattern::Some(inner) => {
                let value = self.unwrapped(val, ty);
                self.fill_names(value, self.inner_type(ty), inner)
            }
            _ => {
                let (Some((parts, patterns)), At::Mem(place)) =
                    (self.parts_in(ty, pattern), val.at)
                else {
                    return self.missing("this pattern");
                };
                for (part, pattern) in parts.into_iter().zip(patterns) {
                    if has_names(pattern) {
                        let of = self.part(place, part, val.own, val.root);
                        self.fill_names(of, part.ty, pattern)?;
                    }
                }
                Ok(())
            }
        }
    }

    /// Whether some name in a pattern wants an owner of its own.
    fn wants_owner(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => {
                self.low.types.counted(self.local_ty(*id)) && !self.local_use(*id).borrows
            }
            Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
                parts.iter().any(|p| self.wants_owner(p))
            }
            Pattern::Some(inner) => self.wants_owner(inner),
            _ => false,
        }
    }

    /// Gives the names in a pattern that matches, which end with the scope `scope`. `stays` says that what the value is a part of stays
    /// there as long as [`mosaic_ir::uses`] promises.
    pub fn name_parts(
        &mut self,
        val: Val,
        ty: TyId,
        pattern: &'p Pattern,
        scope: usize,
        stays: bool,
    ) -> Res<()> {
        if self.is_dead {
            return Ok(());
        }
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => self.bind(*id, val, scope, stays),
            Pattern::Bind(PatternVar::Cell(_)) => return self.missing("functions of components"),
            Pattern::Some(inner) if has_names(inner) => {
                let value = self.unwrapped(val, ty);
                self.name_parts(value, self.inner_type(ty), inner, scope, stays)?;
            }
            Pattern::Variant(..) | Pattern::Tuple(_) if has_names(pattern) => {
                let (Some((parts, patterns)), At::Mem(place)) =
                    (self.parts_in(ty, pattern), val.at)
                else {
                    return self.missing("this pattern");
                };
                let vals: Vec<_> = if matches!(val.own, Own::Has(_)) && self.wants_owner(pattern) {
                    self.take_apart(val, place, &parts, patterns)
                } else {
                    (parts.iter().zip(patterns))
                        .map(|(part, pattern)| {
                            has_names(pattern).then(|| self.part(place, *part, val.own, val.root))
                        })
                        .collect()
                };
                for ((part, pattern), val) in parts.iter().zip(patterns).zip(vals) {
                    if let Some(val) = val {
                        self.name_parts(val, part.ty, pattern, scope, stays)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Moves the parts of a value into variables of their own. The value has no owners any more then.
    fn take_apart(
        &mut self,
        val: Val,
        place: Place,
        parts: &[Part],
        patterns: &'p [Pattern],
    ) -> Vec<Option<Val>> {
        let Own::Has(whole) = val.own else {
            unreachable!("somebody else has the owners")
        };
        let mut vals = Vec::new();
        for (part, pattern) in parts.iter().zip(patterns) {
            let from = place.plus(part.at);
            let is_counted = self.low.types.counted(part.ty);
            vals.push(if part.boxed {
                let named = has_names(pattern).then(|| {
                    let of = self.part(place, *part, Own::Lent, None);
                    self.hold(of, part.ty)
                });
                self.drop_box(from, part.ty);
                named
            } else if !is_counted {
                has_names(pattern).then(|| self.part(place, *part, Own::Plain, None))
            } else if let Some(num) = self.low.types.num(part.ty) {
                let var = self.owned(part.ty, Op::Load(num, from));
                Some(self.fresh(var))
            } else {
                let piece = self.piece(part.ty);
                let of = self.low.types.of(part.ty);
                let to = Place::new(Arg::Var(piece), 0);
                self.push(StmtKind::Copy { to, from, of });
                self.full(piece);
                Some(self.fresh(piece))
            });
        }
        self.empty(whole);
        vals
    }

    /// The number 1 if the value has all bits of a pointer that isn't null.
    pub fn is_there(&mut self, pointer: Arg) -> Arg {
        self.compare(Compare::NotEqual, Num::Ptr, pointer, Arg::Int(0))
    }
}

fn name_list(pattern: &Pattern, out: &mut Vec<LocalId>) {
    match pattern {
        Pattern::Bind(PatternVar::Local(id)) => out.push(*id),
        Pattern::Variant(_, parts) | Pattern::Tuple(parts) => {
            parts.iter().for_each(|p| name_list(p, out));
        }
        Pattern::Or(parts) => name_list(&parts[0], out),
        Pattern::Some(inner) => name_list(inner, out),
        _ => {}
    }
}
