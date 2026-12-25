//! The files that belong to a package, and what the names in them mean.
//!
//! Files are read when something in them is needed. A name can lead through many of them: `import`, `export … from`,
//! `export *`, `export =`, namespaces, and modules that a file declares for others.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

use super::package::{Finder, Place, read};
use super::parse::parse;
use super::tree::{Body, Decl, DeclKind, File, Link, Path};

/// How many files are read for one package at most. `three` needs about 600.
const FILES: usize = 6000;

/// How many bytes they have together at most.
const BYTES: usize = 128 << 20;

/// Types of JavaScript and of the browser that packages add something to for everybody.
const EVERYWHERE: [&str; 24] = [
    "Array",
    "ReadonlyArray",
    "ArrayBuffer",
    "Boolean",
    "Date",
    "Document",
    "Element",
    "Error",
    "Event",
    "Function",
    "HTMLElement",
    "Iterable",
    "Map",
    "Node",
    "Number",
    "Object",
    "Promise",
    "RegExp",
    "Set",
    "String",
    "SVGElement",
    "Uint8Array",
    "URL",
    "Window",
];

/// How many steps a name can take from file to file.
const STEPS: u32 = 60;

/// Room for the texts of files and what they declare. Everything else borrows from it.
pub(super) struct Room<'a> {
    texts: Vec<OnceCell<(Place, String)>>,
    files: Vec<OnceCell<File<'a>>>,
}

impl Room<'_> {
    pub fn new() -> Self {
        let empty = |_| OnceCell::new();
        Self {
            texts: (0..FILES).map(empty).collect(),
            files: (0..FILES).map(|_| OnceCell::new()).collect(),
        }
    }
}

/// Something that has names in it: a file, a module that a file declares, a namespace, or what is there for everybody.
pub(super) type Scope = usize;

/// The names that are there for everybody.
const GLOBAL: Scope = 0;

/// Everything that has one name in one scope: an interface can be declared in parts, and a function can be a namespace
/// too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub(super) struct Symbol<'a> {
    pub scope: Scope,
    pub name: &'a str,
}

/// What a name means.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Entity<'a> {
    Symbol(Symbol<'a>),
    /// All of a module, as in `import * as name`.
    Module(Scope),
    /// Something in a package that isn't there.
    Elsewhere(&'a str),
    /// A field of a value, which `export =` makes something that others can import.
    Member(Symbol<'a>, &'a str),
}

/// Something that a module has for others.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Export<'a> {
    /// `default` for the default export, and `=` for `export =`.
    pub name: Cow<'a, str>,
    pub entity: Entity<'a>,
    /// Whether it surely is no value: `export type { … }`.
    pub is_type: bool,
}

#[derive(Default)]
struct Names<'a> {
    file: usize,
    parent: Option<Scope>,
    decls: Vec<&'a Decl<'a>>,
    by_name: HashMap<&'a str, Vec<&'a Decl<'a>>>,
    links: Vec<&'a Link<'a>>,
    imports: HashMap<&'a str, &'a Link<'a>>,
    /// Whether everything is for others that isn't `private` somehow, because it is only declared.
    is_open: bool,
    /// Whether it says somewhere what it exports, besides the declarations themselves.
    is_explicit: bool,
    spaces: HashMap<&'a str, Scope>,
}

pub(super) struct World<'a> {
    room: &'a Room<'a>,
    pub finder: Finder,
    count: Cell<usize>,
    bytes: Cell<usize>,
    by_path: RefCell<HashMap<Place, Scope>>,
    /// `declare module "name"`
    declared: RefCell<HashMap<&'a str, Scope>>,
    scopes: RefCell<Vec<Names<'a>>>,
    /// The files with a `declare global { … }`.
    around: RefCell<Vec<Scope>>,
    /// Whether something wasn't read because there is too much.
    pub is_full: Cell<bool>,
    steps: Cell<u32>,
    /// How often something had too many steps, which isn't kept.
    cuts: Cell<u32>,
    /// What names were found to mean, and files, until another file is read.
    meanings: RefCell<HashMap<(Scope, &'a str), Option<Entity<'a>>>>,
    modules: RefCell<HashMap<(usize, String), Option<Scope>>>,
}

