//! What JavaScript has for lists, texts, numbers and objects.

use std::cell::RefCell;

use mosaic_base::Symbol;
use mosaic_base::json::Json;

use super::run::{Browser, Result, asks, type_error};
use super::value::{Kind, Slot, Table, V, fixed, int32, number_text};

/// Where a list or text of a length begins or ends for `slice`: from the end if it is negative.
fn place(x: f64, count: usize) -> usize {
    let at = if x < 0.0 { count as f64 + x } else { x };
    at.clamp(0.0, count as f64) as usize
}

impl<'a> Browser<'a> {
    /// What a loop goes through.
    pub fn items(&self, of: &V<'a>) -> Result<'a, Vec<V<'a>>> {
        let pair = |(a, b): (V<'a>, V<'a>)| V::list(vec![a, b]);
        match of {
            V::Str(text) => Ok(text.chars().map(|c| V::str(c.to_string())).collect()),
            V::Obj(o) => match &o.kind {
                Kind::List(list) => Ok(list.borrow().clone()),
                Kind::Map(table) => Ok(table.borrow().entries().into_iter().map(pair).collect()),
                Kind::Set(table) => {
                    let entries = table.borrow().entries();
                    Ok(entries.into_iter().map(|(item, _)| item).collect())
                }
                _ => asks(of.secret().unwrap_or("an object as a list")),
            },
            _ => type_error("this is no list"),
        }
    }

