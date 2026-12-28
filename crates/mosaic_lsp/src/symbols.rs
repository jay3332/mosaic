//! What is declared in a document or in a package.

use std::sync::atomic::AtomicBool;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_syntax::ast::{
    Case, ExternItem, Field, Func, Ident, Item, ItemKind, Member, MemberKind, Param, ThemeEntry,
    TraitMember, TypeMember,
};

use crate::answers::Answers;
use crate::declared::name_of;
use crate::fuzzy;
use crate::packages::Package;
use crate::protocol::{Reply, range};
use crate::question::Question;

/// The most symbols of a package in one answer. Nobody reads more, and a longer question finds the others.
const MOST: usize = 400;

/// The numbers of the protocol.
mod kind {
    pub const MODULE: u32 = 2;
    pub const NAMESPACE: u32 = 3;
    pub const CLASS: u32 = 5;
    pub const METHOD: u32 = 6;
    pub const PROPERTY: u32 = 7;
    pub const FIELD: u32 = 8;
    pub const ENUM: u32 = 10;
    pub const INTERFACE: u32 = 11;
    pub const FUNCTION: u32 = 12;
    pub const VARIABLE: u32 = 13;
    pub const CONSTANT: u32 = 14;
    pub const ENUM_CASE: u32 = 22;
    pub const STRUCT: u32 = 23;
    pub const EVENT: u32 = 24;
}

struct Symbol {
    name: String,
    kind: u32,
    whole: Span,
    /// The name in the source.
    at: Span,
    parts: Vec<Symbol>,
}

impl Symbol {
    fn new(name: &Ident, kind: u32, whole: Span) -> Self {
        Self {
            name: name.name.to_string(),
            kind,
            whole: whole.to(name.span),
            at: name.span,
            parts: Vec::new(),
        }
    }
}

/// Answers `textDocument/documentSymbol`.
pub fn of_document(question: &Question) -> Reply {
    let items = question.parsed().module.items.iter();
    let symbols: Vec<Symbol> = items.flat_map(symbols_of).collect();
    let file = question.source();
    let mut out = Vec::new();
    if question.client.nested_symbols {
        out.extend(symbols.iter().map(|symbol| nested(symbol, file)));
    } else {
        for symbol in &symbols {
            flat(symbol, None, question, &mut out);
        }
    }
    Ok(out.into())
}

fn nested(symbol: &Symbol, file: &mosaic_base::source::SourceFile) -> Json {
    let parts = symbol.parts.iter().map(|part| nested(part, file));
    obj! {
        "name" => symbol.name.as_str(),
        "kind" => symbol.kind,
        "range" => range(file, symbol.whole),
        "selectionRange" => range(file, symbol.at),
        "children" => Json::Arr(parts.collect()),
    }
}

fn flat(symbol: &Symbol, around: Option<&str>, question: &Question, out: &mut Vec<Json>) {
    out.push(obj! {
        "name" => symbol.name.as_str(),
        "kind" => symbol.kind,
        "location" => question.location(symbol.whole).unwrap_or_default(),
        "containerName" => around.map_or(Json::Null, Json::from),
    });
    let name = symbol.name.as_str();
    symbol
        .parts
        .iter()
        .for_each(|part| flat(part, Some(name), question, out));
}