impl<'a> World<'a> {
    pub fn new(room: &'a Room<'a>, finder: Finder) -> Self {
        Self {
            room,
            finder,
            count: Cell::new(0),
            bytes: Cell::new(0),
            by_path: RefCell::default(),
            declared: RefCell::default(),
            scopes: RefCell::new(vec![Names::default()]),
            around: RefCell::default(),
            is_full: Cell::new(false),
            steps: Cell::new(0),
            cuts: Cell::new(0),
            meanings: RefCell::default(),
            modules: RefCell::default(),
        }
    }

    /// How many files there are. What was found out with fewer may not hold any more.
    pub fn files(&self) -> usize {
        self.count.get()
    }

    /// Reads a file, if it wasn't yet.
    pub fn load(&self, place: &Place) -> Option<Scope> {
        if let Some(scope) = self.by_path.borrow().get(place) {
            return Some(*scope);
        }
        let index = self.count.get();
        if index == FILES || self.bytes.get() > BYTES {
            self.is_full.set(true);
            return None;
        }
        let text = read(&place.path)?;
        self.count.set(index + 1);
        self.meanings.borrow_mut().clear();
        self.modules.borrow_mut().clear();
        self.bytes.set(self.bytes.get() + text.len());
        let (_, text) = self.room.texts[index].get_or_init(|| (place.clone(), text));
        let file = self.room.files[index].get_or_init(|| parse(text));
        let scope = self.scope(index, None, false);
        self.by_path.borrow_mut().insert(place.clone(), scope);
        let is_module = file.body.is_explicit
            || !file.body.links.is_empty()
            || file.body.decls.iter().any(|decl| decl.is_exported);
        // Without `import` and `export`, everything is there for everybody.
        self.fill(if is_module { scope } else { GLOBAL }, &file.body);
        for decl in &file.body.decls {
            match &decl.kind {
                DeclKind::Global(body) => {
                    self.fill(GLOBAL, body);
                    self.around.borrow_mut().push(scope);
                }
                DeclKind::Module(name, body) => self.module(index, scope, is_module, name, body),
                _ => {}
            }
        }
        for path in &file.paths {
            let near = if path.starts_with('.') {
                (*path).to_owned()
            } else {
                format!("./{path}")
            };
            if let Some(place) = self.finder.resolve(place, &near) {
                self.load(&place);
            }
        }
        Some(scope)
    }

    /// `declare module "name" { … }`: a new module, or, in a file that is a module itself, more for one that is there.
    fn module(&self, index: usize, scope: Scope, adds: bool, name: &'a str, body: &'a Body<'a>) {
        let known = self.declared.borrow().get(name).copied();
        let target = known.or_else(|| {
            let place = adds
                .then(|| self.finder.resolve(self.place(index), name))
                .flatten()?;
            self.load(&place)
        });
        let target = target.unwrap_or_else(|| {
            let new = self.scope(index, Some(scope), true);
            self.declared.borrow_mut().insert(name, new);
            new
        });
        // With `export = _`, `_` is what gets more.
        let space = match self.export(target, "=") {
            Some(Entity::Symbol(symbol)) if adds => self.space(symbol),
            _ => None,
        };
        self.fill(space.unwrap_or(target), body);
        self.meanings.borrow_mut().clear();
    }

