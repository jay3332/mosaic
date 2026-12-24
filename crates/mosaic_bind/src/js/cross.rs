//! From a type of TypeScript to one of Mosaic, by the table of chapter 18, and how a value gets from one to the other
//! where the table alone isn't enough.
//!
//! Types that the block has to declare are numbers in a list here, `#7` in a [`Type`], because only some of what is
//! tried is taken in the end, and names are given last.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use super::comment::Comment;
use super::types::{Form, Head, Object, Prop, Seen, T, Types, What};
use super::world::Symbol;
use crate::docs::Docs;
use crate::model::{Field, Int, LeftOut, Type};
use crate::names;

/// Why something can't be declared, as the title of a list of names.
pub(super) type Why = &'static str;

pub(super) const COMPUTED: Why = "has a type that TypeScript computes, which this tool can't";
pub(super) const ELSEWHERE: Why = "has a type from a package that isn't installed";
pub(super) const SEVERAL: Why = "gives one of several types";
pub(super) const MIXED: Why = "takes or gives a value that Mosaic has no type for";
pub(super) const BROWSER: Why = "takes or gives an object of the browser or of Node";
pub(super) const FUNCTION: Why = "takes or gives functions inside of something else";
pub(super) const LATER: Why = "takes a function whose result comes later";
pub(super) const ANY: Why = "works with values of any type";
pub(super) const NAME: Why = "has a name that Mosaic has something else for";
pub(super) const UNMADE: Why = "needs something that nothing here gives";
pub(super) const USELESS: Why = "gives something that nothing here takes";
pub(super) const DEPRECATED: Why = "is deprecated";
pub(super) const DEEP: Why = "has a type with too many levels";

/// How long an adapter can be. What needs more is no declaration that somebody would write.
const LONGEST: usize = 260;

/// How many levels a type can have.
const DEEPEST: usize = 14;

/// Which way a value goes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub(super) enum Way {
    /// From the program to JavaScript.
    In,
    /// From JavaScript to the program.
    Out,
}

/// Something that a program holds without looking into it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub(super) enum Holds<'a> {
    /// A class or an interface of the package.
    Symbol(Symbol<'a>),
    /// `Date`, `Element`, `Blob`, or `any`.
    Own(&'static str),
}

/// A type that the block has to declare.
#[derive(Clone, Debug)]
pub(super) enum Thing<'a> {
    Handle(Holds<'a>),
    Struct(Data<'a>),
    Enum {
        name: String,
        cases: Vec<String>,
        docs: &'a str,
    },
}

/// An object as a struct.
#[derive(Clone, Debug, Default)]
pub(super) struct Data<'a> {
    /// What it is called there, or a name for it.
    pub name: String,
    pub docs: &'a str,
    pub fields: Vec<Field>,
    pub left_out: Vec<LeftOut>,
    /// Fields that need an adapter, or have only one value.
    fixes: Vec<(Cow<'a, str>, String)>,
    /// Functions, which can't be in a struct. A function that takes the struct takes them too.
    pub functions: Vec<Lifted>,
    /// The interface, if it is one.
    pub symbol: Option<Symbol<'a>>,
}

/// A function that is a field of an object.
#[derive(Clone, Debug)]
pub(super) struct Lifted {
    pub name: String,
    pub crossed: Crossed,
    pub is_optional: bool,
}

/// A type that crosses.
#[derive(Clone, Debug)]
pub(super) struct Crossed {
    pub ty: Type,
    /// What to do with a value, which stands for `$`. Nothing if it goes as it is.
    pub how: Option<String>,
    /// The only value that it can have, so that nobody has to give it.
    pub only: Option<String>,
    /// What the type doesn't say, about something called `$`.
    pub says: Option<String>,
}

impl From<Type> for Crossed {
    fn from(ty: Type) -> Self {
        Self {
            ty,
            how: None,
            only: None,
            says: None,
        }
    }
}

impl Crossed {
    fn how(ty: Type, how: impl Into<String>) -> Self {
        Self {
            how: Some(how.into()),
            ..ty.into()
        }
    }

    pub fn optional(mut self) -> Self {
        if !matches!(self.ty, Type::Optional(_)) {
            self.how = self.how.map(|how| {
                if how.contains("$ ?? ") {
                    how
                } else {
                    format!("$ && {how}")
                }
            });
        }
        self.ty = self.ty.optional();
        self
    }
}

type Crosses = Result<Crossed, Why>;

/// Where a type stands.
#[derive(Clone, Copy)]
pub(super) struct At<'n> {
    pub way: Way,
    /// What an object without a name is called.
    pub name: &'n str,
    /// Whether it is directly a parameter or a result, where functions can be.
    pub is_top: bool,
}

impl<'n> At<'n> {
    const fn inside(self) -> Self {
        Self {
            is_top: false,
            ..self
        }
    }

    pub const fn top(way: Way, name: &'n str) -> Self {
        Self {
            way,
            name,
            is_top: true,
        }
    }
}

/// What earlier rounds have found out. It only grows.
#[derive(Clone, PartialEq, Debug, Default)]
pub(super) struct Facts<'a> {
    /// Classes that some function takes. What extends one of them is held as this one, so that it can be given.
    pub given: BTreeSet<Symbol<'a>>,
    /// Interfaces that can't be structs.
    pub opaque: BTreeSet<Symbol<'a>>,
    /// Structs that go both ways.
    pub both: BTreeSet<String>,
    /// Those that nothing gives, and those that nothing takes.
    pub unmade: BTreeSet<Holds<'a>>,
    pub useless: BTreeSet<Holds<'a>>,
    /// Structs that turned out to be impossible while something already counted on them.
    pub failed: BTreeSet<(String, Way)>,
}

pub(super) struct Crossing<'a, 'w, 'o> {
    pub types: &'o Types<'a, 'w>,
    pub facts: &'o Facts<'a>,
    pub docs: Docs,
    pub things: Vec<Thing<'a>>,
    handles: HashMap<Holds<'a>, usize>,
    /// Structs by what they are and which way they go. `None` while one is being made.
    known: HashMap<(String, Way), Result<usize, Why>>,
    /// The structs that are being made, from the outside to the inside.
    making: Vec<(String, usize)>,
    /// How many types are looked into right now.
    depth: usize,
    /// What `this` is.
    pub this: Option<Symbol<'a>>,
    /// New facts.
    pub opaque: BTreeSet<Symbol<'a>>,
    pub failed: BTreeSet<(String, Way)>,
    roots: HashMap<Symbol<'a>, Symbol<'a>>,
}

impl<'a, 'w, 'o> Crossing<'a, 'w, 'o> {
    pub fn new(types: &'o Types<'a, 'w>, facts: &'o Facts<'a>, docs: Docs) -> Self {
        Self {
            types,
            facts,
            docs,
            things: Vec::new(),
            handles: HashMap::new(),
            known: HashMap::new(),
            making: Vec::new(),
            depth: 0,
            this: None,
            opaque: BTreeSet::new(),
            failed: BTreeSet::new(),
            roots: HashMap::new(),
        }
    }