fn symbols_of(item: &Item) -> Vec<Symbol> {
    let one = |kind: u32, parts: Vec<Symbol>| {
        let name = name_of(item);
        let symbol = name.map(|name| Symbol {
            parts,
            ..Symbol::new(&name, kind, item.span)
        });
        symbol.into_iter().collect()
    };
    match &item.kind {
        ItemKind::Import(_) => Vec::new(),
        ItemKind::Const(_) => one(kind::CONSTANT, Vec::new()),
        ItemKind::Func(_) | ItemKind::Kernel(_) => one(kind::FUNCTION, Vec::new()),
        ItemKind::Struct(it) => {
            let mut parts = fields(&it.fields);
            parts.extend(it.members.iter().map(type_member));
            one(kind::STRUCT, parts)
        }
        ItemKind::Enum(it) => {
            let mut parts = cases(&it.cases);
            parts.extend(it.members.iter().map(type_member));
            one(kind::ENUM, parts)
        }
        ItemKind::Alias(_) | ItemKind::IntrinsicType(..) => one(kind::STRUCT, Vec::new()),
        ItemKind::Trait(it) => one(
            kind::INTERFACE,
            it.members.iter().map(trait_member).collect(),
        ),
        ItemKind::Extend(it) => {
            let parts = it.members.iter().map(type_member).collect();
            // It has no name of its own.
            let name = type_name(&it.ty);
            let symbol = name.map(|name| Symbol {
                name: format!("extend {}", name.name),
                parts,
                ..Symbol::new(&name, kind::NAMESPACE, item.span)
            });
            symbol.into_iter().collect()
        }
        ItemKind::Component(it) => one(kind::CLASS, it.members.iter().filter_map(member).collect()),
        ItemKind::Platform(it) => one(kind::CLASS, it.members.iter().filter_map(member).collect()),
        ItemKind::Service(it) => one(kind::MODULE, it.members.iter().filter_map(member).collect()),
        ItemKind::Layout(it) | ItemKind::Draw(it) => {
            let mut parts = properties(&it.params);
            parts.extend(it.funcs.iter().map(method));
            one(kind::CLASS, parts)
        }
        ItemKind::Gesture(it) => {
            let mut parts = properties(&it.params);
            parts.extend(it.members.iter().filter_map(member));
            parts.extend(it.phases.iter().map(|phase| {
                let last = phase.handlers.last().map(|handler| handler.span);
                Symbol {
                    name: format!("when {}", phase.name.name),
                    ..Symbol::new(&phase.name, kind::METHOD, last.unwrap_or(phase.name.span))
                }
            }));
            one(kind::CLASS, parts)
        }
        ItemKind::Template(_) | ItemKind::Context(_) => one(kind::VARIABLE, Vec::new()),
        ItemKind::Theme(it) => one(
            kind::NAMESPACE,
            it.entries.iter().filter_map(entry).collect(),
        ),
        ItemKind::App(it) => {
            let settings = it.settings.iter();
            let mut parts: Vec<Symbol> = settings
                .map(|(name, value)| Symbol::new(name, kind::PROPERTY, value.span))
                .collect();
            let windows = it.windows.iter();
            parts.extend(windows.map(|w| Symbol::new(&w.name, kind::CLASS, w.body.span)));
            one(kind::MODULE, parts)
        }
        ItemKind::Extern(it) => it
            .items
            .iter()
            .map(|one| match one {
                ExternItem::Type { name, .. } => Symbol::new(name, kind::STRUCT, name.span),
                ExternItem::Struct(_, it) => Symbol {
                    parts: fields(&it.fields),
                    ..Symbol::new(&it.name, kind::STRUCT, it.name.span)
                },
                ExternItem::Enum(_, it) => Symbol {
                    parts: cases(&it.cases),
                    ..Symbol::new(&it.name, kind::ENUM, it.name.span)
                },
                ExternItem::Const(_, name, ty) => Symbol::new(name, kind::CONSTANT, ty.span),
                ExternItem::Func(func, _) => Symbol::new(&func.name, kind::FUNCTION, func.span),
            })
            .collect(),
        ItemKind::Test(it) => {
            let name = &it.name;
            vec![Symbol {
                name: format!("test \"{}\"", name.value),
                kind: kind::FUNCTION,
                whole: item.span,
                at: name.span,
                parts: Vec::new(),
            }]
        }
        ItemKind::Explore(it) => {
            let name = it.target.parts.last();
            let symbol = name.map(|name| Symbol {
                name: format!("explore {}", name.name),
                ..Symbol::new(name, kind::FUNCTION, item.span)
            });
            symbol.into_iter().collect()
        }
    }
}

fn type_name(ty: &mosaic_syntax::ast::Type) -> Option<Ident> {
    match &ty.kind {
        mosaic_syntax::ast::TypeKind::Named(path, _) => path.parts.last().copied(),
        _ => None,
    }
}

fn fields(fields: &[Field]) -> Vec<Symbol> {
    let one = |field: &Field| Symbol::new(&field.name, kind::FIELD, field.ty.span);
    fields.iter().map(one).collect()
}

fn cases(cases: &[Case]) -> Vec<Symbol> {
    let one = |case: &Case| Symbol::new(&case.name, kind::ENUM_CASE, case.name.span);
    cases.iter().map(one).collect()
}

fn properties(params: &[Param]) -> Vec<Symbol> {
    let one = |param: &Param| Symbol::new(&param.name, kind::PROPERTY, param.name.span);
    params.iter().map(one).collect()
}

fn method(func: &Func) -> Symbol {
    Symbol::new(&func.name, kind::METHOD, func.span)
}

fn type_member(member: &TypeMember) -> Symbol {
    match member {
        TypeMember::Const { decl: it, .. } => Symbol::new(&it.name, kind::CONSTANT, it.value.span),
        TypeMember::Computed {
            name, ty, value, ..
        } => Symbol::new(
            name,
            kind::PROPERTY,
            value.as_ref().map_or(ty.span, |v| v.span),
        ),
        TypeMember::Func(func) => method(func),
        TypeMember::Type { name, ty, .. } => Symbol::new(name, kind::CLASS, ty.span),
    }
}

fn trait_member(member: &TraitMember) -> Symbol {
    match member {
        TraitMember::Type(of) => Symbol::new(&of.name, kind::CLASS, of.name.span),
        TraitMember::Const(of) => Symbol::new(&of.name, kind::CONSTANT, of.ty.span),
        TraitMember::Func(func) => method(func),
    }
}

fn member(member: &Member) -> Option<Symbol> {
    let (name, kind) = match &member.kind {
        MemberKind::Property(param) => (&param.name, kind::PROPERTY),
        MemberKind::Event { name, .. } => (name, kind::EVENT),
        MemberKind::State(it) => (&it.name, kind::VARIABLE),
        MemberKind::Computed { decl, .. } => (&decl.name, kind::PROPERTY),
        MemberKind::Open {
            is_computed, name, ..
        } => match is_computed {
            true => (name, kind::PROPERTY),
            false => (name, kind::VARIABLE),
        },
        MemberKind::Func(func) => (&func.name, kind::METHOD),
        _ => return None,
    };
    Some(Symbol::new(name, kind, member.span))
}

