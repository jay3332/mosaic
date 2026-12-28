//! Functions of lists, sets and maps.

use std::cmp::Ordering;
use std::rc::Rc;

use super::library::{Args, arg, cut, first};
use super::*;
use crate::program::*;
use crate::value::Value;

impl Eval<'_> {
    pub(super) fn map(
        &mut self,
        entries: &Rc<Vec<(Value, Value)>>,
        name: &str,
        args: &Args,
    ) -> Result<Option<Value>, Exit> {
        Ok(Some(match name {
            "count" => Value::int(entries.len() as i64),
            "is_empty" => Value::Bool(entries.is_empty()),
            "keys" => Value::list(entries.iter().map(|(k, _)| k.clone()).collect()),
            "values" => Value::list(entries.iter().map(|(_, v)| v.clone()).collect()),
            "entries" => Value::list(
                entries
                    .iter()
                    .map(|(k, v)| Value::Tuple(Rc::new(vec![k.clone(), v.clone()])))
                    .collect(),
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

    pub(super) fn of_set(
        &mut self,
        items: &Rc<Vec<Value>>,
        name: &str,
        args: &Args,
    ) -> Option<Value> {
        let has = |items: &[Value], value: &Value| items.iter().any(|x| x.same_key(value));
        Some(match name {
            "count" => Value::int(items.len() as i64),
            "is_empty" => Value::Bool(items.is_empty()),
            "to_list" => Value::List(items.clone()),
            "contains" => Value::Bool(has(items, first(args))),
            "union" => set(items
                .iter()
                .chain(first(args).items().iter())
                .cloned()
                .collect()),
            "intersection" => {
                let other = first(args).items();
                Value::Set(Rc::new(
                    items.iter().filter(|x| has(other, x)).cloned().collect(),
                ))
            }
            _ => return None,
        })
    }

    #[allow(clippy::too_many_lines)]
    pub(super) fn list(
        &mut self,
        on: &Value,
        items: &Rc<Vec<Value>>,
        name: &str,
        args: &Args,
    ) -> Result<Option<Value>, Exit> {
        let count = items.len();
        Ok(Some(match name {
            "count" => Value::int(count as i64),
            "is_empty" => Value::Bool(items.is_empty()),
            "first" => Value::optional(items.first().cloned()),
            "last" => Value::optional(items.last().cloned()),
            "get" => Value::optional(
                usize::try_from(first(args).as_int())
                    .ok()
                    .and_then(|i| items.get(i).cloned()),
            ),
            "slice" => Value::list(items[cut(args, count)].to_vec()),
            "take" => {
                Value::list(items[..first(args).as_int().clamp(0, count as i128) as usize].to_vec())
            }
            "drop" => {
                Value::list(items[first(args).as_int().clamp(0, count as i128) as usize..].to_vec())
            }
            "concat" => Value::list(
                items
                    .iter()
                    .chain(first(args).items().iter())
                    .cloned()
                    .collect(),
            ),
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
                    let more = self.apply(first(args), vec![x.clone()])?;
                    self.pay(more.items().len())?;
                    out.extend(more.items().iter().cloned());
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
                items
                    .iter()
                    .enumerate()
                    .map(|(i, x)| Value::Tuple(Rc::new(vec![Value::int(i as i64), x.clone()])))
                    .collect(),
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
                if name == "any" {
                    Value::Bool(false)
                } else {
                    Value::None
                }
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
                Value::list(self.sorted(items, &mut |this, a, b| {
                    match this.apply(&by, vec![a.clone(), b.clone()])? {
                        Value::Enum(ORDER, case, _) => Ok(case),
                        other => panic!("an order that is {other:?}"),
                    }
                })?)
            }
            "sorted" if args.is_empty() => Value::list(self.sorted(items, &mut |this, a, b| {
                Ok((this.compare(a, b)? as i8 + 1) as usize)
            })?),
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
                    let mut group =
                        find_key(&out, &key).map_or(Vec::new(), |i| (**out[i].1.items()).clone());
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
                let want = if name == "min" {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
                let Some(mut best) = items.first().cloned() else {
                    return stop("program.panic");
                };
                for x in items.iter() {
                    if self.compare(x, &best)? == want {
                        best = x.clone();
                    }
                }
                best
            }
            "contains" => Value::Bool(items.iter().any(|x| x.equals(first(args)))),
            "index_of" => Value::optional(
                items
                    .iter()
                    .position(|x| x.equals(first(args)))
                    .map(|i| Value::int(i as i64)),
            ),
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
                // The type says what 0 is, and an empty list has no items to show it: the generator
                // writes none.
                let Some(first) = items.next() else {
                    panic!("sum() of an empty list")
                };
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
                // Texts that are joined again and again soon have no room in any memory, so this is paid before they are made.
                let letters: usize = all.iter().map(|text| text.len() + separator.len()).sum();
                self.pay(letters)?;
                Value::text(&all.join(separator))
            }
            _ => return Ok(None),
        }))
    }

    fn pick(&mut self, items: &[Value], key: &Value, want: Ordering) -> Outcome {
        let Some(mut best) = items.first().cloned() else {
            return Ok(Value::None);
        };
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
}
