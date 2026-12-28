//! Reads declarations of TypeScript. It knows all of their syntax. What it can't read is skipped up to its end, and
//! remembered.

use std::borrow::Cow;

use super::lexer::{Kind, Token, tokens};
use super::tree::{
    Body, Case, Change, Decl, DeclKind, File, Generic, Key, Link, Mapped, Member, MemberKind,
    Object, Param, Part, Path, Sig, Ty, Value,
};

/// How many types and members can be inside of each other. Real files have up to about 40.
const DEEPEST: u32 = 150;

/// How many `[]` and `[key]` can stand behind each other, which goes down one level each time too.
const LONGEST: u32 = 20;

/// Reads a file. Whatever the text is, there is a result.
pub(super) fn parse(text: &str) -> File<'_> {
    let tokens = tokens(text);
    let mut parser = Parser {
        pairs: pairs(&tokens),
        tokens: &tokens,
        at: 0,
        depth: 0,
        is_limit: false,
        unread: Vec::new(),
    };
    let body = parser.body(usize::MAX);
    let (paths, packages) = references(text);
    File {
        body,
        paths,
        packages,
        unread: parser.unread,
    }
}

/// For each bracket that opens something, the token that closes it.
fn pairs(tokens: &[Token<'_>]) -> Vec<u32> {
    let mut out = vec![0; tokens.len()];
    let mut open = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        match token.text {
            "(" | "[" | "{" => open.push(i),
            ")" | "]" | "}" => {
                if let Some(start) = open.pop() {
                    out[start] = i as u32;
                }
            }
            _ => {}
        }
    }
    for start in open {
        out[start] = tokens.len() as u32;
    }
    out
}

/// `/// <reference path="a.d.ts" />` and `/// <reference types="a" />`, which stand before everything else.
fn references(text: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut paths, mut packages) = (Vec::new(), Vec::new());
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    while let Some(line) = lines.next().map(str::trim) {
        if line.starts_with("/*") {
            if !line.contains("*/") {
                lines.find(|line| line.contains("*/"));
            }
            continue;
        }
        if !line.is_empty() && !line.starts_with("//") {
            break;
        }
        let Some(reference) = line.strip_prefix("///").map(str::trim) else {
            continue;
        };
        let Some(reference) = reference.strip_prefix("<reference") else {
            continue;
        };
        for (word, all) in [("path", &mut paths), ("types", &mut packages)] {
            let value = reference
                .split_once(&format!("{word}="))
                .map(|(_, rest)| rest);
            let quote = value.and_then(|rest| rest.chars().next());
            if let (Some(value), Some(quote @ ('"' | '\''))) = (value, quote)
                && let Some((value, _)) = value[1..].split_once(quote)
            {
                all.push(value);
            }
        }
    }
    (paths, packages)
}

struct Parser<'t, 'a> {
    tokens: &'t [Token<'a>],
    pairs: Vec<u32>,
    at: usize,
    depth: u32,
    /// Whether this is what follows `extends` in a condition, so that `?` ends it.
    is_limit: bool,
    unread: Vec<u32>,
}

/// What stands between `{` and `}` in `import` and `export`: the name on the other side, the one here, and whether it
/// is only a type.
type Listed<'a> = (Cow<'a, str>, Cow<'a, str>, bool);

/// Something that isn't understood.
#[derive(Debug)]
struct Unread;

type Read<T> = Result<T, Unread>;

