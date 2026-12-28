//! Names of other modules: in imports, and for code that doesn't import them yet.

use std::collections::{BTreeMap, HashSet};

use mosaic_base::{FileId, Span, Symbol};
use mosaic_check::{Project, add_import};
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::{Ident, Item, ItemKind};
use mosaic_tools::declarations::first_sentence;

use super::entry::{Entry, Kind};
use crate::declared::name_of;
use crate::fuzzy;

/// The parts that an import can go on with after `before`.
pub fn paths(project: &Project, own: FileId, before: &[Symbol]) -> Vec<Entry> {
    // Whether a path is a module, or only a folder of some.
    let mut found: BTreeMap<String, (bool, Option<FileId>)> = BTreeMap::new();
    for file in project.files().filter(|file| *file != own) {
        let Some(path) = project.path_from(file, own) else {
            continue;
        };
        let mut parts = path.split('.');
        if !before
            .iter()
            .all(|part| parts.next() == Some(part.as_str()))
        {
            continue;
        }
        let Some(next) = parts.next() else {
            continue;
        };
        let entry = found.entry(next.to_owned()).or_default();
        if parts.next().is_none() {
            *entry = (true, Some(file));
        }
    }
    if before.is_empty() {
        for name in ["json", "url"] {
            found.entry(name.into()).or_insert((true, None));
        }
    }
    let entries = found.into_iter().map(|(name, (is_module, file))| {
        let kind = if is_module {
            Kind::Module
        } else {
            Kind::Folder
        };
        let mut entry = Entry::new(name, kind, 0);
        let docs = file.and_then(|file| project.parsed(file).module.docs.clone());
        entry.docs = docs.map(|docs| docs.trim().to_owned());
        entry
    });
    entries.collect()
}

/// What can be imported from a module, except for what is imported from it already.
pub fn names(project: &Project, own: FileId, path: &[Symbol], at: Span) -> Vec<Entry> {
    let path: Vec<&str> = path.iter().map(|part| part.as_str()).collect();
    let path = path.join(".");
    let mut files = project.files();
    let file = files.find(|file| {
        *file != own && project.path_from(*file, own).as_deref() == Some(path.as_str())
    });
    let Some(file) = file else {
        return Vec::new();
    };
    let mut given = HashSet::new();
    for item in &project.parsed(own).module.items {
        if let ItemKind::Import(import) = &item.kind {
            let names = import.names.iter().flatten().map(|name| name.name);
            given.extend(names.filter(|name| name.span != at).map(|name| name.name));
        }
    }
    let exported = exported(project, file).filter(|(name, _)| !given.contains(&name.name));
    let entries = exported.map(|(name, item)| {
        let mut entry = Entry::new(name.name.as_str(), kind_of(item), 0);
        entry.docs = item.docs.as_deref().map(|docs| docs.trim().to_owned());
        entry
    });
    entries.collect()
}

fn exported(project: &Project, file: FileId) -> impl Iterator<Item = (Ident, &Item)> {
    let items = project.parsed(file).module.items.iter();
    let items = items.filter(|item| item.exported);
    items.filter_map(|item| Some((name_of(item)?, item)))
}

fn kind_of(item: &Item) -> Kind {
    match &item.kind {
        ItemKind::Func(_) | ItemKind::Kernel(_) => Kind::Function,
        ItemKind::Const(_) => Kind::Constant,
        ItemKind::Struct(_) | ItemKind::Alias(_) | ItemKind::IntrinsicType(..) => Kind::Struct,
        ItemKind::Enum(_) => Kind::Enum,
        ItemKind::Trait(_) => Kind::Interface,
        ItemKind::Service(_) | ItemKind::Context(_) => Kind::Module,
        _ => Kind::Class,
    }
}

/// What a name from another module has to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wanted {
    Value,
    View,
    Type,
    Trait,
    Service,
    /// A template or gesture.
    Used,
}

impl Wanted {
    fn accepts(self, item: &Item) -> bool {
        let is_view = matches!(
            item.kind,
            ItemKind::Component(_)
                | ItemKind::Layout(_)
                | ItemKind::Draw(_)
                | ItemKind::Platform(_)
        );
        let is_type = matches!(
            item.kind,
            ItemKind::Struct(_)
                | ItemKind::Enum(_)
                | ItemKind::Alias(_)
                | ItemKind::IntrinsicType(..)
        );
        match self {
            Self::Value | Self::View => {
                is_view
                    || is_type
                    || matches!(
                        item.kind,
                        ItemKind::Func(_)
                            | ItemKind::Const(_)
                            | ItemKind::Kernel(_)
                            | ItemKind::Theme(_)
                    )
            }
            Self::Type => is_type,
            Self::Trait => matches!(item.kind, ItemKind::Trait(_) | ItemKind::Service(_)),
            Self::Service => matches!(item.kind, ItemKind::Service(_) | ItemKind::Context(_)),
            Self::Used => matches!(item.kind, ItemKind::Template(_) | ItemKind::Gesture(_)),
        }
    }
}

/// Something of another module that fits what is typed.
pub struct Found<'a> {
    pub name: Ident,
    pub item: &'a Item,
    pub path: String,
}

/// Names of other modules that aren't known in this one.
pub fn elsewhere<'a>(
    project: &'a Project,
    own: FileId,
    typed: &str,
    wanted: Wanted,
    known: &HashSet<Symbol>,
) -> Vec<Found<'a>> {
    let mut found = Vec::new();
    for file in project.files() {
        if file == own || project.is_std(file) {
            continue;
        }
        let mut path = None;
        for (name, item) in exported(project, file) {
            let fits = wanted.accepts(item) && !known.contains(&name.name);
            if !fits || fuzzy::score(typed, name.name.as_str()).is_none() {
                continue;
            }
            let path = path.get_or_insert_with(|| project.path_from(file, own));
            if let Some(path) = path {
                found.push(Found {
                    name,
                    item,
                    path: path.clone(),
                });
            }
        }
    }
    found
}

/// An entry that also imports what it names.
pub fn with_import(document: &Parsed, text: &str, found: &Found, file: FileId) -> Entry {
    let mut entry = Entry::new(found.name.name.as_str(), kind_of(found.item), 60);
    entry.detail.clone_from(&found.path);
    let docs = found.item.docs.as_deref().unwrap_or_default();
    let head = format!("From `{}`", found.path);
    entry.docs = Some(match docs.trim() {
        "" => head,
        docs => format!("{}\n\n{head}", first_sentence(docs)),
    });
    let edit = add_import(text, document, file, &found.path, found.name.name.as_str());
    entry.import = Some((edit.span, edit.text, found.path.clone()));
    entry
}