    /// The number of a type that the block declares.
    pub fn number(name: &str) -> Option<usize> {
        name.strip_prefix('#')?.parse().ok()
    }

    fn thing(&mut self, thing: Thing<'a>) -> Type {
        self.things.push(thing);
        Type::Named(format!("#{}", self.things.len() - 1))
    }

    pub fn handle(&mut self, of: Holds<'a>, way: Way) -> Result<Type, Why> {
        let root = self.root_of(of);
        match way {
            Way::In if self.facts.unmade.contains(&root) => return Err(UNMADE),
            Way::Out if self.facts.useless.contains(&root) => return Err(USELESS),
            _ => {}
        }
        if let Some(index) = self.handles.get(&of) {
            return Ok(Type::Named(format!("#{index}")));
        }
        self.handles.insert(of, self.things.len());
        Ok(self.thing(Thing::Handle(of)))
    }

    pub fn root_of(&mut self, of: Holds<'a>) -> Holds<'a> {
        match of {
            Holds::Symbol(symbol) => Holds::Symbol(self.root(symbol)),
            Holds::Own(_) => of,
        }
    }

    /// The class that something is held as: the outermost one that it extends and that some function takes.
    pub fn root(&mut self, symbol: Symbol<'a>) -> Symbol<'a> {
        if let Some(known) = self.roots.get(&symbol) {
            return *known;
        }
        let mut found = symbol;
        for base in self.ancestors(symbol) {
            if self.facts.given.contains(&base) {
                found = base;
            }
        }
        self.roots.insert(symbol, found);
        found
    }

    /// What a class or an interface extends, the nearest first.
    pub fn ancestors(&self, symbol: Symbol<'a>) -> Vec<Symbol<'a>> {
        let mut out = vec![symbol];
        let mut at = 0;
        while at < out.len() && out.len() < 60 {
            for base in self.types.bases(out[at]) {
                if let Head::Named(base, _) = base.head
                    && !out.contains(&base)
                {
                    out.push(base);
                }
            }
            at += 1;
        }
        out.remove(0);
        out
    }

    /// [`Self::root`], for what has been asked for before.
    pub fn known_root(&self, symbol: Symbol<'a>) -> Symbol<'a> {
        self.roots.get(&symbol).copied().unwrap_or(symbol)
    }

    /// The structs of a list that come from the same object, one for each way.
    pub fn pairs(&self, used: &[usize]) -> Vec<(String, (usize, usize))> {
        let mut out = Vec::new();
        for ((key, way), index) in &self.known {
            if *way == Way::In
                && let Ok(there) = index
                && let Some(Ok(back)) = self.known.get(&(key.clone(), Way::Out))
                && used.contains(there)
                && used.contains(back)
            {
                out.push((key.clone(), (*there, *back)));
            }
        }
        out
    }

    pub fn see(&self, ty: &T<'a>) -> Seen<'a> {
        self.types.see(ty)
    }

    /// Finds the type in Mosaic for one of TypeScript.
    pub fn cross(&mut self, seen: &Seen<'a>, at: At<'_>) -> Crosses {
        // `interface Folder { [name: string]: Folder }` has no end.
        if self.depth == 3 * DEEPEST {
            return Err(DEEP);
        }
        self.depth += 1;
        let out = self.cross_now(seen, at);
        self.depth -= 1;
        out
    }

    fn cross_now(&mut self, seen: &Seen<'a>, at: At<'_>) -> Crosses {
        let is_in = at.way == Way::In;
        let only = |text: String, ty: Type| Crossed {
            only: Some(text),
            ..ty.into()
        };
        Ok(match &seen.head {
            Head::Any | Head::Unknown | Head::AnyObject => {
                self.handle(Holds::Own("any"), at.way)?.into()
            }
            Head::Bool => Type::Bool.into(),
            Head::IsBool(is) if is_in => only(is.to_string(), Type::Bool),
            Head::IsBool(_) => Type::Bool.into(),
            Head::Number => number_called(at.name).into(),
            Head::IsNumber(text) if is_in => only(text.clone().into_owned(), Type::Float),
            Head::IsNumber(text) if is_whole(text) => Type::Int(Int::Int32).into(),
            Head::IsNumber(_) => Type::Float.into(),
            Head::BigInt => Type::Int(Int::Int64).into(),
            Head::String => Type::String.into(),
            Head::IsText(text) if is_in => only(quoted(text), Type::String),
            Head::IsText(_) => Type::String.into(),
            Head::Never
            | Head::Void
            | Head::Undefined
            | Head::Null
            | Head::Symbol
            | Head::Value(_) => return Err(MIXED),
            Head::List(of) => {
                let of = self.see(of);
                self.list(&of, at)?
            }
            Head::Tuple(parts) => {
                let mut types = Vec::new();
                let mut hows = Vec::new();
                for (i, part) in parts.iter().enumerate() {
                    let of = self.see(&part.ty);
                    // `[string, ...string[]]` is a list with at least one.
                    if part.is_rest {
                        let Head::List(inner) = &of.head else {
                            return Err(MIXED);
                        };
                        let rest = self.see(inner);
                        let rest = self.list(&rest, at)?;
                        let Type::List(inner) = &rest.ty else {
                            return Err(MIXED);
                        };
                        if types.iter().any(|ty| ty != &**inner) {
                            return Err(MIXED);
                        }
                        return Ok(rest);
                    }
                    let mut inner = self.cross(
                        &of,
                        At {
                            name: part.name,
                            ..at.inside()
                        },
                    )?;
                    if part.is_optional {
                        inner = inner.optional();
                    }
                    hows.push(
                        inner
                            .how
                            .map_or_else(|| format!("$[{i}]"), |how| put(&how, &format!("$[{i}]"))),
                    );
                    types.push(inner.ty);
                }
                if types.len() < 2 {
                    // `[T]` is a list of one.
                    let Some(ty) = types.pop() else {
                        return Err(MIXED);
                    };
                    return Ok(ty.list().into());
                }
                let is_plain = hows
                    .iter()
                    .enumerate()
                    .all(|(i, how)| *how == format!("$[{i}]"));
                Crossed {
                    how: (!is_plain).then(|| format!("[{}]", hows.join(", "))),
                    ..Type::Tuple(types).into()
                }
            }
            Head::Union(all) => self.union(all, seen.name, at)?,
            Head::Object(_) => {
                let object = self.types.object(seen).ok_or(COMPUTED)?;
                self.shape(seen, &object, at)?
            }
            Head::Named(symbol, _) => self.named(*symbol, seen, at)?,
            Head::Own(name, args) => self.own(name, args, at)?,
            Head::Generic(generic, env) => {
                match self.types.default_of(generic, env).map(|ty| self.see(&ty)) {
                    Some(seen)
                        if !matches!(seen.head, Head::Any | Head::Unknown | Head::AnyObject) =>
                    {
                        self.cross(&seen, at)?
                    }
                    // `{}` and the like are any value too.
                    _ if at.is_top => self.handle(Holds::Own("any"), at.way)?.into(),
                    _ => return Err(ANY),
                }
            }
            Head::This => match self.this {
                Some(symbol) => self.handle(Holds::Symbol(symbol), at.way)?.into(),
                None => return Err(MIXED),
            },
            Head::Elsewhere => return Err(ELSEWHERE),
            Head::Computed => return Err(COMPUTED),
        })
    }

    fn list(&mut self, of: &Seen<'a>, at: At<'_>) -> Crosses {
        let name = singular(at.name);
        let inner = self.cross(
            of,
            At {
                name: &name,
                ..at.inside()
            },
        )?;
        Ok(Crossed {
            // `List<uint8>` would be `Bytes`, which is no array there.
            ty: Type::List(Box::new(inner.ty)),
            how: match inner.how {
                Some(how) => Some(adapter(format!(
                    "$.map((it) => {})",
                    body(&put(&how, "it"))
                ))?),
                None => None,
            },
            only: None,
            says: inner
                .says
                .map(|says| says.replace("`$` is ", "Each of `$` is ")),
        })
    }

    fn union(&mut self, all: &[Seen<'a>], name: Option<Symbol<'a>>, at: At<'_>) -> Crosses {
        let is_none =
            |seen: &Seen<'a>| matches!(seen.head, Head::Undefined | Head::Null | Head::Void);
        let can_be_null = all.iter().any(|it| matches!(it.head, Head::Null));
        let can_be_undefined = all
            .iter()
            .any(|it| matches!(it.head, Head::Undefined | Head::Void));
        let is_false = |seen: &&Seen<'a>| matches!(seen.head, Head::IsBool(false));
        let mut parts: Vec<&Seen<'a>> = all.iter().filter(|it| !is_none(it)).collect();
        let has_none = parts.len() < all.len();
        // `Element | false`, where `false` means that there is none.
        let is_false_none =
            at.way == Way::Out && parts.iter().filter(|it| is_false(it)).count() == 1 && {
                parts.len() == 2
                    || parts
                        .iter()
                        .filter(|it| !is_false(it))
                        .all(|it| matches!(it.head, Head::IsText(_) | Head::String))
            };
        if is_false_none {
            parts.retain(|it| !is_false(it));
        }
        let mut out = match parts.as_slice() {
            [] => return Err(MIXED),
            [one] => self.cross(one, at)?,
            _ => self.several(&parts, name, at)?,
        };
        if is_false_none {
            let how = out.how.unwrap_or_else(|| "$".into());
            out.how = Some(format!("$ === false ? undefined : {how}"));
            out.ty = out.ty.optional();
            return Ok(out);
        }
        if has_none {
            let is_only = out.only.take().is_some();
            // `"a" | undefined` can be given or not.
            if is_only && at.way == Way::In {
                out.says = None;
            }
            out = out.optional();
            if at.way == Way::In && can_be_null && !can_be_undefined && out.how.is_none() {
                out.how = Some("$ ?? null".into());
            }
        }
        Ok(out)
    }

    /// At least two types, none of which is empty.
    fn several(&mut self, parts: &[&Seen<'a>], name: Option<Symbol<'a>>, at: At<'_>) -> Crosses {
        let texts: Vec<Cow<'a, str>> = parts
            .iter()
            .filter_map(|it| match &it.head {
                Head::IsText(text) => Some(text.clone()),
                _ => None,
            })
            .collect();
        let numbers: Vec<&str> = parts
            .iter()
            .filter_map(|it| match &it.head {
                Head::IsNumber(text) => Some(&**text),
                _ => None,
            })
            .collect();
        let mut rest: Vec<&&Seen<'a>> = parts
            .iter()
            .filter(|it| {
                !matches!(
                    it.head,
                    Head::IsText(_) | Head::IsNumber(_) | Head::IsBool(_)
                )
            })
            .collect();
        let has_bool = parts.iter().any(|it| matches!(it.head, Head::IsBool(_)));
        let mut found: Vec<Crossed> = Vec::new();
        if !texts.is_empty() {
            let is_open = rest.iter().any(|it| matches!(it.head, Head::String));
            rest.retain(|it| !matches!(it.head, Head::String));
            found.push(self.texts(
                &texts,
                name.filter(|_| rest.is_empty() && !has_bool),
                is_open,
            ));
        }
        if !numbers.is_empty() {
            let is_open = rest.iter().any(|it| matches!(it.head, Head::Number));
            rest.retain(|it| !matches!(it.head, Head::Number));
            found.push(whole(&numbers, is_open));
        }
        if has_bool {
            found.push(Type::Bool.into());
        }
        let mut why = None;
        for part in &rest {
            // `string | string[]`: only one of the two, and the simple one for simple things.
            match self.cross(part, at) {
                Ok(it) => found.push(it),
                Err(it) => _ = why.get_or_insert(it),
            }
        }
        if at.way == Way::Out {
            // Anything can come, so all have to be the same.
            if let Some(why) = why {
                return Err(if why == USELESS { SEVERAL } else { why });
            }
            let first = found.remove(0);
            return if found
                .iter()
                .all(|it| it.ty == first.ty && it.how == first.how)
            {
                Ok(first)
            } else if found.iter().chain([&first]).all(|it| is_number(&it.ty)) {
                Ok(Type::Float.into())
            } else {
                Err(SEVERAL)
            };
        }
        // Each of them is right, so the one that says most.
        let is_simple =
            |ty: &Type| matches!(ty, Type::String | Type::Float | Type::Bool | Type::Int(_));
        let has = |ty: &Type| found.iter().any(|it| it.ty == *ty);
        let is_struct = |ty: &Type| matches!(ty, Type::Named(name) if matches!(Self::number(name).map(|n| &self.things[n]), Some(Thing::Struct(_))));
        // One of many objects, such as the layers of a map: that is written as JSON, as the documentation has it.
        if found.iter().filter(|it| is_struct(&it.ty)).count() > 2 && !has(&Type::String) {
            return Ok(self.handle(Holds::Own("any"), at.way)?.into());
        }
        let is_text = has(&Type::String) && texts.is_empty();
        let points = |it: &Crossed| match &it.ty {
            Type::Named(name) => match Self::number(name).map(|n| &self.things[n]) {
                Some(Thing::Struct(_)) if is_text => 39,
                Some(Thing::Struct(_)) => 60,
                Some(Thing::Enum { .. }) => 55,
                Some(Thing::Handle(Holds::Symbol(_))) => 50,
                Some(Thing::Handle(Holds::Own("Date"))) => 45,
                Some(Thing::Handle(Holds::Own("any"))) => 1,
                _ => 30,
            },
            Type::List(of) if is_simple(of) && has(of) => 20,
            Type::List(of) if matches!(&**of, Type::Named(_)) && has(of) => 61,
            Type::List(_) => 48,
            Type::Tuple(_) => 47,
            Type::Map(..) | Type::Set(_) => 42,
            Type::String => 40,
            Type::Bytes => 38,
            Type::Float | Type::Int(_) => 35,
            Type::Func(..) => 25,
            Type::Bool => 10,
            _ => 5,
        };
        let best = found
            .iter()
            .enumerate()
            .max_by_key(|(i, it)| (points(it), std::cmp::Reverse(*i)));
        let best = best.map(|(i, _)| i);
        best.map(|i| found.swap_remove(i))
            .ok_or(why.unwrap_or(MIXED))
    }

    /// Some texts, or all texts if `is_open`, of which some are known.
    fn texts(
        &mut self,
        texts: &[Cow<'a, str>],
        name: Option<Symbol<'a>>,
        is_open: bool,
    ) -> Crossed {
        if let (Some(symbol), false) = (name, is_open)
            && texts.iter().all(|text| names::is_case(text))
        {
            let cases: Vec<String> = texts.iter().map(|text| text.clone().into_owned()).collect();
            let same = self
                .things
                .iter()
                .position(|it| matches!(it, Thing::Enum { cases: known, .. } if *known == cases));
            return match same {
                Some(index) => Type::Named(format!("#{index}")),
                None => {
                    let docs = self
                        .types
                        .world
                        .decls(symbol)
                        .first()
                        .map_or("", |decl| decl.docs);
                    self.thing(Thing::Enum {
                        name: symbol.name.to_owned(),
                        cases,
                        docs,
                    })
                }
            }
            .into();
        }
        let shown: Vec<String> = texts
            .iter()
            .take(9)
            .map(|text| format!("`{}`", text.replace('`', "'")))
            .collect();
        let is_small = texts.iter().all(|text| text.len() < 40 && !text.is_empty());
        Crossed {
            says: is_small.then(|| match (is_open, texts.len() > 9) {
                (true, _) => format!("`$` can be {}, or something else.", shown.join(", ")),
                (_, true) => format!(
                    "`$` is one of {} texts, such as {}.",
                    texts.len(),
                    shown[..6].join(", ")
                ),
                _ => format!("`$` is {}.", either(&shown)),
            }),
            ..Type::String.into()
        }
    }

    /// An object: a function, a map or a struct.
    fn shape(&mut self, seen: &Seen<'a>, object: &Object<'a>, at: At<'_>) -> Crosses {
        if !object.calls.is_empty() {
            return if at.is_top {
                self.function(&object.calls, at)
            } else {
                Err(FUNCTION)
            };
        }
        if !object.news.is_empty() {
            return Err(MIXED);
        }
        if let (Some((key, value)), true) = (&object.index, object.props.is_empty()) {
            return self.record(&self.see(key), &self.see(value), at);
        }
        if object.is_partial {
            return Err(ELSEWHERE);
        }
        // `{}` is anything but `null`.
        if object.props.is_empty() {
            return Ok(self.handle(Holds::Own("any"), at.way)?.into());
        }
        let symbol = match seen.head {
            Head::Named(symbol, _) => Some(symbol),
            _ => None,
        };
        let has_name = symbol.or(seen.name);
        let name = has_name.map_or_else(|| at.name.to_owned(), |symbol| symbol.name.to_owned());
        let docs = has_name
            .and_then(|symbol| self.types.world.decls(symbol).first().map(|decl| decl.docs))
            .unwrap_or("");
        self.data(key_of(seen, object), &name, docs, symbol, object, at)
    }

    /// An object without known names is a map: `{ [key: string]: T }`.
    fn record(&mut self, key: &Seen<'a>, value: &Seen<'a>, at: At<'_>) -> Crosses {
        let key = match key.head {
            Head::Number => Type::Float,
            _ => Type::String,
        };
        let name = singular(at.name);
        let value = self.cross(
            value,
            At {
                name: &name,
                ..at.inside()
            },
        )?;
        let mut how = match (at.way, &key) {
            (Way::In, _) => "Object.fromEntries($)".to_owned(),
            (Way::Out, Type::String) => "new Map(Object.entries($))".to_owned(),
            // The keys of an object are always texts.
            (Way::Out, _) => {
                "new Map(Object.entries($).map(([key, it]) => [Number(key), it]))".to_owned()
            }
        };
        if let Some(inner) = value.how {
            let inner = body(&put(&inner, "it"));
            how = match at.way {
                Way::In => {
                    format!("Object.fromEntries(Array.from($, ([key, it]) => [key, {inner}]))")
                }
                Way::Out if key == Type::String => {
                    format!("new Map(Object.entries($).map(([key, it]) => [key, {inner}]))")
                }
                Way::Out => {
                    format!("new Map(Object.entries($).map(([key, it]) => [Number(key), {inner}]))")
                }
            };
        }
        Ok(Crossed::how(
            Type::Map(Box::new(key), Box::new(value.ty)),
            adapter(how)?,
        ))
    }

    fn named(&mut self, symbol: Symbol<'a>, seen: &Seen<'a>, at: At<'_>) -> Crosses {
        if let Some(cases) = self.types.cases(symbol) {
            return self.cases(symbol, &cases, at);
        }
        let is_class = self
            .types
            .world
            .decls(symbol)
            .iter()
            .any(|decl| matches!(decl.kind, super::tree::DeclKind::Class(_)));
        let object = self.types.object(seen).ok_or(COMPUTED)?;
        if !is_class && !self.facts.opaque.contains(&symbol) {
            let is_field = |prop: &Prop<'a>| !prop.is_optional && !prop.name.starts_with('_');
            let has_methods = object
                .props
                .iter()
                .filter(|prop| is_field(prop))
                .any(|prop| self.is_function(prop));
            let is_callback = !object.calls.is_empty() && !object.props.iter().any(is_field);
            let is_record =
                object.index.is_some() && object.props.is_empty() && object.calls.is_empty();
            let is_data = !has_methods
                && object.calls.is_empty()
                && object.news.is_empty()
                && !object.props.is_empty();
            if is_callback || is_record || is_data && !object.is_partial {
                match self.shape(seen, &object, at) {
                    // What comes out as a struct and can't go back in is better held.
                    Err(FUNCTION | MIXED | SEVERAL | BROWSER | NAME)
                        if is_data && at.way == Way::In =>
                    {
                        self.opaque.insert(symbol);
                    }
                    other => return other,
                }
            }
            if is_callback {
                return Err(FUNCTION);
            }
        }
        Ok(self.handle(Holds::Symbol(symbol), at.way)?.into())
    }

    pub fn is_function(&self, prop: &Prop<'a>) -> bool {
        match &prop.what {
            What::Method(_) => true,
            What::Value(ty) => {
                let parts = self.types.parts(&self.see(ty));
                parts.iter().any(|it| self.types.is_function(it)) && {
                    // `string | (() => string)` can be a text.
                    parts.iter().all(|it| {
                        self.types.is_function(it)
                            || matches!(it.head, Head::Undefined | Head::Null)
                    })
                }
            }
        }
    }

    /// An enum of TypeScript: what crosses are its values.
    fn cases(
        &mut self,
        symbol: Symbol<'a>,
        cases: &[(Cow<'a, str>, Option<Head<'a>>)],
        at: At<'_>,
    ) -> Crosses {
        let mut texts = Vec::new();
        let mut numbers = Vec::new();
        for (name, value) in cases {
            match value {
                Some(Head::IsText(text)) => texts.push(text.clone()),
                Some(Head::IsNumber(value)) => numbers.push((name, value)),
                _ => return Ok(Type::Float.into()),
            }
        }
        if numbers.is_empty() {
            return Ok(self.texts(&texts, Some(symbol), false));
        }
        if !texts.is_empty() {
            return Err(MIXED);
        }
        let is_all_whole = numbers.iter().all(|(_, value)| is_whole(value));
        let shown: Vec<String> = numbers
            .iter()
            .map(|(name, value)| format!("{value} for `{name}`"))
            .collect();
        Ok(Crossed {
            says: (at.way == Way::In && shown.len() < 10)
                .then(|| format!("`$` is {}.", either(&shown))),
            ..if is_all_whole {
                Type::Int(Int::Int32)
            } else {
                Type::Float
            }
            .into()
        })
    }

    /// A struct for an object, which is made once for each way.
    fn data(
        &mut self,
        key: String,
        name: &str,
        docs: &'a str,
        symbol: Option<Symbol<'a>>,
        object: &Object<'a>,
        at: At<'_>,
    ) -> Crosses {
        let id = (key, at.way);
        if self.facts.failed.contains(&id) {
            return Err(MIXED);
        }
        let index = match self.known.get(&id) {
            Some(Ok(index)) => *index,
            Some(Err(why)) => return Err(why),
            None => {
                if self.making.len() == DEEPEST {
                    return Err(DEEP);
                }
                let index = self.things.len();
                // A field can have the type of the struct itself, so it is there from the start.
                self.things.push(Thing::Struct(Data {
                    name: names::upper_camel(name),
                    docs,
                    symbol,
                    ..Data::default()
                }));
                self.known.insert(id.clone(), Ok(index));
                self.making.push((id.0.clone(), index));
                let made = self.fields(index, name, object, at.way, &id.0);
                self.making.pop();
                if let Err(why) = made {
                    self.known.insert(id.clone(), Err(why));
                    self.failed.insert(id);
                    return Err(why);
                }
                index
            }
        };
        let Thing::Struct(data) = &self.things[index] else {
            return Err(MIXED);
        };
        let fixes: Vec<String> = data
            .fixes
            .iter()
            .map(|(name, how)| format!("{}: {how}", field_name(name)))
            .collect();
        // `{ async: true }` is all that it can be.
        if data.fields.is_empty() && data.functions.is_empty() {
            return match at.way {
                Way::In if !fixes.is_empty() => Ok(Crossed {
                    only: Some(format!("{{ {} }}", fixes.join(", "))),
                    ..Type::Void.into()
                }),
                _ => Err(MIXED),
            };
        }
        // A function in it can only be a parameter next to it.
        if !at.is_top && (data.fields.is_empty() || data.functions.iter().any(|it| !it.is_optional))
        {
            return Err(FUNCTION);
        }
        let how = (!fixes.is_empty()).then(|| format!("{{ ...$, {} }}", fixes.join(", ")));
        Ok(Crossed {
            how: how.map(adapter).transpose()?,
            ..Type::Named(format!("#{index}")).into()
        })
    }

    fn fields(
        &mut self,
        index: usize,
        name: &str,
        object: &Object<'a>,
        way: Way,
        key: &str,
    ) -> Result<(), Why> {
        let is_both = self.facts.both.contains(key);
        for prop in &object.props {
            let comment = Comment::new(prop.docs);
            let is_needed = way == Way::In && !prop.is_optional;
            if prop.name.starts_with('_') && !is_needed || comment.is_hidden() {
                continue;
            }
            let full = format!("{name}.{}", prop.name);
            let result = if comment.is_deprecated() && !is_needed {
                Err(DEPRECATED)
            } else {
                self.field(index, name, prop, way, is_both, &comment)
            };
            let Err(why) = result else { continue };
            if is_needed {
                return Err(why);
            }
            // Something that nothing takes isn't missed.
            if let Thing::Struct(data) = &mut self.things[index]
                && why != USELESS
            {
                data.left_out.push(LeftOut {
                    name: full,
                    reason: why.into(),
                });
            }
        }
        let Thing::Struct(data) = &self.things[index] else {
            return Ok(());
        };
        let is_empty = data.fields.is_empty() && data.functions.is_empty() && data.fixes.is_empty();
        if is_empty {
            return Err(data.left_out.first().map_or(MIXED, |it| {
                [COMPUTED, ELSEWHERE, SEVERAL, BROWSER, FUNCTION, ANY, NAME]
                    .into_iter()
                    .find(|why| *why == it.reason)
                    .unwrap_or(MIXED)
            }));
        }
        Ok(())
    }

    fn field(
        &mut self,
        index: usize,
        name: &str,
        prop: &Prop<'a>,
        way: Way,
        is_both: bool,
        comment: &Comment,
    ) -> Result<(), Why> {
        let inner_name = format!(
            "{}{}",
            names::upper_camel(name),
            names::upper_camel(&prop.name)
        );
        if self.is_function(prop) {
            if way == Way::Out {
                return Err(FUNCTION);
            }
            let seen = self.types.prop_type(prop);
            let mut crossed = self.cross(&seen, At::top(Way::In, &inner_name))?;
            if let Type::Optional(inner) = crossed.ty {
                crossed.ty = *inner;
            }
            if let Thing::Struct(data) = &mut self.things[index] {
                data.functions.push(Lifted {
                    name: prop.name.clone().into_owned(),
                    crossed,
                    is_optional: prop.is_optional,
                });
            }
            return Ok(());
        }
        let What::Value(ty) = &prop.what else {
            return Err(FUNCTION);
        };
        let seen = self.see(ty);
        // The name says whether a number is a count, but a type inside gets a longer one.
        let is_simple = matches!(seen.head, Head::Number | Head::Union(_));
        let at = At {
            way,
            name: if is_simple { &prop.name } else { &inner_name },
            is_top: false,
        };
        let at = if matches!(seen.head, Head::Union(_))
            && !self
                .types
                .parts(&seen)
                .iter()
                .any(|it| matches!(it.head, Head::Number))
        {
            At {
                name: &inner_name,
                ..at
            }
        } else {
            at
        };
        let before = self.making.len();
        let mut crossed = self.cross(&seen, at)?;
        debug_assert_eq!(before, self.making.len(), "each struct that is begun ends");
        if is_both && crossed.only.is_none() {
            let other = At {
                way: if way == Way::In { Way::Out } else { Way::In },
                ..at
            };
            let other = self.cross(&seen, other)?;
            if !self.is_same(&other.ty, &crossed.ty) {
                return Err(SEVERAL);
            }
        }
        // What always is the same says nothing: `type: "circle"`.
        if way == Way::Out
            && matches!(
                seen.head,
                Head::IsText(_) | Head::IsBool(_) | Head::IsNumber(_)
            )
        {
            return Ok(());
        }
        // A value that can only be one is put in, if it has to be there.
        if let Some(only) = crossed.only.take() {
            if prop.is_optional {
                if crossed.ty == Type::Void {
                    return Err(MIXED);
                }
            } else {
                if let Thing::Struct(data) = &mut self.things[index] {
                    data.fixes.push((prop.name.clone(), only));
                }
                return Ok(());
            }
        }
        if !names::is_usable(&prop.name) {
            return Err(NAME);
        }
        // A struct that holds itself would have no end, unless there is a list or `none` in between. And what comes from
        // JavaScript can really go in a circle, if it isn't a tree with lists.
        let is_circle = self
            .making
            .iter()
            .any(|(_, outer)| holds(&crossed.ty, *outer, way == Way::Out));
        if is_circle && (way == Way::Out || !prop.is_optional) {
            if let (
                Way::Out,
                Thing::Struct(Data {
                    symbol: Some(symbol),
                    ..
                }),
            ) = (way, &self.things[index])
            {
                self.opaque.insert(*symbol);
            }
            return Err(MIXED);
        }
        if prop.is_optional {
            crossed = crossed.optional();
        }
        let mut docs = comment.text(self.docs);
        if let (Some(says), true) = (&crossed.says, self.docs != Docs::None) {
            let says = says.replace('$', &prop.name);
            // Only if nobody has said it already.
            if !docs.contains('`') && !docs.contains('\'') {
                docs = if docs.is_empty() {
                    says
                } else {
                    format!("{docs}\n\n{says}")
                };
            }
        }
        let field = Field {
            name: prop.name.clone().into_owned(),
            can_leave_out: matches!(crossed.ty, Type::Optional(_)) && prop.is_optional,
            ty: crossed.ty,
            docs,
        };
        let Thing::Struct(data) = &mut self.things[index] else {
            return Ok(());
        };
        data.fields.push(field);
        if let Some(how) = crossed.how {
            data.fixes
                .push((prop.name.clone(), put(&how, &format!("$.{}", prop.name))));
        }
        Ok(())
    }

    /// Whether two types are the same, where structs count as the same if they come from the same type.
    fn is_same(&self, a: &Type, b: &Type) -> bool {
        match (a, b) {
            (Type::Named(x), Type::Named(y)) if x != y => {
                let of = |name: &str| Self::number(name).map(|n| &self.things[n]);
                match (of(x), of(y)) {
                    (Some(Thing::Struct(x)), Some(Thing::Struct(y))) => {
                        x.name == y.name && x.fields.len() == y.fields.len()
                    }
                    _ => false,
                }
            }
            (Type::List(a), Type::List(b))
            | (Type::Optional(a), Type::Optional(b))
            | (Type::Set(a), Type::Set(b)) => self.is_same(a, b),
            (Type::Tuple(a), Type::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(a, b)| self.is_same(a, b))
            }
            _ => a == b,
        }
    }

    /// A function that the program gives, or gets as a result.
    pub fn function(&mut self, forms: &[Form<'a>], at: At<'_>) -> Crosses {
        let mut why = MIXED;
        for form in forms.iter().take(4) {
            let result = match at.way {
                Way::In => self.callback(form, at.name),
                Way::Out => self.given_function(form, at.name),
            };
            match result {
                Ok(it) => return Ok(it),
                Err(it) => why = it,
            }
        }
        Err(why)
    }

    /// A function of the program that JavaScript calls.
    fn callback(&mut self, form: &Form<'a>, name: &str) -> Crosses {
        let mut params = Vec::new();
        // What the function there gets, and what it gives to the one of the program.
        let (mut heads, mut args) = (Vec::new(), Vec::new());
        let mut is_plain = true;
        for (i, param) in form.sig.params.iter().enumerate() {
            if param.is_rest {
                break;
            }
            let label = if param.name.is_empty() {
                format!("arg{}", i + 1)
            } else {
                param.name.trim_matches('_').to_owned()
            };
            let seen = param
                .ty
                .as_ref()
                .map_or(Head::Any.into(), |ty| self.see(&form.ty(ty)));
            let inner_name = if matches!(seen.head, Head::Number) {
                label.clone()
            } else {
                format!("{name}{}", names::upper_camel(&label))
            };
            // The third one of `map` and its like is the array itself, which whoever calls it has already.
            let is_whole = i == 2 && matches!(seen.head, Head::List(_));
            let crossed = if is_whole {
                Err(USELESS)
            } else {
                self.cross(&seen, At::top(Way::Out, &inner_name).inside())
            };
            let head = format!(
                "{}{}",
                names::snake(&label),
                if heads.contains(&names::snake(&label)) {
                    "2"
                } else {
                    ""
                }
            );
            let head = if is_js_word(&head) {
                format!("{head}_")
            } else {
                head
            };
            heads.push(head.clone());
            let is_event = matches!(&seen.head, Head::Own(name, _) if name.ends_with("Event"));
            let is_missed = matches!(crossed, Err(why) if why != USELESS) && !is_event;
            // Later ones say more about the first.
            if i == 0 && is_missed && !param.is_optional {
                return Err(crossed.err().unwrap_or(MIXED));
            }
            let Ok(mut crossed) = crossed else {
                is_plain = false;
                args.push(None);
                continue;
            };
            if param.is_optional {
                crossed = crossed.optional();
            }
            is_plain &= crossed.how.is_none();
            args.push(Some(
                crossed
                    .how
                    .map_or_else(|| head.clone(), |how| put(&how, &head)),
            ));
            params.push(crossed.ty);
        }
        // What is left out at the end doesn't have to be named.
        while matches!(args.last(), Some(None)) {
            args.pop();
            heads.pop();
        }
        is_plain |= args
            .iter()
            .zip(&heads)
            .all(|(arg, head)| arg.as_ref() == Some(head));
        let (result, back) = self.callback_result(form, name)?;
        let how = (!is_plain || back.is_some()).then(|| {
            let args: Vec<String> = args.into_iter().flatten().collect();
            let call = format!("$({})", args.join(", "));
            let call = back.map_or(call.clone(), |back| put(&back, &call));
            format!("(({}) => {call})", heads.join(", "))
        });
        Ok(Crossed {
            how: how.map(adapter).transpose()?,
            ..Type::Func(params, Box::new(result)).into()
        })
    }

    fn callback_result(
        &mut self,
        form: &Form<'a>,
        name: &str,
    ) -> Result<(Type, Option<String>), Why> {
        let Some(ty) = &form.sig.result else {
            return Ok((Type::Void, None));
        };
        let seen = self.see(&form.ty(ty));
        let parts = self.types.parts(&seen);
        let is_nothing = |it: &Seen<'a>| {
            matches!(
                it.head,
                Head::Void | Head::Any | Head::Unknown | Head::Undefined | Head::Never | Head::This
            )
        };
        let is_later = |it: &Seen<'a>| matches!(it.head, Head::Own("Promise" | "PromiseLike", _));
        if parts.iter().any(|it| matches!(it.head, Head::Void)) || parts.iter().all(is_nothing) {
            return Ok((Type::Void, None));
        }
        let now: Vec<Seen<'a>> = parts.iter().filter(|it| !is_later(it)).cloned().collect();
        if now.is_empty() {
            let inner = self.types.awaited(&seen.into());
            let is_nothing = self.types.parts(&inner).iter().any(is_nothing);
            return if is_nothing {
                Ok((Type::Void, None))
            } else {
                Err(LATER)
            };
        }
        let seen = if now.len() == 1 {
            now[0].clone()
        } else {
            Head::Union(now).into()
        };
        let name = format!("{name}Result");
        let crossed = self.cross(&seen, At::top(Way::In, &name).inside())?;
        Ok(match crossed.only {
            Some(only) if crossed.ty == Type::Void => (Type::Void, Some(format!("($, {only})"))),
            _ => (crossed.ty, crossed.how),
        })
    }

    /// A function that the program gets. It is called as it is, so everything in it has to go without an adapter.
    fn given_function(&mut self, form: &Form<'a>, name: &str) -> Crosses {
        let mut params = Vec::new();
        for param in &form.sig.params {
            if param.is_rest {
                break;
            }
            // A function in a variable has no defaults, so everybody would have to write `none`.
            if param.is_optional {
                break;
            }
            let seen = param
                .ty
                .as_ref()
                .map_or(Head::Any.into(), |ty| self.see(&form.ty(ty)));
            let inner = format!("{name}{}", names::upper_camel(param.name));
            let it = self.cross(&seen, At::top(Way::In, &inner).inside())?;
            if it.how.is_some() || it.only.is_some() {
                return Err(FUNCTION);
            }
            params.push(it.ty);
        }
        let result = match &form.sig.result {
            None => Type::Void,
            Some(ty) => {
                let seen = self.see(&form.ty(ty));
                if matches!(seen.head, Head::Void | Head::Undefined | Head::Never) {
                    Type::Void
                } else {
                    let name = format!("{name}Result");
                    let it = self.cross(&seen, At::top(Way::Out, &name).inside())?;
                    if it.how.is_some() {
                        return Err(FUNCTION);
                    }
                    it.ty
                }
            }
        };
        Ok(Type::Func(params, Box::new(result)).into())
    }

    /// A type that JavaScript or the browser has.
    fn own(&mut self, name: &str, args: &[T<'a>], at: At<'_>) -> Crosses {
        let is_in = at.way == Way::In;
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Head::Any.into());
        let array = |ty: Type| {
            let how = if is_in {
                format!("new {name}($)")
            } else {
                "Array.from($)".into()
            };
            Ok(Crossed::how(Type::List(Box::new(ty)), how))
        };
        Ok(match name {
            "Date" => self.handle(Holds::Own("Date"), at.way)?.into(),
            "Blob" | "File" => self.handle(Holds::Own("Blob"), at.way)?.into(),
            "PropertyKey" => Type::String.into(),
            "IDBValidKey" if is_in => Type::String.into(),
            "RegExp" if is_in => Crossed {
                says: Some("`$` is a regular expression.".into()),
                ..Crossed::how(Type::String, "new RegExp($)")
            },
            "RegExp" => Crossed::how(Type::String, "$.source"),
            "Error" | "TypeError" | "RangeError" | "SyntaxError" | "DOMException" => Crossed::how(
                Type::String,
                if is_in { "new Error($)" } else { "$.message" },
            ),
            "URL" => Crossed::how(Type::String, if is_in { "new URL($)" } else { "$.href" }),
            "URLSearchParams" => Crossed::how(
                Type::String,
                if is_in {
                    "new URLSearchParams($)"
                } else {
                    "$.toString()"
                },
            ),
            "Uint8Array" | "Buffer" => Type::Bytes.into(),
            "BufferSource" | "ArrayBufferView" | "NodeJS.ArrayBufferView" if is_in => {
                Type::Bytes.into()
            }
            "ArrayBuffer" | "ArrayBufferLike" => Crossed::how(
                Type::Bytes,
                if is_in {
                    "Uint8Array.from($).buffer"
                } else {
                    "new Uint8Array($)"
                },
            ),
            "Uint8ClampedArray" => Crossed::how(
                Type::Bytes,
                if is_in {
                    "Uint8ClampedArray.from($)"
                } else {
                    "Uint8Array.from($)"
                },
            ),
            "Int8Array" => return array(Type::Int(Int::Int8)),
            "Int16Array" => return array(Type::Int(Int::Int16)),
            "Uint16Array" => return array(Type::Int(Int::Uint16)),
            "Int32Array" => return array(Type::Int(Int::Int32)),
            "Uint32Array" => return array(Type::Int(Int::Uint32)),
            "Float32Array" | "Float64Array" => return array(Type::Float),
            "Map" | "ReadonlyMap" | "Set" | "ReadonlySet" => {
                let (key, value) = (self.see(&arg(0)), self.see(&arg(1)));
                let key = self.cross(&key, at.inside())?;
                let is_key = match &key.ty {
                    Type::Named(name) => {
                        matches!(
                            Self::number(name).map(|n| &self.things[n]),
                            Some(Thing::Enum { .. })
                        )
                    }
                    ty => matches!(ty, Type::Bool | Type::Int(_) | Type::Float | Type::String),
                };
                if !is_key || key.how.is_some() {
                    return Err(MIXED);
                }
                if name.ends_with("Set") {
                    return Ok(Type::Set(Box::new(key.ty)).into());
                }
                let value = self.cross(&value, at.inside())?;
                if value.how.is_some() {
                    return Err(MIXED);
                }
                Type::Map(Box::new(key.ty), Box::new(value.ty)).into()
            }
            "Iterable" | "IterableIterator" | "ArrayLike" | "Generator" | "ArrayIterator"
            | "SetIterator" | "MapIterator" | "IteratorObject" => {
                if is_in && !matches!(name, "Iterable" | "ArrayLike") {
                    return Err(MIXED);
                }
                let of = self.see(&arg(0));
                let mut list = self.list(&of, at)?;
                if !is_in {
                    let how = list.how.unwrap_or_else(|| "$".into());
                    list.how = Some(put(&how, "Array.from($)"));
                }
                list
            }
            "Promise" | "PromiseLike" => return Err(LATER),
            "Function" => return Err(FUNCTION),
            _ if name == "Element"
                || name == "Node"
                || name == "EventTarget"
                || name == "ParentNode" =>
            {
                self.handle(Holds::Own("Element"), at.way)?.into()
            }
            _ if name.ends_with("Element")
                && (name.starts_with("HTML") || name.starts_with("SVG")) =>
            {
                self.handle(Holds::Own("Element"), at.way)?.into()
            }
            _ if name.ends_with("Event") => self.handle(Holds::Own("Event"), at.way)?.into(),
            _ => return Err(BROWSER),
        })
    }
}

/// What makes an object the same as another one: where it is declared, and the types that it was given.
fn key_of(seen: &Seen<'_>, object: &Object<'_>) -> String {
    let mut out = String::new();
    match &seen.head {
        Head::Named(symbol, args) => {
            _ = write!(out, "{}:{}", symbol.scope, symbol.name);
            for arg in args {
                add_key(arg, &mut out, 0);
            }
        }
        _ => {
            for prop in &object.props {
                let at = std::ptr::from_ref::<str>(prop.docs).cast::<u8>() as usize;
                _ = write!(
                    out,
                    "{}{}{at:x},",
                    prop.name,
                    if prop.is_optional { "?" } else { "" }
                );
                if let What::Value(ty) = &prop.what {
                    add_key(ty, &mut out, 0);
                }
            }
            if let Some(symbol) = seen.name {
                _ = write!(out, "{}:{}", symbol.scope, symbol.name);
            }
        }
    }
    out
}

fn add_key(ty: &T<'_>, out: &mut String, depth: u32) {
    match ty {
        T::Written(ty, _) => _ = write!(out, "<{:x}", std::ptr::from_ref(*ty) as usize),
        T::Seen(seen) => {
            out.push('<');
            match &seen.head {
                Head::Named(symbol, args) => {
                    _ = write!(out, "{}:{}", symbol.scope, symbol.name);
                    if depth < 4 {
                        args.iter().for_each(|arg| add_key(arg, out, depth + 1));
                    }
                }
                Head::IsText(text) | Head::IsNumber(text) => out.push_str(text),
                Head::Union(all) if depth < 4 => {
                    all.iter()
                        .for_each(|it| add_key(&it.clone().into(), out, depth + 1));
                }
                Head::Object(super::types::Fields::Made(object)) => {
                    _ = write!(
                        out,
                        "{:x}",
                        std::rc::Rc::as_ptr(object).cast::<u8>() as usize
                    );
                }
                head => _ = write!(out, "{:?}", std::mem::discriminant(head)),
            }
        }
    }
    out.push('>');
}

/// Whether a type has a struct in it. With `in_lists` not those in lists.
fn holds(ty: &Type, index: usize, through_none: bool) -> bool {
    match ty {
        Type::Named(name) => name
            .strip_prefix('#')
            .is_some_and(|it| it.parse() == Ok(index)),
        Type::Optional(of) if through_none => holds(of, index, through_none),
        Type::Tuple(all) => all.iter().any(|it| holds(it, index, through_none)),
        _ => false,
    }
}

/// A number whose name says that it is a whole one.
fn number_called(name: &str) -> Type {
    let name = name.rsplit('.').next().unwrap_or(name);
    let is_count = ["count", "Count", "index", "Index"]
        .iter()
        .any(|end| name.ends_with(end))
        || name == "length";
    if is_count {
        Type::Int(Int::Int32)
    } else {
        Type::Float
    }
}

fn is_whole(text: &str) -> bool {
    text.parse::<i32>().is_ok()
}

const fn is_number(ty: &Type) -> bool {
    matches!(ty, Type::Int(Int::Int32) | Type::Float)
}

/// `0 | 1 | 2`, or any number if `is_open`.
fn whole(numbers: &[&str], is_open: bool) -> Crossed {
    let is_all_whole = !is_open && numbers.iter().all(|text| is_whole(text));
    let shown: Vec<String> = numbers.iter().map(|text| (*text).to_owned()).collect();
    Crossed {
        says: (!is_open && shown.len() < 13).then(|| format!("`$` is {}.", either(&shown))),
        ..if is_all_whole {
            Type::Int(Int::Int32)
        } else {
            Type::Float
        }
        .into()
    }
}

/// `a, b or c`
fn either(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

/// `point` for `points`.
fn singular(name: &str) -> String {
    match name.strip_suffix("ies") {
        Some(rest) if rest.len() > 1 => format!("{rest}y"),
        _ => match name.strip_suffix('s') {
            Some(rest) if rest.len() > 2 && !rest.ends_with(['s', 'u', 'i']) => rest.to_owned(),
            _ => name.to_owned(),
        },
    }
}

/// Puts an expression where an adapter has `$`.
pub(super) fn put(how: &str, value: &str) -> String {
    how.replace('$', value)
}

/// The body of an arrow function: an object needs parentheses.
pub(super) fn body(text: &str) -> String {
    if text.starts_with('{') {
        format!("({text})")
    } else {
        text.to_owned()
    }
}

fn adapter(how: String) -> Result<String, Why> {
    if how.len() > LONGEST {
        Err(DEEP)
    } else {
        Ok(how)
    }
}

/// A text in JavaScript.
pub(super) fn quoted(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        match c {
            '\'' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '$') => {
                _ = write!(out, "\\u{{{:x}}}", u32::from(c))
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// A name in an object: `a`, or `'a-b'`.
pub(super) fn field_name(name: &str) -> String {
    if is_js_name(name) {
        name.to_owned()
    } else {
        quoted(name)
    }
}

/// `.a`, or `['a-b']`.
pub(super) fn access(name: &str) -> String {
    if is_js_name(name) {
        format!(".{name}")
    } else {
        format!("[{}]", quoted(name))
    }
}

fn is_js_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

/// Whether a parameter can't have this name in JavaScript.
pub(super) fn is_js_word(name: &str) -> bool {
    const WORDS: &[&str] = &[
        "arguments",
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "debugger",
        "default",
        "delete",
        "do",
        "else",
        "enum",
        "eval",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "function",
        "if",
        "implements",
        "import",
        "in",
        "instanceof",
        "interface",
        "let",
        "module",
        "new",
        "null",
        "package",
        "private",
        "protected",
        "public",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "undefined",
        "var",
        "void",
        "while",
        "with",
        "yield",
    ];
    WORDS.contains(&name)
}
