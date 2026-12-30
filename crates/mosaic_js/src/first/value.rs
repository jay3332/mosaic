//! The values of JavaScript, and how they become texts and numbers.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

use mosaic_base::Symbol;

use super::dom::Id;
use super::run::Scope;
use super::visitor::Secret;
use crate::js::Func;

/// A value.
#[derive(Clone)]
pub(super) enum V<'a> {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    /// `12n`
    Big(i128),
    Str(Rc<str>),
    Obj(Rc<Obj<'a>>),
}

/// Anything that has an identity.
pub(super) struct Obj<'a> {
    pub kind: Kind<'a>,
    pub props: RefCell<Props<'a>>,
}

/// What an object is besides its properties.
pub(super) enum Kind<'a> {
    Plain,
    List(RefCell<Vec<V<'a>>>),
    /// A `Uint8Array`: the memory, and how many of its bytes from the first on belong to it.
    Bytes(Rc<RefCell<Vec<u8>>>, usize),
    /// The memory of one.
    Buffer(Rc<RefCell<Vec<u8>>>),
    /// A function of the script, with what it can see.
    Func(&'a Func, Rc<Scope<'a>>),
    /// A method of something here, taken without calling it.
    Method(V<'a>, Symbol),
    Map(RefCell<Table<'a>>),
    Set(RefCell<Table<'a>>),
    Node(Id),
    /// `node.style`, `node.classList`, `node.dataset`
    Style(Id),
    Classes(Id),
    Data(Id),
    /// What the browser has under a name: `document`, `Math`, `location`.
    Global(Symbol),
    /// An observer or anything else that calls back later.
    Watcher,
    /// What a generator function gives: the call, until it is done. It runs up to where it waits, and nothing here goes on with it.
    Steps(Cell<Option<Box<Steps<'a>>>>),
    /// What an async function of the runtime gives. All of them ask for something from outside, so they don't run here.
    Promise,
    /// With the name of its class.
    Error(&'static str),
    Regex(Symbol),
    /// A value that depends on whether the device is light or dark: both of them.
    Either(V<'a>, V<'a>),
    /// Something else about the visitor.
    Secret(Secret<'a>),
}

/// A call of a generator function that hasn't begun.
pub(super) struct Steps<'a> {
    pub func: &'a Func,
    pub scope: Rc<Scope<'a>>,
    pub this: V<'a>,
    pub args: Vec<V<'a>>,
}

/// Properties, in the order in which they were set.
#[derive(Clone, Default)]
pub(super) struct Props<'a> {
    list: Vec<(Symbol, Slot<'a>)>,
    /// Where they are, for objects with many.
    places: HashMap<Symbol, usize>,
    pub proto: Option<Rc<Obj<'a>>>,
}

#[derive(Clone)]
pub(super) enum Slot<'a> {
    Value(V<'a>),
    Getter(V<'a>),
}

/// From how many on properties are looked up in a table.
const MANY: usize = 12;

impl<'a> Props<'a> {
    fn place(&self, name: Symbol) -> Option<usize> {
        if self.list.len() < MANY {
            self.list.iter().position(|(own, _)| *own == name)
        } else {
            self.places.get(&name).copied()
        }
    }

    pub fn get(&self, name: Symbol) -> Option<&Slot<'a>> {
        self.place(name).map(|i| &self.list[i].1)
    }

    pub fn set(&mut self, name: Symbol, value: Slot<'a>) {
        match self.place(name) {
            Some(i) => self.list[i].1 = value,
            None => {
                self.list.push((name, value));
                self.find_again(self.list.len() - 1);
            }
        }
    }

    pub fn remove(&mut self, name: Symbol) {
        if let Some(i) = self.place(name) {
            self.list.remove(i);
            self.places.clear();
            self.find_again(0);
        }
    }

    fn find_again(&mut self, from: usize) {
        if self.list.len() >= MANY {
            let from = if self.places.is_empty() { 0 } else { from };
            for (i, (name, _)) in self.list.iter().enumerate().skip(from) {
                self.places.insert(*name, i);
            }
        }
    }

    /// Names in the order of JavaScript: whole numbers first, by size.
    pub fn names(&self) -> Vec<Symbol> {
        let number = |name: &Symbol| {
            let text = name.as_str();
            text.parse::<u32>().ok().filter(|n| n.to_string() == text)
        };
        let mut names: Vec<Symbol> = self.list.iter().map(|(name, _)| *name).collect();
        names.sort_by_key(|name| number(name).map_or(u64::MAX, u64::from));
        names
    }
}

/// The contents of a `Map` or `Set`.
#[derive(Default)]
pub(super) struct Table<'a> {
    places: HashMap<Key, usize>,
    entries: Vec<Option<(V<'a>, V<'a>)>>,
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    Undefined,
    Null,
    Bool(bool),
    Num(u64),
    Big(i128),
    Str(Rc<str>),
    Obj(usize),
}

impl Key {
    fn of(v: &V) -> Self {
        match v {
            V::Undefined => Self::Undefined,
            V::Null => Self::Null,
            V::Bool(b) => Self::Bool(*b),
            // -0 is 0, and all that are no number are the same.
            V::Num(x) if x.is_nan() => Self::Num(f64::NAN.to_bits()),
            V::Num(x) => Self::Num((x + 0.0).to_bits()),
            V::Big(n) => Self::Big(*n),
            V::Str(text) => Self::Str(text.clone()),
            V::Obj(o) => Self::Obj(Rc::as_ptr(o).cast::<()>() as usize),
        }
    }
}

impl<'a> Table<'a> {
    pub fn get(&self, key: &V<'a>) -> Option<&V<'a>> {
        let entry = self.entries[*self.places.get(&Key::of(key))?].as_ref();
        entry.map(|(_, value)| value)
    }

    pub fn set(&mut self, key: V<'a>, value: V<'a>) {
        let next = self.entries.len();
        let place = *self.places.entry(Key::of(&key)).or_insert(next);
        if place == next {
            self.entries.push(Some((key, value)));
        } else if let Some((_, old)) = &mut self.entries[place] {
            *old = value;
        }
    }

    pub fn remove(&mut self, key: &V<'a>) -> bool {
        let found = self.places.remove(&Key::of(key));
        if let Some(i) = found {
            self.entries[i] = None;
        }
        found.is_some()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn entries(&self) -> Vec<(V<'a>, V<'a>)> {
        self.entries.iter().flatten().cloned().collect()
    }
}

/// Takes everything apart that these values lead to. Views, their functions and what those see know each other, so that none of them would ever go away
/// by itself.
pub(super) fn forget(mut left: Vec<V>) {
    while let Some(value) = left.pop() {
        let V::Obj(o) = value else {
            continue;
        };
        let props = o.props.take();
        left.extend(props.list.into_iter().map(|(_, slot)| match slot {
            Slot::Value(value) | Slot::Getter(value) => value,
        }));
        left.extend(props.proto.map(V::Obj));
        match &o.kind {
            Kind::List(items) => left.append(&mut items.borrow_mut()),
            Kind::Map(table) | Kind::Set(table) => {
                let entries = table.take().entries.into_iter().flatten();
                left.extend(entries.flat_map(|(key, value)| [key, value]));
            }
            Kind::Func(_, scope) => scope.forget(&mut left),
            Kind::Steps(steps) => {
                if let Some(steps) = steps.take() {
                    steps.scope.forget(&mut left);
                    left.push(steps.this);
                    left.extend(steps.args);
                }
            }
            Kind::Method(of, _) => left.push(of.clone()),
            Kind::Either(light, dark) => left.extend([light.clone(), dark.clone()]),
            _ => {}
        }
    }
}

impl<'a> V<'a> {
    pub fn str(text: impl AsRef<str>) -> Self {
        Self::Str(text.as_ref().into())
    }

    pub fn object(kind: Kind<'a>) -> Self {
        Self::Obj(Rc::new(Obj {
            kind,
            props: RefCell::default(),
        }))
    }

    pub fn list(items: Vec<Self>) -> Self {
        Self::object(Kind::List(RefCell::new(items)))
    }

    pub fn bytes(bytes: Vec<u8>) -> Self {
        let count = bytes.len();
        Self::object(Kind::Bytes(Rc::new(RefCell::new(bytes)), count))
    }

    pub fn int(n: usize) -> Self {
        Self::Num(n as f64)
    }

    pub const fn is_nothing(&self) -> bool {
        matches!(self, Self::Undefined | Self::Null)
    }

    /// Whether it counts as true, if that is known.
    pub fn truth(&self) -> Option<bool> {
        Some(match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(x) => *x != 0.0 && !x.is_nan(),
            Self::Big(n) => *n != 0,
            Self::Str(text) => !text.is_empty(),
            Self::Obj(o) => match &o.kind {
                Kind::Either(light, dark) => {
                    return light.truth().filter(|is| dark.truth() == Some(*is));
                }
                Kind::Secret(_) => return None,
                _ => true,
            },
        })
    }

    /// Whether it depends on the visitor.
    pub fn is_secret(&self) -> bool {
        matches!(self.kind(), Some(Kind::Either(..) | Kind::Secret(_)))
    }

    /// A value for a light and one for a dark device, or the only one if they are the same.
    pub fn either(light: Self, dark: Self) -> Self {
        // One that is in another would have twice as many values with each operator.
        let light = match light.kind() {
            Some(Kind::Either(light, _)) => light.clone(),
            _ => light,
        };
        let dark = match dark.kind() {
            Some(Kind::Either(_, dark)) => dark.clone(),
            _ => dark,
        };
        if light.is_same(&dark) {
            light
        } else {
            Self::object(Kind::Either(light, dark))
        }
    }

    pub fn kind(&self) -> Option<&Kind<'a>> {
        match self {
            Self::Obj(o) => Some(&o.kind),
            _ => None,
        }
    }

    pub fn is_function(&self) -> bool {
        matches!(self.kind(), Some(Kind::Func(..) | Kind::Method(..)))
    }

    /// `===`
    pub fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Undefined, Self::Undefined) | (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::Big(a), Self::Big(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Obj(a), Self::Obj(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// `Object.is`
    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) => {
                a.is_nan() && b.is_nan() || a == b && a.is_sign_negative() == b.is_sign_negative()
            }
            _ => self.is(other),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "object",
            Self::Bool(_) => "boolean",
            Self::Num(_) => "number",
            Self::Big(_) => "bigint",
            Self::Str(_) => "string",
            Self::Obj(_) if self.is_function() => "function",
            Self::Obj(_) => "object",
        }
    }

    /// The number that it becomes, if it isn't an object.
    pub fn number(&self) -> Option<f64> {
        Some(match self {
            Self::Undefined => f64::NAN,
            Self::Null => 0.0,
            Self::Bool(b) => f64::from(u8::from(*b)),
            Self::Num(x) => *x,
            Self::Str(text) => number_of(text),
            Self::Big(_) | Self::Obj(_) => return None,
        })
    }
}

/// `Number(text)`
fn number_of(text: &str) -> f64 {
    let text = text.trim();
    if text.is_empty() {
        return 0.0;
    }
    for (prefix, base) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(digits) = text.strip_prefix(prefix) {
            return u64::from_str_radix(digits, base).map_or(f64::NAN, |n| n as f64);
        }
    }
    match text {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        // Rust also reads words.
        _ if text.contains(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E') => f64::NAN,
        _ => text.parse().unwrap_or(f64::NAN),
    }
}

/// How JavaScript writes a number: the fewest digits that mean it, without an exponent from 0.000001 to below 1e21.
pub(super) fn number_text(x: f64) -> String {
    if x == 0.0 {
        return "0".to_owned();
    }
    if !x.is_finite() {
        return if x.is_nan() {
            "NaN"
        } else if x > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_owned();
    }
    let text = format!("{:e}", x.abs());
    let (digits, exponent) = text.split_once('e').expect("an exponent");
    let digits = digits.replace('.', "");
    let point = exponent.parse::<i32>().expect("a number") + 1;
    let count = digits.len() as i32;
    let mut out = String::from(if x < 0.0 { "-" } else { "" });
    if (count..=21).contains(&point) {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (point - count) as usize));
    } else if (1..=21).contains(&point) {
        let (whole, rest) = digits.split_at(point as usize);
        let _ = write!(out, "{whole}.{rest}");
    } else if (-5..=0).contains(&point) {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', -point as usize));
        out.push_str(&digits);
    } else {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let sign = if point > 0 { "+" } else { "" };
        let _ = write!(out, "{first}{dot}{rest}e{sign}{}", point - 1);
    }
    out
}

/// `x.toFixed(places)`
pub(super) fn fixed(x: f64, places: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 {
        return number_text(x);
    }
    // All digits of the number. What is exactly between two goes away from zero.
    let all = format!("{:.*}", places + 1080, x.abs());
    let end = all.find('.').expect("a point") + 1 + places;
    let mut kept: Vec<u8> = all.as_bytes()[..end].to_vec();
    if all.as_bytes()[end] >= b'5' {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            match kept[i] {
                b'.' => {}
                b'9' => kept[i] = b'0',
                _ => {
                    kept[i] += 1;
                    break;
                }
            }
        }
    }
    let text = String::from_utf8(kept).expect("digits");
    let text = text.strip_suffix('.').unwrap_or(&text);
    let sign = if x < 0.0 { "-" } else { "" };
    format!("{sign}{text}")
}

