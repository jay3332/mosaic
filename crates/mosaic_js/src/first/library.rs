//! What JavaScript has for lists, texts, numbers and objects.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use mosaic_base::Symbol;
use mosaic_base::json::Json;

use super::run::{Browser, Result, Stop, asks, error, type_error};
use super::value::{Kind, Slot, Table, V, int32};
use crate::js::tree::Binary;

/// Where a list or text of a length begins or ends for `slice`: from the end if it is negative.
pub(super) fn place(x: f64, count: usize) -> usize {
    let at = if x < 0.0 { count as f64 + x } else { x };
    at.clamp(0.0, count as f64) as usize
}

/// What a `Uint8Array` keeps of a number.
fn byte_of(x: f64) -> u8 {
    int32(x) as u8
}

impl<'a> Browser<'a> {
    /// What a loop goes through.
    pub fn items(&self, of: &V<'a>) -> Result<'a, Vec<V<'a>>> {
        let pair = |(a, b): (V<'a>, V<'a>)| V::list(vec![a, b]);
        match of {
            V::Str(text) => {
                self.go_through(text.len())?;
                Ok(text.chars().map(|c| V::str(c.to_string())).collect())
            }
            V::Obj(o) => match &o.kind {
                Kind::List(list) => {
                    self.go_through(list.borrow().len())?;
                    Ok(list.borrow().clone())
                }
                Kind::Bytes(bytes, count) => {
                    self.go_through(*count)?;
                    let bytes = &bytes.borrow()[..*count];
                    Ok(bytes.iter().map(|byte| V::Num((*byte).into())).collect())
                }
                Kind::Map(table) => {
                    self.go_through(table.borrow().len())?;
                    Ok(table.borrow().entries().into_iter().map(pair).collect())
                }
                Kind::Set(table) => {
                    let entries = table.borrow().entries();
                    self.go_through(entries.len())?;
                    Ok(entries.into_iter().map(|(item, _)| item).collect())
                }
                Kind::Either(..) | Kind::Secret(_) => self.items(&self.seen(of)?),
                _ => asks("an object as a list"),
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
                    Kind::Bytes(_, count) => {
                        names.extend((0..*count).map(|i| Symbol::new(&i.to_string())));
                    }
                    Kind::Plain | Kind::Error(_) | Kind::Func(..) => {}
                    Kind::Secret(_) => return self.keys(&self.seen(of)?),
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
        let of = &self.seen(of)?;
        let text = name.as_str();
        let method = || Ok(V::object(Kind::Method(of.clone(), name)));
        match of {
            V::Undefined | V::Null => type_error(&format!("nothing has no `{text}`")),
            V::Str(own) if text == "length" => Ok(V::int(own.encode_utf16().count())),
            V::Str(_) | V::Num(_) | V::Big(_) | V::Bool(_) => match text.parse::<usize>() {
                Ok(i) => self.get_at(of, &V::int(i)),
                Err(_) => method(),
            },
            V::Obj(o) => match &o.kind {
                Kind::Plain | Kind::Error(_) => Ok(V::Undefined),
                Kind::List(list) => match text.parse::<usize>() {
                    _ if text == "length" => Ok(V::int(list.borrow().len())),
                    Ok(i) => Ok(list.borrow().get(i).cloned().unwrap_or(V::Undefined)),
                    // Names of the program and the runtime are never methods.
                    Err(_) if text.starts_with(['_', '$']) => Ok(V::Undefined),
                    Err(_) => method(),
                },
                Kind::Bytes(bytes, count) => match text.parse::<usize>() {
                    _ if text == "length" => Ok(V::int(*count)),
                    _ if text == "buffer" => Ok(V::object(Kind::Buffer(bytes.clone()))),
                    Ok(_) => Ok(V::Undefined),
                    Err(_) if text.starts_with(['_', '$']) => Ok(V::Undefined),
                    Err(_) => method(),
                },
                Kind::Buffer(bytes) if text == "byteLength" => Ok(V::int(bytes.borrow().len())),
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
                    if let Kind::Bytes(bytes, count) = &o.kind {
                        let byte = bytes.borrow()[..*count].get(i).copied();
                        return Ok(byte.map_or(V::Undefined, |byte| V::Num(byte.into())));
                    }
                }
                _ => {}
            }
        } else if let V::Num(_) = key
            && (matches!(of, V::Str(_))
                || matches!(of.kind(), Some(Kind::List(_) | Kind::Bytes(..))))
        {
            // Nothing is before the first or between two, and no method has such a name.
            return Ok(V::Undefined);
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
        self.all_known(std::slice::from_ref(of))?;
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
                    self.all_known(std::slice::from_ref(&value))?;
                    let count = value.number().unwrap_or(0.0) as usize;
                    list.resize(count, V::Undefined);
                    return Ok(());
                }
            }
            Kind::Bytes(bytes, count) => {
                if let Ok(i) = text.parse::<usize>() {
                    let value = byte_of(self.number(&value)?);
                    if let Some(byte) = bytes.borrow_mut()[..*count].get_mut(i) {
                        *byte = value;
                    }
                    return Ok(());
                }
            }
            Kind::Node(id) => {
                if self.leaves(*id, "", text, std::slice::from_ref(&value)) {
                    return Ok(());
                }
                return self.node_set(*id, o, name, value);
            }
            Kind::Style(id) | Kind::Classes(id) | Kind::Data(id) => {
                let part = if matches!(o.kind, Kind::Style(_)) {
                    "style"
                } else {
                    "data"
                };
                if self.leaves(*id, part, text, std::slice::from_ref(&value)) {
                    return Ok(());
                }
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
    pub fn units(&self, units: &[u16]) -> Result<'a> {
        match String::from_utf16(units) {
            Ok(text) => Ok(V::str(text)),
            Err(_) => asks("half of a character"),
        }
    }

    /// A method of something that isn't our own property.
    pub fn method(&self, of: &V<'a>, name: Symbol, args: Vec<V<'a>>) -> Result<'a> {
        let text = name.as_str();
        let of = &self.seen(of)?;
        if !matches!(of, V::Obj(_)) || matches!(of.kind(), Some(Kind::Regex(_) | Kind::Bytes(..))) {
            self.all_known(&args)?;
        }
        match of {
            V::Undefined | V::Null => type_error(&format!("nothing has no `{text}`")),
            V::Big(n) => match (text, args.first()) {
                ("toString", None | Some(V::Undefined)) => Ok(V::str(n.to_string())),
                ("toString", Some(V::Num(2.0))) if *n >= 0 => Ok(V::str(format!("{n:b}"))),
                _ => asks(format!("`{text}` of a BigInt")),
            },
            V::Str(own) => self.text_method(own, text, &args),
            V::Num(x) => self.number_method(*x, text, &args),
            V::Bool(b) if text == "toString" => Ok(V::str(b.to_string())),
            V::Bool(_) => asks(format!("`{text}` of a bool")),
            V::Obj(o) => match &o.kind {
                Kind::List(list) => self.list_method(of, list, text, args),
                Kind::Bytes(bytes, count) => self.bytes_method(of, bytes, *count, text, args),
                Kind::Map(table) => self.table_method(of, table, text, args, true),
                Kind::Set(table) => self.table_method(of, table, text, args, false),
                Kind::Node(id) => self.node_method(*id, text, &args),
                Kind::Style(_) | Kind::Classes(_) | Kind::Data(_) => {
                    self.part_method(o, text, &args)
                }
                Kind::Global(global) => self.global_method(global.as_str(), text, args),
                Kind::Watcher => {
                    self.waits_for("something that watches the page");
                    Ok(V::Undefined)
                }
                Kind::Func(..) | Kind::Method(..) if text == "call" => {
                    let mut args = args.into_iter();
                    let this = args.next().unwrap_or(V::Undefined);
                    self.call_on(of, this, args.collect())
                }
                Kind::Regex(regex) => self.regex_method(*regex, text, &args),
                Kind::Steps(steps) if text == "return" => {
                    // One that waits would have to stop.
                    self.go_on(&Cell::new(steps.take()))
                        .and(asks("a task that is stopped"))
                }
                Kind::Steps(steps) => {
                    let (is_done, value) = match self.go_on(steps) {
                        Err(Stop::Waits(value)) => (false, value),
                        other => (true, other?),
                    };
                    let result = V::object(Kind::Plain);
                    self.set_at(&result, &V::str("done"), V::Bool(is_done))?;
                    self.set_at(&result, &V::str("value"), value)?;
                    Ok(result)
                }
                Kind::Promise => {
                    self.waits_for("something that takes time");
                    Ok(of.clone())
                }
                Kind::Plain | Kind::Error(_) => type_error(&format!("there is no method `{text}`")),
                _ => asks(format!("the method `{text}`")),
            },
        }
    }

