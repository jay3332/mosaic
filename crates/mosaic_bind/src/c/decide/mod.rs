//! Decides what a C library looks like in Mosaic. The README says why.
//!
//! Every function of the library is decided, whether somebody has asked for it or not. So what a function looks like never
//! depends on what else is wanted.

mod constants;
mod enums;
mod handles;
mod naming;
mod signature;
mod structs;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::comments::Sources;
use super::known::Known;
use super::lexer::At;
use super::tree::{Header, Kind, Sizes, Ty, Unread};
use super::value::Value;
use crate::docs::{Docs, tidy};
use crate::model::{
    Doubt, Func, Group, Helper, Int, Item, ItemKind, LeftOut, Library, Origin, Param, Pass, Type,
};
use crate::names::{self, Names};
use crate::options::COptions;
use crate::problem::Problem;
use handles::{Key, Used};
use naming::Naming;

/// Whole numbers that have the same size everywhere, unlike `long` behind them.
const FIXED: &[(&str, Int)] = &[
    ("int8_t", Int::Int8),
    ("int16_t", Int::Int16),
    ("int32_t", Int::Int32),
    ("int64_t", Int::Int64),
    ("uint8_t", Int::Uint8),
    ("uint16_t", Int::Uint16),
    ("uint32_t", Int::Uint32),
    ("uint64_t", Int::Uint64),
];

/// Whole numbers with the size of an address.
const ADDRESSES: &[&str] = &["size_t", "ssize_t", "ptrdiff_t", "intptr_t", "uintptr_t"];

/// What the reader has found, and what somebody wants of it.
pub(super) struct Input<'h> {
    pub header: &'h str,
    pub options: &'h COptions,
    pub tree: &'h Header<'h>,
    /// The files whose declarations are those of the library.
    pub own: &'h BTreeSet<u32>,
    /// Its functions.
    pub known: &'h [Known<'h>],
    /// What its macros stand for.
    pub values: Vec<(&'h str, At, Value<'h>)>,
    /// Its macros that are no constants, with the reason: `SDL_LoadBMP(file)` takes arguments.
    pub others: Vec<(&'h str, &'static str)>,
    pub sources: Sources,
}

/// Why something is left out, going on from its name.
type Reason = String;

/// A function that can be declared.
struct Declared<'h> {
    /// Its place in the header.
    index: usize,
    /// Its name in C.
    foreign: &'h str,
    item: Item,
}

pub(super) struct Decide<'h> {
    header: &'h str,
    options: &'h COptions,
    tree: &'h Header<'h>,
    own: &'h BTreeSet<u32>,
    known: &'h [Known<'h>],
    values: Vec<(&'h str, At, Value<'h>)>,
    others: Vec<(&'h str, &'static str)>,
    sources: Sources,
    names: Names,
    /// What the names of most functions begin with: `lua`.
    prefix: String,
    naming: Naming<'h>,
    /// Names in Mosaic, by those in C.
    funcs: HashMap<&'h str, String>,
    /// Pointers to structs whose fields are known, and names for `void *`, that are handles: the library gives them and
    /// takes them.
    made: HashSet<Key<'h>>,
    /// The functions that take or give a handle.
    touching: HashMap<Key<'h>, Vec<&'h Known<'h>>>,
    /// Functions whose names are macros for something else, as in sqlite3ext.h.
    hidden: HashSet<&'h str>,
    handles: BTreeMap<Key<'h>, Used<'h>>,
    /// Handles in the order of their first use.
    order: Vec<Key<'h>>,
    /// Structs that cross the border by value, or `None` for those that can't.
    structs: BTreeMap<&'h str, Option<Item>>,
    /// Enums that are one in Mosaic too, by their index: the names in C and in Mosaic.
    enums: HashMap<usize, (&'h str, String)>,
    /// Functions with `long`.
    with_long: Vec<&'h str>,
}

