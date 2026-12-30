//! Functions of the standard library that backends implement.
//!
//! On constants they give what the program gets. Otherwise lengths, positions and ranges are followed, and the rest is unknown.

use std::rc::Rc;

use mosaic_ir::{Func, IntTy, Ty, TyId, const_intrinsics as c, intrinsics};
use mosaic_solver::{Formula, Rational, Term};

use super::Machine;
use super::expr::whole;
use super::unknown::int_range;
use crate::math::{Range, is_false, is_true};
use crate::text::{Shown, Text};
use crate::value::{List, Value};

type Changed = (Value, Option<Value>);

/// A list of so many equal items at most is made for each number of them. So a number with zeros in front of it is exact.
const MOST_FILLED: i64 = 8;

/// What only somebody outside hears of: nothing that the program can read is another one afterwards.
const ONLY_SAYS: [&str; 2] = ["haptics.tap", "window.announce"];

/// Up to so many colors, or pairs of them, are looked at one by one.
const MOST_COLORS: usize = 64;

impl Machine<'_> {
    /// Calls an intrinsic. Also gives the last value of the first argument, if that changes.
    pub(super) fn intrinsic(&mut self, name: &str, func: &Func, args: Vec<Value>) -> Changed {
        let name = intrinsics::normalized(name);
        if name == mosaic_ir::background::ONCE {
            // The function that it is given gives the same each time.
            return (args.into_iter().next().unwrap_or(Value::Void), None);
        }
        if let Some(value) = self.on_child(&name, &args) {
            return (value, None);
        }
        if let Some(value) = self.on_constants(&name, &args) {
            return (value, None);
        }
        if let Some(value) = self.on_few_colors(&name, &args) {
            return (value, None);
        }
        if let Some(result) = self.on_collections(&name, func, &args) {
            return result;
        }
        if let Some(value) = self.on_numbers(&name, func, &args) {
            return (value, None);
        }
        if let Some(value) = self.on_locale(&name, &args, func.ret) {
            return (value, None);
        }
        let info = intrinsics::info(&name);
        let what = format!("what `{}` gives", func.name);
        if info.stops {
            let why = self.g.cx.note(&what);
            let stops = self.g.cx.loose_truth(why);
            self.stop_if(stops, &format!("`{}`", func.name));
        }
        if !info.pure && !ONLY_SAYS.contains(&&*name) {
            self.services_change();
            let effects = self.effects.clone();
            effects.other(self, func.name.as_str());
        }
        for arg in &args {
            self.may_call(arg, 0);
        }
        let value = self.any(&what, func.ret);
        // Not every function has a parameter.
        let changed = func.inout_self.then(|| {
            let ty = func.locals[mosaic_ir::LocalId(func.captures)].ty;
            self.any(&what, ty)
        });
        (value, changed)
    }

    /// The number that a function of colors gives for each of a few colors, such as those of the cases of an enum.
    fn on_few_colors(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        if !name.starts_with("color.") {
            return None;
        }
        let mut all = vec![(Formula::TRUE, Vec::new())];
        for arg in args {
            let Value::Num(number) = self.settle(arg) else {
                return None;
            };
            let choices = self.g.cx.choices(&number)?;
            if all.len() * choices.len() > MOST_COLORS {
                return None;
            }
            let mut next = Vec::new();
            for (when, before) in &all {
                for (this, value) in &choices {
                    let when = when.clone() & this;
                    if !is_false(&when) {
                        let mut args = before.clone();
                        args.push(Value::Num(value.clone().into()));
                        next.push((when, args));
                    }
                }
            }
            all = next;
        }
        // One of them always holds, so nothing has to be said about the last one.
        let mut result: Option<Term> = None;
        for (when, args) in all.iter().rev() {
            let Value::Num(value) = self.on_constants(name, args)? else {
                return None;
            };
            result = Some(match result {
                Some(others) => self.g.cx.ite(when, value, others),
                None => value,
            });
        }
        result.map(Value::Num)
    }

    /// Text, colors and numbers that are known.
    fn on_constants(&mut self, name: &str, args: &[Value]) -> Option<Value> {
        let settled: Vec<Value> = args.iter().map(|a| self.settle(a)).collect();
        let float = |i: usize| match settled.get(i) {
            Some(Value::Num(t)) => t.as_constant().map(Rational::to_f64),
            _ => None,
        };
        let int = |i: usize| match settled.get(i) {
            Some(Value::Num(t)) => t.as_constant().and_then(Rational::to_i64),
            _ => None,
        };
        let short = |i: usize| int(i).and_then(|v| i32::try_from(v).ok());
        let color = |i: usize| int(i).and_then(|v| u32::try_from(v).ok());
        let text = |i: usize| match settled.get(i) {
            Some(Value::Str(t)) => t.as_const(),
            _ => None,
        };
        let number = |v: i64| Value::Num(v.into());
        let real = |v: f64| Rational::from_f64(v).map(|v| Value::Num(v.into()));
        let optional = |v: Option<Value>| v.map_or_else(Value::none, Value::some);
        let whole = |v: Option<i32>| v.map(|v| number(v.into()));
        Some(match name {
            "float.round" => whole(c::round(float(0)?))?,
            "float.floor" => whole(c::floor(float(0)?))?,
            "float.ceil" => whole(c::ceil(float(0)?))?,
            "float.truncate" => whole(c::truncate(float(0)?))?,
            "float.floored" => real(float(0)?.floor())?,
            "float.sqrt" => real(float(0)?.sqrt())?,
            "float.fixed" => Value::string(&c::fixed(float(0)?, short(1)?)?),
            "float.parse" => {
                let parsed = c::parse_float(text(0)?);
                match parsed {
                    Some(value) => Value::some(real(value)?),
                    None => Value::none(),
                }
            }
            "int.from" => optional(c::int_from_float(float(0)?).map(|v| number(v.into()))),
            "int64.from" => optional(c::int64_from_float(float(0)?).map(number)),
            "int.parse" => {
                optional(c::parse_int(text(0)?, i32::MIN.into(), i32::MAX.into()).map(number))
            }
            "int64.parse" => optional(c::parse_int(text(0)?, i64::MIN, i64::MAX).map(number)),
            "oklch" => number(c::oklch(float(0)?, float(1)?, float(2)?, float(3)?).into()),
            "color.from_channels" => {
                number(c::color_from_channels(short(0)?, short(1)?, short(2)?, short(3)?).into())
            }
            "color.lightness" => real(c::lightness(color(0)?))?,
            "color.chroma" => real(c::chroma(color(0)?))?,
            "color.hue" => real(c::hue(color(0)?))?,
            "color.covered" => number(c::covered(color(0)?, color(1)?).into()),
            "color.mix" => number(c::mix(color(0)?, color(1)?, float(2)?).into()),
            "color.contrast" => real(c::contrast(color(0)?, color(1)?))?,
            "color.parse" => optional(c::parse_color(text(0)?).map(|v| number(v.into()))),
            "char.is_space" => Value::truth(c::is_space(
                char::from_u32(color(0)?).filter(char::is_ascii)?,
            )),
            "char.is_letter" => Value::truth(c::is_letter(
                char::from_u32(color(0)?).filter(char::is_ascii)?,
            )),
            "string.chars" => Value::list(text(0)?.chars().map(|ch| number(ch as i64)).collect()),
            "string.slice" => Value::string(c::slice(text(0)?, short(1)?, short(2)?)),
            "string.index_of" => {
                let found = c::index_of(text(0)?, text(1)?, short(2)?);
                optional(found.map(|i| number(i as i64)))
            }
            // Other letters depend on the version of Unicode that a backend has.
            "string.upper" => Value::string(&c::upper(text(0).filter(|t| t.is_ascii())?)),
            "string.lower" => Value::string(&c::lower(text(0).filter(|t| t.is_ascii())?)),
            "string.replace" => Value::string(&c::replace(text(0)?, text(1)?, text(2)?)),
            "string.split" => {
                let pieces = c::split(text(0)?, text(1)?);
                Value::list(pieces.iter().map(|piece| Value::string(piece)).collect())
            }
            "string.trim" => Value::string(c::trim(text(0)?)),
            _ => return None,
        })
    }

    fn on_numbers(&mut self, name: &str, func: &Func, args: &[Value]) -> Option<Value> {
        let int32 = int_range(IntTy::I32);
        // Of functions that every type of whole numbers has.
        let int = match self.program.types.get(func.ret) {
            Ty::Int(ty) => *ty,
            _ => IntTy::I32,
        };
        let narrow = |m: &mut Self, ty: IntTy| {
            let value = m.num(&args[0]);
            let (least, most) = ty.range();
            let inside =
                m.g.cx.le(&whole(least).into(), &value) & m.g.cx.le(&value, &whole(most).into());
            Value::some_if(inside, Value::Num(value))
        };
        Some(match name {
            "panic" => {
                let what = match self.settle(&args[0]) {
                    Value::Str(text) => text.as_const().unwrap_or("`panic`").to_owned(),
                    _ => "`panic`".to_owned(),
                };
                self.stop_if(Formula::TRUE, &what);
                self.path = Formula::FALSE;
                Value::Void
            }
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" => {
                let (a, b) = (self.num(&args[0]), self.num(&args[1]));
                let exact = match name {
                    "wrapping_add" => a + b,
                    "wrapping_sub" => a - b,
                    _ => self.g.cx.mul_where(&a, &b, &self.path),
                };
                let (least, most) = int.range();
                let all = whole(most - least + 1);
                let moved = &exact - whole(least);
                let rounds = self.g.cx.floor(&(moved / all.clone()));
                Value::Num(exact - rounds * all)
            }
            "saturating_add" | "saturating_sub" => {
                let (a, b) = (self.num(&args[0]), self.num(&args[1]));
                let exact = if name == "saturating_add" {
                    a + b
                } else {
                    a - b
                };
                let range = int_range(int);
                let (least, most) = (range.lo.map(Term::from), range.hi.map(Term::from));
                Value::Num(self.g.cx.clamp(exact, least, most))
            }
            "uint8.clamped" => {
                let value = self.num(&args[0]);
                Value::Num(self.g.cx.clamp(value, Some(Term::zero()), Some(255.into())))
            }
            "int8.from" => narrow(self, IntTy::I8),
            "int16.from" => narrow(self, IntTy::I16),
            "uint8.from" => narrow(self, IntTy::U8),
            "uint16.from" => narrow(self, IntTy::U16),
            "uint32.from" => narrow(self, IntTy::U32),
            "uint64.from" => narrow(self, IntTy::U64),
            "uint64.to_int64" => narrow(self, IntTy::I64),
            "int64.to_int" => narrow(self, IntTy::I32),
            "int64.to_float" => {
                let value = self.num(&args[0]);
                Value::Num(self.g.cx.rounded(value, false))
            }
            "float.round" | "float.floor" | "float.ceil" | "float.truncate" | "int.from"
            | "int64.from" => {
                let x = self.num(&args[0]);
                let result = match name {
                    "float.round" => self.nearest(&x),
                    "float.floor" => self.g.cx.floor(&x),
                    "float.ceil" => -self.g.cx.floor(&-&x),
                    _ => {
                        let (down, up) = (self.g.cx.floor(&x), -self.g.cx.floor(&-&x));
                        let positive = self.g.cx.le(&Term::zero(), &x);
                        self.g.cx.ite(&positive, down, up)
                    }
                };
                if let "int64.from" | "int.from" = name {
                    let ty = match name {
                        "int.from" => IntTy::I32,
                        _ => IntTy::I64,
                    };
                    let is_whole = self.g.cx.eq(&x, &result);
                    return Some(self.in_type(ty, result, is_whole));
                }
                let (least, most) = (int32.lo?.into(), int32.hi?.into());
                let inside = self.g.cx.le(&least, &result) & self.g.cx.le(&result, &most);
                self.stop_if(!inside, "this number is too large for `int`");
                Value::Num(result)
            }
            "float.fixed" => {
                let digits = self.num(&args[1]);
                let inside =
                    self.g.cx.le(&Term::zero(), &digits) & self.g.cx.le(&digits, &100.into());
                self.stop_if(!inside, "this many digits aren't possible");
                self.any("a number with its digits", func.ret)
            }
            "float.floored" => {
                let x = self.num(&args[0]);
                Value::Num(self.g.cx.floor(&x))
            }
            "float.sqrt" => {
                let x = self.num(&args[0]);
                self.outside_if(
                    self.g.cx.lt(&x, &Term::zero()),
                    "the root of a negative number",
                );
                let why = self.g.cx.note("a square root");
                let root = self.g.cx.loose_real(why, Range::from(0));
                // Between the number and 1, whichever is the smaller one.
                self.g.cx.fact(x.ge(1).implies(root.ge(1) & root.le(&x)));
                self.g
                    .cx
                    .fact((x.ge(0) & x.le(1)).implies(root.ge(&x) & root.le(1)));
                Value::Num(root)
            }
            "color.red" | "color.green" | "color.blue" | "color.alpha" => {
                let color = self.num(&args[0]);
                let below = match name {
                    "color.red" => 24,
                    "color.green" => 16,
                    "color.blue" => 8,
                    _ => 0,
                };
                let part = self.g.cx.floor(&(color / (1i64 << below)));
                let above = self.g.cx.floor(&(&part / 256));
                Value::Num(part - above * 256)
            }
            "color.contrast" => {
                let why = self
                    .g
                    .cx
                    .note("the contrast of colors that aren't constant");
                Value::Num(self.g.cx.loose_real(why, Range::new(1, 21)))
            }
            "color.lightness" => {
                let why = self
                    .g
                    .cx
                    .note("the lightness of a color that isn't constant");
                Value::Num(self.g.cx.loose_real(why, Range::new(0, 2)))
            }
            "color.hex" => {
                let color = self.num(&args[0]);
                Value::Str(Text::number(color, Shown::Color))
            }
            "char.code" => Value::Num(self.num(&args[0])),
            "char.from_code" => {
                let code = self.num(&args[0]);
                let inside = self.g.cx.le(&Term::zero(), &code)
                    & self.g.cx.le(&code, &0x10_ffff.into())
                    & !(code.ge(0xd800) & code.le(0xdfff));
                Value::some_if(inside, Value::Num(code))
            }
            "string.count" => {
                let text = self.text(&args[0]);
                Value::Num(self.texts.count(&mut self.g.cx, &text))
            }
            "string.slice" => {
                let text = self.text(&args[0]);
                let count = self.texts.count(&mut self.g.cx, &text);
                let (from, to) = self.part_of(&count, args);
                if from.as_constant().is_some_and(Rational::is_zero) && to == count {
                    return Some(Value::Str(text));
                }
                let length = self.g.cx.positive(to - from);
                self.some_text(func.ret, |_, new| new.eq(length))
            }
            "string.upper" | "string.lower" | "string.trim" | "string.replace" => {
                let text = self.text(&args[0]);
                let old = self.texts.count(&mut self.g.cx, &text);
                let shorter = name == "string.trim";
                self.some_text(func.ret, move |_, new| {
                    if shorter {
                        new.le(old)
                    } else {
                        old.eq(0).implies(new.eq(0))
                    }
                })
            }
            _ => return None,
        })
    }

    /// `some` of a number if the type has it, and something else holds too.
    fn in_type(&mut self, ty: IntTy, value: Term, also: Formula) -> Value {
        let (least, most) = ty.range();
        let inside =
            self.g.cx.le(&whole(least).into(), &value) & self.g.cx.le(&value, &whole(most).into());
        Value::some_if(inside & also, Value::Num(value))
    }

    /// Another string, of which something is known about the length.
    fn some_text(&mut self, ty: TyId, fact: impl FnOnce(&mut Self, Term) -> Formula) -> Value {
        let value = self.any("a string made from one that isn't known", ty);
        let text = self.text(&value);
        let count = self.texts.count(&mut self.g.cx, &text);
        let fact = fact(self, count);
        self.g.cx.fact(fact);
        value
    }

    /// Start and end of a part of something with this length, from the second and third argument.
    fn part_of(&mut self, count: &Term, args: &[Value]) -> (Term, Term) {
        let mut position = |i: usize| {
            let at = self.num(&args[i]);
            self.g.cx.clamp(at, Some(Term::zero()), Some(count.clone()))
        };
        (position(1), position(2))
    }

    fn on_collections(&mut self, name: &str, func: &Func, args: &[Value]) -> Option<Changed> {
        let (kind, name) = name.split_once('.')?;
        if !matches!(kind, "list" | "set" | "map") {
            return None;
        }
        // A list that is one of two is looked at both ways.
        if let Value::Either(both) = self.settle(args.first()?)
            && !matches!((kind, name), (_, "count") | ("list", "at" | "get"))
        {
            let one = |m: &mut Self, when: &Formula, first: &Value| {
                let mut args = args.to_vec();
                args[0] = first.clone();
                m.under(when, |m| {
                    let (value, changed) = m.intrinsic(&format!("{kind}.{name}"), func, args);
                    (value, changed.unwrap_or_else(|| first.clone()))
                })
            };
            let (a, x) = one(self, &both.when, &both.then);
            let (b, y) = one(self, &!&both.when, &both.otherwise);
            let value = self.join(&both.when, a, b);
            let changed = self.join(&both.when, x, y);
            return Some((value, func.inout_self.then_some(changed)));
        }
        match kind {
            "list" => self.on_list(name, func, args),
            "set" => self.on_set(name, args),
            _ => self.on_map(name, func, args),
        }
    }

    fn on_list(&mut self, name: &str, func: &Func, args: &[Value]) -> Option<Changed> {
        let list = args.first()?;
        Some(match name {
            "count" => (Value::Num(self.count(list)), None),
            "at" => {
                let at = self.num(&args[1]);
                (self.at(list, &at, func.ret), None)
            }
            "get" => {
                let at = self.num(&args[1]);
                let count = self.count(list);
                let inside = self.g.cx.le(&Term::zero(), &at) & self.g.cx.lt(&at, &count);
                if is_false(&inside) {
                    return Some((Value::none(), None));
                }
                let ty = match self.program.types.get(func.ret) {
                    Ty::Optional(item) => *item,
                    _ => mosaic_ir::TypeTable::ERROR,
                };
                let item = self.item_at(list, &at, ty);
                (Value::some_if(inside, item), None)
            }
            "push" => {
                let item = Value::list(vec![args[1].clone()]);
                (Value::Void, Some(self.append(list, &item)))
            }
            "concat" => (self.append(list, &args[1]), None),
            "slice" => {
                let count = self.count(list);
                let (from, to) = self.part_of(&count, args);
                if from.as_constant().is_some_and(Rational::is_zero) && to == count {
                    return Some((self.settle(list), None));
                }
                let known = |t: &Term| t.as_constant().and_then(Rational::to_i64);
                match (self.settle(list), known(&from), known(&to)) {
                    (Value::List(List::Known(items)), Some(from), Some(to)) => {
                        let part = items.get(from as usize..to as usize).unwrap_or_default();
                        (Value::list(part.to_vec()), None)
                    }
                    (settled, ..) => {
                        let length = self.g.cx.positive(to - from);
                        (self.some_items(&settled, func.ret, length), None)
                    }
                }
            }
            "filled" => {
                let count = self.num(&args[0]);
                self.stop_if(
                    self.g.cx.lt(&count, &Term::zero()),
                    "a list with a negative number of items",
                );
                match count.as_constant().and_then(Rational::to_i64) {
                    Some(count) if (0..=1000).contains(&count) => {
                        (Value::list(vec![args[1].clone(); count as usize]), None)
                    }
                    _ => {
                        let count = self.g.cx.positive(count);
                        let most = self.g.cx.range(&count).hi;
                        let most = most.and_then(|most| most.floor().to_i64());
                        if let Some(most) = most.filter(|most| (0..=MOST_FILLED).contains(most)) {
                            return Some((self.few_alike(&args[1], &count, most), None));
                        }
                        (self.some_items(&Value::Void, func.ret, count), None)
                    }
                }
            }
            "insert" => {
                let at = self.num(&args[2]);
                let count = self.count(list);
                let inside = self.g.cx.le(&Term::zero(), &at) & self.g.cx.le(&at, &count);
                self.stop_if(!inside, "this position is out of range");
                let settled = self.settle(list);
                let known = at.as_constant().and_then(Rational::to_i64);
                if let (Value::List(List::Known(items)), Some(at)) = (&settled, known) {
                    let mut items = items.to_vec();
                    let at = usize::try_from(at).unwrap_or(0).min(items.len());
                    items.insert(at, args[1].clone());
                    return Some((Value::Void, Some(Value::list(items))));
                }
                let ty = func.locals[mosaic_ir::LocalId(func.captures)].ty;
                (Value::Void, Some(self.some_items(&settled, ty, count + 1)))
            }
            "remove" => {
                let at = self.num(&args[1]);
                let item = self.at(list, &at, func.ret);
                let settled = self.settle(list);
                let known = at.as_constant().and_then(Rational::to_i64);
                if let (Value::List(List::Known(items)), Some(at)) = (&settled, known) {
                    let mut items = items.to_vec();
                    if let Some(at) = usize::try_from(at).ok().filter(|at| *at < items.len()) {
                        items.remove(at);
                    }
                    return Some((item, Some(Value::list(items))));
                }
                let ty = func.locals[mosaic_ir::LocalId(func.captures)].ty;
                let count = self.count(list) - 1;
                let count = self.g.cx.positive(count);
                (item, Some(self.some_items(&settled, ty, count)))
            }
            "join" => {
                let Value::List(List::Known(items)) = self.settle(list) else {
                    return None;
                };
                let separator = self.text(&args[1]);
                let mut parts = Vec::new();
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        parts.push(separator.clone());
                    }
                    parts.push(self.text(item));
                }
                let text = self.one_of_few(Text::joined(parts));
                (Value::Str(text), None)
            }
            _ => return None,
        })
    }

    /// The same item `count` times, which is `most` times at most.
    fn few_alike(&mut self, item: &Value, count: &Term, most: i64) -> Value {
        let list = |count: i64| Value::list(vec![item.clone(); count as usize]);
        (0..most).rev().fold(list(most), |more, fewer| {
            let here = self.g.cx.eq(count, &fewer.into());
            self.join(&here, list(fewer), more)
        })
    }

    /// Some items of the type of a list, this many.
    fn some_items(&mut self, like: &Value, ty: TyId, count: Term) -> Value {
        if let Value::List(List::Unknown(list)) = like {
            return self.other_items(list, count);
        }
        let item = match self.program.types.get(ty) {
            Ty::List(item) => *item,
            _ => mosaic_ir::TypeTable::ERROR,
        };
        let what = "the items of a list that was changed";
        let why = self.g.cx.note(what);
        self.unknown_list(what, item, Formula::TRUE, Some(why), Some(count))
    }

    /// The items without repetitions, or nothing where it isn't known which are equal.
    fn distinct(&mut self, items: &[Value]) -> Option<Vec<Value>> {
        let mut kept: Vec<Value> = Vec::new();
        for item in items {
            if !self.find(kept.iter(), item)?.0 {
                kept.push(item.clone());
            }
        }
        Some(kept)
    }

    /// Whether an item is among others, and where. Nothing if that isn't known.
    fn find<'v>(
        &mut self,
        items: impl Iterator<Item = &'v Value>,
        item: &Value,
    ) -> Option<(bool, usize)> {
        for (i, other) in items.enumerate() {
            let equal = self.equal(other, item);
            if is_true(&equal) {
                return Some((true, i));
            }
            if !is_false(&equal) {
                return None;
            }
        }
        Some((false, 0))
    }

    /// `{a, b}`
    pub(super) fn set_of(&mut self, items: Vec<Value>) -> Value {
        match self.distinct(&items) {
            Some(items) => Value::list(items),
            None => self.some_set(items.len() as i64),
        }
    }

    /// A set with at most this many items.
    fn some_set(&mut self, most: i64) -> Value {
        let what = "a set of values that aren't known";
        let why = self.g.cx.note(what);
        let count = self
            .g
            .cx
            .loose_int(why, Range::new(i64::from(most > 0), most));
        let item = mosaic_ir::TypeTable::ERROR;
        self.unknown_list(what, item, Formula::TRUE, Some(why), Some(count))
    }

    fn on_set(&mut self, name: &str, args: &[Value]) -> Option<Changed> {
        let set = self.settle(args.first()?);
        let Value::List(List::Known(items)) = &set else {
            return match name {
                "count" => Some((Value::Num(self.count(&set)), None)),
                "to_list" => Some((set, None)),
                _ => None,
            };
        };
        Some(match name {
            "count" => (Value::Num((items.len() as i64).into()), None),
            "to_list" => (set, None),
            "from" => (self.set_of(items.to_vec()), None),
            "contains" => {
                let any: Vec<Formula> = items.iter().map(|i| self.equal(i, &args[1])).collect();
                (Value::Bool(Formula::or(any)), None)
            }
            "insert" => {
                let (found, _) = self.find(items.iter(), &args[1])?;
                let mut items = items.to_vec();
                if !found {
                    items.push(args[1].clone());
                }
                (Value::truth(!found), Some(Value::list(items)))
            }
            "remove" => {
                let (found, at) = self.find(items.iter(), &args[1])?;
                let mut items = items.to_vec();
                if found {
                    items.remove(at);
                }
                (Value::truth(found), Some(Value::list(items)))
            }
            _ => return None,
        })
    }

    /// `[a: b]`. A later entry replaces an earlier one with the same key.
    pub(super) fn map_of(&mut self, entries: Vec<(Value, Value)>, _ty: TyId) -> Value {
        let mut map = Value::Map(Rc::default());
        for (key, value) in entries {
            map = self.map_set(&map, key, value);
        }
        map
    }

    /// The map with an entry added or replaced.
    pub(super) fn map_set(&mut self, map: &Value, key: Value, value: Value) -> Value {
        if let Value::Map(entries) = self.settle(map)
            && let Some((found, at)) = self.find(entries.iter().map(|(k, _)| k), &key)
        {
            let mut entries = entries.to_vec();
            if found {
                entries[at].1 = value;
            } else {
                entries.push((key, value));
            }
            return Value::Map(Rc::new(entries));
        }
        self.opaque()
    }

    /// The value for a key, if there is one.
    fn map_get(&mut self, map: &Value, key: &Value, ty: TyId) -> Value {
        match self.settle(map) {
            Value::Map(entries) => {
                let mut result = Value::none();
                for (other, value) in entries.iter().rev() {
                    let here = self.equal(other, key);
                    result = self.join(&here, Value::some(value.clone()), result);
                }
                result
            }
            _ => self.any("a value of a map", ty),
        }
    }

    /// The value at a key that a program is sure about. It stops if there is none.
    pub(super) fn map_at(&mut self, map: &Value, key: &Value, ty: TyId) -> Value {
        if !matches!(self.settle(map), Value::Map(_)) {
            let what = "a value of a map";
            let why = self.g.cx.note(what);
            let missing = self.g.cx.loose_truth(why);
            self.stop_if(missing, "there is no value for this key");
            return self.any(what, ty);
        }
        let found = self.map_get(map, key, ty);
        let (some, mut parts) = self.case_of(&found, 1);
        self.stop_if(!some, "there is no value for this key");
        parts.pop().unwrap_or(Value::Void)
    }

    fn on_map(&mut self, name: &str, func: &Func, args: &[Value]) -> Option<Changed> {
        let map = self.settle(args.first()?);
        if name == "get" {
            return Some((self.map_get(&map, &args[1], func.ret), None));
        }
        let Value::Map(entries) = &map else {
            return match name {
                "count" => Some((Value::Num(self.count(&map)), None)),
                _ => None,
            };
        };
        Some(match name {
            "count" => (Value::Num((entries.len() as i64).into()), None),
            "keys" => {
                let keys = entries.iter().map(|(key, _)| key.clone());
                (Value::list(keys.collect()), None)
            }
            "values" => {
                let values = entries.iter().map(|(_, value)| value.clone());
                (Value::list(values.collect()), None)
            }
            "remove" => {
                let (found, at) = self.find(entries.iter().map(|(k, _)| k), &args[1])?;
                let mut entries = entries.to_vec();
                let old = if found {
                    Value::some(entries.remove(at).1)
                } else {
                    Value::none()
                };
                (old, Some(Value::Map(Rc::new(entries))))
            }
            _ => return None,
        })
    }
}
