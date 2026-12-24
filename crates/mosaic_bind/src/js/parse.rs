//! Reads declarations of TypeScript. What it doesn't know is skipped up to its end, and remembered.

use super::lexer::{Kind, Token, tokens};
use super::tree::{
    Decl, DeclKind, Export, File, Generic, Member, MemberKind, Object, Param, Sig, Ty,
};

/// Reads a file. Whatever the text is, there is a result.
pub(super) fn parse(text: &str) -> File {
    let tokens = tokens(text);
    let mut parser = Parser {
        tokens: &tokens,
        at: 0,
        depth: 0,
        out: File::default(),
    };
    parser.all();
    parser.out
}

struct Parser<'t, 'a> {
    tokens: &'t [Token<'a>],
    at: usize,
    /// How many types and members are inside of each other.
    depth: u32,
    out: File,
}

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
        self.tokens.get(self.at).is_some_and(|t| t.kind == kind)
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_it = self.at < self.tokens.len() && self.text() == text;
        self.at += usize::from(is_it);
        is_it
    }

    fn expect(&mut self, text: &str) -> Read<()> {
        if self.eat(text) { Ok(()) } else { Err(Unread) }
    }

    fn word(&mut self) -> Read<String> {
        if !self.is(Kind::Word) {
            return Err(Unread);
        }
        self.at += 1;
        Ok(self.tokens[self.at - 1].text.to_owned())
    }

    /// Goes behind the bracket that belongs to the one here.
    fn skip_brackets(&mut self) {
        let mut depth = 0u32;
        while self.at < self.tokens.len() {
            match self.text() {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.at += 1;
            if depth == 0 {
                return;
            }
        }
    }

    /// Goes to the end of a declaration: behind `;`, or before a line that begins with a word that starts one.
    fn skip_declaration(&mut self) {
        let start = self.at;
        while let Some(token) = self.tokens.get(self.at) {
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
                    | "enum"
                    | "namespace"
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
        let out = if self.depth > 200 {
            Err(Unread)
        } else {
            read(self)
        };
        self.depth -= 1;
        out
    }

    fn all(&mut self) {
        while self.at < self.tokens.len() {
            if self.eat(";") {
                continue;
            }
            let start = self.at;
            if self.declaration().is_err() {
                self.out.unread.push(self.tokens[start].line);
                self.at = start;
                self.skip_declaration();
            }
        }
    }

    fn declaration(&mut self) -> Read<()> {
        let (docs, line) = (
            self.tokens[self.at].docs.to_owned(),
            self.tokens[self.at].line,
        );
        let is_exported = self.eat("export");
        if is_exported {
            if matches!(self.text(), "*" | "{")
                || self.text() == "type" && matches!(self.text_at(1), "{" | "*")
            {
                self.eat("type");
                let all = self.names(false)?;
                self.out.exports.extend(all);
                return Ok(());
            }
            // `export = x`, `export as namespace X`
            if matches!(self.text(), "=" | "as") {
                return Err(Unread);
            }
        } else if self.text() == "import" {
            self.at += 1;
            // `import "x"`
            if self.is(Kind::Text) {
                self.at += 1;
                return Ok(());
            }
            if self.text() == "type" && self.text_at(1) != "from" {
                self.at += 1;
            }
            let all = self.names(true)?;
            self.out.imports.extend(all);
            return Ok(());
        }
        let is_default = is_exported && self.eat("default");
        while self.eat("declare")
            || self.eat("abstract")
            || self.text() == "async" && self.eat("async")
        {}
        let word = self.word()?;
        let kind = match word.as_str() {
            "function" => {
                self.eat("*");
                let name = if self.is(Kind::Word) {
                    self.word()?
                } else {
                    String::new()
                };
                let sig = self.sig(":")?;
                self.add(
                    name,
                    DeclKind::Func(sig),
                    docs,
                    line,
                    is_exported,
                    is_default,
                );
                return Ok(());
            }
            "const" | "let" | "var" if self.text() != "enum" => {
                loop {
                    let name = self.word()?;
                    let ty = if self.eat(":") {
                        self.ty()?
                    } else {
                        // `const a = 3`, which TypeScript writes for constants.
                        self.expect("=")?;
                        self.eat("-");
                        self.ty()?
                    };
                    self.add(
                        name,
                        DeclKind::Const(ty),
                        docs.clone(),
                        line,
                        is_exported,
                        is_default,
                    );
                    if !self.eat(",") {
                        return Ok(());
                    }
                }
            }
            "type" => {
                let name = self.word()?;
                let generics = self.generics()?;
                self.expect("=")?;
                let ty = self.ty()?;
                self.add(
                    name,
                    DeclKind::Alias(generics, ty),
                    docs,
                    line,
                    is_exported,
                    is_default,
                );
                return Ok(());
            }
            "interface" => DeclKind::Interface,
            "class" => DeclKind::Class,
            "const" | "enum" => {
                self.eat("enum");
                let name = self.word()?;
                let values = self.values()?;
                self.add(
                    name,
                    DeclKind::Enum(values),
                    docs,
                    line,
                    is_exported,
                    is_default,
                );
                return Ok(());
            }
            "namespace" | "module" | "global" => {
                let name = if self.text() == "{" {
                    String::new()
                } else {
                    self.tokens.get(self.at).ok_or(Unread)?.text.to_owned()
                };
                while !matches!(self.text(), "{" | ";" | "") {
                    self.at += 1;
                }
                self.skip_brackets();
                self.add(name, DeclKind::Other, docs, line, is_exported, is_default);
                return Ok(());
            }
            // `export default name;`
            _ if is_default => {
                self.out.exports.push(Export {
                    from: word,
                    name: "default".to_owned(),
                    file: None,
                });
                return Ok(());
            }
            _ => return Err(Unread),
        };
        let name = if self.is(Kind::Word) && self.text() != "extends" {
            self.word()?
        } else {
            String::new()
        };
        let object = self.object()?;
        self.add(name, kind(object), docs, line, is_exported, is_default);
        Ok(())
    }

    fn add(
        &mut self,
        name: String,
        kind: DeclKind,
        docs: String,
        line: u32,
        is_exported: bool,
        is_default: bool,
    ) {
        if is_exported {
            let outside = if is_default {
                "default".to_owned()
            } else {
                name.clone()
            };
            // A function with overloads is there several times.
            if !self.out.exports.iter().any(|it| it.name == outside) {
                self.out.exports.push(Export {
                    from: name.clone(),
                    name: outside,
                    file: None,
                });
            }
        }
        self.out.decls.push(Decl {
            name,
            kind,
            docs,
            line,
        });
    }

    /// `{ a, b as c } from "x"`, `* from "x"`, `* as a from "x"`, `a, { b } from "x"`
    fn names(&mut self, is_import: bool) -> Read<Vec<Export>> {
        let mut out = Vec::new();
        loop {
            if self.eat("*") {
                let name = if self.eat("as") {
                    self.word()?
                } else {
                    "*".to_owned()
                };
                out.push(Export {
                    from: "*".to_owned(),
                    name,
                    file: None,
                });
            } else if self.eat("{") {
                while !self.eat("}") {
                    if self.text() == "type" && !matches!(self.text_at(1), "," | "}" | "as") {
                        self.at += 1;
                    }
                    let from = self.word()?;
                    let name = if self.eat("as") {
                        self.word()?
                    } else {
                        from.clone()
                    };
                    out.push(Export {
                        from,
                        name,
                        file: None,
                    });
                    if !self.eat(",") && self.text() != "}" {
                        return Err(Unread);
                    }
                }
            } else if is_import {
                out.push(Export {
                    from: "default".to_owned(),
                    name: self.word()?,
                    file: None,
                });
            } else {
                return Err(Unread);
            }
            if !self.eat(",") {
                break;
            }
        }
        if self.eat("from") {
            if !self.is(Kind::Text) {
                return Err(Unread);
            }
            let file = unquoted(self.text());
            self.at += 1;
            // `with { type: "json" }`
            if self.eat("with") {
                self.skip_brackets();
            }
            for it in &mut out {
                it.file = Some(file.clone());
            }
        } else if is_import {
            return Err(Unread);
        }
        Ok(out)
    }

    /// `{ A = "a", B }`
    fn values(&mut self) -> Read<Vec<Option<String>>> {
        self.expect("{")?;
        let mut out = Vec::new();
        while !self.eat("}") {
            if self.at >= self.tokens.len() {
                return Err(Unread);
            }
            self.at += 1;
            let mut value = None;
            if self.eat("=") {
                value = self.is(Kind::Text).then(|| unquoted(self.text()));
                while !matches!(self.text(), "," | "}" | "") {
                    self.at += 1;
                }
            }
            out.push(value);
            self.eat(",");
        }
        Ok(out)
    }

    /// `<T> extends A, B implements C { … }`
    fn object(&mut self) -> Read<Object> {
        let generics = self.generics()?;
        let mut extends = Vec::new();
        if self.eat("extends") {
            loop {
                extends.push(self.ty()?);
                if !self.eat(",") {
                    break;
                }
            }
        }
        while self.text() != "{" {
            if self.at >= self.tokens.len() {
                return Err(Unread);
            }
            self.at += 1;
        }
        Ok(Object {
            generics,
            extends,
            members: self.members()?,
        })
    }

    fn generics(&mut self) -> Read<Vec<Generic>> {
        let mut out = Vec::new();
        if !self.eat("<") {
            return Ok(out);
        }
        while !self.eat(">") {
            while matches!(self.text(), "const" | "in" | "out")
                && self
                    .tokens
                    .get(self.at + 1)
                    .is_some_and(|t| t.kind == Kind::Word)
            {
                self.at += 1;
            }
            let name = self.word()?;
            let limit = if self.eat("extends") {
                Some(self.ty()?)
            } else {
                None
            };
            if self.eat("=") {
                self.ty()?;
            }
            out.push(Generic { name, limit });
            if !self.eat(",") && self.text() != ">" {
                return Err(Unread);
            }
        }
        Ok(out)
    }

    /// `<T>(a: A, b?: B): R`, where `arrow` is what stands before the result.
    fn sig(&mut self, arrow: &str) -> Read<Sig> {
        let generics = self.generics()?;
        self.expect("(")?;
        let mut params = Vec::new();
        while !self.eat(")") {
            let is_rest = self.eat("...");
            let name = if matches!(self.text(), "{" | "[") {
                self.skip_brackets();
                String::new()
            } else {
                self.word()?
            };
            let is_optional = self.eat("?");
            let ty = if self.eat(":") { self.ty()? } else { any() };
            // `this: T` is no parameter.
            if name != "this" {
                params.push(Param {
                    name,
                    ty,
                    is_optional,
                    is_rest,
                });
            }
            if !self.eat(",") && self.text() != ")" {
                return Err(Unread);
            }
        }
        let result = if self.eat(arrow) {
            self.result()?
        } else {
            name("void")
        };
        Ok(Sig {
            generics,
            params,
            result,
        })
    }

    /// A type, or `x is T` and `asserts x`.
    fn result(&mut self) -> Read<Ty> {
        if self.text() == "asserts"
            && self
                .tokens
                .get(self.at + 1)
                .is_some_and(|t| t.kind == Kind::Word)
        {
            self.at += 2;
            if self.eat("is") {
                self.ty()?;
            }
            return Ok(name("void"));
        }
        if self.is(Kind::Word) && self.text_at(1) == "is" && !self.tokens[self.at + 1].is_first {
            self.at += 2;
            self.ty()?;
            return Ok(name("boolean"));
        }
        self.ty()
    }

    /// `{ a: A; b?(): B }`
    fn members(&mut self) -> Read<Vec<Member>> {
        self.nested(|it| {
            it.expect("{")?;
            let mut out = Vec::new();
            while !it.eat("}") {
                if it.eat(";") || it.eat(",") {
                    continue;
                }
                if it.at >= it.tokens.len() {
                    return Err(Unread);
                }
                out.extend(it.member()?);
            }
            Ok(out)
        })
    }

    /// One member. `None` for a private one.
    fn member(&mut self) -> Read<Option<Member>> {
        let docs = self.tokens[self.at].docs.to_owned();
        let (mut is_static, mut is_private) = (false, false);
        // A word is a name if one of these follows, as in `readonly: boolean`.
        while !matches!(
            self.text_at(1),
            ":" | "?" | "(" | "<" | ";" | "," | "}" | "=" | ""
        ) {
            match self.text() {
                "static" => is_static = true,
                "private" | "protected" => is_private = true,
                "readonly" | "public" | "abstract" | "declare" | "override" | "accessor"
                | "async" | "-" | "+" => {}
                "get" | "set" => {
                    return self.accessor(docs, is_static, is_private);
                }
                _ => break,
            }
            self.at += 1;
        }
        let member = |name, kind, is_optional| Member {
            name,
            kind,
            is_optional,
            is_static,
            docs,
        };
        if self.text() == "[" {
            // `[key: string]: T`, `[K in T]: U` and `[Symbol.iterator](): T`
            self.skip_brackets();
            self.eat("-");
            self.eat("?");
            if matches!(self.text(), "(" | "<") {
                self.sig(":")?;
            } else if self.eat(":") {
                self.ty()?;
            }
            return Ok(Some(member(String::new(), MemberKind::Index, false)));
        }
        if matches!(self.text(), "(" | "<") {
            let sig = self.sig(":")?;
            return Ok(Some(member(String::new(), MemberKind::Call(sig), false)));
        }
        let token = self.tokens[self.at];
        let name = match token.kind {
            Kind::Word | Kind::Number => token.text.to_owned(),
            Kind::Text => unquoted(token.text),
            _ => return Err(Unread),
        };
        self.at += 1;
        let is_optional = self.eat("?");
        self.eat("!");
        let is_new = token.kind == Kind::Word && matches!(name.as_str(), "constructor" | "new");
        let member = if matches!(self.text(), "(" | "<") {
            let sig = self.sig(":")?;
            if is_new {
                member(String::new(), MemberKind::New(sig), false)
            } else {
                member(name, MemberKind::Method(sig), is_optional)
            }
        } else {
            let ty = if self.eat(":") { self.ty()? } else { any() };
            if self.eat("=") {
                self.ty()?;
            }
            member(name, MemberKind::Property(ty), is_optional)
        };
        let is_hidden = is_private || member.name.starts_with('#');
        Ok((!is_hidden).then_some(member))
    }

    /// `get a(): T` is a property. `set a(value: T)` belongs to one, or is alone, which nobody needs.
    fn accessor(
        &mut self,
        docs: String,
        is_static: bool,
        is_private: bool,
    ) -> Read<Option<Member>> {
        let is_get = self.eat("get");
        if !is_get {
            self.at += 1;
        }
        let name = if self.is(Kind::Text) {
            unquoted(self.text())
        } else {
            self.text().to_owned()
        };
        self.at += 1;
        let sig = self.sig(":")?;
        let kind = MemberKind::Property(sig.result);
        let member = Member {
            name,
            kind,
            is_optional: false,
            is_static,
            docs,
        };
        Ok((is_get && !is_private).then_some(member))
    }

    fn ty(&mut self) -> Read<Ty> {
        self.nested(|it| {
            let ty = it.union()?;
            // `T extends U ? A : B`
            if it.text() == "extends" && !it.tokens[it.at].is_first {
                it.at += 1;
                it.union()?;
                it.expect("?")?;
                it.ty()?;
                it.expect(":")?;
                it.ty()?;
                return Ok(Ty::Computed);
            }
            Ok(ty)
        })
    }

    fn union(&mut self) -> Read<Ty> {
        self.eat("|");
        let mut all = vec![self.intersection()?];
        while self.eat("|") {
            all.push(self.intersection()?);
        }
        Ok(if all.len() == 1 {
            all.remove(0)
        } else {
            Ty::Union(all)
        })
    }

    fn intersection(&mut self) -> Read<Ty> {
        self.eat("&");
        let mut all = vec![self.suffixed()?];
        while self.eat("&") {
            all.push(self.suffixed()?);
        }
        Ok(if all.len() == 1 {
            all.remove(0)
        } else {
            Ty::Intersection(all)
        })
    }

    /// `T[]` and `T["a"]`
    fn suffixed(&mut self) -> Read<Ty> {
        let mut ty = self.simple()?;
        // A line that begins with `[` is the next member.
        while self.text() == "[" && !self.tokens[self.at].is_first {
            self.at += 1;
            if self.eat("]") {
                ty = Ty::Array(Box::new(ty));
            } else {
                self.ty()?;
                self.expect("]")?;
                ty = Ty::Computed;
            }
        }
        Ok(ty)
    }

    fn simple(&mut self) -> Read<Ty> {
        let token = *self.tokens.get(self.at).ok_or(Unread)?;
        match (token.kind, token.text) {
            (Kind::Text, text) => {
                self.at += 1;
                Ok(Ty::Text(unquoted(text)))
            }
            (Kind::Template, _) => {
                self.at += 1;
                Ok(name("string"))
            }
            (Kind::Number, text) => {
                self.at += 1;
                Ok(Ty::Number(text.to_owned()))
            }
            (_, "-") => {
                self.at += 2;
                Ok(Ty::Number(format!(
                    "-{}",
                    self.tokens.get(self.at - 1).ok_or(Unread)?.text
                )))
            }
            (_, "{") => self.object_type(),
            (_, "[") => self.tuple(),
            (_, "<") => self.func(),
            (_, "(") => {
                if self.is_func() {
                    return self.func();
                }
                self.at += 1;
                let ty = self.ty()?;
                self.expect(")")?;
                Ok(ty)
            }
            (Kind::Word, "abstract" | "new") if matches!(self.text_at(1), "new" | "(" | "<") => {
                self.eat("abstract");
                self.eat("new");
                self.func()?;
                Ok(Ty::Computed)
            }
            (Kind::Word, "readonly") => {
                self.at += 1;
                self.suffixed()
            }
            (Kind::Word, "keyof" | "unique" | "infer")
                if self
                    .tokens
                    .get(self.at + 1)
                    .is_some_and(|t| t.kind == Kind::Word || t.text == "(") =>
            {
                self.at += 1;
                self.suffixed()?;
                // `infer T extends U`
                Ok(Ty::Computed)
            }
            (Kind::Word, "typeof" | "import") => {
                // `typeof import("x")`, `import("x").Y`
                self.eat("typeof");
                self.eat("import");
                if self.text() == "(" {
                    self.skip_brackets();
                    if !self.eat(".") {
                        return Ok(Ty::Computed);
                    }
                }
                self.path()?;
                Ok(Ty::Computed)
            }
            (Kind::Word, _) => self.path(),
            _ => Err(Unread),
        }
    }

    /// `A.B<C>`
    fn path(&mut self) -> Read<Ty> {
        let mut path = self.word()?;
        while self.text() == "." {
            self.at += 1;
            path = format!("{path}.{}", self.word()?);
        }
        let mut args = Vec::new();
        if self.text() == "<" && !self.tokens[self.at].is_first {
            self.at += 1;
            while !self.eat(">") {
                args.push(self.ty()?);
                if !self.eat(",") && self.text() != ">" {
                    return Err(Unread);
                }
            }
        }
        Ok(Ty::Name(path, args))
    }

    /// `{ a: A }`, or `{ [K in T]: U }`, which is computed.
    fn object_type(&mut self) -> Read<Ty> {
        let mut at = 1;
        while matches!(self.text_at(at), "readonly" | "-" | "+") {
            at += 1;
        }
        let is_mapped = self.text_at(at) == "[" && self.text_at(at + 2) == "in";
        if is_mapped {
            self.skip_brackets();
            return Ok(Ty::Computed);
        }
        Ok(Ty::Object(self.members()?))
    }

    /// `[A, b?: B, ...C[]]`
    fn tuple(&mut self) -> Read<Ty> {
        self.expect("[")?;
        let (mut all, mut is_plain) = (Vec::new(), true);
        while !self.eat("]") {
            is_plain &= !self.eat("...");
            if self.is(Kind::Word)
                && (self.text_at(1) == ":" || self.text_at(1) == "?" && self.text_at(2) == ":")
            {
                self.at += 1;
                is_plain &= !self.eat("?");
                self.at += 1;
            }
            all.push(self.ty()?);
            is_plain &= !self.eat("?");
            if !self.eat(",") && self.text() != "]" {
                return Err(Unread);
            }
        }
        Ok(if is_plain {
            Ty::Tuple(all)
        } else {
            Ty::Computed
        })
    }

    fn func(&mut self) -> Read<Ty> {
        Ok(Ty::Func(Box::new(self.sig("=>")?)))
    }

    /// Whether the `(` here begins the parameters of a function: `=>` stands behind its `)`.
    fn is_func(&self) -> bool {
        // Most are clear without looking for the end.
        match (self.text_at(1), self.text_at(2)) {
            (")" | "...", _) => return true,
            (_, ":" | "," | "?")
                if self
                    .tokens
                    .get(self.at + 1)
                    .is_some_and(|t| t.kind == Kind::Word) =>
            {
                return true;
            }
            _ => {}
        }
        let mut depth = 0u32;
        for (i, token) in self.tokens[self.at..].iter().enumerate().take(10_000) {
            match token.text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 {
                return self.text_at(i + 1) == "=>";
            }
        }
        false
    }
}

fn name(name: &str) -> Ty {
    Ty::Name(name.to_owned(), Vec::new())
}

fn any() -> Ty {
    name("any")
}

/// A text without its quotes and escapes.
fn unquoted(text: &str) -> String {
    let mut chars = text.get(1..text.len().max(2) - 1).unwrap_or("").chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(c) => c,
                None => break,
            },
            c => c,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(ty: &Ty) -> String {
        let all = |all: &[Ty], sign: &str| all.iter().map(say).collect::<Vec<_>>().join(sign);
        match ty {
            Ty::Name(name, args) if args.is_empty() => name.clone(),
            Ty::Name(name, args) => format!("{name}<{}>", all(args, ", ")),
            Ty::Text(text) => format!("{text:?}"),
            Ty::Number(text) => text.clone(),
            Ty::Array(of) => format!("[{}]", say(of)),
            Ty::Tuple(parts) => format!("tuple({})", all(parts, ", ")),
            Ty::Union(parts) => format!("({})", all(parts, " | ")),
            Ty::Intersection(parts) => format!("({})", all(parts, " & ")),
            Ty::Object(it) => members(it),
            Ty::Func(sig) => say_sig(sig),
            Ty::Computed => "?".into(),
        }
    }

    fn say_sig(sig: &Sig) -> String {
        let params = sig.params.iter().map(|p| {
            format!(
                "{}{}{}: {}",
                if p.is_rest { "..." } else { "" },
                p.name,
                if p.is_optional { "?" } else { "" },
                say(&p.ty)
            )
        });
        format!(
            "{}({}) -> {}",
            generics(&sig.generics),
            params.collect::<Vec<_>>().join(", "),
            say(&sig.result)
        )
    }

    fn generics(all: &[Generic]) -> String {
        let all: Vec<String> = all
            .iter()
            .map(|it| {
                format!(
                    "{}{}",
                    it.name,
                    it.limit
                        .as_ref()
                        .map_or(String::new(), |ty| format!(": {}", say(ty)))
                )
            })
            .collect();
        if all.is_empty() {
            String::new()
        } else {
            format!("<{}>", all.join(", "))
        }
    }

    fn members(all: &[Member]) -> String {
        let all = all.iter().map(|it| {
            let start = format!(
                "{}{}{}",
                if it.is_static { "static " } else { "" },
                it.name,
                if it.is_optional { "?" } else { "" }
            );
            match &it.kind {
                MemberKind::Property(ty) => format!("{start}: {}", say(ty)),
                MemberKind::Method(sig) => format!("{start}{}", say_sig(sig)),
                MemberKind::New(sig) => format!("new{}", say_sig(sig)),
                MemberKind::Call(sig) => format!("call{}", say_sig(sig)),
                MemberKind::Index => "index".into(),
            }
        });
        format!("{{{}}}", all.collect::<Vec<_>>().join("; "))
    }

    fn shown(text: &str) -> String {
        let file = parse(text);
        let mut out: Vec<String> = (file.decls.iter())
            .map(|it| match &it.kind {
                DeclKind::Func(sig) => format!("func {}{}", it.name, say_sig(sig)),
                DeclKind::Const(ty) => format!("const {}: {}", it.name, say(ty)),
                DeclKind::Alias(all, ty) => {
                    format!("type {}{} = {}", it.name, generics(all), say(ty))
                }
                DeclKind::Interface(of) => format!(
                    "interface {}{} [{}] {}",
                    it.name,
                    generics(&of.generics),
                    of.extends.iter().map(say).collect::<Vec<_>>().join(", "),
                    members(&of.members)
                ),
                DeclKind::Class(of) => format!(
                    "class {} [{}] {}",
                    it.name,
                    of.extends.iter().map(say).collect::<Vec<_>>().join(", "),
                    members(&of.members)
                ),
                DeclKind::Enum(values) => format!("enum {} {values:?}", it.name),
                DeclKind::Other => format!("other {}", it.name),
            })
            .collect();
        let names = |all: &[Export]| {
            all.iter()
                .map(|it| {
                    format!(
                        "{} as {}{}",
                        it.from,
                        it.name,
                        it.file
                            .as_ref()
                            .map_or(String::new(), |file| format!(" of {file}"))
                    )
                })
                .collect::<Vec<_>>()
        };
        if !file.exports.is_empty() {
            out.push(format!("exports {}", names(&file.exports).join(", ")));
        }
        if !file.imports.is_empty() {
            out.push(format!("imports {}", names(&file.imports).join(", ")));
        }
        out.extend(file.unread.iter().map(|line| format!("unread {line}")));
        out.join("\n")
    }

    #[test]
    fn declarations() {
        for (text, wanted) in [
            (
                "export declare function f(a: string, b?: number, ...c: A[]): void;",
                "func f(a: string, b?: number, ...c: [A]) -> void\nexports f as f",
            ),
            (
                "export default function (a: string): string",
                "func (a: string) -> string\nexports  as default",
            ),
            (
                "export function f(a: string): string\nexport function f(a: number): string",
                "func f(a: string) -> string\nfunc f(a: number) -> string\nexports f as f",
            ),
            (
                "declare const a: number, b: string;\nexport { a, b as c, type D };\nexport default a;",
                "const a: number\nconst b: string\nexports a as a, b as c, D as D, a as default",
            ),
            (
                "export * from './x';\nexport * as y from \"y\"\nexport type { Z } from './z.js'",
                "exports * as * of ./x, * as y of y, Z as Z of ./z.js",
            ),
            (
                "import a, { type B, c as d } from 'x';\nimport type { E } from 'e'\nimport * as f from 'f'; import 'g';",
                "imports default as a of x, B as B of x, c as d of x, E as E of e, * as f of f",
            ),
            (
                "type A = | 'a' | \"b\\n\" | -1 | true;",
                "type A = (\"a\" | \"b\\n\" | -1 | true)",
            ),
            (
                "type F<T extends object = {}, U = T[]> = (a: T, [b, c]: U, { d }?: X) => (U | null)[]",
                "type F<T: object, U> = (a: T, : U, ?: X) -> [(U | null)]",
            ),
            (
                "type P = (A | B)[] & (() => void); type Q = new () => A; type R = abstract new (a: B) => A",
                "type P = ([(A | B)] & () -> void)\ntype Q = ?\ntype R = ?",
            ),
            (
                "type T = [a: number, b: string] | [number?] | [...A[]] | readonly string[]",
                "type T = (tuple(number, string) | ? | ? | [string])",
            ),
            (
                "type C = A extends (infer U)[] ? U : never; type K = keyof A; type I = A['b'][]; type M = { readonly [K in keyof T]?: T[K] }; type O = typeof import('x'); type S = `a${string}`",
                "type C = ?\ntype K = ?\ntype I = [?]\ntype M = ?\ntype O = ?\ntype S = string",
            ),
            (
                "interface A<T> extends B, C.D<T> { a: string, readonly b?: T\n c(x: this): this; [key: string]: any; new (a: A): B; (b: B): C; 'd-e': F; get: G; readonly: H }",
                "interface A<T> [B, C.D<T>] {a: string; b?: T; c(x: this) -> this; index; new(a: A) -> B; call(b: B) -> C; d-e: F; get: G; readonly: H}",
            ),
            (
                "export declare abstract class A<T> extends B<T> implements C { static x: number; private y; #z; protected w(): void; constructor(a: string); get v(): T; set v(value: T); async(): void; static get(): A; [Symbol.iterator](): X }",
                "class A [B<T>] {static x: number; new(a: string) -> void; v: T; async() -> void; static get() -> A; index}\nexports A as A",
            ),
            (
                "export enum E { A = 'a', B = 1 << 2, C }\ndeclare const enum F { X }",
                "enum E [Some(\"a\"), None, None]\nenum F [None]\nexports E as E",
            ),
            (
                "export declare namespace N { const a: number }\ndeclare module 'x' { }\ndeclare global { interface W {} }",
                "other N\nother 'x'\nother \nexports N as N",
            ),
            (
                "function is(a: any): a is string; function as(a: any): asserts a is B; function t(this: X, a: Y): asserts a",
                "func is(a: any) -> boolean\nfunc as(a: any) -> void\nfunc t(a: Y) -> void",
            ),
            (
                "declare const VERSION = \"1.0\"; const n = -3",
                "const VERSION: \"1.0\"\nconst n: 3",
            ),
            // Something unknown doesn't take others with it.
            (
                "const a: A\nfoo bar { x; }\nexport = a;\nconst b: B",
                "const a: A\nconst b: B\nunread 2\nunread 3",
            ),
            ("}}}\nfunction f(): void", "func f() -> void\nunread 1"),
            ("function f(", "unread 1"),
        ] {
            assert_eq!(shown(text), wanted, "{text}");
        }
    }

    #[test]
    fn deep_and_broken() {
        for text in [
            "type A = ".to_owned() + &"(".repeat(100_000),
            "type A = ".to_owned() + &"{a:".repeat(100_000),
            "[".repeat(100_000),
            "type A = A".to_owned() + &"<A".repeat(100_000),
            "interface A {".repeat(10_000),
            "\"".into(),
            "get".into(),
            "interface A { get".into(),
            "interface A { set".into(),
            "enum A {".into(),
            "type A = -".into(),
        ] {
            _ = shown(&text);
        }
    }
}
