//! Data: texts, constants whose bytes are known, and what the core has to know about types.

use std::sync::Arc;

use mosaic_base::Symbol;
use mosaic_c::types::layout::Repr;
use mosaic_ir::{
    Const, Conversion, Expr, ExprKind, FuncBody, FuncId, GlobalId, LocalId, TyId, locale,
};
use mosaic_locale::data::packed;

use super::fun::{Fun, Own, Val};
use super::{Global, Low, Made, Res};
use crate::core::Core;
use crate::form::{Arg, Compare, Data, DataId, Layout, LayoutId, Name, Num, Place, Ty};
use crate::layout::{Parts, up};

/// The count of owners that is never changed.
const STATIC: u32 = u32::MAX;

/// Data that is being written.
#[derive(Default)]
pub(super) struct Bytes {
    bytes: Vec<u8>,
    addresses: Vec<(u32, Name)>,
}

impl Bytes {
    pub(super) fn of(size: u32) -> Self {
        Self {
            bytes: vec![0; size as usize],
            addresses: Vec::new(),
        }
    }
    /// A string as the core has it.
    fn text(text: &str) -> Self {
        let mut data = Self::of(12 + text.len() as u32 + 1);
        data.u32(0, STATIC);
        data.u32(4, text.len() as u32);
        data.u32(8, text.chars().count() as u32);
        data.at(12, text.as_bytes());
        data
    }
    pub(super) fn at(&mut self, at: u32, bytes: &[u8]) {
        self.bytes[at as usize..][..bytes.len()].copy_from_slice(bytes);
    }
    pub(super) fn u32(&mut self, at: u32, value: u32) {
        self.at(at, &value.to_le_bytes());
    }
    fn number(&mut self, at: u32, num: Num, value: i64) {
        self.at(at, &value.to_le_bytes()[..num.size() as usize]);
    }
    pub(super) fn address(&mut self, at: u32, of: Name) {
        self.addresses.push((at, of));
    }
}

