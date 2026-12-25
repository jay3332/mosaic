//! From a type of TypeScript to one of Mosaic, by the table of chapter 18, and how a value gets from one to the other
//! where the table alone isn't enough.
//!
//! Types that the block has to declare are numbers in a list here, `#7` in a [`Type`], because only some of what is
//! tried is taken in the end, and names are given last.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;

use super::comment::Comment;
use super::tree::DeclKind;
use super::tree::Ty;
use super::types::{Form, Head, Object, Prop, Seen, T, Types, What};
use super::world::Symbol;
use crate::docs::Docs;
use crate::model::{Field, Int, LeftOut, Type};
use crate::names;

/// Why something can't be declared, as the title of a list of names.
pub(super) type Why = &'static str;

pub(super) const COMPUTED: Why = "has a type that TypeScript computes, which this tool can't";
pub(super) const ELSEWHERE: Why =
    "has a type that isn't found, such as one of a package that isn't installed";
pub(super) const SEVERAL: Why = "takes or gives one of several types";
pub(super) const EMPTY: Why = "has only options that can't be given here";
pub(super) const MIXED: Why = "takes or gives a value that Mosaic has no type for";
pub(super) const BROWSER: Why = "takes or gives an object of the browser or of Node";
pub(super) const FUNCTION: Why = "takes or gives functions inside of something else";
pub(super) const LATER: Why = "takes a function whose result comes later";
pub(super) const KEPT: Why =
    "keeps a function that gives a result, which can only be called during the call it is given to";
pub(super) const ANY: Why = "works with values of any type";
pub(super) const NAME: Why = "has a name that can't be written in Mosaic";
pub(super) const UNMADE: Why = "needs something that nothing here gives";
pub(super) const USELESS: Why = "gives something that nothing here takes";
pub(super) const INTERNAL: Why = "has a type that the package keeps for itself";
pub(super) const KIND: Why = "is a class that functions of the package make";
pub(super) const HOOK: Why = "is a function that the package calls itself";
pub(super) const NOWHERE: Why = "is in the declarations, and not in the code of the package";
pub(super) const EVENT: Why = "is an event, which only the package makes";
pub(super) const DEPRECATED: Why = "is deprecated";
pub(super) const DEEP: Why = "has a type with too many levels";
pub(super) const LESS: Why =
    "gives options that can only be given here, because some of their fields can't be read";
pub(super) const LONG: Why = "needs so many changes to its values that nobody would read them";

/// How many functions of an object become parameters of their own.
pub(super) const LIFTED: usize = 8;

/// How long an adapter can be. What needs more is no declaration that somebody would write.
const LONGEST: usize = 600;

/// How long the adapters of all fields of a struct can be. One inside of another gets less, so that both can be read.
const LONG_FIELDS: usize = 400;

/// How many levels a type can have.
const DEEPEST: usize = 14;

/// Whether a property is written as a function that can be missing, which mostly the package calls: `install?(chart: Chart)`.
pub(super) fn is_hook(prop: &Prop<'_>) -> bool {
    let is_function = match &prop.what {
        What::Method(_) => true,
        What::Value(ty) => matches!(ty, T::Written(Ty::Func(..), _)),
    };
    prop.is_optional && is_function
}

/// Whether an object is mostly hooks, as a plugin is.
pub(super) fn has_hooks(object: &Object<'_>) -> bool {
    let hooks = object.props.iter().filter(|prop| is_hook(prop)).count();
    hooks > LIFTED && hooks > 2 * (object.props.len() - hooks)
}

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
    /// A name by where it stands, for another one of the same name.
    pub place: String,
    pub docs: &'a str,
    pub fields: Vec<Field>,
    pub left_out: Vec<LeftOut>,
    /// Fields that need an adapter, or have only one value.
    pub fixes: Vec<(Cow<'a, str>, String)>,
    /// Functions, which can't be in a struct. A function that takes the struct takes them too.
    pub functions: Vec<Lifted>,
    /// The interface, if it is one.
    pub symbol: Option<Symbol<'a>>,
    /// The interface or the alias that has its name.
    pub origin: Option<Symbol<'a>>,
    /// Whether another one says more, for the same thing on its way to JavaScript.
    pub is_second: bool,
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
            // An empty text and 0 are there too.
            let can_be_empty = matches!(
                self.ty,
                Type::String | Type::Float | Type::Int(_) | Type::Bool
            );
            self.how = self.how.map(|how| match can_be_empty {
                true => format!("$ == null ? undefined : {how}"),
                false => format!("$ && {how}"),
            });
        }
        self.ty = self.ty.optional();
        self
    }

    /// The same for an object that is made in any case, so that nobody has to give it.
    pub fn always(mut self) -> Self {
        self.how = self.how.map(|how| how.replace("$.", "$?."));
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
    /// What functions give, rather than constants.
    pub made: BTreeSet<Symbol<'a>>,
    /// What functions of the package itself give, whether it has a name for others or not.
    pub direct: BTreeSet<Symbol<'a>>,
    /// Interfaces that can't be structs.
    pub opaque: BTreeSet<Symbol<'a>>,
    /// Interfaces that can't be structs, but that JSON can say, and unions that are parts of themselves.
    pub json: BTreeSet<Symbol<'a>>,
    /// Structs that go both ways.
    pub both: BTreeSet<String>,
    /// Structs that can say more when they are given to JavaScript, and are another type when it gives them.
    pub apart: BTreeSet<String>,
    /// Those that nothing gives, and those that nothing takes.
    pub unmade: BTreeSet<Holds<'a>>,
    pub useless: BTreeSet<Holds<'a>>,
    /// What is given in place of something that nothing gives: `ZodType` for `{ _zod: Internals }`, which only it has.
    pub stands: BTreeMap<Symbol<'a>, Symbol<'a>>,
    /// Classes that nothing gives as such, with what they come as: `map.getSource("a")` is a `Source`, and really a
    /// `GeoJSONSource`.
    pub through: BTreeMap<Symbol<'a>, Symbol<'a>>,
    /// How many values there are of each type that can be called with `new`.
    pub makers: BTreeMap<Symbol<'a>, usize>,
    /// Those that are only ever parts of something else, such as `map.scrollZoom`.
    pub parts: BTreeSet<Holds<'a>>,
    /// Structs that turned out to be impossible while something already counted on them.
    pub failed: BTreeMap<(String, Way), Why>,
}

/// What becomes of a result that the declarations call `any` or `unknown`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Asked {
    /// Nobody looks at it: `on("load", (event) => unknown)`.
    Nothing,
    /// Whether it is something: `every(list, (it) => unknown): boolean`.
    Whether,
    /// It is in what the function gives: `memoize(() => any)`.
    Value,
}