/// `x | 0`
pub(super) fn int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    // Two to the 32nd is exact, and so is the rest.
    let rest = x.trunc().rem_euclid(4_294_967_296.0);
    rest as u32 as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_in_javascript() {
        let same = [
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (1.5e-7, "1.5e-7"),
            (0.000_001, "0.000001"),
            (-1234.5, "-1234.5"),
            (100.0, "100"),
            (-0.0, "0"),
            (5e-324, "5e-324"),
            (f64::NEG_INFINITY, "-Infinity"),
        ];
        for (x, text) in same {
            assert_eq!(number_text(x), text);
            assert_eq!(number_of(text), x);
        }
        let same = [
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (1.005, 2, "1.00"),
            (1.45, 1, "1.4"),
            (9.995, 2, "9.99"),
            (99.95, 1, "100.0"),
            (0.5, 0, "1"),
            (1e21, 2, "1e+21"),
        ];
        for (x, places, text) in same {
            assert_eq!(fixed(x, places), text);
        }
        assert_eq!(int32(4_294_967_295.0), -1);
        assert_eq!(int32(-2_147_483_649.0), i32::MAX);
        assert!(number_of("1px").is_nan() && number_of("inf").is_nan());
        assert_eq!(number_of(" 0x10 "), 16.0);
    }

    #[test]
    fn many_properties() {
        let mut props = Props::default();
        let name = |i: usize| Symbol::new(&format!("p{i}"));
        for i in 0..40 {
            props.set(name(i), Slot::Value(V::int(i)));
        }
        props.remove(name(3));
        props.set(Symbol::new("7"), Slot::Value(V::Null));
        assert!(props.get(name(3)).is_none());
        assert!(matches!(props.get(name(39)), Some(Slot::Value(V::Num(x))) if *x == 39.0));
        assert_eq!(props.names()[0].as_str(), "7");
        assert_eq!(props.names().len(), 40);
    }
}