impl Low<'_> {
    pub(super) fn add_data(
        &mut self,
        name: &str,
        align: u32,
        data: Bytes,
        can_change: bool,
    ) -> DataId {
        let name = self.name(name);
        let mut addresses = data.addresses;
        addresses.sort_by_key(|(at, _)| *at);
        self.data.push(Data {
            name,
            align,
            bytes: data.bytes,
            addresses,
            can_change,
        })
    }

    /// Fills data that was added before anybody knew what is in it.
    pub(super) fn fill_data(&mut self, id: DataId, mut data: Bytes) {
        data.addresses.sort_by_key(|(at, _)| *at);
        self.data[id].bytes = data.bytes;
        self.data[id].addresses = data.addresses;
    }

    /// A string of the program.
    pub(super) fn text(&mut self, text: Symbol) -> Name {
        if text == Symbol::EMPTY {
            return Name::Core(Core::mos_no_text);
        }
        if let Some(id) = self.texts.get(&text) {
            return Name::Data(*id);
        }
        let data = Bytes::text(text.as_str());
        let short: String = text.as_str().chars().take(20).collect();
        let id = self.add_data(&format!("text {short:?}"), 8, data, false);
        self.texts.insert(text, id);
        Name::Data(id)
    }

    /// A list with the bytes of a file.
    fn file(&mut self, bytes: &Arc<[u8]>) -> Name {
        if bytes.is_empty() {
            return Name::Core(Core::mos_no_items);
        }
        if let Some(id) = self.files.get(bytes) {
            return Name::Data(*id);
        }
        let count = bytes.len() as u32;
        let mut data = Bytes::of(16 + count);
        data.u32(0, STATIC);
        data.u32(4, count);
        data.u32(8, count);
        data.at(16, bytes);
        let id = self.add_data("file", 8, data, false);
        self.files.insert(Arc::clone(bytes), id);
        Name::Data(id)
    }

    /// The tables of languages that `function` of the library reads. What is in them is known when all functions are.
    pub(super) fn languages(&mut self, function: &'static str) -> DataId {
        self.language_calls.insert(function);
        if self.languages.is_none() {
            self.languages = Some(self.add_data("languages", 8, Bytes::default(), false));
        }
        self.languages.expect("just made")
    }

    /// Writes these tables.
    pub(super) fn fill_languages(&mut self) {
        let Some(id) = self.languages else { return };
        let program = self.cx.program;
        let tags: Vec<&str> = program.languages.iter().map(|tag| tag.as_str()).collect();
        let calls: Vec<&str> = self.language_calls.iter().copied().collect();
        let words: Vec<&str> = if self.language_calls.contains("unit_text") {
            locale::words(program).into_iter().collect()
        } else {
            Vec::new()
        };
        let text = packed(&tags, &calls, &words).text();
        self.fill_data(id, Bytes::text(&text));
    }

    /// Text for C, with a zero behind it.
    pub(super) fn c_text(&mut self, text: &str) -> DataId {
        let key = Symbol::new(text);
        if let Some(id) = self.c_texts.get(&key) {
            return *id;
        }
        let mut data = Bytes::of(text.len() as u32 + 1);
        data.at(0, text.as_bytes());
        let id = self.add_data(&format!("c {text:?}"), 1, data, false);
        self.c_texts.insert(key, id);
        id
    }

    /// The `mos_type` of a type: its size, and what adds and ends owners for several in a row.
    pub(super) fn kind(&mut self, ty: TyId) -> DataId {
        let first = self.cx.layouts.first(ty);
        if let Some(id) = self.kinds.get(&first) {
            return *id;
        }
        let mut data = Bytes::of(24);
        data.u32(0, self.types.size(ty).0);
        let name = format!("{}.type", self.cx.layouts.name(first));
        // It can need itself, so it is there before the functions are.
        let id = self.add_data(&name, 8, data, false);
        self.kinds.insert(first, id);
        if self.types.counted(ty) {
            let keep = Name::Func(self.make(Made::KeepAll(ty)));
            let drop = Name::Func(self.make(Made::DropAll(ty)));
            self.data[id].addresses = vec![(8, keep), (16, drop)];
        }
        id
    }

    /// The `mosc_map_kind` of a map or set. It starts with the `mos_type` of its entries.
    pub(super) fn map_kind(&mut self, ty: TyId) -> DataId {
        let base = self.cx.layouts.base(ty);
        if let Some(id) = self.map_kinds.get(&base) {
            return *id;
        }
        let (k, v) = match *self.types.repr(ty) {
            Repr::Map(k, v) => (k, Some(v)),
            Repr::Set(k) => (k, None),
            _ => unreachable!("only maps and sets have entries"),
        };
        let (key_at, value_at, size) = self.types.entry(k, v);
        let mut data = Bytes::of(72);
        data.u32(0, size);
        data.u32(24, key_at);
        data.u32(28, value_at);
        data.u32(32, v.map_or(0, |v| self.types.size(v).0));
        let name = format!("{}.kind", self.cx.layouts.name(base));
        let id = self.add_data(&name, 8, data, false);
        self.map_kinds.insert(base, id);
        // The core calls the first two even if they have nothing to do.
        let mut addresses = vec![
            (8, Name::Func(self.make(Made::KeepEntries(base)))),
            (16, Name::Func(self.make(Made::DropEntries(base)))),
            (40, Name::Func(self.make(Made::HashAt(k)))),
            (48, Name::Func(self.make(Made::SameAt(k)))),
            (56, Name::Data(self.kind(k))),
        ];
        if let Some(v) = v {
            addresses.push((64, Name::Data(self.kind(v))));
        }
        self.data[id].addresses = addresses;
        id
    }

    /// The types and offsets of what a function value has captured, and the size of its block. A `mos_fn` and the address of the function
    /// come before them.
    pub(super) fn captures(&self, func: FuncId) -> (Vec<(TyId, u32)>, u32) {
        let f = &self.cx.program.funcs[func];
        let mut at = 24;
        let all = (0..f.captures)
            .map(|i| {
                let ty = f.locals[LocalId(i)].ty;
                let (size, align) = self.types.size(ty);
                let start = up(at, align);
                at = start + size;
                (ty, start)
            })
            .collect();
        (all, up(at, 8))
    }

    /// The layout of a function value with captures.
    pub(super) fn closure_layout(&mut self, func: FuncId) -> LayoutId {
        if let Some(id) = self.closure_layouts.get(&func) {
            return *id;
        }
        let (captures, size) = self.captures(func);
        let mut parts = vec![
            (Symbol::new("owners"), 0, Ty::Num(Num::I32)),
            (Symbol::new("kind"), 8, Ty::Num(Num::Ptr)),
            (Symbol::new("call"), 16, Ty::Num(Num::Ptr)),
        ];
        for (i, (ty, at)) in captures.into_iter().enumerate() {
            let name = self.cx.program.funcs[func].locals[LocalId(i as u32)].name;
            let ty = match self.types.num(ty) {
                Some(num) => Ty::Num(num),
                None => Ty::In(self.types.of(ty), 1),
            };
            parts.push((name, at, ty));
        }
        let id = self.types.layouts.push(Layout {
            name: Symbol::new(&format!("{}.data", self.cx.funcs[func])),
            size,
            align: 8,
            parts,
        });
        self.closure_layouts.insert(func, id);
        id
    }

    /// The `mos_fn_kind` of a function with captures.
    pub(super) fn closure_kind(&mut self, func: FuncId) -> DataId {
        if let Some(id) = self.closures.get(&func) {
            return *id;
        }
        let (captures, size) = self.captures(func);
        let mut data = Bytes::of(24);
        data.u32(0, size);
        if captures.iter().any(|(ty, _)| self.types.counted(*ty)) {
            let drop = self.make(Made::DropCaptures(func));
            data.address(8, Name::Func(drop));
        }
        let name = format!("{}.kind", self.cx.funcs[func]);
        let id = self.add_data(&name, 8, data, false);
        self.closures.insert(func, id);
        id
    }

    /// A function without captures as a value.
    pub(super) fn value_of(&mut self, func: FuncId, ty: TyId) -> DataId {
        let ty = self.cx.layouts.base(ty);
        let call = self.make(Made::Value(func, ty));
        if let Some(id) = self.values.get(&call) {
            return *id;
        }
        let mut data = Bytes::of(24);
        data.u32(0, STATIC);
        data.address(16, Name::Func(call));
        let name = format!("{}.value", self.cx.funcs[func]);
        let id = self.add_data(&name, 8, data, false);
        self.values.insert(call, id);
        id
    }

    /// Whether the bytes of a value are known.
    pub(super) fn is_static(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Const(_) | ExprKind::None => true,
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
                parts.iter().all(|p| self.is_static(p))
            }
            ExprKind::Variant(case, parts) => {
                let has_box = match self.types.parts(e.ty) {
                    Parts::Cases(_, cases) => cases[*case as usize].iter().any(|p| p.boxed),
                    _ => false,
                };
                !has_box && parts.iter().all(|p| self.is_static(p))
            }
            ExprKind::Some(of) | ExprKind::Convert(Conversion::Wrap, of) => {
                !matches!(self.types.repr(e.ty), Repr::OptBox(_)) && self.is_static(of)
            }
            ExprKind::Convert(Conversion::Retag | Conversion::Refine, of) => self.is_static(of),
            ExprKind::List(items) => {
                items.is_empty()
                    || matches!(self.types.repr(e.ty), Repr::List(_))
                        && items.iter().all(|p| self.is_static(p))
            }
            ExprKind::Map(entries) => entries.is_empty(),
            ExprKind::Closure(func, captures) => {
                captures.is_empty()
                    && !self.cx.has_instance(*func)
                    && !matches!(self.cx.program.funcs[*func].body, FuncBody::None)
            }
            _ => false,
        }
    }

    /// The number that `none` is, for optionals that are numbers.
    pub(super) fn none(&self, ty: TyId) -> i64 {
        match self.types.repr(ty) {
            Repr::OptBool => 2,
            Repr::OptCase { wide } => {
                if *wide {
                    i64::from(u16::MAX)
                } else {
                    i64::from(u8::MAX)
                }
            }
            _ => 0,
        }
    }

    /// The number that a constant is, if it is an integer.
    pub(super) fn integer(&self, value: &Const) -> Option<i64> {
        Some(match value {
            Const::Bool(v) => i64::from(*v),
            Const::Int(v) => *v as i64,
            Const::Char(v) => i64::from(u32::from(*v)),
            Const::Color(v) => i64::from(*v),
            Const::Void => 0,
            Const::Float(_) | Const::Str(_) | Const::Bytes(_) => return None,
        })
    }

    /// Writes a value whose bytes are known.
    fn write(&mut self, out: &mut Bytes, at: u32, e: &Expr) {
        match &e.kind {
            ExprKind::Const(value) => self.write_const(out, at, e.ty, value),
            ExprKind::None => {
                // Without a number, everything is 0 already.
                if let Some(num) = self.types.num(e.ty) {
                    out.number(at, num, self.none(e.ty));
                }
            }
            ExprKind::Struct(values) | ExprKind::Tuple(values) => {
                let Parts::All(parts) = self.types.parts(e.ty) else {
                    unreachable!("a struct")
                };
                for (part, value) in parts.iter().zip(values) {
                    self.write(out, at + part.at, value);
                }
            }
            ExprKind::Variant(case, values) => match self.types.parts(e.ty) {
                Parts::Cases(tag, cases) => {
                    out.number(at, tag, i64::from(*case));
                    for (part, value) in cases[*case as usize].iter().zip(values) {
                        self.write(out, at + part.at, value);
                    }
                }
                _ => {
                    let num = self.types.num(e.ty).expect("a number");
                    out.number(at, num, i64::from(*case));
                }
            },
            ExprKind::Some(of) | ExprKind::Convert(Conversion::Wrap, of) => {
                self.write(out, at, of);
                if let Parts::If(_, has) = self.types.parts(e.ty) {
                    out.at(at + has, &[1]);
                }
            }
            ExprKind::Convert(_, of) => self.write(out, at, of),
            ExprKind::List(_) | ExprKind::Map(_) | ExprKind::Closure(..) => {
                let name = self.static_block(e);
                out.address(at, name);
            }
            _ => unreachable!("a value whose bytes aren't known"),
        }
    }

    fn write_const(&mut self, out: &mut Bytes, at: u32, ty: TyId, value: &Const) {
        let num = self.types.num(ty).expect("a constant that is a number");
        match value {
            Const::Str(text) => {
                let name = self.text(*text);
                return out.address(at, name);
            }
            Const::Bytes(bytes) => {
                let name = self.file(bytes);
                return out.address(at, name);
            }
            _ => {}
        }
        let float = match value {
            Const::Float(v) => *v,
            Const::Int(v) => *v as f64,
            _ => 0.0,
        };
        match num {
            Num::F64 => out.at(at, &float.to_le_bytes()),
            Num::F32 => out.at(at, &(float as f32).to_le_bytes()),
            _ => out.number(at, num, self.integer(value).expect("an integer")),
        }
    }

    /// A list, map, set or function value whose bytes are known.
    fn static_block(&mut self, e: &Expr) -> Name {
        match &e.kind {
            ExprKind::Closure(func, _) => Name::Data(self.value_of(*func, e.ty)),
            ExprKind::List(items) if !items.is_empty() => {
                let Repr::List(of) = *self.types.repr(e.ty) else {
                    unreachable!("a list")
                };
                let size = self.types.size(of).0;
                let count = items.len() as u32;
                let mut data = Bytes::of(16 + count * size);
                data.u32(0, STATIC);
                data.u32(4, count);
                data.u32(8, count);
                for (i, item) in items.iter().enumerate() {
                    self.write(&mut data, 16 + i as u32 * size, item);
                }
                Name::Data(self.add_data("list", 8, data, false))
            }
            _ => Name::Core(self.empty(e.ty)),
        }
    }

    /// An empty list, map or set.
    pub(super) fn empty(&self, ty: TyId) -> Core {
        match self.types.repr(ty) {
            Repr::List(_) => Core::mos_no_items,
            _ => Core::mos_no_entries,
        }
    }

    /// A constant of the program.
    fn global(&mut self, id: GlobalId) -> Global {
        if let Some(global) = self.globals.get(&id) {
            return *global;
        }
        let global = &self.cx.program.globals[id];
        let name = self.cx.globals[id].clone();
        let (size, align) = self.types.size(global.ty);
        let made = if self.is_static(&global.value.expr) {
            let mut data = Bytes::of(size);
            self.write(&mut data, 0, &global.value.expr);
            Global::Data(self.add_data(&name, align.max(8), data, false))
        } else {
            let data = Bytes::of(size + 1);
            Global::Computed(self.add_data(&name, align.max(8), data, true), size)
        };
        self.globals.insert(id, made);
        made
    }
}

