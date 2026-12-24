//! Reads the declarations of C. What it doesn't know is skipped up to its end, and remembered.

use std::collections::HashMap;

use super::lexer::{At, Kind as Token, Tokens};
use super::tree::{Constant, Enum, Field, Func, Header, Kind, Param, Record, Sig, Ty};
use super::value::{Value, compute};

/// Reads everything that a preprocessed header declares.
pub(super) fn parse<'a>(read: &Tokens<'a>) -> Header<'a> {
    let defined = |name: &str| {
        read.macros
            .iter()
            .find(|it| it.name == name)
            .map(|it| it.value)
    };
    let size = |name: &str| {
        defined(name)
            .and_then(|value| value.parse().ok())
            .map(|bytes: u32| bytes * 8)
    };
    let mut parser = Parser {
        read,
        at: 0,
        depth: 0,
        // Visual Studio's compiler doesn't say it, and `long` has 32 bits there.
        long: size("__SIZEOF_LONG__").unwrap_or(32),
        long_double: size("__SIZEOF_LONG_DOUBLE__").unwrap_or(64),
        records: HashMap::new(),
        enums: HashMap::new(),
        funcs: HashMap::new(),
        out: Header {
            macros: read.macros.clone(),
            files: read.files.clone(),
            int64_is_long: defined("__INT64_TYPE__").is_some_and(|ty| !ty.contains("long long")),
            ..Header::default()
        },
    };
    parser.all();
    parser.out
}

struct Parser<'t, 'a> {
    read: &'t Tokens<'a>,
    at: usize,
    /// Types inside of each other. A header can't have many, but a file that isn't one could.
    depth: u32,
    long: u32,
    long_double: u32,
    /// Places in the header, by tag.
    records: HashMap<String, usize>,
    enums: HashMap<String, usize>,
    /// Places in the header, by name.
    funcs: HashMap<String, usize>,
    out: Header<'a>,
}

/// Something that isn't understood.
#[derive(Debug)]
struct Unread;

type Read<T> = Result<T, Unread>;

/// What stands before the names in a declaration.
struct Specifiers {
    ty: Ty,
    is_typedef: bool,
    is_static: bool,
    is_const_func: bool,
}

/// Words that say nothing about types.
const IGNORED: &[&str] = &[
    "extern",
    "register",
    "auto",
    "volatile",
    "__volatile__",
    "__volatile",
    "restrict",
    "__restrict",
    "__restrict__",
    "__extension__",
    "inline",
    "__inline",
    "__inline__",
    "__forceinline",
    "_Noreturn",
    "noreturn",
    "__cdecl",
    "__stdcall",
    "__fastcall",
    "__vectorcall",
    "__ptr64",
    "__ptr32",
    "__unaligned",
    "__signed__",
    "_Nonnull",
    "_Nullable",
    "_Null_unspecified",
    "__nonnull",
    "_Thread_local",
    "__thread",
    "constexpr",
    "__w64",
];

/// Words with something in parentheses behind them.
const WITH_PARENTHESES: &[&str] = &[
    "__attribute__",
    "__attribute",
    "__declspec",
    "_Alignas",
    "__asm__",
    "__asm",
    "asm",
    "__pragma",
];

