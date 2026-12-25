//! What types of TypeScript are, after everything that is computed: names, generics, conditions, `keyof` and the like.
//!
//! A type is looked at from the outside, one level at a time, so that types that hold themselves are no problem. What
//! this can't compute is [`Head::Computed`], never a guess.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::tree::{
    Change, Decl, DeclKind, Generic, Key, Mapped, Member, MemberKind, Object as Members, Path, Sig,
    Ty, Value,
};
use super::world::{Entity, Scope, Symbol, World};

/// How deep types are looked into at once, how many steps one declaration can take, and how many all of them. Whoever
/// comes after that still gets a few.
const DEEPEST: u32 = 90;
const FUEL: u32 = 200_000;
const ALL_FUEL: u64 = 60_000_000;
const LEAST_FUEL: u32 = 2_000;

/// How many members a union can have that is computed.
const WIDEST: usize = 600;

/// Where a type stands: what names mean there.
#[derive(Clone, Debug)]
pub(super) struct Env<'a> {
    pub scope: Scope,
    frame: Option<Rc<Frame<'a>>>,
}

#[derive(Debug)]
struct Frame<'a> {
    known: Known<'a>,
    outer: Option<Rc<Self>>,
}

#[derive(Debug)]
enum Known<'a> {
    /// `T` is this type.
    Is(&'a str, T<'a>),
    /// Nobody knows yet what these are.
    Open(&'a [Generic<'a>]),
}

/// A type.
#[derive(Clone, Debug)]
pub(super) enum T<'a> {
    /// As it is written.
    Written(&'a Ty<'a>, Env<'a>),
    Seen(Rc<Seen<'a>>),
}

/// A type from the outside, and the name that it was given.
#[derive(Clone, Debug)]
pub(super) struct Seen<'a> {
    pub head: Head<'a>,
    pub name: Option<Symbol<'a>>,
    /// The union with a name that it is a part of, if that is itself a part of one without: `null | Filter`.
    pub of: Option<Symbol<'a>>,
}

#[derive(Clone, Debug)]
pub(super) enum Head<'a> {
    Any,
    Unknown,
    Never,
    Void,
    Undefined,
    Null,
    Bool,
    IsBool(bool),
    Number,
    IsNumber(Cow<'a, str>),
    BigInt,
    String,
    IsText(Cow<'a, str>),
    Symbol,
    /// `object`
    AnyObject,
    List(T<'a>),
    Tuple(Rc<[TuplePart<'a>]>),
    /// At least two, none of which is a union.
    Union(Rc<[Seen<'a>]>),
    /// `{ … }`, functions, and what is computed from other types.
    Object(Fields<'a>),
    /// A class, an interface or an enum.
    Named(Symbol<'a>, Vec<T<'a>>),
    /// What `typeof` gives for a class or an enum.
    Value(Symbol<'a>),
    /// A type of JavaScript or the browser.
    Own(&'a str, Vec<T<'a>>),
    /// `T` of a function, with what it extends and what it is if nobody says it.
    Generic(&'a Generic<'a>, Env<'a>),
    This,
    /// From a package that isn't there.
    Elsewhere,
    Computed,
}

#[derive(Clone, Debug)]
pub(super) struct TuplePart<'a> {
    pub name: &'a str,
    pub ty: T<'a>,
    pub is_optional: bool,
    pub is_rest: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Fields<'a> {
    Written(&'a [Member<'a>], Env<'a>),
    Made(Rc<Object<'a>>),
}

/// Everything that an object has.
#[derive(Clone, Debug, Default)]
pub(super) struct Object<'a> {
    pub props: Vec<Prop<'a>>,
    pub calls: Vec<Form<'a>>,
    pub news: Vec<Form<'a>>,
    /// `[key: K]: V`
    pub index: Option<(T<'a>, T<'a>)>,
    /// Whether something that it extends couldn't be read.
    pub is_partial: bool,
    /// The function that it is, if it is one that is declared.
    pub symbol: Option<Symbol<'a>>,
    /// The class that its constructors make something of.
    pub class: Option<Symbol<'a>>,
    /// Whether it is `{ [K in keyof Font]?: … }`, and `Font` for that.
    pub is_mapped: bool,
    pub like: Option<Symbol<'a>>,
}

#[derive(Clone, Debug)]
pub(super) struct Prop<'a> {
    pub name: Cow<'a, str>,
    pub what: What<'a>,
    pub is_optional: bool,
    pub is_readonly: bool,
    pub docs: &'a str,
    /// The class or the interface that declares it.
    pub owner: Option<Symbol<'a>>,
}

#[derive(Clone, Debug)]
pub(super) enum What<'a> {
    Value(T<'a>),
    Method(Vec<Form<'a>>),
}

/// One form of a function.
#[derive(Clone, Debug)]
pub(super) struct Form<'a> {
    pub sig: &'a Sig<'a>,
    /// Where it stands, with its own generics.
    pub env: Env<'a>,
    pub docs: &'a str,
}

impl<'a> Env<'a> {
    pub const fn new(scope: Scope) -> Self {
        Self { scope, frame: None }
    }

    fn with(&self, known: Known<'a>) -> Self {
        Self {
            scope: self.scope,
            frame: Some(Rc::new(Frame {
                known,
                outer: self.frame.clone(),
            })),
        }
    }

    fn open(&self, generics: &'a [Generic<'a>]) -> Self {
        if generics.is_empty() {
            self.clone()
        } else {
            self.with(Known::Open(generics))
        }
    }
}

impl<'a> From<Head<'a>> for T<'a> {
    fn from(head: Head<'a>) -> Self {
        Self::Seen(Rc::new(Seen {
            head,
            name: None,
            of: None,
        }))
    }
}

impl<'a> From<Seen<'a>> for T<'a> {
    fn from(seen: Seen<'a>) -> Self {
        Self::Seen(Rc::new(seen))
    }
}

impl<'a> From<Head<'a>> for Seen<'a> {
    fn from(head: Head<'a>) -> Self {
        Self {
            head,
            name: None,
            of: None,
        }
    }
}

impl<'a> Form<'a> {
    fn new(sig: &'a Sig<'a>, env: &Env<'a>, docs: &'a str) -> Self {
        Self {
            sig,
            env: env.open(&sig.generics),
            docs,
        }
    }

    pub fn ty(&self, ty: &'a Ty<'a>) -> T<'a> {
        T::Written(ty, self.env.clone())
    }

    /// The same, for one type of a generic.
    pub fn with(&self, name: &'a str, ty: T<'a>) -> Self {
        Self {
            env: self.env.with(Known::Is(name, ty)),
            ..self.clone()
        }
    }
}

impl<'a> Object<'a> {
    pub fn prop(&self, name: &str) -> Option<&Prop<'a>> {
        self.props.iter().find(|prop| prop.name == name)
    }

    /// Adds what another object has and this one doesn't.
    fn inherit(&mut self, other: &Self) {
        let known: std::collections::HashSet<&str> =
            self.props.iter().map(|prop| &*prop.name).collect();
        let new: Vec<Prop<'a>> = other
            .props
            .iter()
            .filter(|prop| !known.contains(&*prop.name))
            .cloned()
            .collect();
        self.props.extend(new);
        self.calls.extend(other.calls.iter().cloned());
        if self.news.is_empty() {
            self.news.clone_from(&other.news);
        }
        if self.index.is_none() {
            self.index.clone_from(&other.index);
        }
        self.is_partial |= other.is_partial;
    }
}

pub(super) struct Types<'a, 'w> {
    pub world: &'w World<'a>,
    depth: Cell<u32>,
    fuel: Cell<u32>,
    all_fuel: Cell<u64>,
    objects: RefCell<HashMap<Symbol<'a>, Rc<Object<'a>>>>,
    /// Whether an interface has fields only. A union of all nodes of a tree asks that for each of them.
    pub data: RefCell<HashMap<Symbol<'a>, bool>>,
    /// What types are that have no generics around them, by where they are written.
    known: RefCell<HashMap<(usize, Scope), Seen<'a>>>,
    bases: RefCell<HashMap<Symbol<'a>, Rc<[Seen<'a>]>>>,
    /// How many files there were when these were found.
    files: Cell<usize>,
    /// How often something was too deep. What is found then isn't kept.
    cuts: Cell<u32>,
    /// Whether somebody only asks if a type is wide, and how often that has kept something from being looked at.
    is_wide: Cell<bool>,
    skips: Cell<u32>,
    /// What the generics of a class or an interface are in the hands of a program: what the functions that give one make of
    /// them, with a text for that. Without any if they make different things.
    instances: RefCell<HashMap<Symbol<'a>, (Vec<T<'a>>, String)>>,
}

impl<'a, 'w> Types<'a, 'w> {
    pub fn new(world: &'w World<'a>) -> Self {
        Self {
            world,
            depth: Cell::new(0),
            fuel: Cell::new(0),
            all_fuel: Cell::new(ALL_FUEL),
            objects: RefCell::default(),
            data: RefCell::default(),
            known: RefCell::default(),
            bases: RefCell::default(),
            files: Cell::new(0),
            cuts: Cell::new(0),
            is_wide: Cell::new(false),
            skips: Cell::new(0),
            instances: RefCell::default(),
        }
    }

