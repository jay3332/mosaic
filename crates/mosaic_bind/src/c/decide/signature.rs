//! What a function takes and gives.

use super::{Decide, Reason, has_word, parts};
use crate::c::known::{Fate, Known};
use crate::c::said::Way;
use crate::c::tree::{Kind, Ty};
use crate::docs::{Docs, tidy};
use crate::model::{Doubt, Effect, Func, Int, Item, ItemKind, Param, Pass, Type};
use crate::names::Params;

/// Names of parameters that say how much another one has.
const COUNTS: &[&str] = &[
    "n", "len", "length", "size", "count", "num", "nbyte", "nbytes", "bytes", "nitems", "sz", "cb",
    "nmemb", "number", "amount", "nb", "cnt",
];

/// Names of parameters for memory that isn't a text.
const DATA: &[&str] = &[
    "data", "buf", "buff", "buffer", "blob", "bytes", "mem", "memory", "src", "source", "input",
    "in", "payload",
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

/// Names of parameters for more than one value.
const MANY: &[&str] = &[
    "v", "array", "arr", "list", "vec", "vector", "matrix", "mat", "data", "buf", "buffer", "mem",
    "dst", "dest", "src", "out_data",
];

/// Names of parameters that look like more than one value, and are for one.
const NOT_PLURAL: &[&str] = &[
    "flags", "pos", "bytes", "args", "seconds", "secs", "minutes", "hours", "days", "millis",
    "status",
];

/// Words in the names of functions that need the same place again and again.
const KEEPING: &[&str] = &[
    "lock",
    "unlock",
    "trylock",
    "atomic",
    "once",
    "swap",
    "increment",
    "decrement",
    "inc",
    "dec",
];

const FUNCTION: &str = "takes a function, which can't be given to C";
const STRUCT: &str = "takes a pointer to a struct";
const MEMORY: &str = "takes a pointer to memory that the caller owns";
const HOW_MANY: &str = "takes a pointer, and it isn't clear to how many values";
const POINTER: &str = "takes a pointer to a pointer";
const BOTH: &str = "takes a pointer to a value that it reads and changes";
/// `long long *` where `int64_t` is `long`: as values they are the same, but no compiler takes one pointer for the other.
const OTHER_TYPE: &str = "takes a pointer to numbers of another type with the same size";
/// `sqlite3_filename`: the library looks at what lies around the text, and Mosaic would give it a copy.
const MORE_THAN_TEXT: &str = "takes a text that has to come from the library itself";
const TO_FREE: &str = "gives a text that the caller has to free";
const TWO_COUNTS: &str = "takes a pointer with a size and a number, as `fwrite` does";
const UNKNOWN: &str = "takes something that C has and Mosaic doesn't";
const ANY_NUMBER: &str = "takes any number of arguments";

/// What becomes of a parameter: its type, its way, and whether the next one is the count of its items.
struct Taken {
    ty: Type,
    pass: Pass,
    has_count: bool,
}

/// What isn't certain about a function.
#[derive(Default)]
struct Unsure {
    /// Parameters that are `out`, but the header doesn't say so. By their place, because some have no name.
    outs: Vec<usize>,
    doubts: Vec<Doubt>,
}

impl<'h> Decide<'h> {
    /// Declares a function. One with any number of arguments can need several declarations.
    pub(super) fn func(&mut self, known: &'h Known<'h>) -> Result<Vec<Item>, Reason> {
        let sig = &known.func.sig;
        if known.is_deprecated && self.options.wanted.only.is_empty() {
            return Err("is deprecated".to_owned());
        }
        if known.is_for_windows() && !self.tree.macros.iter().any(|it| it.name == "_WIN32") {
            return Err("is only there on Windows".to_owned());
        }
        if self.hidden.contains(known.func.name) {
            return Err("is hidden by a macro with its name".to_owned());
        }
        let mut unsure = Unsure::default();
        let mut params = Vec::new();
        let mut i = 0;
        while i < sig.params.len() {
            let asked = unsure.outs.len();
            let taken = self.param(known, i, &mut unsure)?;
            unsure.outs[asked..].fill(params.len());
            let name = self.param_name(known, i, &taken.ty, taken.pass);
            params.push((name, taken.ty, taken.pass));
            i += 1 + usize::from(taken.has_count);
        }
        if sig.is_variadic {
            return self.variadic(known, params);
        }
        let result = self.result(known, &mut unsure)?;
        unsure.doubts.extend(self.ends_if(known));
        if sig.is_unsaid {
            unsure.doubts.push(Doubt::new(
                "Does it take nothing?",
                "The header has `()`, which says in C that nobody knows. An argument that is missing is any value.",
            ));
        }
        self.look_for_long(known);
        let item = self.item(known, String::new(), params, result);
        let outs = about_outs(&unsure.outs, &item);
        Ok(vec![item.doubts(outs).doubts(unsure.doubts)])
    }

    /// The function that frees texts, with the handle that these have.
    pub(super) fn frees(&mut self, known: &'h Known<'h>, text: String) -> Item {
        let params = vec![("text".to_owned(), Type::Named(text), Pass::In)];
        let result = if self.tree.bare(&known.func.sig.result).kind == &Kind::Void {
            None
        } else {
            self.given_value(&known.func.sig.result)
        };
        self.item(known, String::new(), params, result.unwrap_or(Type::Void))
    }

    fn look_for_long(&mut self, known: &Known<'h>) {
        let sig = &known.func.sig;
        if sig
            .params
            .iter()
            .map(|param| &param.ty)
            .chain([&sig.result])
            .any(|ty| self.has_long(ty))
        {
            self.with_long.push(known.func.name);
        }
    }

    /// Puts a declaration together. `suffix` makes a name of its own for one of several.
    fn item(
        &mut self,
        known: &Known<'h>,
        suffix: String,
        params: Vec<(String, Type, Pass)>,
        result: Type,
    ) -> Item {
        let foreign = known.func.name;
        let mut needs = self.options.wanted.needs(foreign);
        let mut names = Params::default();
        let mut out: Vec<Param> = Vec::with_capacity(params.len());
        for (name, ty, pass) in params {
            // `sqlite3_blob_open(sqlite3 *db, const char *zDb, …)`
            let is_text = matches!(&ty, Type::String) || ty == Type::String.optional();
            let is_taken = |name: &str| out.iter().any(|it| it.name == name);
            let name = if is_text && name != "text" && is_taken(&crate::names::snake(&name)) {
                names.name(&format!("{name}_name"))
            } else {
                names.name(&name)
            };
            let is_path = is_text && PATHS.contains(&name.as_str());
            if is_path && !needs.iter().any(|service| service == "files") {
                needs.push("files".to_owned());
            }
            out.push(Param { name, ty, pass });
        }
        // What can be `none` can be left out if everything behind it can.
        for param in out.iter_mut().rev() {
            match (param.pass, &param.ty) {
                (Pass::Out, _) => {}
                (_, Type::Optional(_)) => param.pass = Pass::Optional,
                _ => break,
            }
        }
        let name = if suffix.is_empty() {
            self.funcs[foreign].clone()
        } else {
            self.names.function(&format!("{foreign}_{suffix}"))
        };
        let effect = if known.func.said.is_const || self.options.wanted.is_pure(foreign) {
            Effect::Pure
        } else {
            Effect::Acts {
                needs,
                is_async: false,
            }
        };
        let foreign = (name != foreign).then(|| foreign.to_owned());
        let kind = ItemKind::Func(Func {
            name,
            foreign,
            params: out,
            result,
            effect,
        });
        let docs = if known.is_shared || !self.section(known).is_empty() {
            String::new()
        } else {
            self.func_docs(known)
        };
        kind.item().docs(docs)
    }

    fn func_docs(&self, known: &Known<'h>) -> String {
        let said = &known.said;
        let text = if said.text.is_empty() {
            &said.title
        } else {
            &said.text
        };
        if self.options.wanted.docs != Docs::Full {
            let docs = self.docs(text);
            return if docs.is_empty() && !said.returns.is_empty() {
                self.docs(&format!("Gives {}", said.returns))
            } else {
                docs
            };
        }
        let mut all = text.clone();
        let params = said.params.iter().filter(|param| !param.text.is_empty());
        let list: Vec<String> = params
            .map(|param| format!("- `{}`: {}", param.name, param.text))
            .collect();
        if !list.is_empty() {
            all = format!("{all}\n\n{}", list.join("\n"));
        }
        if !said.returns.is_empty() {
            all = format!("{all}\n\nGives {}", said.returns);
        }
        tidy(&all, Docs::Full)
    }

    fn param(
        &mut self,
        known: &'h Known<'h>,
        i: usize,
        unsure: &mut Unsure,
    ) -> Result<Taken, Reason> {
        let ty = &known.func.sig.params[i].ty;
        let one = |ty| {
            Ok(Taken {
                ty,
                pass: Pass::In,
                has_count: false,
            })
        };
        if let Some(ty) = self.enum_value(ty).or_else(|| self.number(ty)) {
            return one(ty);
        }
        let can_be_none = known.can_be_none(i);
        if let Some(name) = self.handle(ty) {
            self.ends(known, ty, &mut unsure.doubts)?;
            let is_optional = can_be_none == Some(true) && known.func.sig.params.len() > 1
                || self.begins_with_none(known, i);
            unsure.doubts.extend(self.keeps(known, i));
            let ty = Type::Named(name);
            return one(if is_optional { ty.optional() } else { ty });
        }
        match self.pointer(known, i, unsure) {
            // What has no place in Mosaic, but doesn't have to be there. Without memory to fill, most functions do nothing.
            Err(_)
                if can_be_none == Some(true)
                    && !self.is_only_memory(known)
                    && self.tree.inner(ty).is_some()
                    && !self.fills(known, i) =>
            {
                let what = self.param_name(known, i, &Type::Named(String::new()), Pass::In);
                one(self.only_none(ty, &what))
            }
            other => other,
        }
    }

    /// Whether a place gets one value, although no comment says so: the length of the text that a function gives, a flag, or
    /// one of several of which the others are described.
    fn is_for_one(&self, known: &Known<'h>, i: usize) -> bool {
        const FLAGS: &[&str] = &[
            "isnum", "isnull", "isint", "isok", "isnew", "isset", "found", "success", "ok",
        ];
        let sig = &known.func.sig;
        let name = known.names[i].to_lowercase();
        let of = self.tree.inner(&sig.params[i].ty);
        let is_size = of.is_some_and(|of| matches!(of.kind, Kind::Named("size_t")));
        let result = self
            .tree
            .inner(&sig.result)
            .map(|of| self.tree.bare(of).kind);
        let is_text = matches!(result, Some(Kind::Char));
        let is_place = |k: &usize| {
            let of = self
                .tree
                .inner(&sig.params[*k].ty)
                .filter(|of| !self.tree.bare(of).is_const);
            *k != i && of.is_some_and(|of| self.number(of).is_some())
        };
        let others: Vec<Option<Way>> = (0..sig.params.len())
            .filter(is_place)
            .map(|k| known.way(k))
            .collect();
        is_text && (is_size || self.is_count(known, i))
            || FLAGS.contains(&name.as_str())
            || others.len() > 1 && others.iter().all(|way| *way == Some(Way::Out))
    }

    /// Whether a function writes many values to the place of a parameter, which has its size next to it.
    fn fills(&self, known: &Known<'h>, i: usize) -> bool {
        let of = self
            .tree
            .inner(&known.func.sig.params[i].ty)
            .map(|of| self.tree.bare(of));
        of.is_some_and(|of| {
            !of.is_const && !matches!(of.kind, Kind::Func(_) | Kind::Pointer(_) | Kind::Record(_))
        }) && (self.is_count(known, i + 1) || self.is_count_before(known, i))
    }

    /// A parameter that is neither a number nor a handle.
    fn pointer(
        &mut self,
        known: &'h Known<'h>,
        i: usize,
        unsure: &mut Unsure,
    ) -> Result<Taken, Reason> {
        let tree = self.tree;
        let ty = &known.func.sig.params[i].ty;
        let one = |ty| {
            Ok(Taken {
                ty,
                pass: Pass::In,
                has_count: false,
            })
        };
        let refused = |reason: &str| Err(reason.to_owned());
        let can_be_none = known.can_be_none(i);
        let text = || {
            one(if can_be_none == Some(true) {
                Type::String.optional()
            } else {
                Type::String
            })
        };
        let Some(of) = tree.inner(ty) else {
            return match tree.bare(ty).kind {
                Kind::Func(_) => Err(FUNCTION.to_owned()),
                Kind::Record(_) => self.structure(ty).map_or_else(
                    || Err("takes a struct that has more than numbers and texts".to_owned()),
                    one,
                ),
                _ => Err(UNKNOWN.to_owned()),
            };
        };
        let bare = tree.bare(of);
        let is_array = matches!(tree.bare(ty).kind, Kind::Array(_, Some(_)));
        let is_followed = !is_array && self.is_count(known, i + 1);
        // `g_base64_decode(text, &out_len)`: that isn't the length of the text.
        let next = known.func.sig.params.get(i + 1);
        let is_wide = self
            .number(of)
            .is_some_and(|of| !matches!(of, Type::Int(Int::Uint8 | Int::Int8) | Type::Bool));
        let has_count = is_followed
            && next.is_some_and(|next| tree.inner(&next.ty).is_none())
            && self.is_its_count(known, i, is_wide);
        // `gzfwrite(buf, size, nitems, file)`: the bytes are as many as both together.
        let next = known.func.sig.params.get(i + 2);
        if has_count
            && self.is_count(known, i + 2)
            && next.is_some_and(|next| tree.inner(&next.ty).is_none())
        {
            return refused(TWO_COUNTS);
        }
        let is_record = matches!(bare.kind, Kind::Record(_));
        if known.func.sig.params.len() == 1 && !is_record && self.only_frees(known) {
            return refused("frees memory that Mosaic has no name for");
        }
        let words = parts(&known.names[i]);
        // `png_set_keep_unknown_chunks(…, chunk_list, num_chunks)` has five bytes for each.
        if has_count && !is_wide && counts_things(&known.names[i + 1]) {
            unsure.doubts.push(Doubt::new(
                format!("Is `{}` the number of bytes?", crate::names::snake(&known.names[i + 1])),
                "Mosaic gives the number of bytes there. If each of them is more than one, others would be read beyond the end.",
            ));
        }
        // `g_object_unref(gpointer object)`
        if *bare.kind == Kind::Void
            && known.func.sig.params.len() == 1
            && let Some(name) = self.ended_by(known.func.name)
        {
            return one(Type::Named(name));
        }
        match (bare.kind, bare.is_const) {
            (Kind::Func(_), _) => match self.constant_handle(ty) {
                // Without the constant, the library would keep a text that Mosaic takes back.
                Some(name) => one(Type::Named(name)),
                None => refused(FUNCTION),
            },
            (Kind::Char, true) if self.is_own_text(ty) => refused(MORE_THAN_TEXT),
            (Kind::Char, true) => {
                let is_data =
                    has_word(&words, DATA) && !has_word(&words, &["text", "string", "str"]);
                if has_count && (is_data || self.is_length(known, i + 1)) {
                    return Ok(Taken {
                        ty: Type::Bytes,
                        pass: Pass::In,
                        has_count,
                    });
                }
                text()
            }
            (Kind::Void, true) if has_count => Ok(Taken {
                ty: Type::Bytes,
                pass: Pass::In,
                has_count,
            }),
            // `void *data` for a function that isn't there.
            (Kind::Void, false) if can_be_none != Some(false) && self.has_callback(known) => {
                let what = self.param_name(known, i, &Type::Named(String::new()), Pass::In);
                one(self.only_none(ty, &what))
            }
            (Kind::Void | Kind::Char, _) => refused(MEMORY),
            (
                Kind::Int {
                    bits: 8,
                    is_signed: false,
                },
                true,
            ) if !has_count && is_text(of, &words) => text(),
            (Kind::Record(_), true) => refused(STRUCT),
            (Kind::Record(_), false) => {
                if known.way(i) == Some(Way::Out)
                    && !known.is_many(i, false)
                    && let Some(ty) = self.structure(of)
                {
                    return Ok(Taken {
                        ty,
                        pass: Pass::Out,
                        has_count: false,
                    });
                }
                refused(STRUCT)
            }
            (Kind::Pointer(_), _) => self.place(known, i, of),
            (_, true) => {
                let Some(number) = self.number(of) else {
                    return Err(UNKNOWN.to_owned());
                };
                if !has_count {
                    refused(HOW_MANY)
                } else if self.is_exactly(of) {
                    Ok(Taken {
                        ty: number.list(),
                        pass: Pass::In,
                        has_count,
                    })
                } else {
                    refused(OTHER_TYPE)
                }
            }
            (_, false) => {
                let Some(number) = self.number(of) else {
                    return Err(UNKNOWN.to_owned());
                };
                let case = self.enum_value(of);
                let name = known.names[i].as_str();
                // `unsigned long *pixels_return, int npixels`
                let name = name.strip_suffix("_return").unwrap_or(name);
                let is_plural = name.len() > 3
                    && name.ends_with('s')
                    && !name.ends_with("ss")
                    && !name.ends_with("us")
                    && !name.starts_with("min_")
                    && !name.starts_with("max_");
                let is_byte = matches!(number, Type::Int(Int::Uint8 | Int::Int8));
                let is_many = is_array
                    || is_followed
                    || self.is_perhaps_counted(known, i, name)
                    || self.is_count_before(known, i)
                    || is_plural && !has_word(&words, NOT_PLURAL)
                    || has_word(&words, MANY)
                    || known.is_many(i, is_byte);
                match known.way(i) {
                    _ if is_many => refused(MEMORY),
                    Some(Way::Both) => refused(BOTH),
                    // `SDL_AtomicLock(lock)`
                    None if parts(known.func.name)
                        .iter()
                        .any(|part| KEEPING.contains(&part.as_str())) =>
                    {
                        refused(BOTH)
                    }
                    Some(Way::In) => refused(HOW_MANY),
                    // `unsigned char *md` is memory for a digest, unless something says that it is one number.
                    None if is_byte && !self.is_for_one(known, i) => refused(MEMORY),
                    _ if !self.is_exactly(of) && case.is_none() => refused(OTHER_TYPE),
                    way => {
                        if way.is_none() && !self.is_for_one(known, i) {
                            unsure.outs.push(i);
                        }
                        Ok(Taken {
                            ty: case.map_or(number, Type::optional),
                            pass: Pass::Out,
                            has_count: false,
                        })
                    }
                }
            }
        }
    }

    /// A pointer to a pointer: a place for a handle or a text that the function gives.
    fn place(&mut self, known: &'h Known<'h>, i: usize, of: &'h Ty<'h>) -> Result<Taken, Reason> {
        let out = |ty: Type| {
            Ok(Taken {
                ty: ty.optional(),
                pass: Pass::Out,
                has_count: false,
            })
        };
        if let Some(name) = self.handle(of) {
            let words = &known.words;
            if known.is_many(i, false)
                || self.is_count(known, i + 1)
                || self.is_count_before(known, i)
            {
                return Err("takes several handles at once".to_owned());
            }
            if has_word(words, &["free", "destroy", "delete", "close", "unref"])
                || known.way(i) == Some(Way::Both)
            {
                return Err("takes a place with a handle, and changes it".to_owned());
            }
            // `const` can differ for the pointer itself, but not for one in a place.
            let is_const = self
                .tree
                .inner(of)
                .is_some_and(|of| self.tree.bare(of).is_const);
            if of.is_const || is_const != self.is_const_handle(of) {
                return Err(
                    "takes a place for a pointer to something `const`, which is another type"
                        .to_owned(),
                );
            }
            self.belongs(known, of, Some(i))?;
            return out(Type::Named(name));
        }
        let inner = self.tree.inner(of).map(|of| self.tree.bare(of));
        if inner.is_some_and(|inner| *inner.kind == Kind::Char && !inner.is_const)
            && known.way(i) != Some(Way::Both)
        {
            let Fate::Free(by) = known.fate(Some(i)) else {
                return Err(POINTER.to_owned());
            };
            if let Some(free) = self.frees_text(&by) {
                return out(self.text_handle(free));
            }
        }
        Err(POINTER.to_owned())
    }

    fn result(&mut self, known: &'h Known<'h>, unsure: &mut Unsure) -> Result<Type, Reason> {
        let tree = self.tree;
        let ty = &known.func.sig.result;
        if *tree.bare(ty).kind == Kind::Void {
            return Ok(Type::Void);
        }
        if let Some(ty) = self.given_value(ty) {
            return Ok(ty);
        }
        if let Some(name) = self.handle(ty) {
            self.belongs(known, ty, None)?;
            return Ok(Type::Named(name).optional());
        }
        let Some(of) = tree.inner(ty) else {
            return match tree.bare(ty).kind {
                Kind::Record(_) => self.structure(ty).ok_or_else(|| {
                    "gives a struct that has more than numbers and texts".to_owned()
                }),
                _ => Err("gives something that C has and Mosaic doesn't".to_owned()),
            };
        };
        let bare = tree.bare(of);
        match (bare.kind, bare.is_const) {
            (Kind::Func(_), _) => Err("gives a function of C".to_owned()),
            (Kind::Char, true) => match known.fate(None) {
                Fate::Free(by) if !by.is_empty() => Err(TO_FREE.to_owned()),
                _ => Ok(Type::String.optional()),
            },
            (Kind::Char, false)
            | (
                Kind::Int {
                    bits: 8,
                    is_signed: false,
                },
                false,
            ) if *bare.kind == Kind::Char || is_text(of, &[]) => {
                match known.fate(None) {
                    Fate::Stay => {}
                    Fate::Free(by) => {
                        // The type has to be the one that the handle has.
                        let free = (*bare.kind == Kind::Char).then(|| self.frees_text(&by)).flatten();
                        return match free {
                            Some(free) => Ok(self.text_handle(free).optional()),
                            None => Err(TO_FREE.to_owned()),
                        };
                    }
                    Fate::Unsaid => unsure.doubts.push(Doubt::new(
                        "Does the caller have to free the text?",
                        "It is a `char *` without `const`, and Mosaic copies it and never frees it.",
                    )),
                }
                Ok(Type::String.optional())
            }
            // `const unsigned char *sqlite3_column_text(…)`
            (
                Kind::Int {
                    bits: 8,
                    is_signed: false,
                },
                true,
            ) => {
                let words = &known.words;
                if !is_text(of, words) {
                    unsure.doubts.push(Doubt::new(
                        "Is this a text that ends with a 0?",
                        "It is a `const unsigned char *`, which can be bytes too. Those would be read beyond their end.",
                    ));
                }
                Ok(Type::String.optional())
            }
            (Kind::Record(_), _) => {
                Err("gives a pointer to a struct that nothing takes".to_owned())
            }
            (Kind::Void, _) => Err("gives a pointer to memory".to_owned()),
            _ => Err("gives a pointer to something other than a text".to_owned()),
        }
    }

    /// `curl_easy_setopt(handle, option, …)`: a declaration for each type that the last argument can have. That it takes
    /// one, and which, depends on the option before it, which is of an enum. `printf` has a text there.
    fn variadic(
        &mut self,
        known: &'h Known<'h>,
        params: Vec<(String, Type, Pass)>,
    ) -> Result<Vec<Item>, Reason> {
        let sig = &known.func.sig;
        let is_option = sig
            .params
            .last()
            .is_some_and(|param| matches!(self.tree.bare(&param.ty).kind, Kind::Enum(_)));
        if !is_option || known.func.said.format.is_some() {
            return Err(ANY_NUMBER.to_owned());
        }
        let result = self.result(known, &mut Unsure::default())?;
        let words = &known.words;
        let is_getter = has_word(words, &["get", "getinfo"]);
        let mut kinds: Vec<(String, Type)> = Vec::new();
        if is_getter {
            kinds.push(("int64".into(), Type::Int(Int::Int64)));
            kinds.push(("float".into(), Type::Float));
        } else {
            kinds.push(("string".into(), Type::String));
            kinds.push(("int64".into(), Type::Int(Int::Int64)));
            // Handles that the program can make, if something says that an option takes one.
            let own = params.first().map(|(_, ty, _)| ty.clone());
            for other in self.known {
                let result = &other.func.sig.result;
                if let Some(name) = self.handle(result) {
                    let ty = Type::Named(name.clone());
                    let is_wanted = self.is_for_option(known, result);
                    if own.as_ref() != Some(&ty)
                        && is_wanted
                        && !kinds.iter().any(|(_, it)| *it == ty)
                    {
                        kinds.push((crate::names::snake(&self.short(&name)), ty));
                    }
                }
            }
        }
        let mut out = Vec::new();
        for (kind, ty) in kinds {
            let mut params = params.clone();
            params.push((
                "value".into(),
                ty,
                if is_getter { Pass::Out } else { Pass::In },
            ));
            out.push(self.item(known, kind, params, result.clone()));
        }
        let option = params.last().map_or("option", |(name, ..)| name);
        let text = if is_getter {
            ""
        } else {
            " A text is only there during the call, so the library has to copy it."
        };
        for item in out.iter_mut().skip(1) {
            item.docs.clear();
        }
        if let Some(first) = out.first_mut() {
            first.doubts.push(Doubt::new(
                format!("Which of the declarations for `{}` does each `{option}` need?", known.func.name),
                format!("C can't check the type of `value`, and with a wrong one it reads or writes any memory.{text}"),
            ));
        }
        Ok(out)
    }

    /// Whether a text has a type of its own that the library also gives.
    fn is_own_text(&self, ty: &Ty<'h>) -> bool {
        let Kind::Named(name) = ty.kind else {
            return false;
        };
        let gives =
            |known: &Known<'h>| matches!(known.func.sig.result.kind, Kind::Named(it) if it == name);
        self.known.iter().any(gives)
    }

    /// Whether the last parameter, which is of an enum, has a value for handles of this type: its name or its comment has the
    /// name of the type, as in `CURLOPT_MIMEPOST`, or "a list, struct curl_slist kind".
    fn is_for_option(&mut self, known: &Known<'h>, handle: &Ty<'h>) -> bool {
        let Some(used) = self.key(handle).and_then(|key| self.handles.get(&key)) else {
            return false;
        };
        if used.close.is_none() && used.doubts.is_empty() {
            return false;
        }
        let foreign = used
            .foreign
            .trim_start_matches("struct ")
            .trim_end_matches('*')
            .to_owned();
        let short = self.short(&used.name).to_lowercase();
        let Some(Kind::Enum(id)) =
            (known.func.sig.params.last()).map(|param| self.tree.bare(&param.ty).kind)
        else {
            return false;
        };
        let is_library = foreign.eq_ignore_ascii_case(&crate::names::module(self.header));
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        let foreign_small = foreign.to_lowercase();
        self.tree.enums[*id].constants.iter().any(|constant| {
            let mut parts = constant.name.split('_').skip(1);
            let docs = self.sources.of(self.tree, constant.at, constant.at);
            parts.any(|part| short.len() > 3 && part.to_lowercase().starts_with(&short))
                || docs.split(|c| !is_part(c)).any(|word| {
                    word == foreign
                        || !is_library && word.to_lowercase().starts_with(&foreign_small)
                })
        })
    }

    /// Whether memory is all that a function takes, as `sqlite3_msize` does. It has nothing to do without it.
    fn is_only_memory(&self, known: &Known<'h>) -> bool {
        let [param] = known.func.sig.params.as_slice() else {
            return false;
        };
        let of = self.tree.inner(&param.ty).map(|of| self.tree.bare(of).kind);
        matches!(of, Some(Kind::Void | Kind::Char))
    }

    /// Whether a function only frees what it is given.
    fn only_frees(&self, known: &Known<'h>) -> bool {
        let words = &known.words;
        *self.tree.bare(&known.func.sig.result).kind == Kind::Void
            && has_word(words, &["free", "destroy", "delete", "release"])
    }

    /// Whether a function takes a function that can be `none`.
    fn has_callback(&self, known: &Known<'h>) -> bool {
        known.func.sig.params.iter().any(|param| {
            self.tree
                .inner(&param.ty)
                .is_some_and(|of| matches!(self.tree.bare(of).kind, Kind::Func(_)))
        })
    }

    /// Whether the parameter before says how many items one has: `n, array`, but not `text, n, out`.
    fn is_count_before(&self, known: &Known<'h>, i: usize) -> bool {
        // A handle isn't what is counted.
        let is_pointer = |ty: &Ty<'_>| self.tree.inner(ty).is_some() && self.key(ty).is_none();
        i > 0
            && self.is_count(known, i - 1)
            && !(i > 1 && is_pointer(&known.func.sig.params[i - 2].ty))
    }

    /// Whether what follows a place for a number can be how many of them there is room for: `out, olen`, or a number without
    /// a name behind a pointer without one. `map, nmap` too, with this name for the place.
    fn is_perhaps_counted(&self, known: &Known<'h>, i: usize, of: &str) -> bool {
        let Some(next) = known.func.sig.params.get(i + 1) else {
            return false;
        };
        let name = known.names[i + 1].to_lowercase();
        matches!(self.number(&next.ty), Some(Type::Int(_)))
            && (["len", "length", "size"]
                .iter()
                .any(|end| name.ends_with(end))
                || of.len() > 1 && name.strip_prefix('n').is_some_and(|name| name == of)
                || name.is_empty() && known.names[i].is_empty() && known.way(i).is_none())
    }

    /// Whether the count behind a pointer is that of its items: `key, key_len` and `data, size`, but not `pcm, frame_size`,
    /// which has as many numbers for each frame as there are channels. A wrong one would be read beyond the end.
    fn is_its_count(&self, known: &Known<'h>, i: usize, is_wide: bool) -> bool {
        const PLAIN: &[&str] = &[
            "max", "maximum", "min", "in", "out", "input", "output", "total", "buf", "buffer",
            "data", "byte", "octet", "char", "src", "source", "content", "array", "list",
            "element", "item", "value", "entry", "entrie",
        ];
        let (name, next) = (&known.names[i], &known.names[i + 1]);
        let ty = match known.func.sig.params[i + 1].ty.kind {
            Kind::Named(name) => name,
            _ => "",
        };
        let is_other = |name: &str| {
            has_word(&parts(name), &["frames", "samples"])
                || !is_wide && has_word(&parts(name), &["nitems", "nmemb", "items", "elements"])
        };
        if is_other(ty) || is_other(next) {
            return false;
        }
        let about: Vec<String> = parts(next)
            .into_iter()
            .map(|word| {
                let short = COUNTS.iter().filter(|count| count.len() > 2);
                let short = short.filter_map(|count| word.strip_suffix(count));
                let short = short.min_by_key(|rest| rest.len()).unwrap_or(&word);
                short.strip_suffix('s').unwrap_or(short).to_owned()
            })
            .filter(|word| word.len() > 1 && !COUNTS.contains(&word.as_str()))
            .filter(|word| !PLAIN.contains(&word.as_str()))
            .collect();
        let plain = name.replace('_', "").to_lowercase();
        let of = parts(name);
        plain.is_empty()
            || about.is_empty()
            || about.iter().any(|word| {
                plain.contains(word.as_str())
                    || of
                        .iter()
                        .any(|of| of.len() > 2 && word.starts_with(of.trim_end_matches('s')))
            })
    }

    /// Whether a parameter is the length of the only text before it, as in `lua_pushlstring(L, s, len)`: then a wrong one is
    /// read beyond the end, and none means "up to the 0". In `strncmp(a, b, n)` it is only a limit.
    fn is_length(&self, known: &Known<'h>, i: usize) -> bool {
        let params = &known.func.sig.params;
        let words = parts(&known.names[i]);
        let is_signed = matches!(
            self.number(&params[i].ty),
            Some(Type::Int(Int::Int32 | Int::Int64 | Int::Int8 | Int::Int16))
        );
        let is_same = i > 1 && self.tree.is_same(&params[i - 2].ty, &params[i - 1].ty);
        !is_signed
            && !is_same
            && has_word(&words, &["len", "length", "size", "sz"])
            && !has_word(&words, &["max", "limit"])
    }

    /// Whether a parameter says how many items another one has.
    fn is_count(&self, known: &Known<'h>, i: usize) -> bool {
        let Some(param) = known.func.sig.params.get(i) else {
            return false;
        };
        // `uLongf *destLen` says how much room there is, and gets how much is used.
        let ty = self
            .number(&param.ty)
            .or_else(|| self.number(self.tree.inner(&param.ty)?));
        matches!(ty, Some(Type::Int(_))) && {
            // "The fourth argument is the number of bytes"
            let noun = known.names[i].is_empty().then(|| known.noun(i)).flatten();
            let parts = parts(noun.as_ref().unwrap_or(&known.names[i]));
            COUNTS.iter().any(|word| has_word(&parts, &[word]))
                || known.names[i].is_empty()
                    && self.tree.inner(&param.ty).is_none()
                    && matches!(param.ty.kind, Kind::Named("size_t"))
        }
    }
}

/// Whether a name is about a number of things that have a name of their own: `num_chunks`, but not `n_bytes`.
fn counts_things(name: &str) -> bool {
    let words = parts(name);
    words.len() > 1
        && matches!(words[0].as_str(), "n" | "num" | "nb" | "number")
        && words.last().is_some_and(|last| {
            last.len() > 2
                && last.ends_with('s')
                && !has_word(std::slice::from_ref(last), &["bytes", "chars", "octets"])
        })
}

/// Whether bytes are a text: their type or the name of what they are for says so.
fn is_text(of: &Ty<'_>, words: &[String]) -> bool {
    let is_char = match &of.kind {
        // `xmlChar`, `FcChar8`, but not `Uint8`.
        Kind::Named(name) => name.to_lowercase().contains("char") && *name != "uchar",
        _ => false,
    };
    is_char
        || has_word(
            words,
            &[
                "text", "string", "str", "name", "utf8", "msg", "message", "title",
            ],
        )
}

/// The doubt about pointers to numbers, with their names in the declaration.
fn about_outs(places: &[usize], item: &Item) -> Option<Doubt> {
    let ItemKind::Func(func) = &item.kind else {
        return None;
    };
    let names: Vec<String> = places
        .iter()
        .filter_map(|i| func.params.get(*i))
        .map(|param| format!("`{}`", param.name))
        .collect();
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