impl<'a> Parser<'_, 'a> {
    fn text(&self) -> &'a str {
        self.text_at(0)
    }

    fn text_at(&self, n: usize) -> &'a str {
        self.read.tokens.get(self.at + n).map_or("", |t| t.text)
    }

    fn place(&self) -> At {
        let last = self.read.tokens.len().saturating_sub(1);
        self.read
            .tokens
            .get(self.at.min(last))
            .map_or_else(At::default, |t| t.at)
    }

    fn is_word(&self, n: usize) -> bool {
        self.read
            .tokens
            .get(self.at + n)
            .is_some_and(|t| t.kind == Token::Word)
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_it = self.text() == text && self.at < self.read.tokens.len();
        self.at += usize::from(is_it);
        is_it
    }

    fn expect(&mut self, text: &str) -> Read<()> {
        if self.eat(text) { Ok(()) } else { Err(Unread) }
    }

    fn word(&mut self) -> Read<String> {
        if !self.is_word(0) {
            return Err(Unread);
        }
        self.at += 1;
        Ok(self.read.tokens[self.at - 1].text.to_owned())
    }

    /// Goes behind the bracket that belongs to the one here.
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

    /// Goes to the end of a declaration: behind its `;`, or the `}` of the body of a function.
    fn skip_declaration(&mut self) {
        let mut has_params = false;
        while self.at < self.read.tokens.len() {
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
                "(" | "[" => {
                    self.skip_brackets();
                    has_params = true;
                }
                _ => self.at += 1,
            }
        }
    }

    fn all(&mut self) {
        while self.at < self.read.tokens.len() {
            if self.eat(";") {
                continue;
            }
            let (start, from) = (self.at, self.place());
            if self.declaration(from).is_err() {
                self.out.unread.push(from);
                self.at = start;
                self.skip_declaration();
            }
        }
    }

    fn declaration(&mut self, from: At) -> Read<()> {
        if matches!(self.text(), "_Static_assert" | "static_assert") {
            self.skip_declaration();
            return Ok(());
        }
        let specifiers = self.specifiers()?;
        // `struct S { … };`
        if self.eat(";") {
            return Ok(());
        }
        loop {
            let (name, ty) = self.declarator(specifiers.ty.clone())?;
            let is_const = self.attributes() || specifiers.is_const_func;
            let name = name.ok_or(Unread)?;
            if specifiers.is_typedef {
                self.out.typedefs.entry(name).or_insert((ty, from));
            } else if let Kind::Func(sig) = ty.kind {
                self.func(name, *sig, is_const, from);
                if self.text() == "{" {
                    self.skip_brackets();
                    return Ok(());
                }
            } else {
                if self.eat("=") {
                    while !matches!(self.text(), "," | ";" | "") {
                        if matches!(self.text(), "(" | "[" | "{") {
                            self.skip_brackets()
                        } else {
                            self.at += 1
                        }
                    }
                }
                if !specifiers.is_static {
                    self.out.variables.push((name, ty, from));
                }
            }
            if !self.eat(",") {
                return self.expect(";");
            }
        }
    }

    /// A function can be declared several times. What a later declaration adds is taken over: names of parameters.
    fn func(&mut self, name: String, sig: Sig, is_const: bool, from: At) {
        let to = self.place();
        if let Some(&old) = self.funcs.get(&name) {
            let old = &mut self.out.funcs[old];
            old.is_const |= is_const;
            if old.sig.params.iter().all(|param| param.name.is_empty()) {
                old.sig = sig;
            }
            return;
        }
        self.funcs.insert(name.clone(), self.out.funcs.len());
        self.out.funcs.push(Func {
            name,
            sig,
            is_const,
            from,
            to,
        });
    }

    /// Skips `__attribute__((…))` and the like. Gives whether one says that a function is `const`.
    fn attributes(&mut self) -> bool {
        let mut is_const = false;
        loop {
            if WITH_PARENTHESES.contains(&self.text()) {
                self.at += 1;
                // `__asm__ volatile (…)`
                while self.is_word(0) {
                    self.at += 1;
                }
                let start = self.at;
                self.skip_brackets();
                let inside = &self.read.tokens[start..self.at];
                is_const |= inside
                    .iter()
                    .any(|t| matches!(t.text, "const" | "__const__"));
            } else if IGNORED.contains(&self.text()) {
                self.at += 1;
            } else if self.text() == "[" && self.text_at(1) == "[" {
                self.skip_brackets();
            } else {
                return is_const;
            }
        }
    }

    /// `static const unsigned long`
    fn specifiers(&mut self) -> Read<Specifiers> {
        self.depth += 1;
        let read = if self.depth > 200 {
            Err(Unread)
        } else {
            self.specifiers_inside()
        };
        self.depth -= 1;
        read
    }

    fn specifiers_inside(&mut self) -> Read<Specifiers> {
        let (mut is_typedef, mut is_static, mut is_const, mut is_const_func) =
            (false, false, false, false);
        let (mut sign, mut shorts, mut longs) = (None, 0, 0);
        let mut base: Option<Kind> = None;
        loop {
            is_const_func |= self.attributes();
            match self.text() {
                "typedef" => is_typedef = true,
                "static" => is_static = true,
                "const" | "__const" | "__const__" => is_const = true,
                "signed" | "__signed" => sign = Some(true),
                "unsigned" => sign = Some(false),
                "short" => shorts += 1,
                "long" => longs += 1,
                "int" => {
                    base = Some(base.unwrap_or(Kind::Int {
                        bits: 32,
                        is_signed: true,
                    }))
                }
                "char" => base = Some(Kind::Char),
                "void" => base = Some(Kind::Void),
                "_Bool" | "bool" if base.is_none() => base = Some(Kind::Bool),
                "float" => base = Some(Kind::Float { bits: 32 }),
                "double" => base = Some(Kind::Float { bits: 64 }),
                "__int64" => {
                    base = Some(Kind::Int {
                        bits: 64,
                        is_signed: true,
                    })
                }
                "__int128" | "__int128_t" => {
                    base = Some(Kind::Int {
                        bits: 128,
                        is_signed: true,
                    })
                }
                "struct" | "union" => {
                    base = Some(self.record()?);
                    continue;
                }
                "enum" => {
                    base = Some(self.enumeration()?);
                    continue;
                }
                name if base.is_none()
                    && sign.is_none()
                    && shorts + longs == 0
                    && self.out.typedefs.contains_key(name) =>
                {
                    base = Some(Kind::Named(name.to_owned()));
                }
                // The types that only compilers know, such as `__builtin_va_list` and `_Float128`.
                name if base.is_none()
                    && sign.is_none()
                    && shorts + longs == 0
                    && name.starts_with('_')
                    && self.is_word(0) =>
                {
                    base = Some(Kind::Unknown(name.to_owned()));
                }
                _ => break,
            }
            self.at += 1;
        }
        let is_signed = sign.unwrap_or(true);
        let kind = match base {
            Some(Kind::Char) => {
                sign.map_or(Kind::Char, |is_signed| Kind::Int { bits: 8, is_signed })
            }
            Some(Kind::Float { bits: 64 }) if longs > 0 => Kind::Float {
                bits: self.long_double,
            },
            None | Some(Kind::Int { bits: 32, .. })
                if base.is_some() || sign.is_some() || shorts + longs > 0 =>
            {
                match (shorts, longs) {
                    (0, 0) => Kind::Int {
                        bits: 32,
                        is_signed,
                    },
                    (0, 1) => Kind::Long {
                        bits: self.long,
                        is_signed,
                    },
                    (0, _) => Kind::Int {
                        bits: 64,
                        is_signed,
                    },
                    _ => Kind::Int {
                        bits: 16,
                        is_signed,
                    },
                }
            }
            Some(Kind::Int { bits, .. }) => Kind::Int { bits, is_signed },
            Some(other) => other,
            None => return Err(Unread),
        };
        Ok(Specifiers {
            ty: Ty { kind, is_const },
            is_typedef,
            is_static,
            is_const_func,
        })
    }

    /// `struct tag { … }` or `struct tag`
    fn record(&mut self) -> Read<Kind> {
        let is_union = self.text() == "union";
        self.at += 1;
        self.attributes();
        let tag = if self.is_word(0) {
            self.word()?
        } else {
            String::new()
        };
        let id = match self.records.get(&tag) {
            Some(id) if !tag.is_empty() => *id,
            _ => {
                let id = self.out.records.len();
                self.records.insert(tag.clone(), id);
                self.out.records.push(Record {
                    tag,
                    is_union,
                    fields: None,
                });
                id
            }
        };
        if !self.eat("{") {
            return Ok(Kind::Record(id));
        }
        let mut fields = Vec::new();
        while !self.eat("}") {
            if self.eat(";") {
                continue;
            }
            self.fields(&mut fields)?;
        }
        self.attributes();
        self.out.records[id].fields = Some(fields);
        Ok(Kind::Record(id))
    }

    /// `int x, *y;`
    fn fields(&mut self, fields: &mut Vec<Field>) -> Read<()> {
        let at = self.place();
        let ty = self.specifiers()?.ty;
        loop {
            // A struct in a struct without a name has no declarator, and `int : 3;` neither.
            let (name, ty) = if matches!(self.text(), ";" | ":") {
                (None, ty.clone())
            } else {
                self.declarator(ty.clone())?
            };
            let is_bits = self.eat(":");
            while is_bits && !matches!(self.text(), "," | ";" | "") {
                self.at += 1;
            }
            self.attributes();
            fields.push(Field {
                name: name.unwrap_or_default(),
                ty,
                is_bits,
                at,
            });
            if !self.eat(",") {
                return self.expect(";");
            }
        }
    }

    /// `enum tag { A, B = 3 }` or `enum tag`
    fn enumeration(&mut self) -> Read<Kind> {
        self.at += 1;
        self.attributes();
        let tag = if self.is_word(0) {
            self.word()?
        } else {
            String::new()
        };
        // `enum tag : uint8_t`
        if self.eat(":") {
            self.specifiers()?;
        }
        let id = match self.enums.get(&tag) {
            Some(id) if !tag.is_empty() => *id,
            _ => {
                let id = self.out.enums.len();
                self.enums.insert(tag.clone(), id);
                self.out.enums.push(Enum {
                    tag,
                    constants: Vec::new(),
                });
                id
            }
        };
        if !self.eat("{") {
            return Ok(Kind::Enum(id));
        }
        let mut next = Some(0);
        while !self.eat("}") {
            let at = self.place();
            let name = self.word()?;
            self.attributes();
            if self.eat("=") {
                next = self.constant(&[",", "}"]);
            }
            if let Some(value) = next {
                self.out.values.insert(name.clone(), value);
            }
            self.out.enums[id].constants.push(Constant {
                name,
                value: next,
                at,
            });
            next = next.map(|value| value + 1);
            if !self.eat(",") && self.text() != "}" {
                return Err(Unread);
            }
        }
        self.attributes();
        Ok(Kind::Enum(id))
    }

    /// The value of an expression, which goes to one of `ends`.
    fn constant(&mut self, ends: &[&str]) -> Option<i128> {
        let start = self.at;
        while self.at < self.read.tokens.len() && !ends.contains(&self.text()) {
            if matches!(self.text(), "(" | "[" | "{") {
                self.skip_brackets()
            } else {
                self.at += 1
            }
        }
        let tokens = &self.read.tokens[start..self.at];
        match compute(tokens, &|name| self.out.values.get(name).copied()) {
            Some(Value::Int { value, .. }) => Some(value),
            _ => None,
        }
    }

    /// `*name[3]`, `(*name)(int)`: a name, if there is one, and the type around it.
    fn declarator(&mut self, base: Ty) -> Read<(Option<String>, Ty)> {
        self.depth += 1;
        let read = if self.depth > 200 {
            Err(Unread)
        } else {
            self.declarator_inside(base)
        };
        self.depth -= 1;
        read
    }

    fn declarator_inside(&mut self, base: Ty) -> Read<(Option<String>, Ty)> {
        let mut ty = base;
        self.attributes();
        while self.eat("*") || self.eat("^") {
            ty = Kind::Pointer(Box::new(ty)).plain();
            self.attributes();
            while matches!(self.text(), "const" | "__const") {
                self.at += 1;
                ty.is_const = true;
                self.attributes();
            }
        }
        // Parentheses around a declarator, and not those of parameters without a name.
        let is_inside = self.text() == "(" && {
            let next = self.text_at(1);
            let is_name =
                self.is_word(1) && !self.out.typedefs.contains_key(next) && !is_type(next);
            matches!(next, "*" | "(" | "^") || is_name
        };
        if is_inside {
            let start = self.at + 1;
            self.skip_brackets();
            let ty = self.suffixes(ty)?;
            let end = std::mem::replace(&mut self.at, start);
            let read = self.declarator(ty)?;
            self.expect(")")?;
            self.at = end;
            return Ok(read);
        }
        let name = if self.is_word(0) {
            Some(self.word()?)
        } else {
            None
        };
        let ty = self.suffixes(ty)?;
        Ok((name, ty))
    }

    /// `[3][4]` or `(int, char)`
    fn suffixes(&mut self, ty: Ty) -> Read<Ty> {
        if self.text() == "[" && self.text_at(1) != "[" {
            self.at += 1;
            while matches!(self.text(), "static" | "const") || IGNORED.contains(&self.text()) {
                self.at += 1;
            }
            let len = self.constant(&["]"]);
            self.expect("]")?;
            let ty = self.suffixes(ty)?;
            return Ok(Kind::Array(Box::new(ty), len).plain());
        }
        if self.eat("(") {
            let (params, is_variadic) = self.params()?;
            let result = self.suffixes(ty)?;
            return Ok(Kind::Func(Box::new(Sig {
                params,
                result,
                is_variadic,
            }))
            .plain());
        }
        Ok(ty)
    }

    /// The parameters behind `(`, with the `)`.
    fn params(&mut self) -> Read<(Vec<Param>, bool)> {
        let mut params = Vec::new();
        if self.eat(")") {
            return Ok((params, false));
        }
        if self.text() == "void" && self.text_at(1) == ")" {
            self.at += 2;
            return Ok((params, false));
        }
        loop {
            if self.eat("...") {
                self.expect(")")?;
                return Ok((params, true));
            }
            let ty = self.specifiers()?.ty;
            let (name, ty) = self.declarator(ty)?;
            self.attributes();
            // A parameter is never an array or a function, but a pointer to one.
            let ty = match ty.kind {
                Kind::Func(_) => Kind::Pointer(Box::new(ty)).plain(),
                _ => ty,
            };
            params.push(Param {
                name: name.unwrap_or_default(),
                ty,
            });
            if !self.eat(",") {
                self.expect(")")?;
                return Ok((params, false));
            }
        }
    }
}