impl<'h> Decide<'h> {
    pub(super) fn new(input: Input<'h>) -> Self {
        let mut decide = Self {
            header: input.header,
            options: input.options,
            tree: input.tree,
            own: input.own,
            known: input.known,
            values: input.values,
            others: input.others,
            sources: input.sources,
            names: Names::new(input.header),
            prefix: prefix(input.known),
            naming: Naming::default(),
            funcs: HashMap::new(),
            made: HashSet::new(),
            touching: HashMap::new(),
            hidden: hidden(input.tree),
            handles: BTreeMap::new(),
            order: Vec::new(),
            structs: BTreeMap::new(),
            enums: HashMap::new(),
            with_long: Vec::new(),
        };
        decide.find_made();
        decide.touching = decide.find_touching();
        decide.naming = decide.usual_names();
        decide
    }

    pub(super) fn library(mut self) -> (Library, Vec<Problem>) {
        let mut library = Library::new(Origin::C {
            header: self.header.to_owned(),
            link: self.options.link.clone(),
        });
        library.docs = format!("Declarations for `{}`.", self.header);
        let mut left_out: Vec<LeftOut> = Vec::new();
        self.name_enums();
        // Constants can't get another name, functions can.
        let constants = self.constants(&mut left_out);
        for known in self.known {
            let name = known.func.name;
            let given = self.names.function(name);
            self.funcs.insert(name, given);
        }
        let mut funcs: Vec<Declared<'h>> = Vec::new();
        for (index, known) in self.known.iter().enumerate() {
            let foreign = known.func.name;
            match self.func(known) {
                Ok(items) => funcs.extend(items.into_iter().map(|item| Declared {
                    index,
                    foreign,
                    item,
                })),
                Err(reason) => left_out.push(LeftOut {
                    name: foreign.to_owned(),
                    reason,
                }),
            }
        }
        // `sqlite3_free(void *)` takes a text once it is known that others give one.
        for (index, known) in self.known.iter().enumerate() {
            let foreign = known.func.name;
            if let Some(text) = self
                .handles
                .get(&Key::Text(foreign))
                .map(|used| used.name.clone())
            {
                left_out.retain(|it| it.name != foreign);
                funcs.retain(|it| it.index != index);
                funcs.push(Declared {
                    index,
                    foreign,
                    item: self.frees(known, text),
                });
            }
        }
        let is_shown = |it: &&Unread<'_>| !it.is_typedef && !it.name.is_empty();
        for it in self.unread().filter(is_shown) {
            left_out.push(LeftOut {
                name: it.name.to_owned(),
                reason: match it.no_type {
                    Some(ty) => format!("needs `{ty}`, which nothing declares"),
                    None => "is written in a way that isn't understood".to_owned(),
                },
            });
        }
        funcs.sort_by_key(|it| it.index);
        let is_all = self.options.wanted.only.is_empty();
        let mut given = BTreeSet::new();
        if is_all {
            given = self.leave_out_unreachable(&constants, &mut funcs, &mut left_out);
        }
        let wanted: HashSet<&str> = funcs
            .iter()
            .map(|it| it.foreign)
            .filter(|name| self.wants(name))
            .collect();
        let used = |funcs: &[Declared<'_>], wanted: &HashSet<&str>| {
            let mut names = BTreeSet::new();
            let items = funcs.iter().filter(|it| wanted.contains(it.foreign));
            items.for_each(|it| types_of(&it.item, &mut names));
            names
        };
        let mut types = used(&funcs, &wanted);
        for item in constants.iter().flat_map(|group| &group.items) {
            types_of(item, &mut types);
        }
        let (handles, helpers, needed) = self.handle_items(&types, &given, &funcs, &left_out);
        // What closes a handle is needed, whether somebody has asked for it or not.
        funcs.retain(|it| wanted.contains(it.foreign) || needed.contains(it.foreign));
        self.about_long(&funcs, &mut library);
        library.groups = handles;
        library.groups.push(Group {
            title: None,
            items: std::mem::take(&mut self.structs)
                .into_values()
                .flatten()
                .collect(),
        });
        library.groups.extend(constants);
        let mut last = None;
        for it in funcs {
            let title = self.section(&self.known[it.index]);
            if last.as_ref() != Some(&title) {
                library.groups.push(Group {
                    title: (!title.is_empty()).then(|| title.clone()),
                    items: Vec::new(),
                });
            }
            if let Some(group) = library.groups.last_mut() {
                group.items.push(it.item);
            }
            last = Some(title);
        }
        library.helpers = helpers;
        left_out.retain(|it| self.wants(&it.name));
        library.left_out = left_out;
        (library, self.warnings())
    }