    fn place(&self, index: usize) -> &'a Place {
        // A scope is only made for a file whose text is there.
        &self.room.texts[index]
            .get()
            .expect("a file that was read")
            .0
    }

    fn scope(&self, file: usize, parent: Option<Scope>, is_open: bool) -> Scope {
        let mut scopes = self.scopes.borrow_mut();
        scopes.push(Names {
            file,
            parent,
            is_open,
            ..Names::default()
        });
        scopes.len() - 1
    }

    fn fill(&self, scope: Scope, body: &'a Body<'a>) {
        let names = &mut self.scopes.borrow_mut()[scope];
        names.is_open &= !body.is_explicit;
        names.is_explicit |= body.is_explicit;
        for decl in &body.decls {
            names.decls.push(decl);
            names.by_name.entry(decl.name).or_default().push(decl);
        }
        for link in &body.links {
            names.links.push(link);
            if let Link::Import { name, .. } = link {
                names.imports.entry(name).or_insert(link);
            }
        }
    }

    /// The declarations of a symbol.
    pub fn decls(&self, symbol: Symbol<'a>) -> Vec<&'a Decl<'a>> {
        self.scopes.borrow()[symbol.scope]
            .by_name
            .get(symbol.name)
            .cloned()
            .unwrap_or_default()
    }

    /// The names in a namespace, which can be declared in parts.
    pub fn space(&self, symbol: Symbol<'a>) -> Option<Scope> {
        if let Some(known) = self.scopes.borrow()[symbol.scope].spaces.get(symbol.name) {
            return Some(*known);
        }
        let bodies: Vec<&'a Body<'a>> = self
            .decls(symbol)
            .into_iter()
            .filter_map(|decl| match &decl.kind {
                DeclKind::Namespace(body) => Some(body),
                _ => None,
            })
            .collect();
        if bodies.is_empty() {
            return None;
        }
        let file = self.scopes.borrow()[symbol.scope].file;
        let scope = self.scope(file, Some(symbol.scope), true);
        for body in bodies {
            self.fill(scope, body);
        }
        self.scopes.borrow_mut()[symbol.scope]
            .spaces
            .insert(symbol.name, scope);
        Some(scope)
    }

    /// Follows something one step further, unless there were too many.
    fn step<T>(&self, next: impl FnOnce() -> Option<T>) -> Option<T> {
        let steps = self.steps.get();
        if steps == STEPS {
            self.cuts.set(self.cuts.get().wrapping_add(1));
            return None;
        }
        self.steps.set(steps + 1);
        let out = next();
        self.steps.set(steps);
        out
    }

    /// What a name means that stands somewhere in a scope. `None` if it is one of JavaScript's own, or unknown.
    pub fn lookup(&self, scope: Scope, name: &'a str) -> Option<Entity<'a>> {
        let mut at = Some(scope);
        let mut is_global = false;
        while let Some(scope) = at {
            if let Some(found) = self.own(scope, name) {
                return Some(found);
            }
            is_global |= scope == GLOBAL;
            at = self.scopes.borrow()[scope].parent;
        }
        if !is_global {
            return self.own(GLOBAL, name);
        }
        // What stands in `declare global { … }` sees the names of its file.
        let around = self.around.borrow().clone();
        around.into_iter().find_map(|scope| self.own(scope, name))
    }

    /// What a name means that a scope itself has.
    fn own(&self, scope: Scope, name: &'a str) -> Option<Entity<'a>> {
        if let Some(known) = self.meanings.borrow().get(&(scope, name)) {
            return *known;
        }
        let state = (self.cuts.get(), self.files());
        let found = self.own_now(scope, name);
        if state == (self.cuts.get(), self.files()) {
            self.meanings.borrow_mut().insert((scope, name), found);
        }
        found
    }

    fn own_now(&self, scope: Scope, name: &'a str) -> Option<Entity<'a>> {
        let (has, import) = {
            let names = &self.scopes.borrow()[scope];
            (
                names.by_name.contains_key(name),
                names.imports.get(name).copied(),
            )
        };
        // `declare global { interface Date { … } }` adds something to one that everybody has.
        if has && !(scope == GLOBAL && EVERYWHERE.contains(&name)) {
            return Some(self.behind(Symbol { scope, name }));
        }
        let Link::Import { from, file, .. } = import? else {
            return None;
        };
        let found = self.step(|| self.import(self.other(scope, file)?, from));
        Some(found.unwrap_or(Entity::Elsewhere(file)))
    }

    /// `import name = a.b` is `a.b`.
    fn behind(&self, symbol: Symbol<'a>) -> Entity<'a> {
        let alias = self
            .decls(symbol)
            .into_iter()
            .find_map(|decl| match &decl.kind {
                DeclKind::Import(path) => Some(path),
                _ => None,
            });
        let found = alias.and_then(|path| self.step(|| self.path(symbol.scope, path)));
        found.unwrap_or(Entity::Symbol(symbol))
    }

    /// What `a.b.c` means in a scope.
    pub fn path(&self, scope: Scope, path: &Path<'a>) -> Option<Entity<'a>> {
        let mut found = self.lookup(scope, path.first)?;
        for name in &path.rest {
            found = self.member(found, name)?;
        }
        Some(found)
    }

    /// `name` in a namespace or a module.
    pub fn member(&self, of: Entity<'a>, name: &'a str) -> Option<Entity<'a>> {
        match of {
            Entity::Module(scope) => self.export(scope, name),
            Entity::Symbol(symbol) => self.export(self.space(symbol)?, name),
            Entity::Elsewhere(_) => Some(of),
            Entity::Member(..) => None,
        }
    }

    /// The module that `from "file"` means in a scope.
    pub fn other(&self, scope: Scope, file: &str) -> Option<Scope> {
        if let Some(known) = self.declared.borrow().get(file) {
            return Some(*known);
        }
        let key = (self.scopes.borrow()[scope].file, file.to_owned());
        if let Some(known) = self.modules.borrow().get(&key) {
            return *known;
        }
        let place = self.finder.resolve(self.place(key.0), file);
        let found = place.and_then(|place| self.load(&place));
        self.modules.borrow_mut().insert(key, found);
        found
    }

    /// The module of a package, whose file is already known.
    pub fn package(&self, name: &str, types: &Place) -> Option<Scope> {
        let scope = self.load(types)?;
        Some(self.declared.borrow().get(name).copied().unwrap_or(scope))
    }

    /// What somebody gets who imports something from a module.
    fn import(&self, scope: Scope, from: &'a str) -> Option<Entity<'a>> {
        let whole = || self.export(scope, "=");
        match from {
            "*" | "=" => Some(whole().unwrap_or(Entity::Module(scope))),
            "default" => self.export(scope, "default").or_else(whole),
            _ => self.export(scope, from),
        }
    }

    /// What a module has for others under a name.
    pub fn export(&self, scope: Scope, name: &'a str) -> Option<Entity<'a>> {
        self.step(|| {
            let (links, own, is_open, is_explicit) = {
                let names = &self.scopes.borrow()[scope];
                let own = names.by_name.get(name).cloned().unwrap_or_default();
                let links = names.links.clone();
                (links, own, names.is_open, names.is_explicit)
            };
            if own
                .iter()
                .any(|decl| decl.is_exported && !decl.is_default || is_open)
            {
                return Some(self.behind(Symbol { scope, name }));
            }
            if name == "default"
                && let Some(symbol) = self.default(scope)
            {
                return Some(symbol);
            }
            for link in &links {
                match link {
                    Link::Export {
                        name: to,
                        from,
                        file,
                        ..
                    } if to == name => {
                        return match file {
                            Some(file) => self.import(self.other(scope, file)?, from),
                            None => self.lookup(scope, from),
                        };
                    }
                    Link::Default(path) if name == "default" => return self.path(scope, path),
                    Link::Equals(path) => {
                        let whole = self.path(scope, path)?;
                        return if name == "=" {
                            Some(whole)
                        } else if name == "default" {
                            // Without one of its own, `import` takes all of it.
                            self.member(whole, name)
                        } else {
                            // `import { add } from "lodash"`, where `export = _` and `const _: Lodash`.
                            let field = match whole {
                                Entity::Symbol(symbol) => Some(Entity::Member(symbol, name)),
                                _ => None,
                            };
                            self.member(whole, name).or(field)
                        };
                    }
                    _ => {}
                }
            }
            if matches!(name, "default" | "=") {
                return None;
            }
            // TypeScript lets others import `declare class Plugin {}` from a file that doesn't say `export { … }`.
            if !own.is_empty() && !is_explicit {
                return Some(self.behind(Symbol { scope, name }));
            }
            links.iter().find_map(|link| match link {
                Link::All { file, .. } => self.export(self.other(scope, file)?, name),
                _ => None,
            })
        })
    }

    /// `export default class …`, whose name may be empty.
    fn default(&self, scope: Scope) -> Option<Entity<'a>> {
        let names = &self.scopes.borrow()[scope];
        let decl = names.decls.iter().find(|decl| decl.is_default)?;
        Some(Entity::Symbol(Symbol {
            scope,
            name: decl.name,
        }))
    }

    /// Everything that a module has for others, each name once, in the order of the files.
    pub fn exports(&self, scope: Scope) -> Vec<Export<'a>> {
        let mut out = Vec::new();
        self.add_exports(scope, false, &mut out, &mut Vec::new());
        out
    }

    fn add_exports(
        &self,
        scope: Scope,
        is_type: bool,
        out: &mut Vec<Export<'a>>,
        seen: &mut Vec<Scope>,
    ) {
        if seen.contains(&scope) {
            return;
        }
        seen.push(scope);
        let (links, decls, is_open, is_space) = {
            let scopes = self.scopes.borrow();
            let names = &scopes[scope];
            let is_space = names
                .parent
                .is_some_and(|parent| scopes[parent].spaces.values().any(|it| *it == scope));
            let (links, decls) = (names.links.clone(), names.decls.clone());
            (links, decls, names.is_open, is_space)
        };
        let mut known: std::collections::HashSet<Cow<'a, str>> =
            out.iter().map(|it| it.name.clone()).collect();
        let mut add = |name: Cow<'a, str>, entity: Option<Entity<'a>>, is_type: bool| {
            if let Some(entity) = entity
                && known.insert(name.clone())
            {
                out.push(Export {
                    name,
                    entity,
                    is_type,
                });
            }
        };
        // In what is only declared, everything is for others. But where some declarations of a file say `export`, a value
        // that doesn't is a mistake of the declarations, and not there.
        let says_export = !is_space && decls.iter().any(|decl| decl.is_exported);
        for decl in &decls {
            let is_value = matches!(
                decl.kind,
                DeclKind::Func(_) | DeclKind::Value(_) | DeclKind::Class(_)
            );
            if decl.is_default {
                add("default".into(), self.default(scope), is_type);
            } else if !decl.name.is_empty() && (decl.is_exported || is_open) {
                let name = decl.name;
                let is_type = is_type || is_value && says_export && !decl.is_exported;
                add(
                    name.into(),
                    Some(self.behind(Symbol { scope, name })),
                    is_type,
                );
            }
        }
        for link in &links {
            match link {
                Link::Export {
                    name,
                    is_type: only,
                    ..
                } => {
                    let found = if name == "default" {
                        self.export(scope, "default")
                    } else {
                        self.export(scope, name)
                    };
                    add(name.clone(), found, is_type || *only);
                }
                Link::Default(_) => add("default".into(), self.export(scope, "default"), is_type),
                Link::Equals(_) => {
                    let whole = self.export(scope, "=");
                    add("=".into(), whole, is_type);
                    let inner = match whole {
                        Some(Entity::Symbol(symbol)) => self.space(symbol),
                        Some(Entity::Module(scope)) => Some(scope),
                        _ => None,
                    };
                    for it in inner.map(|inner| self.exports(inner)).unwrap_or_default() {
                        add(it.name, Some(it.entity), is_type || it.is_type);
                    }
                }
                _ => {}
            }
        }
        for link in &links {
            if let Link::All {
                file,
                is_type: only,
            } = link
                && let Some(other) = self.other(scope, file)
            {
                let before = out.len();
                self.add_exports(other, is_type || *only, out, seen);
                // The default export of another file isn't exported again.
                let mut at = 0;
                out.retain(|it| {
                    at += 1;
                    at <= before || !matches!(&*it.name, "default")
                });
            }
        }
    }
}
