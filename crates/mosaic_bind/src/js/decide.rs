//! Decides what a package looks like in Mosaic. The README says why.

use std::collections::{BTreeMap, HashMap};

use super::tree::{Decl, DeclKind, Export, File, Generic, Member, MemberKind, Object, Sig, Ty};
use crate::docs::{Docs, inside, tidy};
use crate::model::{
    self, Const, Doubt, Effect, Enum, Field, Group, Handle, Int, Item, ItemKind, LeftOut, Library,
    Origin, Param, Pass, Struct, Type,
};
use crate::names::{Names, Params, is_case, is_usable, snake};
use crate::options::JsOptions;
use crate::problem::{Place as Line, Problem};
use crate::rules::{Named, Place, crosses};

/// Why something is left out.
type Reason = &'static str;

const ANY: Reason = "takes or gives something of any type";
const COMPUTED: Reason = "has a type that TypeScript computes";
const SEVERAL: Reason = "gives one of several types";
const MIXED: Reason = "takes or gives a value that Mosaic has no type for";
const UNKNOWN: Reason = "has a type that is declared somewhere else";

/// Classes of JavaScript itself that are handles.
const BUILT_IN: &[&str] = &[
    "Date",
    "RegExp",
    "Error",
    "URL",
    "URLSearchParams",
    "Blob",
    "File",
    "ArrayBuffer",
    "Response",
    "Request",
    "Headers",
    "AbortSignal",
    "AbortController",
    "Event",
    "HTMLElement",
    "HTMLCanvasElement",
    "HTMLImageElement",
    "HTMLVideoElement",
    "Element",
    "Node",
    "Document",
    "Window",
    "CanvasRenderingContext2D",
    "WebGLRenderingContext",
    "WebGL2RenderingContext",
    "ImageData",
    "ImageBitmap",
    "MediaStream",
    "ReadableStream",
    "WritableStream",
    "FormData",
    "WebSocket",
];

pub(super) struct Decide<'f> {
    package: &'f str,
    version: Option<String>,
    options: &'f JsOptions,
    file: &'f File,
    /// The types of the file by name.
    decls: HashMap<&'f str, &'f Decl>,
    /// The types that can't be said, by name. Found on the way: each one starts everything again.
    refused: BTreeMap<String, Reason>,
}

/// One attempt, in which everything that was refused before is known.
struct Attempt<'d, 'f> {
    all: &'d Decide<'f>,
    names: Names,
    /// Types that are used: their names in Mosaic by those in the file, and what they are.
    types: BTreeMap<String, (String, Named)>,
    enums: Vec<Enum>,
    items: Vec<Item>,
    left_out: Vec<LeftOut>,
    /// What was refused now.
    refused: Vec<(String, Reason)>,
}

impl<'f> Decide<'f> {
    pub(super) fn new(
        package: &'f str,
        version: Option<String>,
        options: &'f JsOptions,
        file: &'f File,
    ) -> Self {
        let is_type = |decl: &&Decl| !matches!(decl.kind, DeclKind::Func(_) | DeclKind::Const(_));
        let decls = file
            .decls
            .iter()
            .filter(is_type)
            .map(|decl| (decl.name.as_str(), decl))
            .collect();
        Self {
            package,
            version,
            options,
            file,
            decls,
            refused: BTreeMap::new(),
        }
    }

    pub(super) fn library(mut self) -> (Library, Vec<Problem>) {
        // A struct that can't be said is only known after others have used it. There are at most as many attempts as types.
        loop {
            let mut attempt = Attempt {
                all: &self,
                names: Names::new(self.package),
                types: BTreeMap::new(),
                enums: Vec::new(),
                items: Vec::new(),
                left_out: Vec::new(),
                refused: Vec::new(),
            };
            let (funcs, constants) = attempt.exports();
            if attempt.refused.is_empty() {
                let mut library = Library::new(Origin::Js {
                    package: self.package.to_owned(),
                    version: self.version.clone(),
                });
                library.docs = format!("Declarations for the package `{}`.", self.package);
                library.enums = attempt.enums;
                library.left_out = attempt.left_out;
                for items in [attempt.items, constants, funcs] {
                    library.groups.push(Group { title: None, items });
                }
                library.drop_unused_types();
                return (library, self.warnings());
            }
            let refused = attempt.refused;
            self.refused.extend(refused);
        }
    }