fn entry(entry: &ThemeEntry) -> Option<Symbol> {
    Some(match entry {
        ThemeEntry::Group(name, entries) => {
            let parts: Vec<Symbol> = entries.iter().filter_map(self::entry).collect();
            let end = parts.last().map_or(name.span, |part| part.whole);
            Symbol {
                parts,
                ..Symbol::new(name, kind::NAMESPACE, end)
            }
        }
        ThemeEntry::Token(token) => Symbol::new(&token.name, kind::CONSTANT, token.value.span),
        ThemeEntry::Func(func) => method(func),
        ThemeEntry::Use(..) => return None,
    })
}

/// Answers `workspace/symbol`.
pub fn of_workspace(server: &Answers, params: &Json, stop: &AtomicBool) -> Reply {
    let query = params.get("query").and_then(Json::as_str).unwrap_or("");
    let mut found: Vec<(i32, Json)> = Vec::new();
    let packages = &server.packages;
    for package in packages.iter() {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(crate::protocol::Problem::Canceled);
        }
        for (score, symbol, module) in symbols_in(package, query) {
            let Some(uri) = packages.uri(package, symbol.at.file) else {
                continue;
            };
            let file = package.project().sources().file(symbol.at.file);
            let shown = obj! {
                "name" => symbol.name.as_str(),
                "kind" => symbol.kind,
                "location" => obj! { "uri" => uri, "range" => range(file, symbol.at) },
                "containerName" => module,
            };
            // A package can be open by itself and as a part of another.
            if !found.iter().any(|(_, other)| *other == shown) {
                found.push((score, shown));
            }
        }
    }
    found.sort_by_key(|(score, _)| -score);
    found.truncate(MOST);
    Ok(Json::Arr(
        found.into_iter().map(|(_, shown)| shown).collect(),
    ))
}

/// The best symbols of a package for a question.
fn symbols_in(package: &Package, query: &str) -> Vec<(i32, Symbol, String)> {
    let project = package.project();
    let mut names: Vec<(i32, &Item, Option<Ident>)> = Vec::new();
    for file in project.files().filter(|file| !project.is_std(*file)) {
        for item in &project.parsed(file).module.items {
            let own = name_of(item);
            if let Some(score) = own.and_then(|own| fuzzy::score(query, own.name.as_str())) {
                names.push((score, item, None));
            }
            // Members only when something is asked for: there are many.
            if !query.is_empty() {
                members_of(item, &mut |name| {
                    if let Some(score) = fuzzy::score(query, name.name.as_str()) {
                        names.push((score - 20, item, Some(name)));
                    }
                });
            }
        }
    }
    names.sort_by_key(|(score, item, name)| {
        let span = name.map_or(item.span, |name| name.span);
        (-score, span.file, span.start)
    });
    names.truncate(MOST);
    let found = names.into_iter().filter_map(|(score, item, name)| {
        let whole = symbols_of(item).into_iter().next()?;
        let path = &project.sources().file(item.span.file).path;
        let Some(name) = name else {
            return Some((score, whole, path.clone()));
        };
        let around = whole.name.clone();
        let mut todo = whole.parts;
        while let Some(part) = todo.pop() {
            if part.at == name.span {
                return Some((score, part, around));
            }
            todo.extend(part.parts);
        }
        None
    });
    found.collect()
}

fn members_of(item: &Item, found: &mut dyn FnMut(Ident)) {
    let type_member = |member: &TypeMember| match member {
        TypeMember::Const { decl: it, .. } => it.name,
        TypeMember::Computed { name, .. } | TypeMember::Type { name, .. } => *name,
        TypeMember::Func(func) => func.name,
    };
    match &item.kind {
        ItemKind::Struct(it) => {
            it.fields.iter().for_each(|field| found(field.name));
            it.members
                .iter()
                .for_each(|member| found(type_member(member)));
        }
        ItemKind::Enum(it) => {
            it.cases.iter().for_each(|case| found(case.name));
            it.members
                .iter()
                .for_each(|member| found(type_member(member)));
        }
        ItemKind::Extend(it) => it
            .members
            .iter()
            .for_each(|member| found(type_member(member))),
        ItemKind::Trait(it) => it.members.iter().for_each(|member| found(member.name())),
        ItemKind::Component(it) => components(&it.members, found),
        ItemKind::Service(it) => components(&it.members, found),
        _ => {}
    }
}

fn components(members: &[Member], found: &mut dyn FnMut(Ident)) {
    for member in members {
        match &member.kind {
            MemberKind::Property(param) => found(param.name),
            MemberKind::Event { name, .. } => found(*name),
            MemberKind::State(it) => found(it.name),
            MemberKind::Computed { decl, .. } => found(decl.name),
            MemberKind::Open { name, .. } => found(*name),
            MemberKind::Func(func) => found(func.name),
            _ => {}
        }
    }
}