pub(super) struct Crossing<'a, 'w, 'o> {
    /// Structs with a field as JSON, which can't be the same when JavaScript gives one.
    pub rich: BTreeSet<usize>,
    pub types: &'o Types<'a, 'w>,
    pub facts: &'o Facts<'a>,
    pub docs: Docs,
    pub things: Vec<Thing<'a>>,
    handles: HashMap<Holds<'a>, usize>,
    /// Structs by what they are and which way they go. `None` while one is being made.
    known: HashMap<(String, Way), Result<usize, Why>>,
    /// The structs that are being made, from the outside to the inside.
    making: Vec<(String, usize)>,
    /// The names of unions and lists that are being looked into, with the number of structs around them.
    aliases: Vec<(Symbol<'a>, usize)>,
    /// How many types are looked into right now.
    depth: usize,
    /// What `this` is.
    pub this: Option<Symbol<'a>>,
    /// What is made right now, which is mostly not made of another one of the same kind.
    pub result: Option<Symbol<'a>>,
    /// New facts.
    pub opaque: BTreeSet<Symbol<'a>>,
    pub json: BTreeSet<Symbol<'a>>,
    pub failed: BTreeMap<(String, Way), Why>,
    /// The classes that the package exports, by their names.
    pub exported: HashMap<&'a str, Symbol<'a>>,
    /// Classes that are only in the declarations. For whoever gets one, it is an object with fields.
    pub absent: HashSet<Symbol<'a>>,
    /// Enums with numbers that the package has as constants.
    pub enums: HashSet<Symbol<'a>>,
    /// Whether what is looked at now is a constant, whose values say something: `{ readonly Low: 1 }`.
    pub is_constant: bool,
    /// Whether what is looked at now is what a function gives.
    pub is_result: bool,
    /// All that the package has a name for, with what it extends. `None` if it only has names for one thing or two.
    pub public: Option<HashSet<Symbol<'a>>>,
    /// What the function that is looked at now does with the results of functions it is given, if nothing is said.
    pub asked: Asked,
    /// Whether what is looked at now belongs to a function of the package itself.
    pub is_direct: bool,
    pub direct: BTreeSet<Symbol<'a>>,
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
            aliases: Vec::new(),
            depth: 0,
            this: None,
            result: None,
            opaque: BTreeSet::new(),
            json: BTreeSet::new(),
            exported: HashMap::new(),
            absent: HashSet::new(),
            enums: HashSet::new(),
            is_constant: false,
            is_result: false,
            public: None,
            asked: Asked::Nothing,
            is_direct: false,
            direct: BTreeSet::new(),
            failed: BTreeMap::new(),
            rich: BTreeSet::new(),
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

    pub fn is_class(&self, symbol: Symbol<'a>) -> bool {
        let is_class =
            |decl: &&super::tree::Decl<'a>| matches!(decl.kind, super::tree::DeclKind::Class(_));
        !self.absent.contains(&symbol) && self.types.world.decls(symbol).iter().any(is_class)
    }

    /// Some packages declare a class once for others and once more for themselves: `Chart` of chart.js.
    pub fn known_class(&self, symbol: Symbol<'a>) -> Symbol<'a> {
        match self.exported.get(symbol.name) {
            Some(known) if *known != symbol && self.is_class(symbol) && self.is_class(*known) => {
                *known
            }
            // `class Point implements IPoint`
            _ => {
                let name = symbol.name.strip_prefix('I').unwrap_or("");
                let is_made = |known: Symbol<'a>| {
                    let bases = self.types.bases(known);
                    let mut bases = bases.iter();
                    self.is_class(known)
                        && bases.any(|it| matches!(it.head, Head::Named(base, _) if base == symbol))
                };
                let known = self.exported.get(name).copied();
                known.filter(|known| is_made(*known)).unwrap_or(symbol)
            }
        }
    }

    pub fn handle(&mut self, of: Holds<'a>, way: Way) -> Result<Type, Why> {
        let of = match of {
            Holds::Symbol(symbol) => Holds::Symbol(self.known_class(symbol)),
            of @ Holds::Own(_) => of,
        };
        let of = match of {
            Holds::Symbol(symbol) if way == Way::In => {
                Holds::Symbol(self.facts.stands.get(&symbol).copied().unwrap_or(symbol))
            }
            of => of,
        };
        if let (Holds::Symbol(symbol), Some(public)) = (of, &self.public)
            && !public.contains(&symbol)
            && !self.facts.direct.contains(&symbol)
        {
            // `Map.painter: Painter` is there, but nobody says anything about it.
            if !self.is_direct || way == Way::In {
                return Err(INTERNAL);
            }
            self.direct.insert(symbol);
        }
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
        let symbol = self.known_class(symbol);
        if let Some(known) = self.roots.get(&symbol) {
            return *known;
        }
        let mut found = symbol;
        for base in self.ancestors(symbol) {
            // Who gets a click wants to know where it was, so it isn't just an `Event`.
            if self.facts.given.contains(&base) && !self.is_apart(base) {
                found = base;
            }
        }
        if found == symbol
            && let Some(base) = self.facts.through.get(&symbol)
        {
            found = self.root(*base);
        }
        self.roots.insert(symbol, found);
        found
    }

    /// Whether what extends a class isn't held as this one.
    pub fn is_apart(&self, base: Symbol<'a>) -> bool {
        is_event(base.name) || self.is_emitter(base)
    }

    /// A base that only has events, such as `Evented` or `EventEmitter`. A map and a marker aren't the same thing because
    /// both have them.
    fn is_emitter(&self, symbol: Symbol<'a>) -> bool {
        let is_about_events = |name: &str| {
            let name = name.to_lowercase();
            let words = [
                "on",
                "once",
                "off",
                "un",
                "emit",
                "fire",
                "trigger",
                "constructor",
            ];
            words.contains(&&*name) || name.contains("event") || name.contains("listen")
        };
        let Some(object) = self.types.object(&Head::Named(symbol, Vec::new()).into()) else {
            return false;
        };
        let own = object
            .props
            .iter()
            .filter(|prop| !prop.name.starts_with('_'));
        let (events, others): (Vec<_>, Vec<_>) = own.partition(|prop| is_about_events(&prop.name));
        events.len() > 2 && others.len() < 2
    }

    /// What a class or an interface extends, the nearest first.
    pub fn ancestors(&self, symbol: Symbol<'a>) -> Vec<Symbol<'a>> {
        let mut out = vec![symbol];
        let mut at = 0;
        while at < out.len() && out.len() < 60 {
            for base in self.types.bases(out[at]).iter() {
                if let Head::Named(base, _) = base.head {
                    let base = self.known_class(base);
                    if !out.contains(&base) {
                        out.push(base);
                    }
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

    /// The structs of a list that come from the same type and go different ways, with their keys.
    pub fn pairs(&self, used: &[usize]) -> Vec<([String; 2], (usize, usize))> {
        let origin = |index: usize| match &self.things[index] {
            Thing::Struct(data) => data.origin,
            _ => None,
        };
        let mut all: Vec<(&String, Way, usize)> = self
            .known
            .iter()
            .filter_map(|((key, way), index)| Some((key, *way, *index.as_ref().ok()?)))
            .filter(|(_, _, index)| used.contains(index))
            .collect();
        all.sort_by_key(|it| it.2);
        // `Box<string>` and `Box<number>`, but not `Required<Options>` and `Options`: those are two in any case.
        let is_named = |key: &str, symbol: Symbol<'a>| {
            key.starts_with(&format!("{}:{}", symbol.scope, symbol.name))
        };
        let mut out = Vec::new();
        for (key, way, there) in &all {
            for (other, back_way, back) in &all {
                let is_same = key == other
                    || origin(*there).is_some_and(|symbol| {
                        origin(*back) == Some(symbol)
                            && is_named(key, symbol)
                            && is_named(other, symbol)
                    });
                if *way == Way::In && *back_way == Way::Out && is_same {
                    out.push(([(*key).clone(), (*other).clone()], (*there, *back)));
                }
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
        if self.depth == 3 * DEEPEST || !self.types.step() {
            return Err(DEEP);
        }
        self.depth += 1;
        let out = match (seen.name, &seen.head) {
            (Some(name), Head::Union(_) | Head::Tuple(_) | Head::List(_) | Head::Object(_)) => {
                self.cross_alias(name, seen, at)
            }
            _ => self.cross_now(seen, at),
        };
        self.depth -= 1;
        out
    }

    /// `type Json = null | number | Json[]` has no end, so it is JSON.
    fn cross_alias(&mut self, name: Symbol<'a>, seen: &Seen<'a>, at: At<'_>) -> Crosses {
        // `Maybe<{ a: Maybe<string> }>` isn't a part of itself.
        let is_generic = self.types.is_generic(name);
        let structs = self.making.len();
        let inside = |least: usize| {
            let all = self.aliases.iter();
            all.filter(|(it, at)| *it == name && *at >= least).count()
        };
        // `DeepPartial<Options>` has another one in each of its fields, which says nothing against the ones outside.
        if is_generic && inside(0) > 5 && inside(structs) <= 3 {
            let object = self.types.object(seen);
            return match at.way {
                _ if self.types.is_function(seen) => Err(FUNCTION),
                Way::In => self.json(name.name, object.as_deref(), at),
                Way::Out => Err(DEEP),
            };
        }
        if inside(if is_generic { structs } else { 0 }) > if is_generic { 3 } else { 0 } {
            // `interface Result { best?: Omit<Result, "best"> }` is a struct without that.
            if self.types.is_alias(name) {
                self.json.insert(name);
            }
            return Err(DEEP);
        }
        // `type Names = string | Names[]` can just be a text, but `string | { [key: string]: Json }` is meant to be more.
        let has_text = || {
            let parts = self.types.parts(seen);
            let has_index = |it: &Seen<'a>| match it.head {
                Head::Object(_) | Head::Named(..) => {
                    let object = self.types.object(it);
                    object.is_some_and(|object| object.index.is_some())
                }
                _ => false,
            };
            at.way == Way::In
                && parts.iter().any(|it| matches!(it.head, Head::String))
                && !parts.iter().any(has_index)
        };
        let is_known = self.facts.json.contains(&name) || self.json.contains(&name);
        if is_known && self.types.is_function(seen) {
            // `type Step = (step: Step) => Step`
            return Err(FUNCTION);
        }
        if is_known && !has_text() {
            let object = self.types.object(seen);
            return self.json(name.name, object.as_deref(), at);
        }
        // `type Carousel = { next: () => void }` is something to hold, if the package gives it.
        if self.has_methods(seen, at.way) {
            match self.handle(Holds::Symbol(name), at.way) {
                Ok(handle) => return Ok(handle.into()),
                Err(why @ (USELESS | UNMADE)) => return Err(why),
                Err(_) => {}
            }
        }
        self.aliases.push((name, structs));
        let out = self.cross_now(seen, at);
        self.aliases.pop();
        match out {
            // `type UseStore = <T>(mode: Mode, callback: (store: IDBObjectStore) => T) => Promise<T>` isn't for a program to
            // call, but it can give it back.
            Err(why)
                if !is_generic
                    && (self.is_only_function(seen)
                        || at.way == Way::In && self.has_secrets(seen)) =>
            {
                let handle = self.handle(Holds::Symbol(name), at.way);
                handle.map(Crossed::from).map_err(|_| why)
            }
            out => out,
        }
    }

    /// Whether an object without a name of its own has functions that are always there.
    fn has_methods(&self, seen: &Seen<'a>, way: Way) -> bool {
        let is_method = |prop: &Prop<'a>| {
            !prop.is_optional && !prop.name.starts_with('_') && self.is_function(prop)
        };
        // `Required<Options>` has some too, but is data.
        let is_mostly = |it: &Object<'a>| {
            let count = it.props.iter().filter(|prop| is_method(prop)).count();
            count > 0 && 3 * count >= it.props.len() || count > 2 && way == Way::Out
        };
        matches!(seen.head, Head::Object(_))
            && self
                .types
                .object(seen)
                .is_some_and(|it| it.calls.is_empty() && it.news.is_empty() && is_mostly(&it))
    }

    /// Whether an object has to have something that is only for the package: `{ _zod: Internals }`.
    fn has_secrets(&self, seen: &Seen<'a>) -> bool {
        matches!(seen.head, Head::Object(_))
            && self.types.object(seen).is_some_and(|it| {
                let mut needed = it.props.iter().filter(|prop| !prop.is_optional);
                needed.any(|prop| prop.name.starts_with('_'))
            })
    }

    /// Whether a type is that of any value.
    pub fn is_any(&self, ty: &Type) -> bool {
        matches!(ty, Type::Named(name) if matches!(Self::number(name).map(|n| &self.things[n]), Some(Thing::Handle(Holds::Own("any")))))
    }

    fn is_only_function(&self, seen: &Seen<'a>) -> bool {
        matches!(seen.head, Head::Object(_))
            && self
                .types
                .object(seen)
                .is_some_and(|it| !it.calls.is_empty() && it.props.is_empty())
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
                    _ => self.handle(Holds::Own("any"), at.way)?.into(),
                }
            }
            Head::This => match self.this {
                Some(symbol) => self.handle(Holds::Symbol(symbol), at.way)?.into(),
                None => return Err(MIXED),
            },
            Head::Elsewhere => return Err(ELSEWHERE),
            // What it is can be found in the documentation of the package.
            Head::Computed => Crossed {
                says: is_in.then(|| {
                    "TypeScript computes the type of `$`, which is given as JSON here.".into()
                }),
                ..self.handle(Holds::Own("any"), at.way)?.into()
            },
        })
    }

    fn list(&mut self, of: &Seen<'a>, at: At<'_>) -> Crosses {
        let name = singular(at.name);
        let parts = self.types.parts(of);
        // Who takes `(Numeric | null | undefined)[]` ignores those that are nothing. With `null` alone, it means something.
        let some: Vec<Seen<'a>> = parts
            .iter()
            .filter(|it| !matches!(it.head, Head::Null | Head::Undefined))
            .cloned()
            .collect();
        let of = &match &some[..] {
            [one] if at.way == Way::In && parts.len() == 3 => one.clone(),
            // `DeepPartial<string[]>` is `(string | undefined)[]`, which nobody means.
            [one]
                if at.way == Way::In
                    && parts.iter().any(|it| matches!(it.head, Head::Undefined)) =>
            {
                one.clone()
            }
            [_, ..] if at.way == Way::In && parts.len() == some.len() + 2 => {
                Head::Union(some.into()).into()
            }
            _ => of.clone(),
        };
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
                .map(|says| says.replace("`$` is ", "Each one in `$` is ")),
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
        // `T | null | false | "" | 0`, where all but the first are what counts as nothing.
        let is_nothing = |it: &Seen<'a>| match &it.head {
            Head::IsText(text) => text.is_empty(),
            Head::IsNumber(text) => text == "0",
            Head::IsBool(false) => true,
            _ => false,
        };
        let nothing = parts.iter().filter(|it| is_nothing(it)).count();
        if at.way == Way::In && nothing > 2 && parts.len() > nothing {
            // `0n` is among them too.
            parts.retain(|it| !is_nothing(it) && !matches!(it.head, Head::BigInt));
        }
        let mut out = match parts.as_slice() {
            [] => return Err(MIXED),
            // `Side | undefined` has the name of `Side`, but isn't a part of itself.
            [one] if one.name.is_some() && one.name == name => self.cross_now(one, at)?,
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
            // `{ type: "all" } | undefined` has no fields that a struct could have.
            if out.ty == Type::Void {
                return Err(MIXED);
            }
            // `"a" | undefined` can be given or not.
            if is_only && at.way == Way::In {
                out.says = None;
            }
            out = out.optional();
            if at.way == Way::In && can_be_null && !can_be_undefined {
                out.how = Some(match out.how {
                    None => "$ ?? null".into(),
                    Some(how) if how.starts_with("$ && ") => format!("({how}) ?? null"),
                    Some(how) => how.replace("undefined", "null"),
                });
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
        // One of many objects, such as the layers of a map: that is written as JSON, as the documentation has it.
        // So are filters: `["has", string] | ["all", ...Filter[]]`.
        let is_tagged = |seen: &Seen<'a>| {
            matches!(&seen.head, Head::Tuple(parts)
                if parts.len() > 1 && matches!(self.see(&parts[0].ty).head, Head::IsText(_)))
        };
        let is_object = |it: &&&Seen<'a>| is_tagged(it) || self.is_data(it);
        let objects = parts.iter().filter(is_object).count();
        let has_text = rest.iter().any(|it| matches!(it.head, Head::String));
        if objects > 1
            && objects == parts.len()
            && let Some(one) = self.types.merged(parts)
        {
            return self.cross_now(&Seen { name, ..one }, at);
        }
        // `{ type: "vector", … } | { type: "geojson", … }`: one struct for one of them would hide the other.
        let is_told_apart = || {
            let objects: Vec<_> = parts.iter().map(|part| self.types.object(part)).collect();
            let text = |object: &Option<Rc<Object<'a>>>, name: &str| {
                let prop = object.as_ref()?.prop(name)?;
                match self.types.prop_type(prop).head {
                    Head::IsText(text) => Some(text),
                    _ => None,
                }
            };
            let first = objects[0].iter().flat_map(|object| &object.props);
            first.filter(|prop| !prop.is_optional).any(|prop| {
                let texts: Option<BTreeSet<_>> =
                    objects.iter().map(|it| text(it, &prop.name)).collect();
                texts.is_some_and(|texts| texts.len() == objects.len())
            })
        };
        if objects > 2 && !(has_text && at.way == Way::In)
            || objects > 1 && objects == parts.len() && (at.way == Way::Out || is_told_apart())
        {
            return match name {
                Some(symbol) => self.json(symbol.name, None, at),
                None => Ok(self.handle(Holds::Own("any"), at.way)?.into()),
            };
        }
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
            // `null | Filter` in `Filter` goes around in a circle too.
            let of = part.of.filter(|of| name != Some(*of));
            if let Some(of) = of {
                let is_inside = self.aliases.iter().any(|(it, _)| *it == of);
                if is_inside && !self.types.is_generic(of) {
                    self.json.insert(of);
                    why.get_or_insert(DEEP);
                    continue;
                }
                self.aliases.push((of, self.making.len()));
            }
            let crossed = self.cross(part, at);
            if of.is_some() {
                self.aliases.pop();
            }
            // `string | string[]`: only one of the two, and the simple one for simple things.
            match crossed {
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
                found.push(first);
                same_parts(&found).ok_or(SEVERAL)
            };
        }
        // Each of them is right, so the one that says most.
        let has = |ty: &Type| found.iter().any(|it| it.ty == *ty);
        // `boolean | "auto"` is mostly yes or no.
        let is_word = has(&Type::Bool) && texts.len() == 1 && !has_text;
        let is_text = has(&Type::String) && (texts.is_empty() || has_text);
        let this = self.this.map(Holds::Symbol);
        let result = self.result.map(Holds::Symbol);
        // Something of the package that can be made of a text is mostly made of one.
        let has_own = found.iter().any(|it| {
            matches!(&it.ty, Type::Named(name)
                if matches!(Self::number(name).map(|n| &self.things[n]), Some(Thing::Handle(Holds::Symbol(_)))))
        });
        let date = self.handles.get(&Holds::Own("Date"));
        let date = date.map(|index| Type::Named(format!("#{index}")));
        let any = self.handles.get(&Holds::Own("any"));
        let any = any.map(|index| Type::Named(format!("#{index}")));
        let is_comparable = has(&Type::Bool) && date.is_some_and(|date| has(&date));
        let is_worker = {
            let name = at.name.to_lowercase();
            ["iteratee", "predicate", "comparator", "callback"]
                .iter()
                .any(|end| name.ends_with(end))
        };
        let points = |it: &Crossed| match &it.ty {
            Type::Named(name) => match Self::number(name).map(|n| &self.things[n]) {
                Some(Thing::Struct(_)) if is_text => 39,
                Some(Thing::Struct(data)) if data.origin.is_some() => 62,
                Some(Thing::Struct(_)) => 60,
                Some(Thing::Enum { .. }) => 55,
                Some(Thing::Handle(holds)) if at.is_top && Some(*holds) == result => 20,
                // `a.equals(b)`, but a point for `bounds.contains(point | bounds)`.
                Some(Thing::Handle(holds)) if Some(*holds) == this => 63,
                Some(Thing::Handle(Holds::Symbol(_))) if is_text => 39,
                // What the package gives can be given back then: `LatLng | { lat, lng } | [number, number]`.
                Some(Thing::Handle(Holds::Symbol(symbol))) if self.is_class(*symbol) => 64,
                Some(Thing::Handle(Holds::Symbol(_))) => 50,
                Some(Thing::Handle(Holds::Own("Date")))
                    if is_text && (has_own || is_comparable) =>
                {
                    38
                }
                Some(Thing::Handle(Holds::Own("Date"))) => 45,
                // `boolean | JSONSchema`
                Some(Thing::Handle(Holds::Own("any")))
                    if at.is_top && it.says.is_some() && has(&Type::Bool) && found.len() == 2 =>
                {
                    34
                }
                Some(Thing::Handle(Holds::Own("any"))) => 1,
                _ => 30,
            },
            Type::List(of) if has(of) => 0,
            Type::List(_) if is_text => 39,
            Type::List(_) => 48,
            // `[property, value: unknown]`
            Type::Tuple(all) if all.iter().any(|it| Some(it) == any.as_ref()) => 30,
            // `[lng, lat]` is shorter than an object that has no name.
            Type::Tuple(_) => 62,
            Type::Map(..) | Type::Set(_) if is_text => 39,
            Type::Map(..) | Type::Set(_) => 42,
            Type::String if is_word => 9,
            Type::String => 40,
            Type::Bytes => 38,
            // `number | string | boolean | Date` is whatever can be compared.
            Type::Float | Type::Int(_) if is_comparable => 41,
            Type::Float | Type::Int(_) => 35,
            // `(value: T) => boolean | string | [string, unknown]`
            Type::Func(..) if is_worker => 70,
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
        // `Extract<keyof Events, string>` has as many meanings as there are `Events`.
        let is_generic = |symbol: Symbol<'a>| {
            let decls = self.types.world.decls(symbol);
            decls
                .iter()
                .any(|it| matches!(&it.kind, DeclKind::Alias(generics, _) if !generics.is_empty()))
        };
        if let (Some(symbol), false) = (name.filter(|it| !is_generic(*it)), is_open)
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
        if let Some(ty) = worth(object).filter(|_| at.way == Way::In) {
            return Ok(ty.into());
        }
        // `Pick<Locale, "options">`: who has the whole one gives that.
        if let (Head::Object(_), Some(symbol)) = (&seen.head, seen.name)
            && at.way == Way::In
            && self.is_held(symbol)
        {
            return Ok(self.handle(Holds::Symbol(symbol), at.way)?.into());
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
        // `DeepPartial<Font>` is called after the font.
        let is_general = has_name.is_none_or(|name| self.types.is_generic(name));
        let called = if is_general && object.like.is_some() {
            object.like
        } else {
            has_name.filter(|name| !(is_general && object.is_mapped && is_change(name.name)))
        };
        let name = called.map_or_else(|| at.name.to_owned(), |symbol| symbol.name.to_owned());
        let docs = called
            .and_then(|symbol| self.types.world.decls(symbol).first().map(|decl| decl.docs))
            .unwrap_or("");
        let key = key_of(seen, object);
        let about = Data {
            name: names::upper_camel(&name),
            place: names::upper_camel(at.name)
                .replace("AddEventListener", "")
                .replace("Listener", ""),
            docs,
            symbol,
            origin: has_name,
            ..Data::default()
        };
        // `GeoJsonObject` is only what all kinds of it have in common.
        let is_kind = |prop: &Prop<'a>| {
            prop.name == "type" && {
                let parts = self.types.parts(&self.types.prop_type(prop));
                parts.len() > 1 && parts.iter().all(|it| matches!(it.head, Head::IsText(_)))
            }
        };
        if at.way == Way::In
            && object.props.len() < 4
            && object.props.iter().any(|it| !it.is_optional && is_kind(it))
        {
            return self.json(&name, Some(object), at);
        }
        match self.data(key, &name, about, object, at) {
            Err(why) if symbol.is_none() && at.way == Way::In && is_sayable(why) => {
                match has_name {
                    Some(symbol) => self.json(symbol.name, Some(object), at),
                    None => Err(why),
                }
            }
            other => other,
        }
    }

    /// Something that a struct can't say, but JSON can.
    fn json(&mut self, name: &str, object: Option<&Object<'a>>, at: At<'_>) -> Crosses {
        // `Config & { RETURN_DOM: true }` gives something else than a `Config`.
        let mut fixes = Vec::new();
        for prop in object.iter().flat_map(|object| &object.props) {
            let seen = self.types.prop_type(prop);
            if at.way == Way::In
                && !prop.is_optional
                && matches!(seen.head, Head::IsBool(_))
                && let Some(only) = self.cross(&seen, at.inside())?.only
            {
                fixes.push(format!("{}: {only}", field_name(&prop.name)));
            }
        }
        Ok(Crossed {
            how: (!fixes.is_empty()).then(|| format!("{{ ...$, {} }}", fixes.join(", "))),
            says: (at.way == Way::In).then(|| match name {
                "" => "`$` is given as JSON.".to_owned(),
                name => format!("`$` is the package's `{name}`, as JSON."),
            }),
            ..self.handle(Holds::Own("any"), at.way)?.into()
        })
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
        // `add(v: Vector3Like)`: who has a `Vector3` gives that.
        if at.way == Way::In
            && let Some(class) = self.liked(symbol)
        {
            return Ok(self.handle(Holds::Symbol(class), at.way)?.into());
        }
        let is_class = self.is_class(symbol);
        // `interface ZonedDate extends Date` is a date for whoever gets one, and mostly for whoever gives one.
        if let Some((name, args)) = self
            .own_base(symbol)
            .filter(|_| !is_class || at.way == Way::Out)
            // But a function that takes its own error looks for more in it than a text.
            .filter(|(name, _)| {
                !name.ends_with("Error") || at.way == Way::Out && !self.says_more(seen, symbol)
            })
        {
            return self.own(name, &args, at);
        }
        let object = self.types.object(seen).ok_or(COMPUTED)?;
        if let Some(ty) = worth(&object).filter(|_| !is_class && at.way == Way::In) {
            return Ok(ty.into());
        }
        // `interface Numbers { length: number; [index: number]: number }`, which can be a `Float32Array`.
        if let Some((key, of)) = &object.index
            && !is_class
            && matches!(self.types.see(key).head, Head::Number)
            && object.prop("length").is_some()
            && !object.props.iter().any(|prop| self.is_function(prop))
        {
            let of = self.types.see(of);
            let list = self.list(&of, at)?;
            return Ok(match (at.way, list.how) {
                (Way::In, how) => Crossed {
                    how,
                    ..list.ty.into()
                },
                (Way::Out, how) => {
                    Crossed::how(list.ty, put(&how.unwrap_or_else(|| "$".into()), ALL))
                }
            });
        }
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
            if is_data && self.facts.json.contains(&symbol) {
                return self.json(symbol.name, Some(&object), at);
            }
            // A `Plugin` with twenty hooks and a name isn't the name. Who gets one hands it on.
            if is_data && at.way == Way::Out && has_hooks(&object) {
                self.opaque.insert(symbol);
            } else if is_callback || is_record || is_data && !object.is_partial {
                match self.shape(seen, &object, at) {
                    // A program writes that as the documentation of the package has it.
                    Err(why) if is_data && at.way == Way::In && is_sayable(why) => {
                        self.json.insert(symbol);
                        return self.json(symbol.name, Some(&object), at);
                    }
                    // What comes out as a struct and can't go back in is better held.
                    Err(FUNCTION | MIXED | SEVERAL | BROWSER | NAME | INTERNAL)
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

    /// The class `Vector3` for `interface Vector3Like { x: number, y: number, z: number }`, if it has all of that.
    fn liked(&self, symbol: Symbol<'a>) -> Option<Symbol<'a>> {
        let name = symbol.name.strip_suffix("Like")?;
        let class = *self.exported.get(name)?;
        if !self.is_class(class) {
            return None;
        }
        let of = |symbol| self.types.object(&Head::Named(symbol, Vec::new()).into());
        let (like, own) = (of(symbol)?, of(class)?);
        let mut needed = like.props.iter().filter(|prop| !prop.is_optional);
        needed
            .all(|prop| own.prop(&prop.name).is_some())
            .then_some(class)
    }

    /// Whether a class or an interface is an `Error`.
    pub fn is_error(&self, symbol: Symbol<'a>) -> bool {
        let base = self.own_base(symbol);
        base.is_some_and(|(name, _)| name.ends_with("Error"))
    }

    /// Whether an error of the package is one of its classes, and has more to say than its message.
    fn says_more(&self, seen: &Seen<'a>, symbol: Symbol<'a>) -> bool {
        let is_own = |prop: &Prop<'a>| {
            !prop.name.starts_with('_')
                && !["name", "message", "stack", "cause"].contains(&&*prop.name)
                && !self.is_function(prop)
        };
        self.is_class(symbol)
            && self.exported.get(symbol.name) == Some(&symbol)
            && (self.types.object(seen)).is_some_and(|object| object.props.iter().any(is_own))
    }

    /// What a class or an interface extends that JavaScript has, if that is something that crosses.
    fn own_base(&self, symbol: Symbol<'a>) -> Option<(&'a str, Vec<T<'a>>)> {
        let mut at = symbol;
        for _ in 0..8 {
            let base = self.types.bases(at).first()?.clone();
            match base.head {
                Head::Named(base, _) => at = base,
                Head::Own(name, args) => {
                    let is_known = matches!(
                        name,
                        "Date"
                            | "Error"
                            | "TypeError"
                            | "RangeError"
                            | "RegExp"
                            | "URL"
                            | "Map"
                            | "Set"
                            | "ArrayLike"
                    );
                    return is_known.then_some((name, args));
                }
                _ => return None,
            }
        }
        None
    }

    /// Whether a type is an object with nothing but data.
    fn is_data(&self, seen: &Seen<'a>) -> bool {
        let Head::Named(symbol, args) = &seen.head else {
            return self.has_only_fields(seen);
        };
        if !args.is_empty() {
            return self.has_only_fields(seen);
        }
        let known = self.types.data.borrow().get(symbol).copied();
        known.unwrap_or_else(|| {
            let is_data = self.has_only_fields(seen);
            self.types.data.borrow_mut().insert(*symbol, is_data);
            is_data
        })
    }

    fn has_only_fields(&self, seen: &Seen<'a>) -> bool {
        match seen.head {
            Head::Object(_) => {}
            Head::Named(symbol, _) => {
                if self.types.cases(symbol).is_some() || self.is_class(symbol) {
                    return false;
                }
            }
            _ => return false,
        }
        self.types.object(seen).is_some_and(|object| {
            object.calls.is_empty()
                && object.news.is_empty()
                && !object
                    .props
                    .iter()
                    .any(|prop| !prop.is_optional && self.is_function(prop))
        })
    }

    /// Whether an interface has methods, so that a program can't make one.
    fn is_held(&self, symbol: Symbol<'a>) -> bool {
        let seen = Head::Named(symbol, Vec::new()).into();
        let is_one = self
            .types
            .world
            .decls(symbol)
            .iter()
            .any(|decl| super::types::object_of(decl).is_some());
        is_one
            && self.types.object(&seen).is_some_and(|object| {
                object
                    .props
                    .iter()
                    .any(|prop| !prop.is_optional && self.is_function(prop))
            })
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
                // An older name often stays beside the new one for the same text.
                Some(Head::IsText(text)) if texts.contains(text) => {}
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
        let says = if self.enums.contains(&symbol) {
            Some(format!("`$` is one of `{}`.", symbol.name))
        } else {
            (shown.len() < 10).then(|| format!("`$` is {}.", either(&shown)))
        };
        Ok(Crossed {
            says: says.filter(|_| at.way == Way::In),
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
        about: Data<'a>,
        object: &Object<'a>,
        at: At<'_>,
    ) -> Crosses {
        // Nobody needs forty fields a second time only to see what was given.
        if at.way == Way::Out && !(self.is_result && at.is_top) && self.facts.apart.contains(&key) {
            return Err(LESS);
        }
        let id = (key, at.way);
        if let Some(why) = self.facts.failed.get(&id) {
            return Err(why);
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
                    is_second: at.way == Way::Out && self.facts.apart.contains(&id.0),
                    ..about
                }));
                self.known.insert(id.clone(), Ok(index));
                self.making.push((id.0.clone(), index));
                let made = self.fields(index, name, object, at.way, &id.0);
                self.making.pop();
                if let Err(why) = made {
                    self.known.insert(id.clone(), Err(why));
                    self.failed.insert(id, why);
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
        // Handlers for each of a hundred nodes are too many parameters, and there is nothing else in it.
        let is_many =
            data.functions.len() > LIFTED && data.functions.iter().all(|it| it.is_optional);
        if data.fields.is_empty() && is_many {
            return Err(FUNCTION);
        }
        // A function in it can only be a parameter next to it.
        if !at.is_top && (data.fields.is_empty() || data.functions.iter().any(|it| !it.is_optional))
        {
            return Err(FUNCTION);
        }
        let how = (!fixes.is_empty()).then(|| match at.way {
            Way::In => {
                let fixes: Vec<String> = data
                    .fixes
                    .iter()
                    .map(|(name, how)| fix(name, how))
                    .collect();
                format!("{{ ...$, {} }}", fixes.join(", "))
            }
            // What comes from JavaScript can be of a class, whose getters `...` would lose.
            Way::Out => {
                let fields = data.fields.iter().map(|field| {
                    let how = data.fixes.iter().find(|(name, _)| *name == field.name);
                    let how = how.map_or_else(
                        || format!("${}", access(&field.name)),
                        |(_, how)| how.clone(),
                    );
                    format!("{}: {how}", field_name(&field.name))
                });
                format!("{{ {} }}", fields.collect::<Vec<_>>().join(", "))
            }
        });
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
        let mut last = EMPTY;
        for prop in &object.props {
            let comment = Comment::new(prop.docs);
            let is_needed = way == Way::In && !prop.is_optional;
            if prop.name.starts_with(['_', '$']) && !is_needed || comment.is_hidden() {
                continue;
            }
            // `asNode?: false` is how one form of a function says that another one is for `true`.
            if way == Way::In
                && prop.is_optional
                && let parts = self.types.parts(&self.types.prop_type(prop))
                && parts
                    .iter()
                    .any(|it| matches!(it.head, Head::IsBool(false)))
                && (parts.iter()).all(|it| matches!(it.head, Head::IsBool(false) | Head::Undefined))
            {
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
            // `scales?: { [id: string]: ScaleOptions }`, where only some of that needs JavaScript.
            if way == Way::In
                && !is_both
                && (is_sayable(why) || why == FUNCTION)
                && self.has_data(&self.types.prop_type(prop), 0)
                && let Thing::Struct(data) = &self.things[index]
                && names::is_field(&prop.name)
                && !data.fields.iter().any(|it| it.name == prop.name)
            {
                self.as_json(index, name, prop, &comment)?;
                continue;
            }
            // Something that nothing takes isn't missed.
            if let Thing::Struct(data) = &mut self.things[index]
                && why != USELESS
            {
                last = why;
                data.left_out.push(LeftOut {
                    name: full,
                    reason: why.into(),
                });
            }
        }
        self.shorten(index, name, object, way, is_both)?;
        let Thing::Struct(data) = &self.things[index] else {
            return Ok(());
        };
        let is_empty = data.fields.is_empty() && data.functions.is_empty() && data.fixes.is_empty();
        if is_empty {
            // A result isn't about options.
            return Err(if way == Way::Out { last } else { EMPTY });
        }
        Ok(())
    }

    /// Fields whose values need the most changes become JSON, until somebody can read the rest. What comes from JavaScript
    /// is left out instead.
    fn shorten(
        &mut self,
        index: usize,
        name: &str,
        object: &Object<'a>,
        way: Way,
        is_both: bool,
    ) -> Result<(), Why> {
        let most = LONG_FIELDS / self.making.len().max(1);
        loop {
            let Thing::Struct(data) = &self.things[index] else {
                return Ok(());
            };
            let all: usize = data.fixes.iter().map(|(_, how)| how.len()).sum();
            let adapted = data.fixes.iter().filter(|(_, how)| how.contains('$'));
            let longest = adapted.max_by_key(|(_, how)| how.len());
            let Some((field, _)) = longest.filter(|_| all > most) else {
                return Ok(());
            };
            let field = field.clone();
            let Thing::Struct(data) = &mut self.things[index] else {
                return Ok(());
            };
            data.fixes.retain(|(name, _)| *name != field);
            let Some(place) = data.fields.iter().position(|it| it.name == field) else {
                continue;
            };
            data.fields.remove(place);
            match object.prop(&field) {
                Some(prop) if way == Way::In && !is_both => {
                    self.as_json(index, name, prop, &Comment::new(prop.docs))?;
                    let Thing::Struct(data) = &mut self.things[index] else {
                        return Ok(());
                    };
                    data.fields[place..].rotate_right(1);
                }
                _ => data.left_out.push(LeftOut {
                    name: format!("{name}.{field}"),
                    reason: LONG.into(),
                }),
            }
        }
    }

    /// Whether somebody could write a value of a type as JSON: nothing that has to be there is a function or a class.
    fn has_data(&self, seen: &Seen<'a>, depth: usize) -> bool {
        let is_data = |ty: &T<'a>| self.has_data(&self.types.see(ty), depth + 1);
        let is_known = |prop: &Prop<'a>| match &prop.what {
            What::Value(ty) => is_data(ty),
            What::Method(_) => false,
        };
        // Whoever nests that deep has data.
        depth > 3
            || self.types.parts(seen).iter().any(|part| match &part.head {
                Head::String
                | Head::Number
                | Head::Bool
                | Head::IsText(_)
                | Head::IsNumber(_)
                | Head::IsBool(_) => true,
                Head::Computed => depth > 0,
                Head::List(of) => is_data(of),
                Head::Tuple(all) => all.iter().all(|it| is_data(&it.ty)),
                Head::Named(symbol, _) if self.is_class(*symbol) => false,
                Head::Object(_) | Head::Named(..) => {
                    self.types.object(part).is_some_and(|object| {
                        let index = object.index.as_ref();
                        let mut needed = object.props.iter().filter(|prop| !prop.is_optional);
                        let is_function = |prop: &&Prop<'a>| self.is_function(prop);
                        // Of a plugin with an `id` and twenty hooks, JSON can only say the `id`.
                        2 * object.props.iter().filter(is_function).count() <= object.props.len()
                            && object.calls.is_empty()
                            && object.news.is_empty()
                            && index.is_none_or(|(_, value)| is_data(value))
                            && needed.all(is_known)
                            && (index.is_some() || object.props.iter().any(is_known))
                    })
                }
                _ => false,
            })
    }

    /// A field that a struct can't say, but JSON can.
    fn as_json(
        &mut self,
        index: usize,
        name: &str,
        prop: &Prop<'a>,
        comment: &Comment,
    ) -> Result<(), Why> {
        let seen = self.types.prop_type(prop);
        let of = match seen.head {
            Head::Named(symbol, _) => Some(symbol),
            _ => seen.name,
        };
        let at = At {
            way: Way::In,
            name,
            is_top: false,
        };
        let crossed = self.json(of.map_or("", |of| of.name), None, at)?;
        let field = Field {
            name: prop.name.clone().into_owned(),
            can_leave_out: prop.is_optional,
            ty: if prop.is_optional {
                Type::Optional(Box::new(crossed.ty))
            } else {
                crossed.ty
            },
            docs: self.with_says(comment, crossed.says.as_deref(), &prop.name),
        };
        if let Thing::Struct(data) = &mut self.things[index] {
            data.fields.push(field);
        }
        self.rich.insert(index);
        Ok(())
    }

    /// The words about a field, and what somebody has to know who gives it.
    fn with_says(&self, comment: &Comment, says: Option<&str>, name: &str) -> String {
        let docs = comment.text(self.docs);
        let Some(says) = says.filter(|_| self.docs != Docs::None) else {
            return docs;
        };
        let says = says.replace('$', name);
        // Only if nobody has said it already.
        match &*docs {
            "" => says,
            docs if docs.contains(['`', '\'']) && !says.contains("JSON") => docs.to_owned(),
            docs => format!("{docs}\n\n{says}"),
        }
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
        // `field?: T | null` can be `undefined`, so nothing has to be done.
        let seen = self.types.prop_type(prop);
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
        // `target: any` tells a program nothing.
        if way == Way::Out && !is_both && matches!(seen.head, Head::Any) {
            return Err(ANY);
        }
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
            && !self.is_constant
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
                if matches!(&crossed.ty, Type::Optional(of) if **of == Type::Void)
                    || crossed.ty == Type::Void
                {
                    return Err(MIXED);
                }
            } else {
                if let Thing::Struct(data) = &mut self.things[index] {
                    data.fixes.push((prop.name.clone(), only));
                }
                return Ok(());
            }
        }
        if !names::is_field(&prop.name) {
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
                // Without `secondBest?: Result`, a result still is one.
                && !prop.is_optional
            {
                self.opaque.insert(*symbol);
            }
            return Err(MIXED);
        }
        // Of `any`, nobody knows whether it is there.
        if prop.is_optional || self.is_any(&crossed.ty) {
            crossed = crossed.optional();
        }
        let docs = self.with_says(comment, crossed.says.as_deref(), &prop.name);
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
            let is_whole = i == 2
                && matches!(
                    seen.head,
                    Head::List(_) | Head::Own("Iterable" | "ArrayLike", _)
                );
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
            format!("(({}) => {})", heads.join(", "), body(&call))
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
        let has_nothing = parts.iter().any(|it| matches!(it.head, Head::Void));
        let is_whether =
            |it: &Seen<'a>| matches!(it.head, Head::Void | Head::Bool | Head::IsBool(_));
        if matches!(seen.head, Head::Any | Head::Unknown)
            || has_nothing && parts.len() > 1 && parts.iter().all(is_whether)
        {
            // Whatever is something is `true` there.
            let name = name.to_lowercase();
            let is_end = |ends: &[&str]| {
                ends.iter()
                    .any(|end| name.trim_end_matches('s').ends_with(end))
            };
            let is_told = is_end(&["listener", "handler", "observer", "subscriber"]);
            match self.asked {
                _ if is_told => return Ok((Type::Void, None)),
                _ if is_end(&["test", "predicate", "filter", "check"]) => {
                    return Ok((Type::Bool, None));
                }
                Asked::Nothing => {}
                Asked::Whether => return Ok((Type::Bool, None)),
                Asked::Value if has_nothing => return Ok((Type::Void, None)),
                Asked::Value => {
                    let any = self.handle(Holds::Own("any"), Way::In)?;
                    return Ok((Type::Optional(Box::new(any)), None));
                }
            }
            if is_end(&[
                "accessor", "mapper", "selector", "getter", "iteratee", "reducer", "replacer",
                "reviver",
            ]) {
                let any = self.handle(Holds::Own("any"), Way::In)?;
                return Ok((Type::Optional(Box::new(any)), None));
            }
        }
        if has_nothing || parts.iter().all(is_nothing) {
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
            Head::Union(now.into()).into()
        };
        let name = format!("{name}Result");
        let crossed = self.cross(&seen, At::top(Way::In, &name).inside())?;
        Ok(match crossed.only {
            Some(only) if crossed.ty == Type::Void => (Type::Void, Some(format!("($, {only})"))),
            _ => (crossed.ty, crossed.how),
        })
    }

    /// A function that the program gets.
    fn given_function(&mut self, form: &Form<'a>, name: &str) -> Crosses {
        let mut params = Vec::new();
        let mut heads = Vec::new();
        let mut args = Vec::new();
        let mut is_plain = true;
        for (i, param) in form.sig.params.iter().enumerate() {
            if param.is_rest {
                break;
            }
            let seen = param
                .ty
                .as_ref()
                .map_or(Head::Any.into(), |ty| self.see(&form.ty(ty)));
            // A function in a variable has no defaults, so everybody would have to write `none`. But `(data?: Data) => string`
            // is nothing without its data.
            let is_simple =
                |it: &Seen<'a>| matches!(it.head, Head::Number | Head::String | Head::Bool);
            if param.is_optional && (i > 0 || self.types.parts(&seen).iter().any(is_simple)) {
                break;
            }
            let inner = format!("{name}{}", names::upper_camel(param.name));
            let it = self.cross(&seen, At::top(Way::In, &inner).inside());
            let it = match it {
                Err(_) if param.is_optional => break,
                it => it?,
            };
            if it.only.is_some() {
                return Err(FUNCTION);
            }
            let it = if param.is_optional { it.optional() } else { it };
            is_plain &= it.how.is_none();
            let mut head = names::snake(param.name.trim_matches('_'));
            if !names::is_usable(&head)
                || is_js_word(&head)
                || head == "it"
                || heads.contains(&head)
            {
                head = format!("arg{}", i + 1);
            }
            args.push(it.how.map_or(head.clone(), |how| put(&how, &head)));
            heads.push(head);
            params.push(it.ty);
        }
        let result = match &form.sig.result {
            None => Type::Void.into(),
            Some(ty) => {
                let seen = self.see(&form.ty(ty));
                if matches!(seen.head, Head::Void | Head::Undefined | Head::Never) {
                    Type::Void.into()
                } else {
                    let name = format!("{name}Result");
                    let it = self.cross(&seen, At::top(Way::Out, &name).inside())?;
                    // Of `any`, nobody knows whether it is there.
                    if self.is_any(&it.ty) {
                        it.optional()
                    } else {
                        it
                    }
                }
            }
        };
        is_plain &= result.how.is_none();
        let ty = Type::Func(params, Box::new(result.ty));
        if is_plain {
            return Ok(ty.into());
        }
        let call = format!("it({})", args.join(", "));
        let call = result.how.map_or(call.clone(), |how| put(&how, &call));
        let how = format!("((it) => ({}) => {})($)", heads.join(", "), body(&call));
        Ok(Crossed::how(ty, adapter(how)?))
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
                let is_set = name.ends_with("Set");
                // A set of objects is a list for whoever gets it.
                if !is_key && !is_in && key.how.is_none() {
                    let ty = if is_set {
                        key.ty
                    } else {
                        let value = self.cross(&value, at.inside())?;
                        if value.how.is_some() {
                            return Err(MIXED);
                        }
                        Type::Tuple(vec![key.ty, value.ty])
                    };
                    return Ok(Crossed::how(ty.list(), "Array.from($)"));
                }
                if !is_key || key.how.is_some() {
                    return Err(MIXED);
                }
                if is_set {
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

/// `{ valueOf(): number }` is a number for everybody but JavaScript, and `{ toString(): string }` a text.
fn worth(object: &Object<'_>) -> Option<Type> {
    match &object.props[..] {
        [prop] if prop.name == "valueOf" && object.calls.is_empty() => Some(Type::Float),
        [prop] if prop.name == "toString" && object.calls.is_empty() => Some(Type::String),
        _ => None,
    }
}

/// Whether an alias with generics is called after what it does: `DeepPartial<Options>`.
fn is_change(name: &str) -> bool {
    let words = [
        "Partial", "Deep", "Required", "Readonly", "Writable", "Simplify", "Merge",
    ];
    words.iter().any(|word| name.contains(word))
}

/// Whether something is only too much for a struct, so that JSON still can say it.
fn is_sayable(why: Why) -> bool {
    [COMPUTED, SEVERAL, MIXED, ANY, DEEP, NAME, LONG].contains(&why)
}

/// What makes an object the same as another one: where it is declared, and the types that it was given.
pub(super) fn key_of(seen: &Seen<'_>, object: &Object<'_>) -> String {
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
                Head::IsBool(is) => _ = write!(out, "{is}"),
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
pub(super) fn number_called(name: &str) -> Type {
    let name = name.split('(').next().unwrap_or(name);
    let name = name.rsplit('.').next().unwrap_or(name);
    let name = name.strip_suffix("Result").unwrap_or(name);
    // `setMonth`
    let name = match name.strip_prefix("set").or(name.strip_prefix("get")) {
        Some(rest) if rest.starts_with(|c: char| c.is_uppercase()) => &decapitalized(rest),
        _ => name,
    };
    let ends = [
        "count", "Count", "index", "Index", "indices", "Indices", "idx", "Idx",
    ];
    let is_date = matches!(
        name,
        "year"
            | "quarter"
            | "month"
            | "weekNumber"
            | "weekday"
            | "daysInMonth"
            | "daysInYear"
            | "hour"
            | "minute"
            | "second"
            | "millisecond"
    );
    // `closestIndexTo`, `lastIndexOf`
    let is_place = ["ndexOf", "ndexTo"].iter().any(|end| name.ends_with(end));
    // `liveMaxLatencyDurationCount` is infinite if nobody sets it.
    let is_time = name.ends_with("DurationCount");
    if is_date || is_place || !is_time && ends.iter().any(|end| name.ends_with(end)) {
        Type::Int(Int::Int32)
    } else {
        Type::Float
    }
}

fn decapitalized(name: &str) -> String {
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_ascii_lowercase());
    first.into_iter().chain(chars).collect()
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

/// A field that is given in another way. If the program has left it out, it isn't there: with `undefined` it would replace
/// the default in `{ ...defaults, ...options }`.
fn fix(name: &str, how: &str) -> String {
    let field = field_name(name);
    let value = format!("${}", access(name));
    let rest = how.strip_prefix(&value).unwrap_or_default();
    if let Some(how) = rest.strip_prefix(" == null ? undefined : ") {
        format!("...({value} != null && {{ {field}: {how} }})")
    } else if let Some(how) = rest.strip_prefix(" && ") {
        format!("...({value} && {{ {field}: {how} }})")
    } else {
        format!("{field}: {how}")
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
        Err(LONG)
    } else {
        Ok(how)
    }
}

/// Whether a class is what listeners get, by its name: `MapMouseEvent`, or `Event$1`.
pub(super) fn is_event(name: &str) -> bool {
    name.trim_end_matches(|c: char| c == '$' || c.is_ascii_digit())
        .ends_with("Event")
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

/// A list of everything in something that isn't an array itself.
const ALL: &str = "Array.from($)";

/// `[number, number] | Float32Array`, as the first of the two: what can be a list or a tuple of the same parts.
fn same_parts(all: &[Crossed]) -> Option<Crossed> {
    let part = |it: &Crossed| match &it.ty {
        Type::List(of) => Some((**of).clone()),
        Type::Tuple(parts) if parts.iter().all(|part| *part == parts[0]) => Some(parts[0].clone()),
        _ => None,
    };
    let of = part(&all[0])?;
    let is_same = |it: &Crossed| {
        part(it) == Some(of.clone()) && it.how.as_deref().is_none_or(|how| how == ALL)
    };
    let mut tuples = all.iter().filter(|it| matches!(it.ty, Type::Tuple(_)));
    let best = tuples.next().unwrap_or(&all[0]);
    let is_one = tuples.all(|it| it.ty == best.ty);
    // An array of any length isn't a tuple.
    let is_known = |it: &Crossed| it.ty == best.ty || it.how.is_some();
    (all.iter().all(is_same) && is_one && all.iter().all(is_known))
        .then(|| Crossed::how(best.ty.clone(), ALL))
}
