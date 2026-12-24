//! Decides what a C library looks like in Mosaic. The README says why.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::comments::Comments;
use super::lexer::At;
use super::tree::{Func, Header, Kind, Param as Given, Ty};
use super::value::Value;
use crate::docs::{Docs, tidy};
use crate::model::{
    self, Const, Doubt, Effect, Group, Handle, Int, Item, ItemKind, LeftOut, Library, Origin,
    Param, Pass, Type,
};
use crate::names::{Names, Params};
use crate::options::COptions;
use crate::problem::Problem;

/// Names of functions that give something back. The first that fits is taken.
const CLOSING: &[&str] = &[
    "close", "free", "destroy", "delete", "finalize", "release", "cleanup", "dispose", "fini",
    "unref", "end", "quit",
];

/// Names of functions that make something, which belongs to the caller then.
const MAKING: &[&str] = &[
    "open", "create", "new", "init", "alloc", "make", "dup", "copy", "clone", "load", "prepare",
    "connect",
];

/// Names of parameters that say how much another one has.
const COUNTS: &[&str] = &[
    "n", "len", "length", "size", "count", "num", "nbyte", "nbytes", "bytes", "nitems", "sz", "cb",
];

/// Names of parameters that say where a file is.
const PATHS: &[&str] = &[
    "path",
    "file",
    "filename",
    "file_name",
    "pathname",
    "dir",
    "directory",
];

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
const ADDRESSES: &[(&str, bool)] = &[
    ("size_t", false),
    ("ssize_t", true),
    ("ptrdiff_t", true),
    ("intptr_t", true),
    ("uintptr_t", false),
];

/// The files whose declarations are those of the library: the header, and all in its folder if the library has one of
/// its own, as `SDL2/SDL.h` has.
pub(super) fn own_files(header: &str, files: &[String]) -> BTreeSet<u32> {
    let slashes: Vec<String> = files.iter().map(|path| path.replace('\\', "/")).collect();
    let name = header.trim_start_matches("./");
    let ends_with = |path: &str| {
        path == name
            || path
                .strip_suffix(name)
                .is_some_and(|before| before.ends_with('/'))
    };
    let Some(main) = slashes.iter().position(|path| ends_with(path)) else {
        return BTreeSet::new();
    };
    let folder = slashes[main]
        .rfind('/')
        .map_or("", |end| &slashes[main][..=end]);
    let has_folder = header.contains('/');
    (slashes.iter().zip(0..))
        .filter(|(path, i)| {
            *i == main as u32 || has_folder && path.starts_with(folder) && !path.starts_with('<')
        })
        .map(|(_, i)| i)
        .collect()
}

/// What a handle is in C.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Key {
    /// A pointer to a struct.
    Record(usize),
    /// A name for `void *`, or for `void` behind a pointer, as `CURL` is.
    Name(String),
}

/// A handle that is used.
struct Used {
    name: String,
    foreign: String,
    /// The function in C that closes it.
    close: Option<String>,
    docs: String,
}

/// Why something is left out.
type Reason = &'static str;

/// `long long *` where `int64_t` is `long`: as values they are the same, but no compiler takes one pointer for the other.
const OTHER_TYPE: Reason = "takes a pointer to numbers of another type with the same size";

pub(super) struct Decide<'h> {
    header: &'h str,
    options: &'h COptions,
    tree: &'h Header<'h>,
    own: BTreeSet<u32>,
    macros: Vec<(&'h str, Option<Value>)>,
    comments: Comments,
    names: Names,
    /// Names in Mosaic, by those in C.
    funcs: HashMap<&'h str, String>,
    /// What functions of the library give. A pointer to a struct whose fields are known is a handle only then, and so is
    /// a name for `void *`.
    made: HashSet<Key>,
    handles: BTreeMap<Key, Used>,
    /// Handles in the order of their first use.
    order: Vec<Key>,
    /// Functions with `long`.
    with_long: Vec<String>,
}