/// Whether a word begins a type.
fn is_type(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "_Bool"
            | "bool"
            | "struct"
            | "union"
            | "enum"
            | "const"
            | "volatile"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A type as people say it: `pointer to const char`.
    fn say(header: &Header<'_>, ty: &Ty) -> String {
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
            Kind::Named(name) => name.clone(),
            Kind::Unknown(name) => format!("unknown {name}"),
        };
        if ty.is_const {
            format!("const {kind}")
        } else {
            kind
        }
    }

    fn say_sig(header: &Header<'_>, sig: &Sig) -> String {
        let params = sig.params.iter().map(|p| {
            if p.name.is_empty() {
                say(header, &p.ty)
            } else {
                format!("{}: {}", p.name, say(header, &p.ty))
            }
        });
        let mut params: Vec<String> = params.collect();
        params.extend(sig.is_variadic.then(|| "...".to_owned()));
        format!(
            "func({}) -> {}",
            params.join(", "),
            say(header, &sig.result)
        )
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
                "struct {} {{ {} }}",
                record.tag,
                fields.collect::<Vec<_>>().join(", ")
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
                "{}{}: {}",
                if f.is_const { "const " } else { "" },
                f.name,
                say_sig(&header, &f.sig)
            )
        }));
        out.extend(
            header
                .variables
                .iter()
                .map(|(name, ty, _)| format!("var {name}: {}", say(&header, ty))),
        );
        out.extend(header.unread.iter().map(|at| format!("unread {}", at.line)));
        out.join("\n")
    }

    #[test]
    fn declarations() {
        for (text, wanted) in [
            ("int f(void);", "f: func() -> i32"),
            (
                "extern const char *name(int);",
                "name: func(i32) -> pointer to const char",
            ),
            ("char *const p;", "var p: const pointer to char"),
            (
                "unsigned long long int a, *b;",
                "var a: u64\nvar b: pointer to u64",
            ),
            (
                "long unsigned x; long double y;",
                "var x: ulong32\nvar y: f64",
            ),
            (
                "int printf(const char *format, ...) __attribute__((format(printf, 1, 2)));",
                "printf: func(format: pointer to const char, ...) -> i32",
            ),
            (
                "int abs(int) __attribute__((__nothrow__)) __attribute__((__const__));",
                "const abs: func(i32) -> i32",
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
                "int (f)(int); int ((g))(void);",
                "f: func(i32) -> i32\ng: func() -> i32",
            ),
            (
                "typedef unsigned char Byte; void f(const Byte buf[16], Byte (*m)[4]);",
                "type Byte: u8\nf: func(buf: array 16 of const Byte, m: pointer to array 4 of Byte) -> void",
            ),
            (
                "typedef struct { int x, y; char *z; struct { int w; }; unsigned a : 3; } P;",
                "type P: struct \nstruct  { x: i32, y: i32, z: pointer to char, : struct , a: u32 }\nstruct  { w: i32 }",
            ),
            (
                "enum E { A, B = 1 << 4, C, D = A | C, E1 = sizeof(int), F } ;",
                "enum E { A=0, B=16, C=17, D=17, E1=?, F=? }",
            ),
            (
                "typedef enum { X = -1, Y } T; T f(T);",
                "type T: enum \nenum  { X=-1, Y=0 }\nf: func(T) -> T",
            ),
            (
                "typedef int T; T T2; int f(T T);",
                "type T: i32\nf: func(T: T) -> i32\nvar T2: T",
            ),
            (
                "extern int x = 3, y[] = {1, 2}; _Static_assert(1, \"a;b\");",
                "var x: i32\nvar y: array ? of i32",
            ),
            ("int f(int); int f(int a);", "f: func(a: i32) -> i32"),
            (
                "__declspec(dllimport) int __stdcall f(__builtin_va_list a);",
                "f: func(a: unknown __builtin_va_list) -> i32",
            ),
            // Something unknown doesn't take others with it.
            (
                "int a(void);\nfoo bar(baz) qux { x; }\nint b(void);",
                "a: func() -> i32\nb: func() -> i32\nunread 2",
            ),
            ("}}} ) int a(void);", "unread 1"),
            ("int", "unread 1"),
            ("struct {", "unread 1"),
        ] {
            assert_eq!(shown(text), wanted, "{text}");
        }
    }

    /// Nothing makes it stop working or run for long.
    #[test]
    fn deep_and_broken() {
        for text in [
            "(".repeat(100_000),
            "int ".to_owned() + &"(*".repeat(100_000),
            "struct {".repeat(100_000),
            "[".repeat(1000),
            "int f(".repeat(50_000),
        ] {
            _ = shown(&text);
        }
    }
}
