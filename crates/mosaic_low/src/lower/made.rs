//! Functions that every program needs for its types: adding and ending owners, comparing, hashes, and functions as values.

use mosaic_c::Param;
use mosaic_c::types::layout::Repr;
use mosaic_ir::{FuncId, LocalId, Ty as IrTy, TyId, TypeTable};

use super::fun::{Dest, Fun, Home, Own, Val};
use super::{Low, Made, Res};
use crate::core::Core;
use crate::form::{Arg, Binary, Callee, Compare, Convert, Name, Num, Op, Pass, Place, Sign, Ty};
use crate::layout::{Part, Parts};

const POINTER: Pass = Pass {
    num: Num::Ptr,
    signed: false,
    owner: false,
};
const COUNT: Pass = Pass {
    num: Num::I32,
    signed: true,
    owner: false,
};
const BOOL: Pass = Pass {
    num: Num::I8,
    signed: false,
    owner: false,
};

/// How two values are compared.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum How {
    /// `==`
    Equal,
    /// As two keys, where a NaN is the same as a NaN.
    Same,
}

impl Low<'_> {
    /// The name of a function that is made here, and how it is called.
    pub(super) fn describe(&self, made: Made) -> (String, Sign) {
        let (name, params, result) = match made {
            Made::Keep(ty) => (self.named(ty, "keep"), vec![POINTER], None),
            Made::Drop(ty) => (self.named(ty, "drop"), vec![POINTER], None),
            Made::KeepAll(ty) => (self.named(ty, "keep_all"), vec![POINTER, COUNT], None),
            Made::DropAll(ty) => (self.named(ty, "drop_all"), vec![POINTER, COUNT], None),
            Made::KeepEntries(ty) => (self.named(ty, "keep_entries"), vec![POINTER, COUNT], None),
            Made::DropEntries(ty) => (self.named(ty, "drop_entries"), vec![POINTER, COUNT], None),
            Made::FreeBox(ty) => (self.named(ty, "free_box"), vec![POINTER; 2], None),
            Made::DropCaptures(func) => {
                let name = format!("{}.drop", self.cx.funcs[func]);
                (name, vec![POINTER], None)
            }
            Made::Equal(ty) => {
                let pass = self.types.pass(ty, false);
                (self.named(ty, "equal"), vec![pass; 2], Some(BOOL))
            }
            Made::Same(ty) => {
                let pass = self.types.pass(ty, false);
                (self.named(ty, "same"), vec![pass; 2], Some(BOOL))
            }
            Made::EqualAt(ty) => (self.named(ty, "equal_at"), vec![POINTER; 2], Some(BOOL)),
            Made::SameAt(ty) => (self.named(ty, "same_at"), vec![POINTER; 2], Some(BOOL)),
            Made::Order(ty) => {
                let pass = self.types.pass(ty, false);
                (self.named(ty, "order"), vec![pass; 2], Some(COUNT))
            }
            Made::Hash(ty) => {
                let pass = self.types.pass(ty, false);
                (self.named(ty, "hash"), vec![pass], Some(COUNT))
            }
            Made::HashAt(ty) => (self.named(ty, "hash_at"), vec![POINTER], Some(COUNT)),
            Made::Value(func, ty) => {
                let IrTy::Func { params, ret, .. } = self.cx.program.types.get(ty) else {
                    unreachable!("the type of a function value")
                };
                let name = format!("{}.call", self.cx.funcs[func]);
                return (name, self.value_sign(params, *ret));
            }
            Made::Global(id) => (format!("{}.compute", self.cx.globals[id]), vec![], None),
            Made::Condition(func, _) => {
                let name = format!("{}.holds", self.cx.funcs[func]);
                (name, vec![POINTER], Some(BOOL))
            }
            Made::Default(of, field) => {
                let of = &self.cx.program.structs[of];
                let name = format!("{}.{}.default", of.name, of.fields[field as usize].name);
                (name, vec![POINTER], None)
            }
            Made::Computed(comp, cell) => {
                let comp = &self.cx.program.comps[comp];
                let name = format!("{}.{}", comp.name, comp.cells[cell].name);
                (name, vec![POINTER], None)
            }
            Made::PartDefault(of, case, part) => {
                let of = &self.cx.program.enums[of];
                let case = &of.cases[case as usize];
                let name = format!("{}.{}.{part}.default", of.name, case.name);
                (name, vec![POINTER], None)
            }
        };
        (name, Sign { params, result })
    }

    fn named(&self, ty: TyId, what: &str) -> String {
        format!("{}.{what}", self.cx.layouts.name(ty))
    }

    /// Whether some value in a value of a type looks like this.
    pub(super) fn contains(&self, ty: TyId, wanted: &dyn Fn(&Repr) -> bool) -> bool {
        let mut seen = Vec::new();
        let mut waiting = vec![self.cx.layouts.base(ty)];
        while let Some(ty) = waiting.pop() {
            if seen.contains(&ty) {
                continue;
            }
            seen.push(ty);
            let repr = self.types.repr(ty);
            if wanted(repr) {
                return true;
            }
            let mut and = |ty: TyId| waiting.push(self.cx.layouts.base(ty));
            match repr {
                Repr::List(of) | Repr::Set(of) => and(*of),
                Repr::OptPointer(of) | Repr::OptBox(of) | Repr::Opt(of) => and(*of),
                Repr::Map(k, v) => {
                    and(*k);
                    and(*v);
                }
                Repr::Struct(id) => {
                    (self.cx.program.structs[*id].fields.iter()).for_each(|f| and(f.ty))
                }
                Repr::Tuple(parts) => parts.iter().for_each(|p| and(*p)),
                Repr::Enum(id) => (self.cx.program.enums[*id].cases.iter())
                    .flat_map(|c| &c.payload)
                    .for_each(|(_, ty)| and(*ty)),
                _ => {}
            }
        }
        false
    }
    fn has_float(&self, ty: TyId) -> bool {
        self.contains(ty, &|repr| matches!(repr, Repr::F32 | Repr::F64))
    }
}