    fn warnings(&self) -> Vec<Problem> {
        let methods = self.file.decls.iter().filter_map(|decl| match &decl.kind {
            DeclKind::Class(it) | DeclKind::Interface(it) => Some(
                it.members
                    .iter()
                    .map(|member| format!("{}.{}", decl.name, member.name)),
            ),
            _ => None,
        });
        let exports = self.file.exports.iter().map(|it| it.name.clone());
        let names: Vec<String> = exports.chain(methods.flatten()).collect();
        let mut out = self
            .options
            .wanted
            .unknown(names.iter().map(String::as_str));
        for other in self.file.exports.iter().filter_map(|it| it.file.as_ref()) {
            let problem = Problem::new(format!(
                "the package exports things from `{other}`, which isn't read yet"
            ));
            if !out.iter().any(|it: &Problem| it.message == problem.message) {
                out.push(problem);
            }
        }
        for line in &self.file.unread {
            let place = Line {
                path: self.package.to_owned(),
                line: *line,
                column: 0,
                text: String::new(),
            };
            out.push(Problem::new("a declaration can't be read").at(place));
        }
        out
    }
}

/// Which way a value goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// To JavaScript.
    In,
    /// From JavaScript.
    Out,
}

impl<'f> Attempt<'_, 'f> {
    fn docs(&self, comment: &str) -> String {
        if self.all.options.wanted.docs == Docs::None {
            return String::new();
        }
        let text = inside(comment);
        // `@param` and what follows is for other tools.
        let lines = text
            .lines()
            .take_while(|line| !line.trim_start().starts_with('@'));
        let text = lines.collect::<Vec<_>>().join("\n");
        tidy(&unlinked(&text), self.all.options.wanted.docs)
    }

    /// Everything that is exported: functions with those of classes, and constants.
    fn exports(&mut self) -> (Vec<Item>, Vec<Item>) {
        let file = self.all.file;
        let wanted = &self.all.options.wanted;
        let (mut funcs, mut constants) = (Vec::new(), Vec::new());
        let exports: Vec<_> = file.exports.iter().filter(|it| it.file.is_none()).collect();
        let decls = |name: &str| {
            file.decls
                .iter()
                .filter(move |decl| decl.name == name)
                .collect::<Vec<_>>()
        };
        for export in &exports {
            for decl in decls(&export.from) {
                if let DeclKind::Const(ty) = &decl.kind
                    && wanted.wants(&export.name)
                {
                    self.constant(&export.name, ty, decl, &mut constants, &mut funcs);
                }
            }
        }
        for export in &exports {
            let decls = decls(&export.from);
            let overloads: Vec<(&Sig, &str)> = (decls.iter())
                .filter_map(|decl| match &decl.kind {
                    DeclKind::Func(sig) => Some((sig, decl.docs.as_str())),
                    _ => None,
                })
                .collect();
            if !overloads.is_empty() && wanted.wants(&export.name) {
                self.func(&export.name, &overloads, &mut funcs);
            }
            for decl in decls {
                if let DeclKind::Class(object) = &decl.kind {
                    self.class(&export.name, decl, object, &mut funcs);
                }
            }
        }
        (funcs, constants)
    }

    fn leave_out(&mut self, name: &str, reason: Reason) {
        if !self.left_out.iter().any(|it| it.name == name) {
            self.left_out.push(LeftOut {
                name: name.to_owned(),
                reason: reason.to_owned(),
            });
        }
    }

    fn constant(
        &mut self,
        name: &str,
        ty: &Ty,
        decl: &Decl,
        constants: &mut Vec<Item>,
        funcs: &mut Vec<Item>,
    ) {
        // `const f: (a: A) => B` is a function for everybody who calls it.
        if let Ty::Func(sig) = ty {
            return self.func(name, &[(sig, &decl.docs)], funcs);
        }
        let mut doubts = Vec::new();
        match self.ty(ty, Way::Out, Place::Const, &mut doubts) {
            Ok(ty) if name != "default" && self.names.keep(name) => {
                let kind = ItemKind::Const(Const {
                    name: name.to_owned(),
                    ty,
                });
                constants.push(kind.item().docs(self.docs(&decl.docs)).doubts(doubts));
            }
            Ok(_) => self.leave_out(name, "has a name that Mosaic has something else for"),
            Err(reason) => self.leave_out(name, reason),
        }
    }

    /// An exported function. The first of its overloads that can be said is taken.
    fn func(&mut self, foreign: &str, overloads: &[(&Sig, &str)], out: &mut Vec<Item>) {
        let mut why = None;
        for (sig, docs) in overloads {
            match self.signature(sig, foreign) {
                Ok(made) => {
                    // The comment often stands at the first one only.
                    let docs = if docs.is_empty() {
                        overloads[0].1
                    } else {
                        docs
                    };
                    let last = foreign == "default";
                    let name = if last {
                        self.names.function(&crate::names::module(self.all.package))
                    } else {
                        self.names.function(foreign)
                    };
                    let callee = format!("module.{foreign}");
                    let foreign = if made.has_rest {
                        Some(made.call(&callee))
                    } else {
                        // `module.`, because `delete` alone is no expression.
                        (name != foreign).then_some(callee)
                    };
                    let docs = self.docs(docs);
                    let kind = ItemKind::Func(made.func(name, foreign));
                    out.push(kind.item().docs(docs).doubts(made.doubts));
                    return;
                }
                Err(reason) => _ = why.get_or_insert(reason),
            }
        }
        if let Some(reason) = why {
            self.leave_out(foreign, reason);
        }
    }

    /// `new Map(options)` is `new_map(options)`, and `map.setZoom(zoom)` is `map_set_zoom(map, zoom)`.
    fn class(&mut self, foreign: &str, decl: &Decl, object: &Object, out: &mut Vec<Item>) {
        let wanted = &self.all.options.wanted;
        let wants = |name: &str| {
            wanted.wants(&format!("{foreign}.{name}"))
                || wanted.wants(foreign) && wanted.only.iter().any(|it| it.matches(foreign))
        };
        let itself = snake(foreign);
        let mut done: Vec<&str> = Vec::new();
        for member in &object.members {
            let full = if member.name.is_empty() {
                foreign.to_owned()
            } else {
                format!("{foreign}.{}", member.name)
            };
            let is_new = matches!(member.kind, MemberKind::New(_));
            if !wants(if is_new { "constructor" } else { &member.name })
                || done.contains(&member.name.as_str())
            {
                continue;
            }
            let (sig, result) = match &member.kind {
                MemberKind::New(sig) => (sig, Some(Ty::Name(decl.name.clone(), Vec::new()))),
                MemberKind::Method(sig)
                    if !member.is_static && !member.is_optional && is_word(&member.name) =>
                {
                    // A method that gives its own object for the next call gives nothing new.
                    let is_chain = sig.result == Ty::Name("this".into(), Vec::new())
                        || sig.result == Ty::Name(decl.name.clone(), Vec::new());
                    (sig, is_chain.then(|| Ty::Name("void".into(), Vec::new())))
                }
                MemberKind::Method(_) | MemberKind::Property(_) => {
                    self.leave_out(
                        &full,
                        "is a property or a static method, which isn't read yet",
                    );
                    continue;
                }
                MemberKind::Call(_) | MemberKind::Index => continue,
            };
            let mut sig = sig.clone();
            let is_void = !is_new && result.is_some();
            sig.result = result.unwrap_or(sig.result);
            let made = self.signature(&sig, &full).and_then(|made| {
                let ty = self.ty(
                    &Ty::Name(decl.name.clone(), Vec::new()),
                    Way::In,
                    Place::Param,
                    &mut Vec::new(),
                )?;
                Ok((made, ty))
            });
            let (mut made, ty) = match made {
                Ok(made) => made,
                Err(reason) => {
                    self.leave_out(&full, reason);
                    continue;
                }
            };
            done.push(&member.name);
            let (name, foreign) = if is_new {
                (
                    format!("new_{itself}"),
                    made.call(&format!("new module.{foreign}")),
                )
            } else {
                let mut names = Params::default();
                let own = names.name(&itself);
                for param in &mut made.params {
                    param.name = names.name(&param.name);
                }
                made.params.insert(
                    0,
                    Param {
                        name: own.clone(),
                        ty,
                        pass: Pass::In,
                    },
                );
                let call = made.call_with(&format!("{own}.{}", member.name), 1);
                (
                    format!("{itself}_{}", snake(&member.name)),
                    if is_void { braced(&call) } else { call },
                )
            };
            let name = self.names.function(&name);
            let docs = self.docs(&member.docs);
            let kind = ItemKind::Func(made.func(name, Some(foreign)));
            out.push(kind.item().docs(docs).doubts(made.doubts));
        }
    }

    fn signature(&mut self, sig: &Sig, foreign: &str) -> Result<Made, Reason> {
        let mut doubts = Vec::new();
        let mut names = Params::default();
        let mut params = Vec::new();
        let mut has_rest = false;
        for param in &sig.params {
            let place = if param.is_rest {
                Place::Field
            } else {
                Place::Param
            };
            let ty = match self.ty(
                &limited(&param.ty, &sig.generics),
                Way::In,
                place,
                &mut doubts,
            ) {
                Ok(ty) => ty,
                // Nobody has to give it, nor any that follow.
                Err(_) if param.is_optional || param.is_rest => break,
                Err(reason) => return Err(reason),
            };
            has_rest = param.is_rest;
            let (ty, pass) = if param.is_optional {
                (ty.optional(), Pass::Optional)
            } else {
                (ty, Pass::In)
            };
            params.push(Param {
                name: names.name(&param.name),
                ty,
                pass,
            });
        }
        let wanted = &self.all.options.wanted;
        let (result, is_async) = match limited(&sig.result, &sig.generics) {
            Ty::Name(name, args)
                if matches!(name.as_str(), "Promise" | "PromiseLike") && args.len() == 1 =>
            {
                (args[0].clone(), true)
            }
            other => (other, false),
        };
        let result = match &result {
            Ty::Name(name, _) if matches!(name.as_str(), "void" | "undefined" | "never") => {
                Type::Void
            }
            ty => self.ty(ty, Way::Out, Place::Result, &mut doubts)?,
        };
        // A `Promise` can always fail.
        let result = if is_async {
            Type::Result(Box::new(result))
        } else {
            result
        };
        // Each parameter can have the same.
        let mut seen: Vec<Doubt> = Vec::new();
        doubts.retain(|doubt| {
            !seen.contains(doubt) && {
                seen.push(doubt.clone());
                true
            }
        });
        let effect = if wanted.is_pure(foreign) && !is_async {
            Effect::Pure
        } else {
            Effect::Acts {
                needs: wanted.needs(foreign),
                is_async,
            }
        };
        Ok(Made {
            params,
            result,
            effect,
            doubts,
            has_rest,
        })
    }

    /// The type in Mosaic for one in TypeScript.
    fn ty(
        &mut self,
        ty: &Ty,
        way: Way,
        place: Place,
        doubts: &mut Vec<Doubt>,
    ) -> Result<Type, Reason> {
        let made = self.ty_inside(ty, way, place, doubts)?;
        let named = |name: &str| {
            self.types
                .values()
                .find(|(it, _)| it == name)
                .map(|(_, named)| *named)
        };
        if crosses(model::Lang::Js, &made, place, &named) {
            Ok(made)
        } else {
            Err(MIXED)
        }
    }

    fn ty_inside(
        &mut self,
        ty: &Ty,
        way: Way,
        place: Place,
        doubts: &mut Vec<Doubt>,
    ) -> Result<Type, Reason> {
        match ty {
            Ty::Text(_) => Ok(Type::String),
            Ty::Number(_) => Ok(Type::Float),
            Ty::Array(of) => Ok(self.ty(of, way, Place::Field, doubts)?.list()),
            Ty::Tuple(parts) => {
                let parts: Result<_, _> = parts
                    .iter()
                    .map(|part| self.ty(part, way, Place::Field, doubts))
                    .collect();
                Ok(Type::Tuple(parts?))
            }
            Ty::Union(parts) => self.union(parts, way, place, doubts),
            Ty::Func(sig) if way == Way::In => {
                // Its arguments come from JavaScript, and its result goes there. More arguments than it wants are fine.
                let mut params = Vec::new();
                for param in &sig.params {
                    match self.ty(&param.ty, Way::Out, Place::Field, doubts) {
                        Ok(ty) => params.push(if param.is_optional { ty.optional() } else { ty }),
                        Err(_) => break,
                    }
                }
                let result = match &sig.result {
                    Ty::Name(name, _)
                        if matches!(name.as_str(), "void" | "undefined" | "any" | "unknown") =>
                    {
                        Type::Void
                    }
                    ty => self.ty(ty, Way::In, Place::Field, doubts)?,
                };
                Ok(Type::Func(params, Box::new(result)))
            }
            Ty::Func(_) => Err("gives a function"),
            Ty::Computed | Ty::Intersection(_) => Err(COMPUTED),
            Ty::Object(_) => Err("takes or gives an object whose type has no name"),
            Ty::Name(name, args) => self.named(name, args, way, doubts),
        }
    }

    /// `T | undefined`, `"a" | "b"`, `string | number`
    fn union(
        &mut self,
        parts: &[Ty],
        way: Way,
        place: Place,
        doubts: &mut Vec<Doubt>,
    ) -> Result<Type, Reason> {
        let is_nothing = |ty: &&Ty| matches!(ty, Ty::Name(name, _) if matches!(name.as_str(), "null" | "undefined" | "void"));
        let rest: Vec<&Ty> = parts.iter().filter(|ty| !is_nothing(ty)).collect();
        let can_be_none = rest.len() < parts.len();
        let mut found: Vec<(u8, Type)> = Vec::new();
        let mut why = None;
        for part in &rest {
            match self.ty(part, way, place, doubts) {
                Ok(ty) if found.iter().any(|(_, it)| *it == ty) => {}
                Ok(ty) => {
                    // A program has no element of the page, but it has the name of one.
                    let is_foreign = matches!(part, Ty::Name(name, _) if !self.all.decls.contains_key(name.as_str()));
                    let rank = match ty {
                        Type::Named(_) if !is_foreign => 0,
                        Type::Func(..) => 1,
                        Type::String => 2,
                        Type::Named(_) | Type::List(_) | Type::Tuple(_) => 3,
                        _ => 4,
                    };
                    found.push((rank, ty));
                }
                Err(reason) => _ = why.get_or_insert(reason),
            }
        }
        // What comes from JavaScript can be any of them. For what goes there, one is enough: the one that says most.
        if way == Way::Out && (found.len() > 1 || why.is_some()) {
            return Err(why.unwrap_or(SEVERAL));
        }
        let best = found.into_iter().min_by_key(|(rank, _)| *rank);
        let (_, ty) = best.ok_or(why.unwrap_or(ANY))?;
        Ok(if can_be_none { ty.optional() } else { ty })
    }

    fn named(
        &mut self,
        name: &str,
        args: &[Ty],
        way: Way,
        doubts: &mut Vec<Doubt>,
    ) -> Result<Type, Reason> {
        match (name, args) {
            ("string", _) => return Ok(Type::String),
            ("number", _) => return Ok(Type::Float),
            ("boolean" | "true" | "false", _) => return Ok(Type::Bool),
            ("bigint", _) => {
                doubts.push(Doubt::new("Do 64 bits hold every number?", "The package has `bigint`, which has no limit. A larger one from it stops the program."));
                return Ok(Type::Int(Int::Int64));
            }
            ("any" | "unknown" | "object" | "never" | "symbol", _) => return Err(ANY),
            ("Uint8Array" | "Uint8ClampedArray", _) => return Ok(Type::Bytes),
            ("Array" | "ReadonlyArray", [of]) => {
                return Ok(self.ty(of, way, Place::Field, doubts)?.list());
            }
            ("Set" | "ReadonlySet", [of]) => {
                return Ok(Type::Set(Box::new(self.ty(
                    of,
                    way,
                    Place::Field,
                    doubts,
                )?)));
            }
            ("Map" | "ReadonlyMap", [key, value]) => {
                let key = self.ty(key, way, Place::Field, doubts)?;
                return Ok(Type::Map(
                    Box::new(key),
                    Box::new(self.ty(value, way, Place::Field, doubts)?),
                ));
            }
            _ => {}
        }
        if let Some((name, _)) = self.types.get(name) {
            return Ok(Type::Named(name.clone()));
        }
        if let Some(reason) = self.all.refused.get(name) {
            return Err(reason);
        }
        let Some(decl) = self.all.decls.get(name).copied() else {
            if !BUILT_IN.contains(&name) {
                return Err(UNKNOWN);
            }
            // `Date` alone would look like something of Mosaic's own.
            let docs = format!("JavaScript's `{name}`.");
            return Ok(self.handle(name, name, &format!("Js{name}"), docs));
        };
        let docs = self.docs(&decl.docs);
        match &decl.kind {
            DeclKind::Class(_) => Ok(self.class_handle(name, docs)),
            DeclKind::Interface(object) if is_data(object) => self.data(name, object, docs),
            DeclKind::Interface(_) => Ok(self.class_handle(name, docs)),
            DeclKind::Alias(_, Ty::Object(members)) => {
                let object = Object {
                    generics: Vec::new(),
                    extends: Vec::new(),
                    members: members.clone(),
                };
                if is_data(&object) {
                    self.data(name, &object, docs)
                } else {
                    Ok(self.class_handle(name, docs))
                }
            }
            DeclKind::Alias(_, Ty::Union(parts)) if let Some(cases) = texts(parts) => {
                Ok(self.cases(name, cases, docs))
            }
            DeclKind::Enum(values)
                if let Some(cases) = values.iter().cloned().collect::<Option<Vec<_>>>() =>
            {
                Ok(self.cases(name, cases, docs))
            }
            DeclKind::Alias(generics, of) => {
                // An alias of itself would never end: `type A = A[]`.
                self.types
                    .insert(name.to_owned(), (String::new(), Named::Struct));
                let made = self.ty(&limited(of, generics), way, Place::Param, doubts);
                self.types.remove(name);
                made
            }
            DeclKind::Enum(_) | DeclKind::Other | DeclKind::Func(_) | DeclKind::Const(_) => {
                Err(MIXED)
            }
        }
    }

    /// A handle for a class or an interface of the file.
    fn class_handle(&mut self, inside: &str, docs: String) -> Type {
        // Files that were put together have `Map$1 as Map`.
        let exports = &self.all.file.exports;
        let is_it = |it: &&Export| it.from == inside && it.file.is_none() && it.name != "default";
        let outside = exports.iter().find(is_it).map_or(inside, |it| &it.name);
        self.handle(inside, outside, outside, docs)
    }

    /// Adds a handle: its names in the file and for others, and the one to use here if it is free.
    fn handle(&mut self, inside: &str, foreign: &str, wanted: &str, docs: String) -> Type {
        let name = self.names.ty(wanted);
        self.types
            .insert(inside.to_owned(), (name.clone(), Named::Handle));
        let kind = ItemKind::Handle(Handle {
            name: name.clone(),
            foreign: foreign.to_owned(),
            close: None,
        });
        self.items.push(kind.item().docs(docs));
        Type::Named(name)
    }

    /// An enum, or `string` if one of its values can't be the name of a case.
    fn cases(&mut self, foreign: &str, cases: Vec<String>, docs: String) -> Type {
        if !cases.iter().all(|case| is_case(case)) {
            return Type::String;
        }
        let name = self.names.ty(foreign);
        self.types
            .insert(foreign.to_owned(), (name.clone(), Named::Enum));
        self.enums.push(Enum {
            name: name.clone(),
            cases,
            docs,
        });
        Type::Named(name)
    }

    /// An object that is only data.
    fn data(&mut self, foreign: &str, object: &Object, docs: String) -> Result<Type, Reason> {
        let name = self.names.ty(foreign);
        // Its fields can have lists of it.
        self.types
            .insert(foreign.to_owned(), (name.clone(), Named::Struct));
        let mut fields = Vec::new();
        for member in &object.members {
            let MemberKind::Property(ty) = &member.kind else {
                continue;
            };
            let mut doubts = Vec::new();
            let made = if is_usable(&member.name) {
                self.ty(
                    &limited(ty, &object.generics),
                    Way::In,
                    Place::Field,
                    &mut doubts,
                )
            } else {
                Err("has a name that Mosaic has something else for")
            };
            match made {
                Ok(ty) => {
                    let ty = if member.is_optional {
                        ty.optional()
                    } else {
                        ty
                    };
                    let can_leave_out = matches!(ty, Type::Optional(_));
                    fields.push(Field {
                        name: member.name.clone(),
                        ty,
                        can_leave_out,
                        docs: self.docs(&member.docs),
                    });
                }
                Err(reason) if member.is_optional => {
                    self.leave_out(&format!("{foreign}.{}", member.name), reason)
                }
                Err(reason) => {
                    self.refused.push((foreign.to_owned(), reason));
                    return Err(reason);
                }
            }
        }
        if fields.is_empty() {
            self.refused.push((foreign.to_owned(), ANY));
            return Err(ANY);
        }
        let kind = ItemKind::Struct(Struct {
            name: name.clone(),
            fields,
        });
        self.items.push(kind.item().docs(docs));
        Ok(Type::Named(name))
    }
}