    /// The names of its own properties.
    pub fn keys(&self, of: &V<'a>) -> Result<'a, Vec<Symbol>> {
        match of {
            V::Obj(o) => {
                let mut names = Vec::new();
                match &o.kind {
                    Kind::List(list) => {
                        let count = list.borrow().len();
                        names.extend((0..count).map(|i| Symbol::new(&i.to_string())));
                    }
                    Kind::Plain | Kind::Error | Kind::Func(..) => {}
                    _ => return asks("the properties of something of the browser"),
                }
                names.extend(o.props.borrow().names());
                Ok(names)
            }
            _ if of.is_nothing() => type_error("nothing has no properties"),
            _ => Ok(Vec::new()),
        }
    }

    pub fn get(&self, of: &V<'a>, name: Symbol) -> Result<'a> {
        if let Some(own) = self.own(of, name)? {
            return Ok(own);
        }
        if let Some(Kind::Either(light, dark)) = of.kind() {
            return Ok(V::either(self.get(light, name)?, self.get(dark, name)?));
        }
        self.see(of)?;
        let text = name.as_str();
        let method = || Ok(V::object(Kind::Method(of.clone(), name)));
        match of {
            V::Undefined | V::Null => type_error(&format!("nothing has no `{text}`")),
            V::Str(own) if text == "length" => Ok(V::int(own.encode_utf16().count())),
            V::Str(_) | V::Num(_) | V::Bool(_) => match text.parse::<usize>() {
                Ok(i) => self.get_at(of, &V::int(i)),
                Err(_) => method(),
            },
            V::Obj(o) => match &o.kind {
                Kind::Plain | Kind::Error => Ok(V::Undefined),
                Kind::List(list) => match text.parse::<usize>() {
                    _ if text == "length" => Ok(V::int(list.borrow().len())),
                    Ok(i) => Ok(list.borrow().get(i).cloned().unwrap_or(V::Undefined)),
                    // Names of the program and the runtime are never methods.
                    Err(_) if text.starts_with(['_', '$']) => Ok(V::Undefined),
                    Err(_) => method(),
                },
                Kind::Map(table) | Kind::Set(table) if text == "size" => {
                    Ok(V::int(table.borrow().len()))
                }
                Kind::Func(func, _) if text == "length" => {
                    let is_given = |param: &&(_, Option<_>)| param.1.is_none();
                    Ok(V::int(func.params.iter().take_while(is_given).count()))
                }
                Kind::Node(id) => self.node_get(*id, of, name),
                Kind::Style(_) | Kind::Classes(_) | Kind::Data(_) => self.part_get(of, name),
                Kind::Global(global) => self.global_get(*global, of, name),
                Kind::Task => asks("something that takes time"),
                _ if text.starts_with(['_', '$']) => Ok(V::Undefined),
                _ => method(),
            },
        }
    }

    pub fn get_at(&self, of: &V<'a>, key: &V<'a>) -> Result<'a> {
        if let Some(Kind::Either(light, dark)) = key.kind() {
            return Ok(V::either(self.get_at(of, light)?, self.get_at(of, dark)?));
        }
        if let V::Num(x) = key
            && *x >= 0.0
            && x.fract() == 0.0
        {
            let i = *x as usize;
            match of {
                V::Str(text) => {
                    let unit = text.encode_utf16().nth(i);
                    return unit.map_or(Ok(V::Undefined), |unit| self.units(&[unit]));
                }
                V::Obj(o) => {
                    if let Kind::List(list) = &o.kind {
                        return Ok(list.borrow().get(i).cloned().unwrap_or(V::Undefined));
                    }
                }
                _ => {}
            }
        }
        if of.is_nothing() {
            return type_error("nothing has no properties");
        }
        self.get(of, self.key(key)?)
    }

    pub fn set_at(&self, of: &V<'a>, key: &V<'a>, value: V<'a>) -> Result<'a, ()> {
        let V::Obj(o) = of else {
            return type_error("this has no properties");
        };
        let name = self.key(key)?;
        let text = name.as_str();
        match &o.kind {
            Kind::List(list) => {
                let mut list = list.borrow_mut();
                if let Ok(i) = text.parse::<usize>() {
                    if i >= list.len() {
                        if i > list.len() + 1_000_000 {
                            return asks("a list with room for a million more");
                        }
                        list.resize(i + 1, V::Undefined);
                    }
                    list[i] = value;
                    return Ok(());
                }
                if text == "length" {
                    let count = value.number().unwrap_or(0.0) as usize;
                    list.resize(count, V::Undefined);
                    return Ok(());
                }
            }
            Kind::Node(id) => return self.node_set(*id, o, name, value),
            Kind::Style(_) | Kind::Classes(_) | Kind::Data(_) => {
                return self.part_set(o, name, &value);
            }
            Kind::Global(global) if !text.starts_with(['_', '$']) => {
                return self.global_set(*global, name, &value);
            }
            _ => {}
        }
        o.props.borrow_mut().set(name, Slot::Value(value));
        Ok(())
    }

    pub fn remove(&self, of: &V<'a>, name: Symbol) -> Result<'a, ()> {
        let V::Obj(o) = of else {
            return type_error("this has no properties");
        };
        if let Kind::Data(id) = o.kind {
            let name = super::page::data_name(name.as_str());
            self.dom.borrow_mut().set_attribute(id, &name, None);
        }
        o.props.borrow_mut().remove(name);
        Ok(())
    }

    /// Text from units of UTF-16. Half of a character can't be written here.
    fn units(&self, units: &[u16]) -> Result<'a> {
        match String::from_utf16(units) {
            Ok(text) => Ok(V::str(text)),
            Err(_) => asks("half of a character"),
        }
    }

    /// A method of something that isn't our own property.
    pub fn method(&self, of: &V<'a>, name: Symbol, args: Vec<V<'a>>) -> Result<'a> {
        let text = name.as_str();
        self.see(of)?;
        match of {
            V::Undefined | V::Null => type_error(&format!("nothing has no `{text}`")),
            V::Str(own) => self.text_method(own, text, &args),
            V::Num(x) => self.number_method(*x, text, &args),
            V::Bool(b) if text == "toString" => Ok(V::str(b.to_string())),
            V::Bool(_) => asks(format!("`{text}` of a bool")),
            V::Obj(o) => match &o.kind {
                Kind::List(list) => self.list_method(of, list, text, args),
                Kind::Map(table) => self.table_method(of, table, text, args, true),
                Kind::Set(table) => self.table_method(of, table, text, args, false),
                Kind::Node(id) => self.node_method(*id, text, &args),
                Kind::Style(_) | Kind::Classes(_) | Kind::Data(_) => {
                    self.part_method(o, text, &args)
                }
                Kind::Global(global) => self.global_method(global.as_str(), text, args),
                Kind::Watcher => {
                    self.waits.set(true);
                    Ok(V::Undefined)
                }
                Kind::Func(..) | Kind::Method(..) if text == "call" => {
                    let mut args = args.into_iter();
                    let this = args.next().unwrap_or(V::Undefined);
                    self.call_on(of, this, args.collect())
                }
                Kind::Regex(regex) if text == "test" => {
                    let tested = args.first().map(|text| self.text(text)).transpose()?;
                    test(regex.as_str(), &tested.unwrap_or_default()).map(V::Bool)
                }
                Kind::Task => asks("something that takes time"),
                Kind::Plain | Kind::Error => type_error(&format!("there is no method `{text}`")),
                _ => asks(format!("the method `{text}`")),
            },
        }
    }

    fn list_method(
        &self,
        of: &V<'a>,
        list: &RefCell<Vec<V<'a>>>,
        name: &str,
        mut args: Vec<V<'a>>,
    ) -> Result<'a> {
        let first = args.first().cloned().unwrap_or(V::Undefined);
        let number = |i: usize, or: f64| match args.get(i) {
            None | Some(V::Undefined) => Ok(or),
            Some(v) => self
                .number(v)
                .map(|x| if x.is_nan() { 0.0 } else { x.trunc() }),
        };
        // Calls the first argument for each item, until `f` gives something.
        let each = |f: &mut dyn FnMut(usize, &V<'a>, V<'a>) -> Option<V<'a>>| {
            let mut i = 0;
            loop {
                let Some(item) = list.borrow().get(i).cloned() else {
                    return Ok(None);
                };
                let result = self.call(&first, vec![item.clone(), V::int(i), of.clone()])?;
                if !matches!(name, "forEach" | "map" | "flatMap") {
                    self.is_true(&result)?;
                }
                if let Some(found) = f(i, &item, result) {
                    return Ok(Some(found));
                }
                i += 1;
            }
        };
        let count = list.borrow().len();
        Ok(match name {
            "push" => {
                list.borrow_mut().append(&mut args);
                V::int(list.borrow().len())
            }
            "pop" => list.borrow_mut().pop().unwrap_or(V::Undefined),
            "shift" if count == 0 => V::Undefined,
            "shift" => list.borrow_mut().remove(0),
            "unshift" => {
                list.borrow_mut().splice(0..0, args);
                V::int(list.borrow().len())
            }
            "slice" => {
                let start = place(number(0, 0.0)?, count);
                let end = place(number(1, f64::INFINITY)?, count).max(start);
                V::list(list.borrow()[start..end].to_vec())
            }
            "splice" => {
                let start = place(number(0, 0.0)?, count);
                let removed = number(1, f64::INFINITY)?.clamp(0.0, (count - start) as f64);
                let new = args.split_off(args.len().min(2));
                let range = start..start + removed as usize;
                V::list(list.borrow_mut().splice(range, new).collect())
            }
            "concat" => {
                let mut out = list.borrow().clone();
                for arg in args {
                    match arg.kind() {
                        Some(Kind::List(more)) => out.extend(more.borrow().iter().cloned()),
                        _ => out.push(arg),
                    }
                }
                V::list(out)
            }
            "at" => {
                let i = number(0, 0.0)?;
                let i = if i < 0.0 { i + count as f64 } else { i };
                let is_there = i >= 0.0 && i < count as f64;
                if is_there {
                    list.borrow()[i as usize].clone()
                } else {
                    V::Undefined
                }
            }
            "forEach" => {
                each(&mut |_, _, _| None)?;
                V::Undefined
            }
            "map" | "flatMap" => {
                let mut out = Vec::with_capacity(count);
                each(&mut |_, _, result| {
                    match result.kind() {
                        Some(Kind::List(more)) if name == "flatMap" => {
                            out.extend(more.borrow().iter().cloned());
                        }
                        _ => out.push(result),
                    }
                    None
                })?;
                V::list(out)
            }
            "filter" => {
                let mut out = Vec::new();
                each(&mut |_, item, is| {
                    if is.truth() == Some(true) {
                        out.push(item.clone());
                    }
                    None
                })?;
                V::list(out)
            }
            "some" => {
                let found =
                    each(&mut |_, _, is| (is.truth() == Some(true)).then_some(V::Bool(true)))?;
                found.unwrap_or(V::Bool(false))
            }
            "every" => {
                let found =
                    each(&mut |_, _, is| (is.truth() == Some(false)).then_some(V::Bool(false)))?;
                found.unwrap_or(V::Bool(true))
            }
            "find" => each(&mut |_, item, is| (is.truth() == Some(true)).then(|| item.clone()))?
                .unwrap_or(V::Undefined),
            "findIndex" => each(&mut |i, _, is| (is.truth() == Some(true)).then(|| V::int(i)))?
                .unwrap_or(V::Num(-1.0)),
            "findLast" | "findLastIndex" => {
                for i in (0..count).rev() {
                    let item = list.borrow()[i].clone();
                    let args = vec![item.clone(), V::int(i), of.clone()];
                    if self.is_true(&self.call(&first, args)?)? {
                        return Ok(if name == "findLast" { item } else { V::int(i) });
                    }
                }
                if name == "findLast" {
                    V::Undefined
                } else {
                    V::Num(-1.0)
                }
            }
            "indexOf" | "includes" | "lastIndexOf" => {
                let list = list.borrow();
                for item in list.iter().chain([&first]) {
                    self.see(item)?;
                }
                let is =
                    |item: &V<'a>| item.is(&first) || name == "includes" && item.is_same(&first);
                let found = if name == "lastIndexOf" {
                    list.iter().rposition(is)
                } else {
                    let from = place(number(1, 0.0)?, count);
                    list.iter().skip(from).position(is).map(|i| i + from)
                };
                match name {
                    "includes" => V::Bool(found.is_some()),
                    _ => found.map_or(V::Num(-1.0), V::int),
                }
            }
            "join" => {
                let between = match &first {
                    V::Undefined => ",".into(),
                    other => self.text(other)?,
                };
                V::str(self.join(of, &between)?)
            }
            "reverse" => {
                list.borrow_mut().reverse();
                of.clone()
            }
            "toReversed" => V::list(list.borrow().iter().rev().cloned().collect()),
            "sort" | "toSorted" => {
                let items = list.borrow().clone();
                let sorted = self.sorted(items, &first)?;
                if name == "sort" {
                    *list.borrow_mut() = sorted;
                    of.clone()
                } else {
                    V::list(sorted)
                }
            }
            "reduce" => {
                let mut i = 0;
                let mut so_far = match args.get(1) {
                    Some(start) => start.clone(),
                    None if count == 0 => return type_error("reduce of nothing"),
                    None => {
                        i = 1;
                        list.borrow()[0].clone()
                    }
                };
                while let Some(item) = { list.borrow().get(i).cloned() } {
                    let args = vec![so_far, item, V::int(i), of.clone()];
                    so_far = self.call(&first, args)?;
                    i += 1;
                }
                so_far
            }
            "fill" => {
                let start = place(number(1, 0.0)?, count);
                let end = place(number(2, f64::INFINITY)?, count).max(start);
                list.borrow_mut()[start..end].fill(first);
                of.clone()
            }
            "flat" => {
                let mut out = Vec::new();
                for item in list.borrow().iter() {
                    match item.kind() {
                        Some(Kind::List(more)) => out.extend(more.borrow().iter().cloned()),
                        _ => out.push(item.clone()),
                    }
                }
                V::list(out)
            }
            "with" => {
                let mut out = list.borrow().clone();
                let i = number(0, 0.0)?;
                let i = if i < 0.0 { i + count as f64 } else { i };
                match out.get_mut(i.max(0.0) as usize) {
                    Some(old) if i >= 0.0 => *old = args.get(1).cloned().unwrap_or(V::Undefined),
                    _ => return type_error("there is no such item"),
                }
                V::list(out)
            }
            "keys" => V::list((0..count).map(V::int).collect()),
            "values" => V::list(list.borrow().clone()),
            "entries" => {
                let list = list.borrow();
                let pairs = list.iter().enumerate();
                V::list(
                    pairs
                        .map(|(i, v)| V::list(vec![V::int(i), v.clone()]))
                        .collect(),
                )
            }
            _ => return asks(format!("`{name}` of a list")),
        })
    }

    /// Sorted by a function, or as texts. Equal ones stay in their order.
    fn sorted(&self, items: Vec<V<'a>>, by: &V<'a>) -> Result<'a, Vec<V<'a>>> {
        if items.len() < 2 {
            return Ok(items);
        }
        let mut left = items;
        let right = left.split_off(left.len() / 2);
        let (left, right) = (self.sorted(left, by)?, self.sorted(right, by)?);
        let mut out = Vec::with_capacity(left.len() + right.len());
        let (mut left, mut right) = (left.into_iter().peekable(), right.into_iter().peekable());
        while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
            let takes_right = if by.is_nothing() {
                let (a, b) = (self.text(a)?, self.text(b)?);
                b.encode_utf16().lt(a.encode_utf16())
            } else {
                let order = self.call(by, vec![a.clone(), b.clone()])?;
                self.number(&order)? > 0.0
            };
            out.extend(if takes_right {
                right.next()
            } else {
                left.next()
            });
        }
        out.extend(left);
        out.extend(right);
        Ok(out)
    }

    fn table_method(
        &self,
        of: &V<'a>,
        table: &RefCell<Table<'a>>,
        name: &str,
        args: Vec<V<'a>>,
        is_map: bool,
    ) -> Result<'a> {
        let mut args = args.into_iter();
        let key = args.next().unwrap_or(V::Undefined);
        self.see(&key)?;
        let nothing = V::Undefined;
        Ok(match name {
            "get" => table.borrow().get(&key).cloned().unwrap_or(nothing),
            "has" => V::Bool(table.borrow().get(&key).is_some()),
            "set" | "add" => {
                let value = if is_map {
                    args.next().unwrap_or(nothing)
                } else {
                    key.clone()
                };
                table.borrow_mut().set(key, value);
                of.clone()
            }
            "delete" => V::Bool(table.borrow_mut().remove(&key)),
            "clear" => {
                table.borrow_mut().clear();
                nothing
            }
            "forEach" => {
                let entries = table.borrow().entries();
                for (item, value) in entries {
                    self.call(&key, vec![value, item, of.clone()])?;
                }
                nothing
            }
            "keys" | "values" => {
                let entries = table.borrow().entries().into_iter();
                let one = |(key, value)| if name == "keys" { key } else { value };
                V::list(entries.map(one).collect())
            }
            "entries" => V::list(self.items(of)?),
            _ => return asks(format!("`{name}` of a map or set")),
        })
    }

    fn text_method(&self, own: &str, name: &str, args: &[V<'a>]) -> Result<'a> {
        let text = |i: usize| match args.get(i) {
            Some(v) => self.text(v),
            None => Ok("undefined".into()),
        };
        let number = |i: usize, or: f64| match args.get(i) {
            None | Some(V::Undefined) => Ok(or),
            Some(v) => self
                .number(v)
                .map(|x| if x.is_nan() { 0.0 } else { x.trunc() }),
        };
        let units = || own.encode_utf16().collect::<Vec<u16>>();
        let regex = |i: usize| match args.get(i).and_then(V::kind) {
            Some(Kind::Regex(regex)) => Some(*regex),
            _ => None,
        };
        let place_of = |at: Option<usize>| {
            at.map_or(V::Num(-1.0), |at| V::int(own[..at].encode_utf16().count()))
        };
        Ok(match name {
            "toString" => V::str(own),
            "trim" => V::str(own.trim()),
            "trimStart" => V::str(own.trim_start()),
            "trimEnd" => V::str(own.trim_end()),
            "toUpperCase" => V::str(own.to_uppercase()),
            "toLowerCase" => V::str(own.to_lowercase()),
            "startsWith" if args.len() < 2 => V::Bool(own.starts_with(&*text(0)?)),
            "endsWith" if args.len() < 2 => V::Bool(own.ends_with(&*text(0)?)),
            "includes" if args.len() < 2 => V::Bool(own.contains(&*text(0)?)),
            "indexOf" if args.len() < 2 => place_of(own.find(&*text(0)?)),
            "lastIndexOf" if args.len() < 2 => place_of(own.rfind(&*text(0)?)),
            "slice" | "substring" => {
                let units = units();
                let limit = |x: f64| match name {
                    "slice" => place(x, units.len()),
                    _ => x.clamp(0.0, units.len() as f64) as usize,
                };
                let mut start = limit(number(0, 0.0)?);
                let mut end = limit(number(1, f64::INFINITY)?);
                if name == "substring" && end < start {
                    std::mem::swap(&mut start, &mut end);
                }
                return self.units(&units[start..end.max(start)]);
            }
            "at" => {
                let units = units();
                let i = number(0, 0.0)?;
                let i = if i < 0.0 { i + units.len() as f64 } else { i };
                if i < 0.0 || i >= units.len() as f64 {
                    return Ok(V::Undefined);
                }
                return self.units(&[units[i as usize]]);
            }
            "charCodeAt" => {
                let unit = units().get(number(0, 0.0)? as usize).copied();
                V::Num(unit.map_or(f64::NAN, f64::from))
            }
            "codePointAt" => {
                let units = units();
                let i = number(0, 0.0)?.max(0.0) as usize;
                let rest = units.get(i..).unwrap_or_default().iter().copied();
                match char::decode_utf16(rest).next() {
                    None => V::Undefined,
                    Some(Ok(c)) => V::Num(f64::from(c as u32)),
                    Some(Err(half)) => V::Num(f64::from(half.unpaired_surrogate())),
                }
            }
            "padStart" | "padEnd" => {
                let fill = if args.len() > 1 { text(1)? } else { " ".into() };
                let missing = number(0, 0.0)? - own.encode_utf16().count() as f64;
                if !fill.is_ascii() || missing > 10_000.0 {
                    return asks("filling a text with something unusual");
                }
                let missing = missing.max(0.0) as usize;
                let fill: String = fill.chars().cycle().take(missing).collect();
                V::str(match name {
                    "padStart" => fill + own,
                    _ => own.to_owned() + &fill,
                })
            }
            "repeat" => {
                let count = number(0, 0.0)?;
                if !(0.0..1e6).contains(&count) {
                    return asks("a very long text");
                }
                V::str(own.repeat(count as usize))
            }
            "split" => {
                let between = text(0)?;
                let parts: Vec<V<'a>> = if args.len() != 1 || regex(0).is_some() {
                    return asks("splitting a text in another way");
                } else if between.is_empty() {
                    let units = units();
                    let each = units.iter().map(|unit| self.units(&[*unit]));
                    each.collect::<Result<'a, _>>()?
                } else {
                    own.split(&*between).map(V::str).collect()
                };
                V::list(parts)
            }
            "replace" | "replaceAll" => {
                let is_function = args.get(1).is_some_and(V::is_function);
                let new = if is_function { "".into() } else { text(1)? };
                if is_function || new.contains('$') && regex(0).is_none() {
                    return asks("replacing in a text in another way");
                }
                match regex(0) {
                    Some(regex) => V::str(replace(regex.as_str(), own, &new)?),
                    None if name == "replace" => V::str(own.replacen(&*text(0)?, &new, 1)),
                    None => V::str(own.replace(&*text(0)?, &new)),
                }
            }
            _ => return asks(format!("`{name}` of a text")),
        })
    }

    fn number_method(&self, x: f64, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first().map(|v| self.number(v)).transpose()?;
        Ok(match (name, first) {
            ("toString", None | Some(10.0)) => V::str(number_text(x)),
            ("toString", Some(base)) => {
                if x.fract() != 0.0 || x.abs() > 9_007_199_254_740_992.0 {
                    return asks("a number in another base");
                }
                let mut digits = Vec::new();
                let (mut rest, base) = (x.abs() as u64, base as u64);
                loop {
                    let digit = char::from_digit((rest % base) as u32, base as u32);
                    digits.push(digit.expect("a base up to 36"));
                    rest /= base;
                    if rest == 0 {
                        break;
                    }
                }
                digits.extend((x < 0.0).then_some('-'));
                V::str(digits.iter().rev().collect::<String>())
            }
            ("toFixed", places) => V::str(fixed(x, places.unwrap_or(0.0) as usize)),
            _ => return asks(format!("`{name}` of a number")),
        })
    }

    /// Methods and functions that the language has under a name.
    pub fn standard(&self, of: &str, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first().cloned().unwrap_or(V::Undefined);
        Ok(match (of, name) {
            ("Math", _) => {
                let mut numbers = Vec::with_capacity(args.len());
                for arg in args {
                    numbers.push(self.number(arg)?);
                }
                V::Num(math(name, &numbers).map_or_else(|| asks(format!("`Math.{name}`")), Ok)?)
            }
            ("Object", "keys") => {
                let names = self.keys(&first)?.into_iter();
                V::list(names.map(|name| V::str(name.as_str())).collect())
            }
            ("Object", "values" | "entries") => {
                let mut out = Vec::new();
                for key in self.keys(&first)? {
                    let value = self.get(&first, key)?;
                    out.push(match name {
                        "values" => value,
                        _ => V::list(vec![V::str(key.as_str()), value]),
                    });
                }
                V::list(out)
            }
            ("Object", "assign") => {
                for more in &args[1..] {
                    if matches!(more, V::Obj(_)) {
                        for key in self.keys(more)? {
                            let value = self.get(more, key)?;
                            self.set_at(&first, &V::str(key.as_str()), value)?;
                        }
                    }
                }
                first
            }
            ("Object", "is") if args.iter().any(|v| v.secret().is_some()) => {
                return asks("something about the visitor");
            }
            ("Object", "is") => V::Bool(first.is_same(args.get(1).unwrap_or(&V::Undefined))),
            ("Object", "hasOwn") => {
                let name = self.key(args.get(1).unwrap_or(&V::Undefined))?;
                V::Bool(self.keys(&first)?.contains(&name))
            }
            ("Object", "freeze") => first,
            ("Array", "isArray") => V::Bool(matches!(first.kind(), Some(Kind::List(_)))),
            ("Array", "of") => V::list(args.to_vec()),
            ("Array", "from") => {
                let length = Symbol::new("length");
                let items = match first.kind() {
                    Some(Kind::Plain) => {
                        let count = self.number(&self.get(&first, length)?)?;
                        vec![V::Undefined; count.clamp(0.0, 1e6) as usize]
                    }
                    _ => self.items(&first)?,
                };
                match args.get(1) {
                    None => V::list(items),
                    Some(f) => {
                        let mut out = Vec::with_capacity(items.len());
                        for (i, item) in items.into_iter().enumerate() {
                            out.push(self.call(f, vec![item, V::int(i)])?);
                        }
                        V::list(out)
                    }
                }
            }
            ("Number", "isInteger" | "isSafeInteger" | "isFinite" | "isNaN") => {
                V::Bool(match first {
                    V::Num(x) => match name {
                        "isNaN" => x.is_nan(),
                        "isFinite" => x.is_finite(),
                        "isInteger" => x.is_finite() && x.fract() == 0.0,
                        _ => x.fract() == 0.0 && x.abs() < 9_007_199_254_740_992.0,
                    },
                    _ => false,
                })
            }
            ("String", "fromCodePoint" | "fromCharCode") => {
                let mut out = String::new();
                for arg in args {
                    let code = self.number(arg)?;
                    match char::from_u32(code as u32) {
                        Some(c) if name == "fromCodePoint" || code < 65536.0 => out.push(c),
                        _ => return asks("half of a character"),
                    }
                }
                V::str(out)
            }
            ("JSON", "stringify") => match (&first, args.len()) {
                (V::Str(text), 1) => V::str(Json::Str(text.to_string()).to_string()),
                _ => return asks("JSON"),
            },
            _ => return asks(format!("`{of}.{name}`")),
        })
    }

    /// `String(x)`, `Array(n)` and the like, without `new`.
    pub fn convert(&self, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first();
        let number = |default: f64| first.map_or(Ok(default), |v| self.number(v));
        Ok(match name {
            "String" => V::str(match first {
                Some(v) => self.text(v)?,
                None => "".into(),
            }),
            "Number" => V::Num(number(0.0)?),
            "Boolean" => V::Bool(match first {
                Some(v) => self.is_true(v)?,
                None => false,
            }),
            "Array" => match first {
                Some(V::Num(count)) if args.len() == 1 && *count < 1e6 => {
                    V::list(vec![V::Undefined; *count as usize])
                }
                _ => V::list(args.to_vec()),
            },
            "isNaN" => V::Bool(number(f64::NAN)?.is_nan()),
            "isFinite" => V::Bool(number(f64::NAN)?.is_finite()),
            "parseInt" => {
                let text = first.map(|v| self.text(v)).transpose()?.unwrap_or_default();
                let text = text.trim_start();
                let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
                let count = digits.bytes().take_while(u8::is_ascii_digit).count();
                let end = text.len() - digits.len() + count;
                if args.len() > 1 || digits.starts_with("0x") {
                    return asks("a number in another base");
                }
                V::Num(if count == 0 {
                    f64::NAN
                } else {
                    text[..end].parse().unwrap_or(f64::NAN)
                })
            }
            "parseFloat" => {
                let text = first.map(|v| self.text(v)).transpose()?.unwrap_or_default();
                let text = text.trim_start();
                let end = (0..=text.len())
                    .rev()
                    .filter(|end| text.is_char_boundary(*end) && *end > 0)
                    .find(|end| {
                        let part = &text[..*end];
                        !part.contains(|c: char| c.is_ascii_alphabetic() && c != 'e')
                            && part.parse::<f64>().is_ok()
                    });
                V::Num(end.map_or(f64::NAN, |end| text[..end].parse().unwrap_or(f64::NAN)))
            }
            _ => return asks(format!("`{name}`")),
        })
    }
}