    /// The title of the functions around one, if there is any.
    fn section(&self, known: &Known<'h>) -> String {
        let title = known.section.as_ref().map(|text| self.title(text));
        title.unwrap_or_default()
    }

    /// Whether a name is wanted. Those that begin with `_` belong to the library itself.
    fn wants(&self, name: &str) -> bool {
        self.options.wanted.wants(name)
            && (!name.starts_with('_') || !self.options.wanted.only.is_empty())
    }

    /// Leaves out functions that nobody can call, because they need a handle that nothing gives:
    /// `sqlite3_result_int(sqlite3_context*, int)` is for functions that SQLite calls.
    fn leave_out_unreachable(
        &mut self,
        constants: &[Group],
        funcs: &mut Vec<Declared<'h>>,
        left_out: &mut Vec<LeftOut>,
    ) -> BTreeSet<String> {
        let mut given: BTreeSet<String> = BTreeSet::new();
        for item in constants.iter().flat_map(|group| &group.items) {
            types_of(item, &mut given);
        }
        let needs = |it: &Declared<'_>, given: &BTreeSet<String>| -> Option<String> {
            let ItemKind::Func(func) = &it.item.kind else {
                return None;
            };
            func.params
                .iter()
                .find_map(|param| match (&param.ty, param.pass) {
                    (Type::Named(name), Pass::In) if !given.contains(name) => Some(name.clone()),
                    _ => None,
                })
        };
        let is_handle: BTreeSet<String> = self
            .handles
            .values()
            .map(|used| used.name.clone())
            .collect();
        // A handle that much of the library needs comes from somewhere: another header, or the program itself.
        let mut lacking: BTreeMap<String, usize> = BTreeMap::new();
        loop {
            let before = given.len();
            for it in funcs.iter() {
                if needs(it, &given).is_none_or(|name| !is_handle.contains(&name)) {
                    gives(&it.item, &mut given);
                }
            }
            if given.len() > before {
                continue;
            }
            lacking.clear();
            for name in funcs
                .iter()
                .filter_map(|it| needs(it, &given))
                .filter(|name| is_handle.contains(name))
            {
                *lacking.entry(name).or_default() += 1;
            }
            let Some((name, count)) = lacking.iter().max_by_key(|(_, count)| **count) else {
                break;
            };
            if *count * 4 < self.known.len() {
                break;
            }
            given.insert(name.clone());
            if let Some(used) = self.handles.values_mut().find(|used| used.name == *name) {
                used.is_from_elsewhere = true;
            }
        }
        funcs.retain(|it| {
            let Some(name) = needs(it, &given).filter(|name| is_handle.contains(name)) else {
                return true;
            };
            let foreign = self
                .handles
                .values()
                .find(|used| used.name == name)
                .map_or("", |used| &used.foreign);
            left_out.push(LeftOut {
                name: it.foreign.to_owned(),
                reason: format!("takes a `{foreign}`, which nothing here gives"),
            });
            false
        });
        given
    }

    /// Says once for all functions that `long` isn't the same everywhere.
    fn about_long(&self, funcs: &[Declared<'_>], library: &mut Library) {
        let mut all: Vec<&str> = funcs
            .iter()
            .map(|it| it.foreign)
            .filter(|name| self.with_long.contains(name))
            .collect();
        all.dedup();
        if all.is_empty() {
            return;
        }
        let shown: Vec<String> = all.iter().take(4).map(|name| format!("`{name}`")).collect();
        let more = if all.len() > 4 {
            format!(" and {} more", all.len() - 4)
        } else {
            String::new()
        };
        let shown = format!("{}{more}", shown.join(", "));
        library.doubts.push(if self.tree.sizes.long == 64 {
            Doubt::new(
                "Is this for Windows too?",
                format!("`long` has 32 bits there: `int64` and `uint64` have to be `int` and `uint32` in {shown}."),
            )
        } else {
            Doubt::new(
                "Is this for other systems too?",
                format!("`long` has 64 bits on most: `int` and `uint32` have to be `int64` and `uint64` in {shown}."),
            )
        });
    }

    fn warnings(&self) -> Vec<Problem> {
        let tree = self.tree;
        let constants = tree
            .macros
            .iter()
            .map(|it| it.name)
            .chain(tree.values.keys().copied());
        let all: Vec<&str> = tree
            .funcs
            .iter()
            .map(|func| func.name)
            .chain(constants)
            .collect();
        let mut out = self.options.wanted.unknown(all.iter().copied());
        if let Some(define) = self.options.defines.first() {
            let name = define.split('=').next().unwrap_or(define);
            let what = format!("nothing defines `{name}` when the program is compiled");
            out.push(Problem::new(what).hint("Write a header of your own that defines it and then includes this one, and take that."));
        }
        let mut no_types = tree.no_types.iter();
        if let Some((ty, _)) = no_types.find(|(_, at)| self.own.contains(&at.file)) {
            let what = format!("nothing declares `{ty}`, which `{}` needs", self.header);
            out.push(Problem::new(what).hint("Write a header of your own that first includes what declares it and then this one, and take that."));
        }
        for (ty, close) in self
            .options
            .close
            .iter()
            .filter(|(_, close)| !close.is_empty())
        {
            if !tree.funcs.iter().any(|func| func.name == *close) {
                out.push(Problem::new(format!(
                    "the header has no function `{close}`, which should close a `{ty}`"
                )));
            }
        }
        out
    }

    /// The declarations of the library that couldn't be read.
    fn unread(&self) -> impl Iterator<Item = &'h Unread<'h>> {
        let own = self.own;
        self.tree
            .unread
            .iter()
            .filter(|it| own.contains(&it.at.file))
    }

    /// Documentation, as much as is wanted.
    fn docs(&self, text: &str) -> String {
        tidy(text, self.options.wanted.docs)
    }

    /// The type of a number, if it is one.
    fn number(&self, ty: &Ty<'_>) -> Option<Type> {
        let mut ty = ty;
        while let Kind::Named(name) = &ty.kind {
            if let Some((_, int)) = FIXED.iter().find(|(fixed, _)| fixed == name) {
                return Some(Type::Int(*int));
            }
            ty = &self.tree.typedefs.get(name)?.0;
        }
        Some(match &ty.kind {
            Kind::Bool => Type::Bool,
            Kind::Char if self.tree.sizes.is_char_unsigned => Type::Int(Int::Uint8),
            Kind::Char => Type::Int(Int::Int8),
            Kind::Int { bits, is_signed } | Kind::Long { bits, is_signed } => {
                Type::Int(Int::of(*bits, *is_signed)?)
            }
            Kind::Float { bits: 32 } => Type::Float32,
            Kind::Float { .. } => Type::Float,
            Kind::Enum(id) => self.enum_ty(*id),
            _ => return None,
        })
    }

    /// Whether a number has the very type that a pointer to it needs: that of `int64_t` for `int64`.
    fn is_exactly(&self, ty: &Ty<'_>) -> bool {
        let Sizes { is_int64_long, .. } = self.tree.sizes;
        match self.tree.bare(ty).kind {
            Kind::Long { bits: 64, .. } => is_int64_long,
            Kind::Long { .. } => false,
            Kind::Int { bits: 64, .. } => !is_int64_long,
            // Compilers disagree about pointers to enums.
            Kind::Enum(_) => false,
            _ => true,
        }
    }

    /// Whether there is a `long` in a type, whose size isn't the same everywhere.
    fn has_long(&self, ty: &Ty<'_>) -> bool {
        match &ty.kind {
            Kind::Named(name) => {
                let is_known =
                    FIXED.iter().any(|(fixed, _)| fixed == name) || ADDRESSES.contains(name);
                !is_known
                    && self
                        .tree
                        .typedefs
                        .get(name)
                        .is_some_and(|(ty, _)| self.has_long(ty))
            }
            Kind::Pointer(of) => {
                !matches!(self.tree.bare(of).kind, Kind::Func(_) | Kind::Record(_))
                    && self.has_long(of)
            }
            Kind::Long { .. } => true,
            _ => false,
        }
    }
}

