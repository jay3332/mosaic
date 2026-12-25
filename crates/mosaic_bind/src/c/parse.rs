//! Reads the declarations of C. What it doesn't know is skipped up to its end, and remembered.

use std::collections::{BTreeMap, HashMap};

use super::lexer::{At, Kind as Token, Tokens};
use super::tree::{
    Access, Attributes, Constant, Enum, Field, Func, Header, Kind, Param, Record, Sig, Sizes, Ty,
    Unread, Variable,
};
use super::value::{self, Value};
use super::words::{IGNORED, Specifier, WITH_PARENTHESES, begins_type};

/// How many declarators, structs and parameters can be inside of each other. The standard of C asks for 63.
const DEPTH: u32 = 80;

/// How many times `*`, `[]` and `()` can be on one type. The standard of C asks for 12.
const STEPS: u32 = 400;

/// Reads everything that a preprocessed header declares.
pub(super) fn parse<'a>(read: &Tokens<'a>) -> Header<'a> {
    let mut parser = Parser {
        read,
        at: 0,
        depth: 0,
        steps: 0,
        no_type: None,
        records: HashMap::new(),
        enums: HashMap::new(),
        funcs: HashMap::new(),
        out: Header {
            funcs: Vec::new(),
            records: Vec::new(),
            enums: Vec::new(),
            typedefs: BTreeMap::new(),
            variables: Vec::new(),
            macros: read.macros.clone(),
            files: read.files.clone(),
            values: HashMap::new(),
            sizes: sizes(read),
            unread: Vec::new(),
            no_types: Vec::new(),
        },
    };
    parser.all();
    parser.out
}

/// What the compiler says about its target, in the macros that it defines itself.
fn sizes(read: &Tokens<'_>) -> Sizes {
    let defined = |name: &str| read.macros.iter().find(|it| it.name == name);
    let bits = |name: &str| {
        let bytes: u32 = defined(name)?.value.parse().ok()?;
        Some(bytes * 8)
    };
    // Visual Studio's compiler says only this. `long` has 32 bits there.
    let pointer = if defined("_WIN64").is_some() { 64 } else { 32 };
    Sizes {
        long: bits("__SIZEOF_LONG__").unwrap_or(32),
        pointer: bits("__SIZEOF_POINTER__").unwrap_or(pointer),
        is_int64_long: defined("__INT64_TYPE__").is_some_and(|it| !it.value.contains("long long")),
        is_char_unsigned: defined("__CHAR_UNSIGNED__").is_some(),
    }
}

struct Parser<'t, 'a> {
    read: &'t Tokens<'a>,
    at: usize,
    /// Declarators, structs and parameters around this place.
    depth: u32,
    /// `*`, `[]` and `()` on the type that is being read, with those of the types that it is in.
    steps: u32,
    /// The last word that should have been a type and isn't one.
    no_type: Option<&'a str>,
    /// Places in the header, by tag.
    records: HashMap<&'a str, usize>,
    enums: HashMap<&'a str, usize>,
    /// Places in the header, by name.
    funcs: HashMap<&'a str, usize>,
    out: Header<'a>,
}

/// Something that isn't understood.
#[derive(Debug)]
struct Strange;

type Read<T> = Result<T, Strange>;

/// What stands before the names in a declaration.
struct Specifiers<'a> {
    ty: Ty<'a>,
    is_typedef: bool,
    said: Said<'a>,
}

/// What words around a declaration say.
#[derive(Clone, Default)]
struct Said<'a> {
    func: Attributes<'a>,
    /// `_Nullable`
    can_be_null: Option<bool>,
    /// `mode(DI)`: the bits of a whole number.
    bits: Option<u32>,
    /// `vector_size(16)`, which makes something else out of a number.
    is_vector: bool,
}

impl<'a> Said<'a> {
    fn add(&mut self, other: Self) {
        let Self {
            func,
            can_be_null,
            bits,
            is_vector,
        } = other;
        self.func.is_const |= func.is_const;
        self.func.is_deprecated |= func.is_deprecated;
        match (&mut self.func.nonnull, func.nonnull) {
            (Some(all), Some(more)) if !all.is_empty() && !more.is_empty() => all.extend(more),
            // An empty list is for all parameters.
            (Some(all), Some(_)) => all.clear(),
            (none, some) => *none = none.take().or(some),
        }
        self.func.format = self.func.format.or(func.format);
        self.func.access.extend(func.access);
        self.func.ended_by = self.func.ended_by.or(func.ended_by);
        self.can_be_null = self.can_be_null.or(can_be_null);
        self.bits = self.bits.or(bits);
        self.is_vector |= is_vector;
    }

    /// The type after what attributes make of it.
    fn on(&self, mut ty: Ty<'a>, sizes: Sizes) -> Ty<'a> {
        if self.is_vector {
            ty.kind = Kind::Other("a vector");
        } else if let Some(bits) = self.bits {
            match &mut ty.kind {
                Kind::Int { is_signed, .. } | Kind::Long { is_signed, .. } => {
                    let is_signed = *is_signed;
                    // The first type with this size, as gcc takes it.
                    ty.kind = if bits == 64 && sizes.long == 64 {
                        Kind::Long { bits, is_signed }
                    } else {
                        Kind::Int { bits, is_signed }
                    }
                }
                _ => ty.kind = Kind::Other("a number with another size"),
            }
        }
        ty
    }
}

/// A declarator: a name, if there is one, and the type around it.
struct Declared<'a> {
    name: Option<&'a str>,
    ty: Ty<'a>,
    said: Said<'a>,
    /// `f(a, b)` with the types behind it, as they were written long ago.
    has_old_params: bool,
}

