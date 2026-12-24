//! What a package looks like in Mosaic. The README has the rules, with their reasons.
//!
//! Some decisions depend on the whole package: whether something is ever made, whether a class is taken as one that it
//! extends, whether an object goes both ways. So everything is decided in rounds, each of which knows what the ones
//! before have found out, until there is nothing new.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use super::comment::Comment;
use super::cross::{
    At, Crossing, DEPRECATED, Data, ELSEWHERE, Facts, Holds, MIXED, NAME, Thing, UNMADE, USELESS,
    Way, Why, access, body, is_js_word, put, quoted,
};
use super::tree::{DeclKind, Sig, Ty};
use super::types::{Env, Form, Head, Object, Prop, Seen, T, Types, What};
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

const LISTENER: Why =
    "takes a listener away by its function, which is another one for JavaScript each time";

/// How many rounds there can be. Real packages need up to 7.
const ROUNDS: usize = 16;

/// How many functions of an object become parameters of their own.
const LIFTED: usize = 8;

/// How many events of a class get a function each.
const EVENTS: usize = 60;

/// From how many declarations on somebody should be told how to get less.
const MANY: usize = 250;

/// What is known about a package besides its declarations.
pub(super) struct About<'o> {
    pub name: &'o str,
    pub version: Option<String>,
    pub description: String,
    /// Whether its code has `import` and `export`, and the text of the code.
    pub code: Option<(bool, String)>,
    pub options: &'o JsOptions,
}

