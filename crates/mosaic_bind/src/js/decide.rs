//! What a package looks like in Mosaic. The README has the rules, with their reasons.
//!
//! Some decisions depend on the whole package: whether something is ever made, whether a class is taken as one that it
//! extends, whether an object goes both ways. So everything is decided in rounds, each of which knows what the ones
//! before have found out, until there is nothing new.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;

use super::code::{self, Code};
use super::comment::Comment;
use super::cross::{
    Asked, At, Crossed, Crossing, DEPRECATED, Data, ELSEWHERE, EVENT, FUNCTION, Facts, HOOK, Holds,
    KEPT, KIND, LIFTED, MIXED, NAME, NOWHERE, SEVERAL, Thing, UNMADE, USELESS, Way, Why, access,
    body, field_name, has_hooks, is_event, is_hook, is_js_word, number_called, put, quoted,
};
use super::tree::{DeclKind, Sig, Ty};
use super::types::{Env, Fields, Form, Head, Object, Prop, Seen, T, Types, What};
use super::world::{Entity, Export, Scope, Symbol};
use crate::docs::Docs;
use crate::model::{
    Const, Doubt, Effect, Enum, Func, Group, Handle, Int, Item, ItemKind, LeftOut, Library, Origin,
    Param, Pass, Struct, Type,
};
use crate::names::{self, Names, Params, snake, upper_camel};
use crate::options::JsOptions;
use crate::problem::Problem;
use crate::rules::{self, Named, Place};

const ALIAS: Why = "is another name for something that is here";
const HIDDEN: Why = "is for the package itself, as its documentation says";
const ONCE: Why = "hears an event once or first, for which there is a function without that";
const LISTENER: Why =
    "takes a listener away by its function, which is another one for JavaScript each time";

/// How many rounds there can be. Real packages need up to 7.
const ROUNDS: usize = 16;

/// An object with so few functions is written again for each constant that is one.
const SMALL: usize = 6;

/// With so many parameters, a constructor is only for who has them all already.
const PLENTY: usize = 4;

/// How many classes of the same kind a program could make itself.
const FEW: usize = 3;
/// How many functions the first argument of a function can make of it, such as one for each event.
const EVENTS: usize = 60;

/// From how many declarations on somebody should be told how to get less.
const MANY: usize = 250;

/// What is known about a package besides its declarations.
pub(super) struct About<'o> {
    pub name: &'o str,
    pub version: Option<String>,
    pub description: String,
    pub code: Vec<Code>,
    pub options: &'o JsOptions,
}

/// Makes the library.
pub(super) fn library(
    types: &Types<'_, '_>,
    scope: Scope,
    about: &About<'_>,
) -> (Library, Vec<Problem>) {
    let mut facts = Facts::default();
    let mut instances = (0, 0);
    // What is asked for decides what is written, but not how, so everything is looked at first.
    for _ in 0..ROUNDS {
        types.again();
        let mut decide = Decide::new(types, &facts, about, false);
        decide.package(scope);
        let next = decide.found_out();
        if next == facts && instances == types.instances() {
            break;
        }
        instances = types.instances();
        facts = next;
    }
    types.again();
    let mut decide = Decide::new(types, &facts, about, true);
    decide.package(scope);
    decide.library()
}

/// How something is written in JavaScript.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Call,
    New,
    Get,
    Set,
}

/// A function that the block will have.
struct Made<'a> {
    /// The name that it gets if it is free.
    wish: String,
    /// The name of an export that it is, without any expression.
    export: Option<String>,
    code: String,
    params: Vec<Param>,
    result: Type,
    is_async: bool,
    docs: String,
    /// Its foreign name, for `pure` and `needs`.
    foreign: String,
    /// The class that it belongs to.
    class: Option<String>,
    /// The parameter that a method is called on.
    has_me: bool,
    /// The class that declares it.
    owner: Option<Symbol<'a>>,
    kind: Kind,
}

/// One way to call something.
#[derive(Default)]
struct Candidate {
    params: Vec<Param>,
    /// What stands between the parentheses.
    args: Vec<String>,
    /// Whether the arguments are the parameters, one by one.
    is_plain: bool,
    result: Option<Type>,
    /// What to do with the result.
    how: Option<String>,
    is_async: bool,
    /// Whether JavaScript gives something that the program doesn't get.
    drops: bool,
    score: i32,
    left_out: Vec<LeftOut>,
    says: Vec<String>,
    /// Structs whose functions are parameters.
    lifted: Vec<usize>,
    docs: String,
}

/// An object whose functions are parameters of their own.
#[derive(Default)]
struct Lift {
    needed: Vec<Param>,
    optional: Vec<Param>,
    /// The object, made of all of them.
    code: String,
    /// Whether there is nothing else in it.
    is_all: bool,
}

/// What a function needs, and what it gives.
type Ways<'a> = (Vec<Holds<'a>>, Vec<Holds<'a>>);

/// The forms of `on` for one event.
type ByEvent<'a> = (Cow<'a, str>, Vec<Form<'a>>);

/// Something to call.
#[derive(Clone)]
struct Target<'a> {
    wish: String,
    foreign: String,
    kind: Kind,
    /// `module.parse`, or `map.setZoom`.
    callee: String,
    export: Option<String>,
    /// The object that it is called on: its name and its type.
    me: Option<(String, Type)>,
    class: Option<String>,
    /// An argument that is always the same, such as the name of an event.
    first: Option<String>,
    /// The class that declares it, which can be a base of the one it is for.
    owner: Option<Symbol<'a>>,
}

/// A namespace, or all of a module: `export * as name`.
struct Space {
    /// Its name, or nothing if it is all that the package is.
    name: String,
    callee: String,
    scope: Scope,
    depth: usize,
    /// Whether it belongs to a function. Then what it has is often an export too.
    is_function: bool,
}

/// A value of the package, and how to get it.
#[derive(Clone, Copy)]
struct Found<'n> {
    /// `marked`, or `util.format` for something in a namespace.
    name: &'n str,
    /// `module.marked`
    callee: &'n str,
    /// The name of the export, if it is one itself.
    export: Option<&'n str>,
    /// How many namespaces and objects it is in.
    depth: usize,
    /// Whether it is all that the package is: `export default`.
    is_main: bool,
}

struct Decide<'a, 'w, 'o> {
    cross: Crossing<'a, 'w, 'o>,
    types: &'o Types<'a, 'w>,
    facts: &'o Facts<'a>,
    about: &'o About<'o>,
    /// Whether only what is asked for is wanted.
    is_last: bool,
    made: Vec<Made<'a>>,
    consts: Vec<(String, Type, String)>,
    left_out: Vec<LeftOut>,
    /// What was there already under another name.
    done: HashSet<Entity<'a>>,
    /// The names of the exports.
    direct: HashSet<String>,
    /// Whether the functions at hand are those of an object that there is only one of.
    is_only: bool,
    /// Namespaces, which come after everything that is an export itself.
    spaces: VecDeque<Space>,
    queue: VecDeque<Symbol<'a>>,
    queued: HashSet<Symbol<'a>>,
    /// The names that others know classes by.
    called: HashMap<Symbol<'a>, String>,
    lifted: HashSet<usize>,
    /// Types of values whose fields have been looked at.
    looked_into: HashSet<Symbol<'a>>,
    /// The types of the objects around the one that is looked into right now.
    inside: Vec<Symbol<'a>>,
    /// What the package itself is: `HLJSApi` for `const hljs: HLJSApi`.
    main: Option<Symbol<'a>>,
    /// How many values there are of each type that can be called with `new`.
    makers: BTreeMap<Symbol<'a>, usize>,
    /// What a function gives of which its caller knows better: `Source` for `getSource<T extends Source>(id): T`.
    chosen: BTreeSet<Symbol<'a>>,
    /// Every foreign name, to find mistakes in what was asked for.
    all: Vec<String>,
}

/// A constructor that nobody has written.
static EMPTY: Sig<'static> = Sig {
    generics: Vec::new(),
    params: Vec::new(),
    result: None,
};

impl<'a, 'w, 'o> Decide<'a, 'w, 'o> {
    fn new(
        types: &'o Types<'a, 'w>,
        facts: &'o Facts<'a>,
        about: &'o About<'o>,
        is_last: bool,
    ) -> Self {
        // Nobody reads what the first rounds say.
        let docs = if is_last {
            about.options.wanted.docs
        } else {
            Docs::None
        };
        Self {
            cross: Crossing::new(types, facts, docs),
            types,
            facts,
            about,
            is_last,
            made: Vec::new(),
            consts: Vec::new(),
            left_out: Vec::new(),
            done: HashSet::new(),
            direct: HashSet::new(),
            is_only: false,
            spaces: VecDeque::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            called: HashMap::new(),
            lifted: HashSet::new(),
            looked_into: HashSet::new(),
            inside: Vec::new(),
            main: None,
            makers: BTreeMap::new(),
            chosen: BTreeSet::new(),
            all: Vec::new(),
        }
    }

    const fn docs_mode(&self) -> Docs {
        self.cross.docs
    }

    fn leave_out(&mut self, name: impl Into<String>, why: Why) {
        let name = name.into();
        if !self.left_out.iter().any(|it| it.name == name) {
            self.left_out.push(LeftOut {
                name,
                reason: why.into(),
            });
        }
    }

    /// Whether something is wanted, by its own name or by that of its class.
    fn wants(&mut self, name: &str, class: Option<&str>) -> bool {
        if !self.is_last {
            return true;
        }
        self.all.push(name.to_owned());
        let wanted = &self.about.options.wanted;
        let is_in = |all: &[crate::options::Pattern], name: &str| {
            all.iter().any(|pattern| pattern.matches(name))
        };
        let is_out = is_in(&wanted.without, name)
            || class.is_some_and(|class| is_in(&wanted.without, class));
        !is_out
            && (wanted.only.is_empty()
                || is_in(&wanted.only, name)
                || class.is_some_and(|class| is_in(&wanted.only, class)))
    }