impl<'h> Decide<'h> {
    pub(super) fn new(
        header: &'h str,
        options: &'h COptions,
        tree: &'h Header<'h>,
        own: BTreeSet<u32>,
        macros: Vec<(&'h str, Option<Value>)>,
    ) -> Self {
        let mut decide = Self {
            header,
            options,
            tree,
            own,
            macros,
            comments: Comments::default(),
            names: Names::new(header),
            funcs: HashMap::new(),
            made: HashSet::new(),
            handles: BTreeMap::new(),
            order: Vec::new(),
            with_long: Vec::new(),
        };
        for func in tree
            .funcs
            .iter()
            .filter(|func| decide.own.contains(&func.from.file))
        {
            // `sqlite3 **ppDb` and results.
            let outs = func
                .sig
                .params
                .iter()
                .filter_map(|param| inner(tree, &param.ty));
            let made: Vec<Key> = outs
                .chain([&func.sig.result])
                .filter_map(|ty| decide.points_to(ty))
                .collect();
            decide.made.extend(made);
        }
        decide
    }

    pub(super) fn library(mut self) -> (Library, Vec<Problem>) {
        let mut library = Library::new(Origin::C {
            header: self.header.to_owned(),
            link: self.options.link.clone(),
        });
        let constants = self.constants();
        let tree = self.tree;
        let wanted: Vec<&Func> = (tree.funcs.iter())
            .filter(|func| self.own.contains(&func.from.file) && self.wants(&func.name))
            .collect();
        for func in &wanted {
            let name = self.names.function(&func.name);
            self.funcs.insert(&func.name, name);
        }
        let mut funcs = Vec::new();
        let mut done = HashSet::new();
        for func in &wanted {
            done.insert(func.name.as_str());
            self.func(func, &mut funcs, &mut library.left_out);
        }
        // What closes a handle is needed, whether somebody has asked for it or not.
        let closing: Vec<String> = self
            .handles
            .values()
            .filter_map(|used| used.close.clone())
            .collect();
        for func in tree
            .funcs
            .iter()
            .filter(|func| closing.contains(&func.name) && !done.contains(func.name.as_str()))
        {
            let name = self.names.function(&func.name);
            self.funcs.insert(&func.name, name);
            self.func(func, &mut funcs, &mut library.left_out);
        }
        if !self.with_long.is_empty() {
            let count = self.with_long.len();
            let shown: Vec<String> = self
                .with_long
                .iter()
                .take(4)
                .map(|name| format!("`{name}`"))
                .collect();
            let more = if count > 4 {
                format!(" and {} more", count - 4)
            } else {
                String::new()
            };
            let shown = format!("{}{more}", shown.join(", "));
            library.doubts.push(if tree.long == 64 {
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
        library.docs = format!("Declarations for `{}`.", self.header);
        library.groups.push(Group {
            title: None,
            items: self.handle_items(&funcs, &library.left_out),
        });
        library.groups.push(Group {
            title: None,
            items: constants,
        });
        library.groups.push(Group {
            title: None,
            items: funcs,
        });
        let constants =
            (tree.macros.iter().map(|it| it.name)).chain(tree.values.keys().map(String::as_str));
        let all = tree
            .funcs
            .iter()
            .map(|func| func.name.as_str())
            .chain(constants);
        let mut warnings = self.options.wanted.unknown(all);
        for (ty, close) in self
            .options
            .close
            .iter()
            .filter(|(_, close)| !close.is_empty())
        {
            if !tree.funcs.iter().any(|func| func.name == *close) {
                warnings.push(Problem::new(format!(
                    "the header has no function `{close}`, which should close a `{ty}`"
                )));
            }
        }
        (library, warnings)
    }

    /// Whether a name is wanted. Those that begin with `_` belong to the library itself.
    fn wants(&self, name: &str) -> bool {
        self.options.wanted.wants(name)
            && (!name.starts_with('_') || !self.options.wanted.only.is_empty())
    }

    /// The comment for what stands on some lines.
    fn comment(&mut self, from: At, to: At) -> String {
        let path = &self.tree.files[from.file as usize];
        self.comments.of(path, &self.options.folder, from, to)
    }

    fn docs(&mut self, from: At, to: At) -> String {
        let text = self.comment(from, to);
        tidy(&text, self.options.wanted.docs)
    }

    /// Macros that stand for a number or a text, and the values of enums.
    fn constants(&mut self) -> Vec<Item> {
        let tree = self.tree;
        let mut found: Vec<(At, &str, Type)> = Vec::new();
        for (name, value) in std::mem::take(&mut self.macros) {
            let ty = match value {
                Some(Value::Int {
                    value,
                    is_unsigned,
                    bits,
                }) => {
                    let is_small = if is_unsigned {
                        u32::try_from(value).is_ok()
                    } else {
                        i32::try_from(value).is_ok()
                    };
                    Type::Int(
                        Int::of(if is_small { bits } else { 64 }, !is_unsigned)
                            .unwrap_or(Int::Int64),
                    )
                }
                Some(Value::Float(_)) => Type::Float,
                Some(Value::Text(_)) => Type::String,
                None => continue,
            };
            let at = tree
                .macros
                .iter()
                .find(|it| it.name == name)
                .map(|it| it.at);
            found.extend(at.map(|at| (at, name, ty)));
        }
        for (id, it) in tree.enums.iter().enumerate() {
            for constant in it
                .constants
                .iter()
                .filter(|constant| self.own.contains(&constant.at.file))
            {
                if self.wants(&constant.name) {
                    found.push((constant.at, &constant.name, self.enum_ty(id)));
                }
            }
        }
        found.sort_by_key(|(at, ..)| *at);
        let mut out = Vec::new();
        for (at, name, ty) in found {
            if self.names.keep(name) {
                let docs = self.docs(at, at);
                out.push(
                    ItemKind::Const(Const {
                        name: name.to_owned(),
                        ty,
                    })
                    .item()
                    .docs(docs),
                );
            }
        }
        out
    }

    /// The type of an enum: compilers other than Visual Studio's take one without a sign if no value needs it.
    fn enum_ty(&self, id: usize) -> Type {
        let it = &self.tree.enums[id];
        let has_sign = it
            .constants
            .iter()
            .any(|constant| constant.value.is_none_or(|value| value < 0));
        let is_msvc = self.tree.macros.iter().any(|it| it.name == "_MSC_VER");
        Type::Int(
            if has_sign || is_msvc || it.tag.is_empty() && self.is_unnamed(id) {
                Int::Int32
            } else {
                Int::Uint32
            },
        )
    }

    /// Whether no type is this enum, so that its values are only constants.
    fn is_unnamed(&self, id: usize) -> bool {
        !self
            .tree
            .typedefs
            .values()
            .any(|(ty, _)| ty.kind == Kind::Enum(id))
    }

    fn func(&mut self, func: &Func, out: &mut Vec<Item>, left_out: &mut Vec<LeftOut>) {
        match self.signature(func) {
            Ok(item) => out.push(item),
            Err(reason) => left_out.push(LeftOut {
                name: func.name.clone(),
                reason: reason.to_owned(),
            }),
        }
    }

    fn signature(&mut self, func: &Func) -> Result<Item, Reason> {
        if func.sig.is_variadic {
            return Err("takes any number of arguments");
        }
        // What is decided doesn't depend on how much documentation is wanted.
        let comment = self.comment(func.from, func.to);
        let docs = tidy(&comment, Docs::Full);
        let mut doubts = Vec::new();
        let mut unsure = Vec::new();
        let mut names = Params::default();
        let mut params = Vec::new();
        let mut needs = self.options.wanted.needs(&func.name);
        let given = &func.sig.params;
        let mut i = 0;
        while i < given.len() {
            let (param, next) = (&given[i], given.get(i + 1));
            let (ty, pass, takes_count) = self.param(func, param, next, &docs, &mut unsure)?;
            let name = match (&ty, param.name.as_str()) {
                // Without a name, a handle is called like its type.
                (Type::Named(name), "") => names.name(name),
                (_, name) => names.name(name),
            };
            if ty == Type::String
                && PATHS.contains(&name.as_str())
                && !needs.iter().any(|service| service == "files")
            {
                needs.push("files".to_owned());
            }
            params.push(Param { name, ty, pass });
            i += 1 + usize::from(takes_count);
        }
        doubts.extend(about_outs(&unsure));
        let result = self.result(func, &docs, &mut doubts)?;
        if [&func.sig.result]
            .into_iter()
            .chain(given.iter().map(|param| &param.ty))
            .any(|ty| self.has_long(ty))
        {
            self.with_long.push(func.name.clone());
        }
        let name = self.funcs[func.name.as_str()].clone();
        let is_pure = func.is_const || self.options.wanted.is_pure(&func.name);
        let kind = ItemKind::Func(model::Func {
            foreign: (name != func.name).then(|| func.name.clone()),
            name,
            params,
            result,
            effect: if is_pure {
                Effect::Pure
            } else {
                Effect::Acts {
                    needs,
                    is_async: false,
                }
            },
        });
        let docs = tidy(&comment, self.options.wanted.docs);
        Ok(kind.item().docs(docs).doubts(doubts))
    }

    /// The type of a parameter, which way it goes, and whether the next one is the count of its items. `unsure`
    /// gets the name of one that is `out`, but the header doesn't say so.
    fn param(
        &mut self,
        func: &Func,
        param: &Given,
        next: Option<&Given>,
        docs: &str,
        unsure: &mut Vec<String>,
    ) -> Result<(Type, Pass, bool), Reason> {
        let given = |ty| Ok((ty, Pass::In, false));
        if let Some(ty) = self.number(&param.ty) {
            return given(ty);
        }
        if let Some(name) = self.handle(&param.ty) {
            return given(Type::Named(name));
        }
        let tree = self.tree;
        let is_array = matches!(tree.resolve(&param.ty).kind, Kind::Array(_, Some(_)));
        let Some(named) = inner(tree, &param.ty) else {
            return Err("takes a struct or something else that C has and Mosaic doesn't");
        };
        let of = tree.resolve(named);
        let has_count = next.is_some_and(|next| self.is_count(next));
        let has_plain_count = has_count && next.is_some_and(|next| self.number(&next.ty).is_some());
        match (&of.kind, of.is_const) {
            (Kind::Func(_), _) => Err("takes a function, which can't be given to C"),
            (Kind::Char, true) => given(Type::String),
            (Kind::Void, true) if has_plain_count => Ok((Type::Bytes, Pass::In, true)),
            (_, true) if has_plain_count && !is_array => match self.number(named) {
                Some(_) if !self.is_exactly(&of) => Err(OTHER_TYPE),
                Some(ty) => Ok((ty.list(), Pass::In, true)),
                None => Err("takes a pointer to a struct"),
            },
            (Kind::Record(_), _) => Err("takes a pointer to a struct"),
            (Kind::Void | Kind::Char, _) => Err("takes a pointer to memory that the caller owns"),
            (_, true) => Err("takes a pointer, and it isn't clear to how many values"),
            _ if has_count || is_array => Err("takes a pointer to memory that the caller owns"),
            _ => {
                if let Some(name) = self.handle(named) {
                    self.belongs(func, named)?;
                    return Ok((Type::Named(name).optional(), Pass::Out, false));
                }
                let Some(ty) = self.number(named) else {
                    return Err("takes a pointer to a pointer");
                };
                if !self.is_exactly(&of) {
                    return Err(OTHER_TYPE);
                }
                if !says_out(docs, &param.name) {
                    unsure.push(param.name.clone());
                }
                Ok((ty, Pass::Out, false))
            }
        }
    }

    fn result(&mut self, func: &Func, docs: &str, doubts: &mut Vec<Doubt>) -> Result<Type, Reason> {
        let ty = &func.sig.result;
        if self.tree.resolve(ty).kind == Kind::Void {
            return Ok(Type::Void);
        }
        if let Some(ty) = self.number(ty) {
            return Ok(ty);
        }
        if let Some(name) = self.handle(ty) {
            self.belongs(func, ty)?;
            return Ok(Type::Named(name).optional());
        }
        match target(self.tree, ty) {
            Some(Ty {
                kind: Kind::Char,
                is_const,
            }) => {
                if !is_const {
                    if docs.to_lowercase().contains("free") {
                        return Err("gives a text that the caller has to free");
                    }
                    doubts.push(Doubt::new(
                        "Does the caller have to free the text?",
                        "It is a `char *` without `const`, and Mosaic copies it and never frees it.",
                    ));
                }
                Ok(Type::String.optional())
            }
            // `const unsigned char *sqlite3_column_text(…)`
            Some(Ty {
                kind:
                    Kind::Int {
                        bits: 8,
                        is_signed: false,
                    },
                is_const: true,
            }) => {
                if !has_word(&func.name, &["text", "string", "str"]) {
                    doubts.push(Doubt::new(
                        "Is this a text that ends with a 0?",
                        "It is a `const unsigned char *`, which can be bytes too. Those would be read beyond their end.",
                    ));
                }
                Ok(Type::String.optional())
            }
            Some(_) => Err("gives a pointer to something other than a text"),
            None => Err("gives a struct or something else that C has and Mosaic doesn't"),
        }
    }

    /// Refuses a function that gives a handle which somebody else owns: it would be closed twice.
    fn belongs(&self, func: &Func, ty: &Ty) -> Result<(), Reason> {
        let key = self.key(ty);
        let is_closed = key
            .as_ref()
            .and_then(|key| self.handles.get(key))
            .is_some_and(|used| used.close.is_some());
        let makes = has_word(&func.name, MAKING);
        // `lua_newthread(L)` gives a part of `L`.
        let takes_one = func
            .sig
            .params
            .iter()
            .any(|param| self.key(&param.ty) == key);
        let copies = has_word(&func.name, &["dup", "copy", "clone"]);
        if is_closed && (!makes || takes_one && !copies) {
            return Err(
                "gives a handle that may belong to somebody else, and would be closed twice",
            );
        }
        Ok(())
    }

    /// The name of the handle for a type, if it is one.
    fn handle(&mut self, ty: &Ty) -> Option<String> {
        let key = self.key(ty)?;
        if let Some(used) = self.handles.get(&key) {
            return Some(used.name.clone());
        }
        let (foreign, of) = self.spelled(&key, ty);
        let name = self.names.ty(&of);
        let close = self.closing(&key, &of);
        let docs = match self.tree.typedefs.get(&of) {
            Some((_, at)) if self.own.contains(&at.file) => self.docs(*at, *at),
            _ => String::new(),
        };
        self.order.push(key.clone());
        self.handles.insert(
            key,
            Used {
                name: name.clone(),
                foreign,
                close,
                docs,
            },
        );
        Some(name)
    }

    /// How C spells a handle, and the name that its own is made of.
    fn spelled(&self, key: &Key, ty: &Ty) -> (String, String) {
        let is_const = target(self.tree, ty).is_some_and(|of| of.is_const);
        match (&ty.kind, key) {
            // `gzFile`, but not `png_const_timep`, which others can't take.
            (Kind::Named(name), _) if !is_const => (name.clone(), name.clone()),
            (_, Key::Name(name)) => (format!("{name}*"), name.clone()),
            (_, Key::Record(id)) => {
                let is_it = |(ty, _): &(Ty, At)| ty.kind == Kind::Record(*id) && !ty.is_const;
                let direct = match &ty.kind {
                    Kind::Pointer(of) => match &of.kind {
                        Kind::Named(name) if !is_const => Some(name),
                        _ => None,
                    },
                    _ => None,
                };
                let named = || {
                    self.tree
                        .typedefs
                        .iter()
                        .find(|(_, it)| is_it(it))
                        .map(|(name, _)| name)
                };
                match direct.or_else(named) {
                    Some(name) => (format!("{name}*"), name.clone()),
                    None => {
                        let tag = &self.tree.records[*id].tag;
                        (format!("struct {tag}*"), tag.clone())
                    }
                }
            }
        }
    }

    /// Which handle a type is.
    fn key(&self, ty: &Ty) -> Option<Key> {
        let key = self.points_to(ty)?;
        let is_hidden = match &key {
            Key::Record(id) => self.tree.records[*id].fields.is_none(),
            Key::Name(_) => false,
        };
        (is_hidden || self.made.contains(&key)).then_some(key)
    }

    /// Which handle a type would be.
    fn points_to(&self, ty: &Ty) -> Option<Key> {
        let of = target(self.tree, ty)?;
        match of.kind {
            Kind::Record(id) => (!self.tree.records[id].is_union).then_some(Key::Record(id)),
            Kind::Void if !of.is_const => match &ty.kind {
                Kind::Named(name) => Some(Key::Name(name.clone())),
                Kind::Pointer(inner) => match &inner.kind {
                    Kind::Named(name) => Some(Key::Name(name.clone())),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    /// The function that closes a handle, by its name in C.
    fn closing(&self, key: &Key, name: &str) -> Option<String> {
        if let Some((_, close)) = self.options.close.iter().find(|(of, _)| of == name) {
            return (!close.is_empty()).then(|| close.clone());
        }
        let candidates: Vec<&str> = (self.tree.funcs.iter())
            .filter(|func| match func.sig.params.as_slice() {
                [only] => !func.sig.is_variadic && self.key(&only.ty).as_ref() == Some(key),
                _ => false,
            })
            .map(|func| func.name.as_str())
            .collect();
        let best = CLOSING.iter().find_map(|word| {
            let fits = candidates.iter().filter(|name| has_word(name, &[word]));
            fits.min_by_key(|name| name.len())
        });
        best.map(|name| (*name).to_owned())
    }

    /// The handles, once it is known which functions are declared.
    fn handle_items(&mut self, funcs: &[Item], left_out: &[LeftOut]) -> Vec<Item> {
        let mut out = Vec::new();
        for key in std::mem::take(&mut self.order) {
            let Some(used) = self.handles.remove(&key) else {
                continue;
            };
            let mut doubts = Vec::new();
            let handle = Type::Named(used.name.clone());
            let can_close = |item: &Item| match &item.kind {
                ItemKind::Func(it) => {
                    matches!(it.params.as_slice(), [only] if only.ty == handle && only.pass == Pass::In)
                }
                _ => false,
            };
            let name = used
                .close
                .as_ref()
                .and_then(|close| self.funcs.get(close.as_str()));
            let close = name
                .filter(|name| {
                    funcs
                        .iter()
                        .any(|item| item.kind.name() == *name && can_close(item))
                })
                .cloned();
            if let (None, Some(wanted)) = (&close, &used.close) {
                let reason = left_out.iter().find(|it| it.name == *wanted);
                let reason =
                    reason.map_or("doesn't take one handle and nothing else", |it| &it.reason);
                doubts.push(Doubt::new(
                    format!("What closes a `{}`?", used.name),
                    format!("`{wanted}` would, but it {reason}. Without it, the memory is never given back."),
                ));
            }
            let kind = ItemKind::Handle(Handle {
                name: used.name,
                foreign: used.foreign,
                close,
            });
            out.push(kind.item().docs(used.docs).doubts(doubts));
        }
        out
    }

    /// The type of a number, if it is one.
    fn number(&self, ty: &Ty) -> Option<Type> {
        let mut ty = ty;
        while let Kind::Named(name) = &ty.kind {
            if let Some((_, int)) = FIXED.iter().find(|(fixed, _)| fixed == name) {
                return Some(Type::Int(*int));
            }
            ty = &self.tree.typedefs.get(name)?.0;
        }
        Some(match &ty.kind {
            Kind::Bool => Type::Bool,
            Kind::Char => Type::Int(Int::Int8),
            Kind::Int { bits, is_signed } | Kind::Long { bits, is_signed } => {
                Type::Int(Int::of(*bits, *is_signed)?)
            }
            Kind::Float { bits: 32 } => Type::Float32,
            Kind::Float { bits: 64 } => Type::Float,
            Kind::Enum(id) => self.enum_ty(*id),
            _ => return None,
        })
    }

    /// Whether a number has the very type that a pointer to it needs: that of `int64_t` for `int64`.
    fn is_exactly(&self, of: &Ty) -> bool {
        match &of.kind {
            Kind::Long { bits: 64, .. } => self.tree.int64_is_long,
            Kind::Long { .. } => false,
            Kind::Int { bits: 64, .. } => !self.tree.int64_is_long,
            // Compilers disagree about pointers to enums.
            Kind::Enum(_) => false,
            _ => true,
        }
    }

    /// Whether there is a `long` in a type, whose size isn't the same everywhere.
    fn has_long(&self, ty: &Ty) -> bool {
        match &ty.kind {
            Kind::Named(name) => {
                let is_known = FIXED.iter().any(|(fixed, _)| fixed == name)
                    || ADDRESSES.iter().any(|(it, _)| it == name);
                !is_known
                    && self
                        .tree
                        .typedefs
                        .get(name)
                        .is_some_and(|(ty, _)| self.has_long(ty))
            }
            Kind::Pointer(of) => self.has_long(of),
            Kind::Long { .. } => true,
            _ => false,
        }
    }

    fn is_count(&self, param: &Given) -> bool {
        // `uLongf *destLen` says how much room there is, and gets how much is used.
        let ty = self
            .number(&param.ty)
            .or_else(|| self.number(inner(self.tree, &param.ty)?));
        matches!(ty, Some(Type::Int(_))) && has_word(&param.name, COUNTS)
    }
}

/// What a pointer or an array points to, with its name.
fn inner<'t>(tree: &'t Header<'_>, ty: &'t Ty) -> Option<&'t Ty> {
    let mut ty = ty;
    while let Kind::Named(name) = &ty.kind {
        ty = &tree.typedefs.get(name)?.0;
    }
    match &ty.kind {
        Kind::Pointer(of) | Kind::Array(of, _) => Some(of),
        _ => None,
    }
}

/// What a pointer or an array points to, without names around it.
fn target(tree: &Header<'_>, ty: &Ty) -> Option<Ty> {
    inner(tree, ty).map(|of| tree.resolve(of))
}

/// Whether one of the words is in a name: at its end, or as a part that `_` or an upper-case letter ends.
fn has_word(name: &str, words: &[&str]) -> bool {
    let name = crate::names::snake(name);
    let parts: Vec<&str> = name.split('_').collect();
    words.iter().any(|word| {
        parts
            .iter()
            .any(|part| part.ends_with(word) || part.starts_with(word))
    })
}

/// The doubt about pointers to numbers.
fn about_outs(names: &[String]) -> Option<Doubt> {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    let question = match names.as_slice() {
        [] => return None,
        [one] => format!("Does {one} get exactly one value, and is it never read?"),
        [first @ .., last] => {
            let first = first.join(", ");
            format!("Do {first} and {last} get exactly one value each, and are they never read?")
        }
    };
    let reason = "The header only says that it is a pointer. More than one value would destroy memory, and one that is read is always 0.";
    Some(Doubt::new(question, reason))
}

/// Whether the documentation says that a parameter is written.
fn says_out(docs: &str, name: &str) -> bool {
    const SAYS: &[&str] = &[
        "is set",
        "set to",
        "filled",
        "stored in",
        "receives",
        "written to",
        "returned in",
        "[out]",
    ];
    !name.is_empty()
        && docs.split(['.', '\n']).any(|sentence| {
            let mut words = sentence.split(|c: char| !c.is_alphanumeric() && c != '_');
            words.any(|word| word == name) && SAYS.iter().any(|says| sentence.contains(says))
        })
}