    /// `new Uint8Array(…)`
    pub fn make_bytes(&self, args: &[V<'a>]) -> Result<'a> {
        Ok(match (args.first(), args.first().and_then(V::kind)) {
            (None, _) => V::bytes(Vec::new()),
            (Some(V::Num(count)), _) if *count >= 0.0 && *count < 1e7 => {
                self.go_through(*count as usize)?;
                V::bytes(vec![0; *count as usize])
            }
            (Some(items), Some(Kind::List(_) | Kind::Bytes(..))) => {
                let items = self.items(items)?;
                let bytes = items.iter().map(|item| self.number(item).map(byte_of));
                V::bytes(bytes.collect::<Result<'a, _>>()?)
            }
            (_, Some(Kind::Buffer(bytes))) => match args {
                [_, V::Num(0.0), V::Num(count)] if *count as usize <= bytes.borrow().len() => {
                    V::object(Kind::Bytes(bytes.clone(), *count as usize))
                }
                _ => return asks("another part of a buffer"),
            },
            _ => return asks("`new Uint8Array`"),
        })
    }

    fn bytes_method(
        &self,
        of: &V<'a>,
        bytes: &Rc<RefCell<Vec<u8>>>,
        count: usize,
        name: &str,
        args: Vec<V<'a>>,
    ) -> Result<'a> {
        let at = |i: usize, or: f64| match args.get(i) {
            None | Some(V::Undefined) => Ok(place(or, count)),
            Some(v) => self.number(v).map(|x| place(x.trunc(), count)),
        };
        if name != "subarray" {
            self.go_through(count)?;
        }
        Ok(match name {
            "slice" => {
                let (start, end) = (at(0, 0.0)?, at(1, f64::INFINITY)?);
                V::bytes(bytes.borrow()[start..end.max(start)].to_vec())
            }
            "subarray" if at(0, 0.0)? == 0 => {
                V::object(Kind::Bytes(bytes.clone(), at(1, f64::INFINITY)?))
            }
            "set" => {
                let new = self.items(args.first().unwrap_or(&V::Undefined))?;
                let start = args.get(1).map_or(Ok(0.0), |v| self.number(v))? as usize;
                if start + new.len() > count {
                    return Err(Stop::Throws(error("RangeError", "offset is out of bounds")));
                }
                for (i, item) in new.iter().enumerate() {
                    bytes.borrow_mut()[start + i] = byte_of(self.number(item)?);
                }
                V::Undefined
            }
            "fill" => {
                let value = byte_of(self.number(args.first().unwrap_or(&V::Undefined))?);
                let (start, end) = (at(1, 0.0)?, at(2, f64::INFINITY)?);
                bytes.borrow_mut()[start..end.max(start)].fill(value);
                of.clone()
            }
            "copyWithin" => {
                let (to, start, end) = (at(0, 0.0)?, at(1, 0.0)?, at(2, f64::INFINITY)?);
                let end = end.max(start).min(start + count - to);
                bytes.borrow_mut().copy_within(start..end, to);
                of.clone()
            }
            "every" | "some" | "forEach" | "find" | "findIndex" | "reduce" | "join" | "at" => {
                let items = V::list(self.items(of)?);
                return self.method(&items, Symbol::new(name), args);
            }
            _ => return asks(format!("the method `{name}` of bytes")),
        })
    }

    fn list_method(
        &self,
        of: &V<'a>,
        list: &RefCell<Vec<V<'a>>>,
        name: &str,
        mut args: Vec<V<'a>>,
    ) -> Result<'a> {
        if !matches!(name, "push" | "pop" | "at") {
            self.go_through(list.borrow().len())?;
        }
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
                match name {
                    "forEach" | "map" => {}
                    "flatMap" => self.all_known(std::slice::from_ref(&result))?,
                    _ => {
                        self.is_true(&result)?;
                    }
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
                    self.all_known(std::slice::from_ref(&arg))?;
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
                self.all_known(&list)?;
                self.all_known(std::slice::from_ref(&first))?;
                if list.iter().chain([&first]).any(V::is_secret) {
                    return asks("where something about the visitor is");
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
                self.all_known(&list.borrow())?;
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
        let key = self.seen(&key)?;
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

    /// Methods and functions that the language has under a name.
    pub fn standard(&self, of: &str, name: &str, args: &[V<'a>]) -> Result<'a> {
        let first = args.first().cloned().unwrap_or(V::Undefined);
        if !matches!(
            (of, name),
            ("Math", _) | ("Object", "is" | "freeze") | ("Array", "of")
        ) {
            self.all_known(args)?;
        }
        Ok(match (of, name) {
            ("Math", _) if args.iter().any(V::is_secret) => return self.math_secret(name, args),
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
            ("Object", "is") if args.iter().any(V::is_secret) => {
                return self.binary(Binary::Eq, &first, args.get(1).unwrap_or(&V::Undefined));
            }
            ("BigInt", "asIntN" | "asUintN") => match args {
                [V::Num(64.0), V::Big(n)] if name == "asIntN" => V::Big(i128::from(*n as i64)),
                [V::Num(64.0), V::Big(n)] => V::Big(i128::from(*n as u64)),
                _ => return asks("BigInts of another size"),
            },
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
            ("JSON", "parse") => match Json::parse(&self.text(&first)?) {
                Ok(json) => self.parsed(json)?,
                Err(_) => return Err(Stop::Throws(error("SyntaxError", "this is no JSON"))),
            },
            _ => return asks(format!("`{of}.{name}`")),
        })
    }

    fn parsed(&self, json: Json) -> Result<'a> {
        Ok(match json {
            Json::Null => V::Null,
            Json::Bool(b) => V::Bool(b),
            Json::Str(text) => V::str(text),
            Json::Arr(items) => {
                let items = items.into_iter().map(|item| self.parsed(item));
                V::list(items.collect::<Result<'a, _>>()?)
            }
            Json::Obj(fields) => {
                let object = V::object(Kind::Plain);
                for (name, value) in fields {
                    self.set_at(&object, &V::str(name), self.parsed(value)?)?;
                }
                object
            }
            Json::Num(x) => V::Num(x),
        })
    }

    /// `String(x)`, `Array(n)` and the like, without `new`.
    pub fn convert(&self, name: &str, args: &[V<'a>]) -> Result<'a> {
        self.all_known(args)?;
        let first = args.first();
        let number = |default: f64| first.map_or(Ok(default), |v| self.number(v));
        Ok(match name {
            "String" => V::str(match first {
                Some(v) => self.text(v)?,
                None => "".into(),
            }),
            "Number" => V::Num(match first {
                Some(V::Big(n)) => *n as f64,
                _ => number(0.0)?,
            }),
            "BigInt" => match first {
                Some(V::Big(n)) => V::Big(*n),
                Some(V::Num(x)) if x.fract() == 0.0 && x.abs() < 1e38 => V::Big(*x as i128),
                Some(V::Str(text)) => match text.parse() {
                    Ok(n) => V::Big(n),
                    Err(_) => return asks("a BigInt from this text"),
                },
                _ => return type_error("this is no whole number"),
            },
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
                let base = args.get(1).map(|v| self.number(v)).transpose()?;
                match whole(text, base.unwrap_or(0.0)) {
                    Some(number) => V::Num(number),
                    None => return asks("a long number in another base"),
                }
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

/// `parseInt`. `None` if the number has to be rounded, which only base 10 does here.
fn whole(text: &str, base: f64) -> Option<f64> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let in_16 = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"));
    let (digits, base) = match (in_16, base as u32) {
        (Some(digits), 0 | 16) => (digits, 16),
        (_, 0) => (digits, 10),
        (_, base) => (digits, base),
    };
    if !(2..=36).contains(&base) {
        return Some(f64::NAN);
    }
    let count = digits.bytes().take_while(|b| char::from(*b).is_digit(base));
    let digits = &digits[..count.count()];
    let number = if digits.is_empty() {
        f64::NAN
    } else if base == 10 {
        digits.parse().unwrap_or(f64::NAN)
    } else {
        let values = digits.chars().filter_map(|c| c.to_digit(base));
        let number = values.fold(0.0, |sum, digit| sum * f64::from(base) + f64::from(digit));
        if number > 9_007_199_254_740_991.0 {
            return None;
        }
        number
    };
    Some(if text.starts_with('-') {
        -number
    } else {
        number
    })
}