impl<'p> Fun<'_, 'p> {
    /// Writes a function that is made here.
    pub fn make(&mut self, made: Made) -> Res<()> {
        match made {
            Made::Keep(ty) | Made::Drop(ty) => {
                let [x] = self.addresses();
                let (place, keeps) = (Place::new(x, 0), matches!(made, Made::Keep(_)));
                match (self.low.types.num(ty), keeps) {
                    (Some(_), true) => self.keep_at(place, ty),
                    (Some(_), false) => self.drop_at(place, ty),
                    (None, _) => self.owners(ty, place, keeps)?,
                }
            }
            Made::KeepAll(ty) | Made::DropAll(ty) => {
                let [items, count] = self.items();
                let size = self.low.types.size(ty).0;
                self.count_to(count, |f, i| {
                    let item = Place {
                        base: items,
                        at: 0,
                        index: Some((i, size)),
                    };
                    match made {
                        Made::KeepAll(_) => f.keep_at(item, ty),
                        _ => f.drop_at(item, ty),
                    }
                    Ok(())
                })?;
            }
            Made::KeepEntries(ty) | Made::DropEntries(ty) => {
                let [entries, count] = self.items();
                let (k, v) = match *self.low.types.repr(ty) {
                    Repr::Map(k, v) => (k, Some(v)),
                    Repr::Set(k) => (k, None),
                    _ => unreachable!("only maps and sets have entries"),
                };
                let (key_at, value_at, size) = self.low.types.entry(k, v);
                let parts = [(key_at, Some(k)), (value_at, v)].into_iter();
                let mut counted: Vec<_> = parts.filter_map(|(at, ty)| Some((at, ty?))).collect();
                counted.retain(|(_, ty)| self.low.types.counted(*ty));
                if counted.is_empty() {
                    return self.give_back(None);
                }
                self.count_to(count, |f, i| {
                    let entry = Place {
                        base: entries,
                        at: 0,
                        index: Some((i, size)),
                    };
                    let entry = Place::new(f.address(entry), 0);
                    let hash = f.load(Num::I32, entry);
                    let is_there = f.compare(Compare::NotEqual, Num::I32, hash, Arg::Int(0));
                    f.when(is_there, |f| {
                        for (at, ty) in counted {
                            match made {
                                Made::KeepEntries(_) => f.keep_at(entry.plus(at), ty),
                                _ => f.drop_at(entry.plus(at), ty),
                            }
                        }
                        Ok(())
                    })
                })?;
            }
            Made::FreeBox(ty) => {
                let [block, _] = self.addresses();
                let (at, size) = self.low.types.boxed(ty);
                self.drop_at(Place::new(block, at as i32), ty);
                self.run(Core::mos_free, vec![block, Arg::Int(size.into())]);
            }
            Made::DropCaptures(func) => {
                let [value] = self.addresses();
                for (ty, at) in self.low.captures(func).0 {
                    self.drop_at(Place::new(value, at as i32), ty);
                }
            }
            Made::EqualAt(ty) | Made::SameAt(ty) => {
                let how = match made {
                    Made::EqualAt(_) => How::Equal,
                    _ => How::Same,
                };
                let [a, b] = self.addresses();
                let a = self.read(Place::new(a, 0), ty, Own::Lent);
                let b = self.read(Place::new(b, 0), ty, Own::Lent);
                let equal = self.equal(a, b, ty, how);
                return self.give_back(Some(equal));
            }
            Made::HashAt(ty) => {
                let [x] = self.addresses();
                let x = self.read(Place::new(x, 0), ty, Own::Lent);
                let hash = self.hash(x, ty);
                return self.give_back(Some(hash));
            }
            Made::Equal(ty) | Made::Same(ty) => {
                let how = match made {
                    Made::Equal(_) => How::Equal,
                    _ => How::Same,
                };
                let (a, b) = (self.value_param(ty), self.value_param(ty));
                self.make_equal(a, b, ty, how)?;
            }
            Made::Order(ty) => {
                let (a, b) = (self.value_param(ty), self.value_param(ty));
                self.make_order(a, b, ty)?;
            }
            Made::Hash(ty) => {
                let x = self.value_param(ty);
                self.make_hash(x, ty)?;
            }
            Made::Value(func, ty) => return self.make_value(func, ty),
            Made::Global(id) => return self.make_global(id),
            Made::Default(..) | Made::PartDefault(..) | Made::Computed(..) => {
                return self.make_default(made);
            }
            Made::Condition(func, ty) => {
                let [x] = self.addresses();
                let x = self.read(Place::new(x, 0), ty, Own::Lent);
                let params = self.low.params(func);
                let arg = self.pass(x, ty, params[0]);
                let to = Callee::Func(self.low.func(func));
                let holds = self.called(to, vec![arg], TypeTable::BOOL);
                let holds = self.take(holds, TypeTable::BOOL);
                return self.give_back(Some(holds));
            }
        }
        if !self.is_dead {
            self.give_back(None)?;
        }
        Ok(())
    }

    /// Parameters that are addresses.
    pub fn addresses<const N: usize>(&mut self) -> [Arg; N] {
        [(); N].map(|()| Arg::Var(self.param(Ty::Num(Num::Ptr), false, TypeTable::VOID)))
    }
    fn items(&mut self) -> [Arg; 2] {
        [Num::Ptr, Num::I32].map(|num| Arg::Var(self.param(Ty::Num(num), false, TypeTable::VOID)))
    }

    /// A parameter that is lent.
    fn value_param(&mut self, ty: TyId) -> Val {
        let what = match self.low.types.num(ty) {
            Some(num) => Ty::Num(num),
            None => Ty::At(self.low.types.of(ty)),
        };
        let var = self.param(what, false, ty);
        let val = self.fresh(var);
        Val {
            own: if self.low.types.counted(ty) {
                Own::Lent
            } else {
                Own::Plain
            },
            ..val
        }
    }

    /// Adds or ends the owners of all parts of a value.
    fn owners(&mut self, ty: TyId, x: Place, keep: bool) -> Res<()> {
        let each = |f: &mut Self, part: Part| {
            let place = x.plus(part.at);
            match (part.boxed, keep) {
                (true, true) => {
                    let block = f.load(Num::Ptr, place);
                    f.keep_block(block, false);
                }
                (true, false) => f.drop_box(place, part.ty),
                (false, true) => f.keep_at(place, part.ty),
                (false, false) => f.drop_at(place, part.ty),
            }
        };
        match self.low.types.parts(ty) {
            Parts::All(parts) => parts.into_iter().for_each(|part| each(self, part)),
            Parts::If(part, has) => {
                let has = self.load(Num::I8, x.plus(has));
                self.when(has, |f| {
                    each(f, part);
                    Ok(())
                })?;
            }
            Parts::Cases(tag, cases) => {
                let on = self.load(tag, x);
                let mut all = Vec::new();
                for (case, parts) in cases.into_iter().enumerate() {
                    if (parts.iter()).any(|p| p.boxed || self.low.types.counted(p.ty)) {
                        let branch = self.branch(|f| {
                            parts.into_iter().for_each(|part| each(f, part));
                            Ok(())
                        })?;
                        all.push((vec![case as i64], branch));
                    }
                }
                let other = self.branch(|_| Ok(()))?;
                self.switch(on, tag, all, other);
            }
        }
        Ok(())
    }

    /// Stops when the stack is full.
    pub fn check_depth(&mut self) {
        let here = self.get(Num::Ptr, Op::Frame);
        let end = Place::new(Self::of_core(Core::mos_stack_end), 0);
        let end = self.load(Num::Ptr, end);
        let is_deep = self.compare(Compare::LessUnsigned, Num::Ptr, here, end);
        self.stop(Some(is_deep), Core::mos_stop_deep, vec![Arg::Here]);
    }

    /// Whether two values are equal.
    pub fn equal(&mut self, a: Val, b: Val, ty: TyId, how: How) -> Arg {
        let how = match how {
            How::Same if self.low.has_float(ty) => how,
            _ => How::Equal,
        };
        let repr = self.low.types.repr(ty);
        let (args, num) = self.both(a, b, ty);
        match (repr, num) {
            (Repr::Unit | Repr::Nothing, _) => Arg::Int(1),
            (Repr::Str, _) => self.ask(Core::mosc_str_eq, args.to_vec()),
            (Repr::OptPointer(of), _) if matches!(self.low.types.repr(*of), Repr::Str) => {
                self.ask(Core::mosc_str_eq_some, args.to_vec())
            }
            (_, Some(num)) if !self.low.types.counted(ty) => {
                let [a, b] = args;
                let equal = self.compare(Compare::Equal, num, a, b);
                if how == How::Equal || !num.is_float() {
                    return equal;
                }
                let a = self.compare(Compare::NotEqual, num, a, a);
                let b = self.compare(Compare::NotEqual, num, b, b);
                let nan = self.binary(Binary::And, Num::I8, a, b);
                self.binary(Binary::Or, Num::I8, equal, nan)
            }
            _ => {
                let made = match how {
                    How::Equal => Made::Equal(ty),
                    How::Same => Made::Same(ty),
                };
                let call = self.made(made, args.to_vec());
                self.get(Num::I8, Op::Call(call))
            }
        }
    }

    fn both(&mut self, a: Val, b: Val, ty: TyId) -> ([Arg; 2], Option<Num>) {
        let num = self.low.types.num(ty);
        let a = self.lent_arg(a);
        (([a, self.lent_arg(b)]), num)
    }

    /// Ends a function with 0 or 1 unless a condition holds.
    fn or_give(&mut self, test: Arg, result: i64) -> Res<()> {
        self.if_else(test, |_| Ok(()), |f| f.give_back(Some(Arg::Int(result))))
    }

    fn make_equal(&mut self, a: Val, b: Val, ty: TyId, how: How) -> Res<()> {
        if self.low.cx.layouts.is_recursive(ty) {
            self.check_depth();
        }
        let ([x, y], _) = self.both(a, b, ty);
        let has_float = self.low.has_float(ty);
        // With a NaN in it, a value isn't equal to itself.
        let knows_itself = how == How::Same || !has_float;
        let is_block = self.low.types.num(ty).is_some();
        if is_block && knows_itself {
            let differs = self.compare(Compare::NotEqual, Num::Ptr, x, y);
            self.or_give(differs, 1)?;
        }
        let repr = self.low.types.repr(ty);
        match *repr {
            Repr::List(of) => {
                let count = self.load(Num::I32, Place::new(x, 4));
                let other = self.load(Num::I32, Place::new(y, 4));
                let equal = self.compare(Compare::Equal, Num::I32, count, other);
                self.or_give(equal, 0)?;
                let size = self.low.types.size(of).0;
                self.count_to(count, |f, i| {
                    let [a, b] = [x, y].map(|xs| Place {
                        base: xs,
                        at: 16,
                        index: Some((i, size)),
                    });
                    let a = f.read(a, of, Own::Lent);
                    let b = f.read(b, of, Own::Lent);
                    let equal = f.equal(a, b, of, how);
                    f.or_give(equal, 0)
                })?;
            }
            Repr::Map(..) | Repr::Set(_) => {
                let value = match *repr {
                    Repr::Map(_, v) => {
                        let made = match how {
                            How::Same if self.low.has_float(v) => Made::SameAt(v),
                            _ => Made::EqualAt(v),
                        };
                        Arg::Of(Name::Func(self.low.make(made)))
                    }
                    _ => Arg::Int(0),
                };
                let kind = Self::data(self.low.map_kind(ty));
                let equal = self.ask(Core::mosc_map_eq, vec![x, y, value, kind]);
                return self.give_back(Some(equal));
            }
            Repr::OptPointer(of) | Repr::OptBox(of) => {
                let a_none = self.compare(Compare::Equal, Num::Ptr, x, Arg::Int(0));
                let b_none = self.compare(Compare::Equal, Num::Ptr, y, Arg::Int(0));
                let any_none = self.binary(Binary::Or, Num::I8, a_none, b_none);
                self.when(any_none, |f| {
                    let both = f.binary(Binary::And, Num::I8, a_none, b_none);
                    f.give_back(Some(both))
                })?;
                let (a, b) = (self.inside(x, ty), self.inside(y, ty));
                let equal = self.equal(a, b, of, how);
                return self.give_back(Some(equal));
            }
            _ => {
                let (x, y) = (Place::new(x, 0), Place::new(y, 0));
                let all = |f: &mut Self, parts: Vec<Part>| -> Res<()> {
                    for part in parts {
                        let a = f.part(x, part, Own::Lent, None);
                        let b = f.part(y, part, Own::Lent, None);
                        let equal = f.equal(a, b, part.ty, how);
                        if equal != Arg::Int(1) {
                            f.or_give(equal, 0)?;
                        }
                    }
                    Ok(())
                };
                match self.low.types.parts(ty) {
                    Parts::All(parts) => all(self, parts)?,
                    Parts::If(part, has) => {
                        let a = self.load(Num::I8, x.plus(has));
                        let b = self.load(Num::I8, y.plus(has));
                        let equal = self.compare(Compare::Equal, Num::I8, a, b);
                        self.or_give(equal, 0)?;
                        self.or_give(a, 1)?;
                        all(self, vec![part])?;
                    }
                    Parts::Cases(tag, cases) => {
                        let a = self.load(tag, x);
                        let b = self.load(tag, y);
                        let equal = self.compare(Compare::Equal, tag, a, b);
                        self.or_give(equal, 0)?;
                        let mut branches = Vec::new();
                        for (case, parts) in cases.into_iter().enumerate() {
                            if !parts.is_empty() {
                                let branch = self.branch(|f| all(f, parts))?;
                                branches.push((vec![case as i64], branch));
                            }
                        }
                        let other = self.branch(|_| Ok(()))?;
                        self.switch(a, tag, branches, other);
                    }
                }
            }
        }
        self.give_back(Some(Arg::Int(1)))
    }

    /// The value in an optional that is a pointer and not null.
    pub fn inside(&mut self, block: Arg, optional: TyId) -> Val {
        match *self.low.types.repr(optional) {
            Repr::OptBox(of) => {
                let at = self.low.types.boxed(of).0;
                self.read(Place::new(block, at as i32), of, Own::Lent)
            }
            _ => Val {
                own: Own::Lent,
                ..Val::num(block)
            },
        }
    }

    /// -1 if `a` comes before `b`, 0 if they are equal, 1 if it comes after, and 2 when a NaN decides.
    pub fn order(&mut self, a: Val, b: Val, ty: TyId) -> Arg {
        let ([x, y], num) = self.both(a, b, ty);
        match (self.low.types.repr(ty), num) {
            (Repr::Unit | Repr::Nothing, _) => Arg::Int(0),
            (Repr::Str, _) => self.ask(Core::mosc_str_order, vec![x, y]),
            (_, Some(num)) if !self.low.types.counted(ty) => {
                let less = self.less(ty);
                let after = self.compare(less, num, y, x);
                let before = self.compare(less, num, x, y);
                let after = self.convert(Convert::Unsigned, Num::I8, Num::I32, after);
                let before = self.convert(Convert::Unsigned, Num::I8, Num::I32, before);
                let order = self.binary(Binary::Sub, Num::I32, after, before);
                if !num.is_float() {
                    return order;
                }
                // Two if none of them holds.
                let equal = self.compare(Compare::Equal, num, x, y);
                let equal = self.convert(Convert::Unsigned, Num::I8, Num::I32, equal);
                let some = self.binary(Binary::Or, Num::I32, after, before);
                let some = self.binary(Binary::Or, Num::I32, some, equal);
                let none = self.binary(Binary::Xor, Num::I32, some, Arg::Int(1));
                let none = self.binary(Binary::ShiftLeft, Num::I32, none, Arg::Int(1));
                self.binary(Binary::Or, Num::I32, order, none)
            }
            _ => {
                let call = self.made(Made::Order(ty), vec![x, y]);
                self.get(Num::I32, Op::Call(call))
            }
        }
    }

    /// How numbers of a type are compared.
    pub fn less(&self, ty: TyId) -> Compare {
        let is_float = self.low.types.num(ty).is_some_and(Num::is_float);
        if is_float || self.low.types.signed(ty) {
            Compare::Less
        } else {
            Compare::LessUnsigned
        }
    }

    fn make_order(&mut self, a: Val, b: Val, ty: TyId) -> Res<()> {
        let ([x, y], _) = self.both(a, b, ty);
        let Parts::All(parts) = self.low.types.parts(ty) else {
            return self.missing("the order of this type");
        };
        if self.low.types.num(ty).is_some() {
            return self.missing("the order of this type");
        }
        for part in parts {
            let a = self.part(Place::new(x, 0), part, Own::Lent, None);
            let b = self.part(Place::new(y, 0), part, Own::Lent, None);
            let order = self.order(a, b, part.ty);
            let differs = self.compare(Compare::NotEqual, Num::I32, order, Arg::Int(0));
            self.when(differs, |f| f.give_back(Some(order)))?;
        }
        self.give_back(Some(Arg::Int(0)))
    }

    /// The hash of a value, which is never 0.
    pub fn hash(&mut self, x: Val, ty: TyId) -> Arg {
        let arg = self.lent_arg(x);
        let num = self.low.types.num(ty);
        match (self.low.types.repr(ty), num) {
            (Repr::Unit | Repr::Nothing, _) => Arg::Int(1),
            (Repr::Str, _) => self.ask(Core::mos_str_hash, vec![arg]),
            (Repr::OptPointer(of), _) if matches!(self.low.types.repr(*of), Repr::Str) => {
                self.ask(Core::mosc_str_hash_some, vec![arg])
            }
            (_, Some(num)) if !self.low.types.counted(ty) => {
                if num.is_float() {
                    let arg = self.widen_float(num, arg);
                    return self.ask(Core::mosc_hash_f64, vec![arg]);
                }
                let how = if self.low.types.signed(ty) {
                    Convert::Signed
                } else {
                    Convert::Unsigned
                };
                let arg = match num {
                    Num::I64 => arg,
                    _ => self.convert(how, num, Num::I64, arg),
                };
                self.ask(Core::mosc_hash_u64, vec![arg])
            }
            _ => {
                let call = self.made(Made::Hash(ty), vec![arg]);
                self.get(Num::I32, Op::Call(call))
            }
        }
    }

    /// A `float` with the same value.
    pub fn widen_float(&mut self, num: Num, arg: Arg) -> Arg {
        match (num, arg) {
            (Num::F32, Arg::Float(_)) | (Num::F64, _) => arg,
            _ => self.convert(Convert::Float, Num::F32, Num::F64, arg),
        }
    }

    /// The hash of several things in a row.
    fn hash_and(&mut self, hash: Arg, next: Arg) -> Arg {
        let hash = self.convert(Convert::Unsigned, Num::I32, Num::I64, hash);
        let next = self.convert(Convert::Unsigned, Num::I32, Num::I64, next);
        let hash = self.binary(Binary::ShiftLeft, Num::I64, hash, Arg::Int(32));
        let both = self.binary(Binary::Or, Num::I64, hash, next);
        self.ask(Core::mosc_hash_u64, vec![both])
    }

    fn make_hash(&mut self, x: Val, ty: TyId) -> Res<()> {
        if self.low.cx.layouts.is_recursive(ty) {
            self.check_depth();
        }
        let block = self.lent_arg(x);
        match *self.low.types.repr(ty) {
            Repr::List(of) => {
                let count = self.load(Num::I32, Place::new(block, 4));
                let start = self.convert(Convert::Unsigned, Num::I32, Num::I64, count);
                let start = self.ask(Core::mosc_hash_u64, vec![start]);
                let hash = self.register(Num::I32);
                self.set(hash, Op::Is(start));
                let size = self.low.types.size(of).0;
                self.count_to(count, |f, i| {
                    let item = Place {
                        base: block,
                        at: 16,
                        index: Some((i, size)),
                    };
                    let item = f.read(item, of, Own::Lent);
                    let next = f.hash(item, of);
                    let next = f.hash_and(Arg::Var(hash), next);
                    f.set(hash, Op::Is(next));
                    Ok(())
                })?;
                self.give_back(Some(Arg::Var(hash)))
            }
            Repr::Map(..) | Repr::Set(_) => {
                let value = match *self.low.types.repr(ty) {
                    Repr::Map(_, v) => Arg::Of(Name::Func(self.low.make(Made::HashAt(v)))),
                    _ => Arg::Int(0),
                };
                let kind = Self::data(self.low.map_kind(ty));
                let hash = self.ask(Core::mosc_map_hash, vec![block, value, kind]);
                self.give_back(Some(hash))
            }
            Repr::OptPointer(of) | Repr::OptBox(of) => {
                let is_some = self.compare(Compare::NotEqual, Num::Ptr, block, Arg::Int(0));
                self.or_give(is_some, 1)?;
                let x = self.inside(block, ty);
                let hash = self.hash(x, of);
                self.give_back(Some(hash))
            }
            _ => {
                let x = Place::new(block, 0);
                let all = |f: &mut Self, start: i64, parts: Vec<Part>| {
                    let mut hash = Arg::Int(start);
                    for part in parts {
                        let part_val = f.part(x, part, Own::Lent, None);
                        let next = f.hash(part_val, part.ty);
                        hash = f.hash_and(hash, next);
                    }
                    f.give_back(Some(hash))
                };
                match self.low.types.parts(ty) {
                    Parts::All(parts) => all(self, 1, parts),
                    Parts::If(part, has) => {
                        let has = self.load(Num::I8, x.plus(has));
                        self.or_give(has, 1)?;
                        all(self, 2, vec![part])
                    }
                    Parts::Cases(tag, cases) => {
                        let on = self.load(tag, x);
                        let mut branches = Vec::new();
                        for (case, parts) in cases.into_iter().enumerate() {
                            let branch = self.branch(|f| all(f, case as i64 + 1, parts))?;
                            branches.push((vec![case as i64], branch));
                        }
                        let other = self.branch(|f| f.give_back(Some(Arg::Int(1))))?;
                        self.switch(on, tag, branches, other);
                        Ok(())
                    }
                }
            }
        }
    }

    /// A function that is called as a value, and calls one of the program.
    fn make_value(&mut self, func: FuncId, ty: TyId) -> Res<()> {
        let program = self.low.cx.program;
        let f = &program.funcs[func];
        let IrTy::Func { params, ret, .. } = program.types.get(ty) else {
            unreachable!("the type of a function value")
        };
        self.go_to(f.span);
        if f.is_async {
            return self.missing("async functions");
        }
        params
            .iter()
            .chain([ret])
            .try_for_each(|ty| self.known(*ty))?;
        self.result_param(*ret);
        let [_] = self.addresses();
        if self.low.is_wrapped(func) {
            let code = &self.low.cx.wrappers[&func];
            self.locals = Some(&code.locals);
            for (i, _) in params.iter().enumerate() {
                self.local_param(LocalId(i as u32), Param::Lent);
            }
            return self.body(&code.expr, *ret);
        }
        let vals: Vec<_> = params
            .iter()
            .map(|ty| (self.value_param(*ty), *ty))
            .collect();
        let how = self.low.params(func);
        let args = (vals.into_iter().zip(how))
            .map(|((val, ty), how)| self.pass(val, ty, how))
            .collect();
        let to = Callee::Func(self.low.func(func));
        let result = self.called(to, args, *ret);
        self.return_val(result, *ret)
    }

    /// The parameter with the address of the result, if the result is no number.
    pub fn result_param(&mut self, ret: TyId) {
        let Some(ret) = self.low.result(ret) else {
            return;
        };
        let place = self.low.types.num(ret).is_none().then(|| {
            let layout = self.low.types.of(ret);
            let var = self.param(Ty::At(layout), false, ret);
            Place::new(Arg::Var(var), 0)
        });
        self.result = Some((ret, place));
    }

    /// The parameter for a local.
    pub fn local_param(&mut self, id: LocalId, how: Param) {
        let ty = self.local_ty(id);
        let is_large = self.low.types.num(ty).is_none();
        let var = if how == Param::Changed {
            let layout = self.low.types.of(ty);
            let var = self.param(Ty::At(layout), false, ty);
            return self.set_home(id, Home::Place(Place::new(Arg::Var(var), 0)));
        } else if is_large {
            let layout = self.low.types.of(ty);
            let owns = how == Param::Given && self.low.types.counted(ty);
            self.param(Ty::At(layout), owns, ty)
        } else {
            let num = self.low.types.num(ty).expect("a number");
            let owns = how == Param::Given && self.low.types.counted(ty);
            self.param(Ty::Num(num), owns, ty)
        };
        self.set_home(id, Home::Var(var));
    }

    /// The body of a function: its value is the result.
    pub fn body(&mut self, e: &'p mosaic_ir::Expr, ret: TyId) -> Res<()> {
        match self.result {
            None => self.eval_to(e, Dest::Drop)?,
            Some((_, Some(place))) => self.eval_to(e, Dest::Place(place))?,
            Some((ty, None)) => {
                let var = self.new_var(ty);
                self.eval_to(e, Dest::Var(var))?;
                if !self.is_dead {
                    let val = self.fresh(var);
                    return self.return_val(val, ret);
                }
            }
        }
        if !self.is_dead {
            self.give_back(None)?;
        }
        Ok(())
    }

    /// Returns a value that is there.
    pub fn return_val(&mut self, val: Val, ret: TyId) -> Res<()> {
        if self.is_dead {
            return Ok(());
        }
        match self.result {
            None => self.give_back(None),
            Some((_, Some(place))) => {
                self.put(place, val, ret);
                self.give_back(None)
            }
            Some((_, None)) => {
                let result = self.take(val, ret);
                self.give_back(Some(result))
            }
        }
    }
}
