//! Functions of the library: the built-in ones by their tables in the specification, the others by their source, so that
//! functions with effects are called in the same order.

use std::cmp::Ordering;
use std::rc::Rc;

use super::{Eval, Exit, Outcome, find_key, json, ops, put, set, stop};
use crate::ast::{Dim, IntKind, Op, Type};
use crate::program::{ERROR, LESS, OK, ORDER, RESULT};
use crate::value::{FuncValue, Value, color_text, fixed};

/// Arguments with the names that are written.
type Args = Vec<(Option<&'static str>, Value)>;

/// The argument with a name, or at a position.
fn arg<'a>(args: &'a Args, position: usize, name: &str) -> Option<&'a Value> {
    args.iter()
        .enumerate()
        .find(|(i, (label, _))| label.map_or(*i == position, |label| label == name))
        .map(|(_, (_, value))| value)
}

fn first(args: &Args) -> &Value {
    &args[0].1
}

/// Moves two positions into 0 to a count.
fn cut(args: &Args, count: usize) -> std::ops::Range<usize> {
    let inside = |v: Option<&Value>| v.map_or(count, |v| v.as_int().clamp(0, count as i128) as usize);
    let (start, end) = (inside(arg(args, 0, "start")), inside(arg(args, 1, "end")));
    start..end.max(start)
}

fn order(order: Ordering) -> Value {
    Value::Enum(ORDER, LESS + (order as i8 + 1) as usize, Rc::new(Vec::new()))
}

fn int_of(x: f64) -> Outcome {
    if (-2_147_483_648.0..=2_147_483_647.0).contains(&x) { Ok(Value::int(x as i64)) } else { stop("float.to_int") }
}

/// The positions of a text in another one, without overlaps.
fn places(all: &[char], part: &[char]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    while !part.is_empty() && at + part.len() <= all.len() {
        if all[at..].starts_with(part) {
            found.push(at);
            at += part.len();
        } else {
            at += 1;
        }
    }
    found
}

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn string(chars: &[char]) -> Value {
    Value::Str(chars.iter().collect::<String>().into())
}

fn split(text: &str, separator: &str) -> Vec<Value> {
    let (all, part) = (chars(text), chars(separator));
    if part.is_empty() {
        return all.iter().map(|c| string(&[*c])).collect();
    }
    let mut pieces = Vec::new();
    let mut from = 0;
    for at in places(&all, &part) {
        pieces.push(string(&all[from..at]));
        from = at + part.len();
    }
    pieces.push(string(&all[from..]));
    pieces
}

fn replace(text: &str, part: &str, with: &str) -> String {
    let (all, part) = (chars(text), chars(part));
    let mut out = String::new();
    let mut from = 0;
    for at in places(&all, &part) {
        out.extend(&all[from..at]);
        out.push_str(with);
        from = at + part.len();
    }
    out.extend(&all[from..]);
    out
}

/// Extended grapheme clusters, for the characters that the generator uses.
fn graphemes(text: &str) -> Vec<Value> {
    let is_control = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{200b}' | '\u{feff}');
    let extends = |c: char| matches!(c, '\u{300}'..='\u{36f}' | '\u{fe0f}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}');
    let is_flag = |c: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
    let is_picture = |c: char| ('\u{1f300}'..='\u{1faff}').contains(&c) || ('\u{2600}'..='\u{27bf}').contains(&c);
    let mut all: Vec<Vec<char>> = Vec::new();
    for c in text.chars() {
        let joins = all.last().is_some_and(|last| {
            let before = last[last.len() - 1];
            if before == '\r' && c == '\n' {
                return true;
            }
            if is_control(before) || is_control(c) {
                return false;
            }
            let joined = before == '\u{200d}'
                && is_picture(c)
                && !extends(c)
                && last.iter().rev().skip(1).find(|c| !extends(**c)).is_some_and(|c| is_picture(*c));
            extends(c) || joined || is_flag(before) && is_flag(c) && last.len() == 1
        });
        if joins {
            all.last_mut().expect("there is one before").push(c);
        } else {
            all.push(vec![c]);
        }
    }
    all.iter().map(|chars| string(chars)).collect()
}