impl<'p> Fun<'_, 'p> {
    /// A constant of a primitive type.
    pub fn constant(&mut self, ty: TyId, value: &Const) -> Val {
        match value {
            Const::Str(text) => return Val::num(Arg::Of(self.low.text(*text))),
            Const::Bytes(bytes) => return Val::num(Arg::Of(self.low.file(bytes))),
            _ => {}
        }
        let num = self.low.types.num(ty).expect("a constant that is a number");
        if !num.is_float() {
            let value = self.low.integer(value).expect("an integer");
            return Val::num(Arg::Int(value));
        }
        let value = match value {
            Const::Float(v) => *v,
            Const::Int(v) => *v as f64,
            _ => 0.0,
        };
        Val::num(Arg::Float(value))
    }

    /// A value as data, if its bytes are known and it isn't simpler to build it.
    pub fn static_value(&mut self, e: &'p Expr) -> Option<Val> {
        let is_block = self.low.types.num(e.ty) == Some(Num::Ptr)
            && matches!(
                e.kind,
                ExprKind::List(_) | ExprKind::Map(_) | ExprKind::Closure(..)
            );
        let is_large = self.low.types.num(e.ty).is_none() && self.low.types.size(e.ty).0 > 16;
        if !is_block && !is_large || !self.low.is_static(e) {
            return None;
        }
        if is_block {
            return Some(Val::num(Arg::Of(self.low.static_block(e))));
        }
        let (size, align) = self.low.types.size(e.ty);
        let mut data = Bytes::of(size);
        self.low.write(&mut data, 0, e);
        let id = self.low.add_data("value", align.max(8), data, false);
        Some(Val::place(Place::new(Self::data(id), 0), Own::Plain))
    }

    /// The value of a constant of the program.
    pub fn global(&mut self, id: GlobalId) -> Res<Val> {
        let ty = self.low.cx.program.globals[id].ty;
        self.known(ty)?;
        let (data, own) = match self.low.global(id) {
            Global::Data(data) => (data, Own::Plain),
            Global::Computed(data, has) => {
                let is_there = self.load(Num::I8, Place::new(Self::data(data), has as i32));
                let is_missing = self.compare(Compare::Equal, Num::I8, is_there, Arg::Int(0));
                self.when(is_missing, |f| {
                    let call = f.made(Made::Global(id), Vec::new());
                    f.push(crate::form::StmtKind::Call(call));
                    Ok(())
                })?;
                (data, Own::Lent)
            }
        };
        Ok(self.read(Place::new(Self::data(data), 0), ty, own))
    }

    /// Computes a constant.
    pub fn make_global(&mut self, id: GlobalId) -> Res<()> {
        let global = &self.low.cx.program.globals[id];
        let Global::Computed(data, has) = self.low.global(id) else {
            unreachable!("a constant that is computed")
        };
        self.locals = Some(&global.value.locals);
        self.go_to(global.value.expr.span);
        let place = Place::new(Self::data(data), 0);
        self.scoped(|f| f.eval_to(&global.value.expr, super::fun::Dest::Place(place)))?;
        self.store(Num::I8, place.plus(has), Arg::Int(1));
        if !self.is_dead {
            self.give_back(None)?;
        }
        Ok(())
    }
}