fn math(name: &str, args: &[f64]) -> Option<f64> {
    let x = args.first().copied().unwrap_or(f64::NAN);
    let y = args.get(1).copied().unwrap_or(f64::NAN);
    let all = |start: f64, f: fn(f64, f64) -> f64| {
        let any_nan = args.iter().any(|x| x.is_nan());
        if any_nan {
            f64::NAN
        } else {
            args.iter().copied().fold(start, f)
        }
    };
    Some(match name {
        "abs" => x.abs(),
        "min" => all(f64::INFINITY, f64::min),
        "max" => all(f64::NEG_INFINITY, f64::max),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "trunc" => x.trunc(),
        // Half goes up, also below zero.
        "round" if x.is_finite() => {
            let down = x.floor();
            if x - down >= 0.5 { down + 1.0 } else { down }
        }
        "round" => x,
        "sign" if x == 0.0 || x.is_nan() => x,
        "sign" => x.signum(),
        "sqrt" => x.sqrt(),
        "cbrt" => x.cbrt(),
        "hypot" => args.iter().map(|x| x * x).sum::<f64>().sqrt(),
        "pow" => x.powf(y),
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "atan2" => x.atan2(y),
        "exp" => x.exp(),
        "log" => x.ln(),
        "log2" => x.log2(),
        "log10" => x.log10(),
        "fround" => f64::from(x as f32),
        "imul" => f64::from(int32(x).wrapping_mul(int32(y))),
        "clz32" => f64::from((int32(x) as u32).leading_zeros()),
        _ => return None,
    })
}