impl<'a> Parser<'_, 'a> {
    fn text(&self) -> &'a str {
        self.text_at(0)
    }

    /// The text of a token further on. A text in quotes is never the same as a sign or a word, because of its quotes.
    fn text_at(&self, n: usize) -> &'a str {
        self.tokens.get(self.at + n).map_or("", |t| t.text)
    }

    fn is(&self, kind: Kind) -> bool {
        self.is_at(0, kind)
    }

    fn is_at(&self, n: usize, kind: Kind) -> bool {
        self.tokens.get(self.at + n).is_some_and(|t| t.kind == kind)
    }

    /// Whether there is another token on the same line.
    fn goes_on(&self) -> bool {
        self.tokens.get(self.at).is_some_and(|t| !t.is_first)
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_it = self.at < self.tokens.len() && self.text() == text;
        self.at += usize::from(is_it);
        is_it
    }

    fn expect(&mut self, text: &str) -> Read<()> {
        if self.eat(text) { Ok(()) } else { Err(Unread) }
    }

    fn word(&mut self) -> Read<&'a str> {
        if !self.is(Kind::Word) {
            return Err(Unread);
        }
        self.at += 1;
        Ok(self.tokens[self.at - 1].text)
    }

    fn quoted(&mut self) -> Read<Cow<'a, str>> {
        if !self.is(Kind::Text) {
            return Err(Unread);
        }
        self.at += 1;
        Ok(unquoted(self.tokens[self.at - 1].text))
    }

    /// Goes behind the bracket that belongs to the one here.
    fn skip_brackets(&mut self) {
        let end = self.pairs.get(self.at).copied().unwrap_or(0) as usize;
        self.at = end.max(self.at) + 1;
        self.at = self.at.min(self.tokens.len());
    }

    /// Goes to one of these signs, which isn't in brackets, or before a closing bracket.
    fn skip_to(&mut self, ends: &[&str]) {
        while self.at < self.tokens.len() {
            match self.text() {
                text if ends.contains(&text) => return,
                ")" | "]" | "}" => return,
                "(" | "[" | "{" => self.skip_brackets(),
                _ => self.at += 1,
            }
        }
    }

    /// Goes to the end of a declaration: behind `;`, or before a line that begins with a word that starts one.
    fn skip_declaration(&mut self, end: usize) {
        let start = self.at;
        while self.at < self.tokens.len().min(end) {
            let token = self.tokens[self.at];
            let starts = matches!(
                token.text,
                "export"
                    | "declare"
                    | "import"
                    | "interface"
                    | "type"
                    | "class"
                    | "function"
                    | "const"
                    | "let"
                    | "var"
                    | "enum"
                    | "namespace"
                    | "module"
                    | "abstract"
            );
            match token.text {
                _ if starts && token.is_first && self.at > start => return,
                ";" => {
                    self.at += 1;
                    return;
                }
                "(" | "[" | "{" => self.skip_brackets(),
                _ => self.at += 1,
            }
        }
    }

    /// Goes down one level, and refuses if there are too many.
    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Read<T>) -> Read<T> {
        self.depth += 1;
        let out = if self.depth > DEEPEST {
            Err(Unread)
        } else {
            read(self)
        };
        self.depth -= 1;
        out
    }

    /// Reads with another [`Self::is_limit`].
    fn with_limit<T>(
        &mut self,
        is_limit: bool,
        read: impl FnOnce(&mut Self) -> Read<T>,
    ) -> Read<T> {
        let before = std::mem::replace(&mut self.is_limit, is_limit);
        let out = read(self);
        self.is_limit = before;
        out
    }

    /// Everything up to a token.
    fn body(&mut self, end: usize) -> Body<'a> {
        let mut out = Body::default();
        while self.at < self.tokens.len().min(end) {
            if self.eat(";") {
                continue;
            }
            let start = self.at;
            let counts = (out.decls.len(), out.links.len());
            if self.declaration(&mut out).is_err() {
                self.unread.push(self.tokens[start].line);
                out.decls.truncate(counts.0);
                out.links.truncate(counts.1);
                self.at = start;
                self.skip_declaration(end);
            }
        }
        out
    }

    /// `{ … }` with declarations.
    fn block(&mut self) -> Read<Body<'a>> {
        if self.text() != "{" {
            return Err(Unread);
        }
        let end = self.pairs[self.at] as usize;
        self.at += 1;
        let out = self.nested(|it| Ok(it.body(end)))?;
        self.at = (end + 1).min(self.tokens.len());
        Ok(out)
    }

    fn declaration(&mut self, out: &mut Body<'a>) -> Read<()> {
        let Token { docs, line, .. } = self.tokens[self.at];
        while self.eat("@") {
            self.path()?;
            if self.text() == "(" {
                self.skip_brackets();
            }
        }
        let is_exported = self.eat("export");
        if is_exported && self.export(out)? {
            return Ok(());
        }
        let is_default = is_exported && self.eat("default");
        while matches!(self.text(), "declare" | "abstract" | "async")
            && self.is_at(1, Kind::Word)
            && !self.tokens[self.at + 1].is_first
        {
            self.at += 1;
        }
        let is_abstract = self.at > 0 && self.text_before() == "abstract";
        let mut add = |name, kind| {
            out.decls.push(Decl {
                name,
                kind,
                is_exported,
                is_default,
                docs,
                line,
            });
        };
        let word = self.text();
        // `type` and the like can be names: `export default type;`
        let is_keyword = match word {
            "function" | "class" | "import" => true,
            "const" | "let" | "var" | "enum" | "type" | "interface" | "namespace" => {
                self.is_at(1, Kind::Word) || self.text_at(1) == "{"
            }
            "module" => self.is_at(1, Kind::Word) || self.is_at(1, Kind::Text),
            "global" => self.text_at(1) == "{",
            _ => false,
        };
        if !is_keyword {
            if !is_default {
                return Err(Unread);
            }
            let path = self.path()?;
            // `export default a as B`
            if self.goes_on() {
                self.skip_value(&[";"]);
            }
            out.links.push(Link::Default(path));
            out.is_explicit = true;
            return Ok(());
        }
        self.at += 1;
        match word {
            "function" => {
                self.eat("*");
                let name = if self.is(Kind::Word) {
                    self.word()?
                } else {
                    ""
                };
                let sig = self.sig(":")?;
                self.code();
                add(name, DeclKind::Func(sig));
            }
            "const" | "enum" if word == "enum" || self.text() == "enum" => {
                let is_const = word == "const" && self.eat("enum");
                let name = self.word()?;
                let cases = self.cases()?;
                add(name, DeclKind::Enum(cases, is_const));
            }
            // `const { a, b: c }: T`
            "const" | "let" | "var" if self.text() == "{" => {
                self.at += 1;
                while !self.eat("}") {
                    let mut name = self.word()?;
                    if self.eat(":") {
                        name = self.word()?;
                    }
                    add(name, DeclKind::Value(None));
                    if !self.eat(",") && self.text() != "}" {
                        return Err(Unread);
                    }
                }
                self.typed_or_value(&[";"])?;
            }
            "const" | "let" | "var" => loop {
                let name = self.word()?;
                self.eat("!");
                let ty = self.typed_or_value(&[",", ";"])?;
                add(name, DeclKind::Value(ty));
                if !self.eat(",") {
                    break;
                }
            },
            "type" => {
                let name = self.word()?;
                let generics = self.generics()?;
                self.expect("=")?;
                let ty = self.ty()?;
                add(name, DeclKind::Alias(generics, ty));
            }
            "interface" => {
                let name = self.word()?;
                let object = self.object(false, false)?;
                add(name, DeclKind::Interface(object));
            }
            "class" => {
                let is_named =
                    self.is(Kind::Word) && !matches!(self.text(), "extends" | "implements");
                let name = if is_named { self.word()? } else { "" };
                let object = self.object(true, is_abstract)?;
                add(name, DeclKind::Class(object));
            }
            "namespace" | "module" => {
                if self.is(Kind::Text) {
                    let name = self.quoted()?;
                    // `declare module "x";` has everything, but nobody knows what.
                    let body = if self.text() == "{" {
                        self.block()?
                    } else {
                        Body::default()
                    };
                    add("", DeclKind::Module(name, body));
                    return Ok(());
                }
                let path = self.path()?;
                let mut kind = DeclKind::Namespace(self.block()?);
                for name in path.rest.iter().rev() {
                    let inner = Decl {
                        name,
                        kind,
                        is_exported: true,
                        is_default: false,
                        docs: "",
                        line,
                    };
                    kind = DeclKind::Namespace(Body {
                        decls: vec![inner],
                        ..Body::default()
                    });
                }
                add(path.first, kind);
            }
            "global" => {
                let body = self.block()?;
                add("", DeclKind::Global(body));
            }
            "import" => return self.import(out, is_exported, docs, line),
            _ => return Err(Unread),
        }
        Ok(())
    }

    fn text_before(&self) -> &'a str {
        self.tokens[self.at - 1].text
    }

    /// The body of a function, which files with code have.
    fn code(&mut self) {
        if self.text() == "{" && self.goes_on() {
            self.skip_brackets();
        }
    }

    /// `: T`, `= 1`, both or nothing.
    fn typed_or_value(&mut self, ends: &[&str]) -> Read<Option<Ty<'a>>> {
        let ty = if self.eat(":") {
            Some(self.ty()?)
        } else {
            None
        };
        if !self.eat("=") {
            return Ok(ty);
        }
        // `const a = 3` and `static readonly a = B.c`, which TypeScript writes for constants.
        let start = self.at;
        let value = if ty.is_some() || self.text() == "{" || self.text() == "[" {
            None
        } else if self.is(Kind::Word) && !matches!(self.text(), "true" | "false") {
            self.path().ok().map(|path| Ty::Typeof(path, Vec::new()))
        } else {
            self.simple().ok()
        };
        if value.is_some() && (ends.contains(&self.text()) || self.text() == "}" || !self.goes_on())
        {
            return Ok(value);
        }
        self.at = start;
        self.skip_value(ends);
        Ok(ty)
    }

    /// Goes behind a value: to one of these signs or the next line.
    fn skip_value(&mut self, ends: &[&str]) {
        let start = self.at;
        while self.at < self.tokens.len() {
            let token = self.tokens[self.at];
            match token.text {
                text if ends.contains(&text) => return,
                _ if token.is_first && self.at > start => return,
                ")" | "]" | "}" => return,
                "(" | "[" | "{" => self.skip_brackets(),
                _ => self.at += 1,
            }
        }
    }

    /// What follows `export`, if it isn't a declaration. `true` if it was read.
    fn export(&mut self, out: &mut Body<'a>) -> Read<bool> {
        if self.eat("=") {
            out.is_explicit = true;
            // `export = class A { … }`
            if self.text() == "class" && self.is_at(1, Kind::Word) {
                out.links.push(Link::Equals(Path::one(self.text_at(1))));
                return Ok(false);
            }
            let path = self.path()?;
            out.links.push(Link::Equals(path));
            return Ok(true);
        }
        // `export as namespace X`
        if self.text() == "as" && self.text_at(1) == "namespace" {
            self.at += 2;
            self.word()?;
            return Ok(true);
        }
        let is_type = self.text() == "type" && matches!(self.text_at(1), "{" | "*");
        self.at += usize::from(is_type);
        if self.eat("*") {
            let name = if self.eat("as") {
                Some(self.name()?)
            } else {
                None
            };
            self.expect("from")?;
            let file = self.source()?;
            out.links.push(match name {
                Some(name) => Link::Export {
                    name,
                    from: "*".into(),
                    file: Some(file),
                    is_type,
                },
                None => Link::All { file, is_type },
            });
            out.is_explicit = true;
            return Ok(true);
        }
        if self.text() != "{" {
            return Ok(false);
        }
        let all = self.names()?;
        let file = if self.eat("from") {
            Some(self.source()?)
        } else {
            None
        };
        out.links
            .extend(all.into_iter().map(|(from, name, is_one)| Link::Export {
                name,
                from,
                file: file.clone(),
                is_type: is_type || is_one,
            }));
        out.is_explicit = true;
        Ok(true)
    }

    /// What follows `import`.
    fn import(
        &mut self,
        out: &mut Body<'a>,
        is_exported: bool,
        docs: &'a str,
        line: u32,
    ) -> Read<()> {
        if self.is(Kind::Text) {
            let file = self.source()?;
            out.links.push(Link::Run(file));
            return Ok(());
        }
        // `import type from "x"` has the name `type`.
        if matches!(self.text(), "type" | "defer")
            && self.text_at(1) != ","
            && self.text_at(1) != "="
            && (self.text_at(1) != "from" || self.text_at(2) == "from")
        {
            self.at += 1;
        }
        let mut all: Vec<(&'a str, Cow<'a, str>)> = Vec::new();
        loop {
            if self.eat("*") {
                self.expect("as")?;
                all.push((self.word()?, "*".into()));
            } else if self.text() == "{" {
                for (from, name, _) in self.names()? {
                    let Cow::Borrowed(name) = name else {
                        return Err(Unread);
                    };
                    all.push((name, from));
                }
            } else {
                let name = self.word()?;
                if self.eat("=") {
                    if self.text() == "require" && self.text_at(1) == "(" {
                        self.at += 2;
                        let file = self.quoted()?;
                        self.expect(")")?;
                        out.links.push(Link::Import {
                            name,
                            from: "=".into(),
                            file,
                        });
                        if is_exported {
                            out.links.push(Link::Export {
                                name: name.into(),
                                from: name.into(),
                                file: None,
                                is_type: false,
                            });
                        }
                        return Ok(());
                    }
                    let path = self.path()?;
                    out.decls.push(Decl {
                        name,
                        kind: DeclKind::Import(path),
                        is_exported,
                        is_default: false,
                        docs,
                        line,
                    });
                    return Ok(());
                }
                all.push((name, "default".into()));
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect("from")?;
        let file = self.source()?;
        out.links
            .extend(all.into_iter().map(|(name, from)| Link::Import {
                name,
                from,
                file: file.clone(),
            }));
        Ok(())
    }

    /// `"./x.js" with { type: "json" }`
    fn source(&mut self) -> Read<Cow<'a, str>> {
        let file = self.quoted()?;
        if matches!(self.text(), "with" | "assert") && self.text_at(1) == "{" {
            self.at += 1;
            self.skip_brackets();
        }
        Ok(file)
    }

    /// A name in `import` and `export`, which can have quotes.
    fn name(&mut self) -> Read<Cow<'a, str>> {
        if self.is(Kind::Text) {
            return self.quoted();
        }
        self.word().map(Cow::Borrowed)
    }

    /// `{ a, b as c, type D }`: the name on the other side, the one here, and whether it is only a type.
    fn names(&mut self) -> Read<Vec<Listed<'a>>> {
        self.expect("{")?;
        let mut out = Vec::new();
        while !self.eat("}") {
            // `type`, `type as x` and `type as` are different things.
            let is_type = self.text() == "type"
                && match self.text_at(1) {
                    "," | "}" => false,
                    "as" => matches!(self.text_at(2), "," | "}" | "as"),
                    _ => true,
                };
            self.at += usize::from(is_type);
            let from = self.name()?;
            let name = if self.eat("as") {
                self.name()?
            } else {
                from.clone()
            };
            out.push((from, name, is_type));
            if !self.eat(",") && self.text() != "}" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// `{ A = "a", B }`
    fn cases(&mut self) -> Read<Vec<Case<'a>>> {
        self.expect("{")?;
        let mut out = Vec::new();
        while !self.eat("}") {
            let docs = self.tokens.get(self.at).ok_or(Unread)?.docs;
            let name = match self.key()? {
                Key::Name(name) => name,
                Key::Computed(_) | Key::None => return Err(Unread),
            };
            let mut value = Value::Next;
            if self.eat("=") {
                let start = self.at;
                let minus = self.eat("-");
                let token = *self.tokens.get(self.at).ok_or(Unread)?;
                self.at += 1;
                value = match (token.kind, minus) {
                    (Kind::Text | Kind::Template, false) => Value::Text(unquoted(token.text)),
                    (Kind::Number, false) => Value::Number(token.text.into()),
                    (Kind::Number, true) => Value::Number(format!("-{}", token.text).into()),
                    _ => Value::Other,
                };
                if !matches!(self.text(), "," | "}") {
                    value = Value::Other;
                    self.at = start;
                    self.skip_to(&[","]);
                }
            }
            out.push(Case { name, value, docs });
            if !self.eat(",") && self.text() != "}" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// `<T> extends A, B implements C { … }`
    fn object(&mut self, is_class: bool, is_abstract: bool) -> Read<Object<'a>> {
        let generics = self.generics()?;
        let (mut extends, mut implements) = (Vec::new(), Vec::new());
        while matches!(self.text(), "extends" | "implements") {
            let is_base = self.text() == "extends";
            self.at += 1;
            loop {
                let ty = self.suffixed()?;
                if is_base {
                    &mut extends
                } else {
                    &mut implements
                }
                .push(ty);
                if !self.eat(",") {
                    break;
                }
            }
        }
        Ok(Object {
            generics,
            extends,
            implements,
            members: self.members(is_class)?,
            is_abstract,
        })
    }

    fn generics(&mut self) -> Read<Vec<Generic<'a>>> {
        let mut out = Vec::new();
        if !self.eat("<") {
            return Ok(out);
        }
        while !self.eat(">") {
            while matches!(self.text(), "const" | "in" | "out") && self.is_at(1, Kind::Word) {
                // `<in extends X>` has the name `in`, which nobody writes.
                self.at += 1;
            }
            let name = self.word()?;
            let limit = if self.eat("extends") {
                Some(self.with_limit(false, Self::ty)?)
            } else {
                None
            };
            let default = if self.eat("=") {
                Some(self.with_limit(false, Self::ty)?)
            } else {
                None
            };
            out.push(Generic {
                name,
                limit,
                default,
            });
            if !self.eat(",") && self.text() != ">" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// `<T>(a: A, b?: B): R`, where `arrow` is what stands before the result.
    fn sig(&mut self, arrow: &str) -> Read<Sig<'a>> {
        let generics = self.generics()?;
        let params = self.with_limit(false, Self::params)?;
        let result = if self.eat(arrow) {
            Some(self.with_limit(false, Self::result)?)
        } else {
            None
        };
        Ok(Sig {
            generics,
            params,
            result,
        })
    }

    fn params(&mut self) -> Read<Vec<Param<'a>>> {
        self.expect("(")?;
        let mut out = Vec::new();
        while !self.eat(")") {
            while self.eat("@") {
                self.path()?;
                if self.text() == "(" {
                    self.skip_brackets();
                }
            }
            // `constructor(private a: A)`
            while matches!(
                self.text(),
                "public" | "private" | "protected" | "readonly" | "override"
            ) && self.is_at(1, Kind::Word)
            {
                self.at += 1;
            }
            let is_rest = self.eat("...");
            let name = if matches!(self.text(), "{" | "[") {
                self.skip_brackets();
                ""
            } else {
                self.word()?
            };
            let is_optional = self.eat("?");
            let ty = if self.eat(":") {
                Some(self.ty()?)
            } else {
                None
            };
            let has_value = self.eat("=");
            if has_value {
                self.skip_to(&[","]);
            }
            // `this: T` is no parameter.
            if name != "this" {
                out.push(Param {
                    name,
                    ty,
                    is_optional: is_optional || has_value,
                    is_rest,
                });
            }
            if !self.eat(",") && self.text() != ")" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// A type, or `x is T` and `asserts x`.
    fn result(&mut self) -> Read<Ty<'a>> {
        let follows = |it: &Self, n: usize| it.tokens.get(it.at + n).is_some_and(|t| !t.is_first);
        let asserts = self.text() == "asserts" && self.is_at(1, Kind::Word) && follows(self, 1);
        let n = usize::from(asserts);
        let is_is =
            self.is_at(n, Kind::Word) && self.text_at(n + 1) == "is" && follows(self, n + 1);
        if !is_is && !(asserts && self.text_at(1) != "is") {
            return self.ty();
        }
        self.at += n;
        let name = self.word()?;
        let ty = if is_is {
            self.at += 1;
            Some(Box::new(self.ty()?))
        } else {
            None
        };
        Ok(Ty::Is(name, ty, asserts))
    }

    /// `{ a: A; b?(): B }`
    fn members(&mut self, in_class: bool) -> Read<Vec<Member<'a>>> {
        if self.text() != "{" {
            return Err(Unread);
        }
        let end = self.pairs[self.at] as usize;
        self.at += 1;
        let read = |it: &mut Self| {
            let mut out = Vec::new();
            while it.at < end {
                if it.eat(";") || it.eat(",") {
                    continue;
                }
                let start = it.at;
                match it.member(in_class) {
                    Ok(member) if it.at <= end => out.extend(member),
                    // Something unknown doesn't take the others with it.
                    _ => {
                        it.unread.push(it.tokens[start].line);
                        it.at = start + 1;
                        it.skip_value(&[";", ","]);
                    }
                }
            }
            Ok(out)
        };
        let out = self.nested(|it| it.with_limit(false, read))?;
        if end >= self.tokens.len() {
            return Err(Unread);
        }
        self.at = end + 1;
        Ok(out)
    }

    /// The name of a member or a case.
    fn key(&mut self) -> Read<Key<'a>> {
        let token = *self.tokens.get(self.at).ok_or(Unread)?;
        let name = match token.kind {
            Kind::Word | Kind::Number => token.text.into(),
            Kind::Text => unquoted(token.text),
            _ if token.text == "[" => {
                // `[Symbol.iterator]`, `["a"]`
                self.at += 1;
                let inner = *self.tokens.get(self.at).ok_or(Unread)?;
                let key = match inner.kind {
                    Kind::Text | Kind::Template | Kind::Number => {
                        self.at += 1;
                        Key::Name(if inner.kind == Kind::Number {
                            inner.text.into()
                        } else {
                            unquoted(inner.text)
                        })
                    }
                    _ => Key::Computed(self.path()?),
                };
                self.expect("]")?;
                return Ok(key);
            }
            _ => return Err(Unread),
        };
        self.at += 1;
        Ok(Key::Name(name))
    }

    /// One member. `static { … }` is none.
    fn member(&mut self, in_class: bool) -> Read<Option<Member<'a>>> {
        let docs = self.tokens[self.at].docs;
        while self.eat("@") {
            self.path()?;
            if self.text() == "(" {
                self.skip_brackets();
            }
        }
        let mut out = Member {
            key: Key::None,
            kind: MemberKind::Property(None),
            is_optional: false,
            is_static: false,
            is_readonly: false,
            is_hidden: false,
            docs,
        };
        // A word is a name if one of these follows, as in `readonly: boolean`.
        while !matches!(
            self.text_at(1),
            ":" | "?" | "(" | "<" | ";" | "," | "}" | "=" | "!" | ""
        ) {
            match self.text() {
                "static" if self.text_at(1) == "{" => {
                    self.at += 1;
                    self.skip_brackets();
                    return Ok(None);
                }
                "static" => out.is_static = true,
                "private" | "protected" => out.is_hidden = true,
                "readonly" => out.is_readonly = true,
                "public" | "abstract" | "declare" | "override" | "accessor" | "async" => {}
                "get" | "set" => {
                    let is_get = self.text() == "get";
                    self.at += 1;
                    out.is_hidden |= self.is_private_name();
                    out.key = self.key()?;
                    let mut sig = self.sig(":")?;
                    self.code();
                    out.kind = if is_get {
                        MemberKind::Get(sig.result)
                    } else {
                        MemberKind::Set(sig.params.pop().and_then(|param| param.ty))
                    };
                    return Ok(Some(out));
                }
                _ => break,
            }
            self.at += 1;
        }
        self.eat("*");
        // `[key: string]: T`
        if self.text() == "[" && self.is_at(1, Kind::Word) && matches!(self.text_at(2), ":" | "?") {
            self.at += 2;
            self.eat("?");
            self.expect(":")?;
            let from = self.ty()?;
            self.expect("]")?;
            self.eat("?");
            let to = if self.eat(":") { self.ty()? } else { any() };
            out.kind = MemberKind::Index(from, to);
            return Ok(Some(out));
        }
        if matches!(self.text(), "(" | "<") {
            out.kind = MemberKind::Call(self.sig(":")?);
            return Ok(Some(out));
        }
        let is_word = self.is(Kind::Word);
        out.is_hidden |= self.is_private_name();
        out.key = self.key()?;
        out.is_optional = self.eat("?");
        self.eat("!");
        if matches!(self.text(), "(" | "<") {
            let sig = self.sig(":")?;
            self.code();
            // In a class, `new()` is a method with this name.
            let is_new = is_word
                && matches!(&out.key, Key::Name(name) if *name == if in_class { "constructor" } else { "new" });
            out.kind = if is_new {
                out.key = Key::None;
                MemberKind::New(sig)
            } else {
                MemberKind::Method(sig)
            };
        } else {
            out.kind = MemberKind::Property(self.typed_or_value(&[";", ","])?);
        }
        Ok(Some(out))
    }

    /// `#name`
    fn is_private_name(&self) -> bool {
        self.is(Kind::Word) && self.text().starts_with('#')
    }

    fn ty(&mut self) -> Read<Ty<'a>> {
        self.nested(|it| {
            let ty = it.union()?;
            // `T extends U ? A : B`
            if it.is_limit || it.text() != "extends" || !it.goes_on() {
                return Ok(ty);
            }
            it.at += 1;
            let limit = it.with_limit(true, Self::ty)?;
            it.expect("?")?;
            let yes = it.ty()?;
            it.expect(":")?;
            let no = it.ty()?;
            Ok(Ty::Conditional(Box::new([ty, limit, yes, no])))
        })
    }

    fn union(&mut self) -> Read<Ty<'a>> {
        self.eat("|");
        let first = self.intersection()?;
        if self.text() != "|" {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat("|") {
            all.push(self.intersection()?);
        }
        Ok(Ty::Union(all))
    }

    fn intersection(&mut self) -> Read<Ty<'a>> {
        self.eat("&");
        let first = self.suffixed()?;
        if self.text() != "&" {
            return Ok(first);
        }
        let mut all = vec![first];
        while self.eat("&") {
            all.push(self.suffixed()?);
        }
        Ok(Ty::Intersection(all))
    }

    /// `T[]` and `T["a"]`, with the words that stand before them.
    fn suffixed(&mut self) -> Read<Ty<'a>> {
        if self.is(Kind::Word) {
            let is_operator = [Kind::Word, Kind::Text, Kind::Template]
                .iter()
                .any(|kind| self.is_at(1, *kind))
                || matches!(self.text_at(1), "(" | "[" | "{");
            match self.text() {
                "keyof" if is_operator => {
                    self.at += 1;
                    let of = self.nested(Self::suffixed)?;
                    return Ok(Ty::Keyof(Box::new(of)));
                }
                "readonly" if is_operator => {
                    self.at += 1;
                    let of = self.nested(Self::suffixed)?;
                    return Ok(Ty::Readonly(Box::new(of)));
                }
                "unique" if self.text_at(1) == "symbol" => {
                    self.at += 2;
                    return Ok(Ty::Unique);
                }
                "infer" if self.is_at(1, Kind::Word) => {
                    self.at += 1;
                    let name = self.word()?;
                    return Ok(Ty::Infer(name, self.limit_of_infer().map(Box::new)));
                }
                _ => {}
            }
        }
        let mut ty = self.simple()?;
        let mut count = 0;
        // A line that begins with `[` is the next member.
        while self.text() == "[" && self.goes_on() {
            count += 1;
            if count > LONGEST {
                return Err(Unread);
            }
            self.at += 1;
            if self.eat("]") {
                ty = Ty::Array(Box::new(ty));
            } else {
                let at = self.with_limit(false, Self::ty)?;
                self.expect("]")?;
                ty = Ty::Index(Box::new(ty), Box::new(at));
            }
        }
        Ok(ty)
    }

    /// `infer A extends B`, but not in `infer A extends B ? C : D`.
    fn limit_of_infer(&mut self) -> Option<Ty<'a>> {
        let start = self.at;
        if !self.eat("extends") {
            return None;
        }
        match self.with_limit(true, Self::ty) {
            Ok(ty) if self.is_limit || self.text() != "?" => Some(ty),
            _ => {
                self.at = start;
                None
            }
        }
    }

    fn simple(&mut self) -> Read<Ty<'a>> {
        let token = *self.tokens.get(self.at).ok_or(Unread)?;
        match (token.kind, token.text) {
            (Kind::Text, text) => {
                self.at += 1;
                Ok(Ty::Text(unquoted(text)))
            }
            (Kind::Template, text) => {
                self.at += 1;
                template(text, self.depth)
            }
            (Kind::Number, text) => {
                self.at += 1;
                Ok(Ty::Number(text.into()))
            }
            (_, "-") if self.is_at(1, Kind::Number) => {
                self.at += 2;
                Ok(Ty::Number(format!("-{}", self.text_before()).into()))
            }
            (_, "{") => {
                if self.is_mapped() {
                    return self.nested(|it| it.with_limit(false, Self::mapped));
                }
                Ok(Ty::Object(self.members(false)?))
            }
            (_, "[") => self.nested(|it| it.with_limit(false, Self::tuple)),
            (_, "<") => self.func().map(Ty::Func),
            (_, "(") => {
                if self.is_func() {
                    return self.func().map(Ty::Func);
                }
                self.at += 1;
                let ty = self.with_limit(false, Self::ty)?;
                self.expect(")")?;
                Ok(ty)
            }
            (Kind::Word, "abstract" | "new") if matches!(self.text_at(1), "new" | "(" | "<") => {
                self.eat("abstract");
                self.expect("new")?;
                self.func().map(Ty::New)
            }
            (Kind::Word, "typeof") if self.is_at(1, Kind::Word) => {
                self.at += 1;
                if self.text() == "import" && self.text_at(1) == "(" {
                    return self.import_type(true);
                }
                let path = self.path()?;
                Ok(Ty::Typeof(path, self.args()?))
            }
            (Kind::Word, "import") if self.text_at(1) == "(" => self.import_type(false),
            (Kind::Word, _) => {
                let path = self.path()?;
                Ok(Ty::Name(path, self.args()?))
            }
            _ => Err(Unread),
        }
    }

    /// `import("x", { with: … }).A<B>`
    fn import_type(&mut self, is_typeof: bool) -> Read<Ty<'a>> {
        self.expect("import")?;
        self.expect("(")?;
        let file = self.quoted()?;
        self.skip_to(&[]);
        self.expect(")")?;
        let path = if self.eat(".") {
            self.path()?
        } else {
            Path::one("")
        };
        Ok(Ty::Import(file, path, self.args()?, is_typeof))
    }

    /// `A.B`
    fn path(&mut self) -> Read<Path<'a>> {
        let mut path = Path::one(self.word()?);
        while self.text() == "." && self.is_at(1, Kind::Word) {
            self.at += 1;
            path.rest.push(self.word()?);
        }
        Ok(path)
    }

    /// `<A, B>`
    fn args(&mut self) -> Read<Vec<Ty<'a>>> {
        let mut out = Vec::new();
        if self.text() != "<" || !self.goes_on() {
            return Ok(out);
        }
        self.at += 1;
        while !self.eat(">") {
            out.push(self.with_limit(false, Self::ty)?);
            if !self.eat(",") && self.text() != ">" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// Whether `{` here begins `{ [K in T]: U }`.
    fn is_mapped(&self) -> bool {
        let mut at = 1;
        while matches!(self.text_at(at), "readonly" | "-" | "+") {
            at += 1;
        }
        self.text_at(at) == "[" && self.is_at(at + 1, Kind::Word) && self.text_at(at + 2) == "in"
    }

    /// `{ readonly [K in From as Name]?: To }`
    fn mapped(&mut self) -> Read<Ty<'a>> {
        fn change(it: &mut Parser<'_, '_>, word: &str) -> Read<Change> {
            let change = match it.text() {
                "+" => Change::Add,
                "-" => Change::Remove,
                text if text == word => {
                    it.at += 1;
                    return Ok(Change::Add);
                }
                _ => return Ok(Change::Keep),
            };
            it.at += 1;
            it.expect(word)?;
            Ok(change)
        }
        self.expect("{")?;
        let readonly = change(self, "readonly")?;
        self.expect("[")?;
        let key = self.word()?;
        self.expect("in")?;
        let from = self.ty()?;
        let name = if self.eat("as") {
            Some(self.ty()?)
        } else {
            None
        };
        self.expect("]")?;
        let optional = change(self, "?")?;
        let to = if self.eat(":") {
            Some(self.ty()?)
        } else {
            None
        };
        while self.eat(";") || self.eat(",") {}
        self.expect("}")?;
        Ok(Ty::Mapped(Box::new(Mapped {
            key,
            from,
            name,
            to,
            optional,
            readonly,
        })))
    }

    /// `[A, b?: B, ...C[]]`
    fn tuple(&mut self) -> Read<Ty<'a>> {
        self.expect("[")?;
        let mut out = Vec::new();
        while !self.eat("]") {
            let mut is_rest = self.eat("...");
            let mut is_optional = false;
            let mut name = "";
            if self.is(Kind::Word)
                && (self.text_at(1) == ":" || self.text_at(1) == "?" && self.text_at(2) == ":")
            {
                name = self.word()?;
                is_optional = self.eat("?");
                self.expect(":")?;
                is_rest |= self.eat("...");
            }
            let ty = self.ty()?;
            is_optional |= self.eat("?");
            out.push(Part {
                name,
                ty,
                is_optional,
                is_rest,
            });
            if !self.eat(",") && self.text() != "]" {
                return Err(Unread);
            }
        }
        Ok(Ty::Tuple(out))
    }

    fn func(&mut self) -> Read<Box<Sig<'a>>> {
        self.nested(|it| it.sig("=>")).map(Box::new)
    }

    /// Whether the `(` here begins the parameters of a function.
    fn is_func(&self) -> bool {
        let start = self.at + 1;
        let end = match self.text_at(1) {
            ")" | "..." => return true,
            "{" | "[" => self.pairs[start] as usize,
            _ if self.is_at(1, Kind::Word) => start,
            _ => return false,
        };
        let text = |i: usize| self.tokens.get(i).map_or("", |t| t.text);
        match text(end + 1) {
            ":" | "," | "=" => true,
            // `(a?: A)`, but not `(a ? b : c)`, which can't be here.
            "?" => true,
            ")" => text(end + 2) == "=>",
            _ => false,
        }
    }
}

