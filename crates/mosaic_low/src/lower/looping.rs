//! `for`.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{
    Expr, ExprKind, FuncBody, IntTy, Iter, LocalId, Pattern, PatternVar, Quantifier, TyId,
};

use super::Res;
use super::fun::{Dest, Fun, Own, Val};
use crate::core::Core;
use crate::form::{Arg, Binary, Compare, Convert, Num, Op, Place, VarId};

/// Where the entries of a map start.
const ENTRIES: i32 = 24;

impl<'p> Fun<'_, 'p> {
    pub fn for_(&mut self, pattern: &'p Pattern, iter: &'p Iter, body: &'p Expr) -> Res<()> {
        let of = match iter {
            Iter::Range {
                start,
                end,
                exclusive,
            } => return self.range(pattern, start, end, *exclusive, body),
            // The characters of a text are read one after the other, without making a list of them.
            Iter::Value(of) => match &of.kind {
                ExprKind::Call(func, _, args) if self.is_chars(*func) => &args[0],
                _ => of,
            },
        };
        let val = self.expr(of)?;
        if self.is_dead {
            return Ok(());
        }
        // The loop goes through the value as it was at the start.
        let val = match val.root {
            Some(root) if self.changes(body).local(root) => self.hold(val, of.ty),
            _ => val,
        };
        let block = Self::number(val);
        match *self.low.types.repr(of.ty) {
            Repr::List(item) => {
                self.each_item(block, item, |f, at| f.round(at, item, pattern, body))
            }
            Repr::Str => self.each_char(block, pattern, body),
            Repr::Set(item) => {
                self.each_entry(block, of.ty, |f, key, _| f.round(key, item, pattern, body))
            }
            Repr::Map(k, v) => self.each_entry(block, of.ty, |f, key, value| match pattern {
                Pattern::Any => f.eval_to(body, Dest::Drop),
                Pattern::Tuple(parts) if parts.len() == 2 => f.scoped(|f| {
                    f.name(key, k, &parts[0])?;
                    f.name(value, v, &parts[1])?;
                    f.eval_to(body, Dest::Drop)
                }),
                Pattern::Bind(PatternVar::Local(id)) => f.scoped(|f| {
                    // The pair as one value.
                    let vals =
                        [(key, k), (value, v)].map(|(at, ty)| (f.read(at, ty, Own::Lent), ty));
                    let pair = f.pair(vals, f.local_ty(*id));
                    f.bind(*id, pair, f.innermost(), false);
                    f.eval_to(body, Dest::Drop)
                }),
                _ => f.missing("this pattern"),
            }),
            _ => self.missing("a loop over this type"),
        }
    }

    /// `forall x in xs where c { p }` and `exists`. They are pure, so nothing changes while they run.
    pub fn quantifier(&mut self, q: &'p Quantifier) -> Res<Val> {
        let val = self.expr(&q.domain)?;
        if self.is_dead {
            return Ok(val);
        }
        let result = self.register(Num::I8);
        self.set(result, Op::Is(Arg::Int(i64::from(!q.exists))));
        self.block(|f, end| f.every(q, &q.names, Self::number(val), result, end))?;
        Ok(Val::num(Arg::Var(result)))
    }

    /// One loop for each name, the first outside. It goes to `end` when the result is known.
    fn every(
        &mut self,
        q: &'p Quantifier,
        names: &'p [LocalId],
        block: Arg,
        result: VarId,
        end: usize,
    ) -> Res<()> {
        let Some((name, inner)) = names.split_first() else {
            return self.block(|f, next| {
                f.scoped(|f| {
                    if let Some(filter) = &q.filter {
                        f.condition(filter, next)?;
                    }
                    if q.exists {
                        f.condition(&q.body, next)?;
                    } else {
                        f.block(|f, wrong| {
                            f.scoped(|f| f.condition(&q.body, wrong))?;
                            f.leave(next)
                        })?;
                    }
                    f.set(result, Op::Is(Arg::Int(i64::from(q.exists))));
                    f.leave(end)
                })
            });
        };
        let of = match *self.low.types.repr(q.domain.ty) {
            Repr::List(item) | Repr::Set(item) => item,
            _ => return self.missing("a quantifier over this type"),
        };
        let round = |f: &mut Self, at: Place| {
            f.scoped(|f| {
                let item = f.read(at, of, Own::Lent);
                f.bind(*name, item, f.innermost(), true);
                f.every(q, inner, block, result, end)
            })
        };
        if let Repr::List(_) = self.low.types.repr(q.domain.ty) {
            self.each_item(block, of, round)
        } else {
            self.each_entry(block, q.domain.ty, |f, key, _| round(f, key))
        }
    }

    /// Runs `go` with the place of each item of a list.
    fn each_item(
        &mut self,
        block: Arg,
        item: TyId,
        go: impl FnOnce(&mut Self, Place) -> Res<()>,
    ) -> Res<()> {
        let count = self.load(Num::I32, Place::new(block, 4));
        let size = self.low.types.size(item).0;
        self.count_to(count, |f, i| {
            let place = Place {
                base: block,
                at: 16,
                index: Some((i, size)),
            };
            let place = match f.low.types.num(item) {
                Some(_) => place,
                // It is named or taken apart, so it gets a register.
                None => Place::new(f.address(place), 0),
            };
            go(f, place)
        })
    }

    fn is_chars(&self, func: mosaic_ir::FuncId) -> bool {
        match &self.low.cx.program.funcs[func].body {
            FuncBody::Intrinsic(name) => {
                mosaic_ir::intrinsics::normalized(name.as_str()) == "string.chars"
            }
            _ => false,
        }
    }

    /// One round with an item.
    fn round(&mut self, at: Place, ty: TyId, pattern: &'p Pattern, body: &'p Expr) -> Res<()> {
        self.scoped(|f| {
            f.name(at, ty, pattern)?;
            f.eval_to(body, Dest::Drop)
        })
    }

    /// Names an item that the loop keeps.
    fn name(&mut self, at: Place, ty: TyId, pattern: &'p Pattern) -> Res<()> {
        if matches!(pattern, Pattern::Any) {
            return Ok(());
        }
        let val = self.read(at, ty, Own::Lent);
        let scope = self.innermost();
        self.test(val, ty, pattern, None, scope)?;
        self.name_parts(val, ty, pattern, scope, true)
    }

    /// A tuple of two values.
    fn pair(&mut self, vals: [(Val, TyId); 2], ty: TyId) -> Val {
        let piece = self.piece(ty);
        if let crate::layout::Parts::All(parts) = self.low.types.parts(ty) {
            for (part, (val, ty)) in parts.iter().zip(vals) {
                self.put(Place::new(Arg::Var(piece), part.at as i32), val, ty);
            }
        }
        self.full(piece);
        self.fresh(piece)
    }

    fn each_char(&mut self, text: Arg, pattern: &'p Pattern, body: &'p Expr) -> Res<()> {
        let bytes = self.load(Num::I32, Place::new(text, 4));
        let start = self.get(Num::Ptr, Op::Address(Place::new(text, 12)));
        let end = Place {
            base: text,
            at: 12,
            index: Some((bytes, 1)),
        };
        let end = self.get(Num::Ptr, Op::Address(end));
        let slot = self.slot(Num::Ptr);
        self.store(Num::Ptr, Place::new(Arg::Var(slot), 0), start);
        self.repeat(
            |f, label| {
                let at = f.load(Num::Ptr, Place::new(Arg::Var(slot), 0));
                let is_more = f.compare(Compare::LessUnsigned, Num::Ptr, at, end);
                f.unless(is_more, label)?;
                f.scoped(|f| {
                    let char = f.ask(Core::mosc_char_next, vec![Arg::Var(slot)]);
                    if let Pattern::Bind(PatternVar::Local(id)) = pattern {
                        f.bind(*id, Val::num(char), f.innermost(), false);
                    }
                    f.eval_to(body, Dest::Drop)
                })
            },
            |_| Ok(()),
        )
    }

    /// Runs `go` with the places of the key and the value of each entry.
    pub fn each_entry(
        &mut self,
        block: Arg,
        ty: TyId,
        go: impl FnOnce(&mut Self, Place, Place) -> Res<()>,
    ) -> Res<()> {
        let (k, v) = match *self.low.types.repr(ty) {
            Repr::Map(k, v) => (k, Some(v)),
            Repr::Set(k) => (k, None),
            _ => unreachable!("only maps and sets have entries"),
        };
        let (key_at, value_at, size) = self.low.types.entry(k, v);
        let used = self.load(Num::I32, Place::new(block, 8));
        self.count_to(used, |f, i| {
            let entry = Place {
                base: block,
                at: ENTRIES,
                index: Some((i, size)),
            };
            let entry = Place::new(f.address(entry), 0);
            let hash = f.load(Num::I32, entry);
            let is_there = f.compare(Compare::NotEqual, Num::I32, hash, Arg::Int(0));
            f.when(is_there, |f| {
                go(f, entry.plus(key_at), entry.plus(value_at))
            })
        })
    }

    fn range(
        &mut self,
        pattern: &'p Pattern,
        start: &'p Expr,
        end: &'p Expr,
        exclusive: bool,
        body: &'p Expr,
    ) -> Res<()> {
        let vals = self.operands(&[(start, false), (end, false)])?;
        if self.is_dead {
            return Ok(());
        }
        let Repr::Int(int) = *self.low.types.repr(start.ty) else {
            return self.missing("a range of something else than integers");
        };
        let (from, to) = (Self::number(vals[0]), Self::number(vals[1]));
        let num = Num::of(int);
        let (less, at_most) = if int.signed() {
            (Compare::Less, Compare::AtMost)
        } else {
            (Compare::LessUnsigned, Compare::AtMostUnsigned)
        };
        let round = |f: &mut Self, i: Arg| {
            f.scoped(|f| {
                if let Pattern::Bind(PatternVar::Local(id)) = pattern {
                    f.bind(*id, Val::num(i), f.innermost(), false);
                }
                f.eval_to(body, Dest::Drop)
            })
        };
        let add = |f: &mut Self, var, num, more| {
            f.set(var, Op::Binary(Binary::Add, num, Arg::Var(var), more));
        };
        if exclusive {
            let i = self.counter(num, from);
            return self.repeat(
                |f, label| {
                    let is_more = f.compare(less, num, Arg::Var(i), to);
                    f.unless(is_more, label)?;
                    round(f, Arg::Var(i))
                },
                |f| {
                    add(f, i, num, Arg::Int(1));
                    Ok(())
                },
            );
        }
        if int.bits() < 64 {
            // The counter goes one beyond the greatest number.
            let from = self.resize(from, int, IntTy::I64);
            let to = self.resize(to, int, IntTy::I64);
            let i = self.counter(Num::I64, from);
            return self.repeat(
                |f, label| {
                    let is_more = f.compare(Compare::AtMost, Num::I64, Arg::Var(i), to);
                    f.unless(is_more, label)?;
                    let number = f.convert(Convert::Cut, Num::I64, num, Arg::Var(i));
                    round(f, number)
                },
                |f| {
                    add(f, i, Num::I64, Arg::Int(1));
                    Ok(())
                },
            );
        }
        let i = self.counter(num, from);
        let is_first = self.compare(at_most, num, from, to);
        let goes_on = self.counter(Num::I8, is_first);
        self.repeat(
            |f, label| {
                f.unless(Arg::Var(goes_on), label)?;
                round(f, Arg::Var(i))
            },
            |f| {
                f.set(goes_on, Op::Compare(less, num, Arg::Var(i), to));
                let more = f.convert(Convert::Unsigned, Num::I8, num, Arg::Var(goes_on));
                add(f, i, num, more);
                Ok(())
            },
        )
    }
}