impl<'a> Parser<'_, 'a> {
    fn text(&self) -> &'a str {
        self.text_at(0)
    }

    fn text_at(&self, n: usize) -> &'a str {
        self.read.tokens.get(self.at + n).map_or("", |t| t.text)
    }

    fn is_at_end(&self) -> bool {
        self.at >= self.read.tokens.len()
    }

    fn place(&self) -> At {
        self.place_of(self.at)
    }

    fn place_of(&self, token: usize) -> At {
        let last = self.read.tokens.len().saturating_sub(1);
        let token = self.read.tokens.get(token.min(last));
        token.map_or_else(At::default, |t| t.at)
    }

    /// The line of the token before this one.
    fn end(&self) -> At {
        self.place_of(self.at.saturating_sub(1))
    }

    fn is_word(&self, n: usize) -> bool {
        let token = self.read.tokens.get(self.at + n);
        token.is_some_and(|t| t.kind == Token::Word)
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_it = !self.is_at_end() && self.text() == text;
        self.at += usize::from(is_it);
        is_it
    }

    fn expect(&mut self, text: &str) -> Read<()> {
        if self.eat(text) { Ok(()) } else { Err(Strange) }
    }

    fn word(&mut self) -> Read<&'a str> {
        if !self.is_word(0) {
            return Err(Strange);
        }
        self.at += 1;
        Ok(self.read.tokens[self.at - 1].text)
    }

    /// Goes behind the bracket that belongs to the one here. Without one, behind this token.
    fn skip_brackets(&mut self) {
        let mut depth = 0u32;
        while let Some(token) = self.read.tokens.get(self.at) {
            self.at += 1;
            match token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 {
                return;
            }
        }
    }

    /// Goes to one of `ends`, over everything in brackets.
    fn skip_to(&mut self, ends: &[&str]) {
        while !self.is_at_end() && !ends.contains(&self.text()) {
            self.skip_brackets();
        }
    }

    /// Goes to the end of a declaration: behind its `;`, or the `}` of the body of a function.
    fn skip_declaration(&mut self) {
        let mut has_params = false;
        while !self.is_at_end() {
            match self.text() {
                ";" => {
                    self.at += 1;
                    return;
                }
                "{" => {
                    self.skip_brackets();
                    if has_params {
                        return;
                    }
                }
                word => {
                    has_params |= word == "(";
                    self.skip_brackets();
                }
            }
        }
    }

    /// Reads something that can be inside of itself, but not too often.
    fn inside<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        if self.depth >= DEPTH {
            return Err(Strange);
        }
        self.depth += 1;
        let out = read(self);
        self.depth -= 1;
        out
    }

    /// Counts a `*`, `[]` or `()`. Without a limit, a file that isn't a header could make types that are too deep for
    /// the stack.
    fn step(&mut self) -> Read<()> {
        self.steps += 1;
        if self.steps > STEPS {
            Err(Strange)
        } else {
            Ok(())
        }
    }

    fn all(&mut self) {
        while !self.is_at_end() {
            if self.eat(";") {
                continue;
            }
            let start = self.at;
            (self.depth, self.steps) = (0, 0);
            self.no_type = None;
            if self.declaration().is_err() {
                self.at = start;
                self.skip_declaration();
                let name = self.likely_name(start);
                let at = self.place_of(start);
                self.out.no_types.extend(self.no_type.map(|it| (it, at)));
                self.out.unread.push(Unread {
                    name,
                    is_typedef: self.read.tokens[start].text == "typedef",
                    no_type: self.no_type,
                    at,
                });
            }
        }
    }

    /// The name of something that wasn't understood, between a token and this one: the first word with a `(` behind it,
    /// or the last one.
    fn likely_name(&self, start: usize) -> &'a str {
        let tokens = &self.read.tokens[start..self.at.min(self.read.tokens.len())];
        let is_name = |text: &str| !begins_type(text) && !WITH_PARENTHESES.contains(&text);
        let words = || {
            (tokens.iter().enumerate())
                .filter(|(_, t)| t.kind == Token::Word && is_name(t.text))
                .map(|(i, t)| (i, t.text))
        };
        let before = |sign: &'static str| {
            words().find(move |(i, _)| tokens.get(i + 1).is_some_and(|t| t.text == sign))
        };
        let found = before("(")
            .or_else(|| before(";"))
            .or_else(|| words().next_back());
        found.map_or("", |(_, name)| name)
    }

    fn declaration(&mut self) -> Read<()> {
        if matches!(
            self.text(),
            "_Static_assert" | "static_assert" | "asm" | "__asm__" | "__asm"
        ) {
            self.skip_declaration();
            return Ok(());
        }
        let from = self.place();
        let specifiers = self.specifiers()?;
        // `struct S { … };`
        if self.eat(";") {
            return Ok(());
        }
        loop {
            self.steps = 0;
            let it = self.declarator(specifiers.ty.clone())?;
            let name = it.name.ok_or(Strange)?;
            let mut said = specifiers.said.clone();
            said.add(it.said);
            said.add(self.attributes());
            let ty = said.on(it.ty, self.out.sizes);
            if specifiers.is_typedef {
                self.out.typedefs.entry(name).or_insert((ty, from));
            } else if let Kind::Func(mut sig) = ty.kind {
                if it.has_old_params && self.text() != ";" {
                    self.old_params(&mut sig)?;
                }
                let to = self.end();
                self.func(Func {
                    name,
                    sig: *sig,
                    said: said.func,
                    from,
                    to,
                });
                if self.text() == "{" {
                    self.skip_brackets();
                    return Ok(());
                }
            } else {
                if self.eat("=") {
                    self.skip_to(&[",", ";"]);
                }
                let to = self.end();
                self.out.variables.push(Variable { name, ty, from, to });
            }
            if !self.eat(",") {
                return self.expect(";");
            }
        }
    }

    /// The types of parameters between `f(a, b)` and the body.
    fn old_params(&mut self, sig: &mut Sig<'a>) -> Read<()> {
        while !matches!(self.text(), "{" | "") {
            let base = self.specifiers()?.ty;
            loop {
                let it = self.declarator(base.clone())?;
                let name = it.name.ok_or(Strange)?;
                let param = sig.params.iter_mut().find(|param| param.name == name);
                param.ok_or(Strange)?.ty = as_param(it.ty);
                if !self.eat(",") {
                    self.expect(";")?;
                    break;
                }
            }
        }
        Ok(())
    }

    /// A function can be declared several times. What a later declaration adds is taken over: names of parameters, and
    /// attributes.
    fn func(&mut self, new: Func<'a>) {
        let Some(&old) = self.funcs.get(new.name) else {
            self.funcs.insert(new.name, self.out.funcs.len());
            return self.out.funcs.push(new);
        };
        let old = &mut self.out.funcs[old];
        let mut said = Said {
            func: std::mem::take(&mut old.said),
            ..Said::default()
        };
        said.add(Said {
            func: new.said,
            ..Said::default()
        });
        old.said = said.func;
        if old.sig.params.iter().all(|param| param.name.is_empty()) {
            old.sig = new.sig;
        }
    }

    /// Reads `__attribute__((…))` and the like, and words that say nothing about types.
    fn attributes(&mut self) -> Said<'a> {
        let mut said = Said::default();
        while !self.is_at_end() {
            let word = self.text();
            if WITH_PARENTHESES.contains(&word) {
                self.at += 1;
                // `__asm__ volatile (…)`
                while self.is_word(0) {
                    self.at += 1;
                }
                let start = self.at;
                if self.text() == "(" {
                    self.skip_brackets();
                }
                self.attribute(start + 1, self.at.saturating_sub(1), &mut said);
            } else if IGNORED.contains(&word) {
                self.at += 1;
            } else if let "_Nullable" | "_Nonnull" = word {
                said.can_be_null = Some(word == "_Nullable");
                self.at += 1;
            } else if word == "[" && self.text_at(1) == "[" {
                let start = self.at;
                self.skip_brackets();
                self.attribute(start + 2, self.at.saturating_sub(2), &mut said);
            } else {
                break;
            }
        }
        said
    }

    /// Looks for attributes that say something, between two tokens.
    fn attribute(&self, start: usize, end: usize, said: &mut Said<'a>) {
        let tokens = self.read.tokens.get(start..end).unwrap_or_default();
        let mut skipped = 0;
        for (i, token) in tokens.iter().enumerate() {
            if token.kind != Token::Word || i < skipped {
                continue;
            }
            // `__const__` is `const`.
            let name = token.text.trim_matches('_');
            let inside = |n: usize| tokens.get(i + n).map_or("", |t| t.text);
            let numbers = || {
                let all = tokens[i + 1..].iter().take_while(|t| t.text != ")");
                all.filter_map(|t| t.text.parse().ok())
                    .collect::<Vec<u32>>()
            };
            let has_more = inside(1) == "(";
            match name {
                "const" => said.func.is_const = true,
                "deprecated" | "unavailable" => said.func.is_deprecated = true,
                // `availability(ios, unavailable)` says nothing about this system.
                "availability" if !inside(2).starts_with("macos") => {
                    let more = tokens[i..].iter().take_while(|t| t.text != ")");
                    skipped = i + more.count();
                }
                "nonnull" if has_more => said.func.nonnull = Some(numbers()),
                "nonnull" => said.func.nonnull = Some(Vec::new()),
                "format" => said.func.format = numbers().first().copied().or(said.func.format),
                "malloc" if has_more => said.func.ended_by = Some(inside(2)),
                "access" if has_more => {
                    let how = match inside(2).trim_matches('_') {
                        "write_only" => Access::Write,
                        "read_write" => Access::ReadWrite,
                        _ => Access::Read,
                    };
                    if let [param, size @ ..] = numbers().as_slice() {
                        said.func.access.push((how, *param, size.first().copied()));
                    }
                }
                "mode" => {
                    said.bits = match inside(2).trim_matches('_') {
                        "QI" | "byte" => Some(8),
                        "HI" => Some(16),
                        "SI" => Some(32),
                        "DI" => Some(64),
                        "word" | "pointer" => Some(self.out.sizes.pointer),
                        _ => Some(128),
                    }
                }
                _ if name.ends_with("vector_size") || name.ends_with("vector_type") => {
                    said.is_vector = true;
                }
                _ => {}
            }
        }
    }

    /// `static const unsigned long`
    fn specifiers(&mut self) -> Read<Specifiers<'a>> {
        self.inside(Self::specifiers_inside)
    }

    fn specifiers_inside(&mut self) -> Read<Specifiers<'a>> {
        let mut said = Said::default();
        let (mut is_typedef, mut is_const, mut is_volatile) = (false, false, false);
        let mut words = Specifier::default();
        loop {
            said.add(self.attributes());
            let word = self.text();
            match word {
                "typedef" => is_typedef = true,
                "const" | "__const" | "__const__" => is_const = true,
                "volatile" | "__volatile" | "__volatile__" => is_volatile = true,
                "struct" | "union" => {
                    words.base = Some(self.record()?);
                    continue;
                }
                "enum" => {
                    words.base = Some(self.enumeration()?);
                    continue;
                }
                "typeof" | "__typeof__" | "__typeof" | "typeof_unqual" => {
                    words.base = Some(self.type_of()?);
                    continue;
                }
                // `_Atomic(int)` or `_Atomic int`
                "_Atomic" if self.text_at(1) == "(" => {
                    self.at += 1;
                    self.skip_brackets();
                    words.base = Some(Kind::Other("_Atomic"));
                    continue;
                }
                "_BitInt" => {
                    self.at += 1;
                    self.skip_brackets();
                    words.base = Some(Kind::Other("_BitInt"));
                    continue;
                }
                // First, because `bool` was a name that everybody could use.
                _ if words.is_empty() && self.out.typedefs.contains_key(word) => {
                    words.base = Some(Kind::Named(word));
                }
                _ if words.add(word) => {}
                // The types that only compilers know, such as `__builtin_va_list` and `_Float128`.
                _ if words.is_empty() && word.starts_with('_') && self.is_word(0) => {
                    words.base = Some(Kind::Other(word));
                }
                _ => break,
            }
            self.at += 1;
        }
        let is_empty = words.is_empty();
        let Some(kind) = words.kind(self.out.sizes) else {
            if is_empty && self.is_word(0) {
                self.no_type = Some(self.text());
            }
            return Err(Strange);
        };
        let ty = Ty {
            kind,
            is_const,
            is_volatile,
        };
        Ok(Specifiers {
            ty,
            is_typedef,
            said,
        })
    }

    /// `typeof(int *)` or `typeof(f)`
    fn type_of(&mut self) -> Read<Kind<'a>> {
        self.at += 1;
        let start = self.at;
        self.skip_brackets();
        let end = std::mem::replace(&mut self.at, start + 1);
        let of = if self.out.typedefs.contains_key(self.text()) || begins_type(self.text()) {
            let base = self.specifiers()?.ty;
            Some(self.declarator(base)?.ty)
        } else {
            let name = self.text();
            let func = self.funcs.get(name).map(|func| &self.out.funcs[*func].sig);
            let var = self.out.variables.iter().find(|it| it.name == name);
            func.map(|sig| Kind::Func(Box::new(sig.clone())).plain())
                .or_else(|| var.map(|it| it.ty.clone()))
                .filter(|_| self.text_at(1) == ")")
        };
        self.at = end;
        Ok(of.map_or(Kind::Other("typeof"), |ty| ty.kind))
    }

    /// `struct tag { … }` or `struct tag`
    fn record(&mut self) -> Read<Kind<'a>> {
        let (is_union, at) = (self.text() == "union", self.place());
        self.at += 1;
        self.attributes();
        let tag = if self.is_word(0) { self.word()? } else { "" };
        self.attributes();
        let id = match self.records.get(tag) {
            Some(id) if !tag.is_empty() => *id,
            _ => {
                let id = self.out.records.len();
                self.records.insert(tag, id);
                self.out.records.push(Record {
                    tag,
                    is_union,
                    fields: None,
                    is_broken: false,
                    at,
                });
                id
            }
        };
        if !self.eat("{") {
            return Ok(Kind::Record(id));
        }
        let mut fields = Vec::new();
        let mut is_broken = false;
        while !self.eat("}") {
            if self.is_at_end() {
                return Err(Strange);
            }
            if self.eat(";") {
                continue;
            }
            let start = self.at;
            if self.text() == "_Static_assert" || self.text() == "static_assert" {
                self.skip_to(&[";", "}"]);
            } else if self.fields(&mut fields).is_err() {
                is_broken = true;
                let at = self.place_of(start);
                // It isn't the declaration that fails now.
                self.out
                    .no_types
                    .extend(self.no_type.take().map(|it| (it, at)));
                self.at = start;
                self.skip_to(&[";", "}"]);
            }
        }
        self.attributes();
        let record = &mut self.out.records[id];
        record.fields = Some(fields);
        record.is_broken = is_broken;
        record.at = at;
        Ok(Kind::Record(id))
    }

    /// `int x, *y;`
    fn fields(&mut self, fields: &mut Vec<Field<'a>>) -> Read<()> {
        let from = self.place();
        let base = self.specifiers()?.ty;
        let steps = self.steps;
        loop {
            self.steps = steps;
            // A struct in a struct without a name has no declarator, and `int : 3;` neither.
            let (name, ty, mut said) = if matches!(self.text(), ";" | ":") {
                (None, base.clone(), Said::default())
            } else {
                let it = self.declarator(base.clone())?;
                (it.name, it.ty, it.said)
            };
            let is_bits = self.eat(":");
            if is_bits {
                self.skip_to(&[",", ";", "}", "__attribute__"]);
            }
            said.add(self.attributes());
            fields.push(Field {
                name: name.unwrap_or_default(),
                ty: said.on(ty, self.out.sizes),
                is_bits,
                from,
                to: self.end(),
            });
            if !self.eat(",") {
                // The last one can do without it for some compilers.
                return if self.text() == "}" {
                    Ok(())
                } else {
                    self.expect(";")
                };
            }
        }
    }

    /// `enum tag { A, B = 3 }` or `enum tag`
    fn enumeration(&mut self) -> Read<Kind<'a>> {
        let at = self.place();
        self.at += 1;
        self.attributes();
        let tag = if self.is_word(0) { self.word()? } else { "" };
        self.attributes();
        // `enum tag : uint8_t`, but `enum tag bits : 3` is a field.
        let base =
            if self.text() == ":" && !self.text_at(1).starts_with(|c: char| c.is_ascii_digit()) {
                self.at += 1;
                Some(self.specifiers()?.ty)
            } else {
                None
            };
        let id = match self.enums.get(tag) {
            Some(id) if !tag.is_empty() => *id,
            _ => {
                let id = self.out.enums.len();
                self.enums.insert(tag, id);
                self.out.enums.push(Enum {
                    tag,
                    base,
                    constants: Vec::new(),
                    at,
                });
                id
            }
        };
        if !self.eat("{") {
            return Ok(Kind::Enum(id));
        }
        self.out.enums[id].at = at;
        let mut next = Some(0);
        while !self.eat("}") {
            let at = self.place();
            let name = self.word()?;
            let said = self.attributes();
            if self.eat("=") {
                next = self.constant(&[",", "}"]);
            }
            if let Some(value) = next {
                self.out.values.insert(name, value);
            }
            self.out.enums[id].constants.push(Constant {
                name,
                value: next,
                is_deprecated: said.func.is_deprecated,
                at,
            });
            next = next.and_then(|value| value.checked_add(1));
            if !self.eat(",") && self.text() != "}" {
                return Err(Strange);
            }
        }
        self.attributes();
        Ok(Kind::Enum(id))
    }

    /// The value of an expression, which goes to one of `ends`.
    fn constant(&mut self, ends: &[&str]) -> Option<i128> {
        let start = self.at;
        self.skip_to(ends);
        let tokens = &self.read.tokens[start..self.at];
        match value::compute(tokens, &self.out) {
            Some(Value::Int { value, .. }) => Some(value),
            _ => None,
        }
    }

    /// `*name[3]`, `(*name)(int)`
    fn declarator(&mut self, base: Ty<'a>) -> Read<Declared<'a>> {
        self.inside(|it| it.declarator_inside(base))
    }

    fn declarator_inside(&mut self, base: Ty<'a>) -> Read<Declared<'a>> {
        let mut ty = base;
        let mut said = self.attributes();
        while matches!(self.text(), "*" | "^") {
            self.step()?;
            // A block of Apple's compilers, which isn't a pointer to a function.
            ty = if self.text() == "^" {
                Kind::Other("a block").plain()
            } else {
                Kind::Pointer(Box::new(ty)).plain()
            };
            self.at += 1;
            loop {
                said.add(self.attributes());
                match self.text() {
                    "const" | "__const" | "__const__" => ty.is_const = true,
                    "volatile" | "__volatile" | "__volatile__" => ty.is_volatile = true,
                    "_Atomic" => ty.kind = Kind::Other("_Atomic"),
                    _ => break,
                }
                self.at += 1;
            }
        }
        // Parentheses around a declarator, and not those of parameters without a name.
        if self.text() == "(" && self.is_declarator_inside() {
            let start = self.at + 1;
            self.skip_brackets();
            let (ty, has_old_params) = self.suffixes(ty)?;
            let end = std::mem::replace(&mut self.at, start);
            let mut it = self.declarator(ty)?;
            self.expect(")")?;
            self.at = end;
            said.add(it.said);
            it.said = said;
            it.has_old_params |= has_old_params;
            return Ok(it);
        }
        let name = if self.is_word(0) {
            Some(self.word()?)
        } else {
            None
        };
        let (ty, has_old_params) = self.suffixes(ty)?;
        Ok(Declared {
            name,
            ty,
            said,
            has_old_params,
        })
    }

    /// Whether the `(` here is around a declarator.
    fn is_declarator_inside(&mut self) -> bool {
        let start = self.at;
        self.at += 1;
        self.attributes();
        let word = self.text();
        let is_name =
            self.is_word(0) && !self.out.typedefs.contains_key(word) && !begins_type(word);
        self.at = start;
        matches!(word, "*" | "(" | "^" | "[") || is_name
    }

    /// `[3][4]` or `(int, char)`. Gives whether it is `(a, b)`.
    fn suffixes(&mut self, ty: Ty<'a>) -> Read<(Ty<'a>, bool)> {
        // The last one is the one that is nearest to the type before the name.
        let mut found = Vec::new();
        let mut has_old_params = false;
        loop {
            if self.text() == "[" && self.text_at(1) != "[" {
                self.step()?;
                self.at += 1;
                while matches!(self.text(), "static" | "const" | "volatile")
                    || IGNORED.contains(&self.text())
                {
                    self.at += 1;
                }
                let len = self.constant(&["]"]);
                self.expect("]")?;
                found.push(Err(len));
            } else if self.eat("(") {
                self.step()?;
                let params = self.params()?;
                has_old_params = found.is_empty() && params.is_old;
                found.push(Ok(params));
            } else {
                break;
            }
        }
        let ty = found.into_iter().rev().fold(ty, |ty, suffix| {
            let kind = match suffix {
                Err(len) => Kind::Array(Box::new(ty), len),
                Ok(params) => Kind::Func(Box::new(Sig {
                    is_unsaid: params.all.is_empty() && !params.is_void,
                    params: params.all,
                    result: ty,
                    is_variadic: params.is_variadic,
                })),
            };
            kind.plain()
        });
        Ok((ty, has_old_params))
    }

    /// The parameters behind `(`, with the `)`.
    fn params(&mut self) -> Read<Params<'a>> {
        let mut out = Params::default();
        if self.eat(")") {
            return Ok(out);
        }
        if self.text() == "void" && self.text_at(1) == ")" {
            self.at += 2;
            out.is_void = true;
            return Ok(out);
        }
        // `f(a, b) int a; char b; { … }`
        let first = self.text();
        if self.is_word(0)
            && matches!(self.text_at(1), "," | ")")
            && !first.starts_with('_')
            && !begins_type(first)
            && !self.out.typedefs.contains_key(first)
        {
            out.is_old = true;
            loop {
                out.all.push(Param {
                    name: self.word()?,
                    // The type of one without a declaration.
                    ty: Kind::Int {
                        bits: 32,
                        is_signed: true,
                    }
                    .plain(),
                    can_be_null: None,
                });
                if !self.eat(",") {
                    self.expect(")")?;
                    return Ok(out);
                }
            }
        }
        let steps = self.steps;
        loop {
            self.steps = steps;
            if self.eat("...") {
                self.expect(")")?;
                out.is_variadic = true;
                break;
            }
            let base = self.specifiers()?;
            let it = self.declarator(base.ty)?;
            let mut said = base.said;
            said.add(it.said);
            said.add(self.attributes());
            out.all.push(Param {
                name: it.name.unwrap_or_default(),
                ty: said.on(as_param(it.ty), self.out.sizes),
                can_be_null: said.can_be_null,
            });
            if !self.eat(",") {
                self.expect(")")?;
                break;
            }
        }
        self.steps = steps;
        Ok(out)
    }
}