    /// Everything that a package has.
    fn package(&mut self, scope: Scope) {
        let exports = self.types.world.exports(scope);
        let is_whole = exports.iter().any(|it| it.name == "=");
        let has_modules = self.about.code.first().is_none_or(|code| code.is_module);
        let root = if is_whole && !has_modules {
            "module.default"
        } else {
            "module"
        };
        let has_default = exports.iter().any(|it| it.name == "default" && !it.is_type);
        let about = self.about;
        let find = |name: &str| match root {
            "module" => code::find(&about.code, name, has_default),
            _ => code::Found::InDefault,
        };
        for it in &exports {
            if !it.is_type && !self.is_type(it.entity) {
                self.direct.insert(it.name.clone().into_owned());
            }
            if let Entity::Symbol(symbol) = it.entity {
                let is_one = !matches!(&*it.name, "=" | "default") && self.cross.is_class(symbol);
                if is_one && find(&it.name) == code::Found::Nowhere {
                    self.cross.absent.insert(symbol);
                }
                if !it.is_type
                    && find(&it.name) != code::Found::Nowhere
                    && self.numbers(symbol).is_some()
                {
                    self.cross.enums.insert(symbol);
                }
                if !it.is_type {
                    self.cross.exported.insert(symbol.name, symbol);
                }
                let name = if matches!(&*it.name, "default" | "=") {
                    self.default_name(symbol)
                } else {
                    it.name.clone().into_owned()
                };
                let known = self.called.entry(symbol).or_insert_with(|| name.clone());
                // `default` is named after the package only if nothing says it better.
                if matches!(&*it.name, "default" | "=") || known.contains('$') {
                    *known = name;
                }
            }
        }
        self.cross.public = self.public(&exports);
        // The same thing under its own name comes before the default export, and namespaces with everything come last.
        let rank = |it: &Export<'a>| match (&*it.name, it.entity) {
            ("=", _) => 0,
            (_, Entity::Module(_)) => 4,
            ("default", _) => 3,
            // `export { chunk, chunk as inPieces }`: its own name, unless the code surely has only the other one.
            (name, Entity::Symbol(symbol)) => {
                let others = exports
                    .iter()
                    .filter(|other| other.name != it.name && other.entity == it.entity)
                    .map(|other| &*other.name)
                    .filter(|other| !matches!(*other, "default" | "="));
                let mut others = others.peekable();
                if others.peek().is_none() {
                    return 1;
                }
                let is_sure = |name: &str| code::is_sure(&about.code, name);
                if name == symbol.name {
                    1 + u8::from(!is_sure(name) && others.any(is_sure))
                } else {
                    let own = others.find(|other| *other == symbol.name);
                    1 + u8::from(own.is_some_and(|own| is_sure(own) || !is_sure(name)))
                }
            }
            _ => 1,
        };
        let mut sorted: Vec<&Export<'a>> = exports.iter().filter(|it| !it.is_type).collect();
        sorted.sort_by_key(|it| rank(it));
        self.done.insert(Entity::Module(scope));
        let in_default = self.default_access();
        for it in sorted {
            self.types.refuel();
            match &*it.name {
                "default" | "=" => {
                    let callee = self.default_access();
                    let name = names::module(self.about.name);
                    let found = Found {
                        name: &name,
                        callee: &callee,
                        export: None,
                        depth: 0,
                        is_main: true,
                    };
                    self.export(found, it.entity);
                }
                name => {
                    let found = find(name);
                    let is_seen = found == code::Found::Itself;
                    let root = match found {
                        code::Found::Itself => root,
                        // With `export =`, all of it is the default export already.
                        code::Found::InDefault if root == "module" => &in_default,
                        code::Found::InDefault => root,
                        code::Found::Nowhere => {
                            let is_value = match it.entity {
                                Entity::Symbol(symbol) => self.types.is_value(symbol),
                                _ => true,
                            };
                            if is_value && !name.starts_with('_') {
                                self.leave_out(name, NOWHERE);
                            }
                            continue;
                        }
                    };
                    let callee = format!("{root}{}", access(name));
                    let found = Found {
                        name,
                        callee: &callee,
                        export: is_seen.then_some(name),
                        depth: 0,
                        is_main: false,
                    };
                    self.export(found, it.entity);
                }
            }
        }
        while let Some(space) = self.spaces.pop_front() {
            self.inner(&space);
        }
        while let Some(symbol) = self.queue.pop_front() {
            self.types.refuel();
            self.members(symbol);
        }
    }

    /// What a package has a name for. Other classes can still be found through these, but nobody is meant to use them. If
    /// there is only one class, everything belongs to it.
    fn public(&self, exports: &[Export<'a>]) -> Option<HashSet<Symbol<'a>>> {
        let mut out = HashSet::new();
        let mut spaces = Vec::new();
        let mut todo: Vec<Entity<'a>> = exports.iter().map(|it| it.entity).collect();
        let mut classes = 0;
        while let Some(entity) = todo.pop() {
            let space = match entity {
                Entity::Symbol(symbol) => {
                    if out.insert(symbol) {
                        let decls = self.types.world.decls(symbol);
                        classes += usize::from(
                            decls.iter().any(|it| super::types::object_of(it).is_some()),
                        );
                        out.extend(self.cross.ancestors(symbol));
                    }
                    self.types.world.space(symbol)
                }
                Entity::Module(scope) => Some(scope),
                Entity::Elsewhere(_) | Entity::Member(..) => None,
            };
            if let Some(space) = space.filter(|space| !spaces.contains(space)) {
                spaces.push(space);
                todo.extend(
                    self.types
                        .world
                        .exports(space)
                        .into_iter()
                        .map(|it| it.entity),
                );
            }
        }
        (classes > 2).then_some(out)
    }

    /// What the default export is in code. Older packages say `exports.default = …`, which some tools take off and others
    /// don't.
    fn default_access(&self) -> String {
        let is_old = self.about.code.iter().any(Code::has_old_default);
        if is_old {
            "(module.default.default ?? module.default)".into()
        } else {
            "module.default".into()
        }
    }

    /// A name for a class that is the default export.
    fn default_name(&self, symbol: Symbol<'a>) -> String {
        let is_nothing = |name: &str| {
            name.is_empty()
                || name.starts_with('_')
                || name.len() < 2
                || matches!(name, "default" | "e" | "t")
        };
        if is_nothing(symbol.name) {
            upper_camel(&names::module(self.about.name))
        } else {
            symbol.name.to_owned()
        }
    }

    /// Something that the package exports, or that is in something exported.
    fn export(&mut self, it: Found<'_>, entity: Entity<'a>) {
        let Found {
            name,
            callee,
            depth,
            is_main,
            ..
        } = it;
        if !self.done.insert(entity) || depth > 4 {
            // Under which name it is there depends on the order in the declarations.
            let is_own = matches!(entity, Entity::Symbol(it) if self.types.is_value(it));
            if is_own && depth == 0 && !is_main && self.wants(name, None) {
                self.leave_out(name, ALIAS);
            }
            return;
        }
        let symbol = match entity {
            Entity::Symbol(symbol) => symbol,
            Entity::Module(scope) => {
                self.spaces.push_back(Space {
                    name: name.to_owned(),
                    callee: callee.to_owned(),
                    scope,
                    depth,
                    is_function: false,
                });
                return;
            }
            Entity::Elsewhere(_) => return self.leave_out(name, ELSEWHERE),
            Entity::Member(symbol, field) => {
                let whole = self
                    .types
                    .value(Entity::Symbol(symbol), &[], &Env::new(symbol.scope));
                if let Head::Named(symbol, _) = whole.head {
                    self.looked_into.insert(symbol);
                }
                match self.types.field_of(symbol, field) {
                    Some(prop) if !Comment::new(prop.docs).is_hidden() => {
                        self.value(it, &self.types.prop_type(&prop), prop.docs);
                    }
                    Some(_) => {}
                    None => self.leave_out(name, ELSEWHERE),
                }
                return;
            }
        };
        if !self.types.is_value(symbol) {
            return;
        }
        let decls = self.types.world.decls(symbol);
        let docs = decls
            .iter()
            .map(|decl| decl.docs)
            .find(|docs| !docs.is_empty())
            .unwrap_or("");
        let comment = Comment::new(docs);
        if comment.is_hidden() || name.starts_with('_') {
            if depth == 0 && !name.starts_with('_') && self.wants(name, None) {
                self.leave_out(name, HIDDEN);
            }
            return;
        }
        let has_class = decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::Class(_)));
        if has_class {
            if comment.is_deprecated() {
                self.all.push(name.to_owned());
                return self.leave_out(name, DEPRECATED);
            }
            self.class(symbol, callee);
        } else if decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::Enum(..)))
        {
            // `const enum` isn't there when a program runs, and the texts of others are an enum here too.
            if let Some(object) = self.numbers(symbol) {
                let seen = Seen {
                    head: Head::Object(Fields::Made(Rc::new(object))),
                    name: Some(symbol),
                    of: None,
                };
                self.value_of(Some(symbol), it, &seen, docs);
            }
        } else if decls
            .iter()
            .any(|decl| matches!(decl.kind, DeclKind::Func(_) | DeclKind::Value(_)))
        {
            let seen = self.types.value(entity, &[], &Env::new(symbol.scope));
            self.value_of(Some(symbol), it, &seen, docs);
        }
        if let Some(inner) = self.types.world.space(symbol) {
            self.spaces.push_back(Space {
                name: if is_main {
                    String::new()
                } else {
                    name.to_owned()
                },
                callee: callee.to_owned(),
                scope: inner,
                depth,
                is_function: decls
                    .iter()
                    .any(|decl| matches!(decl.kind, DeclKind::Func(_))),
            });
        }
    }

    /// What an enum with numbers is when the program runs: an object with a field for each case.
    fn numbers(&self, symbol: Symbol<'a>) -> Option<Object<'a>> {
        let mut docs = Vec::new();
        for decl in self.types.world.decls(symbol) {
            match &decl.kind {
                DeclKind::Enum(_, true) => return None,
                DeclKind::Enum(cases, false) => docs.extend(cases.iter().map(|case| case.docs)),
                _ => {}
            }
        }
        let mut out = Object::default();
        for (docs, (name, value)) in docs.into_iter().zip(self.types.cases(symbol)?) {
            if matches!(value, Some(Head::IsText(_))) {
                return None;
            }
            let seen: Seen<'a> = value.unwrap_or(Head::Number).into();
            out.props.push(Prop {
                name,
                what: What::Value(T::Seen(Rc::new(seen))),
                is_optional: false,
                is_readonly: true,
                docs,
                owner: None,
            });
        }
        (!out.props.is_empty()).then_some(out)
    }

    /// What is in a namespace, or in all of a module: `export * as name`.
    fn inner(&mut self, space: &Space) {
        let Space {
            name,
            callee,
            scope,
            depth,
            is_function,
        } = space;
        let exports = self.types.world.exports(*scope);
        // `const easing_1: string; export { easing_1 as easing };`, where TypeScript has read JavaScript.
        let is_copy = |it: &Export<'a>| {
            let name = it.name.rsplit_once('_');
            let name = name.filter(|(_, n)| n.chars().all(|c| c.is_ascii_digit()));
            name.is_some_and(|(name, _)| {
                let mut others = exports.iter();
                others.any(|other| other.name == name && other.entity == it.entity)
            })
        };
        for it in &exports {
            if is_copy(it) {
                continue;
            }
            // `marked.parse` is `parse`, if there is one, and `plugins.Title` is `Title`.
            let is_known = !name.is_empty()
                && self.direct.contains(&*it.name)
                && (*is_function || self.is_thing(&it.name) && self.is_object(it.entity));
            if it.is_type || matches!(&*it.name, "=" | "default") || is_known {
                continue;
            }
            if let Entity::Symbol(symbol) = it.entity {
                self.called.entry(symbol).or_insert_with(|| {
                    // `Control.Zoom` is called `ControlZoom`, but `core.Point` only `Point`.
                    let is_in_class =
                        name.starts_with(|c: char| c.is_uppercase()) && !name.contains('.');
                    let start = if is_in_class { name.as_str() } else { "" };
                    format!("{start}{}", it.name)
                });
            }
            let full = if name.is_empty() {
                it.name.clone().into_owned()
            } else {
                format!("{name}.{}", it.name)
            };
            let found = Found {
                name: &full,
                callee: &format!("{callee}{}", access(&it.name)),
                export: None,
                depth: depth + 1,
                is_main: false,
            };
            self.types.refuel();
            self.export(found, it.entity);
        }
    }

    /// Whether the package exports something with this name that is one object, such as `const Title: Plugin`.
    fn is_thing(&self, name: &str) -> bool {
        let symbol = self.cross.exported.get(name);
        symbol.is_some_and(|symbol| {
            let decls = self.types.world.decls(*symbol);
            name.starts_with(|c: char| c.is_uppercase())
                && decls
                    .iter()
                    .any(|decl| matches!(decl.kind, DeclKind::Value(Some(_))))
                // `const Tooltip: Tooltip` next to `interface Tooltip`
                && decls.iter().all(|decl| {
                    matches!(
                        decl.kind,
                        DeclKind::Value(Some(_)) | DeclKind::Interface(_) | DeclKind::Alias(..)
                    )
                })
        })
    }

    /// Whether something is only a type: `interface secretbox` has nothing to do with `nacl.secretbox`.
    fn is_type(&self, entity: Entity<'a>) -> bool {
        match entity {
            Entity::Symbol(symbol) => (self.types.world.decls(symbol).iter())
                .all(|decl| matches!(decl.kind, DeclKind::Interface(_) | DeclKind::Alias(..))),
            _ => false,
        }
    }

    /// Whether something is an object or a namespace, and no function or class.
    fn is_object(&self, entity: Entity<'a>) -> bool {
        match entity {
            Entity::Symbol(symbol) => (self.types.world.decls(symbol).iter())
                .all(|decl| matches!(decl.kind, DeclKind::Value(_) | DeclKind::Namespace(_))),
            _ => false,
        }
    }

    /// A value: a function, a constant, an object with functions, or something to hold.
    fn value(&mut self, it: Found<'_>, seen: &Seen<'a>, docs: &'a str) {
        self.value_of(None, it, seen, docs);
    }

    /// The value of a declaration, or of something in an object.
    fn value_of(&mut self, own: Option<Symbol<'a>>, it: Found<'_>, seen: &Seen<'a>, docs: &'a str) {
        let Found {
            name,
            callee,
            export,
            depth,
            is_main,
        } = it;
        let object = match seen.head {
            Head::Object(_) | Head::Named(..) => {
                let object = self.types.object(seen);
                // `const _gsap: typeof gsap`, where `gsap` is a namespace, or a function with one.
                if let (Head::Object(_), Some(symbol)) =
                    (&seen.head, object.as_ref().and_then(|it| it.symbol))
                    && self.types.world.space(symbol).is_some()
                    && !self.done.contains(&Entity::Symbol(symbol))
                {
                    return self.export(it, Entity::Symbol(symbol));
                }
                // `const parse = marked`, which has its own name already.
                if let Some(symbol) = object.as_ref().and_then(|it| it.symbol)
                    && depth > 0
                    && own != Some(symbol)
                    && !self.done.insert(Entity::Symbol(symbol))
                {
                    return;
                }
                object
            }
            Head::Value(symbol) => return self.class(symbol, callee),
            _ => None,
        };
        let target = |kind: Kind| Target {
            wish: if export.is_some() || is_main {
                names_of(name)
            } else {
                inner_name(name)
            },
            foreign: name.to_owned(),
            kind,
            callee: callee.to_owned(),
            export: export.map(str::to_owned),
            me: None,
            class: None,
            first: None,
            owner: None,
        };
        if let Some(object) = &object {
            // `const ZodString: $constructor<ZodString>`, and a hundred others like it.
            if let (Head::Named(symbol, args), false) = (&seen.head, object.news.is_empty())
                && !args.is_empty()
            {
                *self.makers.entry(*symbol).or_default() += 1;
                if self
                    .facts
                    .makers
                    .get(symbol)
                    .is_some_and(|count| *count > FEW)
                {
                    if self.wants(name, None) {
                        self.leave_out(format!("new {name}"), KIND);
                    }
                    return;
                }
            }
            if !object.news.is_empty() {
                // `Big.Big`, which is `Big`.
                if let Head::Named(symbol, _) = seen.head
                    && depth > 0
                    && self.inside.contains(&symbol)
                {
                    return;
                }
                // `declare const Big: BigConstructor; export = Big;`
                let called = match own {
                    Some(own) if is_main => {
                        let result = object.news[0].sig.result.as_ref();
                        let made = match (result, object.class) {
                            (Some(it), _) => Some(self.types.see(&object.news[0].ty(it)).head),
                            (None, class) => class.map(|class| Head::Named(class, Vec::new())),
                        };
                        let own = self.default_name(own);
                        match made {
                            // `const MarkdownItCallable: new (…) => MarkdownIt`
                            Some(Head::Named(made, _)) if own.starts_with(&self.name_of(made)) => {
                                self.name_of(made)
                            }
                            _ => own,
                        }
                    }
                    _ => name.to_owned(),
                };
                let wish = names_of(&format!("new_{}", snake(&names_of(&called))));
                let forms = with_docs(&object.news, docs);
                // `const Mark: typeof MarkClass & ((text: string) => MarkClass)`
                // `interface JSZip { new (): this }`
                let named = match seen.head {
                    Head::Named(symbol, _) => Some(symbol),
                    _ => None,
                };
                let this = object.class.or(named);
                let before = std::mem::replace(&mut self.cross.this, this);
                self.function(
                    &Target {
                        wish,
                        class: object.class.map(|class| self.name_of(class)),
                        ..target(Kind::New)
                    },
                    &forms,
                );
                self.cross.this = before;
            } else if !object.calls.is_empty() {
                self.function(&target(Kind::Call), &with_docs(&object.calls, docs));
            }
            // What stands in a namespace with the name of the function comes from there.
            if object
                .symbol
                .is_some_and(|symbol| self.types.world.space(symbol).is_some())
            {
                return;
            }
            // `interface JSZip { new (): this; file(…): … }`: only what is made has the functions.
            if let Head::Named(symbol, _) = seen.head
                && object.news.iter().any(|form| self.makes(form, symbol))
            {
                return;
            }
            let is_called = !object.news.is_empty() || !object.calls.is_empty();
            let is_taken = match seen.head {
                // `const bounds: Bounds`, which has its functions already.
                Head::Named(symbol, _) => {
                    self.facts.given.contains(&symbol)
                        || self.facts.made.contains(&symbol) && self.cross.is_class(symbol)
                        || own != Some(symbol)
                            && self.cross.exported.values().any(|it| *it == symbol)
                }
                _ => false,
            };
            let has_methods = object
                .props
                .iter()
                .any(|prop| !prop.is_optional && self.cross.is_function(prop));
            if is_called || has_methods && !is_taken {
                // `_.bind.placeholder` is all of `_` again.
                let symbol = match seen.head {
                    Head::Named(symbol, _) => Some(symbol),
                    _ => seen.name,
                };
                // But `Easing.Quadratic` and `Easing.Cubic` are not the same.
                if let Some(symbol) = symbol
                    && !self.looked_into.insert(symbol)
                    && depth > 0
                    && (object.props.len() > SMALL || self.inside.contains(&symbol))
                {
                    return;
                }
                if is_main && object.news.is_empty() {
                    self.main = symbol;
                }
                self.inside.extend(symbol);
                // `interface ChalkInstance { red: this }`
                let this = symbol.filter(|_| matches!(seen.head, Head::Named(..)));
                let before = (self.cross.this, self.is_only);
                self.cross.this = this.or(object.class);
                self.is_only = !is_called;
                self.called_on(if is_main { "" } else { name }, callee, object, depth);
                (self.cross.this, self.is_only) = before;
                if symbol.is_some() {
                    self.inside.pop();
                }
                return;
            }
        }
        if !self.wants(name, None) {
            return;
        }
        let comment = Comment::new(docs);
        if comment.is_deprecated() {
            return self.leave_out(name, DEPRECATED);
        }
        // `const bars: Component`, which others take, is more than the fields of a `Component` that can cross.
        if let (Head::Named(symbol, _), Some(object)) = (&seen.head, &object) {
            let has = |is_function: bool| {
                let mut props = object.props.iter();
                props.any(|it| {
                    self.cross.is_function(it) == is_function && (is_function || !it.is_optional)
                })
            };
            if has(true) && has(false) {
                self.cross.opaque.insert(*symbol);
            }
        }
        self.cross.is_direct = true;
        self.cross.is_constant = true;
        let crossed = self.cross.cross(seen, At::top(Way::Out, name));
        self.cross.is_constant = false;
        match crossed {
            Err(why) => self.leave_out(name, why),
            Ok(it) => {
                let ty = self.given(it.ty);
                let is_const = it.how.is_none()
                    && export == Some(name)
                    && names::is_usable(name)
                    && it.says.is_none();
                let is_known = self.is_allowed(&ty, Place::Const);
                if is_const && is_known {
                    self.accept(&ty);
                    self.consts
                        .push((name.to_owned(), ty, comment.text(self.docs_mode())));
                    return;
                }
                let target = target(Kind::Get);
                let candidate = Candidate {
                    how: it.how,
                    result: Some(ty),
                    docs: comment.text(self.docs_mode()),
                    ..Candidate::default()
                };
                self.push(&target, candidate);
            }
        }
    }

    /// Whether something gives one of a class or an interface.
    fn makes(&self, form: &Form<'a>, symbol: Symbol<'a>) -> bool {
        form.sig
            .result
            .as_ref()
            .is_some_and(|result| match self.types.see(&form.ty(result)).head {
                Head::This => true,
                Head::Named(of, _) => of == symbol,
                _ => false,
            })
    }

    /// The functions of an object that the package has only one of, such as `hljs`.
    fn called_on(&mut self, name: &str, callee: &str, object: &Object<'a>, depth: usize) {
        if depth > 3 {
            return;
        }
        for prop in &object.props {
            let comment = Comment::new(prop.docs);
            // What every function has isn't special to this one.
            let is_everywhere = matches!(
                &*prop.name,
                "prototype"
                    // `module.exports.default = module.exports`
                    | "default"
                    | "name"
                    | "length"
                    | "apply"
                    | "bind"
                    | "toString"
                    | "arguments"
                    | "caller"
            );
            // What the types of all classes of a kind have in common is for the package itself.
            let is_common =
                !object.news.is_empty() && prop.owner.is_some_and(|owner| !self.has_new(owner));
            if prop.name.starts_with('_')
                || comment.is_hidden()
                || is_everywhere
                || is_common
                // `export default { Easing, Tween }`, which are there under their own names.
                || name.is_empty() && self.direct.contains(&*prop.name)
                || self.is_listener(prop)
            {
                continue;
            }
            let full = if name.is_empty() {
                prop.name.clone().into_owned()
            } else {
                format!("{name}.{}", prop.name)
            };
            let callee = format!("{callee}{}", access(&prop.name));
            let target = Target {
                wish: inner_name(&full),
                foreign: full.clone(),
                kind: Kind::Call,
                callee: callee.clone(),
                export: None,
                me: None,
                class: None,
                first: None,
                owner: None,
            };
            match &prop.what {
                What::Method(forms) => self.function(&target, forms),
                What::Value(ty) => {
                    let seen = self.types.see(ty);
                    if matches!(seen.head, Head::Value(symbol) if self.done.contains(&Entity::Symbol(symbol)))
                    {
                        continue;
                    }
                    let seen = if prop.is_optional {
                        if self.cross.is_function(prop) {
                            continue;
                        }
                        self.types.prop_type(prop)
                    } else {
                        seen
                    };
                    let found = Found {
                        name: &full,
                        callee: &callee,
                        export: None,
                        depth: depth + 1,
                        is_main: false,
                    };
                    self.value(found, &seen, prop.docs);
                }
            }
        }
    }

    /// Whether a type says how to make something.
    fn has_new(&self, symbol: Symbol<'a>) -> bool {
        let is_new = |member: &super::tree::Member<'a>| {
            matches!(member.kind, super::tree::MemberKind::New(_))
        };
        let decls = self.types.world.decls(symbol);
        let mut all = decls
            .iter()
            .filter_map(|decl| super::types::object_of(decl));
        all.any(|it| it.members.iter().any(is_new))
    }

    /// `onClick: () => void`, which is there to be set, not to be called.
    fn is_listener(&self, prop: &Prop<'a>) -> bool {
        let is_on = prop
            .name
            .strip_prefix("on")
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_uppercase()));
        is_on && matches!(prop.what, What::Value(_)) && self.cross.is_function(prop)
    }

    /// The name of a class for others.
    fn name_of(&self, symbol: Symbol<'a>) -> String {
        self.called.get(&symbol).cloned().unwrap_or_else(|| {
            symbol
                .name
                .trim_end_matches(|c: char| c == '$' || c.is_ascii_digit())
                .to_owned()
        })
    }

    /// A class: how to make one, and what it can do without one.
    fn class(&mut self, symbol: Symbol<'a>, callee: &str) {
        self.done.insert(Entity::Symbol(symbol));
        let name = self.name_of(symbol);
        let decls = self.types.world.decls(symbol);
        let Some((docs, it)) = decls.iter().find_map(|decl| match &decl.kind {
            DeclKind::Class(it) => Some((decl.docs, it)),
            _ => None,
        }) else {
            return;
        };
        let statics = self.types.statics(symbol);
        let mut news = statics.news.clone();
        let has_hidden = it
            .members
            .iter()
            .any(|member| matches!(member.kind, super::tree::MemberKind::New(_)));
        if news.is_empty() && !has_hidden && !statics.is_partial {
            let env = Env::new(symbol.scope);
            news.push(Form {
                sig: &EMPTY,
                env,
                docs: "",
            });
        }
        let prefix = snake(&names_of(&name));
        let before = self.cross.this.replace(symbol);
        let instance = self.types.object(&Head::Named(symbol, Vec::new()).into());
        let is_event = instance.is_some_and(|object| self.is_event(&object));
        if is_event && self.wants(&name, None) {
            self.leave_out(format!("new {name}"), EVENT);
        }
        if !it.is_abstract && !news.is_empty() && !is_event {
            let target = Target {
                wish: format!("new_{prefix}"),
                foreign: name.clone(),
                kind: Kind::New,
                callee: callee.to_owned(),
                export: None,
                me: None,
                class: Some(name.clone()),
                first: None,
                owner: None,
            };
            _ = docs;
            self.function(&target, &news);
        }
        for prop in &statics.props {
            self.member(prop, &name, &prefix, callee, None, &statics);
        }
        self.cross.this = before;
        self.enqueue(symbol);
    }

    fn enqueue(&mut self, symbol: Symbol<'a>) {
        if self.queued.insert(symbol) {
            self.queue.push_back(symbol);
        }
    }

    /// What the instances of a class or an interface can do.
    fn members(&mut self, symbol: Symbol<'a>) {
        // The package itself is one, so its functions are there already.
        if self.main == Some(symbol) {
            return;
        }
        let Some(object) = self.types.object(&self.types.typical(symbol)) else {
            return;
        };
        let name = self.name_of(symbol);
        let me = match self.cross.handle(Holds::Symbol(symbol), Way::In) {
            Ok(me) => me,
            Err(why) => {
                if self.wants(&name, None) {
                    self.leave_out(&name, why);
                }
                return;
            }
        };
        let prefix = snake(&names_of(&name));
        let label = if is_js_word(&prefix) || !names::is_usable(&prefix) {
            "it".to_owned()
        } else {
            prefix.clone()
        };
        let me = (label.clone(), me);
        let before = self.cross.this.replace(symbol);
        let root = self.cross.root(symbol);
        let ancestors = self.cross.ancestors(symbol);
        // What is held as the same type has the functions of its base already.
        let shared: Vec<Symbol<'a>> = ancestors
            .into_iter()
            .filter(|it| *it != symbol && self.cross.root(*it) == root)
            .collect();
        for base in &shared {
            self.enqueue(*base);
        }
        let mut inherited: HashSet<Cow<'a, str>> = HashSet::new();
        for base in &shared {
            if let Some(object) = self.types.object(&Head::Named(*base, Vec::new()).into()) {
                inherited.extend(object.props.iter().map(|prop| prop.name.clone()));
            }
        }
        if !object.calls.is_empty() && object.news.is_empty() {
            let target = Target {
                wish: format!("{prefix}_call"),
                foreign: name.clone(),
                kind: Kind::Call,
                callee: label.clone(),
                export: None,
                me: Some(me.clone()),
                class: Some(name.clone()),
                first: None,
                owner: None,
            };
            self.function(&target, &object.calls);
        }
        // `class ParseError extends Error`, whose own members are only what an error doesn't have anyway.
        let message = Prop {
            name: "message".into(),
            what: What::Value(Head::String.into()),
            is_optional: false,
            is_readonly: true,
            docs: "",
            owner: None,
        };
        if self.cross.is_error(symbol)
            && object.prop("message").is_none()
            && !(shared.iter()).any(|base| self.cross.is_error(*base))
        {
            self.member(&message, &name, &prefix, &label, Some(&me), &object);
        }
        let has_hooks = has_hooks(&object);
        for prop in &object.props {
            if has_hooks && is_hook(prop) {
                self.leave_out(format!("{name}.{}", prop.name), HOOK);
            } else if !inherited.contains(&prop.name) {
                self.member(prop, &name, &prefix, &label, Some(&me), &object);
            }
        }
        self.cross.this = before;
    }

    /// A method or a property, of an instance or of the class itself.
    fn member(
        &mut self,
        prop: &Prop<'a>,
        class: &str,
        prefix: &str,
        owner: &str,
        me: Option<&(String, Type)>,
        object: &Object<'a>,
    ) {
        self.types.refuel();
        let comment = Comment::new(prop.docs);
        if prop.name.starts_with('_')
            || comment.is_hidden()
            || matches!(&*prop.name, "toJSON" | "prototype" | "constructor")
        {
            return;
        }
        let short = snake(&names_of(&prop.name));
        let full = format!("{class}.{}", prop.name);
        let target = Target {
            wish: format!("{prefix}_{short}"),
            foreign: full.clone(),
            kind: Kind::Call,
            // `afterRegister?(): void` isn't always there.
            callee: format!(
                "{owner}{}{}",
                access(&prop.name),
                if prop.is_optional && matches!(prop.what, What::Method(_)) {
                    "?."
                } else {
                    ""
                }
            ),
            export: None,
            me: me.cloned(),
            class: Some(class.to_owned()),
            first: None,
            owner: prop.owner.map(|owner| self.cross.known_class(owner)),
        };
        let forms = match &prop.what {
            What::Method(forms) => Some(forms.clone()),
            What::Value(ty)
                if self.cross.is_function(prop) && !prop.is_optional && !self.is_listener(prop) =>
            {
                let seen = self.types.see(ty);
                self.types
                    .object(&seen)
                    .map(|object| with_docs(&object.calls, prop.docs))
            }
            What::Value(_) => None,
        };
        if let Some(forms) = forms {
            if !self.events(&target, &prop.name, &forms, object) {
                self.function(&target, &forms);
            }
            return;
        }
        if prop.name.starts_with('$') || !self.wants(&full, Some(class)) {
            return;
        }
        if comment.is_deprecated() {
            return self.leave_out(&full, DEPRECATED);
        }
        let docs = comment.text(self.docs_mode());
        let seen = self.types.prop_type(prop);
        // `isMesh: true` says what the handle says already.
        if matches!(
            seen.head,
            Head::IsText(_) | Head::IsBool(_) | Head::IsNumber(_) | Head::Never
        ) {
            return;
        }
        let hint = format!("{}{}", upper_camel(class), upper_camel(&prop.name));
        let is_simple = self
            .types
            .parts(&seen)
            .iter()
            .any(|it| matches!(it.head, Head::Number));
        let hint = if is_simple {
            prop.name.clone().into_owned()
        } else {
            hint
        };
        self.cross.is_direct = false;
        let out = self.cross.cross(&seen, At::top(Way::Out, &hint));
        let mut why = None;
        match out {
            Ok(it) => {
                let mut target = target.clone();
                target.kind = Kind::Get;
                let candidate = Candidate {
                    how: it.how,
                    result: Some(self.given(it.ty)),
                    docs: docs.clone(),
                    ..Candidate::default()
                };
                self.push(&target, candidate);
            }
            Err(it) => why = Some(it),
        }
        let setter = format!("set{}", upper_camel(&prop.name));
        if me.is_some()
            && self.is_changeable(prop)
            && !self.is_event(object)
            && object.prop(&setter).is_none()
            && !matches!(self.types.see(&T::from(seen.clone())).head, Head::Any)
        {
            match self.cross.cross(&seen, At::top(Way::In, &hint)) {
                // `map.scrollZoom` is a part of the map, for which there is no other.
                Ok(it) if self.is_part(&it.ty) => {}
                Ok(it) if gives(&it.ty) => why = why.filter(|it| *it != FUNCTION).or(Some(KEPT)),
                Ok(it) if it.only.is_none() && !self.has_functions(&it.ty) => {
                    let mut target = target.clone();
                    target.kind = Kind::Set;
                    target.wish = format!("{prefix}_set_{short}");
                    let label = param_name(&prop.name, me);
                    let says = it
                        .says
                        .iter()
                        .map(|says| says.replace('$', &label))
                        .collect();
                    let candidate = Candidate {
                        args: vec![
                            it.how
                                .map_or_else(|| label.clone(), |how| put(&how, &label)),
                        ],
                        params: vec![Param {
                            name: label,
                            ty: it.ty,
                            pass: Pass::In,
                        }],
                        result: Some(Type::Void),
                        drops: true,
                        docs: if why.is_some() { docs } else { String::new() },
                        says,
                        ..Candidate::default()
                    };
                    self.push(&target, candidate);
                    if why == Some(FUNCTION) {
                        why = None;
                    }
                }
                _ => {}
            }
        }
        if let Some(why) = why {
            self.leave_out(full, why);
        }
    }

    /// Whether an object is what a listener gets.
    fn is_event(&self, object: &Object<'a>) -> bool {
        let mut owners = object.props.iter().filter_map(|prop| prop.owner);
        owners.any(|owner| is_event(owner.name))
            && object.prop("type").is_some()
            && ["target", "currentTarget", "preventDefault", "originalEvent"]
                .iter()
                .any(|name| object.prop(name).is_some())
    }

    /// Whether a type is a handle for something that is only there as a part of something else.
    fn is_part(&mut self, ty: &Type) -> bool {
        let ty = match ty {
            Type::Optional(ty) => ty,
            ty => ty,
        };
        let Type::Named(name) = ty else { return false };
        match Crossing::number(name).map(|n| &self.cross.things[n]) {
            Some(Thing::Handle(holds)) => {
                let holds = *holds;
                self.facts.parts.contains(&self.cross.root_of(holds))
            }
            _ => false,
        }
    }

    /// Whether a program should be able to change a property. Interfaces mostly don't say `readonly` where they mean it.
    fn is_changeable(&self, prop: &Prop<'a>) -> bool {
        let is_class = |symbol: Symbol<'a>| {
            self.types
                .world
                .decls(symbol)
                .iter()
                .any(|decl| matches!(decl.kind, DeclKind::Class(_)))
        };
        // `interface Material extends MaterialProperties` can be a part of what `class Material` is.
        !prop.is_readonly
            && prop
                .owner
                .is_some_and(|owner| is_class(owner) || self.cross.this.is_some_and(is_class))
    }

    /// The type of something that JavaScript gives. Of `any`, nobody knows whether it is there.
    fn given(&self, ty: Type) -> Type {
        if self.cross.is_any(&ty) {
            ty.optional()
        } else {
            ty
        }
    }

    /// Whether something in a type can be any value.
    fn has_any(&self, ty: &Type) -> bool {
        match ty {
            Type::List(of) | Type::Set(of) | Type::Optional(of) => self.has_any(of),
            Type::Map(key, value) => self.has_any(key) || self.has_any(value),
            Type::Tuple(all) => all.iter().any(|it| self.has_any(it)),
            Type::Func(params, result) => {
                params.iter().any(|it| self.has_any(it)) || self.has_any(result)
            }
            ty => self.cross.is_any(ty),
        }
    }

    /// `on("click", listener)`: a function for each event, because each gives something else. Also other functions whose
    /// first argument decides what they are. `false` if it isn't that.
    fn events(
        &mut self,
        target: &Target<'a>,
        name: &str,
        forms: &[Form<'a>],
        object: &Object<'a>,
    ) -> bool {
        let is_on = matches!(name, "on" | "addListener" | "addEventListener");
        let is_off = matches!(
            name,
            "off" | "un" | "removeListener" | "removeEventListener"
        );
        if is_off {
            if self.wants(&target.foreign, target.class.as_deref()) {
                self.leave_out(&target.foreign, LISTENER);
            }
            return true;
        }
        // The same thing under an older name.
        let is_alias =
            name != "on" && name.starts_with("add") && is_on && object.prop("on").is_some();
        if is_alias {
            return true;
        }
        // Typed events have `on`. `once` is for all of them together.
        let is_once = matches!(
            name,
            "once" | "prependListener" | "prependOnceListener" | "emit" | "fire"
        );
        if matches!(name, "once" | "prependListener" | "prependOnceListener")
            && let Some(What::Method(all)) = object.prop("on").map(|on| &on.what)
            && self.by_event(all, true).0.len() > 1
        {
            if self.wants(&target.foreign, target.class.as_deref()) {
                self.leave_out(&target.foreign, ONCE);
            }
            return true;
        }
        let (found, others) = self.by_event(forms, is_on);
        if is_once && !others.is_empty() {
            self.function(target, &others);
            return true;
        }
        let takes_function = |form: &Form<'a>| {
            let ty = form.sig.params.get(1).and_then(|param| param.ty.as_ref());
            ty.is_some_and(|ty| self.types.is_function(&self.types.see(&form.ty(ty))))
        };
        let is_other = !is_on
            && found
                .iter()
                .any(|(_, forms)| forms.iter().any(takes_function));
        if found.len() < 2 || found.len() > EVENTS || is_once || is_other {
            return false;
        }
        for (text, forms) in found {
            let target = Target {
                wish: format!("{}_{}", target.wish, snake(&names_of(&text))),
                first: Some(quoted(&text)),
                ..target.clone()
            };
            // `on("click", listener)` is for the whole map, and `on("click", layerId, listener)` for a part of it.
            let (all, some): (Vec<Form<'a>>, Vec<Form<'a>>) = forms
                .into_iter()
                .partition(|form| !is_on || takes_function(form));
            let part = some.first().and_then(|form| form.sig.params.get(1));
            let part = part.map(|part| snake(&names_of(part.name)));
            if !all.is_empty() {
                self.function(&target, &all);
            }
            if let Some(part) = part {
                let wish = if all.is_empty() {
                    target.wish.clone()
                } else {
                    format!("{}_for_{part}", target.wish)
                };
                self.function(&Target { wish, ..target }, &some);
            }
        }
        if !others.is_empty() {
            self.function(target, &others);
        }
        true
    }

    /// The forms for each event, and those that are for any.
    fn by_event(&self, forms: &[Form<'a>], is_on: bool) -> (Vec<ByEvent<'a>>, Vec<Form<'a>>) {
        let mut found: Vec<ByEvent<'a>> = Vec::new();
        let mut others = Vec::new();
        for form in forms {
            let Some(first) = form.sig.params.first().and_then(|param| param.ty.as_ref()) else {
                others.push(form.clone());
                continue;
            };
            let seen = self.types.see(&form.ty(first));
            let (texts, generic) = match &seen.head {
                Head::IsText(text) => (vec![text.clone()], None),
                Head::Union(_) if is_on => (self.types.texts(&seen).unwrap_or_default(), None),
                Head::Generic(generic, env) if is_on => {
                    let limit = self
                        .types
                        .default_of(generic, env)
                        .map(|ty| self.types.see(&ty));
                    let texts = limit
                        .map(|limit| self.types.parts(&limit))
                        .unwrap_or_default();
                    let texts = texts.into_iter().filter_map(|part| match part.head {
                        Head::IsText(text) => Some(text),
                        _ => None,
                    });
                    (texts.collect(), Some(generic.name))
                }
                _ => (Vec::new(), None),
            };
            if texts.is_empty() {
                others.push(form.clone());
            }
            for text in texts {
                let form = match generic {
                    Some(generic) => form.with(generic, Head::IsText(text.clone()).into()),
                    None => form.clone(),
                };
                match found.iter_mut().find(|(known, _)| *known == text) {
                    Some((_, forms)) => forms.push(form),
                    None => found.push((text, vec![form])),
                }
            }
        }
        (found, others)
    }

    /// The forms of one function, of which mostly one is taken.
    fn function(&mut self, target: &Target<'a>, forms: &[Form<'a>]) {
        if !self.wants(&target.foreign, target.class.as_deref()) {
            return;
        }
        self.types.refuel();
        let forms = &self.types.told(forms);
        self.cross.is_direct = target.class.is_none();
        let comments: Vec<Comment> = forms.iter().map(|form| Comment::new(form.docs)).collect();
        if comments.iter().any(Comment::is_hidden)
            && comments
                .iter()
                .all(|it| it.is_hidden() || it.text(Docs::Short).is_empty())
        {
            return;
        }
        let shown = if target.kind == Kind::New {
            format!("new {}", target.foreign)
        } else {
            target.foreign.clone()
        };
        let usable: Vec<usize> = (0..forms.len())
            .filter(|i| !comments[*i].is_deprecated() && !comments[*i].is_hidden())
            .collect();
        if usable.is_empty() {
            return self.leave_out(shown, DEPRECATED);
        }
        if let Some((read, write)) = self.pair(target, forms, &usable) {
            // `unknown(): never`, for who has set none.
            let gives = |i: &usize| {
                let form = &forms[*i];
                let ty = form
                    .sig
                    .result
                    .as_ref()
                    .map(|ty| self.types.see(&form.ty(ty)).head);
                !matches!(ty, Some(Head::Never | Head::Void | Head::Undefined))
            };
            let (before, name) = match (&target.me, target.foreign.rsplit_once('.')) {
                (Some((me, _)), _) => (format!("{me}_"), ""),
                (None, Some((object, _))) => (format!("{}_", inner_name(object)), ""),
                (None, None) => (String::new(), &*target.wish),
            };
            let set = Target {
                wish: match target
                    .wish
                    .strip_prefix(&before)
                    .filter(|_| name.is_empty())
                {
                    Some(rest) => format!("{before}set_{rest}"),
                    None => format!("set_{}", target.wish),
                },
                export: None,
                ..target.clone()
            };
            if read.iter().any(gives) {
                self.best(target, forms, &comments, &read, &shown);
            }
            self.best(&set, forms, &comments, &write, &format!("{shown}(…)"));
            return;
        }
        self.best(target, forms, &comments, &usable, &shown);
    }

    /// The forms that look at something, and those that change it: `x()` and `x(value)`, or `attr(name)` and
    /// `attr(name, value)`.
    fn pair(
        &self,
        target: &Target<'a>,
        forms: &[Form<'a>],
        usable: &[usize],
    ) -> Option<(Vec<usize>, Vec<usize>)> {
        if target.kind != Kind::Call || target.me.is_none() && !target.foreign.contains('.') {
            return None;
        }
        // `on(name)` and `on(name, listener)` aren't a pair in this sense.
        let last = target.foreign.rsplit('.').next().unwrap_or("");
        if matches!(last, "on" | "once" | "addListener" | "addEventListener") {
            return None;
        }
        let is_read = |i: &usize| forms[*i].sig.params.is_empty() && forms[*i].sig.result.is_some();
        let is_needed = |param: &super::tree::Param<'a>| !param.is_optional && !param.is_rest;
        let is_write = |i: &usize| forms[*i].sig.params.first().is_some_and(is_needed);
        if usable.iter().any(is_read) && usable.iter().any(is_write) {
            return Some(usable.iter().partition(|i| is_read(i)));
        }
        let is_write = |i: &usize| {
            let result = forms[*i].sig.result.as_ref();
            result.is_some_and(|ty| matches!(ty, Ty::Name(path, _) if path.first == "this"))
        };
        let (write, read): (Vec<usize>, Vec<usize>) = usable.iter().partition(|i| is_write(i));
        let goes_on = |i: &usize| {
            let params = &forms[*i].sig.params;
            read.iter().any(|read| {
                let known = &forms[*read].sig.params;
                let mut both = known.iter().zip(params);
                params.get(known.len()).is_some_and(is_needed)
                    && both.all(|(a, b)| is_needed(a) && a.name == b.name)
            })
        };
        let is_pair = !read.is_empty() && !write.is_empty() && write.iter().all(goes_on);
        is_pair.then_some((read, write))
    }

    /// Takes the form that a person would take.
    fn best(
        &mut self,
        target: &Target<'a>,
        forms: &[Form<'a>],
        comments: &[Comment],
        usable: &[usize],
        shown: &str,
    ) {
        let mut all: Vec<Candidate> = Vec::new();
        let mut why = None;
        for (nth, i) in usable.iter().enumerate().take(24) {
            let form = &forms[*i];
            let mut found: Vec<Result<Candidate, Why>> = Vec::new();
            for (way, params) in (0..).zip(self.params(form)) {
                self.cross.asked = self.asks(target, form);
                let mut it = self.candidate(target, form, params, &comments[*i], shown);
                self.cross.asked = Asked::Nothing;
                if let Ok(it) = &mut it {
                    it.score -= 2 * way;
                }
                found.push(it);
            }
            for it in found {
                let mut it = match it {
                    Ok(it) => it,
                    Err(it) => {
                        why.get_or_insert(it);
                        continue;
                    }
                };

                it.score -= i32::try_from(nth).unwrap_or(0);
                // `identity(): undefined`
                if it.params.is_empty() && it.result == Some(Type::Void) {
                    it.score -= 8;
                }
                all.push(it);
            }
        }
        // `filter(collection: string)` next to `filter<T>(collection: T[])` is a detail.
        let first = |it: &Candidate, is: fn(&Type) -> bool| {
            it.params.first().is_some_and(|param| match &param.ty {
                Type::Optional(ty) => is(ty),
                ty => is(ty),
            })
        };
        if all
            .iter()
            .any(|it| first(it, |ty| matches!(ty, Type::List(_))))
        {
            for it in &mut all {
                it.score -= if first(it, |ty| *ty == Type::String) {
                    5
                } else {
                    0
                };
            }
        }
        // `new Matrix4()` and `new Matrix4(n11, n12, …, n44)`: there are functions to change it.
        if target.kind == Kind::New && all.iter().any(|it| it.params.is_empty()) {
            for it in &mut all {
                let is_needed = |param: &&Param| !matches!(param.ty, Type::Optional(_));
                let needed = it.params.iter().filter(is_needed).count();
                it.score -= if needed > PLENTY { 1000 } else { 0 };
            }
        }
        let short: Vec<(Vec<Param>, Vec<String>, Option<Type>)> = all
            .iter()
            .map(|it| (it.params.clone(), it.args.clone(), it.result.clone()))
            .collect();
        let mut best = all.into_iter().rev().max_by_key(|it| it.score);
        // `clock(date?)` and `clock(date, format, strict?)` are one function, whose `format` can be left out.
        if let Some(it) = &mut best {
            for (params, args, result) in &short {
                merge(it, params, args, result.as_ref());
            }
        }
        match best {
            Some(mut it) => {
                if it.docs.is_empty() {
                    it.docs = comments
                        .iter()
                        .map(|it| it.text(self.docs_mode()))
                        .find(|it| !it.is_empty())
                        .unwrap_or_default();
                }
                self.push(target, it);
            }
            // What gives something that nobody needs isn't missed.
            None => self.leave_out(shown, why.unwrap_or(MIXED)),
        }
    }

    fn candidate(
        &mut self,
        target: &Target<'a>,
        form: &Form<'a>,
        params: Vec<super::types::TuplePart<'a>>,
        comment: &Comment,
        shown: &str,
    ) -> Result<Candidate, Why> {
        let mut out = Candidate {
            docs: comment.text(self.docs_mode()),
            ..Candidate::default()
        };
        let last = target.foreign.rsplit('.').next().unwrap_or("");
        let is_remover = ["remove", "off", "un"]
            .iter()
            .any(|it| last.starts_with(it));
        let is_listener = |ty: &Type| match ty {
            Type::Optional(of) => matches!(&**of, Type::Func(_, of) if **of == Type::Void),
            ty => matches!(ty, Type::Func(_, of) if **of == Type::Void),
        };
        let mut labels = Params::default();
        if let Some((me, _)) = &target.me {
            labels.name(me);
        }
        let hint = hint_of(target);
        self.cross.result = match (&form.sig.result, target.kind) {
            _ if target.me.is_some() => None,
            (_, Kind::New) => self.cross.this,
            (Some(ty), _) => match self.types.see(&form.ty(ty)).head {
                Head::Named(symbol, _) => Some(symbol),
                _ => None,
            },
            _ => None,
        };
        let keeps = self.keeps(target, form);
        // `zoomTo(zoom, { easing })` calls it for each picture. `parse(text, { walkTokens })` is done when it gives the text.
        let keeps_options = keeps || !self.gives_data(form);
        let mut optional = Vec::new();
        for (i, param) in params.iter().enumerate() {
            if let (0, Some(first)) = (i, &target.first) {
                out.args.push(first.clone());
                continue;
            }
            let seen = self.types.see(&param.ty);
            // `buf?: undefined` is how the simple one of two forms says that the other has more.
            if param.is_optional && matches!(seen.head, Head::Undefined | Head::Never) {
                out.score += 4;
                break;
            }
            let seen = match &seen.head {
                // `min<T extends DateTime[]>(...dates: T)`
                Head::Generic(generic, env) if param.is_rest => self
                    .types
                    .default_of(generic, env)
                    .map_or(seen, |limit| self.types.see(&limit)),
                _ => seen,
            };
            let seen = if param.is_rest && !matches!(seen.head, Head::List(_)) {
                Head::List(Head::Any.into()).into()
            } else {
                seen
            };
            let label = if param.name.is_empty() {
                self.unnamed(&seen)
            } else {
                param.name.to_owned()
            };
            let is_simple = self
                .types
                .parts(&seen)
                .iter()
                .any(|it| matches!(it.head, Head::Number | Head::List(_)));
            let says_nothing = matches!(
                &*label,
                "value" | "val" | "v" | "x" | "n" | "num" | "number" | "arg" | "newValue"
            );
            let inner = if is_simple && says_nothing && params.len() == 1 {
                // `date.month(value)` and `date.setMonth(value)`
                target.foreign.clone()
            } else if is_simple {
                label.clone()
            } else {
                format!("{hint}{}", upper_camel(&label))
            };
            let crossed = self.cross.cross(&seen, At::top(Way::In, &inner));
            let is_optional = param.is_optional
                || param.is_rest
                || matches!(&crossed, Ok(it) if matches!(it.ty, Type::Optional(_)));
            // `...args: any[]` says nothing.
            let is_nothing = match &seen.head {
                Head::List(of) => matches!(self.types.see(of).head, Head::Any | Head::Unknown),
                _ => false,
            };
            // Something that only comes back to whoever gives it.
            let is_context = i > 0
                && is_optional
                && (param.name == "eventData"
                    || matches!(seen.head, Head::Any | Head::Unknown | Head::AnyObject))
                && matches!(
                    param.name,
                    "context"
                        | "ctx"
                        | "thisArg"
                        | "thisArgs"
                        | "scope"
                        | "self"
                        | "that"
                        | "eventData"
                );
            let crossed = if is_context {
                Err(UNMADE)
            } else if param.is_rest && is_nothing {
                Err(crate::js::cross::ANY)
            } else {
                match crossed {
                    Ok(it)
                        if (keeps || keeps_options && self.struct_of(&it.ty).is_some())
                            && self.is_giving(&it.ty) =>
                    {
                        Err(KEPT)
                    }
                    crossed => crossed,
                }
            };
            let crossed = match crossed {
                Ok(it) if is_remover && is_listener(&it.ty) => Err(LISTENER),
                it => it,
            };
            let crossed = match crossed {
                Ok(it) => it,
                // `use(...plugins)` without any does nothing, but `later()` without values for the function still calls it.
                Err(why)
                    if param.is_rest
                        && (i + 1 < params.len() || i == 0 && !target.wish.ends_with("_call")) =>
                {
                    return Err(why);
                }
                // `list.filter()` without its predicate is nothing that somebody would call.
                Err(KEPT) if i == 0 && target.me.is_some() => return Err(KEPT),
                Err(why) if is_optional || self.can_be_none(&param.ty) => {
                    out.args.push("undefined".into());
                    if why != USELESS && why != UNMADE {
                        out.left_out.push(LeftOut {
                            name: format!("{shown}({label})"),
                            reason: why.into(),
                        });
                        out.score -= 3;
                    }
                    continue;
                }
                Err(why) => return Err(why),
            };
            if let Some(only) = &crossed.only {
                // `removeHook('beforeSanitize')` is less than its name says.
                let is_text = !param.is_optional && only.starts_with('\'');
                out.score -= if is_text { 3 } else { 0 };
                out.args.push(if param.is_optional {
                    "undefined".into()
                } else {
                    only.clone()
                });
                continue;
            }
            out.score += if is_optional { 1 } else { 2 };
            // `{ leading: true }` is what one of the forms is for.
            let has_fixes = self.struct_of(&crossed.ty).is_some_and(|index| {
                matches!(&self.cross.things[index], Thing::Struct(data)
                    if data.fixes.iter().any(|(_, how)| !how.contains('$')))
            }) || self.cross.is_any(&crossed.ty) && crossed.how.is_some();
            out.score -= if has_fixes { 4 } else { 0 };
            out.score -= if self.cross.is_any(&crossed.ty) {
                6
            } else if self.has_any(&crossed.ty) {
                2
            } else if let Type::List(of) = &crossed.ty {
                match **of {
                    // An `Int8Array`, and so on.
                    Type::Int(_) => 4,
                    // Numbers are less work for whoever gives them.
                    Type::String => 1,
                    _ => 0,
                }
            } else {
                0
            };
            let name = labels.name(label.trim_start_matches('_'));
            let code = if is_js_word(&name) {
                labels.name(&format!("{name}_"))
            } else {
                name
            };
            if let Some(says) = &crossed.says {
                out.says.push(says.replace('$', &code));
            }
            let is_there = matches!(crossed.ty, Type::Optional(_)) || !is_optional;
            let crossed = if param.is_rest {
                crossed
            } else if self.is_all_optional(&crossed) {
                crossed.always()
            } else if is_there {
                crossed
            } else {
                crossed.optional()
            };
            let (ty, arg) = match self.struct_of(&crossed.ty).filter(|_| !param.is_rest) {
                // The functions of an object become parameters.
                Some(index) => {
                    if keeps_options && let Thing::Struct(data) = &self.cross.things[index] {
                        let kept = data.functions.iter().filter(|it| gives(&it.crossed.ty));
                        out.left_out.extend(kept.map(|it| LeftOut {
                            name: format!("{shown}({})", it.name),
                            reason: KEPT.into(),
                        }));
                    }
                    let how = crossed.how.as_deref().unwrap_or("$");
                    match self.lift(index, how, &code, &mut labels, keeps_options) {
                        Some(lift) => {
                            out.lifted.push(index);
                            optional.extend(lift.optional);
                            let at = out.params.len();
                            out.params.extend(lift.needed);
                            if lift.is_all {
                                out.args.push(lift.code);
                                continue;
                            }
                            // The object itself comes first.
                            out.params.insert(
                                at,
                                Param {
                                    name: code,
                                    ty: crossed.ty,
                                    pass: Pass::In,
                                },
                            );
                            out.args.push(lift.code);
                            continue;
                        }
                        None => (crossed.ty, put(how, &code)),
                    }
                }
                None => {
                    let arg = crossed
                        .how
                        .as_ref()
                        .map_or_else(|| code.clone(), |how| put(how, &code));
                    (crossed.ty, arg)
                }
            };
            out.args.push(if param.is_rest {
                format!("...{arg}")
            } else {
                arg
            });
            out.params.push(Param {
                name: code,
                ty,
                pass: Pass::In,
            });
        }
        while out.args.last().is_some_and(|arg| arg == "undefined") {
            out.args.pop();
        }
        // Each parameter goes as it is to its own place.
        out.is_plain = target.first.is_none()
            && out.args.len() == out.params.len()
            && out
                .args
                .iter()
                .zip(&out.params)
                .all(|(arg, param)| *arg == param.name)
            && optional.is_empty();
        out.params.extend(optional);
        // What can be `none` can be left out if everything behind it can.
        for param in out.params.iter_mut().rev() {
            if !matches!(param.ty, Type::Optional(_)) {
                break;
            }
            param.pass = Pass::Optional;
        }
        self.result(target, form, comment, &mut out)?;
        // `add(out: vec3, a: vec3, b: vec3): vec3` writes into an array, which nobody sees here, and gives it.
        if let [first, ..] = out.params.as_slice()
            && first.name == "out"
            && out.args[0] == "out"
            && matches!(first.ty, Type::Tuple(_) | Type::List(_))
            && (out.result.as_ref() == Some(&first.ty)
                || matches!(&out.result, Some(Type::Optional(of)) if **of == first.ty))
        {
            out.params.remove(0);
            out.args[0] = "[]".into();
            out.is_plain = false;
        }
        // `new Fraction(other: Fraction)` doesn't help who has none.
        let is_same = |it: &Param| Some(&it.ty) == out.result.as_ref();
        if target.me.is_none()
            && matches!(out.result, Some(Type::Named(_)))
            && out.params.iter().any(is_same)
        {
            out.score -= 5;
        }
        let ok = out
            .params
            .iter()
            .all(|param| self.is_allowed(&param.ty, Place::Param))
            && out
                .result
                .as_ref()
                .is_none_or(|ty| self.is_allowed(ty, Place::Result));
        if ok { Ok(out) } else { Err(MIXED) }
    }

    /// The parameters of a form, where `...args: [a: A, b: B]` is two. `...args: [] | [options: Options]` can be given in
    /// two ways.
    fn params(&self, form: &Form<'a>) -> Vec<Vec<super::types::TuplePart<'a>>> {
        let mut out = vec![Vec::new()];
        for param in &form.sig.params {
            let ty = param.ty.as_ref().map_or(Head::Any.into(), |ty| form.ty(ty));
            let tuples: Vec<_> = if param.is_rest {
                let of = self.types.parts(&self.types.see(&ty));
                let tuples = of.iter().filter_map(|it| match &it.head {
                    Head::Tuple(parts) => Some(parts.clone()),
                    _ => None,
                });
                let tuples: Vec<_> = tuples.collect();
                if tuples.len() == of.len() {
                    tuples
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };
            if tuples.is_empty() {
                for ways in &mut out {
                    ways.push(super::types::TuplePart {
                        name: param.name,
                        ty: ty.clone(),
                        is_optional: param.is_optional,
                        is_rest: param.is_rest,
                    });
                }
                continue;
            }
            // With `[]`, the first of the others doesn't have to be there.
            let is_optional = tuples.iter().any(|parts| parts.is_empty());
            // Nothing can stand behind it, so there is one until now.
            let before = out.remove(0);
            let is_only = tuples.len() == 1;
            for parts in tuples.iter().filter(|parts| is_only || !parts.is_empty()) {
                let parts = parts.iter().map(|part| super::types::TuplePart {
                    // The rest of a tuple is written `...B[]` already.
                    name: if part.name.is_empty() {
                        param.name
                    } else {
                        part.name
                    },
                    is_optional: part.is_optional || is_optional,
                    ..part.clone()
                });
                out.push(before.iter().cloned().chain(parts).collect());
            }
        }
        out
    }

    fn can_be_none(&self, ty: &T<'a>) -> bool {
        self.types
            .parts(&self.types.see(ty))
            .iter()
            .any(|it| matches!(it.head, Head::Undefined))
    }

    /// A name for a parameter that is taken apart: `{ a, b }: Options`.
    fn unnamed(&self, seen: &Seen<'a>) -> String {
        let name = match seen.head {
            Head::Named(symbol, _) => Some(symbol.name),
            _ => seen.name.map(|symbol| symbol.name),
        };
        match name {
            Some(name) if !name.ends_with("Options") && !name.ends_with("Props") => name.to_owned(),
            _ => "options".into(),
        }
    }

    /// Whether an object has only fields that can be left out, and something that is always the same. Then nobody has to
    /// write an empty one.
    fn is_all_optional(&self, crossed: &Crossed) -> bool {
        let has_fixes = crossed
            .how
            .as_ref()
            .is_some_and(|how| how.starts_with("{ ...$, "));
        has_fixes
            && self
                .struct_of(&crossed.ty)
                .is_some_and(|index| match &self.cross.things[index] {
                    Thing::Struct(data) => {
                        data.fields.iter().all(|it| it.can_leave_out)
                            && data.functions.iter().all(|it| it.is_optional)
                    }
                    _ => false,
                })
    }

    /// Makes parameters of the functions that an object has, which `how` makes of the parameter `code`. `None` if it has
    /// no functions, or too many of them.
    fn lift(
        &self,
        index: usize,
        how: &str,
        code: &str,
        labels: &mut Params,
        keeps: bool,
    ) -> Option<Lift> {
        let Thing::Struct(data) = &self.cross.things[index] else {
            return None;
        };
        let is_few = data.functions.len() <= LIFTED;
        let mut out = Lift {
            is_all: data.fields.is_empty(),
            ..Lift::default()
        };
        let mut parts = Vec::new();
        if !out.is_all {
            let inside = how.strip_prefix("$ && ").unwrap_or(how);
            let inside = inside
                .strip_prefix("{ ")
                .and_then(|it| it.strip_suffix(" }"));
            // The object may not be there, and then there is still one for the functions.
            parts.push(put(&inside.unwrap_or("...$").replace("$.", "$?."), code));
        }
        for it in data.functions.iter().filter(|it| is_few || !it.is_optional) {
            if keeps && gives(&it.crossed.ty) {
                continue;
            }
            let mut name = labels.name(it.name.trim_start_matches('_'));
            if is_js_word(&name) {
                name = labels.name(&format!("{name}_"));
            }
            let value = it
                .crossed
                .how
                .as_ref()
                .map_or_else(|| name.clone(), |how| put(how, &name));
            let field = field_name(&it.name);
            let pair = if field == value {
                field
            } else {
                format!("{field}: {value}")
            };
            let ty = it.crossed.ty.clone();
            if it.is_optional {
                parts.push(format!("...({name} && {{ {pair} }})"));
                out.optional.push(Param {
                    name,
                    ty: ty.optional(),
                    pass: Pass::In,
                });
            } else {
                parts.push(pair);
                out.needed.push(Param {
                    name,
                    ty,
                    pass: Pass::In,
                });
            }
        }
        if out.optional.is_empty() && out.needed.is_empty() {
            return None;
        }
        out.code = format!("{{ {} }}", parts.join(", "));
        Some(out)
    }

    /// Whether something calls the functions that it is given later, as far as its names and its result say it. Then those that
    /// give a result would stop the program.
    fn keeps(&self, target: &Target<'a>, form: &Form<'a>) -> bool {
        if target.kind == Kind::New || target.wish.contains("_set_") {
            return true;
        }
        let name = target.foreign.rsplit('.').next().unwrap_or("");
        let is_for_later = ["set", "add", "register", "use", "on", "define", "create"]
            .iter()
            .any(|start| {
                name.strip_prefix(start)
                    .is_some_and(|rest| !rest.starts_with(char::is_lowercase))
            });
        let Some(result) = &form.sig.result else {
            return is_for_later;
        };
        let seen = self.types.see(&form.ty(result));
        let is_kept = |it: &Seen<'a>| match &it.head {
            Head::Own(name, _) => matches!(*name, "Promise" | "PromiseLike"),
            Head::This | Head::Void | Head::Undefined => is_for_later,
            Head::Named(symbol, _) if self.cross.this == Some(*symbol) => is_for_later,
            Head::Named(symbol, _) if self.cross.is_class(*symbol) => true,
            // `transform(fn: (value: A) => B): Transform` keeps it. `hierarchy(data: T, children: (it: T) => T[])` needs it
            // for something that is there already.
            Head::Named(..) => self.is_callable(it) || self.has_methods(it) && !works_now(form.sig),
            Head::Object(_) => self.is_callable(it),
            // `once<F extends () => any>(call: F): F`
            Head::Generic(generic, env) => (self.types.default_of(generic, env))
                .is_some_and(|limit| self.is_callable(&self.types.see(&limit))),
            _ => false,
        };
        self.types.parts(&seen).iter().any(is_kept)
    }

    /// What a function does with the `unknown` that the functions give which it takes.
    fn asks(&self, target: &Target<'a>, form: &Form<'a>) -> Asked {
        let name = snake(target.foreign.rsplit('.').next().unwrap_or(""));
        let has = |all: &[&str]| name.split('_').any(|word| all.contains(&word));
        if is_event(&name)
            || has(&[
                "each",
                "on",
                "tap",
                "subscribe",
                "listen",
                "defer",
                "delay",
                "timeout",
                "interval",
                "debounce",
                "throttle",
            ])
            || !self.gives_data(form)
        {
            return Asked::Nothing;
        }
        let result = (form.sig.result.as_ref()).map(|ty| self.types.see(&form.ty(ty)).head);
        let is_whether = has(&[
            "filter",
            "find",
            "some",
            "every",
            "reject",
            "partition",
            "remove",
            "until",
            "while",
        ]);
        match result {
            Some(Head::Bool) => Asked::Whether,
            _ if is_whether => Asked::Whether,
            _ => Asked::Value,
        }
    }

    /// Whether a function gives something that is ready, and not nothing, its own object, or something that works on.
    fn gives_data(&self, form: &Form<'a>) -> bool {
        let Some(result) = &form.sig.result else {
            return false;
        };
        let seen = self.types.see(&form.ty(result));
        let is_data = |it: &Seen<'a>| match &it.head {
            Head::This | Head::Void | Head::Undefined | Head::Never => false,
            Head::Named(symbol, _) => !self.cross.is_class(*symbol) && !self.has_methods(it),
            _ => true,
        };
        self.types.parts(&seen).iter().any(is_data)
    }

    fn has_methods(&self, seen: &Seen<'a>) -> bool {
        let object = self.types.object(seen);
        object.is_some_and(|object| {
            let mut props = object.props.iter();
            props.any(|prop| !prop.is_optional && self.cross.is_function(prop))
        })
    }

    fn is_callable(&self, seen: &Seen<'a>) -> bool {
        let object = self.types.object(seen);
        object.is_some_and(|object| !object.calls.is_empty())
    }

    /// Whether something is a function with a result, or can only be given with one.
    fn is_giving(&self, ty: &Type) -> bool {
        gives(ty)
            || self
                .struct_of(ty)
                .is_some_and(|index| match &self.cross.things[index] {
                    Thing::Struct(data) => {
                        let mut functions = data.functions.iter();
                        let is_empty = data.fields.is_empty();
                        functions.any(|it| !it.is_optional && gives(&it.crossed.ty))
                            || is_empty && data.functions.iter().all(|it| gives(&it.crossed.ty))
                    }
                    _ => false,
                })
    }

    /// Whether a struct can't stand alone, because some of what it has are functions.
    fn has_functions(&self, ty: &Type) -> bool {
        self.struct_of(ty)
            .is_some_and(|index| match &self.cross.things[index] {
                Thing::Struct(data) => {
                    data.fields.is_empty() || data.functions.iter().any(|it| !it.is_optional)
                }
                _ => false,
            })
    }

    fn crossed_result(&mut self, seen: &Seen<'a>, hint: &str) -> Result<Crossed, Why> {
        self.cross.is_result = true;
        let out = self.cross.cross(seen, At::top(Way::Out, hint));
        self.cross.is_result = false;
        out
    }

    /// The struct that a type is, also if it can be `none`.
    fn struct_of(&self, ty: &Type) -> Option<usize> {
        let Type::Named(name) = (match ty {
            Type::Optional(of) => &**of,
            ty => ty,
        }) else {
            return None;
        };
        let index = Crossing::number(name)?;
        matches!(self.cross.things[index], Thing::Struct(_)).then_some(index)
    }

    fn result(
        &mut self,
        target: &Target<'a>,
        form: &Form<'a>,
        comment: &Comment,
        out: &mut Candidate,
    ) -> Result<(), Why> {
        let can_fail = comment.can_throw() || matches!(form.sig.result, Some(Ty::Is(_, _, true)));
        let hint = format!("{}Result", hint_of(target));
        let ty = match (&form.sig.result, target.kind, self.cross.this) {
            (_, Kind::New, Some(symbol)) if target.class.is_some() => {
                self.cross.handle(Holds::Symbol(symbol), Way::Out)?
            }
            (None, ..) => {
                out.drops = true;
                Type::Void
            }
            (Some(ty), ..) => {
                for generic in &form.sig.generics {
                    let is_told = form.sig.params.iter().any(|param| {
                        (param.ty.as_ref()).is_some_and(|ty| mentions(ty, generic.name))
                    });
                    if let Some(limit) = &generic.limit
                        && !is_told
                        && mentions(ty, generic.name)
                        && let Head::Named(symbol, _) = self.types.see(&form.ty(limit)).head
                        && !self.cross.is_apart(symbol)
                    {
                        self.chosen.insert(symbol);
                    }
                }
                let mut seen = self.types.see(&form.ty(ty));
                let is_later =
                    |it: &Seen<'a>| matches!(it.head, Head::Own("Promise" | "PromiseLike", _));
                if self.types.parts(&seen).iter().any(is_later) {
                    out.is_async = true;
                    out.score -= 5;
                    seen = self.types.awaited(&seen.into());
                }
                if target.me.is_none() {
                    self.types
                        .parts(&seen)
                        .iter()
                        .for_each(|it| self.types.learn(it));
                }
                // Itself, or what becomes of functions that weren't waited for.
                let is_itself = self
                    .types
                    .object(&seen)
                    .is_some_and(|object| object.symbol.is_some());
                let is_list_of_later = match &seen.head {
                    Head::List(of) => self.types.parts(&self.types.see(of)).iter().any(is_later),
                    _ => false,
                };
                // `Howler.mute(true): this` is `Howler`, which everybody has already.
                let is_only =
                    self.is_only && target.me.is_none() && matches!(seen.head, Head::This);
                let is_there = !target.callee.ends_with("?.");
                match seen.head {
                    _ if is_itself || is_list_of_later || is_only => {
                        out.drops = true;
                        Type::Void
                    }
                    Head::Void | Head::Undefined | Head::Never => Type::Void,
                    // `date.month()`
                    Head::Number if is_there => number_called(&target.foreign),
                    _ => match self.crossed_result(&seen, &hint) {
                        Ok(it) => {
                            let it = if is_there { it } else { it.optional() };
                            out.how = it.how;
                            self.given(it.ty)
                        }
                        // Something that nothing takes. What the function does may still be useful.
                        Err(USELESS)
                            if target.kind == Kind::Call
                                && target.me.is_some()
                                && target
                                    .wish
                                    .split('_')
                                    .all(|it| !matches!(it, "get" | "create" | "is")) =>
                        {
                            out.drops = true;
                            out.score -= 4;
                            Type::Void
                        }
                        // `boolean | 0` can still be looked at.
                        Err(SEVERAL) => {
                            out.score -= 4;
                            self.cross.handle(Holds::Own("any"), Way::Out)?.optional()
                        }
                        Err(why) => return Err(why),
                    },
                }
            }
        };
        out.score += if ty == Type::Void { 0 } else { 2 };
        // `on(name)` gives the listener that `on(name, listener)` has set.
        let is_function = |ty: &Type| match ty {
            Type::Optional(of) => matches!(**of, Type::Func(..)),
            _ => false,
        };
        out.score -= if is_function(&ty) { 5 } else { 0 };
        out.score -= if matches!(&ty, Type::Optional(of) if self.cross.is_any(of)) {
            4
        } else {
            0
        };
        out.result = Some(if out.is_async || can_fail {
            Type::Result(Box::new(ty))
        } else {
            ty
        });
        Ok(())
    }

    fn is_allowed(&self, ty: &Type, place: Place) -> bool {
        // A function that is given becomes a handle at the end.
        let (ty, place) = match super::held::given(ty) {
            Some(ty) if place == Place::Result => (ty, Place::Param),
            _ => (ty, place),
        };
        rules::crosses(crate::model::Lang::Js, ty, place, &|name| {
            Some(match &self.cross.things[Crossing::number(name)?] {
                Thing::Handle(_) => Named::Handle,
                Thing::Struct(_) => Named::Struct,
                Thing::Enum { .. } => Named::Enum,
            })
        })
    }

    /// Takes a function in.
    fn push(&mut self, target: &Target<'a>, it: Candidate) {
        let result = it.result.unwrap_or(Type::Void);
        let args = it.args.join(", ");
        let callee = &target.callee;
        let mut call = match target.kind {
            Kind::Call => format!("{callee}({args})"),
            Kind::New => format!("new {callee}({args})"),
            Kind::Get => callee.clone(),
            Kind::Set => format!("{callee} = {args}"),
        };
        if let Some(how) = &it.how {
            let is_once = how.matches('$').count() == 1;
            call = if it.is_async {
                format!("{call}.then((it) => {})", body(&put(how, "it")))
            } else if is_once || target.kind == Kind::Get {
                put(how, &call)
            } else {
                format!("((it) => {})({call})", body(&put(how, "it")))
            };
        }
        let mut heads: Vec<&str> = it.params.iter().map(|param| param.name.as_str()).collect();
        if let Some((me, _)) = &target.me {
            heads.insert(0, me);
        }
        let is_void = matches!(&result, Type::Void)
            || matches!(&result, Type::Result(of) if **of == Type::Void) && !it.is_async;
        let inside = if is_void && (it.drops || target.kind == Kind::Set) {
            format!("{{ {call} }}")
        } else {
            body(&call)
        };
        let code = format!("({}) => {inside}", heads.join(", "));
        let is_itself =
            it.is_plain && target.kind == Kind::Call && it.how.is_none() && target.me.is_none();
        let mut params = it.params;
        if let Some((me, ty)) = &target.me {
            params.insert(
                0,
                Param {
                    name: me.clone(),
                    ty: ty.clone(),
                    pass: Pass::In,
                },
            );
        }
        let mut docs = it.docs;
        if self.docs_mode() != Docs::None {
            for says in it.says {
                docs = if docs.is_empty() {
                    says
                } else {
                    format!("{docs}\n\n{says}")
                };
            }
        }
        for param in &params {
            self.accept(&param.ty);
        }
        self.accept(&result);
        for out in it.left_out {
            if !self.left_out.iter().any(|known| known.name == out.name) {
                self.left_out.push(out);
            }
        }
        self.lifted.extend(it.lifted);
        self.made.push(Made {
            wish: target.wish.clone(),
            // `module.default` can be written without an arrow, as it needs no `this`.
            export: if is_itself {
                target.export.clone()
            } else {
                None
            },
            code: if is_itself && target.callee == "module.default" {
                target.callee.clone()
            } else {
                code
            },
            params,
            result,
            is_async: it.is_async,
            docs,
            foreign: target.foreign.clone(),
            class: target.class.clone(),
            has_me: target.me.is_some(),
            owner: target.owner,
            kind: target.kind,
        });
    }

    /// Goes on with the classes in a type that was taken in.
    fn accept(&mut self, ty: &Type) {
        let mut found = Vec::new();
        self.walk(ty, Way::In, &mut |holds, _| {
            if let Holds::Symbol(symbol) = holds {
                found.push(symbol);
            }
        });
        for symbol in found {
            self.enqueue(symbol);
        }
    }

    /// Everything in a type that a program holds, with the way that it goes.
    fn walk(&self, ty: &Type, way: Way, look: &mut dyn FnMut(Holds<'a>, Way)) {
        self.walk_inside(ty, way, look, &mut Vec::new());
    }

    fn walk_inside(
        &self,
        ty: &Type,
        way: Way,
        look: &mut dyn FnMut(Holds<'a>, Way),
        seen: &mut Vec<usize>,
    ) {
        match ty {
            Type::Named(name) => {
                let Some(index) = Crossing::number(name) else {
                    return;
                };
                match &self.cross.things[index] {
                    Thing::Handle(holds) => look(*holds, way),
                    Thing::Struct(data) if !seen.contains(&index) => {
                        seen.push(index);
                        for field in &data.fields {
                            self.walk_inside(&field.ty, way, look, seen);
                        }
                    }
                    _ => {}
                }
            }
            Type::List(of) | Type::Set(of) | Type::Optional(of) | Type::Result(of) => {
                self.walk_inside(of, way, look, seen)
            }
            Type::Map(key, value) => {
                self.walk_inside(key, way, look, seen);
                self.walk_inside(value, way, look, seen);
            }
            Type::Tuple(all) => all
                .iter()
                .for_each(|it| self.walk_inside(it, way, look, seen)),
            Type::Func(params, result) => {
                let back = if way == Way::In { Way::Out } else { Way::In };
                params
                    .iter()
                    .for_each(|it| self.walk_inside(it, back, look, seen));
                self.walk_inside(result, way, look, seen);
            }
            _ => {}
        }
    }

    /// The structs that are used, with the ways that they go.
    fn used(&self) -> BTreeMap<usize, ()> {
        let mut out = BTreeMap::new();
        let mut stack: Vec<&Type> = Vec::new();
        for it in &self.made {
            stack.extend(it.params.iter().map(|param| &param.ty));
            stack.push(&it.result);
        }
        stack.extend(self.consts.iter().map(|(_, ty, _)| ty));
        while let Some(ty) = stack.pop() {
            match ty {
                Type::Named(name) => {
                    if let Some(index) = Crossing::number(name)
                        && out.insert(index, ()).is_none()
                        && let Thing::Struct(data) = &self.cross.things[index]
                    {
                        stack.extend(data.fields.iter().map(|field| &field.ty));
                    }
                }
                Type::List(of) | Type::Set(of) | Type::Optional(of) | Type::Result(of) => {
                    stack.push(of)
                }
                Type::Map(key, value) => stack.extend([&**key, &**value]),
                Type::Tuple(all) => stack.extend(all),
                Type::Func(params, result) => {
                    stack.extend(params);
                    stack.push(result);
                }
                _ => {}
            }
        }
        out
    }

    /// What the next round should know.
    fn found_out(&mut self) -> Facts<'a> {
        let mut out = self.facts.clone();
        out.opaque.extend(self.cross.opaque.iter().copied());
        out.json.extend(self.cross.json.iter().copied());
        out.direct.extend(self.cross.direct.iter().copied());
        out.makers.extend(&self.makers);
        out.failed
            .extend(self.cross.failed.iter().map(|(id, why)| (id.clone(), *why)));
        for it in &self.made {
            // A class that only its own methods take, or those of its family, such as `setParent(parent: Evented)`, isn't
            // what others share.
            let family = it
                .owner
                .map(|owner| [vec![owner], self.cross.ancestors(owner)].concat())
                .unwrap_or_default();
            // Who can `fire(event: Event)` doesn't make a click and an error the same thing.
            let name = it.foreign.rsplit('.').next().unwrap_or("");
            if matches!(
                name,
                "fire" | "emit" | "trigger" | "dispatchEvent" | "dispatch"
            ) {
                continue;
            }
            if it.kind != Kind::Get {
                self.walk(&it.result, Way::Out, &mut |holds, way| {
                    if let Holds::Symbol(symbol) = holds
                        && way == Way::Out
                    {
                        out.made.insert(symbol);
                    }
                });
            }
            for param in it.params.iter().skip(usize::from(it.has_me)) {
                self.walk(&param.ty, Way::In, &mut |holds, way| {
                    if let Holds::Symbol(symbol) = holds
                        && way == Way::In
                        && !family.contains(&symbol)
                        && !it
                            .owner
                            .is_some_and(|owner| self.cross.ancestors(symbol).contains(&owner))
                    {
                        out.given.insert(symbol);
                    }
                });
            }
        }
        // The same object, but not the same struct.
        let used = self.used();
        let structs: Vec<usize> = used
            .keys()
            .copied()
            .filter(|i| matches!(self.cross.things[*i], Thing::Struct(_)))
            .collect();
        let mut both = Vec::new();
        for ([taken, given], index) in self.cross.pairs(&structs) {
            if out.apart.contains(&given) || self.equal(index.0, index.1, &mut Vec::new()) {
                continue;
            }
            // Options with all that somebody can say in them are worth more than a way to read them again.
            let fields = |index: usize| match &self.cross.things[index] {
                Thing::Struct(data) => data.fields.as_slice(),
                _ => &[],
            };
            let is_more = fields(index.0).iter().all(|it| it.can_leave_out)
                && fields(index.0).len() > fields(index.1).len();
            if is_more || self.cross.rich.contains(&index.0) {
                out.apart.insert(given);
            } else {
                both.extend([taken, given]);
            }
        }
        // What is around them can become one that says more too.
        if out.apart == self.facts.apart {
            out.both.extend(both);
        }
        if out != *self.facts {
            return out;
        }
        // Only now, since nothing else changes any more.
        let own = |name: &'static str| Holds::Own(name);
        let mut made: BTreeSet<Holds<'a>> =
            [own("Date"), own("Element"), own("Blob"), own("any")].into();
        let mut ways: Vec<Ways<'a>> = Vec::new();
        let mut needs: BTreeSet<Holds<'a>> = BTreeSet::new();
        let mut takes: BTreeSet<Holds<'a>> = BTreeSet::new();
        let mut gives: BTreeSet<Holds<'a>> = BTreeSet::new();
        for i in 0..self.made.len() {
            let (mut wants, mut has) = (Vec::new(), Vec::new());
            let it = &self.made[i];
            for param in &it.params {
                let is_needed = param.pass == Pass::In
                    && !matches!(param.ty, Type::Optional(_) | Type::List(_));
                self.walk(&param.ty, Way::In, &mut |holds, way| match way {
                    Way::In => {
                        takes.insert(holds);
                        if is_needed && matches!(param.ty, Type::Named(_)) {
                            wants.push(holds);
                        }
                    }
                    Way::Out => has.push(holds),
                });
            }
            self.walk(&it.result, Way::Out, &mut |holds, way| match way {
                Way::Out => has.push(holds),
                Way::In => _ = takes.insert(holds),
            });
            ways.push((wants, has));
        }
        // Constants are there from the beginning.
        for (_, ty, _) in &self.consts {
            let mut has = Vec::new();
            self.walk(ty, Way::Out, &mut |holds, _| has.push(holds));
            ways.push((Vec::new(), has));
        }
        let mut is_alive = vec![false; ways.len()];
        let mut root =
            |all: &mut Vec<Holds<'a>>| all.iter_mut().for_each(|it| *it = self.cross.root_of(*it));
        for (wants, has) in &mut ways {
            root(wants);
            root(has);
        }
        let takes: BTreeSet<Holds<'a>> =
            takes.into_iter().map(|it| self.cross.root_of(it)).collect();
        loop {
            let mut is_new = false;
            for (i, (wants, has)) in ways.iter().enumerate() {
                if !is_alive[i] && wants.iter().all(|it| made.contains(it)) {
                    is_alive[i] = true;
                    is_new = true;
                    made.extend(has);
                    gives.extend(has);
                }
            }
            if !is_new {
                break;
            }
        }
        let mut made_itself: BTreeSet<Holds<'a>> = BTreeSet::new();
        for (it, (_, has)) in self.made.iter().zip(&ways) {
            let me = it
                .owner
                .filter(|_| it.has_me)
                .map(|me| self.cross.root_of(Holds::Symbol(me)));
            if matches!(it.kind, Kind::New | Kind::Call) {
                made_itself.extend(has.iter().filter(|holds| Some(**holds) != me));
            }
        }
        out.parts.extend(gives.difference(&made_itself));
        needs.extend(takes.iter().copied());
        // `new Network(data: { nodes?: DataSet })` gives a `Network` once the field that needs a `DataSet` is gone. So
        // what no function has at all goes first.
        let is_had = |holds: &Holds<'a>| ways.iter().any(|(_, has)| has.contains(holds));
        let (later, first): (Vec<Holds<'a>>, Vec<Holds<'a>>) = (needs.difference(&made).copied())
            .filter(|holds| !out.unmade.contains(holds))
            .partition(is_had);
        let missing = if first.is_empty() { later } else { first };
        for holds in &missing {
            if let Holds::Symbol(symbol) = holds
                && !self.facts.through.contains_key(symbol)
            {
                let bases = self.cross.ancestors(*symbol).into_iter();
                let mut bases = bases.filter(|it| !self.cross.is_apart(*it));
                if let Some(base) = bases.find(|it| made.contains(&Holds::Symbol(*it))) {
                    out.through.insert(*symbol, base);
                    continue;
                }
            }
            match holds {
                Holds::Symbol(symbol) if let Some(other) = self.stand_in(*symbol, &ways) => {
                    out.stands.insert(*symbol, other);
                }
                _ => _ = out.unmade.insert(*holds),
            }
        }
        // Who gets a `Source` and knows that it is a `GeoJSONSource` has to be able to say so. What only sources have was
        // looked at before.
        for base in self.chosen.iter().filter(|_| missing.is_empty()) {
            for symbol in self.called.keys() {
                if symbol != base && self.cross.ancestors(*symbol).contains(base) {
                    out.through.entry(*symbol).or_insert(*base);
                }
            }
        }
        let has_use = |it: &&Holds<'a>| {
            takes.contains(it) || matches!(it, Holds::Own("Date" | "Blob" | "any"))
        };
        let useless: Vec<Holds<'a>> = gives.iter().filter(|it| !has_use(it)).copied().collect();
        out.useless.extend(useless);
        out
    }

    /// What most functions of the package make that has everything that `symbol` has to have.
    fn stand_in(&self, symbol: Symbol<'a>, ways: &[Ways<'a>]) -> Option<Symbol<'a>> {
        // Many things have events, and none of them is all the others.
        if self.cross.is_apart(symbol) {
            return None;
        }
        let wanted = self.types.object(&self.types.typical(symbol))?;
        let needed = || wanted.props.iter().filter(|prop| !prop.is_optional);
        needed().next()?;
        let mut counts: BTreeMap<Symbol<'a>, usize> = BTreeMap::new();
        for holds in ways.iter().flat_map(|(_, has)| has) {
            if let Holds::Symbol(other) = holds
                && *other != symbol
            {
                *counts.entry(*other).or_default() += 1;
            }
        }
        counts.retain(|other, _| {
            let object = self.types.object(&self.types.typical(*other));
            object.is_some_and(|object| needed().all(|prop| object.prop(&prop.name).is_some()))
        });
        let all: usize = counts.values().sum();
        counts
            .into_iter()
            .find(|(_, count)| 2 * count > all)
            .map(|(other, _)| other)
    }

    /// Whether two structs would be written the same.
    fn equal(&self, a: usize, b: usize, assumed: &mut Vec<(usize, usize)>) -> bool {
        if a == b || assumed.contains(&(a, b)) {
            return true;
        }
        let (Thing::Struct(x), Thing::Struct(y)) = (&self.cross.things[a], &self.cross.things[b])
        else {
            return false;
        };
        if x.name != y.name || x.fields.len() != y.fields.len() {
            return false;
        }
        assumed.push((a, b));
        x.fields.iter().zip(&y.fields).all(|(x, y)| {
            x.name == y.name
                && x.can_leave_out == y.can_leave_out
                && self.equal_types(&x.ty, &y.ty, assumed)
        })
    }

    fn equal_types(&self, a: &Type, b: &Type, assumed: &mut Vec<(usize, usize)>) -> bool {
        match (a, b) {
            (Type::Named(x), Type::Named(y)) => match (Crossing::number(x), Crossing::number(y)) {
                (Some(x), Some(y)) => self.equal(x, y, assumed),
                _ => false,
            },
            (Type::List(a), Type::List(b))
            | (Type::Optional(a), Type::Optional(b))
            | (Type::Set(a), Type::Set(b)) => self.equal_types(a, b, assumed),
            (Type::Map(a, x), Type::Map(b, y)) => {
                self.equal_types(a, b, assumed) && self.equal_types(x, y, assumed)
            }
            (Type::Tuple(a), Type::Tuple(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|(a, b)| self.equal_types(a, b, assumed))
            }
            _ => a == b,
        }
    }

    /// Gives everything its name.
    fn library(mut self) -> (Library, Vec<Problem>) {
        let wanted = &self.about.options.wanted;
        let mut library = Library::new(Origin::Js {
            package: self.about.name.to_owned(),
            version: self.about.version.clone(),
        });
        library.docs = match self.about.description.trim() {
            "" => format!("Declarations for the package `{}`.", self.about.name),
            text => {
                let text = text.trim_end_matches('.');
                format!("{text}.")
            }
        };
        let mut names = Names::new(self.about.name);
        let mut consts = Vec::new();
        for (name, ty, docs) in std::mem::take(&mut self.consts) {
            if names.keep(&name) {
                consts.push((name, ty, docs));
            } else {
                self.leave_out(name, NAME);
            }
        }
        let made = std::mem::take(&mut self.made);
        let functions: Vec<String> = made.iter().map(|it| names.function(&it.wish)).collect();
        // Types last, since they can have any name.
        self.made = made;
        self.consts.clone_from(&consts);
        let used: Vec<usize> = self.used().into_keys().collect();
        let mut kinds: Vec<Option<usize>> = vec![None; self.cross.things.len()];
        for (nth, i) in used.iter().enumerate() {
            let same = used[..nth].iter().find(|known| {
                match (&self.cross.things[**known], &self.cross.things[*i]) {
                    (Thing::Handle(a), Thing::Handle(b)) => {
                        let cross = |it: Holds<'a>| match it {
                            Holds::Symbol(symbol) => Holds::Symbol(self.facts_root(symbol)),
                            it => it,
                        };
                        cross(*a) == cross(*b)
                    }
                    (Thing::Struct(_), Thing::Struct(_)) => {
                        self.equal(**known, *i, &mut Vec::new())
                    }
                    _ => false,
                }
            });
            kinds[*i] = Some(same.map_or(*i, |same| kinds[*same].unwrap_or(*same)));
        }
        let mut called: HashMap<usize, String> = HashMap::new();
        let mut structs: HashSet<String> = HashSet::new();
        let mut shared: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        // The whole `Font` has the first right to the name, before `Partial<Font>`.
        let mut order: Vec<usize> = used.clone();
        order.sort_by_key(|i| match &self.cross.things[*i] {
            Thing::Struct(data) => (data.is_second, data.symbol.is_none()),
            _ => (false, false),
        });
        for i in &order {
            let Some(first) = kinds[*i] else { continue };
            if let Thing::Handle(Holds::Symbol(symbol)) = self.cross.things[*i] {
                let root = self.facts_root(symbol);
                if root != symbol {
                    shared.entry(first).or_default().push(self.name_of(symbol));
                }
            }
            if first != *i {
                continue;
            }
            let wish = match &self.cross.things[*i] {
                Thing::Handle(Holds::Own("any")) => "JsValue".to_owned(),
                Thing::Handle(Holds::Own(name)) => format!("Js{name}"),
                Thing::Handle(Holds::Symbol(symbol)) => self.name_of(self.facts_root(*symbol)),
                // `Uniform<Color>` next to `Uniform<number>`.
                Thing::Struct(data)
                    if data.origin.is_some()
                        && structs.contains(&data.name)
                        && names.is_free(&data.place) =>
                {
                    data.place.clone()
                }
                Thing::Struct(data) => {
                    structs.insert(data.name.clone());
                    data.name.clone()
                }
                Thing::Enum { name, .. } => name.clone(),
            };
            called.insert(*i, names.ty(&wish));
        }
        let rename = |ty: &Type| {
            renamed(ty, &|index| {
                kinds[index]
                    .and_then(|first| called.get(&first))
                    .cloned()
                    .unwrap_or_default()
            })
        };
        let mut types = Vec::new();
        for i in &used {
            let Some(name) = called.get(i) else { continue };
            match &self.cross.things[*i] {
                Thing::Enum { cases, docs, .. } => library.enums.push(Enum {
                    name: name.clone(),
                    cases: cases.clone(),
                    docs: Comment::new(docs).text(self.docs_mode()),
                }),
                Thing::Handle(holds) => {
                    let (foreign, docs) = match holds {
                        Holds::Own(name) => ((*name).to_owned(), own_docs(name).to_owned()),
                        Holds::Symbol(symbol) => {
                            let root = self.facts_root(*symbol);
                            let docs = self
                                .types
                                .world
                                .decls(root)
                                .first()
                                .map_or("", |decl| decl.docs);
                            let mut docs = Comment::new(docs).text(self.docs_mode());
                            if let Some(also) = shared.get(i) {
                                let mut also: Vec<String> =
                                    also.iter().map(|name| format!("`{name}`")).collect();
                                also.sort();
                                also.dedup();
                                let more = also.len().saturating_sub(8);
                                also.truncate(8);
                                let end = if more > 0 {
                                    format!(" and {more} more")
                                } else {
                                    String::new()
                                };
                                let says = format!(
                                    "What extends it is one too: {}{end}.",
                                    also.join(", ")
                                );
                                docs = if docs.is_empty() {
                                    says
                                } else {
                                    format!("{docs}\n\n{says}")
                                };
                            }
                            (self.name_of(root), docs)
                        }
                    };
                    let docs = if self.docs_mode() == Docs::None {
                        String::new()
                    } else {
                        docs
                    };
                    types.push(
                        ItemKind::Handle(Handle {
                            name: name.clone(),
                            foreign,
                            close: None,
                        })
                        .item()
                        .docs(docs),
                    );
                }
                Thing::Struct(data) => {
                    let mut fields = data.fields.clone();
                    fields
                        .iter_mut()
                        .for_each(|field| field.ty = rename(&field.ty));
                    let docs = Comment::new(data.docs).text(self.docs_mode());
                    types.push(
                        ItemKind::Struct(Struct {
                            name: name.clone(),
                            fields,
                        })
                        .item()
                        .docs(docs),
                    );
                }
            }
        }
        for i in &used {
            let Thing::Struct(Data {
                left_out,
                functions,
                name,
                ..
            }) = &self.cross.things[*i]
            else {
                continue;
            };
            let mut all = left_out.clone();
            if !self.lifted.contains(i) || functions.len() > LIFTED {
                all.extend(
                    functions
                        .iter()
                        .filter(|it| it.is_optional)
                        .map(|it| LeftOut {
                            name: format!("{name}.{}", it.name),
                            reason: super::cross::FUNCTION.into(),
                        }),
                );
            }
            for it in all {
                if !self.left_out.iter().any(|known| known.name == it.name) {
                    self.left_out.push(it);
                }
            }
        }
        let helpers = self.helpers(&used, &called, wanted, &mut names);
        let known: Vec<String> = (self.all.iter().cloned())
            .chain(helpers.iter().map(|it| it.kind.name().to_owned()))
            .collect();
        let consts: Vec<Item> = consts
            .into_iter()
            .map(|(name, ty, docs)| {
                ItemKind::Const(Const {
                    name,
                    ty: rename(&ty),
                })
                .item()
                .docs(docs)
            })
            .collect();
        let mut groups: Vec<(Option<String>, Vec<Item>)> = vec![
            (None, types),
            (None, helpers),
            (None, consts),
            (None, Vec::new()),
        ];
        for (it, name) in self.made.iter().zip(functions) {
            let foreign = match &it.export {
                Some(export) if *export == name => None,
                Some(export) => Some(format!("module{}", access(export))),
                None => Some(it.code.clone()),
            };
            let params = it.params.iter().map(|param| Param {
                ty: rename(&param.ty),
                ..param.clone()
            });
            let mut func = Func {
                name,
                foreign,
                params: params.collect(),
                result: rename(&it.result),
                effect: Effect::Acts {
                    needs: wanted.needs(&it.foreign),
                    is_async: it.is_async,
                },
            };
            if wanted.is_pure(&it.foreign) && !it.is_async {
                func.effect = Effect::Pure;
            }
            let has_big = func
                .params
                .iter()
                .map(|param| &param.ty)
                .chain([&func.result])
                .any(has_int64);
            let doubt = has_big.then(|| {
                Doubt::new(
                    "Do 64 bits hold every number?",
                    "The package has `bigint`, which has no limit. A larger one from it stops the program.",
                )
            });
            let item = ItemKind::Func(func)
                .item()
                .docs(it.docs.clone())
                .doubts(doubt);
            let class = it.class.clone();
            match groups.iter_mut().skip(3).find(|(title, _)| *title == class) {
                Some((_, items)) => items.push(item),
                None => groups.push((class, vec![item])),
            }
        }
        let count: usize = groups.iter().map(|(_, items)| items.len()).sum();
        library.groups = groups
            .into_iter()
            .map(|(title, items)| Group {
                title: title.map(|title| format!("`{title}`")),
                items,
            })
            .collect();
        super::held::hold(&mut library, &mut names);
        library.left_out = self
            .left_out
            .into_iter()
            .filter(|it| it.reason != UNMADE || !it.name.is_empty())
            .collect();
        let mut problems = wanted.unknown(known.iter().map(String::as_str));
        if self.types.world.is_full.get() {
            problems.push(Problem::new(format!(
                "`{}` has more files than this tool reads",
                self.about.name
            )));
        }
        if count > MANY && wanted.only.is_empty() {
            problems.push(
                Problem::new(format!("`{}` has {count} declarations", self.about.name))
                    .hint("Take what the program needs: `--only 'Map,Marker*,parse'`. The name of a class stands for everything in it."),
            );
        }
        (library, problems)
    }

    /// The same as [`Crossing::root`], for what it has seen already.
    fn facts_root(&self, symbol: Symbol<'a>) -> Symbol<'a> {
        self.cross.known_root(symbol)
    }

    /// How a program makes and reads what the browser has, where the package needs it.
    fn helpers(
        &self,
        used: &[usize],
        called: &HashMap<usize, String>,
        wanted: &crate::Wanted,
        names: &mut Names,
    ) -> Vec<Item> {
        let mut ways: BTreeMap<&'static str, (bool, bool)> = BTreeMap::new();
        for it in &self.made {
            let mut look = |holds: Holds<'a>, way: Way| {
                if let Holds::Own(name) = holds {
                    let known = ways.entry(name).or_default();
                    if way == Way::In {
                        known.0 = true
                    } else {
                        known.1 = true
                    }
                }
            };
            for param in &it.params {
                self.walk(&param.ty, Way::In, &mut look);
            }
            self.walk(&it.result, Way::Out, &mut look);
        }
        let mut out = Vec::new();
        for i in used {
            let Thing::Handle(Holds::Own(own)) = self.cross.things[*i] else {
                continue;
            };
            let Some(ty) = called.get(i).map(|name| Type::Named(name.clone())) else {
                continue;
            };
            let (is_in, is_out) = ways.get(own).copied().unwrap_or_default();
            let mut add = |name: &str,
                           params: Vec<(&str, Type)>,
                           result: Type,
                           code: &str,
                           is_async: bool| {
                let params = params.into_iter().map(|(name, ty)| Param {
                    name: name.into(),
                    ty,
                    pass: Pass::In,
                });
                let func = Func {
                    name: names.function(name),
                    foreign: Some(code.into()),
                    params: params.collect(),
                    result,
                    effect: if wanted.is_pure(name) && !is_async {
                        Effect::Pure
                    } else {
                        Effect::Acts {
                            needs: Vec::new(),
                            is_async,
                        }
                    },
                };
                out.push(ItemKind::Func(func).item());
            };
            match own {
                "Date" => {
                    if is_in {
                        add(
                            "js_date",
                            vec![("ms", Type::Float)],
                            ty.clone(),
                            "(ms) => new Date(ms)",
                            false,
                        );
                    }
                    if is_out {
                        add(
                            "js_date_ms",
                            vec![("date", ty)],
                            Type::Float,
                            "(date) => date.getTime()",
                            false,
                        );
                    }
                }
                "any" => {
                    if is_in {
                        add(
                            "js_value",
                            vec![("json", Type::String)],
                            ty.clone(),
                            "(json) => JSON.parse(json)",
                            false,
                        );
                    }
                    if is_out {
                        add(
                            "js_json",
                            vec![("value", ty)],
                            Type::String.optional(),
                            "(value) => JSON.stringify(value)",
                            false,
                        );
                    }
                }
                "Element" if is_in => {
                    add(
                        "js_element",
                        vec![("id", Type::String)],
                        ty.optional(),
                        "(id) => document.getElementById(id)",
                        false,
                    );
                }
                "Blob" => {
                    if is_in {
                        let params = vec![("data", Type::Bytes), ("type", Type::String)];
                        add(
                            "js_blob",
                            params,
                            ty.clone(),
                            "(data, type) => new Blob([data], { type })",
                            false,
                        );
                    }
                    if is_out {
                        let code = "(blob) => blob.arrayBuffer().then((it) => new Uint8Array(it))";
                        add(
                            "js_blob_bytes",
                            vec![("blob", ty)],
                            Type::Result(Box::new(Type::Bytes)),
                            code,
                            true,
                        );
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// Lets the parameters be left out that a shorter form of the same function doesn't have, if that is one and maybe some
/// that nobody needs anyway.
fn merge(it: &mut Candidate, params: &[Param], args: &[String], result: Option<&Type>) {
    fn bare(ty: &Type) -> &Type {
        match ty {
            Type::Optional(ty) => ty,
            ty => ty,
        }
    }
    let is_optional = |it: &Param| matches!(it.ty, Type::Optional(_));
    let count = params.len();
    let is_same = |(a, b): (&Param, &Param)| a.name == b.name && bare(&a.ty) == bare(&b.ty);
    if count >= it.params.len()
        || result != it.result.as_ref()
        || it.args.len() != it.params.len()
        || !it.args.starts_with(args)
        || !it.params.iter().zip(params).all(is_same)
        || it.params[count..]
            .iter()
            .filter(|it| !is_optional(it))
            .count()
            != 1
        || (it.params[count..].iter())
            .zip(&it.args[count..])
            .any(|(param, arg)| param.name != *arg)
    {
        return;
    }
    for (i, param) in it.params.iter_mut().enumerate() {
        if params.get(i).is_none_or(is_optional) && !is_optional(param) {
            param.ty = Type::Optional(Box::new(param.ty.clone()));
        }
    }
    for param in it.params.iter_mut().rev() {
        if !is_optional(param) {
            break;
        }
        param.pass = Pass::Optional;
    }
}

/// Whether a function gives what it was given to a function that it was given too, as far as its generics say it.
fn works_now(sig: &Sig<'_>) -> bool {
    let is_data = |name: &str, ty: &Ty<'_>| !matches!(ty, Ty::Func(_)) && mentions(ty, name);
    let is_taken = |name: &str, ty: &Ty<'_>| {
        let Ty::Func(sig) = ty else { return false };
        let mut params = sig.params.iter().filter_map(|it| it.ty.as_ref());
        params.any(|ty| mentions(ty, name))
    };
    let some =
        |is: &dyn Fn(&Ty<'_>) -> bool| sig.params.iter().filter_map(|it| it.ty.as_ref()).any(is);
    let mut generics = sig.generics.iter().map(|it| it.name);
    generics.any(|name| some(&|ty| is_data(name, ty)) && some(&|ty| is_taken(name, ty)))
}

/// Whether a name stands in a type, where one mostly writes it.
fn mentions(ty: &Ty<'_>, name: &str) -> bool {
    let any = |all: &[Ty<'_>]| all.iter().any(|ty| mentions(ty, name));
    match ty {
        Ty::Name(path, args) => path.rest.is_empty() && path.first == name || any(args),
        Ty::Array(of) | Ty::Readonly(of) => mentions(of, name),
        Ty::Union(all) | Ty::Intersection(all) => any(all),
        Ty::Tuple(parts) => parts.iter().any(|it| mentions(&it.ty, name)),
        _ => false,
    }
}

/// Whether something is a function that gives a result.
fn gives(ty: &Type) -> bool {
    match ty {
        Type::Optional(of) => gives(of),
        Type::Func(_, result) => **result != Type::Void,
        _ => false,
    }
}

fn own_docs(name: &str) -> &'static str {
    match name {
        "any" => {
            "Any value of JavaScript but `null`. `js_value` and `js_json` make one of JSON, and JSON of one."
        }
        "Date" => "JavaScript's `Date`: a moment, in milliseconds since 1970.",
        "Element" => "An element of the page.",
        "Blob" => "Bytes with a type, such as a file.",
        "Event" => "An event of the browser.",
        _ => "",
    }
}

fn has_int64(ty: &Type) -> bool {
    match ty {
        Type::Int(Int::Int64) => true,
        Type::List(of) | Type::Set(of) | Type::Optional(of) | Type::Result(of) => has_int64(of),
        Type::Map(key, value) => has_int64(key) || has_int64(value),
        Type::Tuple(all) => all.iter().any(has_int64),
        Type::Func(params, result) => params.iter().any(has_int64) || has_int64(result),
        _ => false,
    }
}

/// A type with names instead of numbers.
fn renamed(ty: &Type, name: &dyn Fn(usize) -> String) -> Type {
    let inner = |ty: &Type| Box::new(renamed(ty, name));
    match ty {
        Type::Named(it) => Type::Named(Crossing::number(it).map_or_else(|| it.clone(), name)),
        Type::List(of) => Type::List(inner(of)),
        Type::Set(of) => Type::Set(inner(of)),
        Type::Optional(of) => Type::Optional(inner(of)),
        Type::Result(of) => Type::Result(inner(of)),
        Type::Map(key, value) => Type::Map(inner(key), inner(value)),
        Type::Tuple(all) => Type::Tuple(all.iter().map(|ty| renamed(ty, name)).collect()),
        Type::Func(params, result) => Type::Func(
            params.iter().map(|ty| renamed(ty, name)).collect(),
            inner(result),
        ),
        _ => ty.clone(),
    }
}

/// The name for something that isn't an export itself: `util_format_date` for `util.formatDate`.
fn inner_name(name: &str) -> String {
    name.split('.')
        .map(|part| snake(&names_of(part)))
        .collect::<Vec<_>>()
        .join("_")
}

/// A foreign name with only letters, digits and `_`: `util_format` for `util.format`.
fn names_of(name: &str) -> String {
    let word: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    let word = word
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if word.is_empty() {
        "value".into()
    } else {
        word
    }
}

/// The name for types that only this function has.
fn hint_of(target: &Target<'_>) -> String {
    match target.kind {
        Kind::New => upper_camel(&names_of(&target.foreign)),
        _ => upper_camel(&target.wish),
    }
}

fn param_name(foreign: &str, me: Option<&(String, Type)>) -> String {
    let mut names = Params::default();
    if let Some((me, _)) = me {
        names.name(me);
    }
    let name = names.name(foreign);
    if is_js_word(&name) {
        names.name(&format!("{name}_"))
    } else {
        name
    }
}

/// Forms that say nothing themselves get what is said about all of them.
fn with_docs<'a>(forms: &[Form<'a>], docs: &'a str) -> Vec<Form<'a>> {
    forms
        .iter()
        .map(|form| Form {
            docs: if form.docs.is_empty() {
                docs
            } else {
                form.docs
            },
            ..form.clone()
        })
        .collect()
}
