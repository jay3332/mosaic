//! Which types are handles, what they are called, and what closes them.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::{Decide, Declared, has_word, parts, parts as parts_of, reader};
use crate::c::known::{Fate, Known};
use crate::c::spell::spell;
use crate::c::tree::{Kind, Ty};
use crate::c::value::Value;
use crate::model::{Doubt, Group, Handle, Helper, Item, ItemKind, LeftOut, Pass, Type};

/// Words in the names of functions that end something. The first ones end it for good: `archive_free`, not
/// `archive_read_close`.
const ENDING: &[&str] = &[
    "free", "destroy", "delete", "finalize", "dispose", "release", "unref", "close", "done",
    "cleanup", "finish", "end", "fini", "quit",
];

/// How many of them give memory back.
const FREEING: usize = 7;

/// Words that look like them, or that ask instead of doing it.
const NOT_ENDING: &[&str] = &[
    "freeze", "closed", "freed", "is", "can", "get", "has", "on", "ended", "finished", "deleted",
    "released", "later", "closest", "should", "assert", "run", "autoptr",
];

/// Words in the names of functions that make something, which belongs to the caller then.
const MAKING: &[&str] = &[
    "open",
    "create",
    "new",
    "init",
    "alloc",
    "make",
    "dup",
    "copy",
    "clone",
    "load",
    "prepare",
    "connect",
    "duplicate",
    "allocate",
    "ref",
    "reference",
    "retain",
    "parse",
    "read",
    "from",
    "convert",
    "popen",
];

/// Words in the names of functions that give something which is there already.
const FINDING: &[&str] = &[
    "get", "get0", "peek", "default", "current", "find", "parent", "root", "first", "next", "last",
    "prev", "child", "lookup", "owner", "main", "top", "active", "focus", "search",
];

/// Which handle a type is.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(super) enum Key<'h> {
    /// A pointer to a struct or a union.
    Record(usize),
    /// A name for `void *`, or for `void` behind a pointer, as `CURL` is.
    Name(&'h str),
    /// Any other type, as C spells it: only constants have it, or nothing but `none` can be given.
    Spelled(String),
    /// A text that this function frees.
    Text(&'h str),
}

/// A handle that is used.
#[derive(Clone, Debug)]
pub(super) struct Used<'h> {
    pub name: String,
    pub foreign: String,
    pub docs: String,
    /// The function in C that closes it.
    pub close: Option<&'h str>,
    pub doubts: Vec<Doubt>,
    /// Whether nothing but `none` can be given for it.
    pub is_only_none: bool,
    /// Whether much of the library needs it, and nothing gives it.
    pub is_from_elsewhere: bool,
    /// The name of the function that reads it, for a text.
    pub reader: Option<String>,
}

impl<'h> Decide<'h> {
    /// Finds the handles among pointers that could be something else.
    pub(super) fn find_made(&mut self) {
        let (mut given, mut taken) = (HashSet::new(), HashSet::new());
        for known in self.known {
            let sig = &known.func.sig;
            given.extend(self.points_to(&sig.result));
            for param in &sig.params {
                match self.points_to(&param.ty) {
                    Some(key) => _ = taken.insert(key),
                    // `sqlite3 **ppDb`
                    None => {
                        given.extend(self.tree.inner(&param.ty).and_then(|of| self.points_to(of)))
                    }
                }
            }
        }
        let both = given.intersection(&taken);
        self.made = both.filter(|key| self.is_object(key)).cloned().collect();
    }