/// Makes the library.
pub(super) fn library(
    types: &Types<'_, '_>,
    scope: Scope,
    about: &About<'_>,
) -> (Library, Vec<Problem>) {
    let mut facts = Facts::default();
    for round in 1.. {
        let mut decide = Decide::new(types, &facts, about);
        decide.package(scope);
        let next = decide.found_out();
        if next == facts || round == ROUNDS {
            return decide.library();
        }
        facts = next;
    }
    unreachable!("the last round returns")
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
struct Made {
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

/// Something to call.
#[derive(Clone)]
struct Target<'n> {
    wish: String,
    foreign: String,
    kind: Kind,
    /// `module.parse`, or `map.setZoom`.
    callee: String,
    export: Option<String>,
    /// The object that it is called on: its name and its type.
    me: Option<(String, Type)>,
    class: Option<&'n str>,
    /// An argument that is always the same, such as the name of an event.
    first: Option<String>,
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
    made: Vec<Made>,
    consts: Vec<(String, Type, String)>,
    left_out: Vec<LeftOut>,
    /// What was there already under another name.
    done: HashSet<Entity<'a>>,
    queue: VecDeque<Symbol<'a>>,
    queued: HashSet<Symbol<'a>>,
    /// The names that others know classes by.
    called: HashMap<Symbol<'a>, String>,
    lifted: HashSet<usize>,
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
    fn new(types: &'o Types<'a, 'w>, facts: &'o Facts<'a>, about: &'o About<'o>) -> Self {
        Self {
            cross: Crossing::new(types, facts, about.options.wanted.docs),
            types,
            facts,
            about,
            made: Vec::new(),
            consts: Vec::new(),
            left_out: Vec::new(),
            done: HashSet::new(),
            queue: VecDeque::new(),
            queued: HashSet::new(),
            called: HashMap::new(),
            lifted: HashSet::new(),
            all: Vec::new(),
        }
    }

    const fn docs_mode(&self) -> Docs {
        self.about.options.wanted.docs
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
        let has_modules = self
            .about
            .code
            .as_ref()
            .is_none_or(|(is_module, _)| *is_module);
        let root = if is_whole && !has_modules {
            "module.default"
        } else {
            "module"
        };
        for it in &exports {
            if let Entity::Symbol(symbol) = it.entity {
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
        // The same thing under its own name comes before the default export, and namespaces with everything come last.
        let rank = |it: &Export<'a>| match (&*it.name, it.entity) {
            ("=", _) => 0,
            (_, Entity::Module(_)) => 3,
            ("default", _) => 2,
            _ => 1,
        };
        let mut sorted: Vec<&Export<'a>> = exports.iter().filter(|it| !it.is_type).collect();
        sorted.sort_by_key(|it| rank(it));
        self.done.insert(Entity::Module(scope));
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
                    let callee = format!("{root}{}", access(name));
                    let found = Found {
                        name,
                        callee: &callee,
                        export: (root == "module").then_some(name),
                        depth: 0,
                        is_main: false,
                    };
                    self.export(found, it.entity);
                }
            }
        }
        while let Some(symbol) = self.queue.pop_front() {
            self.types.refuel();
            self.members(symbol);
        }
    }

    /// What the default export is in code. Older packages say `exports.default = …`, which some tools take off and others
    /// don't.
    fn default_access(&self) -> String {
        let is_old = self.about.code.as_ref().is_some_and(|(is_module, text)| {
            !is_module
                && text.contains("__esModule")
                && (text.contains("exports.default") || text.contains("exports[\"default\"]"))
        });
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
            return;
        }
        let symbol = match entity {
            Entity::Symbol(symbol) => symbol,
            Entity::Module(scope) => return self.inner(name, callee, scope, depth),
            Entity::Elsewhere(_) => return self.leave_out(name, ELSEWHERE),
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
            // Its values are numbers or texts, which the program writes itself.
        } else {
            let seen = self.types.value(entity, &[], &Env::new(symbol.scope));
            self.value(it, &seen, docs);
        }
        if let Some(inner) = self.types.world.space(symbol) {
            self.inner(if is_main { "" } else { name }, callee, inner, depth);
        }
    }

    /// What is in a namespace, or in all of a module: `export * as name`.
    fn inner(&mut self, name: &str, callee: &str, scope: Scope, depth: usize) {
        for it in self.types.world.exports(scope) {
            if it.is_type || matches!(&*it.name, "=" | "default") {
                continue;
            }
            if let Entity::Symbol(symbol) = it.entity {
                self.called
                    .entry(symbol)
                    .or_insert_with(|| it.name.clone().into_owned());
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
            self.export(found, it.entity);
        }
    }

    /// A value: a function, a constant, an object with functions, or something to hold.
    fn value(&mut self, it: Found<'_>, seen: &Seen<'a>, docs: &'a str) {
        let Found {
            name,
            callee,
            export,
            depth,
            is_main,
        } = it;
        let object = match seen.head {
            Head::Object(_) | Head::Named(..) => self.types.object(seen),
            Head::Value(symbol) => return self.class(symbol, callee),
            _ => None,
        };
        let target = |kind: Kind| Target {
            wish: names_of(name),
            foreign: name.to_owned(),
            kind,
            callee: callee.to_owned(),
            export: export.map(str::to_owned),
            me: None,
            class: None,
            first: None,
        };
        if let Some(object) = &object {
            if !object.news.is_empty() {
                let wish = names_of(&format!("new_{}", snake(&names_of(name))));
                let forms = with_docs(&object.news, docs);
                self.function(
                    &Target {
                        wish,
                        ..target(Kind::New)
                    },
                    &forms,
                );
            } else if !object.calls.is_empty() {
                self.function(&target(Kind::Call), &with_docs(&object.calls, docs));
            }
            let is_called = !object.news.is_empty() || !object.calls.is_empty();
            let is_taken = match seen.head {
                Head::Named(symbol, _) => self.facts.given.contains(&symbol),
                _ => false,
            };
            let has_methods = object.props.iter().any(|prop| self.cross.is_function(prop));
            if is_called || has_methods && !is_taken {
                self.called_on(if is_main { "" } else { name }, callee, object, depth);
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
        match self.cross.cross(seen, At::top(Way::Out, name)) {
            Err(why) => self.leave_out(name, why),
            Ok(it) => {
                let is_const = it.how.is_none()
                    && export == Some(name)
                    && names::is_usable(name)
                    && it.says.is_none();
                let is_known = self.is_allowed(&it.ty, Place::Const);
                if is_const && is_known {
                    self.accept(&it.ty);
                    self.consts
                        .push((name.to_owned(), it.ty, comment.text(self.docs_mode())));
                    return;
                }
                let target = target(Kind::Get);
                let candidate = Candidate {
                    how: it.how,
                    result: Some(it.ty),
                    docs: comment.text(self.docs_mode()),
                    ..Candidate::default()
                };
                self.push(&target, candidate);
            }
        }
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
                    | "name"
                    | "length"
                    | "apply"
                    | "bind"
                    | "toString"
                    | "arguments"
                    | "caller"
            );
            if prop.name.starts_with('_') || comment.is_hidden() || is_everywhere {
                continue;
            }
            let full = if name.is_empty() {
                prop.name.clone().into_owned()
            } else {
                format!("{name}.{}", prop.name)
            };
            let callee = format!("{callee}{}", access(&prop.name));
            let target = Target {
                wish: names_of(&full),
                foreign: full.clone(),
                kind: Kind::Call,
                callee: callee.clone(),
                export: None,
                me: None,
                class: None,
                first: None,
            };
            match &prop.what {
                What::Method(forms) => self.function(&target, forms),
                What::Value(ty) => {
                    let seen = self.types.see(ty);
                    if matches!(seen.head, Head::Value(symbol) if self.done.contains(&Entity::Symbol(symbol)))
                    {
                        continue;
                    }
                    if prop.is_optional && self.cross.is_function(prop) {
                        continue;
                    }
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
        if !it.is_abstract && !news.is_empty() {
            let target = Target {
                wish: format!("new_{prefix}"),
                foreign: name.clone(),
                kind: Kind::New,
                callee: callee.to_owned(),
                export: None,
                me: None,
                class: Some(&name),
                first: None,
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
        let seen: Seen<'a> = Head::Named(symbol, Vec::new()).into();
        let Some(object) = self.types.object(&seen) else {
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
        if !object.calls.is_empty() {
            let target = Target {
                wish: format!("{prefix}_call"),
                foreign: name.clone(),
                kind: Kind::Call,
                callee: label.clone(),
                export: None,
                me: Some(me.clone()),
                class: Some(&name),
                first: None,
            };
            self.function(&target, &object.calls);
        }
        for prop in &object.props {
            if !inherited.contains(&prop.name) {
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
            callee: format!("{owner}{}", access(&prop.name)),
            export: None,
            me: me.cloned(),
            class: Some(class),
            first: None,
        };
        let forms = match &prop.what {
            What::Method(forms) => Some(forms.clone()),
            What::Value(ty) if self.cross.is_function(prop) && !prop.is_optional => {
                let seen = self.types.see(ty);
                self.types
                    .object(&seen)
                    .map(|object| with_docs(&object.calls, prop.docs))
            }
            What::Value(_) => None,
        };
        if let Some(forms) = forms {
            if !self.events(&target, &prop.name, &forms, prefix) {
                self.function(&target, &forms);
            }
            return;
        }
        if !self.wants(&full, Some(class)) {
            return;
        }
        if comment.is_deprecated() {
            return self.leave_out(&full, DEPRECATED);
        }
        let docs = comment.text(self.docs_mode());
        let seen = self.types.prop_type(prop);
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
        let out = self.cross.cross(&seen, At::top(Way::Out, &hint));
        let mut why = None;
        match out {
            Ok(it) => {
                let mut target = target.clone();
                target.kind = Kind::Get;
                let candidate = Candidate {
                    how: it.how,
                    // It could be nothing.
                    result: Some(if self.is_any(&it.ty) {
                        it.ty.optional()
                    } else {
                        it.ty
                    }),
                    docs: docs.clone(),
                    ..Candidate::default()
                };
                self.push(&target, candidate);
            }
            Err(it) => why = Some(it),
        }
        let setter = format!("set{}", upper_camel(&prop.name));
        if !prop.is_readonly
            && object.prop(&setter).is_none()
            && !matches!(self.types.see(&T::from(seen.clone())).head, Head::Any)
        {
            match self.cross.cross(&seen, At::top(Way::In, &hint)) {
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
                    if why == Some(crate::js::cross::FUNCTION) {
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

    fn is_any(&self, ty: &Type) -> bool {
        matches!(ty, Type::Named(name) if matches!(Crossing::number(name).map(|n| &self.cross.things[n]), Some(Thing::Handle(Holds::Own("any")))))
    }

    /// `on("click", listener)`: a function for each event, because each gives something else. `false` if it isn't that.
    fn events(
        &mut self,
        target: &Target<'_>,
        name: &str,
        forms: &[Form<'a>],
        prefix: &str,
    ) -> bool {
        let verb = match name {
            "on" | "addListener" | "addEventListener" => "on",
            "once" => "once",
            "off" | "un" | "removeListener" | "removeEventListener" => {
                if self.wants(&target.foreign, target.class) {
                    self.leave_out(&target.foreign, LISTENER);
                }
                return true;
            }
            _ => return false,
        };
        let mut found: Vec<(Cow<'a, str>, Form<'a>)> = Vec::new();
        for form in forms {
            let [event, listener, ..] = form.sig.params.as_slice() else {
                continue;
            };
            let (Some(event), Some(listener)) = (&event.ty, &listener.ty) else {
                continue;
            };
            let seen = self.types.see(&form.ty(event));
            let names = match &seen.head {
                Head::IsText(text) => vec![(text.clone(), None)],
                Head::Generic(generic, env) => {
                    let limit = self
                        .types
                        .default_of(generic, env)
                        .map(|ty| self.types.see(&ty));
                    let texts = limit
                        .map(|limit| self.types.parts(&limit))
                        .unwrap_or_default();
                    let texts = texts.into_iter().filter_map(|part| match part.head {
                        Head::IsText(text) => Some((text, Some(generic.name))),
                        _ => None,
                    });
                    texts.collect()
                }
                _ => Vec::new(),
            };
            for (event, generic) in names {
                let form = match generic {
                    Some(generic) => form.with(generic, Head::IsText(event.clone()).into()),
                    None => form.clone(),
                };
                let seen = self.types.see(&form.ty(listener));
                if self.types.is_function(&seen) && !found.iter().any(|(known, _)| *known == event)
                {
                    found.push((event, form));
                }
            }
        }
        if found.len() < 2 || found.len() > EVENTS {
            return false;
        }
        for (event, form) in found {
            let event_name = names_of(&event);
            let target = Target {
                wish: format!("{prefix}_{verb}_{}", snake(&event_name)),
                foreign: target.foreign.clone(),
                first: Some(quoted(&event)),
                ..target.clone()
            };
            self.function(&target, &[form]);
        }
        true
    }

    /// The forms of one function, of which mostly one is taken.
    fn function(&mut self, target: &Target<'_>, forms: &[Form<'a>]) {
        if !self.wants(&target.foreign, target.class) {
            return;
        }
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
        // `x()` gives something, and `x(value)` changes it.
        let is_read = |form: &Form<'a>| form.sig.params.is_empty() && form.sig.result.is_some();
        let is_write = |form: &Form<'a>| {
            form.sig
                .params
                .first()
                .is_some_and(|param| !param.is_optional && !param.is_rest)
        };
        let is_pair = target.me.is_some()
            && target.kind == Kind::Call
            && usable.iter().any(|i| is_read(&forms[*i]))
            && usable.iter().any(|i| is_write(&forms[*i]));
        if is_pair {
            let (read, write): (Vec<usize>, Vec<usize>) =
                usable.iter().partition(|i| is_read(&forms[**i]));
            let set = Target {
                wish: match target
                    .wish
                    .strip_prefix(&format!("{}_", target.me.as_ref().map_or("", |(me, _)| me)))
                {
                    Some(rest) => {
                        format!("{}_set_{rest}", target.me.as_ref().map_or("", |(me, _)| me))
                    }
                    None => format!("set_{}", target.wish),
                },
                ..target.clone()
            };
            self.best(target, forms, &comments, &read, &shown);
            self.best(&set, forms, &comments, &write, &format!("{shown}(…)"));
            return;
        }
        self.best(target, forms, &comments, &usable, &shown);
    }

    /// Takes the form that a person would take.
    fn best(
        &mut self,
        target: &Target<'_>,
        forms: &[Form<'a>],
        comments: &[Comment],
        usable: &[usize],
        shown: &str,
    ) {
        let mut best: Option<Candidate> = None;
        let mut why = None;
        for (nth, i) in usable.iter().enumerate().take(24) {
            match self.candidate(target, &forms[*i], &comments[*i], shown) {
                Ok(mut it) => {
                    it.score -= i32::try_from(nth).unwrap_or(0);
                    if best.as_ref().is_none_or(|best| it.score > best.score) {
                        best = Some(it);
                    }
                }
                Err(it) => _ = why.get_or_insert(it),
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
        target: &Target<'_>,
        form: &Form<'a>,
        comment: &Comment,
        shown: &str,
    ) -> Result<Candidate, Why> {
        let mut out = Candidate {
            is_plain: true,
            docs: comment.text(self.docs_mode()),
            ..Candidate::default()
        };
        let mut labels = Params::default();
        if let Some((me, _)) = &target.me {
            labels.name(me);
        }
        let hint = hint_of(target);
        // Everything after the last one that has to be given can be left out.
        let params: Vec<super::types::TuplePart<'a>> = self.params(form);
        let needed = params.iter().rposition(|param| {
            !param.is_optional && !param.is_rest && !self.can_be_none(&param.ty)
        });
        let mut lifts: Vec<(usize, Param, String, String)> = Vec::new();
        for (i, param) in params.iter().enumerate() {
            if let (0, Some(first)) = (i, &target.first) {
                out.args.push(first.clone());
                out.is_plain = false;
                continue;
            }
            let seen = self.types.see(&param.ty);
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
            let inner = if is_simple {
                label.clone()
            } else {
                format!("{hint}{}", upper_camel(&label))
            };
            let crossed = self.cross.cross(&seen, At::top(Way::In, &inner));
            let is_optional = param.is_optional
                || param.is_rest
                || matches!(&crossed, Ok(it) if matches!(it.ty, Type::Optional(_)));
            let crossed = match crossed {
                Ok(it) if param.is_rest && self.is_any_list(&it.ty) => {
                    // `...args: any[]` says nothing.
                    drop(it);
                    Err(crate::js::cross::ANY)
                }
                other => other,
            };
            let crossed = match crossed {
                Ok(it) => it,
                Err(why) if is_optional || self.can_be_none(&param.ty) => {
                    out.args.push("undefined".into());
                    out.is_plain = false;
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
                out.args.push(if param.is_optional {
                    "undefined".into()
                } else {
                    only.clone()
                });
                out.is_plain = false;
                continue;
            }
            out.score += if is_optional { 1 } else { 2 };
            out.score -= if self.is_any(&crossed.ty) { 6 } else { 0 };
            let name = labels.name(&label);
            let code = if is_js_word(&name) {
                labels.name(&format!("{name}_"))
            } else {
                name
            };
            if let Some(says) = &crossed.says {
                out.says.push(says.replace('$', &code));
            }
            let mut arg = crossed
                .how
                .as_ref()
                .map_or_else(|| code.clone(), |how| put(how, &code));
            let mut ty = crossed.ty.clone();
            // The functions of an object become parameters.
            if let Some(index) = self.struct_of(&ty) {
                let Thing::Struct(data) = &self.cross.things[index] else {
                    continue;
                };
                let count = data.functions.len();
                let functions = data.functions.clone();
                let is_empty = data.fields.is_empty();
                if count > 0 && (count <= LIFTED || functions.iter().any(|it| !it.is_optional)) {
                    out.lifted.push(index);
                    let mut parts = String::new();
                    for lifted in functions
                        .iter()
                        .filter(|it| count <= LIFTED || !it.is_optional)
                    {
                        let name = labels.name(&lifted.name);
                        let name = if is_js_word(&name) {
                            labels.name(&format!("{name}_"))
                        } else {
                            name
                        };
                        let value = lifted
                            .crossed
                            .how
                            .as_ref()
                            .map_or_else(|| name.clone(), |how| put(how, &name));
                        let field = super::cross::field_name(&lifted.name);
                        parts += ", ";
                        parts += &if lifted.is_optional {
                            format!("...({name} && {{ {field}: {value} }})")
                        } else if field == value {
                            field
                        } else {
                            format!("{field}: {value}")
                        };
                        let param = Param {
                            ty: if lifted.is_optional {
                                lifted.crossed.ty.clone().optional()
                            } else {
                                lifted.crossed.ty.clone()
                            },
                            pass: if lifted.is_optional {
                                Pass::Optional
                            } else {
                                Pass::In
                            },
                            name,
                        };
                        lifts.push((
                            if lifted.is_optional {
                                usize::MAX
                            } else {
                                out.params.len() + 1
                            },
                            param,
                            String::new(),
                            String::new(),
                        ));
                    }
                    let before = if is_empty {
                        String::new()
                    } else {
                        format!("...{code}")
                    };
                    let inside = match arg.strip_prefix("{ ").and_then(|it| it.strip_suffix(" }")) {
                        Some(inside) => inside.to_owned(),
                        None => before,
                    };
                    arg = format!(
                        "{{ {} }}",
                        format!("{inside}{parts}").trim_start_matches(", ")
                    );
                    out.is_plain = false;
                    if is_empty {
                        out.args.push(arg);
                        continue;
                    }
                }
            }
            let can_skip = needed.is_none_or(|needed| i > needed);
            let pass = if is_optional && can_skip {
                Pass::Optional
            } else {
                Pass::In
            };
            if param.is_rest {
                arg = format!("...{arg}");
                out.is_plain = false;
            } else if is_optional {
                ty = ty.optional();
            }
            if arg != code {
                out.is_plain = false;
                if param.is_optional && arg.contains("$ ") {
                    arg = code.clone();
                }
            }
            if param.is_optional
                && let Some(how) = &crossed.how
                && !matches!(crossed.ty, Type::Optional(_))
                && !arg.starts_with('{')
            {
                arg = put(&format!("$ && {how}"), &code);
            }
            out.args.push(arg);
            out.params.push(Param {
                name: code,
                ty,
                pass: if param.is_rest { Pass::In } else { pass },
            });
        }
        while out.args.last().is_some_and(|arg| arg == "undefined") {
            out.args.pop();
        }
        // What has to be given stands before what can be left out.
        for (at, param, ..) in lifts {
            let end = out
                .params
                .iter()
                .position(|it| it.pass == Pass::Optional)
                .unwrap_or(out.params.len());
            let at = if param.pass == Pass::Optional {
                out.params.len()
            } else {
                at.min(end)
            };
            out.params.insert(at, param);
        }
        self.result(target, form, comment, &mut out)?;
        if out.is_plain && out.args.len() != out.params.len() {
            out.is_plain = false;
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

    /// The parameters of a form, where `...args: [a: A, b: B]` is two.
    fn params(&self, form: &Form<'a>) -> Vec<super::types::TuplePart<'a>> {
        let mut out = Vec::new();
        for param in &form.sig.params {
            let ty = param.ty.as_ref().map_or(Head::Any.into(), |ty| form.ty(ty));
            if param.is_rest
                && let Head::Tuple(parts) = self.types.see(&ty).head
            {
                out.extend(parts.into_iter().map(|part| super::types::TuplePart {
                    // The rest of a tuple is written `...B[]` already.
                    name: if part.name.is_empty() {
                        param.name
                    } else {
                        part.name
                    },
                    ..part
                }));
                continue;
            }
            out.push(super::types::TuplePart {
                name: param.name,
                ty,
                is_optional: param.is_optional,
                is_rest: param.is_rest,
            });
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

    fn is_any_list(&self, ty: &Type) -> bool {
        matches!(ty, Type::List(of) if self.is_any(of))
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
        target: &Target<'_>,
        form: &Form<'a>,
        comment: &Comment,
        out: &mut Candidate,
    ) -> Result<(), Why> {
        let can_fail = comment.can_throw() && target.me.is_none()
            || matches!(form.sig.result, Some(Ty::Is(_, _, true)));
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
                let mut seen = self.types.see(&form.ty(ty));
                let is_later =
                    |it: &Seen<'a>| matches!(it.head, Head::Own("Promise" | "PromiseLike", _));
                if self.types.parts(&seen).iter().any(is_later) {
                    out.is_async = true;
                    out.score -= 5;
                    seen = self.types.awaited(&seen.into());
                }
                match seen.head {
                    Head::Void | Head::Undefined | Head::Never => Type::Void,
                    _ => match self.cross.cross(&seen, At::top(Way::Out, &hint)) {
                        Ok(it) => {
                            out.how = it.how;
                            // Of `any`, nobody knows whether it is there.
                            if self.is_any(&it.ty) {
                                it.ty.optional()
                            } else {
                                it.ty
                            }
                        }
                        // Something that nothing takes. What the function does may still be useful.
                        Err(USELESS)
                            if target.kind == Kind::Call
                                && target
                                    .wish
                                    .split('_')
                                    .all(|it| !matches!(it, "get" | "create" | "is")) =>
                        {
                            out.drops = true;
                            out.score -= 4;
                            Type::Void
                        }
                        Err(why) => return Err(why),
                    },
                }
            }
        };
        out.score += if ty == Type::Void { 0 } else { 2 };
        out.score -= if matches!(&ty, Type::Optional(of) if self.is_any(of)) {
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
        rules::crosses(crate::model::Lang::Js, ty, place, &|name| {
            Some(match &self.cross.things[Crossing::number(name)?] {
                Thing::Handle(_) => Named::Handle,
                Thing::Struct(_) => Named::Struct,
                Thing::Enum { .. } => Named::Enum,
            })
        })
    }

    /// Takes a function in.
    fn push(&mut self, target: &Target<'_>, it: Candidate) {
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
            class: target.class.map(str::to_owned),
            has_me: target.me.is_some(),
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
        out.failed.extend(self.cross.failed.iter().cloned());
        let mut taken: Vec<Holds<'a>> = Vec::new();
        for it in &self.made {
            for param in it.params.iter().skip(usize::from(it.has_me)) {
                self.walk(&param.ty, Way::In, &mut |holds, way| {
                    if way == Way::In {
                        taken.push(holds);
                    }
                });
            }
        }
        for holds in &taken {
            if let Holds::Symbol(symbol) = holds {
                out.given.insert(*symbol);
            }
        }
        // The same object, but not the same struct.
        let used = self.used();
        let structs: Vec<usize> = used
            .keys()
            .copied()
            .filter(|i| matches!(self.cross.things[*i], Thing::Struct(_)))
            .collect();
        for (key, index) in self.cross.pairs(&structs) {
            if !self.equal(index.0, index.1, &mut Vec::new()) {
                out.both.insert(key);
            }
        }
        if out != *self.facts || !self.about.options.wanted.only.is_empty() {
            return out;
        }
        // Only now, since nothing else changes any more.
        let own = |name: &'static str| Holds::Own(name);
        let mut made: BTreeSet<Holds<'a>> =
            [own("Date"), own("Element"), own("Blob"), own("any")].into();
        let mut is_alive = vec![false; self.made.len()];
        let mut ways: Vec<(Vec<Holds<'a>>, Vec<Holds<'a>>)> = Vec::new();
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
        needs.extend(takes.iter().copied());
        out.unmade.extend(needs.difference(&made));
        let has_use = |it: &&Holds<'a>| {
            takes.contains(it) || matches!(it, Holds::Own("Date" | "Blob" | "any"))
        };
        let useless: Vec<Holds<'a>> = gives.iter().filter(|it| !has_use(it)).copied().collect();
        out.useless.extend(useless);
        out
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
        let mut shared: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for i in &used {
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
                Thing::Struct(data) => data.name.clone(),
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
        let helpers = self.helpers(&used, &called, &mut names);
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
        library.left_out = self
            .left_out
            .into_iter()
            .filter(|it| it.reason != UNMADE || !it.name.is_empty())
            .collect();
        let mut problems = wanted.unknown(self.all.iter().map(String::as_str));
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
                    effect: Effect::Acts {
                        needs: Vec::new(),
                        is_async,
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

fn own_docs(name: &str) -> &'static str {
    match name {
        "any" => {
            "Any value of JavaScript. `js_value` and `js_json` make one of JSON, and JSON of one."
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