fn any<'a>() -> Ty<'a> {
    Ty::Name(Path::one("any"), Vec::new())
}

/// `` `a${B}c` ``, with its backticks.
fn template(text: &str, depth: u32) -> Read<Ty<'_>> {
    let inside = text
        .strip_prefix('`')
        .and_then(|text| text.strip_suffix('`'))
        .ok_or(Unread)?;
    let (mut texts, mut types) = (Vec::new(), Vec::new());
    let mut rest = inside;
    loop {
        let bytes = rest.as_bytes();
        let mut i = 0;
        while i < bytes.len() && !(bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{')) {
            i += 1 + usize::from(bytes[i] == b'\\');
        }
        if i >= bytes.len() {
            texts.push(rest);
            return Ok(if types.is_empty() {
                Ty::Text(unquoted(text))
            } else {
                Ty::Template(texts, types)
            });
        }
        texts.push(&rest[..i]);
        // The tokens up to the `}` that belongs to `${`.
        let tokens = tokens(&rest[i + 1..]);
        let pairs = pairs(&tokens);
        let end = pairs.first().copied().unwrap_or(0) as usize;
        let close = tokens.get(end).ok_or(Unread)?;
        let end_of_type = close.text.as_ptr() as usize - rest.as_ptr() as usize;
        let mut parser = Parser {
            tokens: &tokens[1..end],
            pairs: pairs[1..end].iter().map(|i| i.saturating_sub(1)).collect(),
            at: 0,
            depth: depth + 1,
            is_limit: false,
            unread: Vec::new(),
        };
        types.push(parser.ty()?);
        if parser.at < parser.tokens.len() {
            return Err(Unread);
        }
        rest = &rest[end_of_type + 1..];
    }
}