/// The regular expressions of the runtime that a first screen needs, by their text.
fn test<'a>(regex: &str, text: &str) -> Result<'a, bool> {
    let trimmed = text.trim_start_matches(' ');
    let has_control = text.chars().any(char::is_control);
    match regex {
        r"/^ *\/(?![/\\])[^\0-\x1f\x7f-\x9f]*$/" => {
            let rest = trimmed.strip_prefix('/');
            Ok(!has_control && rest.is_some_and(|rest| !rest.starts_with(['/', '\\'])))
        }
        r"/^ *(https?|mailto|tel|sms):(?! *$| )[^\0-\x1f\x7f-\x9f]*$/i" => {
            let Some((scheme, rest)) = trimmed.split_once(':') else {
                return Ok(false);
            };
            let schemes = ["http", "https", "mailto", "tel", "sms"];
            let is_known = schemes
                .iter()
                .any(|known| scheme.eq_ignore_ascii_case(known));
            Ok(is_known && !has_control && !rest.is_empty() && !rest.starts_with(' '))
        }
        _ => asks(format!("the regular expression `{regex}`")),
    }
}

fn replace<'a>(regex: &str, text: &str, new: &str) -> Result<'a, String> {
    match regex {
        r"/[?#].*/s" => {
            let end = text.find(['?', '#']);
            Ok(end.map_or(text.to_owned(), |end| text[..end].to_owned() + new))
        }
        r"/(.)\/$/" if new == "$1" => {
            let is_longer = text.chars().count() > 1;
            let rest = text.strip_suffix('/').filter(|_| is_longer);
            Ok(rest.unwrap_or(text).to_owned())
        }
        _ => asks(format!("the regular expression `{regex}`")),
    }
}