/// The names of types that a declaration has.
fn types_of(item: &Item, out: &mut BTreeSet<String>) {
    match &item.kind {
        ItemKind::Const(it) => it.ty.names(out),
        ItemKind::Struct(it) => it.fields.iter().for_each(|field| field.ty.names(out)),
        ItemKind::Func(it) => {
            it.params.iter().for_each(|param| param.ty.names(out));
            it.result.names(out);
        }
        // It is there for the functions that need it.
        ItemKind::Enum(it) => _ = out.insert(it.name.clone()),
        ItemKind::Handle(_) => {}
    }
}

/// The names of types that a function gives.
fn gives(item: &Item, out: &mut BTreeSet<String>) {
    if let ItemKind::Func(it) = &item.kind {
        it.result.names(out);
        it.params
            .iter()
            .filter(|param| param.pass == Pass::Out)
            .for_each(|param| param.ty.names(out));
    }
}

/// The first part of the names of most functions.
fn prefix(known: &[Known<'_>]) -> String {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for known in known {
        if let Some(first) = parts(known.func.name).into_iter().next() {
            *counts.entry(first).or_default() += 1;
        }
    }
    let most = counts
        .into_iter()
        .find(|(_, count)| *count * 2 > known.len());
    most.map_or(String::new(), |(first, _)| first)
}