/// "`Map`" for `{@link Map}`, and "the map" for `{@link Map | the map}`.
fn unlinked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, link)) = rest.split_once("{@link") {
        let Some((inside, after)) = link.split_once('}') else {
            break;
        };
        out.push_str(before);
        // `{@linkcode Map}`
        let inside = inside
            .trim_start_matches(|c: char| c.is_ascii_lowercase())
            .trim();
        match inside.split_once(['|', ' ']) {
            Some((_, words)) => out.push_str(words.trim_start_matches('|').trim()),
            None => {
                out.push('`');
                out.push_str(inside);
                out.push('`');
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// A function that is almost there.
struct Made {
    params: Vec<Param>,
    result: Type,
    effect: Effect,
    doubts: Vec<Doubt>,
    /// Whether the last parameter is a list whose items are separate arguments in JavaScript.
    has_rest: bool,
}

impl Made {
    /// `(a, b) => callee(a, ...b)`
    fn call(&self, callee: &str) -> String {
        self.call_with(callee, 0)
    }

    /// The same, where the first parameters are only in `callee`.
    fn call_with(&self, callee: &str, skipped: usize) -> String {
        let names: Vec<&str> = self
            .params
            .iter()
            .map(|param| param.name.as_str())
            .collect();
        let mut args = names[skipped..].join(", ");
        if self.has_rest
            && let Some(last) = names.last()
        {
            args.insert_str(args.len() - last.len(), "...");
        }
        format!("({}) => {callee}({args})", names.join(", "))
    }

    fn func(&self, name: String, foreign: Option<String>) -> model::Func {
        model::Func {
            name,
            foreign,
            params: self.params.clone(),
            result: self.result.clone(),
            effect: self.effect.clone(),
        }
    }
}

/// `(a) => { b(a) }` for `(a) => b(a)`, so that nothing comes back.
fn braced(call: &str) -> String {
    call.split_once(" => ").map_or_else(
        || call.to_owned(),
        |(params, call)| format!("{params} => {{ {call} }}"),
    )
}

/// Whether `a.name` works.
fn is_word(name: &str) -> bool {
    name.chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// Whether an object has properties only, and all of them are written here.
fn is_data(object: &Object) -> bool {
    let is_property = |member: &Member| matches!(member.kind, MemberKind::Property(_));
    object.extends.is_empty()
        && !object.members.is_empty()
        && object.members.iter().all(is_property)
}

/// The values of `"a" | "b"`.
fn texts(parts: &[Ty]) -> Option<Vec<String>> {
    let text = |ty: &Ty| {
        if let Ty::Text(text) = ty {
            Some(text.clone())
        } else {
            None
        }
    };
    parts.iter().map(text).collect()
}

/// A type in which the names of generics are their limits: `T extends string` is `string`, and `T` is `unknown`.
fn limited(ty: &Ty, generics: &[Generic]) -> Ty {
    if generics.is_empty() {
        return ty.clone();
    }
    let all = |parts: &[Ty]| parts.iter().map(|part| limited(part, generics)).collect();
    match ty {
        Ty::Name(name, args) if args.is_empty() => {
            match generics.iter().find(|it| it.name == *name) {
                Some(it) => it
                    .limit
                    .clone()
                    .unwrap_or_else(|| Ty::Name("unknown".into(), Vec::new())),
                None => ty.clone(),
            }
        }
        Ty::Name(name, args) => Ty::Name(name.clone(), all(args)),
        Ty::Array(of) => Ty::Array(Box::new(limited(of, generics))),
        Ty::Tuple(parts) => Ty::Tuple(all(parts)),
        Ty::Union(parts) => Ty::Union(all(parts)),
        Ty::Intersection(parts) => Ty::Intersection(all(parts)),
        Ty::Func(sig) => {
            let mut sig = sig.clone();
            for param in &mut sig.params {
                param.ty = limited(&param.ty, generics);
            }
            sig.result = limited(&sig.result, generics);
            Ty::Func(sig)
        }
        Ty::Text(_) | Ty::Number(_) | Ty::Object(_) | Ty::Computed => ty.clone(),
    }
}
