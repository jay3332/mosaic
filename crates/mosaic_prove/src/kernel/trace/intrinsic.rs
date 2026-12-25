//! Functions that every backend brings along.

use std::rc::Rc;

use mosaic_ir::{BinaryOp, Func, IntTy, Ty, const_intrinsics as c, intrinsics::normalized};

use super::{LONGEST, Result, Tracer};
use crate::kernel::graph::Range;
use crate::kernel::op::{self, Bits, Id, Op, Scalar};
use crate::kernel::value::Value;

/// An argument, as far as it is known.
#[derive(Clone, Debug)]
enum Arg {
    Int(i128),
    Real(f64),
    Text(Rc<str>),
    List(Rc<Vec<Value>>),
    Map(Rc<Vec<(Value, Value)>>),
    Other,
}

impl Tracer<'_> {
    fn arg(&self, value: &Value) -> Arg {
        match value {
            Value::Num(id) => match self.known(*id) {
                Some(Scalar::Int(value)) => Arg::Int(value),
                Some(Scalar::Real(value)) => Arg::Real(value),
                None => Arg::Other,
            },
            Value::Str(text) => Arg::Text(text.clone()),
            Value::List(items) => Arg::List(items.clone()),
            Value::Map(entries) => Arg::Map(entries.clone()),
            _ => Arg::Other,
        }
    }

    /// Calls a function that doesn't change its arguments.
    pub(super) fn intrinsic(&mut self, name: &str, func: &Func, args: Vec<Value>) -> Result {
        let name = normalized(name);
        if let Some(name) = name.strip_prefix("lanes.") {
            return self.lanes(name, func, &args);
        }
        if let [Value::Num(a), ..] = args.as_slice()
            && let Some(result) = self.number(&name, func, *a, &args[1..])?
        {
            return Ok(result);
        }
        if let Some(result) = self.known_call(&name, &args)? {
            return Ok(result);
        }
        Err(self.gap(format!("`{name}` with values that depend on the input")))
    }

    /// Functions of numbers.
    fn number(&mut self, name: &str, func: &Func, a: Id, rest: &[Value]) -> Result<Option<Value>> {
        let nums: Option<Vec<Id>> = rest
            .iter()
            .map(|v| match v {
                Value::Num(id) => Some(*id),
                _ => None,
            })
            .collect();
        let Some(rest) = nums else {
            return Ok(None);
        };
        // For functions that every type of whole numbers has.
        let int = Bits::of(match self.program.types.get(func.ret) {
            Ty::Int(ty) => *ty,
            _ => IntTy::I32,
        });
        let from = |ty| Some(ty);
        let narrowed = match name {
            "int8.from" => from(IntTy::I8),
            "int16.from" => from(IntTy::I16),
            "uint8.from" => from(IntTy::U8),
            "uint16.from" => from(IntTy::U16),
            "uint32.from" => from(IntTy::U32),
            "uint64.from" => from(IntTy::U64),
            "uint64.to_int64" => from(IntTy::I64),
            "int64.to_int" => from(IntTy::I32),
            _ => None,
        };
        if let Some(ty) = narrowed {
            let outside = self.g.is_outside(a, ty.range());
            let fits = self.g.not(outside);
            let value = self.g.wrap(a, Bits::of(ty));
            return Ok(Some(Value::Option(fits, Some(Value::Num(value).into()))));
        }
        let byte = |t: &mut Self, shift: i128| {
            let shift = t.g.int(shift);
            let value = t.g.shr(a, shift);
            let mask = t.g.int(255);
            t.g.and(value, mask)
        };
        let value = match (name, rest.as_slice()) {
            ("wrapping_add", [b]) => {
                let sum = self.g.add(a, *b);
                self.g.wrap(sum, int)
            }
            ("wrapping_sub", [b]) => {
                let difference = self.g.sub(a, *b);
                self.g.wrap(difference, int)
            }
            ("wrapping_mul", [b]) => {
                let product = self.g.mul(a, *b);
                self.g.wrap(product, int)
            }
            ("saturating_add", [b]) => {
                let sum = self.g.add(a, *b);
                self.g.clamp(sum, int.range())
            }
            ("saturating_sub", [b]) => {
                let difference = self.g.sub(a, *b);
                self.g.clamp(difference, int.range())
            }
            ("uint8.clamped", []) => self.g.clamp(a, (0, 255)),
            ("int.from", []) => return Ok(Some(self.whole(op::Func::IsInt, op::Func::Int, a))),
            ("int64.from", []) => {
                return Ok(Some(self.whole(op::Func::IsInt64, op::Func::Int64, a)));
            }
            ("int64.to_float", []) => self.g.push(Op::ToReal(a)),
            ("float.round", []) => {
                let (has, get) = (op::Func::HasRound, op::Func::Round);
                return Ok(Some(self.checked(has, get, &[a], "`int`")?));
            }
            ("float.floor", []) => {
                let (has, get) = (op::Func::HasFloor, op::Func::Floor);
                return Ok(Some(self.checked(has, get, &[a], "`int`")?));
            }
            ("float.ceil", []) => {
                let (has, get) = (op::Func::HasCeil, op::Func::Ceil);
                return Ok(Some(self.checked(has, get, &[a], "`int`")?));
            }
            ("float.truncate", []) => {
                let (has, get) = (op::Func::HasTruncate, op::Func::Truncate);
                return Ok(Some(self.checked(has, get, &[a], "`int`")?));
            }
            ("float.floored", []) => self.g.push(Op::Floored(a)),
            ("float.sqrt", []) => self.g.push(Op::Sqrt(a)),
            ("float.to_float32", []) => self.g.single(a),
            ("oklch", [ch, h, alpha]) => self.g.call(op::Func::Oklch, &[a, *ch, *h, *alpha]),
            ("color.from_channels", [green, blue, alpha]) => {
                let color = Bits::unsigned(32);
                let mut result = self.g.int(0);
                for (channel, shift) in [(a, 24), (*green, 16), (*blue, 8), (*alpha, 0)] {
                    let channel = self.g.clamp(channel, (0, 255));
                    let shift = self.g.int(shift);
                    let channel = self.g.shl(channel, shift, color);
                    result = self.g.or(result, channel);
                }
                result
            }
            ("color.red", []) => byte(self, 24),
            ("color.green", []) => byte(self, 16),
            ("color.blue", []) => byte(self, 8),
            ("color.alpha", []) => byte(self, 0),
            ("color.lightness", []) => self.g.call(op::Func::Lightness, &[a]),
            ("color.chroma", []) => self.g.call(op::Func::Chroma, &[a]),
            ("color.hue", []) => self.g.call(op::Func::Hue, &[a]),
            ("color.covered", [b]) => self.g.call(op::Func::Covered, &[a, *b]),
            ("color.mix", [b, amount]) => self.g.call(op::Func::Mix, &[a, *b, *amount]),
            ("color.contrast", [b]) => self.g.call(op::Func::Contrast, &[a, *b]),
            ("char.code", []) => a,
            ("char.from_code", []) => {
                let outside = self.g.is_outside(a, (0, 0x10_ffff));
                let (first, last) = (self.g.int(0xd800), self.g.int(0xdfff));
                let (above, below) = (self.g.le(first, a), self.g.le(a, last));
                let is_half = self.g.and(above, below);
                let is_wrong = self.g.or(outside, is_half);
                let fits = self.g.not(is_wrong);
                let value = self.g.wrap(a, Bits::unsigned(21));
                return Ok(Some(Value::Option(fits, Some(Value::Num(value).into()))));
            }
            ("char.is_space", []) => self.g.call(op::Func::IsSpace, &[a]),
            ("char.is_letter", []) => {
                let limit = self.g.int(127);
                let is_other = self.g.lt(limit, a);
                self.gap_if(is_other, "whether a character outside of ASCII is a letter")?;
                let small = self.g.int(0x20);
                let lower = self.g.or(a, small);
                let outside = self.g.is_outside(lower, (0x61, 0x7a));
                self.g.not(outside)
            }
            _ => return Ok(None),
        };
        Ok(Some(Value::Num(value)))
    }

    fn whole(&mut self, has: op::Func, get: op::Func, a: Id) -> Value {
        let has = self.g.call(has, &[a]);
        let value = self.g.call(get, &[a]);
        Value::Option(has, Some(Value::Num(value).into()))
    }

    fn option(&mut self, value: Option<Scalar>) -> Value {
        match value {
            Some(value) => {
                let value = Value::Num(self.g.scalar(value));
                Value::some(&mut self.g, value)
            }
            None => Value::none(&mut self.g),
        }
    }

    fn text(&mut self, text: String) -> Result<Option<Value>> {
        self.work(text.len() / 16)?;
        if text.len() > LONGEST {
            return Err(self.gap("a text of this length"));
        }
        Ok(Some(Value::text(text)))
    }

    /// Functions of texts, lists, maps and sets.
    fn known_call(&mut self, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let known: Vec<Arg> = args.iter().map(|arg| self.arg(arg)).collect();
        for arg in &known {
            if let Arg::Text(text) = arg {
                self.work(text.len() / 16)?;
            }
        }
        let whole = |i: usize| Scalar::Int(i as i128);
        let i32_of = |i: i128| i.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
        Ok(Some(match (name, known.as_slice()) {
            ("int.parse", [Arg::Text(s)]) => {
                let value = c::parse_int(s, i32::MIN.into(), i32::MAX.into());
                self.option(value.map(|v| Scalar::Int(v.into())))
            }
            ("int64.parse", [Arg::Text(s)]) => {
                let value = c::parse_int(s, i64::MIN, i64::MAX);
                self.option(value.map(|v| Scalar::Int(v.into())))
            }
            ("float.parse", [Arg::Text(s)]) => self.option(c::parse_float(s).map(Scalar::Real)),
            ("float.fixed", [Arg::Real(f), Arg::Int(digits)]) => {
                let text = c::fixed(*f, i32_of(*digits));
                let is_wrong = self.g.truth(text.is_none());
                self.stop_if(is_wrong, || "a number of digits that isn't possible".into())?;
                return self.text(text.unwrap_or_default());
            }
            ("color.hex", [Arg::Int(color)]) => Value::text(c::color_hex(*color as u32)),
            ("color.parse", [Arg::Text(s)]) => {
                self.option(c::parse_color(s).map(|v| Scalar::Int(v.into())))
            }

            ("string.count", [Arg::Text(s)]) => Value::Num(self.g.scalar(whole(c::count(s)))),
            ("string.chars", [Arg::Text(s)]) => {
                self.work(s.len())?;
                let chars = s.chars();
                Value::list(
                    chars
                        .map(|ch| Value::Num(self.g.int(u32::from(ch).into())))
                        .collect(),
                )
            }
            ("string.from_chars", [Arg::List(chars)]) => {
                self.work(chars.len())?;
                let one = |v: &Value| match self.arg(v) {
                    Arg::Int(ch) => char::from_u32(ch as u32),
                    _ => None,
                };
                match chars.iter().map(one).collect::<Option<String>>() {
                    Some(text) => return self.text(text),
                    None => return Ok(None),
                }
            }
            ("string.slice", [Arg::Text(s), Arg::Int(a), Arg::Int(b)]) => {
                Value::text(c::slice(s, i32_of(*a), i32_of(*b)))
            }
            ("string.index_of", [Arg::Text(s), Arg::Text(part), Arg::Int(from)]) => {
                self.option(c::index_of(s, part, i32_of(*from)).map(whole))
            }
            // What the others are depends on the version of Unicode.
            ("string.upper", [Arg::Text(s)]) if s.is_ascii() => Value::text(c::upper(s)),
            ("string.lower", [Arg::Text(s)]) if s.is_ascii() => Value::text(c::lower(s)),
            ("string.replace", [Arg::Text(s), Arg::Text(part), Arg::Text(with)]) => {
                if s.len().saturating_mul(with.len().max(1)) > LONGEST * 16 {
                    return Err(self.gap("a text of this length"));
                }
                return self.text(c::replace(s, part, with));
            }
            ("string.split", [Arg::Text(s), Arg::Text(separator)]) => {
                let pieces = c::split(s, separator);
                self.work(pieces.len())?;
                Value::list(pieces.into_iter().map(Value::text).collect())
            }
            ("string.trim", [Arg::Text(s)]) => Value::text(c::trim(s)),

            ("list.count" | "set.count", [Arg::List(items)]) => {
                Value::Num(self.g.scalar(whole(items.len())))
            }
            ("map.count", [Arg::Map(entries)]) => Value::Num(self.g.scalar(whole(entries.len()))),
            ("list.at", [Arg::List(items), _]) => {
                let at = self.num(&args[1])?;
                self.item(items, at)?
            }
            ("list.get", [Arg::List(items), _]) => {
                let at = self.num(&args[1])?;
                if items.is_empty() {
                    return Ok(Some(Value::none(&mut self.g)));
                }
                let outside = self.g.is_outside(at, (0, items.len() as i128 - 1));
                let is_there = self.g.not(outside);
                if self.g.is_false(is_there) {
                    return Ok(Some(Value::none(&mut self.g)));
                }
                Value::Option(is_there, Some(self.pick(items, at)?.into()))
            }
            ("list.slice", [Arg::List(items), Arg::Int(from), Arg::Int(to)]) => {
                let at = |i: i128| i.clamp(0, items.len() as i128) as usize;
                let (from, to) = (at(*from), at(*to));
                self.work(to.saturating_sub(from))?;
                Value::list(items.get(from..to).unwrap_or_default().to_vec())
            }
            ("list.concat", [Arg::List(a), Arg::List(b)]) => {
                self.work(a.len() + b.len())?;
                self.list(a.iter().chain(b.iter()).cloned().collect())?
            }
            ("list.filled", [Arg::Int(count), _]) => {
                let is_wrong = self.g.truth(*count < 0);
                self.stop_if(is_wrong, || "a negative number of items".into())?;
                if *count > LONGEST as i128 {
                    return Err(self.gap("a list of this length"));
                }
                let count = *count as usize;
                self.work(count)?;
                Value::list(vec![args[1].clone(); count])
            }
            ("list.join", [Arg::List(items), Arg::Text(separator)]) => {
                self.work(items.len())?;
                let one = |v: &Value| match v {
                    Value::Str(text) => Some(text.clone()),
                    _ => None,
                };
                let Some(parts) = items.iter().map(one).collect::<Option<Vec<_>>>() else {
                    return Ok(None);
                };
                let length: usize = parts.iter().map(|p| p.len() + separator.len()).sum();
                if length > LONGEST {
                    return Err(self.gap("a text of this length"));
                }
                return self.text(c::join(parts.iter().map(|p| &**p), separator));
            }

            ("map.get", [Arg::Map(entries), _]) => {
                match self.find(entries.iter().map(|(k, _)| k), &args[1])? {
                    Some(at) => Value::some(&mut self.g, entries[at].1.clone()),
                    None => Value::none(&mut self.g),
                }
            }
            ("map.keys", [Arg::Map(entries)]) => {
                self.work(entries.len())?;
                Value::list(entries.iter().map(|(k, _)| k.clone()).collect())
            }
            ("map.values", [Arg::Map(entries)]) => {
                self.work(entries.len())?;
                Value::list(entries.iter().map(|(_, v)| v.clone()).collect())
            }
            ("set.from", [Arg::List(items)]) => self.set(items.to_vec())?,
            ("set.to_list", [Arg::List(items)]) => Value::List(items.clone()),
            ("set.contains", [Arg::List(items), _]) => {
                // The order doesn't matter, so the items may depend on the input.
                let mut result = self.g.truth(false);
                for item in items.iter() {
                    self.step()?;
                    let same = match item.equals(&mut self.g, &args[1]) {
                        Ok(same) => same,
                        Err(_) => return Err(self.gap("whether these are equal")),
                    };
                    result = self.g.or(result, same);
                }
                Value::Num(result)
            }
            _ => return Ok(None),
        }))
    }

    fn list(&mut self, items: Vec<Value>) -> Result {
        if items.len() > LONGEST {
            return Err(self.gap("a list of this length"));
        }
        Ok(Value::list(items))
    }

    /// Calls a function that changes its first argument, and gives what that is afterwards.
    pub(super) fn intrinsic_mut(
        &mut self,
        name: &str,
        args: Vec<Value>,
    ) -> Result<(Value, Option<Value>)> {
        let name = normalized(name);
        let mut args = args.into_iter();
        let Some(mut this) = args.next() else {
            return Err(self.gap("a call without arguments"));
        };
        let args: Vec<Value> = args.collect();
        let result = match (name.as_str(), &mut this, args.as_slice()) {
            ("list.push", Value::List(items), [item]) => {
                if Rc::strong_count(items) > 1 {
                    self.work(items.len())?;
                }
                if items.len() >= LONGEST {
                    return Err(self.gap("a list of this length"));
                }
                Rc::make_mut(items).push(item.clone());
                Value::Void
            }
            ("list.insert", Value::List(items), [item, at]) => {
                let at = self.num(at)?;
                self.stop_outside(at, items.len() + 1)?;
                self.work(items.len())?;
                let Some(at) = self.g.known_int(at) else {
                    return Err(self.gap("inserting at a position that depends on the input"));
                };
                Rc::make_mut(items).insert(at as usize, item.clone());
                Value::Void
            }
            ("list.remove", Value::List(items), [at]) => {
                let at = self.num(at)?;
                self.stop_outside(at, items.len())?;
                self.work(items.len())?;
                let removed = self.pick(items, at)?;
                let mut left = Vec::with_capacity(items.len() - 1);
                for i in 0..items.len() - 1 {
                    let position = self.g.int(i as i128);
                    let is_before = self.g.lt(position, at);
                    left.push(self.select(is_before, &items[i], &items[i + 1])?);
                }
                *items = Rc::new(left);
                removed
            }
            ("map.remove", Value::Map(entries), [key]) => {
                let found = self.find(entries.iter().map(|(k, _)| k), key)?;
                self.work(entries.len())?;
                match found {
                    Some(at) => {
                        let removed = Rc::make_mut(entries).remove(at).1;
                        Value::some(&mut self.g, removed)
                    }
                    None => Value::none(&mut self.g),
                }
            }
            ("set.insert", Value::List(items), [item]) => {
                let found = self.find(items.iter(), item)?;
                if found.is_none() {
                    Rc::make_mut(items).push(item.clone());
                }
                Value::Num(self.g.truth(found.is_none()))
            }
            ("set.remove", Value::List(items), [item]) => {
                let found = self.find(items.iter(), item)?;
                if let Some(at) = found {
                    self.work(items.len())?;
                    Rc::make_mut(items).remove(at);
                }
                Value::Num(self.g.truth(found.is_some()))
            }
            _ => return Err(self.gap(format!("`{name}` with values that depend on the input"))),
        };
        Ok((result, Some(this)))
    }

    /// Where a key is, if that doesn't depend on the input.
    pub(super) fn find<'v>(
        &mut self,
        items: impl Iterator<Item = &'v Value>,
        key: &Value,
    ) -> Result<Option<usize>> {
        for (at, item) in items.enumerate() {
            self.step()?;
            // Sets inside of keys are equal in any order.
            let same = item.equals(&mut self.g, key).ok();
            match same.and_then(|same| self.g.known_int(same)) {
                Some(0) => {}
                Some(_) => return Ok(Some(at)),
                None => return Err(self.gap("a key that depends on the input")),
            }
        }
        Ok(None)
    }

    pub(super) fn set(&mut self, items: Vec<Value>) -> Result {
        let mut set: Vec<Value> = Vec::with_capacity(items.len());
        for item in items {
            if self.find(set.iter(), &item)?.is_none() {
                set.push(item);
            }
        }
        Ok(Value::list(set))
    }

    /// The integers in the lanes of the first parameter. After `mono`, a type with arguments has them in its name: `Lanes<int16>`.
    pub(super) fn lane_ty(&mut self, func: &Func) -> Result<IntTy> {
        let named = |name: &str| {
            let inner = name.strip_prefix("Lanes<")?.strip_suffix('>')?;
            [IntTy::U8, IntTy::I16, IntTy::I32]
                .into_iter()
                .find(|ty| ty.name() == inner)
        };
        let first = func.locals.raw.get(func.captures as usize);
        let program = self.program;
        let found = match first.map(|local| self.ty(local.ty)) {
            Some(Ty::Opaque(id)) => named(program.opaques[*id].name.as_str()),
            Some(Ty::List(item)) => self.int_ty(*item),
            _ => None,
        };
        found.ok_or_else(|| self.gap("lanes of an unknown type"))
    }

    pub(super) fn shifted(&mut self, op: BinaryOp, ty: IntTy, args: &[Value]) -> Result {
        let [a, by] = args else {
            return Err(self.gap("a shift without an amount"));
        };
        let (a, by) = (self.num(a)?, self.num(by)?);
        Ok(Value::Num(self.integers(op, ty, a, by)?))
    }

    pub(super) fn is_float(&self, id: Id) -> bool {
        self.g.range(id) == Range::Real
    }
}
