//! Expressions.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{Conversion, Expr, ExprKind, IntTy, JsonOp, RefinedId, TyId, TypeTable, stops};

use super::fun::{At, Dest, Fun, Home, Own, Val};
use super::{Made, Res};
use crate::core::Core;
use crate::form::{Arg, Call, Callee, Compare, Convert, Name, Num, Op, Place, StmtKind};
use crate::layout::Parts;

impl<'p> Fun<'_, 'p> {
    /// The value of an expression.
    pub fn expr(&mut self, e: &'p Expr) -> Res<Val> {
        let nothing = Val::num(Arg::Int(0));
        if self.is_dead {
            return Ok(nothing);
        }
        let at = self.go_to(e.span);
        self.known(e.ty)?;
        let val = match self.static_value(e) {
            Some(val) => val,
            None => self.dynamic(e)?,
        };
        self.at = at;
        Ok(if self.is_dead { nothing } else { val })
    }

    fn dynamic(&mut self, e: &'p Expr) -> Res<Val> {
        Ok(match &e.kind {
            ExprKind::Const(value) => self.constant(e.ty, value),
            ExprKind::Local(id) => {
                let id = *id;
                match self.home(id) {
                    Home::Var(var) => {
                        let val = self.fresh(var);
                        let own = if !self.low.types.counted(e.ty) {
                            Own::Plain
                        } else if self.vars[var].owns && self.is_last(e, id) {
                            Own::Has(var)
                        } else {
                            Own::Lent
                        };
                        match (val.at, own) {
                            // A number is copied, because the local can change before it is used.
                            (At::Num(arg), Own::Plain) if self.local_use(id).is_changed => {
                                let num = self.low.types.num(e.ty).expect("a number");
                                Val::num(self.get(num, Op::Is(arg)))
                            }
                            (at, _) => Val {
                                at,
                                own,
                                root: Some(id),
                            },
                        }
                    }
                    Home::Place(place) => {
                        let val = self.read(place, e.ty, Own::Lent);
                        Val {
                            root: Some(id),
                            ..val
                        }
                    }
                }
            }
            ExprKind::Global(id) => self.global(*id)?,
            ExprKind::Unary(op, a) => self.unary(*op, a)?,
            ExprKind::Binary(op, a, b) => self.both_sides(*op, a, b)?,
            ExprKind::Convert(how, of) => self.conversion(*how, of, e.ty)?,
            ExprKind::Struct(_)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::None
            | ExprKind::Some(_) => self.built(e)?,
            ExprKind::Field(of, i) => {
                let whole = self.expr(of)?;
                if self.is_dead {
                    return Ok(whole);
                }
                let (At::Mem(place), Parts::All(parts)) = (whole.at, self.low.types.parts(of.ty))
                else {
                    return self.missing("fields of services");
                };
                self.part(place, parts[*i as usize], Own::Lent, whole.root)
            }
            ExprKind::List(items) => self.list(items, e.ty)?,
            ExprKind::Map(entries) => self.map(entries, e.ty)?,
            ExprKind::Concat(parts) => self.concat(parts, e.ty)?,
            ExprKind::Call(func, _, args) => self.call(*func, args, e)?,
            ExprKind::CallMut(func, _, place, args) => self.call_mut(*func, place, args, e)?,
            ExprKind::CallValue(callee, args) => self.call_value(callee, args, e)?,
            ExprKind::Closure(func, captures) => self.closure(*func, captures, e)?,
            ExprKind::Block(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Is(..) => self.branching(e)?,
            ExprKind::Try { value, wrap } => self.try_value(value, *wrap)?,
            ExprKind::Panic(message) => self.panic(message)?,
            ExprKind::CheckRefined(id, of) => self.check_refined(*id, of, e.ty)?,

            ExprKind::Cell(_) | ExprKind::Emit(..) | ExprKind::Reload(_) => {
                return self.missing("functions of components");
            }
            ExprKind::Token(_) => return self.missing("tokens of a theme"),
            ExprKind::CallService(service, method, args) => {
                match self.service_method(*service, *method) {
                    Some(func) => self.call(func, args, e)?,
                    None => return self.missing("services with a state, a `mount` or a `watch`"),
                }
            }
            ExprKind::ServiceCell(service, cell) => self.service_cell(*service, *cell, e.ty)?,
            ExprKind::MakeService(..) => return self.missing("services with a state"),
            ExprKind::Await(_) | ExprKind::Spawn(_) => return self.missing("async functions"),
            ExprKind::Background(..) | ExprKind::Known(_) => {
                return self.missing("works in the background");
            }
            ExprKind::ViewBlock(_) | ExprKind::MakeView(_) => return self.missing("views"),
            ExprKind::Json(op, of) => {
                let val = self.expr(of)?;
                if self.is_dead {
                    return Ok(val);
                }
                match op {
                    JsonOp::Encode => self.encode(val, of.ty, [Arg::Int(0); 2], e.ty)?,
                    JsonOp::Decode => self.decode(val, Arg::Int(0), e.ty)?,
                }
            }
            ExprKind::Quantifier(q) => self.quantifier(q)?,
            ExprKind::Render(_)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..) => return self.missing("specs and tests"),
            ExprKind::CallTrait { .. } | ExprKind::Error => {
                return self.missing("a program with mistakes");
            }
        })
    }

    /// Evaluates an expression whose value goes to a place.
    pub fn eval_to(&mut self, e: &'p Expr, dest: Dest) -> Res<()> {
        if self.is_dead {
            return Ok(());
        }
        let is_branch = matches!(
            e.kind,
            ExprKind::Block(..) | ExprKind::If(..) | ExprKind::Match(..)
        );
        let is_large = self.low.types.num(e.ty).is_none();
        let place = match dest {
            Dest::Var(var) if is_large => Some(Place::new(Arg::Var(var), 0)),
            Dest::Place(place) => Some(place),
            _ => None,
        };
        if is_branch {
            let at = self.go_to(e.span);
            self.known(e.ty)?;
            self.branch_to(e, dest)?;
            self.at = at;
        } else if let Some(place) = place
            && is_large
            && matches!(
                e.kind,
                ExprKind::Struct(_)
                    | ExprKind::Tuple(_)
                    | ExprKind::Variant(..)
                    | ExprKind::None
                    | ExprKind::Some(_)
            )
        {
            let at = self.go_to(e.span);
            self.known(e.ty)?;
            self.scoped(|f| f.build(e, place))?;
            if let Dest::Var(var) = dest {
                self.full(var);
            }
            self.at = at;
        } else {
            self.scoped(|f| {
                let val = f.expr(e)?;
                if !f.is_dead {
                    f.deliver(val, e.ty, dest);
                }
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Evaluates expressions from the first to the last. With `true`, an owner of the value will be wanted, and only that is said here:
    /// whoever uses it takes it.
    pub fn operands(&mut self, parts: &[(&'p Expr, bool)]) -> Res<Vec<Val>> {
        let mut vals = Vec::with_capacity(parts.len());
        for (i, (e, _)) in parts.iter().enumerate() {
            let val = self.expr(e)?;
            if self.is_dead {
                vals.push(val);
                continue;
            }
            let changes = |f: &Self, root| {
                (parts[i + 1..].iter())
                    .any(|(later, _)| !is_simple(later) && f.changes(later).local(root))
            };
            self.keep_captures(val, changes);
            let is_changed = val.root.is_some_and(|root| changes(self, root));
            vals.push(if is_changed {
                self.hold(val, e.ty)
            } else {
                val
            });
        }
        Ok(vals)
    }

    /// How a value that somebody only looks at is given to a function.
    pub fn lent_arg(&mut self, val: Val) -> Arg {
        match val.at {
            At::Num(arg) => arg,
            At::Mem(place) => self.address(place),
        }
    }

    // Conversions --------------------------------------------------------------------------------------------------------

    fn conversion(&mut self, how: Conversion, of: &'p Expr, ty: TyId) -> Res<Val> {
        match how {
            Conversion::ToString => return self.text_of(of),
            Conversion::TextView => return self.missing("views"),
            _ => {}
        }
        let val = self.expr(of)?;
        if self.is_dead {
            return Ok(val);
        }
        let (from, to) = (self.low.types.num(of.ty), self.low.types.num(ty));
        match how {
            Conversion::IntToInt => {
                let (Repr::Int(from), Repr::Int(to)) =
                    (self.low.types.repr(of.ty), self.low.types.repr(ty))
                else {
                    return self.missing("this conversion");
                };
                Ok(Val::num(self.resize(Self::number(val), *from, *to)))
            }
            Conversion::IntToFloat => {
                let (Repr::Int(from), Some(to)) = (self.low.types.repr(of.ty), to) else {
                    return self.missing("this conversion");
                };
                Ok(Val::num(self.float_of(Self::number(val), *from, to)))
            }
            Conversion::FloatToFloat => {
                let (Some(from), Some(to)) = (from, to) else {
                    return self.missing("this conversion");
                };
                Ok(if from == to {
                    val
                } else {
                    Val::num(self.convert(Convert::Float, from, to, Self::number(val)))
                })
            }
            Conversion::Wrap => self.some(val, of.ty, ty),
            Conversion::Retag | Conversion::Refine if from == to => Ok(val),
            _ => self.missing("this conversion"),
        }
    }

    /// An integer of another type that it fits into.
    pub fn resize(&mut self, arg: Arg, from: IntTy, to: IntTy) -> Arg {
        let (a, b) = (Num::of(from), Num::of(to));
        match (from.bits().cmp(&to.bits()), arg) {
            (std::cmp::Ordering::Equal, _) => arg,
            (std::cmp::Ordering::Less, _) if from.signed() => {
                self.convert(Convert::Signed, a, b, arg)
            }
            (std::cmp::Ordering::Less, _) => self.convert(Convert::Unsigned, a, b, arg),
            _ => self.convert(Convert::Cut, a, b, arg),
        }
    }

    pub fn float_of(&mut self, arg: Arg, from: IntTy, to: Num) -> Arg {
        // The generators only know this for 32 and 64 bits.
        let (arg, from) = if from.bits() < 32 {
            (self.resize(arg, from, IntTy::I32), IntTy::I32)
        } else {
            (arg, from)
        };
        let how = if from.signed() {
            Convert::FromSigned
        } else {
            Convert::FromUnsigned
        };
        self.convert(how, Num::of(from), to, arg)
    }

    // Values with parts --------------------------------------------------------------------------------------------------

    /// A value with parts, in a piece of the stack if it is no number.
    fn built(&mut self, e: &'p Expr) -> Res<Val> {
        if self.low.types.num(e.ty).is_none() {
            let piece = self.piece(e.ty);
            self.build(e, Place::new(Arg::Var(piece), 0))?;
            self.full(piece);
            return Ok(self.fresh(piece));
        }
        match &e.kind {
            ExprKind::Variant(case, _) => Ok(Val::num(Arg::Int(i64::from(*case)))),
            ExprKind::None => Ok(Val::num(Arg::Int(self.low.none(e.ty)))),
            ExprKind::Some(of) => {
                let val = self.expr(of)?;
                if self.is_dead {
                    return Ok(val);
                }
                self.some(val, of.ty, e.ty)
            }
            _ => unreachable!("structs aren't numbers"),
        }
    }

    /// Writes a value with parts to a place.
    fn build(&mut self, e: &'p Expr, place: Place) -> Res<()> {
        match &e.kind {
            ExprKind::Struct(values) | ExprKind::Tuple(values) => {
                let vals = self.parts_of(values)?;
                let Parts::All(parts) = self.low.types.parts(e.ty) else {
                    unreachable!("a struct")
                };
                for (part, (val, ty)) in parts.iter().zip(vals) {
                    self.put(place.plus(part.at), val, ty);
                }
            }
            ExprKind::Variant(case, values) => {
                let vals = self.parts_of(values)?;
                self.put_case(place, *case, vals, e.ty);
            }
            ExprKind::None => self.put_none(place, e.ty),
            ExprKind::Some(of) => {
                let val = self.expr(of)?;
                if !self.is_dead {
                    self.put_some(place, val, of.ty, e.ty);
                }
            }
            _ => unreachable!("a value with parts"),
        }
        Ok(())
    }

    fn parts_of(&mut self, values: &'p [Expr]) -> Res<Vec<(Val, TyId)>> {
        let wants: Vec<_> = values.iter().map(|v| (v, true)).collect();
        let vals = self.operands(&wants)?;
        Ok(vals.into_iter().zip(values.iter().map(|v| v.ty)).collect())
    }

    /// Writes a case of an enum.
    pub fn put_case(&mut self, place: Place, case: u32, vals: Vec<(Val, TyId)>, ty: TyId) {
        if self.is_dead {
            return;
        }
        let Parts::Cases(tag, mut cases) = self.low.types.parts(ty) else {
            unreachable!("an enum with payloads")
        };
        self.store(tag, place, Arg::Int(i64::from(case)));
        for (part, (val, ty)) in cases.swap_remove(case as usize).into_iter().zip(vals) {
            if part.boxed {
                let block = self.new_box(val, ty);
                self.store(Num::Ptr, place.plus(part.at), block);
            } else {
                self.put(place.plus(part.at), val, ty);
            }
        }
    }

    /// A case of an enum.
    pub fn case(&mut self, case: u32, vals: Vec<(Val, TyId)>, ty: TyId) -> Val {
        if self.low.types.num(ty).is_some() {
            return Val::num(Arg::Int(i64::from(case)));
        }
        let piece = self.piece(ty);
        self.put_case(Place::new(Arg::Var(piece), 0), case, vals, ty);
        self.full(piece);
        self.fresh(piece)
    }

    fn put_none(&mut self, place: Place, ty: TyId) {
        match self.low.types.parts(ty) {
            Parts::If(_, has) => self.store(Num::I8, place.plus(has), Arg::Int(0)),
            _ => unreachable!("an optional that is no number"),
        }
    }

    fn put_some(&mut self, place: Place, val: Val, of: TyId, ty: TyId) {
        match self.low.types.parts(ty) {
            Parts::If(_, has) => {
                self.put(place, val, of);
                self.store(Num::I8, place.plus(has), Arg::Int(1));
            }
            _ => unreachable!("an optional that is no number"),
        }
    }

    /// A new box with a value. Whoever gets it is its owner.
    fn new_box(&mut self, val: Val, ty: TyId) -> Arg {
        let (at, size) = self.low.types.boxed(ty);
        let args = vec![Arg::Int(size.into())];
        let block = self.block_of(Op::Call(Self::core(Core::mosc_box_new, args)));
        self.put(Place::new(Arg::Var(block), at as i32), val, ty);
        Arg::Give(block)
    }

    /// `none`
    pub fn none_of(&mut self, ty: TyId) -> Val {
        if self.low.types.num(ty).is_some() {
            return Val::num(Arg::Int(self.low.none(ty)));
        }
        let piece = self.piece(ty);
        self.put_none(Place::new(Arg::Var(piece), 0), ty);
        self.full(piece);
        self.fresh(piece)
    }

    /// An optional that holds a value.
    pub fn some(&mut self, val: Val, of: TyId, ty: TyId) -> Res<Val> {
        if self.is_dead {
            return Ok(val);
        }
        Ok(match self.low.types.repr(ty) {
            Repr::Opt(_) => {
                let piece = self.piece(ty);
                self.put_some(Place::new(Arg::Var(piece), 0), val, of, ty);
                self.full(piece);
                self.fresh(piece)
            }
            Repr::OptBox(_) => {
                let block = self.new_box(val, of);
                let var = self.owned(ty, Op::Is(block));
                self.fresh(var)
            }
            _ => val,
        })
    }

    /// The value in an optional that isn't `none`.
    pub fn unwrapped(&mut self, val: Val, ty: TyId) -> Val {
        match (self.low.types.repr(ty), val.at) {
            (Repr::Opt(_), At::Mem(place)) => {
                let Parts::If(part, _) = self.low.types.parts(ty) else {
                    unreachable!("an optional")
                };
                self.only_part(val, place, part)
            }
            (Repr::OptBox(of), At::Num(block)) => {
                let at = self.low.types.boxed(*of).0;
                let inner = self.read(Place::new(block, at as i32), *of, Own::Lent);
                Val {
                    root: val.root,
                    ..inner
                }
            }
            _ => val,
        }
    }

    /// A part that has all owners of the whole.
    pub fn only_part(&mut self, whole: Val, place: Place, part: crate::layout::Part) -> Val {
        let inner = self.part(place, part, whole.own, whole.root);
        let Own::Has(var) = whole.own else {
            return inner;
        };
        if part.boxed || !self.low.types.counted(part.ty) || !self.vars[var].owns {
            return inner;
        }
        match inner.at {
            At::Mem(_) => Val {
                own: whole.own,
                ..inner
            },
            // The owner comes into a register.
            At::Num(_) => {
                let num = self.low.types.num(part.ty).expect("a number");
                let moved = self.owned(part.ty, Op::Load(num, place.plus(part.at)));
                self.empty(var);
                Val {
                    root: whole.root,
                    ..self.fresh(moved)
                }
            }
        }
    }

    /// 1 if an optional has no value.
    pub fn is_none(&mut self, val: Val, ty: TyId) -> Arg {
        match (val.at, self.low.types.parts(ty)) {
            (At::Mem(place), Parts::If(_, has)) => {
                let has = self.load(Num::I8, place.plus(has));
                self.not(has)
            }
            (At::Num(arg), _) => {
                let num = self.low.types.num(ty).expect("a number");
                let none = Arg::Int(self.low.none(ty));
                self.compare(Compare::Equal, num, arg, none)
            }
            _ => unreachable!("an optional"),
        }
    }

    // Collections --------------------------------------------------------------------------------------------------------

    fn list(&mut self, items: &'p [Expr], ty: TyId) -> Res<Val> {
        let of = match *self.low.types.repr(ty) {
            Repr::List(of) => of,
            Repr::Set(of) => return self.set_of(items, of, ty),
            _ => return self.missing("this list"),
        };
        let vals = self.parts_of(items)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let size = self.low.types.size(of).0;
        let count = Arg::Int(items.len() as i64);
        let args = vec![count, Arg::Int(size.into())];
        let list = self.owned(ty, Op::Call(Self::core(Core::mos_list_new, args)));
        for (i, (val, _)) in vals.into_iter().enumerate() {
            let place = Place::new(Arg::Var(list), 16 + i as i32 * size as i32);
            self.put(place, val, of);
        }
        self.store(Num::I32, Place::new(Arg::Var(list), 4), count);
        Ok(self.fresh(list))
    }

    /// An empty map or set with room, in a piece of the stack, because what changes it wants its address.
    pub fn new_table(&mut self, count: Arg, ty: TyId) -> Arg {
        let kind = Self::data(self.low.map_kind(ty));
        let args = vec![count, kind];
        let table = self.owned(ty, Op::Call(Self::core(Core::mos_map_new, args)));
        let table = self.fresh(table);
        let slot = self.slot(Num::Ptr);
        let table = self.take(table, ty);
        self.store(Num::Ptr, Place::new(Arg::Var(slot), 0), table);
        Arg::Var(slot)
    }

    fn set_of(&mut self, items: &'p [Expr], of: TyId, ty: TyId) -> Res<Val> {
        let vals = self.parts_of(items)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let slot = self.new_table(Arg::Int(items.len() as i64), ty);
        for (val, _) in vals {
            self.insert(slot, val, of, ty);
        }
        let set = self.owned(ty, Op::Load(Num::Ptr, Place::new(slot, 0)));
        Ok(self.fresh(set))
    }

    /// Adds an item to the set in a piece of the stack. Gives 1 if it was there already.
    pub fn insert(&mut self, slot: Arg, item: Val, of: TyId, ty: TyId) -> Arg {
        let key = self.pointer(item, of);
        let found = self.slot(Num::I8);
        let kind = Self::data(self.low.map_kind(ty));
        self.ask(Core::mosc_map_open, vec![slot, key, Arg::Var(found), kind]);
        self.load(Num::I8, Place::new(Arg::Var(found), 0))
    }

    fn map(&mut self, entries: &'p [(Expr, Expr)], ty: TyId) -> Res<Val> {
        let wants: Vec<_> = (entries.iter())
            .flat_map(|(k, v)| [(k, false), (v, true)])
            .collect();
        let vals = self.operands(&wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let Repr::Map(k, v) = *self.low.types.repr(ty) else {
            return self.missing("this map");
        };
        let kind = Self::data(self.low.map_kind(ty));
        let args = vec![Arg::Int(entries.len() as i64), kind];
        let map = self.owned(ty, Op::Call(Self::core(Core::mos_map_new, args)));
        for pair in vals.chunks(2) {
            self.put_entry(map, pair[0], k, pair[1], v, ty);
        }
        Ok(self.fresh(map))
    }

    /// `map[key] = value` for a map in a register.
    pub fn put_entry(
        &mut self,
        map: crate::form::VarId,
        key: Val,
        k: TyId,
        value: Val,
        v: TyId,
        ty: TyId,
    ) {
        let key = self.pointer(key, k);
        let value = self.given_pointer(value, v);
        let kind = Self::data(self.low.map_kind(ty));
        let given = self.fresh(map);
        let given = self.take(given, ty);
        let args = vec![given, key, value, kind];
        self.refill(map, Op::Call(Self::core(Core::mosc_map_put, args)));
    }

    /// The address of a value whose owners go to whoever reads it.
    pub fn given_pointer(&mut self, val: Val, ty: TyId) -> Arg {
        match (val.at, val.own) {
            (At::Mem(place), Own::Has(var)) => {
                self.empty(var);
                self.address(place)
            }
            (At::Mem(_), Own::Lent) => {
                let copy = self.hold(val, ty);
                self.given_pointer(copy, ty)
            }
            (At::Mem(place), Own::Plain) => self.address(place),
            (At::Num(_), _) => {
                let num = self.low.types.num(ty).expect("a number");
                let slot = self.slot(num);
                let arg = self.take(val, ty);
                self.store(num, Place::new(Arg::Var(slot), 0), arg);
                Arg::Var(slot)
            }
        }
    }

    // Stopping and leaving early -----------------------------------------------------------------------------------------

    /// `panic(message)`
    pub fn panic(&mut self, message: &'p Expr) -> Res<Val> {
        let val = self.expr(message)?;
        if !self.is_dead {
            let text = Self::number(val);
            let bytes = self.load(Num::I32, Place::new(text, 4));
            let bytes = self.convert(Convert::Unsigned, Num::I32, Num::I64, bytes);
            let start = self.get(Num::Ptr, Op::Address(Place::new(text, 12)));
            let code = Self::data(self.low.c_text("program.panic"));
            self.stop(None, Core::mos_stop, vec![code, start, bytes, Arg::Here]);
        }
        Ok(Val::num(Arg::Int(0)))
    }

    /// `e?`
    fn try_value(&mut self, value: &'p Expr, wrap: Option<u32>) -> Res<Val> {
        let val = self.expr(value)?;
        if self.is_dead {
            return Ok(val);
        }
        let Some((ret, _)) = self.result else {
            return self.missing("`?` in a function without a result");
        };
        if let Repr::Enum(id) = *self.low.types.repr(value.ty) {
            // A `Result`: the first case has the value, the second the error.
            let At::Mem(place) = val.at else {
                unreachable!("a result has a payload")
            };
            let enums = &self.low.cx.program.enums;
            let error_ty = enums[id].cases[1].payload[0].1;
            let Parts::Cases(tag, cases) = self.low.types.parts(value.ty) else {
                unreachable!("an enum with payloads")
            };
            let case = self.load(tag, place);
            let is_error = self.compare(Compare::NotEqual, tag, case, Arg::Int(0));
            self.when(is_error, |f| {
                let mut error = (f.only_part(val, place, cases[1][0]), error_ty);
                if let Some(case) = wrap {
                    let Repr::Enum(result) = *f.low.types.repr(ret) else {
                        return f.missing("this `?`");
                    };
                    let wide = f.low.cx.program.enums[result].cases[1].payload[0].1;
                    error = (f.case(case, vec![error], wide), wide);
                }
                let result = f.case(1, vec![error], ret);
                f.return_val(result, ret)
            })?;
            return Ok(match cases[0].first() {
                Some(part) => self.only_part(val, place, *part),
                None => Val::num(Arg::Int(0)),
            });
        }
        let is_none = self.is_none(val, value.ty);
        self.when(is_none, |f| {
            let none = f.none_of(ret);
            f.return_val(none, ret)
        })?;
        Ok(self.unwrapped(val, value.ty))
    }

    /// Whether a value belongs to a refinement type, as an optional.
    fn check_refined(&mut self, id: RefinedId, of: &'p Expr, ty: TyId) -> Res<Val> {
        let val = self.expr(of)?;
        if self.is_dead {
            return Ok(val);
        }
        let refined = &self.low.cx.program.refined[id];
        let func = self.low.target(refined.condition);
        let holds = if stops::can_stop(self.low.cx.program, func, &|_| false) {
            // Where the condition stops, it isn't true.
            let base = self.low.cx.layouts.base(refined.base);
            let condition = Arg::Of(Name::Func(self.low.make(Made::Condition(func, base))));
            let value = self.pointer(val, of.ty);
            self.ask(Core::mosc_holds, vec![condition, value])
        } else {
            let how = self.low.params(func)[0];
            // The value is still needed afterwards.
            let own = match val.own {
                Own::Has(_) => Own::Lent,
                own => own,
            };
            let arg = self.pass(Val { own, ..val }, of.ty, how);
            let to = Callee::Func(self.low.func(func));
            let holds = self.called(to, vec![arg], TypeTable::BOOL);
            Self::number(holds)
        };
        let result = self.new_var(ty);
        self.if_else(
            holds,
            |f| {
                let some = f.some(val, of.ty, ty)?;
                f.deliver(some, ty, Dest::Var(result));
                Ok(())
            },
            |f| {
                let none = f.none_of(ty);
                f.deliver(none, ty, Dest::Var(result));
                Ok(())
            },
        )?;
        Ok(self.fresh(result))
    }

    /// What a function gives, as a value.
    pub fn called(&mut self, to: Callee, mut args: Vec<Arg>, ty: TyId) -> Val {
        let Some(ty) = self.low.result(ty) else {
            let call = Call { to, args };
            if self.low.cx.is_never(ty) {
                self.push(StmtKind::Stop {
                    when: None,
                    how: call,
                });
                self.is_dead = true;
            } else {
                self.push(StmtKind::Call(call));
            }
            return Val::num(Arg::Int(0));
        };
        match self.low.types.num(ty) {
            None => {
                let piece = self.piece(ty);
                args.insert(0, Arg::Out(piece));
                self.push(StmtKind::Call(Call { to, args }));
                self.filled(piece);
                self.fresh(piece)
            }
            Some(_) if self.low.types.counted(ty) => {
                let var = self.owned(ty, Op::Call(Call { to, args }));
                self.fresh(var)
            }
            Some(num) => Val::num(self.get(num, Op::Call(Call { to, args }))),
        }
    }
}

/// Whether evaluating an expression can't change anything, as far as one can see at once.
fn is_simple(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::Local(_) | ExprKind::Global(_) | ExprKind::None => true,
        ExprKind::Field(of, _) => is_simple(of),
        _ => false,
    }
}