    /// Whether a pointer is for something that the library has made, and not for a struct like `SDL_Rect`, which every
    /// program fills itself.
    fn is_object(&self, key: &Key<'h>) -> bool {
        let Key::Record(id) = key else {
            return true;
        };
        if self.tree.records[*id].fields.is_none() {
            return true;
        }
        let count = |known: &Known<'h>| {
            let params = known.func.sig.params.iter();
            params
                .filter(|param| self.points_to(&param.ty).as_ref() == Some(key))
                .count()
        };
        let ends = |known: &Known<'h>| {
            known.func.sig.params.len() == 1 && count(known) == 1 && ending(&known.words).is_some()
        };
        if self.known.iter().any(ends) {
            return true;
        }
        let gives = |known: &&Known<'h>| {
            let sig = &known.func.sig;
            let mut places = sig
                .params
                .iter()
                .filter_map(|param| self.tree.inner(&param.ty));
            self.points_to(&sig.result).as_ref() == Some(key)
                || places.any(|of| self.points_to(of).as_ref() == Some(key))
        };
        // `SDL_GetClosestDisplayMode(index, mode, closest)` gives `closest` again.
        let is_given = self
            .known
            .iter()
            .filter(gives)
            .any(|known| count(known) < 2);
        is_given && !self.has_only_numbers(*id)
    }

    /// Whether a struct has nothing but numbers in it, and structs of these.
    fn has_only_numbers(&self, id: usize) -> bool {
        let Some(fields) = &self.tree.records[id].fields else {
            return false;
        };
        fields
            .iter()
            .all(|field| match self.tree.bare(&field.ty).kind {
                Kind::Record(of) => *of != id && self.has_only_numbers(*of),
                _ => self.number(&field.ty).is_some(),
            })
    }

    /// Which handle a type is.
    pub(super) fn key(&self, ty: &Ty<'_>) -> Option<Key<'h>> {
        let key = self.points_to(ty)?;
        let is_hidden = match &key {
            Key::Record(id) => self.tree.records[*id].fields.is_none(),
            _ => false,
        };
        (is_hidden || self.made.contains(&key)).then_some(key)
    }

    /// Which handle a type would be.
    fn points_to(&self, ty: &Ty<'_>) -> Option<Key<'h>> {
        let tree = self.tree;
        let bare = tree.bare(ty);
        let Kind::Pointer(of) = bare.kind else {
            return None;
        };
        let of_bare = tree.bare(of);
        let name = |name: &str| {
            // `voidp`, `gpointer`: any memory, not something of the library.
            let small = name.to_lowercase();
            let is_any = ["void", "pointer", "ptr", "caddr"]
                .iter()
                .any(|word| small.contains(word));
            let (name, (_, at)) = tree.typedefs.get_key_value(name)?;
            (!is_any && self.own.contains(&at.file)).then_some(Key::Name(name))
        };
        match of_bare.kind {
            Kind::Record(id) => Some(Key::Record(*id)),
            Kind::Void if !of_bare.is_const => match (&ty.kind, &of.kind) {
                (_, Kind::Named(it)) => name(it),
                (Kind::Named(it), _) => name(it),
                _ => None,
            },
            _ => None,
        }
    }

    /// The name of the handle for a type, if it is one.
    pub(super) fn handle(&mut self, ty: &Ty<'_>) -> Option<String> {
        let key = self.key(ty)?;
        Some(self.handle_of(key, ty))
    }

    fn handle_of(&mut self, key: Key<'h>, ty: &Ty<'_>) -> String {
        if let Some(used) = self.handles.get(&key) {
            return used.name.clone();
        }
        let (foreign, of) = self.spelled(&key, ty);
        let name = self.names.ty(&of);
        let (close, doubts) = self.closing(&key, &of, &name);
        let docs = match self.tree.typedefs.get(of.as_str()) {
            Some((_, at)) if self.own.contains(&at.file) => self.type_docs(*at),
            _ => String::new(),
        };
        let used = Used {
            close,
            doubts,
            docs,
            ..Used::new(name.clone(), foreign)
        };
        self.order.push(key.clone());
        self.handles.insert(key, used);
        name
    }

    /// Whether a handle is declared as a pointer to something `const`.
    pub(super) fn is_const_handle(&self, ty: &Ty<'_>) -> bool {
        let used = self.key(ty).and_then(|key| self.handles.get(&key));
        used.is_some_and(|used| {
            let name = used.foreign.trim_end_matches('*');
            let of = self.tree.typedefs.get(name).map(|(ty, _)| ty);
            used.foreign.starts_with("const ")
                || if used.foreign.ends_with('*') {
                    of.is_some_and(|ty| self.tree.bare(ty).is_const)
                } else {
                    of.and_then(|ty| self.tree.inner(ty))
                        .is_some_and(|of| self.tree.bare(of).is_const)
                }
        })
    }

    fn type_docs(&mut self, at: crate::c::lexer::At) -> String {
        let said = crate::c::said::read(self.sources.of(self.tree, at, at));
        self.docs(&said.text)
    }

    /// How C spells a handle, and the name that its own is made of.
    fn spelled(&self, key: &Key<'h>, ty: &Ty<'_>) -> (String, String) {
        let tree = self.tree;
        let is_const = tree.inner(ty).is_some_and(|of| tree.bare(of).is_const);
        match (&ty.kind, key) {
            // `gzFile`, but not `png_const_timep`, which others can't take.
            (Kind::Named(name), _) if !is_const => ((*name).to_owned(), (*name).to_owned()),
            (_, Key::Name(name)) => {
                let is_pointer = matches!(
                    tree.typedefs.get(name).map(|(ty, _)| tree.bare(ty).kind),
                    Some(Kind::Pointer(_))
                );
                (
                    format!("{name}{}", if is_pointer { "" } else { "*" }),
                    (*name).to_owned(),
                )
            }
            (_, Key::Record(id)) => {
                let direct = match &ty.kind {
                    Kind::Pointer(of) => match &of.kind {
                        Kind::Named(name) if !is_const => Some(*name),
                        _ => None,
                    },
                    _ => None,
                };
                let named = || {
                    let is_it = |ty: &Ty<'_>| ty.kind == Kind::Record(*id) && !ty.is_const;
                    let all = tree.typedefs.iter().filter(|(_, (ty, _))| is_it(ty));
                    all.min_by_key(|(_, (_, at))| *at).map(|(name, _)| *name)
                };
                match direct.or_else(named) {
                    Some(name) => (format!("{name}*"), name.to_owned()),
                    None => {
                        let record = &tree.records[*id];
                        let word = if record.is_union { "union" } else { "struct" };
                        (format!("{word} {}*", record.tag), record.tag.to_owned())
                    }
                }
            }
            (_, Key::Spelled(foreign)) => (foreign.clone(), "Pointer".to_owned()),
            (_, Key::Text(_)) => ("char*".to_owned(), "Text".to_owned()),
        }
    }

    /// The handle for a type of which nothing but `none` can be given. `what` is the name of the parameter.
    pub(super) fn only_none(&mut self, ty: &Ty<'h>, what: &str) -> Type {
        let tree = self.tree;
        // `const` and names in between make no other type.
        let foreign = match self.named_like(ty) {
            Some(name) => name.to_owned(),
            None => spell(tree, &self.as_pointer(ty), ""),
        };
        let key = Key::Spelled(foreign.clone());
        if let Some(used) = self.handles.get(&key) {
            return Type::Named(used.name.clone()).optional();
        }
        let name = match (
            self.named_like(ty),
            tree.inner(ty).map(|of| tree.bare(of).kind),
        ) {
            (Some(name), _) => self.names.ty(name),
            (None, Some(Kind::Func(_))) => {
                self.names
                    .ty(if what.is_empty() { "Callback" } else { what })
            }
            (None, Some(Kind::Void)) => self.names.ty("Pointer"),
            (None, Some(Kind::Pointer(of) | Kind::Array(of, _)))
                if *tree.bare(of).kind == Kind::Char =>
            {
                self.names.ty("TextPlace")
            }
            (None, Some(Kind::Char)) => self.names.ty("Memory"),
            _ => {
                let mut of = tree.inner(ty);
                while let Some(inner) = of
                    .filter(|of| !matches!(of.kind, Kind::Named(_)))
                    .and_then(|of| tree.inner(of))
                {
                    of = Some(inner);
                }
                let name = of.map_or("Pointer".to_owned(), |of| {
                    let words = spell(tree, of, "");
                    let word = words.split_whitespace().last().unwrap_or("Pointer");
                    if word == "Pointer" {
                        word.to_owned()
                    } else {
                        format!("{word}_pointer")
                    }
                });
                self.names.ty(&name)
            }
        };
        self.order.push(key.clone());
        self.handles.insert(
            key,
            Used {
                is_only_none: true,
                ..Used::new(name.clone(), foreign)
            },
        );
        Type::Named(name).optional()
    }

    /// An array as the pointer that it is for a function. `const` is left away where no compiler minds.
    fn as_pointer(&self, ty: &Ty<'h>) -> Ty<'h> {
        match self.tree.bare(ty).kind {
            Kind::Array(of, _) | Kind::Pointer(of)
                if !matches!(self.tree.bare(of).kind, Kind::Func(_)) =>
            {
                Kind::Pointer(Box::new(Ty {
                    is_const: false,
                    ..(**of).clone()
                }))
                .plain()
            }
            _ => Ty {
                is_const: false,
                ..ty.clone()
            },
        }
    }

    /// The name that the library itself has for the type of a function: `sqlite3_callback`.
    fn named_like(&self, ty: &Ty<'h>) -> Option<&'h str> {
        let tree = self.tree;
        let is_func = matches!(
            tree.inner(ty).map(|of| tree.bare(of).kind),
            Some(Kind::Func(_))
        );
        if !is_func {
            return None;
        }
        if let Kind::Named(name) = &ty.kind {
            return tree.typedefs.get_key_value(name).map(|(name, _)| *name);
        }
        let own = tree
            .typedefs
            .iter()
            .filter(|(_, (_, at))| self.own.contains(&at.file));
        own.filter(|(_, (of, _))| tree.is_same(of, ty))
            .map(|(name, _)| *name)
            .next()
    }

    /// The handle for a type of which the library has constants: `SQLITE_TRANSIENT`.
    pub(super) fn constant_handle(&mut self, ty: &Ty<'h>) -> Option<String> {
        let tree = self.tree;
        let same = self.values.iter().find_map(|(_, _, value)| match value {
            Value::Pointer { ty: of, value } if *value != 0 && tree.is_same(of, ty) => {
                Some(of.clone())
            }
            _ => None,
        })?;
        if let Some(name) = self.handle(&same) {
            return Some(name);
        }
        let Kind::Named(name) = same.kind else {
            return None;
        };
        let key = Key::Spelled(name.to_owned());
        if let Some(used) = self.handles.get(&key) {
            return Some(used.name.clone());
        }
        let given = self.names.ty(name);
        let docs = tree
            .typedefs
            .get(name)
            .map_or(String::new(), |(_, at)| self.type_docs(*at));
        self.order.push(key.clone());
        self.handles.insert(
            key,
            Used {
                docs,
                ..Used::new(given.clone(), name.to_owned())
            },
        );
        Some(given)
    }

    /// The handle for a text that `free` ends.
    pub(super) fn text_handle(&mut self, free: &'h str) -> Type {
        let key = Key::Text(free);
        if let Some(used) = self.handles.get(&key) {
            return Type::Named(used.name.clone());
        }
        let module = crate::names::module(self.header);
        let name = self.names.ty(&format!("{module}_text"));
        let reader = self.names.function(&format!("{module}_text"));
        let docs = format!("A text that the library has made. `{reader}` reads it.");
        let used = Used {
            close: Some(free),
            docs: self.docs(&docs),
            reader: Some(reader),
            ..Used::new(name.clone(), "char*".to_owned())
        };
        self.order.push(key.clone());
        self.handles.insert(key, used);
        Type::Named(name)
    }

    /// The function of the library that frees texts, if there is just one: `void sqlite3_free(void *)`.
    pub(super) fn frees_text(&self, named: &[String]) -> Option<&'h str> {
        let tree = self.tree;
        let frees = |known: &&Known<'h>| match known.func.sig.params.as_slice() {
            [only] => {
                let of = tree.inner(&only.ty).map(|of| tree.bare(of));
                of.is_some_and(|of| matches!(of.kind, Kind::Void | Kind::Char))
                    && self.key(&only.ty).is_none()
                    && self.ended_by(known.func.name).is_none()
                    && ending(&known.words).is_some_and(|word| word < FREEING)
            }
            _ => false,
        };
        let mut all = self.known.iter().filter(frees).map(|known| known.func.name);
        if let Some(name) = self
            .known
            .iter()
            .filter(frees)
            .map(|it| it.func.name)
            .find(|name| named.iter().any(|by| by == name))
        {
            return Some(name);
        }
        // With a name that isn't one of these, it is something else that has to be called.
        let only = all.next().filter(|_| named.is_empty())?;
        all.next().is_none().then_some(only)
    }

    /// The function that closes a handle, by its name in C, and what isn't certain about it.
    fn closing(&self, key: &Key<'h>, name: &str, ours: &str) -> (Option<&'h str>, Vec<Doubt>) {
        if let Some((_, close)) = self.options.close.iter().find(|(of, _)| of == name) {
            let found = self.tree.funcs.iter().find(|func| func.name == *close);
            return (found.map(|func| func.name), Vec::new());
        }
        // Each function that ends something and takes this handle, with how good its name is.
        let mut fits: Vec<(bool, usize, bool, usize, &Known<'h>)> = Vec::new();
        let plain = |name: &str| name.replace('_', "").to_lowercase();
        let plain_name = plain(name);
        let mut others: Vec<&Known<'h>> = Vec::new();
        let given_by = self.touching(key).filter(|it| self.gives(it, key));
        let made_by: Vec<&[String]> = given_by.clone().map(|it| &it.words[..]).collect();
        for known in self.touching(key) {
            let func = known.func;
            let Some(word) = ending(&known.words) else {
                continue;
            };
            let is_it = |ty: &Ty<'_>| self.key(ty).as_ref() == Some(key);
            let direct = func.sig.params.iter().any(|param| is_it(&param.ty));
            let place = || {
                func.sig
                    .params
                    .iter()
                    .any(|param| self.tree.inner(&param.ty).is_some_and(is_it))
            };
            if func.sig.params.len() == 1 && direct && !func.sig.is_variadic {
                // `SDL_RWclose` closes the file and frees the memory, `SDL_FreeRW` does only the second.
                let is_both = known.says(&["lose", "free"]);
                let is_made_for_us = known.says(&[&format!("{}(", func.name), "garbage collected"]);
                let word = if is_made_for_us {
                    0
                } else if is_both {
                    1
                } else {
                    2 + word
                };
                // `ASN1_TIME` and `ASN1_STRING` are one type, and each has a function.
                let is_other = !plain(func.name).contains(&plain_name);
                let ends_more = word > 0 && says_more(&known.words, &plain_name, &made_by);
                fits.push((ends_more, word, is_other, func.name.len(), known));
            } else if direct && func.sig.params.len() < 4 && word < FREEING || !direct && place() {
                others.push(known);
            }
        }
        let ended_by = given_by.clone().find_map(|it| it.func.said.ended_by);
        if let Some(name) =
            ended_by.and_then(|name| fits.iter().find(|(.., it)| it.func.name == name))
        {
            return (Some(name.4.func.name), Vec::new());
        }
        let best = fits
            .iter()
            .min_by_key(|(ends_more, word, is_other, len, _)| (*ends_more, *word, *is_other, *len));
        // `av_packet_unref(packet)` empties it, and `av_packet_free(&packet)` frees it.
        let is_freed = |word: usize| {
            others.iter().any(|it| {
                it.func.sig.params.len() == 1
                    && !says_more(&it.words, &plain_name, &made_by)
                    && ending(&it.words).is_some_and(|other| 2 + other < word)
            })
        };
        let best = best.filter(|(_, word, ..)| !is_freed(*word));
        // `XVendorRelease(display)` gives a number, and `g_object_unref` takes any pointer.
        let best = match best {
            Some((false, .., it)) => Some(it.func.name),
            Some((true, .., it)) => {
                others.insert(0, it);
                self.any_ending(&plain_name)
            }
            None => self.any_ending(&plain_name),
        };
        let makes = |it: &&Known<'h>| has_word(&it.words, MAKING) && !has_word(&it.words, FINDING);
        if let Some(best) = best {
            // `list = curl_slist_append(list, text)` gives the same one again.
            let is_list = given_by.clone().count() > 0
                && given_by
                    .clone()
                    .all(|it| self.takes(it, key) && !copies(it));
            if !is_list {
                return (Some(best), Vec::new());
            }
            let doubt = Doubt::new(
                format!("When does the program call `{best}`?"),
                format!(
                    "Each function that gives a `{ours}` also takes one, and can give the same again. With `close:`, it would be freed twice."
                ),
            );
            return (None, vec![doubt]);
        }
        let maker = given_by.clone().find(makes);
        let doubt = match (maker, others.first()) {
            (Some(_), Some(other)) => Doubt::new(
                format!("What closes a `{ours}`?"),
                format!(
                    "`{}` seems to, but {}. Without `close:`, nothing gives the memory back.",
                    other.func.name,
                    match other.func.sig.params.len() {
                        1 if self.takes(other, key) => "its name says more than that",
                        1 => "it takes a pointer to the handle",
                        _ => "it takes more than the handle",
                    }
                ),
            ),
            (Some(maker), None) => Doubt::new(
                format!("What closes a `{ours}`?"),
                format!(
                    "`{}` seems to make one, and no function has a name that says that it ends one.",
                    maker.func.name
                ),
            ),
            (None, _) => return (None, Vec::new()),
        };
        (None, vec![doubt])
    }

    /// The function that ends what has this name, and takes a pointer to anything: `g_object_unref(gpointer object)`.
    fn any_ending(&self, name: &str) -> Option<&'h str> {
        let mut all = self.known.iter().filter(|known| {
            let params = &known.func.sig.params;
            let of = params.first().and_then(|param| self.tree.inner(&param.ty));
            params.len() == 1
                && of.is_some_and(|of| *self.tree.bare(of).kind == Kind::Void)
                && known.words.len() > 1
                && ending(&known.words[known.words.len() - 1..]).is_some()
                && known.words[..known.words.len() - 1].concat() == name
        });
        all.next().map(|known| known.func.name)
    }

    /// The handle that a function ends, although it takes any pointer.
    pub(super) fn ended_by(&self, name: &str) -> Option<String> {
        let all = self.handles.iter();
        let all = all.filter(|(key, _)| !matches!(key, Key::Text(_)));
        let names = all
            .filter(|(_, used)| used.close == Some(name))
            .map(|(_, used)| &used.name);
        names.min().cloned()
    }

    /// The functions that have something to do with a handle, in the order of the header.
    fn touching(&self, key: &Key<'h>) -> impl Iterator<Item = &'h Known<'h>> + Clone {
        self.touching.get(key).into_iter().flatten().copied()
    }

    /// Finds them for all handles at once. Large headers have a thousand handles and ten thousand functions.
    pub(super) fn find_touching(&self) -> HashMap<Key<'h>, Vec<&'h Known<'h>>> {
        let mut out: HashMap<Key<'h>, Vec<&'h Known<'h>>> = HashMap::new();
        for known in self.known {
            let sig = &known.func.sig;
            let all = sig
                .params
                .iter()
                .map(|param| &param.ty)
                .chain([&sig.result]);
            let keys: BTreeSet<Key<'h>> = all
                .flat_map(|ty| [Some(ty), self.tree.inner(ty)])
                .flatten()
                .filter_map(|ty| self.key(ty))
                .collect();
            for key in keys {
                out.entry(key).or_default().push(known);
            }
        }
        out
    }

    /// Whether a function gives a handle, as its result or in a place.
    fn gives(&self, known: &Known<'h>, key: &Key<'h>) -> bool {
        let sig = &known.func.sig;
        let mut places = sig
            .params
            .iter()
            .filter_map(|param| self.tree.inner(&param.ty));
        self.key(&sig.result).as_ref() == Some(key)
            || places.any(|of| self.key(of).as_ref() == Some(key))
    }

    fn takes(&self, known: &Known<'h>, key: &Key<'h>) -> bool {
        known
            .func
            .sig
            .params
            .iter()
            .any(|param| self.key(&param.ty).as_ref() == Some(key))
    }

    /// Whether all functions that give this handle take one: the first of them needs `none`. The same goes for
    /// `curl_easy_option_next(prev)`.
    pub(super) fn begins_with_none(&self, known: &Known<'h>, i: usize) -> bool {
        let Some(key) = self.key(&known.func.sig.params[i].ty) else {
            return false;
        };
        let is_same = self.key(&known.func.sig.result).as_ref() == Some(&key);
        if is_same && matches!(known.names[i].as_str(), "prev" | "previous") {
            return true;
        }
        is_same
            && self
                .touching(&key)
                .filter(|it| self.gives(it, &key))
                .all(|it| self.takes(it, &key) && !copies(it))
    }

    /// Refuses a function that gives a handle which somebody else owns: it would be closed twice. `place` is the parameter
    /// that gets it, if it isn't the result.
    pub(super) fn belongs(
        &self,
        known: &Known<'h>,
        ty: &Ty<'_>,
        place: Option<usize>,
    ) -> Result<(), String> {
        let Some(key) = self.key(ty) else {
            return Ok(());
        };
        let Some(close) = self.handles.get(&key).and_then(|used| used.close) else {
            return Ok(());
        };
        let refused = Err(
            "gives a handle that may belong to somebody else, and would be closed twice".to_owned(),
        );
        let is_const = self
            .tree
            .inner(ty)
            .is_some_and(|of| self.tree.bare(of).is_const);
        if is_const {
            return refused;
        }
        match known.fate(place) {
            Fate::Stay => return refused,
            Fate::Free(by) if by.iter().any(|name| name == close) => return Ok(()),
            _ => {}
        }
        if known.func.said.ended_by.is_some() || place.is_none() && known.is_new() {
            return Ok(());
        }
        let parts = &known.words;
        // `SSL_get1_session` counts one more owner.
        let counts = has_word(parts, &["get1", "up"]);
        // `SDL_JoystickFromInstanceID` has only this word, and gives one that is open already.
        let others: Vec<String> = parts
            .iter()
            .filter(|part| *part != "from")
            .cloned()
            .collect();
        if !has_word(&others, MAKING) && known.only_finds() {
            return refused;
        }
        // `lua_newthread(L)` gives a part of `L`.
        let is_part = self.takes(known, &key) && !copies(known);
        // `luaL_newstate` gives a `lua_State`.
        let noun = parts_of(self.handles.get(&key).map_or("", |used| &used.name)).pop();
        let news = parts.iter().filter_map(|part| part.strip_prefix("new"));
        let is_new = news.into_iter().any(|rest| Some(rest) == noun.as_deref());
        let makes = is_new || has_word(parts, MAKING);
        if counts || makes && !has_word(parts, FINDING) && !is_part {
            return Ok(());
        }
        refused
    }

    /// Refuses a function that ends a handle or takes it over, although Mosaic ends it too.
    pub(super) fn ends(
        &self,
        known: &Known<'h>,
        ty: &Ty<'_>,
        doubts: &mut Vec<Doubt>,
    ) -> Result<(), String> {
        let Some(used) = self.key(ty).and_then(|key| self.handles.get(&key)) else {
            return Ok(());
        };
        let Some(close) = used.close.filter(|close| *close != known.func.name) else {
            return Ok(());
        };
        let words = &known.words;
        if known.takes_over() || has_word(words, &["set0", "add0", "push0", "steal", "adopt"]) {
            return Err("takes over a handle, which would be closed twice".to_owned());
        }
        let (Some(word), Some(best)) = (ending(words), ending(&parts(close))) else {
            return Ok(());
        };
        if known.func.sig.params.len() != 1 || word >= FREEING && word != best {
            return Ok(());
        }
        // `sqlite3_close` and `sqlite3_close_v2`, but not `SDL_DestroyWindow` and `SDL_DestroyWindowSurface`.
        let rest = |name: &str, word: usize| {
            // `gzclose_r` and `gzclose_w`
            let name = match name.rsplit_once('_') {
                Some((before, last)) if last.len() == 1 => before,
                _ => name,
            };
            let name = name
                .to_lowercase()
                .replacen(ENDING[word], "", 1)
                .replace('_', "");
            let version = name
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .strip_suffix('v');
            version
                .or(name.strip_suffix("ex"))
                .unwrap_or(&name)
                .to_owned()
        };
        // `BN_clear_free`, and `ASN1_INTEGER_free` for what is also an `ASN1_STRING`.
        let is_last = words.last().is_some_and(|last| last == ENDING[word]);
        let gives_nothing = *self.tree.bare(&known.func.sig.result).kind == Kind::Void;
        let is_same = is_last && word < FREEING && gives_nothing;
        if is_same || rest(known.func.name, word) == rest(close, best) {
            return Err("ends a handle that Mosaic closes by itself".to_owned());
        }
        // `sqlite3_db_release_memory` and `SDL_DestroyWindowSurface` end something else.
        let what = words
            .iter()
            .rposition(|word| has_word(std::slice::from_ref(word), ENDING));
        let what = what.and_then(|at| words[at + 1..].last());
        let is_it = what.is_none_or(|what| parts(&used.name).contains(what));
        if is_it {
            doubts.push(Doubt::new(
                format!("Does this end the `{}` itself?", used.name),
                format!("Mosaic ends it with `{close}`, and nothing can be ended twice."),
            ));
        }
        Ok(())
    }

    /// Asks about a function that ends a handle if a number says so: `SDL_LoadBMP_RW(src, freesrc)`.
    pub(super) fn ends_if(&self, known: &Known<'h>) -> Option<Doubt> {
        let is_flag = |name: &&String| {
            let name = name.to_lowercase();
            let is_like = |word: &&str| name.starts_with(word);
            // An `owner` and a `close_mode` say something else.
            matches!(name.as_str(), "own" | "owns" | "own_it")
                || !name.ends_with("mode")
                    && [
                        "free",
                        "close",
                        "autofree",
                        "autoclose",
                        "take_own",
                        "takeown",
                    ]
                    .iter()
                    .any(is_like)
        };
        let params = &known.func.sig.params;
        let numbers = params
            .iter()
            .zip(&known.names)
            .filter(|(param, _)| self.number(&param.ty).is_some());
        let flag = numbers.map(|(_, name)| name).find(is_flag)?;
        let used = params.iter().zip(&known.names).filter_map(|(param, name)| {
            let used = self.handles.get(&self.key(&param.ty)?)?;
            used.close.map(|close| (name, &used.name, close))
        });
        // `freedst` is about `dst`.
        let (_, name, close) =
            used.min_by_key(|(name, ..)| name.is_empty() || !flag.ends_with(name.as_str()))?;
        Some(Doubt::new(
            format!("Is `{}` always 0?", crate::names::snake(flag)),
            format!(
                "With another number, this seems to end the `{name}`, and Mosaic would end it again with `{close}`."
            ),
        ))
    }

    /// The handles that also end when `close` ends one of `key`, as far as its comment says it: "Destroy the rendering
    /// context for a window and free associated textures."
    fn ends_others(&self, close: &str, key: &Key<'h>, all: &[(Key<'h>, String)]) -> Vec<Doubt> {
        let Some(known) = self.known.iter().find(|known| known.func.name == close) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (other, name) in all.iter().filter(|(other, _)| other != key) {
            let is_child = self
                .touching(other)
                .any(|it| self.gives(it, other) && self.takes(it, key));
            if is_child && known.ends_all(&self.short(name).to_lowercase()) {
                out.push(Doubt::new(
                    format!("Does `{close}` also end each `{name}`?"),
                    "Its documentation seems to say so. Then the program has to end those first, or Mosaic ends them again.",
                ));
            }
        }
        out
    }

    /// Asks about a function that puts a handle into something else: `curl_mime_subparts(part, subparts)` frees it later, and
    /// only its manual says so.
    pub(super) fn keeps(&self, known: &Known<'h>, i: usize) -> Option<Doubt> {
        const PUTTING: &[&str] = &[
            "set", "add", "attach", "append", "insert", "push", "assign", "adopt", "put", "parts",
            "subparts",
        ];
        let params = &known.func.sig.params;
        let used = self.handles.get(&self.key(&params[i].ty)?)?;
        let close = used.close?;
        let is_into = params[..i]
            .iter()
            .any(|param| self.key(&param.ty).is_some());
        if !is_into || !has_word(&known.words, PUTTING) || known.keeps_nothing() {
            return None;
        }
        Some(Doubt::new(
            format!(
                "Does this take over the `{}`, or use it after the call?",
                used.name
            ),
            format!("Mosaic ends it with `{close}` when the program doesn't use it any more."),
        ))
    }

    /// The handles of the given names, the functions that read texts, and the functions in C that close the handles.
    pub(super) fn handle_items(
        &mut self,
        types: &BTreeSet<String>,
        given: &BTreeSet<String>,
        funcs: &[Declared<'h>],
        left_out: &[LeftOut],
    ) -> (Vec<Group>, Vec<Helper>, BTreeSet<&'h str>) {
        let (mut items, mut only_none): (Vec<Item>, Vec<Item>) = (Vec::new(), Vec::new());
        let (mut helpers, mut needed) = (Vec::new(), BTreeSet::new());
        let closable = self.handles.iter().filter(|(_, used)| used.close.is_some());
        let closable: Vec<(Key<'h>, String)> = closable
            .map(|(key, used)| (key.clone(), used.name.clone()))
            .collect();
        for key in std::mem::take(&mut self.order) {
            let Some(mut used) = self
                .handles
                .remove(&key)
                .filter(|used| types.contains(&used.name))
            else {
                continue;
            };
            let handle = Type::Named(used.name.clone());
            let can_close = |item: &Item| match &item.kind {
                ItemKind::Func(it) => {
                    matches!(it.params.as_slice(), [only] if only.ty == handle && only.pass == Pass::In)
                }
                _ => false,
            };
            let mut close = None;
            if let Some(wanted) = used.close {
                match funcs
                    .iter()
                    .find(|it| it.foreign == wanted && can_close(&it.item))
                {
                    Some(found) => {
                        used.doubts
                            .extend(self.ends_others(wanted, &key, &closable));
                        close = Some(found.item.kind.name().to_owned());
                        needed.insert(wanted);
                    }
                    None => {
                        let reason = left_out.iter().find(|it| it.name == wanted);
                        let reason = reason
                            .map_or("doesn't take one handle and nothing else", |it| &it.reason);
                        used.doubts.push(Doubt::new(
                            format!("What closes a `{}`?", used.name),
                            format!("`{wanted}` would, but it {reason}. Without `close:`, nothing gives the memory back."),
                        ));
                    }
                }
            }
            // Nothing gives one, and each function that takes one can do without.
            if !given.contains(&used.name)
                && !used.is_from_elsewhere
                && self.options.wanted.only.is_empty()
            {
                used.is_only_none = true;
                used.doubts.clear();
                used.docs.clear();
                close = None;
            }
            if used.is_from_elsewhere {
                used.doubts.push(Doubt::new(
                    format!("What gives a `{}`?", used.name),
                    "Nothing in this header does that can be declared. Another header can have it.",
                ));
            }
            if let Some(name) = used.reader {
                helpers.push(reader(name, &used.name));
            }
            let kind = ItemKind::Handle(Handle {
                name: used.name,
                foreign: used.foreign,
                close,
            });
            let item = kind.item().docs(used.docs).doubts(used.doubts);
            if used.is_only_none {
                only_none.push(item)
            } else {
                items.push(item)
            }
        }
        let title = "Nothing but `none` can be given for these.".to_owned();
        let groups = vec![
            Group { title: None, items },
            Group {
                title: Some(title),
                items: only_none,
            },
        ];
        (groups, helpers, needed)
    }
}

impl Used<'_> {
    fn new(name: String, foreign: String) -> Self {
        Self {
            name,
            foreign,
            docs: String::new(),
            close: None,
            doubts: Vec::new(),
            is_only_none: false,
            is_from_elsewhere: false,
            reader: None,
        }
    }
}