/// Parts of a name in lower case: `sdl`, `create`, `window` for `SDL_CreateWindow`.
pub(super) fn parts(name: &str) -> Vec<String> {
    let name = names::snake(name);
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Names of functions that are macros too: `#define sqlite3_free sqlite3_api->free` needs a variable that the program doesn't
/// have. Another name is fine, as in `#define gzopen gzopen64`.
fn hidden<'h>(tree: &Header<'h>) -> HashSet<&'h str> {
    let funcs: HashSet<&str> = tree.funcs.iter().map(|func| func.name).collect();
    let is_name = |text: &str| {
        let text = text.trim_matches(['(', ')', ' ', '\t']);
        !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    tree.macros
        .iter()
        .filter(|it| !it.is_function && funcs.contains(it.name) && !is_name(it.value))
        .map(|it| it.name)
        .collect()
}

/// Whether one of the words is a part of a name, or stands at the start or the end of one. Short ones have to be a whole
/// part: `end` isn't in `append`.
fn has_word(parts: &[String], words: &[&str]) -> bool {
    words.iter().any(|word| {
        parts.iter().any(|part| {
            part == word || word.len() > 3 && (part.ends_with(word) || part.starts_with(word))
        })
    })
}

/// A text as short as possible for a title or a line.
fn first_line(text: &str) -> String {
    tidy(text, Docs::Short)
}

/// A function that reads a text which has to be freed. No library has one, but `strstr(text, "")` gives `text` itself.
fn reader(name: String, handle: &str) -> Helper {
    let param = |name: &str, ty, pass| Param {
        name: name.into(),
        ty,
        pass,
    };
    let func = Func {
        name,
        foreign: Some("strstr".into()),
        params: vec![
            param("text", Type::Named(handle.to_owned()), Pass::In),
            param("from", Type::String, Pass::Empty),
        ],
        result: Type::String.optional(),
        effect: crate::model::Effect::UNKNOWN,
    };
    let docs = format!("What a `{handle}` says. With `from`, what it says from there on.");
    Helper {
        header: "string.h".into(),
        item: ItemKind::Func(func).item().docs(docs),
    }
}