impl Eval<'_> {
    fn test(&mut self, func: &Value, args: Vec<Value>) -> Result<bool, Exit> {
        Ok(self.apply(func, args)?.as_bool())
    }

    /// A function or computed value of the library, on a value.
    pub fn library(&mut self, on: Value, name: &str, args: Args, result: &Type) -> Outcome {
        if let Some(value) = match &on {
            Value::List(items) => self.list(&on, items, name, &args)?,
            Value::Set(items) => self.of_set(items, name, &args),
            Value::Map(entries) => self.map(entries, name, &args)?,
            Value::Str(text) => self.text(text, name, &args)?,
            Value::None | Value::Some(_) => self.optional(&on, name, &args)?,
            Value::Enum(RESULT, case, parts) => self.result(*case, parts, name, &args)?,
            Value::Enum(def, case, _) => match name {
                "name" => {
                    let crate::ast::Shape::Enum(cases) = &self.program.types[*def].shape else { panic!("not an enum") };
                    Some(Value::text(self.program.name(cases[*case].0)))
                }
                "reversed" => Some(order([Ordering::Greater, Ordering::Equal, Ordering::Less][*case])),
                "then" => Some(if *case == LESS + 1 { first(&args).clone() } else { on.clone() }),
                _ => None,
            },
            Value::Char(c) => Some(match name {
                "code" => Value::int(u32::from(*c)),
                "is_digit" => Value::Bool(c.is_ascii_digit()),
                "is_letter" => Value::Bool(c.is_alphabetic()),
                "is_space" => Value::Bool(c.is_whitespace()),
                "compare" => order(on.compare(first(&args)).expect("characters have an order")),
                _ => panic!("char.{name}"),
            }),
            Value::Color(color) => Some(self.color(*color, name, &args)),
            _ => None,
        } {
            return Ok(value);
        }
        if name == "compare" {
            return Ok(order(self.compare(&on, first(&args))?));
        }
        let _ = result;
        self.number(&on, name, &args)
    }

    fn number(&mut self, on: &Value, name: &str, args: &Args) -> Outcome {
        if let Value::Int(kind, n) = on {
            return self.whole(*kind, *n, name, args);
        }
        let x = on.as_float();
        let again = |x: f64| match on {
            Value::Dim(dim, _) => Value::Dim(*dim, x),
            Value::Float32(_) => Value::Float32(x as f32),
            _ => Value::Float(x),
        };
        Ok(match name {
            "round" => return int_of(x.round()),
            "floor" => return int_of(x.floor()),
            "ceil" => return int_of(x.ceil()),
            "truncate" => return int_of(x.trunc()),
            "floored" => Value::Float(x.floor()),
            "sqrt" => Value::Float(x.sqrt()),
            "fixed" => match usize::try_from(first(args).as_int()) {
                Ok(d) if d <= 100 => Value::text(&fixed(x, d)),
                _ => return stop("float.digits"),
            },
            "is_nan" => Value::Bool(x.is_nan()),
            "abs" => again(if matches!(on, Value::Dim(..)) && x == 0.0 { x } else { x.abs() }),
            "clamp" => {
                let (low, high) = (arg(args, 0, "low").expect("low"), arg(args, 1, "high").expect("high"));
                let least = self.least(on, high)?;
                return self.greatest(low, &least);
            }
            "lerp" => {
                let (to, t) = (arg(args, 0, "to").expect("to").as_float(), arg(args, 1, "t").expect("t").as_float());
                Value::Float(x + (to - x) * t)
            }
            "rounded" => return Ok(again(int_of(x.round())?.as_float())),
            "whole_seconds" => return int_of((x / 1000.0).floor()),
            "clock_text" => {
                let total = int_of((x / 1000.0).floor())?.as_int();
                let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
                let padded = |n: i128| {
                    let text = n.to_string();
                    format!("{}{text}", "0".repeat(2usize.saturating_sub(text.len())))
                };
                Value::text(&if h > 0 { format!("{h}:{}:{}", padded(m), padded(s)) } else { format!("{m}:{}", padded(s)) })
            }
            _ => panic!("{on:?}.{name}"),
        })
    }

    fn whole(&mut self, kind: IntKind, n: i128, name: &str, args: &Args) -> Outcome {
        let number = |i: usize, name: &str| arg(args, i, name).expect("the argument is there").as_int();
        Ok(match name {
            "abs" => return if n < 0 { ops::int(kind, -n) } else { Ok(Value::Int(kind, n)) },
            "sign" => Value::int(n.signum()),
            "modulo" => {
                let by = Value::Int(kind, number(0, "by"));
                let rest = ops::binary(Op::Rem, &Value::Int(kind, n), &by)?;
                return match (rest.as_int() < 0, by.as_int() < 0) {
                    (false, _) => Ok(rest),
                    (true, true) => ops::binary(Op::Sub, &rest, &by),
                    (true, false) => ops::binary(Op::Add, &rest, &by),
                };
            }
            "clamp" => Value::Int(kind, number(0, "low").max(n.min(number(1, "high")))),
            "pow" => {
                let (mut result, mut base, mut left) = (1i128, n, number(0, "exponent"));
                while left > 0 {
                    if left % 2 == 1 {
                        result = ops::int(kind, result * base)?.as_int();
                    }
                    left /= 2;
                    if left > 0 {
                        base = ops::int(kind, base * base)?.as_int();
                    }
                }
                Value::Int(kind, result)
            }
            "grouped" => {
                let separator = arg(args, 0, "separator").map_or(",", Value::as_str);
                let digits = n.unsigned_abs().to_string();
                let mut out = String::from(if n < 0 { "-" } else { "" });
                for (i, c) in digits.chars().enumerate() {
                    if i > 0 && (digits.len() - i).is_multiple_of(3) {
                        out.push_str(separator);
                    }
                    out.push(c);
                }
                Value::text(&out)
            }
            "padded" => {
                let text = n.to_string();
                let missing = (number(0, "width") - text.len() as i128).max(0) as usize;
                Value::text(&format!("{}{text}", "0".repeat(missing)))
            }
            "to_int" => Value::optional(ops::int(IntKind::Int, n).ok()),
            "to_int64" => Value::optional(ops::int(IntKind::I64, n).ok()),
            "to_float" => Value::Float(n as f64),
            _ => panic!("{}.{name}", kind.name()),
        })
    }

    fn color(&mut self, color: u32, name: &str, args: &Args) -> Value {
        let [red, green, blue, alpha] = color.to_be_bytes();
        match name {
            "red" => Value::int(red),
            "green" => Value::int(green),
            "blue" => Value::int(blue),
            "alpha" => Value::int(alpha),
            "hex" => Value::text(&color_text(color)),
            "covered" => {
                let Value::Color(top) = first(args) else { panic!("covered() without a color") };
                let over = top.to_be_bytes();
                let q = f64::from(over[3]) / 255.0;
                let p = f64::from(alpha) / 255.0 * (1.0 - q);
                if p + q == 0.0 {
                    return Value::Color(0);
                }
                let mix = |x: u8, y: u8| ((f64::from(y) * q + f64::from(x) * p) / (p + q) + 0.5).floor() as u8;
                let opacity = (255.0 * (p + q).clamp(0.0, 1.0) + 0.5).floor() as u8;
                Value::Color(u32::from_be_bytes([mix(red, over[0]), mix(green, over[1]), mix(blue, over[2]), opacity]))
            }
            _ => panic!("Color.{name}"),
        }
    }

    fn least(&mut self, a: &Value, b: &Value) -> Outcome {
        Ok(if self.compare(b, a)?.is_lt() { b.clone() } else { a.clone() })
    }

    fn greatest(&mut self, a: &Value, b: &Value) -> Outcome {
        Ok(if self.compare(a, b)?.is_lt() { b.clone() } else { a.clone() })
    }

    fn optional(&mut self, on: &Value, name: &str, args: &Args) -> Result<Option<Value>, Exit> {
        let inner = if let Value::Some(value) = on { Some((**value).clone()) } else { None };
        Ok(Some(match name {
            "or" => inner.unwrap_or_else(|| first(args).clone()),
            "map" => match inner {
                Some(value) => Value::optional(Some(self.apply(first(args), vec![value])?)),
                None => Value::None,
            },
            "ok_or" => match inner {
                Some(value) => Value::Enum(RESULT, OK, Rc::new(vec![value])),
                None => Value::Enum(RESULT, ERROR, Rc::new(vec![first(args).clone()])),
            },
            _ => return Ok(None),
        }))
    }

    fn result(&mut self, case: usize, parts: &Rc<Vec<Value>>, name: &str, args: &Args) -> Result<Option<Value>, Exit> {
        let same = || Value::Enum(RESULT, case, parts.clone());
        Ok(Some(match name {
            "value" => Value::optional((case == OK).then(|| parts[0].clone())),
            "or" => if case == OK { &parts[0] } else { first(args) }.clone(),
            "map" | "map_error" if (name == "map") == (case == OK) => {
                Value::Enum(RESULT, case, Rc::new(vec![self.apply(first(args), vec![parts[0].clone()])?]))
            }
            "map" | "map_error" => same(),
            _ => return Ok(None),
        }))
    }

    fn map(&mut self, entries: &Rc<Vec<(Value, Value)>>, name: &str, args: &Args) -> Result<Option<Value>, Exit> {
        Ok(Some(match name {
            "count" => Value::int(entries.len() as i64),
            "is_empty" => Value::Bool(entries.is_empty()),
            "keys" => Value::list(entries.iter().map(|(k, _)| k.clone()).collect()),
            "values" => Value::list(entries.iter().map(|(_, v)| v.clone()).collect()),
            "entries" => Value::list(
                entries.iter().map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()]))).collect(),
            ),
            "contains" => Value::Bool(find_key(entries, first(args)).is_some()),
            "map_values" => {
                let mut out = Vec::new();
                for (k, v) in entries.iter() {
                    out.push((k.clone(), self.apply(first(args), vec![v.clone()])?));
                }
                Value::Map(Rc::new(out))
            }
            _ => return Ok(None),
        }))
    }

    fn of_set(&mut self, items: &Rc<Vec<Value>>, name: &str, args: &Args) -> Option<Value> {
        let has = |items: &[Value], value: &Value| items.iter().any(|x| x.same_key(value));
        Some(match name {
            "count" => Value::int(items.len() as i64),
            "is_empty" => Value::Bool(items.is_empty()),
            "to_list" => Value::List(items.clone()),
            "contains" => Value::Bool(has(items, first(args))),
            "union" => set(items.iter().chain(first(args).items().iter()).cloned().collect()),
            "intersection" => {
                let other = first(args).items();
                Value::Set(Rc::new(items.iter().filter(|x| has(other, x)).cloned().collect()))
            }
            _ => return None,
        })
    }

    fn text(&mut self, text: &Rc<str>, name: &str, args: &Args) -> Result<Option<Value>, Exit> {
        let count = text.chars().count();
        let other = |i: usize, name: &str| arg(args, i, name).expect("the argument is there").as_str().to_string();
        let slice = |from: usize, to: usize| -> String { text.chars().take(to).skip(from).collect() };
        let words = || -> Vec<String> {
            split(&text.replace(['\n', '\t'], " "), " ")
                .iter()
                .map(|w| w.as_str().to_string())
                .filter(|w| !w.is_empty())
                .collect()
        };
        Ok(Some(match name {
            "count" => Value::int(count as i64),
            "is_empty" => Value::Bool(text.is_empty()),
            "chars" => Value::list(text.chars().map(Value::Char).collect()),
            "graphemes" => Value::list(graphemes(text)),
            "slice" => {
                let range = cut(args, count);
                Value::text(&slice(range.start, range.end))
            }
            "index_of" => {
                let part = chars(&other(0, "part"));
                let from = arg(args, 1, "from").map_or(0, Value::as_int).max(0);
                let all = chars(text);
                let found = (from..=all.len() as i128).find(|k| all[*k as usize..].starts_with(&part));
                Value::optional(found.map(Value::int))
            }
            "upper" => Value::text(&text.to_uppercase()),
            "lower" => Value::text(&text.to_lowercase()),
            "to_bytes" => Value::list(text.bytes().map(|b| Value::Int(IntKind::U8, b.into())).collect()),
            "replace" => Value::text(&replace(text, &other(0, "part"), &other(1, "with"))),
            "split" => Value::list(split(text, &other(0, "separator"))),
            "trim" => Value::text(text.trim()),
            "contains" => Value::Bool(text.contains(&*other(0, "part"))),
            "starts_with" => Value::Bool(text.starts_with(&*other(0, "part"))),
            "ends_with" => Value::Bool(text.ends_with(&*other(0, "part"))),
            "trim_prefix" => Value::text(text.strip_prefix(&*other(0, "part")).unwrap_or(text)),
            "trim_suffix" => Value::text(text.strip_suffix(&*other(0, "part")).unwrap_or(text)),
            "lines" => Value::list(split(&replace(text, "\r\n", "\n"), "\n")),
            "words" => Value::list(words().iter().map(|w| Value::text(w)).collect()),
            "repeated" => {
                let times = arg(args, 0, "times").expect("times").as_int().max(0);
                if times * count as i128 > 10_000 {
                    return Err(Exit::Fuel);
                }
                Value::text(&text.repeat(times as usize))
            }
            "pad_start" | "pad_end" => {
                let missing = (arg(args, 0, "width").expect("width").as_int() - count as i128).max(0);
                if missing > 10_000 {
                    return Err(Exit::Fuel);
                }
                let with = match arg(args, 1, "with") {
                    Some(Value::Char(c)) => *c,
                    _ => ' ',
                };
                let pad = with.to_string().repeat(missing as usize);
                Value::text(&if name == "pad_start" { format!("{pad}{text}") } else { format!("{text}{pad}") })
            }
            "capitalized" => Value::text(&format!("{}{}", slice(0, 1).to_uppercase(), slice(1, count))),
            "initials" => {
                let limit = arg(args, 0, "limit").map_or(2, Value::as_int).max(0) as usize;
                let first = |w: &String| w.chars().take(1).collect::<String>().to_uppercase();
                Value::text(&words().iter().take(limit).map(first).collect::<String>())
            }
            _ => return Ok(None),
        }))
    }

    #[allow(clippy::too_many_lines)]
    fn list(&mut self, on: &Value, items: &Rc<Vec<Value>>, name: &str, args: &Args) -> Result<Option<Value>, Exit> {
        let count = items.len();
        Ok(Some(match name {
            "count" => Value::int(count as i64),
            "is_empty" => Value::Bool(items.is_empty()),
            "first" => Value::optional(items.first().cloned()),
            "last" => Value::optional(items.last().cloned()),
            "get" => Value::optional(usize::try_from(first(args).as_int()).ok().and_then(|i| items.get(i).cloned())),
            "slice" => Value::list(items[cut(args, count)].to_vec()),
            "take" => Value::list(items[..first(args).as_int().clamp(0, count as i128) as usize].to_vec()),
            "drop" => Value::list(items[first(args).as_int().clamp(0, count as i128) as usize..].to_vec()),
            "concat" => Value::list(items.iter().chain(first(args).items().iter()).cloned().collect()),
            "map" => {
                let mut out = Vec::new();
                for x in items.iter() {
                    out.push(self.apply(first(args), vec![x.clone()])?);
                }
                Value::list(out)
            }
            "filter" => {
                let mut out = Vec::new();
                for x in items.iter() {
                    if self.test(first(args), vec![x.clone()])? {
                        out.push(x.clone());
                    }
                }
                Value::list(out)
            }
            "compact_map" => {
                let mut out = Vec::new();
                for x in items.iter() {
                    if let Value::Some(y) = self.apply(first(args), vec![x.clone()])? {
                        out.push((*y).clone());
                    }
                }
                Value::list(out)
            }
            "flat_map" => {
                let mut out = Vec::new();
                for x in items.iter() {
                    out.extend(self.apply(first(args), vec![x.clone()])?.items().iter().cloned());
                }
                Value::list(out)
            }
            "fold" => {
                let (mut out, combine) = (args[0].1.clone(), &args[1].1);
                for x in items.iter() {
                    out = self.apply(combine, vec![out, x.clone()])?;
                }
                out
            }
            "enumerated" => Value::list(
                items.iter().enumerate().map(|(i, x)| Value::Tuple(Rc::new(vec![Value::int(i as i64), x.clone()]))).collect(),
            ),
            "zip" => Value::list(
                items
                    .iter()
                    .zip(first(args).items().iter())
                    .map(|(a, b)| Value::Tuple(Rc::new(vec![a.clone(), b.clone()])))
                    .collect(),
            ),
            "find" | "find_index" | "any" => {
                for (i, x) in items.iter().enumerate() {
                    if self.test(first(args), vec![x.clone()])? {
                        return Ok(Some(match name {
                            "find" => Value::optional(Some(x.clone())),
                            "any" => Value::Bool(true),
                            _ => Value::optional(Some(Value::int(i as i64))),
                        }));
                    }
                }
                if name == "any" { Value::Bool(false) } else { Value::None }
            }
            "all" => {
                for x in items.iter() {
                    if !self.test(first(args), vec![x.clone()])? {
                        return Ok(Some(Value::Bool(false)));
                    }
                }
                Value::Bool(true)
            }
            "count_where" => {
                let mut n = 0;
                for x in items.iter() {
                    n += i64::from(self.test(first(args), vec![x.clone()])?);
                }
                Value::int(n)
            }
            "reversed" => Value::list(items.iter().rev().cloned().collect()),
            "sorted_with" => {
                let by = first(args).clone();
                Value::list(self.sorted(items, &mut |this, a, b| match this.apply(&by, vec![a.clone(), b.clone()])? {
                    Value::Enum(ORDER, case, _) => Ok(case),
                    other => panic!("an order that is {other:?}"),
                })?)
            }
            "sorted" if args.is_empty() => {
                Value::list(self.sorted(items, &mut |this, a, b| Ok((this.compare(a, b)? as i8 + 1) as usize))?)
            }
            "sorted" => {
                let by = first(args).clone();
                Value::list(self.sorted(items, &mut |this, a, b| {
                    let a = this.apply(&by, vec![a.clone()])?;
                    let b = this.apply(&by, vec![b.clone()])?;
                    Ok((this.compare(&a, &b)? as i8 + 1) as usize)
                })?)
            }
            "grouped" => {
                let mut out: Vec<(Value, Value)> = Vec::new();
                for x in items.iter() {
                    let key = self.apply(first(args), vec![x.clone()])?;
                    let mut group = find_key(&out, &key).map_or(Vec::new(), |i| (**out[i].1.items()).clone());
                    group.push(x.clone());
                    put(&mut out, key, Value::list(group));
                }
                Value::Map(Rc::new(out))
            }
            "chunked" => {
                let size = first(args).as_int();
                let mut out = Vec::new();
                let mut i = 0i128;
                while i < count as i128 {
                    if size <= 0 {
                        return Err(Exit::Fuel);
                    }
                    let end = (i + size).min(count as i128);
                    if i + size > i128::from(i32::MAX) {
                        return stop("int.overflow");
                    }
                    out.push(Value::list(items[i as usize..end as usize].to_vec()));
                    i += size;
                }
                Value::list(out)
            }
            "min_by" => self.pick(items, first(args), Ordering::Less)?,
            "max_by" => self.pick(items, first(args), Ordering::Greater)?,
            "min" | "max" => {
                let want = if name == "min" { Ordering::Less } else { Ordering::Greater };
                let Some(mut best) = items.first().cloned() else { return stop("program.panic") };
                for x in items.iter() {
                    if self.compare(x, &best)? == want {
                        best = x.clone();
                    }
                }
                best
            }
            "contains" => Value::Bool(items.iter().any(|x| x.equals(first(args)))),
            "index_of" => Value::optional(items.iter().position(|x| x.equals(first(args))).map(|i| Value::int(i as i64))),
            "unique" => {
                let mut out: Vec<Value> = Vec::new();
                for x in items.iter() {
                    if !out.iter().any(|y| y.equals(x)) {
                        out.push(x.clone());
                    }
                }
                Value::list(out)
            }
            "sum" => {
                let mut items = items.iter();
                // The type says what 0 is, and an empty list has no items to show it: the generator writes none.
                let Some(first) = items.next() else { panic!("sum() of an empty list") };
                let zero = match first {
                    Value::Int(kind, _) => Value::Int(*kind, 0),
                    Value::Dim(dim, _) => Value::Dim(*dim, 0.0),
                    _ => Value::Float(0.0),
                };
                let mut sum = ops::binary(Op::Add, &zero, first)?;
                for x in items {
                    sum = ops::binary(Op::Add, &sum, x)?;
                }
                sum
            }
            "join" => {
                let separator = arg(args, 0, "separator").map_or("", Value::as_str);
                let all: Vec<&str> = on.items().iter().map(Value::as_str).collect();
                Value::text(&all.join(separator))
            }
            _ => return Ok(None),
        }))
    }

    fn pick(&mut self, items: &[Value], key: &Value, want: Ordering) -> Outcome {
        let Some(mut best) = items.first().cloned() else { return Ok(Value::None) };
        let mut best_key = self.apply(key, vec![best.clone()])?;
        for x in items {
            let k = self.apply(key, vec![x.clone()])?;
            if self.compare(&k, &best_key)? == want {
                best = x.clone();
                best_key = k;
            }
        }
        Ok(Value::optional(Some(best)))
    }

    /// The merge sort of `sorted_with`. The order is the number of a case of `Order`.
    fn sorted(
        &mut self,
        items: &[Value],
        order: &mut dyn FnMut(&mut Self, &Value, &Value) -> Result<usize, Exit>,
    ) -> Result<Vec<Value>, Exit> {
        let count = items.len();
        let (mut from, mut to) = (items.to_vec(), items.to_vec());
        let mut width = 1;
        while width < count {
            let mut start = 0;
            while start < count {
                let middle = (start + width).min(count);
                let end = (middle + width).min(count);
                let (mut a, mut b) = (start, middle);
                for slot in &mut to[start..end] {
                    if a < middle && (b >= end || order(self, &from[a], &from[b])? != LESS + 2) {
                        *slot = from[a].clone();
                        a += 1;
                    } else {
                        *slot = from[b].clone();
                        b += 1;
                    }
                }
                start = end;
            }
            std::mem::swap(&mut from, &mut to);
            width *= 2;
        }
        Ok(from)
    }

    /// A function of the library that belongs to a type, or to none.
    pub fn library_static(&mut self, of: Option<&Type>, name: &str, args: Args, result: &Type) -> Outcome {
        let one = args.first().map(|(_, v)| v);
        let one = || one.expect("the function has an argument");
        Ok(match (of, name) {
            (Some(Type::Int(kind)), "from") => match one() {
                Value::Float(x) if x.fract() == 0.0 => Value::optional(ops::int(*kind, *x as i128).ok()),
                Value::Float(_) => Value::None,
                n => Value::optional(ops::int(*kind, n.as_int()).ok()),
            },
            (Some(Type::Int(kind)), "parse") => {
                let text = one().as_str();
                let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
                let is_number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
                let number = text.strip_prefix('+').unwrap_or(text).parse::<i128>().ok().filter(|_| is_number);
                Value::optional(number.and_then(|n| ops::int(*kind, n).ok()))
            }
            (Some(Type::Int(_)), "clamped") => Value::Int(IntKind::U8, one().as_int().clamp(0, 255)),
            (Some(Type::Float), "parse") => Value::optional(parse_float(one().as_str()).map(Value::Float)),
            (Some(Type::Char), "from_code") => {
                Value::optional(u32::try_from(one().as_int()).ok().and_then(char::from_u32).map(Value::Char))
            }
            (Some(Type::Str), "from_chars") => {
                let text: String = one().items().iter().map(|c| if let Value::Char(c) = c { *c } else { panic!() }).collect();
                Value::text(&text)
            }
            (Some(Type::Str), "from_bytes") => {
                let bytes: Vec<u8> = one().items().iter().map(|b| b.as_int() as u8).collect();
                Value::optional(String::from_utf8(bytes).ok().map(|s| Value::text(&s)))
            }
            (Some(Type::List(_)), "filled") => {
                let count = arg(&args, 0, "count").expect("count").as_int().max(0);
                if count > 10_000 {
                    return Err(Exit::Fuel);
                }
                Value::list(vec![arg(&args, 1, "value").expect("value").clone(); count as usize])
            }
            (Some(Type::Set(_)), "from") => set((**one().items()).clone()),
            (Some(Type::Color), "from_channels") => {
                let bytes: Vec<u8> = args.iter().map(|(_, v)| v.as_int().clamp(0, 255) as u8).collect();
                Value::Color(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            }
            (Some(Type::Color), "parse") => Value::optional(parse_color(one().as_str()).map(Value::Color)),
            (Some(Type::Named(def, _)), "cases") => {
                let crate::ast::Shape::Enum(cases) = &self.program.types[*def].shape else { panic!("not an enum") };
                Value::list((0..cases.len()).map(|case| Value::Enum(*def, case, Rc::new(Vec::new()))).collect())
            }
            (None, "min") => return self.least(&args[0].1, &args[1].1),
            (None, "max") => return self.greatest(&args[0].1, &args[1].1),
            (None, "clamp") => {
                let least = self.least(&args[0].1, &args[2].1)?;
                return self.greatest(&args[1].1, &least);
            }
            (None, "run") => return self.apply(one(), Vec::new()),
            (None, "panic") => return stop("program.panic"),
            (None, "json.encode") => {
                let pretty = arg(&args, 1, "pretty").is_some_and(Value::as_bool);
                Value::text(&json::encode(self.program, one(), pretty))
            }
            (None, decode) if decode.starts_with("json.decode") => {
                let Type::Named(RESULT, types) = result else { panic!("json.decode gives a Result") };
                json::decode(self, one().as_str(), &types[0])
            }
            (None, wrapping) => {
                let (a, b) = (args[0].1.as_int(), args[1].1.as_int());
                let (exact, wraps) = match wrapping {
                    "wrapping_add" => (a + b, true),
                    "wrapping_sub" => (a - b, true),
                    "wrapping_mul" => (a * b, true),
                    "saturating_add" => (a + b, false),
                    "saturating_sub" => (a - b, false),
                    "int" | "float" | "px" | "fr" | "deg" | "int64" => panic!("conversions are of their own kind"),
                    _ => panic!("{wrapping}()"),
                };
                let (low, high) = IntKind::Int.range();
                Value::int(if wraps { ops::wrap(IntKind::Int, exact) } else { exact.clamp(low, high) })
            }
            (Some(ty), _) => {
                // `N(e)`, written with the name of the type.
                let from = match one() {
                    Value::Int(kind, _) => Type::Int(*kind),
                    Value::Dim(dim, _) => Type::Dim(*dim),
                    Value::Float32(_) => Type::Float32,
                    _ => Type::Float,
                };
                ops::convert(one().clone(), &from, ty, &|_| None)
            }
        })
    }

    /// A mutating function of the library: its result, and what the place holds afterwards.
    pub fn library_mutating(&mut self, on: Value, name: &str, args: Args) -> Result<(Value, Value), Exit> {
        let position = |v: &Value, last: usize| usize::try_from(v.as_int()).ok().filter(|i| *i < last);
        match on {
            Value::List(items) => {
                let mut items = (*items).clone();
                let result = match name {
                    "push" => {
                        items.push(first(&args).clone());
                        Value::Unit
                    }
                    "insert" => {
                        let Some(at) = position(arg(&args, 1, "at").expect("at"), items.len() + 1) else {
                            return stop("list.index");
                        };
                        items.insert(at, arg(&args, 0, "item").expect("item").clone());
                        Value::Unit
                    }
                    "remove" => match position(first(&args), items.len()) {
                        Some(at) => items.remove(at),
                        None => return stop("list.index"),
                    },
                    "pop" => Value::optional(items.pop()),
                    "append" => {
                        items.extend(first(&args).items().iter().cloned());
                        Value::Unit
                    }
                    "remove_where" => {
                        let mut kept = Vec::new();
                        for x in &items {
                            if !self.test(first(&args), vec![x.clone()])? {
                                kept.push(x.clone());
                            }
                        }
                        items = kept;
                        Value::Unit
                    }
                    "move" => {
                        let Some(from) = position(arg(&args, 0, "from").expect("from"), items.len()) else {
                            return stop("list.index");
                        };
                        let item = items.remove(from);
                        let Some(to) = position(arg(&args, 1, "to").expect("to"), items.len() + 1) else {
                            return stop("list.index");
                        };
                        items.insert(to, item);
                        Value::Unit
                    }
                    _ => panic!("List.{name}"),
                };
                Ok((result, Value::list(items)))
            }
            Value::Set(items) => {
                let mut items = (*items).clone();
                let value = first(&args);
                let at = items.iter().position(|x| x.same_key(value));
                let result = match (name, at) {
                    ("insert" | "toggle", None) => {
                        items.push(value.clone());
                        true
                    }
                    ("remove" | "toggle", Some(at)) => {
                        items.remove(at);
                        true
                    }
                    ("insert" | "remove", _) => false,
                    _ => panic!("Set.{name}"),
                };
                Ok((if name == "toggle" { Value::Unit } else { Value::Bool(result) }, Value::Set(Rc::new(items))))
            }
            Value::Map(entries) => {
                assert_eq!(name, "remove", "Map.{name}");
                let mut entries = (*entries).clone();
                let result = find_key(&entries, first(&args)).map(|i| entries.remove(i).1);
                Ok((Value::optional(result), Value::Map(Rc::new(entries))))
            }
            other => panic!("{other:?}.{name}"),
        }
    }
}

fn parse_float(text: &str) -> Option<f64> {
    let rest = text.strip_prefix(['+', '-']).unwrap_or(text);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (number, exponent) = match rest.find(['e', 'E']) {
        Some(at) => (&rest[..at], Some(&rest[at + 1..])),
        None => (rest, None),
    };
    let fits = match number.split_once('.') {
        Some((a, b)) => digits(a) && digits(b),
        None => digits(number),
    } && exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)));
    if fits { text.parse().ok() } else { None }
}

fn parse_color(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let full = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).chain(['f', 'f']).collect(),
        6 => format!("{digits}ff"),
        8 => digits.to_string(),
        _ => return None,
    };
    u32::from_str_radix(&full, 16).ok()
}

/// Whether a value is a function, which nothing can compare.
pub fn is_func(value: &Value) -> bool {
    matches!(value, Value::Func(f) if matches!(**f, FuncValue::Lambda { .. } | FuncValue::Named(..)))
}

/// `1ms`, as a unit for others.
pub const MS: Value = Value::Dim(Dim::Time, 1.0);