#[derive(Default)]
struct Params<'a> {
    all: Vec<Param<'a>>,
    is_variadic: bool,
    is_void: bool,
    is_old: bool,
}

/// A parameter is never a function, but a pointer to one. An array stays one, because its length says something.
fn as_param(ty: Ty<'_>) -> Ty<'_> {
    match ty.kind {
        Kind::Func(_) => Kind::Pointer(Box::new(ty)).plain(),
        _ => ty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A type as people say it: `pointer to const char`.
    fn say(header: &Header<'_>, ty: &Ty<'_>) -> String {
        let kind = match &ty.kind {
            Kind::Void => "void".into(),
            Kind::Bool => "bool".into(),
            Kind::Char => "char".into(),
            Kind::Int { bits, is_signed } => {
                format!("{}{bits}", if *is_signed { "i" } else { "u" })
            }
            Kind::Long { bits, is_signed } => {
                format!("{}long{bits}", if *is_signed { "" } else { "u" })
            }
            Kind::Float { bits } => format!("f{bits}"),
            Kind::Pointer(of) => format!("pointer to {}", say(header, of)),
            Kind::Array(of, len) => format!(
                "array {} of {}",
                len.map_or("?".into(), |len| len.to_string()),
                say(header, of)
            ),
            Kind::Func(sig) => say_sig(header, sig),
            Kind::Record(id) => format!("struct {}", header.records[*id].tag),
            Kind::Enum(id) => format!("enum {}", header.enums[*id].tag),
            Kind::Named(name) => (*name).to_owned(),
            Kind::Other(name) => format!("other {name}"),
        };
        let volatile = if ty.is_volatile { "volatile " } else { "" };
        if ty.is_const {
            format!("const {volatile}{kind}")
        } else {
            format!("{volatile}{kind}")
        }
    }

    fn say_sig(header: &Header<'_>, sig: &Sig<'_>) -> String {
        let params = sig.params.iter().map(|p| {
            let null = match p.can_be_null {
                Some(true) => "?",
                Some(false) => "!",
                None => "",
            };
            if p.name.is_empty() {
                say(header, &p.ty) + null
            } else {
                format!("{}: {}{null}", p.name, say(header, &p.ty))
            }
        });
        let mut params: Vec<String> = params.collect();
        params.extend(sig.is_variadic.then(|| "...".to_owned()));
        params.extend(sig.is_unsaid.then(|| "?".to_owned()));
        format!(
            "func({}) -> {}",
            params.join(", "),
            say(header, &sig.result)
        )
    }

    fn say_said(it: &Attributes<'_>) -> String {
        let mut out = String::new();
        let mut add = |is_there: bool, text: String| {
            if is_there {
                out.push(' ');
                out.push_str(&text);
            }
        };
        add(it.is_const, "const".into());
        add(it.is_deprecated, "deprecated".into());
        add(
            it.nonnull.is_some(),
            format!("nonnull {:?}", it.nonnull.as_deref().unwrap_or_default()),
        );
        add(
            it.format.is_some(),
            format!("format {}", it.format.unwrap_or_default()),
        );
        add(!it.access.is_empty(), format!("{:?}", it.access));
        add(
            it.ended_by.is_some(),
            format!("ended by {}", it.ended_by.unwrap_or_default()),
        );
        out
    }

    fn shown(text: &str) -> String {
        let read = Tokens::read(text);
        let header = parse(&read);
        let mut out = Vec::new();
        out.extend(
            header
                .typedefs
                .iter()
                .map(|(name, (ty, _))| format!("type {name}: {}", say(&header, ty))),
        );
        for record in header
            .records
            .iter()
            .filter(|record| record.fields.is_some())
        {
            let fields = record
                .fields
                .iter()
                .flatten()
                .map(|f| format!("{}: {}", f.name, say(&header, &f.ty)));
            out.push(format!(
                "struct {} {{ {} }}{}",
                record.tag,
                fields.collect::<Vec<_>>().join(", "),
                if record.is_broken { " broken" } else { "" }
            ));
        }
        for it in &header.enums {
            let all = it.constants.iter().map(|c| {
                format!(
                    "{}={}",
                    c.name,
                    c.value.map_or("?".into(), |v| v.to_string())
                )
            });
            out.push(format!(
                "enum {} {{ {} }}",
                it.tag,
                all.collect::<Vec<_>>().join(", ")
            ));
        }
        out.extend(header.funcs.iter().map(|f| {
            format!(
                "{}: {}{}",
                f.name,
                say_sig(&header, &f.sig),
                say_said(&f.said)
            )
        }));
        out.extend(
            header
                .variables
                .iter()
                .map(|it| format!("var {}: {}", it.name, say(&header, &it.ty))),
        );
        out.extend((header.unread.iter()).map(|it| format!("unread {} {}", it.at.line, it.name)));
        out.join("\n")
    }

    #[test]
    fn declarations() {
        for (text, wanted) in [
            ("int f(void);", "f: func() -> i32"),
            ("int f();", "f: func(?) -> i32"),
            (
                "extern const char *name(int);",
                "name: func(i32) -> pointer to const char",
            ),
            ("char *const p;", "var p: const pointer to char"),
            (
                "char const *volatile p;",
                "var p: volatile pointer to const char",
            ),
            (
                "unsigned long long int a, *b;",
                "var a: u64\nvar b: pointer to u64",
            ),
            (
                "long unsigned x; short int s; int short unsigned t; long double y;",
                "var x: ulong32\nvar s: i16\nvar t: u16\nvar y: other long double",
            ),
            (
                "double _Complex a; _Complex float b; _Atomic int c; _Atomic(int) d; _BitInt(7) e;",
                "var a: other _Complex\nvar b: other _Complex\nvar c: other _Atomic\nvar d: other _Atomic\nvar e: other _BitInt",
            ),
            (
                "int printf(const char *format, ...) __attribute__((format(printf, 1, 2)));",
                "printf: func(format: pointer to const char, ...) -> i32 format 1",
            ),
            (
                "int abs(int) __attribute__((__nothrow__)) __attribute__((__const__));",
                "abs: func(i32) -> i32 const",
            ),
            (
                "__attribute__((malloc(end, 1))) void *begin(void) __attribute__((deprecated(\"no\"), nonnull(1, 2)));",
                "begin: func() -> pointer to void deprecated nonnull [1, 2] ended by end",
            ),
            (
                "int read(int fd, void *to, unsigned n) __attribute__((access(__write_only__, 2, 3), nonnull));",
                "read: func(fd: i32, to: pointer to void, n: u32) -> i32 nonnull [] [(Write, 2, Some(3))]",
            ),
            (
                "int f(int) __attribute__((availability(ios, unavailable))); int g(int) __attribute__((availability(macosx, introduced=10.4, deprecated=10.7)));",
                "f: func(i32) -> i32\ng: func(i32) -> i32 deprecated",
            ),
            (
                "[[deprecated]] int f(int x [[maybe_unused]]);",
                "f: func(x: i32) -> i32 deprecated",
            ),
            (
                "int f(char *_Nullable a, char *_Nonnull b, char *c);",
                "f: func(a: pointer to char?, b: pointer to char!, c: pointer to char) -> i32",
            ),
            (
                "static __inline int f(int a) { if (a) { return 1; } return ';'; } int g(void);",
                "f: func(a: i32) -> i32\ng: func() -> i32",
            ),
            (
                "typedef struct sqlite3 sqlite3; int open(const char *path, sqlite3 **db);",
                "type sqlite3: struct sqlite3\nopen: func(path: pointer to const char, db: pointer to pointer to sqlite3) -> i32",
            ),
            (
                "int exec(int (*callback)(void*, int, char**), void *);",
                "exec: func(callback: pointer to func(pointer to void, i32, pointer to pointer to char) -> i32, pointer to void) -> i32",
            ),
            (
                "void sort(int cmp(int, int));",
                "sort: func(cmp: pointer to func(i32, i32) -> i32) -> void",
            ),
            (
                "void (*signal(int sig, void (*f)(int)))(int);",
                "signal: func(sig: i32, f: pointer to func(i32) -> void) -> pointer to func(i32) -> void",
            ),
            (
                "int (*rows(void))[3][4];",
                "rows: func() -> pointer to array 3 of array 4 of i32",
            ),
            (
                "int (f)(int); int ((g))(void); int (__stdcall *h)(int); void (__attribute__((cdecl)) *i)(void);",
                "f: func(i32) -> i32\ng: func() -> i32\nvar h: pointer to func(i32) -> i32\nvar i: pointer to func() -> void",
            ),
            (
                "typedef unsigned char Byte; void f(const Byte buf[16], Byte (*m)[4], int a[static 2], int n, int v[n]);",
                "type Byte: u8\nf: func(buf: array 16 of const Byte, m: pointer to array 4 of Byte, a: array 2 of i32, n: i32, v: array ? of i32) -> void",
            ),
            (
                "typedef struct { int x, y; char *z; struct { int w; }; unsigned a : 3, : 0; char rest[]; } P;",
                "type P: struct \nstruct  { x: i32, y: i32, z: pointer to char, : struct , a: u32, : u32, rest: array ? of char }\nstruct  { w: i32 }",
            ),
            (
                "enum E { A, B = 1 << 4, C, D = A | C, E1 = sizeof(int), F, G = f(1), H } ;",
                "enum E { A=0, B=16, C=17, D=17, E1=4, F=5, G=?, H=? }",
            ),
            (
                "typedef enum : unsigned char { X = 255, Y __attribute__((deprecated)) = 3 } T; T f(T); struct S { enum { P, Q } bits : 2; };",
                "type T: enum \nstruct S { bits: enum  }\nenum  { X=255, Y=3 }\nenum  { P=0, Q=1 }\nf: func(T) -> T",
            ),
            (
                "typedef int T; T T2; int f(T T); int g(T);",
                "type T: i32\nf: func(T: T) -> i32\ng: func(T) -> i32\nvar T2: T",
            ),
            (
                "int typedef unsigned Size; struct s { int a; } typedef S; typedef int bool; bool is(void);",
                "type S: struct s\ntype Size: u32\ntype bool: i32\nstruct s { a: i32 }\nis: func() -> bool",
            ),
            (
                "typedef int Small __attribute__((__mode__(__QI__))); typedef float V __attribute__((__vector_size__(16)));",
                "type Small: i8\ntype V: other a vector",
            ),
            (
                "int a; __typeof__(a) b; typeof(int *) c; __typeof__(a + 1) d; int f(int); extern __typeof__(f) g;",
                "f: func(i32) -> i32\ng: func(i32) -> i32\nvar a: i32\nvar b: i32\nvar c: pointer to i32\nvar d: other typeof",
            ),
            (
                "extern int x = 3, y[] = {1, 2}; _Static_assert(1, \"a;b\");",
                "var x: i32\nvar y: array ? of i32",
            ),
            ("int f(int); int f(int a);", "f: func(a: i32) -> i32"),
            // As it was written long ago.
            (
                "int f(a, b, c) char *a; int b; { return b; } int g(void);",
                "f: func(a: pointer to char, b: i32, c: i32) -> i32\ng: func() -> i32",
            ),
            (
                "__declspec(dllimport) int __stdcall f(__builtin_va_list a);",
                "f: func(a: other __builtin_va_list) -> i32",
            ),
            (
                "extern int f(int) __asm__(\"\" \"g\"); asm(\"nop\"); __extension__ extern __inline__ int h(void);",
                "f: func(i32) -> i32\nh: func() -> i32",
            ),
            (
                "void f(void (^done)(int));",
                "f: func(done: other a block) -> void",
            ),
            // Something unknown doesn't take others with it.
            (
                "int a(void);\nfoo bar(baz) qux { x; }\nint b(void);",
                "a: func() -> i32\nb: func() -> i32\nunread 2 bar",
            ),
            (
                "struct S { int a; foo b; int c; }; int f(struct S *);",
                "struct S { a: i32, c: i32 } broken\nf: func(pointer to struct S) -> i32",
            ),
            ("}}} ) int a(void);", "unread 1 a"),
            ("int", "unread 1 "),
            ("struct {", "unread 1 "),
        ] {
            assert_eq!(shown(text), wanted, "{text}");
        }
    }

    /// Nothing makes it stop working or run for long.
    #[test]
    fn deep_and_broken() {
        let pairs = |a: &str, b: &str, n: usize| a.repeat(n) + &b.repeat(n);
        for text in [
            "(".repeat(100_000),
            "int ".to_owned() + &"(*".repeat(100_000),
            "struct {".repeat(100_000),
            pairs("struct {", "} a;", 50_000),
            "[".repeat(1000),
            "int f(".repeat(50_000),
            format!("int a{};", "[1]".repeat(100_000)),
            format!("int {}a;", "*".repeat(100_000)),
            format!("int f{};", "(int)".repeat(100_000)),
            format!("typedef int {}a;", pairs("(", ")", 100_000)),
            format!("int f({}int a);", "int,".repeat(20_000)),
            format!("enum {{ A = {}1 }};", "-".repeat(100_000)),
            format!(
                "enum {{ A = {}1{} }};",
                "(".repeat(100_000),
                ")".repeat(100_000)
            ),
            "__attribute__((".repeat(50_000),
            "typeof(".repeat(50_000),
        ] {
            _ = shown(&text);
        }
    }
}