/// Which of [`ENDING`] a function has in its name.
fn ending(parts: &[String]) -> Option<usize> {
    if parts.iter().any(|part| NOT_ENDING.contains(&part.as_str())) {
        return None;
    }
    ENDING.iter().position(|word| has_word(parts, &[word]))
}

/// Whether the name of a function that ends something says more than the name of the handle and most of the functions that
/// make one: `av_packet_free_side_data` leaves the packet, but `curl_easy_cleanup` belongs to `curl_easy_init`.
fn says_more(words: &[String], handle: &str, made_by: &[&[String]]) -> bool {
    let mut words = words.iter().enumerate().filter_map(|(i, word)| {
        let end = ENDING
            .iter()
            .find(|end| word == *end || end.len() > 3 && word.contains(*end));
        let word = end.map_or(word.clone(), |end| word.replacen(end, "", 1));
        // The first is the name of the library.
        // `curl_slist_free_all`
        let is_version = matches!(word.as_str(), "ex" | "all" | "full" | "np")
            || word.trim_start_matches('v').parse::<u8>().is_ok();
        (i > 0 && word.len() > 1 && !is_version).then_some(word)
    });
    words.any(|word| {
        let short = word.get(..5).unwrap_or(&word);
        let is_like = |made: &String| *made == word || short.len() == 5 && made.starts_with(short);
        let makers = made_by.iter().filter(|made| made.iter().any(is_like));
        !handle.contains(word.as_str())
            && (made_by.is_empty() || makers.count() * 2 < made_by.len())
    })
}

fn copies(known: &Known<'_>) -> bool {
    has_word(
        &known.words,
        &[
            "dup",
            "copy",
            "clone",
            "duplicate",
            "ref",
            "reference",
            "retain",
        ],
    )
}