/// A text without its quotes and escapes.
fn unquoted(text: &str) -> Cow<'_, str> {
    let end = if text.len() > 1 && text.ends_with(&text[..1]) {
        text.len() - 1
    } else {
        text.len()
    };
    let inside = text.get(1..end).unwrap_or("");
    if !inside.contains('\\') {
        return inside.into();
    }
    let mut chars = inside.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('v') => out.push('\u{b}'),
            Some('\n') | None => {}
            Some(c @ ('x' | 'u')) => {
                let (mut code, mut len) = code(c, chars.as_str());
                // Two halves, as in `\ud83d\ude00`.
                let after = chars.as_str().get(len..).unwrap_or("");
                if let (0xd800..0xdc00, Some(rest)) = (code, after.strip_prefix("\\u"))
                    && let (low @ 0xdc00..0xe000, more) = self::code('u', rest)
                {
                    code = 0x1_0000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                    len += 2 + more;
                }
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                chars = chars.as_str().get(len..).unwrap_or("").chars();
            }
            Some(c) => out.push(c),
        }
    }
    out.into()
}

/// The number in `\x41`, `\u0041` or `\u{41}`, from behind the letter, and its length.
fn code(letter: char, rest: &str) -> (u32, usize) {
    let (digits, len) = match rest.strip_prefix('{') {
        Some(rest) if letter == 'u' => {
            let len = rest.find('}').unwrap_or(rest.len());
            (&rest[..len], len + 2)
        }
        _ => {
            let len = if letter == 'x' { 2 } else { 4 };
            (rest.get(..len).unwrap_or(""), len)
        }
    };
    (u32::from_str_radix(digits, 16).unwrap_or(0xfffd), len)
}