    /// A class or an interface with the generics that it mostly has: `Scale` of `scaleLinear<Range = number>(): Scale<Range>`
    /// has numbers.
    pub fn typical(&self, symbol: Symbol<'a>) -> Seen<'a> {
        let known = self.instances.borrow();
        let args = known
            .get(&symbol)
            .map(|it| it.0.clone())
            .unwrap_or_default();
        drop(known);
        if self.is_alias(symbol) {
            return self.entity(Entity::Symbol(symbol), args);
        }
        Head::Named(symbol, args).into()
    }

    /// How many classes have generics that are known, and how many have several.
    pub fn instances(&self) -> (usize, usize) {
        let known = self.instances.borrow();
        (
            known.len(),
            known.values().filter(|it| it.0.is_empty()).count(),
        )
    }

    /// Keeps what the generics of something are that a function gives, if that says something about each of them.
    pub fn learn(&self, seen: &Seen<'a>) {
        let Head::Named(symbol, args) = &seen.head else {
            return;
        };
        let is_done = |it: &(Vec<T<'a>>, String)| it.0.is_empty();
        if args.is_empty() || self.instances.borrow().get(symbol).is_some_and(is_done) {
            return;
        }
        let mut known = Vec::new();
        for arg in args {
            let mut arg = self.see(arg);
            for _ in 0..4 {
                let Head::Generic(generic, env) = &arg.head else {
                    break;
                };
                // Nobody says what it is, so it is the default if it has one.
                let default = generic.default.as_ref();
                let default = default.map(|ty| T::Written(ty, env.clone()));
                let Some(ty) = default.or_else(|| self.default_of(generic, env)) else {
                    return;
                };
                arg = self.see(&ty);
            }
            if matches!(
                arg.head,
                Head::Any | Head::Unknown | Head::AnyObject | Head::Generic(..) | Head::Computed
            ) {
                return;
            }
            known.push(arg.into());
        }
        let key = super::cross::key_of(
            &Head::Named(*symbol, known.clone()).into(),
            &Object::default(),
        );
        let mut all = self.instances.borrow_mut();
        let is_other = all.get(symbol).is_some_and(|it| it.1 != key);
        if is_other {
            known.clear();
        }
        all.insert(*symbol, (known, key));
    }

    /// Forms of a function, where a generic that says nothing about itself is what it is in the others:
    /// `scale<R = number>(range?: R[])` and `scale<R>(domain: number[], range: R[])`.
    pub fn told(&self, forms: &[Form<'a>]) -> Vec<Form<'a>> {
        let mut known: Vec<(&'a str, T<'a>)> = Vec::new();
        for form in forms {
            for generic in &form.sig.generics {
                if let Some(ty) = &generic.default
                    && !known.iter().any(|it| it.0 == generic.name)
                {
                    known.push((generic.name, form.ty(ty)));
                }
            }
        }
        // `file<T extends InputType>(path: string, data: InputByType[T])` takes all that `InputByType` has. But with a
        // `key: T` next to it, that would only be right for some keys.
        let is_index = |form: &Form<'a>, name: &str| {
            let types = form.sig.params.iter().filter_map(|it| it.ty.as_ref());
            types.map(|ty| use_of(ty, name)).max() == Some(Use::Index)
        };
        let tell = |form: &Form<'a>| {
            let open = form.sig.generics.iter().filter(|it| it.default.is_none());
            open.fold(form.clone(), |form, generic| {
                let known = known.iter().find(|it| it.0 == generic.name);
                match (known, &generic.limit) {
                    (Some((name, ty)), _) => form.with(name, ty.clone()),
                    (None, Some(limit)) if is_index(&form, generic.name) => {
                        form.with(generic.name, form.ty(limit))
                    }
                    _ => form,
                }
            })
        };
        forms.iter().map(tell).collect()
    }

    /// Allows the next declaration as many steps as the ones before.
    pub fn refuel(&self) {
        let all = self.all_fuel.get() + u64::from(self.fuel.get());
        let next = u32::try_from(all).map_or(FUEL, |all| all.min(FUEL));
        self.all_fuel.set(all - u64::from(next));
        self.fuel.set(next.max(LEAST_FUEL));
    }

    /// Before everything is looked at again: what was found while there were fewer files may be only a part.
    pub fn again(&self) {
        let files = self.world.files();
        if self.files.replace(files) != files {
            self.objects.borrow_mut().clear();
            self.known.borrow_mut().clear();
            self.bases.borrow_mut().clear();
        }
    }

    /// One step of whoever works with types. `false` if there have been too many.
    pub fn step(&self) -> bool {
        let fuel = self.fuel.get();
        self.fuel.set(fuel.saturating_sub(1));
        fuel > 0
    }

    /// Goes one level deeper. Gives nothing if that is too deep or took too long.
    fn deeper<R>(&self, look: impl FnOnce() -> R) -> Option<R> {
        let (depth, fuel) = (self.depth.get(), self.fuel.get());
        if depth == DEEPEST || fuel == 0 {
            self.cuts.set(self.cuts.get().wrapping_add(1));
            return None;
        }
        self.depth.set(depth + 1);
        self.fuel.set(fuel - 1);
        let out = look();
        self.depth.set(depth);
        Some(out)
    }

    /// What changes when something was left out, so that what is found then isn't kept.
    fn gaps(&self) -> (u32, u32) {
        (self.cuts.get(), self.skips.get())
    }

    /// Looks at a type from the outside.
    pub fn see(&self, ty: &T<'a>) -> Seen<'a> {
        match ty {
            T::Seen(seen) => (**seen).clone(),
            T::Written(ty, env) if env.frame.is_none() => {
                let key = (std::ptr::from_ref(*ty).addr(), env.scope);
                if let Some(known) = self.known.borrow().get(&key) {
                    return known.clone();
                }
                let gaps = self.gaps();
                let seen = self.written_now(ty, env);
                if gaps == self.gaps() {
                    self.known.borrow_mut().insert(key, seen.clone());
                }
                seen
            }
            T::Written(ty, env) => self.written_now(ty, env),
        }
    }

    fn written_now(&self, ty: &'a Ty<'a>, env: &Env<'a>) -> Seen<'a> {
        self.deeper(|| self.written(ty, env))
            .unwrap_or(Head::Computed.into())
    }

    fn written(&self, ty: &'a Ty<'a>, env: &Env<'a>) -> Seen<'a> {
        let at = |ty: &'a Ty<'a>| T::Written(ty, env.clone());
        let head = match ty {
            Ty::Name(path, args) => return self.name(path, args, env),
            Ty::Text(text) => Head::IsText(text.clone()),
            Ty::Number(text) if text.ends_with('n') => Head::BigInt,
            Ty::Number(text) => Head::IsNumber(text.clone()),
            Ty::Template(texts, all) => self.template(texts, all, env),
            Ty::Array(of) => Head::List(at(of)),
            Ty::Tuple(parts) => self.tuple(parts, env),
            Ty::Union(all) => return self.union(all.iter().map(at).collect()),
            Ty::Intersection(all) => return self.intersection(all.iter().map(at).collect()),
            Ty::Object(members) => Head::Object(Fields::Written(members, env.clone())),
            Ty::Mapped(it) => self.mapped(it, env),
            Ty::Func(sig) => Head::Object(Fields::Made(Rc::new(Object {
                calls: vec![Form::new(sig, env, "")],
                ..Object::default()
            }))),
            Ty::New(sig) => Head::Object(Fields::Made(Rc::new(Object {
                news: vec![Form::new(sig, env, "")],
                ..Object::default()
            }))),
            Ty::Keyof(of) => return self.keys(&self.see(&at(of))),
            Ty::Readonly(of) => return self.see(&at(of)),
            Ty::Unique => Head::Symbol,
            Ty::Infer(..) => Head::Computed,
            Ty::Index(of, index) => return self.index(&at(of), &at(index)),
            Ty::Conditional(all) => return self.conditional(all, env),
            Ty::Typeof(path, args) => {
                if path.rest.is_empty() && path.first == "this" {
                    return Head::This.into();
                }
                let found = self.world.path(env.scope, path);
                return match found {
                    Some(entity) => self.value(entity, args, env),
                    None => self.typeof_member(path, env),
                };
            }
            Ty::Import(file, path, args, is_typeof) => {
                let Some(scope) = self.world.other(env.scope, file) else {
                    return Head::Elsewhere.into();
                };
                let mut entity = Some(Entity::Module(scope));
                for name in [path.first]
                    .iter()
                    .chain(&path.rest)
                    .filter(|name| !name.is_empty())
                {
                    entity = entity.and_then(|entity| self.world.member(entity, name));
                }
                return match entity {
                    None => Head::Computed.into(),
                    Some(entity) if *is_typeof => self.value(entity, args, env),
                    Some(entity) => self.entity(entity, args.iter().map(at).collect()),
                };
            }
            Ty::Is(_, _, asserts) => {
                if *asserts {
                    Head::Void
                } else {
                    Head::Bool
                }
            }
        };
        head.into()
    }

    fn name(&self, path: &'a Path<'a>, args: &'a [Ty<'a>], env: &Env<'a>) -> Seen<'a> {
        let name = path.first;
        if path.rest.is_empty() {
            let mut frame = env.frame.as_ref();
            while let Some(it) = frame {
                match &it.known {
                    Known::Is(known, ty) if *known == name => return self.see(ty),
                    Known::Open(all) => {
                        if let Some(generic) = all.iter().find(|it| it.name == name) {
                            let inside = Env {
                                scope: env.scope,
                                frame: Some(Rc::clone(it)),
                            };
                            return Head::Generic(generic, inside).into();
                        }
                    }
                    Known::Is(..) => {}
                }
                frame = it.outer.as_ref();
            }
            if name == "this" {
                return Head::This.into();
            }
            // A package can have a function `never`, but no type of that name.
            if is_keyword(name) {
                return self.own(name, Vec::new());
            }
        }
        let args: Vec<T<'a>> = args.iter().map(|ty| T::Written(ty, env.clone())).collect();
        match self.world.path(env.scope, path) {
            Some(entity) => self.entity(entity, args),
            None if path.rest.is_empty() => self.own(name, args),
            None => {
                self.case(path, env)
                    .unwrap_or_else(|| match self.world.lookup(env.scope, name) {
                        Some(Entity::Elsewhere(_)) => Head::Elsewhere.into(),
                        Some(_) => Head::Computed.into(),
                        // `string | string[] | Locale | …`, of which nobody uses more than a text.
                        None if name == "Intl"
                            && matches!(
                                path.rest.last(),
                                Some(&"LocalesArgument" | &"UnicodeBCP47LocaleIdentifier")
                            ) =>
                        {
                            Head::String.into()
                        }
                        // `Intl.NumberFormat`
                        None => Head::Own(path.rest[path.rest.len() - 1], args).into(),
                    })
            }
        }
    }

    /// `Color.Red` as a type.
    fn case(&self, path: &'a Path<'a>, env: &Env<'a>) -> Option<Seen<'a>> {
        let (last, rest) = path.rest.split_last()?;
        let owner = Path {
            first: path.first,
            rest: rest.to_vec(),
        };
        let Entity::Symbol(symbol) = self.world.path(env.scope, &owner)? else {
            return None;
        };
        let cases = self.cases(symbol)?;
        let (_, value) = cases.into_iter().find(|(name, _)| name == last)?;
        Some(
            value
                .map_or(Head::Named(symbol, Vec::new()), |value| value)
                .into(),
        )
    }

    /// The names and the values of an enum. A value that is computed isn't known.
    pub fn cases(&self, symbol: Symbol<'a>) -> Option<Vec<(Cow<'a, str>, Option<Head<'a>>)>> {
        let mut out = Vec::new();
        let mut is_enum = false;
        for decl in self.world.decls(symbol) {
            let DeclKind::Enum(cases, _) = &decl.kind else {
                continue;
            };
            is_enum = true;
            let mut next = Some(0);
            for case in cases {
                let value = match &case.value {
                    Value::Next => next.map(|n: i64| Head::IsNumber(n.to_string().into())),
                    Value::Text(text) => Some(Head::IsText(text.clone())),
                    Value::Number(text) => Some(Head::IsNumber(text.clone())),
                    Value::Other => None,
                };
                next = match &value {
                    Some(Head::IsNumber(text)) => {
                        text.parse::<i64>().ok().and_then(|n| n.checked_add(1))
                    }
                    _ => None,
                };
                out.push((case.name.clone(), value));
            }
        }
        is_enum.then_some(out)
    }

    /// A type that a name of the package means.
    pub fn entity(&self, entity: Entity<'a>, args: Vec<T<'a>>) -> Seen<'a> {
        let symbol = match entity {
            Entity::Symbol(symbol) => symbol,
            Entity::Module(_) | Entity::Member(..) => return Head::Computed.into(),
            Entity::Elsewhere(_) => return Head::Elsewhere.into(),
        };
        for decl in self.world.decls(symbol) {
            match &decl.kind {
                DeclKind::Alias(generics, ty) => {
                    let env = self.bind(symbol.scope, generics, &args);
                    let mut seen = self.see(&T::Written(ty, env));
                    // The name that is nearest to who uses it says most.
                    if !matches!(seen.head, Head::Named(..)) {
                        seen.name = Some(symbol);
                    }
                    return seen;
                }
                // `interface Arguments extends Array<Argument> {}`
                DeclKind::Interface(it)
                    if it.members.is_empty()
                        && let [base @ Ty::Name(path, _)] = it.extends.as_slice()
                        && path.rest.is_empty()
                        && matches!(
                            path.first,
                            "Array" | "ReadonlyArray" | "ArrayLike" | "Iterable"
                        ) =>
                {
                    let env = self.bind(symbol.scope, &it.generics, &args);
                    let mut seen = self.see(&T::Written(base, env));
                    seen.name = Some(symbol);
                    return seen;
                }
                DeclKind::Interface(it) => {
                    let base = self.namesake(symbol, it, &args);
                    return base.unwrap_or_else(|| Head::Named(symbol, args).into());
                }
                DeclKind::Class(_) | DeclKind::Enum(..) => {
                    return Head::Named(symbol, args).into();
                }
                _ => {}
            }
        }
        Head::Computed.into()
    }

    /// `interface Editor extends original.Editor, Additions {}` is only a way to give the same type again.
    fn namesake(
        &self,
        symbol: Symbol<'a>,
        it: &'a Members<'a>,
        args: &[T<'a>],
    ) -> Option<Seen<'a>> {
        if !it.members.is_empty() || self.world.decls(symbol).len() > 1 {
            return None;
        }
        let env = self.bind(symbol.scope, &it.generics, args);
        let mut out = None;
        for base in &it.extends {
            let Ty::Name(path, _) = base else {
                return None;
            };
            let seen = self.see(&T::Written(base, env.clone()));
            let Head::Named(other, _) = seen.head else {
                return None;
            };
            if path.rest.last().is_some_and(|last| *last == symbol.name) && out.is_none() {
                out = Some(seen);
            } else if !self.world.decls(other).iter().all(|decl| {
                matches!(&decl.kind, DeclKind::Interface(it) if it.members.is_empty() && it.extends.is_empty())
            }) {
                return None;
            }
        }
        out
    }

    /// Whether something is a `type`, and no interface or class.
    pub fn is_alias(&self, symbol: Symbol<'a>) -> bool {
        let decls = self.world.decls(symbol);
        decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::Alias(..)))
    }

    /// Whether an alias has generics.
    pub fn is_generic(&self, symbol: Symbol<'a>) -> bool {
        let decls = self.world.decls(symbol);
        decls
            .iter()
            .any(|decl| matches!(&decl.kind, DeclKind::Alias(generics, _) if !generics.is_empty()))
    }

    /// Gives generics their types, or what they are without any.
    fn bind(&self, scope: Scope, generics: &'a [Generic<'a>], args: &[T<'a>]) -> Env<'a> {
        let mut env = Env::new(scope);
        for (i, generic) in generics.iter().enumerate() {
            let ty = match (args.get(i), &generic.default, &generic.limit) {
                (Some(ty), ..) => ty.clone(),
                (None, Some(ty), _) | (None, None, Some(ty)) => T::Written(ty, env.clone()),
                (None, None, None) => Head::Unknown.into(),
            };
            env = env.with(Known::Is(generic.name, ty));
        }
        env
    }

    /// What a generic of a function can be: what it extends, or its default if that says more.
    pub fn default_of(&self, generic: &'a Generic<'a>, env: &Env<'a>) -> Option<T<'a>> {
        // Inside of its own limit, as in `T extends Node<T>`, it is anything.
        let env = env.with(Known::Is(generic.name, Head::Any.into()));
        let ty = |ty: &'a Ty<'a>| T::Written(ty, env.clone());
        let is_any = |seen: &Seen<'a>| {
            matches!(
                seen.head,
                Head::Any | Head::Unknown | Head::AnyObject | Head::Never
            )
        };
        let says = |ty: &T<'a>| {
            let seen = self.see(ty);
            // `Record<string, any>` doesn't say much more.
            let is_record = matches!(seen.head, Head::Object(_))
                && self.object(&seen).is_some_and(|object| {
                    let value = object.index.as_ref().map(|(_, value)| self.see(value));
                    object.props.is_empty() && value.is_some_and(|value| is_any(&value))
                });
            !is_any(&seen) && !is_record
        };
        let (limit, default) = (
            generic.limit.as_ref().map(ty),
            generic.default.as_ref().map(ty),
        );
        limit
            .clone()
            .filter(says)
            .or_else(|| default.filter(says))
            .or(limit)
    }

    /// The members of a type, where a generic is what it can be. `None` if that could be anything.
    fn known_parts(&self, seen: &Seen<'a>) -> Option<Vec<Seen<'a>>> {
        match &seen.head {
            Head::Generic(generic, env) => {
                let ty = self.default_of(generic, env)?;
                self.deeper(|| self.known_parts(&self.see(&ty))).flatten()
            }
            Head::Computed | Head::Elsewhere => None,
            _ => Some(self.parts(seen)),
        }
    }

    /// A name that the package doesn't declare.
    fn own(&self, name: &'a str, mut args: Vec<T<'a>>) -> Seen<'a> {
        let is_free = args.is_empty();
        let mut arg = |i: usize| -> T<'a> {
            if i < args.len() {
                std::mem::replace(&mut args[i], Head::Any.into())
            } else {
                Head::Any.into()
            }
        };
        let head = match name {
            "any" => Head::Any,
            "unknown" => Head::Unknown,
            "never" => Head::Never,
            "void" => Head::Void,
            "undefined" => Head::Undefined,
            "null" => Head::Null,
            "boolean" | "Boolean" => Head::Bool,
            "true" => Head::IsBool(true),
            "false" => Head::IsBool(false),
            "number" | "Number" => Head::Number,
            "bigint" | "BigInt" => Head::BigInt,
            "string" | "String" => Head::String,
            "symbol" | "Symbol" => Head::Symbol,
            "object" | "Object" => Head::AnyObject,
            "Array" | "ReadonlyArray" => Head::List(arg(0)),
            "NoInfer" | "Readonly" => return self.see(&arg(0)),
            "Awaited" => return self.awaited(&arg(0)),
            "NonNullable" => {
                let parts = self.parts(&self.see(&arg(0)));
                let parts = parts
                    .into_iter()
                    .filter(|it| !matches!(it.head, Head::Null | Head::Undefined));
                return self.join(parts.collect());
            }
            "Exclude" | "Extract" => {
                let (from, what) = (self.see(&arg(0)), arg(1));
                let mut out = Vec::new();
                for part in self.parts(&from) {
                    match self.is_a(&part, &what, &mut Vec::new()) {
                        Some(is) if is == (name == "Extract") => out.push(part),
                        Some(_) => {}
                        None => return Head::Computed.into(),
                    }
                }
                return self.join(out);
            }
            "Partial" | "Required" => {
                let of = self.see(&arg(0));
                return self.each(&of, |object| {
                    for prop in &mut object.props {
                        prop.is_optional = name == "Partial";
                    }
                });
            }
            "Pick" | "Omit" => {
                let (of, keys) = (self.see(&arg(0)), self.texts(&self.see(&arg(1))));
                let Some(keys) = keys else {
                    return Head::Computed.into();
                };
                return self.each(&of, |object| {
                    object
                        .props
                        .retain(|prop| keys.contains(&prop.name) == (name == "Pick"));
                });
            }
            "Record" => {
                let (key, value) = (self.see(&arg(0)), arg(1));
                // `Shape = Record<never, Type>` is how a generic begins with none, and says what the others are.
                let key = match key.head {
                    Head::Never => Head::String.into(),
                    _ => key,
                };
                return self.record(&key, |_| value.clone(), false);
            }
            // `ReturnType<typeof Uint8Array.of>`, which is one way to write `Uint8Array`.
            "ReturnType"
                if let T::Written(Ty::Typeof(path, _), env) = &arg(0)
                    && path.first.ends_with("Array")
                    && matches!(path.rest[..], ["of" | "from"])
                    && self.world.lookup(env.scope, path.first).is_none() =>
            {
                Head::Own(path.first, Vec::new())
            }
            "ReturnType" | "Parameters" | "InstanceType" | "ConstructorParameters" => {
                let of = self.see(&arg(0));
                return self.part_of_function(&of, name);
            }
            "Uppercase" | "Lowercase" | "Capitalize" | "Uncapitalize" => {
                if is_free {
                    return Head::String.into();
                }
                let of = self.see(&arg(0));
                let parts = self.parts(&of).into_iter().map(|part| match part.head {
                    Head::IsText(text) => Head::IsText(change_case(name, &text).into()).into(),
                    _ => Head::String.into(),
                });
                return self.join(parts.collect());
            }
            _ => Head::Own(name, args),
        };
        head.into()
    }

    /// `T` of `Promise<Promise<T>>`.
    pub fn awaited(&self, ty: &T<'a>) -> Seen<'a> {
        let seen = self.see(ty);
        let parts = self.parts(&seen);
        let is_promise = |it: &Seen<'a>| matches!(it.head, Head::Own("Promise" | "PromiseLike", _));
        if !parts.iter().any(is_promise) {
            return seen;
        }
        let parts = parts.into_iter().map(|part| match &part.head {
            Head::Own("Promise" | "PromiseLike", args) => {
                let inner = args.first().cloned().unwrap_or(Head::Any.into());
                self.deeper(|| self.awaited(&inner))
                    .unwrap_or(Head::Computed.into())
            }
            _ => part,
        });
        self.join(parts.collect())
    }

    fn part_of_function(&self, of: &Seen<'a>, what: &str) -> Seen<'a> {
        let is_class = matches!(what, "InstanceType" | "ConstructorParameters");
        if let (Head::Value(symbol), "InstanceType") = (&of.head, what) {
            return Head::Named(*symbol, Vec::new()).into();
        }
        if matches!(of.head, Head::Any) {
            return Head::Any.into();
        }
        let Some(object) = self.object(of) else {
            return Head::Computed.into();
        };
        // TypeScript takes the last form too.
        let forms = if is_class {
            &object.news
        } else {
            &object.calls
        };
        let Some(form) = forms.last() else {
            return Head::Computed.into();
        };
        if matches!(what, "ReturnType" | "InstanceType") {
            return match &form.sig.result {
                Some(ty) => self.see(&form.ty(ty)),
                None => Head::Any.into(),
            };
        }
        let parts = form.sig.params.iter().map(|param| TuplePart {
            name: param.name,
            ty: param.ty.as_ref().map_or(Head::Any.into(), |ty| form.ty(ty)),
            is_optional: param.is_optional,
            is_rest: param.is_rest,
        });
        Head::Tuple(parts.collect()).into()
    }

    /// The members of a union, or the type itself.
    pub fn parts(&self, seen: &Seen<'a>) -> Vec<Seen<'a>> {
        match &seen.head {
            Head::Union(all) => all.to_vec(),
            Head::Never => Vec::new(),
            _ => vec![seen.clone()],
        }
    }

    fn union(&self, all: Vec<T<'a>>) -> Seen<'a> {
        let mut parts = Vec::new();
        // `Side | undefined` is still called `Side`.
        let mut names = Vec::new();
        for ty in &all {
            let seen = self.see(ty);
            if !matches!(seen.head, Head::Undefined | Head::Null | Head::Void) {
                names.push(seen.name);
            }
            match &seen.head {
                Head::Any | Head::Unknown => return seen.head.into(),
                Head::Union(inner) => parts.extend(inner.iter().map(|part| Seen {
                    of: seen.name.or(part.of),
                    ..part.clone()
                })),
                Head::Never => {}
                _ => parts.push(seen),
            }
            if parts.len() > WIDEST {
                return Head::Computed.into();
            }
        }
        let seen = self.join(parts);
        match names.as_slice() {
            [Some(name)] => Seen {
                name: Some(*name),
                ..seen
            },
            _ => seen,
        }
    }

    /// A union of types that are none themselves.
    fn join(&self, parts: Vec<Seen<'a>>) -> Seen<'a> {
        let mut out: Vec<Seen<'a>> = Vec::new();
        // `true | false`
        let mut bools = [false; 2];
        for part in parts {
            let is_known = out.iter().any(|it| match (&it.head, &part.head) {
                (Head::IsText(a), Head::IsText(b)) | (Head::IsNumber(a), Head::IsNumber(b)) => {
                    a == b
                }
                (Head::String, Head::String)
                | (Head::Number, Head::Number)
                | (Head::Null, Head::Null)
                | (Head::Undefined | Head::Void, Head::Undefined | Head::Void)
                | (Head::Bool, Head::Bool | Head::IsBool(_)) => true,
                (Head::Named(a, x), Head::Named(b, y)) => a == b && x.is_empty() && y.is_empty(),
                (Head::Own(a, x), Head::Own(b, y)) => a == b && x.is_empty() && y.is_empty(),
                _ => false,
            });
            if let Head::IsBool(is) = part.head {
                bools[usize::from(is)] = true;
                if bools == [true, true] {
                    out.retain(|it| !matches!(it.head, Head::IsBool(_)));
                    out.push(Head::Bool.into());
                    continue;
                }
            }
            if !is_known {
                out.push(part);
            }
        }
        match out.len() {
            0 => Head::Never.into(),
            1 => out.remove(0),
            _ => Head::Union(out.into()).into(),
        }
    }

    fn intersection(&self, all: Vec<T<'a>>) -> Seen<'a> {
        let all: Vec<Seen<'a>> = all.iter().map(|ty| self.see(ty)).collect();
        if all.iter().any(|it| matches!(it.head, Head::Never)) {
            return Head::Never.into();
        }
        // `string & {}` is a trick that keeps the names of `"a" | string` in editors.
        let is_simple = |it: &&Seen<'a>| {
            matches!(
                it.head,
                Head::String
                    | Head::Number
                    | Head::IsText(_)
                    | Head::IsNumber(_)
                    | Head::Bool
                    | Head::BigInt
            )
        };
        if let Some(simple) = all.iter().find(is_simple) {
            return simple.clone();
        }
        // `(A | B) & C`
        if let Some((i, parts)) = all.iter().enumerate().find_map(|(i, it)| match &it.head {
            Head::Union(parts) => Some((i, parts)),
            _ => None,
        }) {
            let each = parts.iter().map(|part| {
                let with = all
                    .iter()
                    .enumerate()
                    .map(|(k, it)| if k == i { part.clone() } else { it.clone() });
                self.deeper(|| self.intersection(with.map(T::from).collect()))
                    .unwrap_or(Head::Computed.into())
            });
            return self.join(each.collect());
        }
        // `Token[] & { links: Links }`
        let is_list =
            |it: &&Seen<'a>| matches!(it.head, Head::List(_) | Head::Tuple(_) | Head::Own(..));
        if let Some(list) = all.iter().find(is_list) {
            return list.clone();
        }
        // `Options & { async: false }` is still called `Options`.
        let mut names = all.iter().filter_map(|it| match it.head {
            Head::Named(symbol, _) => Some(symbol),
            _ => it.name,
        });
        let known = names.next().filter(|_| names.next().is_none());
        let mut out = Object::default();
        let mut name = None;
        for it in &all {
            if matches!(it.head, Head::Any) {
                return Head::Any.into();
            }
            if matches!(it.head, Head::Unknown | Head::AnyObject) {
                continue;
            }
            let Some(object) = self.object(it) else {
                return Head::Computed.into();
            };
            if object.props.is_empty()
                && object.calls.is_empty()
                && object.news.is_empty()
                && object.index.is_none()
            {
                continue;
            }
            name = match (&name, &it.head) {
                (None, _) => Some(it.clone()),
                _ => Some(Head::Computed.into()),
            };
            out.class = out.class.or(object.class);
            // Where both have a field, it is what both say. The second one is mostly the narrower one.
            for prop in &object.props {
                match out.props.iter_mut().find(|known| known.name == prop.name) {
                    Some(known) => {
                        let is_optional = known.is_optional && prop.is_optional;
                        let what = match (&known.what, &prop.what) {
                            (What::Value(a), What::Value(b))
                                if !self.is_wide(b) || self.is_wide(a) =>
                            {
                                What::Value(b.clone())
                            }
                            (What::Method(a), What::Method(b)) => {
                                What::Method([&a[..], &b[..]].concat())
                            }
                            _ => known.what.clone(),
                        };
                        *known = Prop {
                            what,
                            is_optional,
                            ..known.clone()
                        };
                    }
                    None => out.props.push(prop.clone()),
                }
            }
            let rest = Object {
                props: Vec::new(),
                ..(*object).clone()
            };
            out.inherit(&rest);
        }
        match name {
            // Only one of them says something: it is still itself.
            Some(only) if !matches!(only.head, Head::Computed) => only,
            _ => Seen {
                head: Head::Object(Fields::Made(Rc::new(out))),
                name: known,
                of: None,
            },
        }
    }

    /// Whether a type says nothing. For that, nobody has to know what the fields of the fields of `A & B` are, each of which
    /// can be `A & B` again.
    fn is_wide(&self, ty: &T<'a>) -> bool {
        let skips = self.skips.get();
        if self.is_wide.replace(true) {
            self.skips.set(skips.wrapping_add(1));
            return false;
        }
        let head = self.see(ty).head;
        self.is_wide.set(false);
        self.skips.set(skips);
        matches!(head, Head::Any | Head::Unknown | Head::Computed)
    }

    fn template(&self, texts: &[&'a str], all: &'a [Ty<'a>], env: &Env<'a>) -> Head<'a> {
        let mut out = vec![
            texts
                .first()
                .map_or(String::new(), |text| (*text).to_owned()),
        ];
        for (ty, after) in all.iter().zip(texts.iter().skip(1)) {
            let seen = self.see(&T::Written(ty, env.clone()));
            let mut next = Vec::new();
            for part in self.parts(&seen) {
                let (Head::IsText(text) | Head::IsNumber(text)) = &part.head else {
                    return Head::String;
                };
                next.extend(out.iter().map(|before| format!("{before}{text}{after}")));
            }
            if next.len() > WIDEST {
                return Head::String;
            }
            out = next;
        }
        if out.iter().any(|text| text.contains('\\')) {
            return Head::String;
        }
        self.join(
            out.into_iter()
                .map(|text| Head::IsText(text.into()).into())
                .collect(),
        )
        .head
    }

    /// `[A, ...B, C?]`, with everything in `B` that is known.
    fn tuple(&self, parts: &'a [super::tree::Part<'a>], env: &Env<'a>) -> Head<'a> {
        let mut out = Vec::new();
        for part in parts {
            let ty = T::Written(&part.ty, env.clone());
            if part.is_rest
                && let Head::Tuple(inner) = self.see(&ty).head
            {
                out.extend(inner.iter().cloned());
                continue;
            }
            out.push(TuplePart {
                name: part.name,
                ty,
                is_optional: part.is_optional,
                is_rest: part.is_rest,
            });
        }
        Head::Tuple(out.into())
    }

    /// The type of a value: `typeof name`.
    pub fn value(&self, entity: Entity<'a>, args: &'a [Ty<'a>], env: &Env<'a>) -> Seen<'a> {
        let symbol = match entity {
            Entity::Symbol(symbol) => symbol,
            Entity::Module(scope) => return self.module(scope).into(),
            Entity::Elsewhere(_) => return Head::Elsewhere.into(),
            Entity::Member(symbol, name) => {
                let found = self.field_of(symbol, name);
                return found.map_or(Head::Computed.into(), |prop| self.prop_type(&prop));
            }
        };
        let mut calls = Vec::new();
        for decl in self.world.decls(symbol) {
            match &decl.kind {
                DeclKind::Value(Some(ty)) => {
                    return self.see(&T::Written(ty, Env::new(symbol.scope)));
                }
                DeclKind::Value(None) => return Head::Any.into(),
                DeclKind::Class(_) | DeclKind::Enum(..) => return Head::Value(symbol).into(),
                DeclKind::Func(sig) => {
                    let outer = Env::new(symbol.scope);
                    let mut form = Form::new(sig, &outer, decl.docs);
                    // `typeof f<string>`
                    if !args.is_empty() {
                        let args: Vec<T<'a>> =
                            args.iter().map(|ty| T::Written(ty, env.clone())).collect();
                        form.env = self.bind(symbol.scope, &sig.generics, &args);
                    }
                    calls.push(form);
                }
                _ => {}
            }
        }
        let mut object = self
            .world
            .space(symbol)
            .map(|space| self.module_object(space))
            .unwrap_or_default();
        object.calls = calls;
        object.symbol = Some(symbol);
        Head::Object(Fields::Made(Rc::new(object))).into()
    }

    /// A field of a value.
    pub fn field_of(&self, symbol: Symbol<'a>, name: &str) -> Option<Prop<'a>> {
        let of = self.value(Entity::Symbol(symbol), &[], &Env::new(symbol.scope));
        self.object(&of)?.prop(name).cloned()
    }

    /// `typeof a.b`, where `b` is no declaration of a namespace but a field of `a`.
    fn typeof_member(&self, path: &'a Path<'a>, env: &Env<'a>) -> Seen<'a> {
        let Some(entity) = self.world.lookup(env.scope, path.first) else {
            // `typeof globalThis`, or a value of the browser.
            return match path.first {
                "NaN" | "Infinity" => Head::IsNumber(path.first.into()).into(),
                _ => Head::Computed.into(),
            };
        };
        let mut at = self.value(entity, &[], env);
        for name in &path.rest {
            let next = match &at.head {
                Head::Value(symbol) => {
                    let case = self
                        .cases(*symbol)
                        .and_then(|all| all.into_iter().find(|(it, _)| it == name));
                    match case {
                        Some((_, value)) => {
                            Some(value.unwrap_or(Head::Named(*symbol, Vec::new())).into())
                        }
                        None => self
                            .statics(*symbol)
                            .prop(name)
                            .map(|prop| self.prop_type(prop)),
                    }
                }
                _ => self
                    .object(&at)
                    .and_then(|object| object.prop(name).map(|prop| self.prop_type(prop))),
            };
            match next {
                Some(next) => at = next,
                None => return Head::Computed.into(),
            }
        }
        at
    }

    fn module(&self, scope: Scope) -> Head<'a> {
        Head::Object(Fields::Made(Rc::new(self.module_object(scope))))
    }

    /// The values that a module or a namespace has.
    fn module_object(&self, scope: Scope) -> Object<'a> {
        let mut out = Object::default();
        for export in self.world.exports(scope) {
            let docs = match export.entity {
                Entity::Symbol(symbol) if self.is_value(symbol) => self
                    .world
                    .decls(symbol)
                    .first()
                    .map_or("", |decl| decl.docs),
                Entity::Module(_) => "",
                _ => continue,
            };
            if export.is_type || matches!(&*export.name, "=" | "default") {
                continue;
            }
            // Looked at only when somebody needs it.
            let seen = match export.entity {
                Entity::Symbol(symbol) => self.value(Entity::Symbol(symbol), &[], &Env::new(scope)),
                entity => self
                    .deeper(|| self.value(entity, &[], &Env::new(scope)))
                    .unwrap_or(Head::Computed.into()),
            };
            out.props.push(Prop {
                name: export.name,
                what: What::Value(seen.into()),
                is_optional: false,
                is_readonly: true,
                docs,
                owner: None,
            });
        }
        out
    }

    /// Whether a symbol is there when the program runs.
    pub fn is_value(&self, symbol: Symbol<'a>) -> bool {
        self.world
            .decls(symbol)
            .iter()
            .any(|decl| match &decl.kind {
                DeclKind::Func(_)
                | DeclKind::Value(_)
                | DeclKind::Class(_)
                | DeclKind::Enum(..) => true,
                DeclKind::Namespace(body) => body.decls.iter().any(|decl| {
                    matches!(
                        decl.kind,
                        DeclKind::Func(_)
                            | DeclKind::Value(_)
                            | DeclKind::Class(_)
                            | DeclKind::Enum(..)
                    )
                }),
                _ => false,
            })
    }

    pub fn prop_type(&self, prop: &Prop<'a>) -> Seen<'a> {
        match &prop.what {
            What::Value(ty) => {
                let seen = self.see(ty);
                if prop.is_optional {
                    let all = [self.parts(&seen), vec![Head::Undefined.into()]].concat();
                    Seen {
                        name: seen.name,
                        ..self.join(all)
                    }
                } else {
                    seen
                }
            }
            What::Method(forms) => Head::Object(Fields::Made(Rc::new(Object {
                calls: forms.clone(),
                ..Object::default()
            })))
            .into(),
        }
    }

    /// Everything that a type has. `None` if it isn't one that has fields.
    pub fn object(&self, seen: &Seen<'a>) -> Option<Rc<Object<'a>>> {
        match &seen.head {
            Head::Object(Fields::Made(object)) => Some(Rc::clone(object)),
            Head::Object(Fields::Written(members, env)) => {
                Some(Rc::new(self.fields(members, env, None, false)))
            }
            Head::Named(symbol, args) => self.deeper(|| self.instance(*symbol, args)).flatten(),
            Head::Value(symbol) => Some(Rc::new(self.class_object(*symbol))),
            Head::Generic(generic, env) => {
                let ty = self.default_of(generic, env)?;
                self.deeper(|| self.object(&self.see(&ty))).flatten()
            }
            _ => None,
        }
    }

    /// What a class or an interface has, with everything that it extends.
    fn instance(&self, symbol: Symbol<'a>, args: &[T<'a>]) -> Option<Rc<Object<'a>>> {
        if args.is_empty()
            && let Some(known) = self.objects.borrow().get(&symbol)
        {
            return Some(Rc::clone(known));
        }
        let skips = self.skips.get();
        let mut out = Object::default();
        let mut bases = Vec::new();
        let mut is_one = false;
        for decl in self.world.decls(symbol) {
            let Some(it) = object_of(decl) else { continue };
            is_one = true;
            let env = self.bind(symbol.scope, &it.generics, args);
            let own = self.fields(&it.members, &env, Some(symbol), false);
            // Interfaces that are declared in parts can have forms of the same method in each.
            for prop in own.props {
                match out.props.iter_mut().find(|known| known.name == prop.name) {
                    Some(Prop {
                        what: What::Method(all),
                        ..
                    }) => {
                        if let What::Method(more) = prop.what {
                            all.extend(more);
                        }
                    }
                    Some(_) => {}
                    None => out.props.push(prop),
                }
            }
            out.calls.extend(own.calls);
            // The constructor of a class belongs to the class, not to what it makes.
            if matches!(decl.kind, DeclKind::Interface(_)) {
                out.news.extend(own.news);
            }
            out.index = out.index.or(own.index);
            bases.extend(it.extends.iter().map(|ty| T::Written(ty, env.clone())));
        }
        if !is_one {
            return None;
        }
        for base in &bases {
            let seen = self.see(base);
            // `extends EventEmitter` of Node, or `extends Mixin(Base)`.
            match self.object(&seen) {
                Some(base) => out.inherit(&base),
                None => out.is_partial = true,
            }
        }
        let out = Rc::new(out);
        // Not what was given up in the middle.
        let is_whole = self.fuel.get() > 0 && self.depth.get() < DEEPEST / 2;
        if args.is_empty() && is_whole && skips == self.skips.get() {
            self.objects.borrow_mut().insert(symbol, Rc::clone(&out));
        }
        Some(out)
    }

    /// The types that a class or an interface extends or implements.
    pub fn bases(&self, symbol: Symbol<'a>) -> Rc<[Seen<'a>]> {
        if let Some(known) = self.bases.borrow().get(&symbol) {
            return Rc::clone(known);
        }
        let gaps = self.gaps();
        let mut out = Vec::new();
        for decl in self.world.decls(symbol) {
            if let Some(it) = object_of(decl) {
                let env = self.bind(symbol.scope, &it.generics, &[]);
                let all = it.extends.iter().chain(&it.implements);
                out.extend(all.map(|ty| self.see(&T::Written(ty, env.clone()))));
            }
        }
        let out: Rc<[Seen<'a>]> = out.into();
        if gaps == self.gaps() {
            self.bases.borrow_mut().insert(symbol, Rc::clone(&out));
        }
        out
    }

    /// The static members of a class. Its constructors are the `news`.
    pub fn statics(&self, symbol: Symbol<'a>) -> Object<'a> {
        let mut out = Object {
            class: Some(symbol),
            ..Object::default()
        };
        let mut at = Some(symbol);
        let mut seen = Vec::new();
        // A class without a constructor has the one of its base.
        while let Some(symbol) = at.take() {
            seen.push(symbol);
            for decl in self.world.decls(symbol) {
                if let DeclKind::Class(it) = &decl.kind {
                    let env = self.bind(symbol.scope, &it.generics, &[]);
                    let own = self.fields(&it.members, &env, Some(symbol), true);
                    let has_new = it
                        .members
                        .iter()
                        .any(|member| matches!(member.kind, MemberKind::New(_)));
                    let base = it
                        .extends
                        .first()
                        .filter(|_| !has_new && out.news.is_empty());
                    if seen.len() == 1 {
                        out.inherit(&own);
                    } else if out.news.is_empty() {
                        out.news = own.news;
                    }
                    at = base.and_then(|ty| match self.see(&T::Written(ty, env)).head {
                        Head::Named(base, _) if !seen.contains(&base) => Some(base),
                        _ => None,
                    });
                }
            }
        }
        out
    }

    /// A class or an enum as a value.
    fn class_object(&self, symbol: Symbol<'a>) -> Object<'a> {
        let Some(cases) = self.cases(symbol) else {
            return self.statics(symbol);
        };
        let props = cases.into_iter().map(|(name, value)| Prop {
            name,
            what: What::Value(value.unwrap_or(Head::Named(symbol, Vec::new())).into()),
            is_optional: false,
            is_readonly: true,
            docs: "",
            owner: None,
        });
        Object {
            props: props.collect(),
            ..Object::default()
        }
    }

    /// The members between `{` and `}`.
    fn fields(
        &self,
        members: &'a [Member<'a>],
        env: &Env<'a>,
        owner: Option<Symbol<'a>>,
        statics: bool,
    ) -> Object<'a> {
        let mut out = Object::default();
        let mut places: HashMap<Cow<'a, str>, usize> = HashMap::new();
        for member in members {
            match &member.kind {
                MemberKind::Call(sig) => out.calls.push(Form::new(sig, env, member.docs)),
                // A constructor that is `private` is none.
                MemberKind::New(sig) if !member.is_hidden => {
                    out.news.push(Form::new(sig, env, member.docs))
                }
                MemberKind::Index(key, value) => {
                    out.index =
                        Some((T::Written(key, env.clone()), T::Written(value, env.clone())));
                }
                _ => {}
            }
            let Key::Name(name) = &member.key else {
                continue;
            };
            if member.is_hidden || member.is_static != statics {
                continue;
            }
            let ty = |ty: &'a Option<Ty<'a>>| {
                What::Value(
                    ty.as_ref()
                        .map_or(Head::Any.into(), |ty| T::Written(ty, env.clone())),
                )
            };
            let what = match &member.kind {
                MemberKind::Property(of) | MemberKind::Get(of) | MemberKind::Set(of) => ty(of),
                MemberKind::Method(sig) => What::Method(vec![Form::new(sig, env, member.docs)]),
                _ => continue,
            };
            if let Some(at) = places.get(name) {
                let known = &mut out.props[*at];
                known.is_readonly &= !matches!(member.kind, MemberKind::Set(_));
                match (&mut known.what, what) {
                    (What::Method(all), What::Method(more)) => all.extend(more),
                    // What `get` says counts, as `set` often takes more.
                    (What::Value(old), What::Value(new))
                        if matches!(member.kind, MemberKind::Get(_)) =>
                    {
                        *old = new
                    }
                    _ => {}
                }
                continue;
            }
            places.insert(name.clone(), out.props.len());
            out.props.push(Prop {
                name: name.clone(),
                what,
                is_optional: member.is_optional,
                is_readonly: member.is_readonly || matches!(member.kind, MemberKind::Get(_)),
                docs: member.docs,
                owner,
            });
        }
        out
    }

    /// Changes a copy of an object, or of each one in a union.
    fn each(&self, of: &Seen<'a>, change: impl Fn(&mut Object<'a>)) -> Seen<'a> {
        let parts = self
            .parts(of)
            .into_iter()
            .map(|part| match (&part.head, self.object(&part)) {
                (_, Some(object)) => {
                    let mut object = (*object).clone();
                    change(&mut object);
                    Seen {
                        head: Head::Object(Fields::Made(Rc::new(object))),
                        // `Partial<Options>` still looks like `Options` to people.
                        of: None,
                        name: match part.head {
                            Head::Named(symbol, _) => Some(symbol),
                            _ => part.name,
                        },
                    }
                }
                (Head::Any, _) => part,
                _ => Head::Computed.into(),
            });
        self.join(parts.collect())
    }

    /// The texts of a union of texts.
    pub fn texts(&self, seen: &Seen<'a>) -> Option<Vec<Cow<'a, str>>> {
        let parts = self.parts(seen).into_iter().map(|part| match part.head {
            Head::IsText(text) | Head::IsNumber(text) => Some(text),
            _ => None,
        });
        parts.collect()
    }

    /// `keyof T`
    fn keys(&self, of: &Seen<'a>) -> Seen<'a> {
        // `pick<T, K extends keyof T>(from: T, ...names: K[])` is for names of any object.
        let is_generic = matches!(of.head, Head::Generic(..));
        let of = match &of.head {
            Head::Generic(generic, env) => &self
                .default_of(generic, env)
                .map_or(Head::Any.into(), |limit| self.see(&limit)),
            _ => of,
        };
        if matches!(of.head, Head::Any) || is_generic && matches!(of.head, Head::AnyObject) {
            return Head::String.into();
        }
        // `keyof HTMLElementEventMap`
        if matches!(of.head, Head::Own(name, _) if name.ends_with("Map") && name.len() > 3) {
            return Head::String.into();
        }
        let Some(object) = self.object(of) else {
            return Head::Computed.into();
        };
        if is_generic && object.props.is_empty() && object.index.is_none() {
            return Head::String.into();
        }
        let mut out: Vec<Seen<'a>> = object
            .props
            .iter()
            .map(|prop| Head::IsText(prop.name.clone()).into())
            .collect();
        if let Some((key, _)) = &object.index {
            out.push(self.see(key));
        }
        self.join(out)
    }

    /// `T["a"]`
    fn index(&self, of: &T<'a>, at: &T<'a>) -> Seen<'a> {
        let (of, at) = (self.see(of), self.see(at));
        let mut out = Vec::new();
        for of in self.parts(&of) {
            for at in self.parts(&at) {
                let found = self.field(&of, &at);
                match &found.head {
                    Head::Union(all) => out.extend(all.iter().cloned()),
                    Head::Any | Head::Computed | Head::Unknown => return found,
                    _ => out.push(found),
                }
                if out.len() > WIDEST {
                    return Head::Computed.into();
                }
            }
        }
        self.join(out)
    }

    fn field(&self, of: &Seen<'a>, at: &Seen<'a>) -> Seen<'a> {
        let is_number = matches!(at.head, Head::Number | Head::IsNumber(_));
        match (&of.head, &at.head) {
            (Head::Any, _) => return Head::Any.into(),
            // `HTMLElementTagNameMap["div"]`, `HTMLElementEventMap["click"]`
            (Head::Own(name, _), _) if name.ends_with("ElementTagNameMap") => {
                return Head::Own("Element", Vec::new()).into();
            }
            (Head::Own(name, _), _) if name.ends_with("EventMap") => {
                return Head::Own("Event", Vec::new()).into();
            }
            (Head::List(of), _) if is_number => return self.see(of),
            (Head::Tuple(parts), Head::IsNumber(n)) => {
                let part = n.parse::<usize>().ok().and_then(|n| parts.get(n));
                return part.map_or(Head::Computed.into(), |part| self.see(&part.ty));
            }
            (Head::Tuple(parts), Head::Number) => {
                return self.union(parts.iter().map(|part| part.ty.clone()).collect());
            }
            (Head::Tuple(_) | Head::List(_), Head::IsText(text)) if text == "length" => {
                return Head::Number.into();
            }
            _ => {}
        }
        let Some(object) = self.object(of) else {
            return Head::Computed.into();
        };
        if let Head::IsText(name) | Head::IsNumber(name) = &at.head
            && let Some(prop) = object.prop(name)
        {
            return self.prop_type(prop);
        }
        match &object.index {
            Some((_, value)) => self.see(value),
            None => Head::Computed.into(),
        }
    }

    /// `{ [K in Keys]: T }`
    fn record(
        &self,
        keys: &Seen<'a>,
        value: impl Fn(&Seen<'a>) -> T<'a>,
        is_optional: bool,
    ) -> Seen<'a> {
        let mut out = Object::default();
        for key in self.parts(keys) {
            match &key.head {
                Head::IsText(name) | Head::IsNumber(name) => out.props.push(Prop {
                    name: name.clone(),
                    what: What::Value(value(&key)),
                    is_optional,
                    is_readonly: false,
                    docs: "",
                    owner: None,
                }),
                Head::String | Head::Number | Head::Any => {
                    out.index = Some((key.clone().into(), value(&key)))
                }
                Head::Symbol => {}
                Head::Named(symbol, _) if self.cases(*symbol).is_some() => {
                    for (_, case) in self.cases(*symbol).unwrap_or_default() {
                        let Some(Head::IsText(name) | Head::IsNumber(name)) = case else {
                            return Head::Computed.into();
                        };
                        out.props.push(Prop {
                            name,
                            what: What::Value(value(&key)),
                            is_optional,
                            is_readonly: false,
                            docs: "",
                            owner: None,
                        });
                    }
                }
                _ => return Head::Computed.into(),
            }
        }
        Head::Object(Fields::Made(Rc::new(out))).into()
    }

    fn mapped(&self, it: &'a Mapped<'a>, env: &Env<'a>) -> Head<'a> {
        let at = |ty: &'a Ty<'a>, key: &Seen<'a>| {
            T::Written(ty, env.with(Known::Is(it.key, key.clone().into())))
        };
        // `[K in keyof T]` keeps what `T` says about its fields.
        let source = match &it.from {
            Ty::Keyof(of) => Some(self.see(&T::Written(of, env.clone()))),
            _ => None,
        };
        if let Some(source) = &source
            && matches!(source.head, Head::List(_) | Head::Tuple(_) | Head::Any)
        {
            // An array stays one.
            return match &source.head {
                Head::List(_) => match &it.to {
                    Some(to) => Head::List(at(to, &Head::Number.into())),
                    None => Head::Computed,
                },
                Head::Any => Head::Any,
                _ => Head::Computed,
            };
        }
        // `Partial<CanvasGradient>` is one.
        if let Some(Seen {
            head: Head::Own(name, args),
            ..
        }) = &source
        {
            return Head::Own(name, args.clone());
        }
        let like = source.as_ref().and_then(|it| match it.head {
            Head::Named(symbol, _) => Some(symbol),
            _ => it.name.filter(|name| !self.is_generic(*name)),
        });
        let source = source.and_then(|it| self.object(&it));
        let keys = self.see(&T::Written(&it.from, env.clone()));
        let value = |key: &Seen<'a>| it.to.as_ref().map_or(Head::Any.into(), |ty| at(ty, key));
        let Head::Object(Fields::Made(object)) = self.record(&keys, value, false).head else {
            return Head::Computed;
        };
        let mut object = (*object).clone();
        let mut props = Vec::new();
        for mut prop in object.props {
            let old = source.as_ref().and_then(|source| source.prop(&prop.name));
            if let Some(old) = old {
                (prop.is_optional, prop.is_readonly) = (old.is_optional, old.is_readonly);
                (prop.docs, prop.owner) = (old.docs, old.owner);
            }
            match it.optional {
                Change::Keep => {}
                Change::Add => prop.is_optional = true,
                Change::Remove => prop.is_optional = false,
            }
            match it.readonly {
                Change::Keep => {}
                Change::Add => prop.is_readonly = true,
                Change::Remove => prop.is_readonly = false,
            }
            if let Some(name) = &it.name {
                let key: Seen<'a> = Head::IsText(prop.name.clone()).into();
                match self.see(&at(name, &key)).head {
                    Head::IsText(name) => prop.name = name,
                    Head::Never => continue,
                    _ => return Head::Computed,
                }
            }
            props.push(prop);
        }
        object.props = props;
        (object.is_mapped, object.like) = (true, like);
        Head::Object(Fields::Made(Rc::new(object)))
    }

    /// `A extends B ? C : D`
    fn conditional(&self, all: &'a [Ty<'a>; 4], env: &Env<'a>) -> Seen<'a> {
        let [of, limit, yes, no] = all;
        let seen = self.see(&T::Written(of, env.clone()));
        let bare = match of {
            Ty::Name(path, _) if path.rest.is_empty() && env.is_generic(path.first) => {
                Some(path.first)
            }
            _ => None,
        };
        let unknown = || {
            let see = |ty| self.see(&T::Written(ty, env.clone()));
            let is_there = match yes {
                Ty::Name(path, _) if path.rest.is_empty() => {
                    env.is_generic(path.first) || self.world.path(env.scope, path).is_some()
                }
                _ => true,
            };
            let (yes, no) = (see(yes), see(no));
            let is_text = |it: &Seen<'a>| matches!(it.head, Head::String | Head::IsText(_));
            match no.head {
                // `string extends T ? string : Capitalize<T>`
                _ if is_text(&yes) && is_text(&no) => Head::String.into(),
                // `Intl.Options extends { calendar?: infer T } ? T : "buddhist" | "chinese"` is for older versions of
                // TypeScript.
                Head::Union(_) if !is_there => no,
                _ => Head::Computed.into(),
            }
        };
        let Some(parts) = self.known_parts(&seen) else {
            return unknown();
        };
        // For a union, each member is asked.
        let parts = if bare.is_some() || parts.len() == 1 {
            parts
        } else {
            vec![Head::Union(parts.into()).into()]
        };
        let mut out = Vec::new();
        for part in parts {
            let env = match bare {
                Some(name) => env.with(Known::Is(name, part.clone().into())),
                None => env.clone(),
            };
            let mut found = Vec::new();
            let limit = T::Written(limit, env.clone());
            let Some(is) = self.is_a(&part, &limit, &mut found) else {
                return unknown();
            };
            let ty = if is {
                let env = found
                    .into_iter()
                    .fold(env, |env, (name, ty)| env.with(Known::Is(name, ty)));
                T::Written(yes, env)
            } else {
                T::Written(no, env)
            };
            let seen = self.see(&ty);
            match seen.head {
                Head::Any | Head::Unknown | Head::Computed => return seen,
                Head::Union(all) => out.extend(all.iter().cloned()),
                Head::Never => {}
                _ => out.push(seen),
            }
            if out.len() > WIDEST {
                return Head::Computed.into();
            }
        }
        self.join(out)
    }

    /// Objects with the same fields, of which each needs another one: `{ top: T, left?: T } | { top?: T, left: T }`. That
    /// is one object with all of them.
    pub fn merged(&self, parts: &[&Seen<'a>]) -> Option<Seen<'a>> {
        let all: Vec<Rc<Object<'a>>> = parts
            .iter()
            .map(|it| self.object(it))
            .collect::<Option<_>>()?;
        let (first, rest) = all.split_first()?;
        let is_plain = |it: &Rc<Object<'a>>| {
            it.calls.is_empty() && it.news.is_empty() && it.index.is_none() && !it.is_partial
        };
        if !all.iter().all(is_plain) || rest.iter().any(|it| it.props.len() != first.props.len()) {
            return None;
        }
        let mut out = Object::default();
        for prop in &first.props {
            let What::Value(ty) = &prop.what else {
                return None;
            };
            let mut prop = prop.clone();
            for other in rest {
                let other = other.prop(&prop.name)?;
                let What::Value(it) = &other.what else {
                    return None;
                };
                let (a, b) = (self.see(ty), self.see(it));
                let (to, back) = (&T::from(b.clone()), &T::from(a.clone()));
                let is_same = self.is_a(&a, to, &mut Vec::new()) == Some(true)
                    && self.is_a(&b, back, &mut Vec::new()) == Some(true);
                if !is_same {
                    return None;
                }
                prop.is_optional |= other.is_optional;
            }
            out.props.push(prop);
        }
        Some(Head::Object(Fields::Made(Rc::new(out))).into())
    }

    /// Whether `a extends b`, with what each `infer` in `b` is. `None` if this can't be said.
    fn is_a(&self, a: &Seen<'a>, b: &T<'a>, found: &mut Vec<(&'a str, T<'a>)>) -> Option<bool> {
        self.deeper(|| self.is_a_now(a, b, found)).flatten()
    }

    /// Whether `a` is a `Name<infer T>` of the package. `None` if that is something else.
    #[expect(
        clippy::option_option,
        reason = "the inner one is the answer, the outer one says whether this is the place"
    )]
    fn is_a_with(
        &self,
        a: &Seen<'a>,
        b: &T<'a>,
        found: &mut Vec<(&'a str, T<'a>)>,
    ) -> Option<Option<bool>> {
        let T::Written(Ty::Name(path, args), env) = b else {
            return None;
        };
        let Some(Entity::Symbol(symbol)) = self.world.path(env.scope, path) else {
            return None;
        };
        for decl in self.world.decls(symbol) {
            if let DeclKind::Alias(generics, ty) = &decl.kind {
                let args: Vec<T<'a>> = args.iter().map(|ty| T::Written(ty, env.clone())).collect();
                let env = self.bind(symbol.scope, generics, &args);
                return Some(self.is_a(a, &T::Written(ty, env), found));
            }
            let (Some(it), Head::Named(own, given)) = (object_of(decl), &a.head) else {
                continue;
            };
            if *own != symbol {
                continue;
            }
            // What it wasn't given is the default.
            let known = self.bind(symbol.scope, &it.generics, given);
            for (generic, arg) in it.generics.iter().zip(args) {
                let is = known
                    .known(generic.name)
                    .map_or(Head::Any.into(), |ty| self.see(&ty));
                match self.is_a(&is, &T::Written(arg, env.clone()), found) {
                    Some(true) => {}
                    other => return Some(other),
                }
            }
            return Some(Some(true));
        }
        None
    }

    /// `A | B | infer T`: what is neither `A` nor `B` is `T`.
    fn is_a_rest(
        &self,
        a: &Seen<'a>,
        all: &'a [Ty<'a>],
        env: &Env<'a>,
        found: &mut Vec<(&'a str, T<'a>)>,
    ) -> Option<bool> {
        let (open, closed): (Vec<_>, Vec<_>) = all
            .iter()
            .map(|ty| T::Written(ty, env.clone()))
            .partition(|ty| env_infers(ty).is_some());
        let mut rest = Vec::new();
        for part in self.parts(a) {
            let mut is_known = false;
            for ty in &closed {
                is_known |= self.is_a(&part, ty, found)?;
            }
            if !is_known {
                rest.push(part);
            }
        }
        let rest = self.join(rest);
        match open.first().and_then(env_infers) {
            Some(ty) => self.is_a(&rest, &ty, found),
            None => Some(matches!(rest.head, Head::Never)),
        }
    }

    fn is_a_now(&self, a: &Seen<'a>, b: &T<'a>, found: &mut Vec<(&'a str, T<'a>)>) -> Option<bool> {
        if let T::Written(Ty::Infer(name, limit), env) = b {
            if let Some(limit) = limit
                && !self.is_a(a, &T::Written(limit, env.clone()), found)?
            {
                return Some(false);
            }
            found.push((name, a.clone().into()));
            return Some(true);
        }
        if let T::Written(Ty::Name(_, args), _) = b
            && args.iter().any(has_infer)
            && let Some(result) = self.is_a_with(a, b, found)
        {
            return result;
        }
        if let (T::Written(Ty::Union(all), env), true) = (b, has_infer_name(b)) {
            return self.is_a_rest(a, all, env, found);
        }
        if let (T::Written(Ty::Array(of), env), Head::List(item)) = (b, &a.head) {
            return self.is_a(&self.see(item), &T::Written(of, env.clone()), found);
        }
        // `Promise<infer T>`, `Array<infer T>`
        if let (T::Written(Ty::Name(path, args), env), Head::Own(name, own)) = (b, &a.head)
            && path.rest.is_empty()
            && path.first == *name
        {
            for (arg, own) in args.iter().zip(own) {
                if !self.is_a(&self.see(own), &T::Written(arg, env.clone()), found)? {
                    return Some(false);
                }
            }
            return Some(true);
        }
        if let (T::Written(Ty::Func(sig), env), true) = (b, self.is_function(a)) {
            return self.is_function_a(a, sig, env, found);
        }
        if let Head::Generic(generic, env) = &a.head {
            let ty = self.default_of(generic, env)?;
            return self.is_a(&self.see(&ty), b, found);
        }
        let limit = self.see(b);
        Some(match (&a.head, &limit.head) {
            (_, Head::Any | Head::Unknown) => true,
            (Head::Never, _) => true,
            (
                Head::Any
                | Head::Unknown
                | Head::Computed
                | Head::Generic(..)
                | Head::Elsewhere
                | Head::This,
                _,
            )
            | (_, Head::Computed | Head::Generic(..) | Head::Elsewhere | Head::This) => {
                return None;
            }
            (Head::Union(all), _) => {
                for part in all.iter() {
                    if !self.is_a(part, b, found)? {
                        return Some(false);
                    }
                }
                true
            }
            (_, Head::Union(all)) => {
                let mut is_known = true;
                for part in all.iter() {
                    match self.is_a(a, &part.clone().into(), found) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => is_known = false,
                    }
                }
                if !is_known {
                    return None;
                }
                false
            }
            (_, Head::Never) => false,
            (Head::IsText(a), Head::IsText(b)) | (Head::IsNumber(a), Head::IsNumber(b)) => a == b,
            (Head::IsBool(a), Head::IsBool(b)) => a == b,
            (Head::IsText(_) | Head::String, Head::String)
            | (Head::IsNumber(_) | Head::Number, Head::Number)
            | (Head::IsBool(_) | Head::Bool, Head::Bool)
            | (Head::BigInt, Head::BigInt)
            | (Head::Symbol, Head::Symbol)
            | (Head::Null, Head::Null)
            | (Head::Undefined, Head::Undefined | Head::Void)
            | (Head::Void, Head::Void) => true,
            (Head::Named(x, _), Head::Named(y, _)) if x == y => true,
            (Head::Own(x, _), Head::Own(y, _)) if x == y => true,
            (_, Head::Own("Function", _)) => self.is_function(a),
            (_, Head::AnyObject) => !is_primitive(&a.head),
            // `{}` is everything but these.
            (Head::Null | Head::Undefined | Head::Void, _) => false,
            (_, Head::Object(_) | Head::Named(..)) => {
                let wanted = self.object(&limit)?;
                if wanted.props.is_empty() && wanted.calls.is_empty() && wanted.news.is_empty() {
                    return Some(wanted.index.is_none() || !is_primitive(&a.head));
                }
                if is_primitive(&a.head) || matches!(a.head, Head::List(_) | Head::Tuple(_)) {
                    // A text has a `length`, but nobody asks for that.
                    return if wanted.props.iter().all(|prop| prop.name == "length") {
                        None
                    } else {
                        Some(false)
                    };
                }
                let own = self.object(a)?;
                if own.is_partial || !wanted.calls.is_empty() || !wanted.news.is_empty() {
                    return None;
                }
                for prop in &wanted.props {
                    let What::Value(ty) = &prop.what else {
                        return None;
                    };
                    match own.prop(&prop.name) {
                        Some(own) => {
                            if !self.is_a(&self.prop_type(own), ty, found)? && !prop.is_optional {
                                return Some(false);
                            }
                        }
                        None if prop.is_optional => {}
                        None => return Some(false),
                    }
                }
                true
            }
            (Head::List(x), Head::List(y)) => return self.is_a(&self.see(x), y, found),
            (Head::Tuple(all), Head::List(of)) => {
                for part in all.iter() {
                    if !self.is_a(&self.see(&part.ty), of, found)? {
                        return Some(false);
                    }
                }
                true
            }
            (Head::Tuple(x), Head::Tuple(y)) => {
                if x.iter().chain(y.iter()).any(|part| part.is_rest) {
                    return None;
                }
                if x.len() != y.len() {
                    return Some(false);
                }
                for (x, y) in x.iter().zip(y.iter()) {
                    if !self.is_a(&self.see(&x.ty), &y.ty, found)? {
                        return Some(false);
                    }
                }
                true
            }
            // `CanvasGradient`, since arrays aren't here.
            (Head::Own(..), Head::List(_) | Head::Tuple(_)) => false,
            (Head::Object(_) | Head::Named(..), Head::List(_) | Head::Tuple(_)) => {
                // `class Points extends Array<Point>`
                let object = self.object(a)?;
                if object.is_partial {
                    return None;
                }
                false
            }
            (x, y) if is_primitive(x) || is_primitive(y) => false,
            (Head::List(_) | Head::Tuple(_), Head::Own(name, _)) => {
                matches!(*name, "Iterable" | "ArrayLike") || return None
            }
            _ => return None,
        })
    }

    pub fn is_function(&self, seen: &Seen<'a>) -> bool {
        match &seen.head {
            Head::Own("Function", _) => true,
            Head::Object(_) | Head::Named(..) => self
                .object(seen)
                .is_some_and(|object| !object.calls.is_empty()),
            _ => false,
        }
    }

    /// `F extends (...args: infer A) => infer R`
    fn is_function_a(
        &self,
        a: &Seen<'a>,
        sig: &'a Sig<'a>,
        env: &Env<'a>,
        found: &mut Vec<(&'a str, T<'a>)>,
    ) -> Option<bool> {
        let object = self.object(a)?;
        let own = object.calls.last()?;
        for (i, param) in sig.params.iter().enumerate() {
            let Some(ty) = &param.ty else { continue };
            let wanted = T::Written(ty, env.clone());
            if param.is_rest {
                let rest = own.sig.params.iter().skip(i).map(|param| TuplePart {
                    name: param.name,
                    ty: param.ty.as_ref().map_or(Head::Any.into(), |ty| own.ty(ty)),
                    is_optional: param.is_optional,
                    is_rest: param.is_rest,
                });
                let rest: Seen<'a> = Head::Tuple(rest.collect()).into();
                if matches!(self.see(&wanted).head, Head::Any) || matches!(ty, Ty::Array(_)) {
                    continue;
                }
                if !self.is_a(&rest, &wanted, found)? {
                    return Some(false);
                }
            } else if let Some(own_param) = own.sig.params.get(i) {
                let seen = own_param
                    .ty
                    .as_ref()
                    .map_or(Head::Any.into(), |ty| self.see(&own.ty(ty)));
                if matches!(ty, Ty::Infer(..)) {
                    self.is_a(&seen, &wanted, found)?;
                }
            }
        }
        match (&sig.result, &own.sig.result) {
            (Some(wanted), Some(result)) => {
                let result = self.see(&own.ty(result));
                let wanted = T::Written(wanted, env.clone());
                if matches!(self.see(&wanted).head, Head::Void) {
                    return Some(true);
                }
                self.is_a(&result, &wanted, found)
            }
            _ => Some(true),
        }
    }
}

/// Whether there is an `infer` in a type that is written.
/// Whether a name is a type of TypeScript itself, which nobody can declare.
fn is_keyword(name: &str) -> bool {
    matches!(
        name,
        "any"
            | "unknown"
            | "never"
            | "void"
            | "undefined"
            | "null"
            | "boolean"
            | "true"
            | "false"
            | "number"
            | "bigint"
            | "string"
            | "symbol"
            | "object"
    )
}

/// How a type uses a generic.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Use {
    Not,
    /// Only as the `T` of `Kinds[T]`.
    Index,
    Other,
}

fn use_of(ty: &Ty<'_>, name: &str) -> Use {
    let most = |all: &[Ty<'_>]| all.iter().map(|ty| use_of(ty, name)).max();
    let is_it =
        |ty: &Ty<'_>| matches!(ty, Ty::Name(path, _) if path.rest.is_empty() && path.first == name);
    match ty {
        _ if is_it(ty) => Use::Other,
        Ty::Text(_) | Ty::Number(_) | Ty::Unique => Use::Not,
        Ty::Name(_, all) | Ty::Union(all) | Ty::Intersection(all) => most(all).unwrap_or(Use::Not),
        Ty::Array(of) | Ty::Readonly(of) => use_of(of, name),
        Ty::Index(of, at) if is_it(at) && use_of(of, name) == Use::Not => Use::Index,
        Ty::Index(of, at) => use_of(of, name).max(use_of(at, name)),
        _ => Use::Other,
    }
}

fn has_infer(ty: &Ty<'_>) -> bool {
    match ty {
        Ty::Infer(..) => true,
        Ty::Name(_, all) | Ty::Union(all) | Ty::Intersection(all) => all.iter().any(has_infer),
        Ty::Array(of) | Ty::Readonly(of) => has_infer(of),
        _ => false,
    }
}

/// The `infer T` that a name stands for.
fn env_infers<'a>(ty: &T<'a>) -> Option<T<'a>> {
    match ty {
        T::Written(Ty::Infer(..), _) => Some(ty.clone()),
        T::Written(Ty::Name(path, args), env) if path.rest.is_empty() && args.is_empty() => env
            .known(path.first)
            .filter(|ty| matches!(ty, T::Written(Ty::Infer(..), _))),
        _ => None,
    }
}

/// Whether one of the members of a union is an `infer`, or stands for one.
fn has_infer_name(ty: &T<'_>) -> bool {
    let T::Written(Ty::Union(all), env) = ty else {
        return false;
    };
    all.iter().any(|ty| match ty {
        Ty::Infer(..) => true,
        Ty::Name(path, args) if path.rest.is_empty() && args.is_empty() => env
            .known(path.first)
            .is_some_and(|ty| matches!(ty, T::Written(Ty::Infer(..), _))),
        _ => false,
    })
}

impl<'a> Env<'a> {
    /// What a generic is, if it has a type here.
    fn known(&self, name: &str) -> Option<T<'a>> {
        let mut frame = self.frame.as_ref();
        while let Some(it) = frame {
            match &it.known {
                Known::Is(known, ty) if *known == name => return Some(ty.clone()),
                Known::Open(all) if all.iter().any(|it| it.name == name) => return None,
                _ => frame = it.outer.as_ref(),
            }
        }
        None
    }

    /// Whether a name is a generic that has a type here.
    fn is_generic(&self, name: &str) -> bool {
        let mut frame = self.frame.as_ref();
        while let Some(it) = frame {
            match &it.known {
                Known::Is(known, _) if *known == name => return true,
                Known::Open(all) if all.iter().any(|it| it.name == name) => return true,
                _ => frame = it.outer.as_ref(),
            }
        }
        false
    }
}

const fn is_primitive(head: &Head<'_>) -> bool {
    matches!(
        head,
        Head::Bool
            | Head::IsBool(_)
            | Head::Number
            | Head::IsNumber(_)
            | Head::BigInt
            | Head::String
            | Head::IsText(_)
            | Head::Symbol
            | Head::Null
            | Head::Undefined
            | Head::Void
    )
}

/// The body of a class or an interface.
pub(super) const fn object_of<'a>(decl: &'a Decl<'a>) -> Option<&'a Members<'a>> {
    match &decl.kind {
        DeclKind::Interface(it) | DeclKind::Class(it) => Some(it),
        _ => None,
    }
}

fn change_case(how: &str, text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next();
    match how {
        "Uppercase" => text.to_uppercase(),
        "Lowercase" => text.to_lowercase(),
        "Capitalize" => first
            .into_iter()
            .flat_map(char::to_uppercase)
            .chain(chars)
            .collect(),
        _ => first
            .into_iter()
            .flat_map(char::to_lowercase)
            .chain(chars)
            .collect(),
    }
}
