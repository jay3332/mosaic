//! What a module declares, in the words of the source: the base of `outline` and `docs`.
//!
//! This is taken from syntax trees, so it is there for programs with mistakes, too.

#[cfg(test)]
mod tests;

use mosaic_base::json::Json;
use mosaic_base::{FileId, SourceMap, Span, obj};
use mosaic_syntax::ast::{
    self, AppRoute, Const, Expr, Extern, ExternItem, Func, Generic, Ident, ItemKind, Member,
    MemberKind, Module, Param, ThemeEntry, TypeMember,
};

/// Values longer than this are left out of signatures.
const LONGEST_VALUE: usize = 40;

/// What a [`Declaration`] is. The names are the keywords of the language.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Kind {
    /// `app`
    App,
    /// `component`, `layout`, `draw` and `platform` are all used like components.
    Component,
    /// `template`
    Template,
    /// `gesture`
    Gesture,
    /// `service`
    Service,
    /// `context`
    Context,
    /// `theme`
    Theme,
    /// `func`, `kernel`
    Func,
    /// `struct`
    Struct,
    /// `enum`
    Enum,
    /// `type`
    Type,
    /// `trait`
    Trait,
    /// `extend`
    Extend,
    /// `const`
    Const,
}

impl Kind {
    /// The keyword.
    pub const fn name(self) -> &'static str {
        match self {
            Self::App => "app",
            Self::Component => "component",
            Self::Template => "template",
            Self::Gesture => "gesture",
            Self::Service => "service",
            Self::Context => "context",
            Self::Theme => "theme",
            Self::Func => "func",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Type => "type",
            Self::Trait => "trait",
            Self::Extend => "extend",
            Self::Const => "const",
        }
    }
}

/// What a [`Part`] is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum PartKind {
    /// A property of a component, or a parameter of a template or function.
    Property,
    /// An event.
    Event,
    /// A field of a struct.
    Field,
    /// A case of an enum.
    Case,
    /// State of a service.
    State,
    /// A computed value.
    Computed,
    /// A type that belongs to a trait, or what a type gives for one.
    Type,
    /// A constant in a type.
    Const,
    /// A function.
    Func,
    /// A token of a theme, a setting of an app, or something else with a name and a value.
    Token,
}

impl PartKind {
    /// The name for programs.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Property => "property",
            Self::Event => "event",
            Self::Field => "field",
            Self::Case => "case",
            Self::State => "state",
            Self::Computed => "computed",
            Self::Type => "type",
            Self::Const => "const",
            Self::Func => "func",
            Self::Token => "token",
        }
    }
}

/// Something with a name at the top level of a module.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Declaration {
    /// What it is.
    pub kind: Kind,
    /// Its name. For `extend` that of the type.
    pub name: String,
    /// `component Select<T: Equatable>`: the declaration without its parts, and without `export`.
    pub head: String,
    /// Whether other modules can use it.
    pub exported: bool,
    /// `///` lines before it.
    pub docs: String,
    /// The file that it is in.
    pub file: FileId,
    /// Where its name is.
    pub span: Span,
    /// The whole declaration.
    pub whole: Span,
    /// What it has, in the order of the source.
    pub parts: Vec<Part>,
    /// The component that a template is for, the service that another one stands in for, or the trait of an `extend`.
    pub of: Option<String>,
}

/// A part of a [`Declaration`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// What it is.
    pub kind: PartKind,
    /// Its name. For tokens with their group: `color.accent`.
    pub name: String,
    /// `busy: bool = false`, `on click()`, `func sorted() -> List<T>`: how it is declared or used.
    pub text: String,
    /// `///` lines before it.
    pub docs: String,
    /// Where its name is.
    pub span: Span,
    /// The value that it has or starts with.
    pub value: Option<Span>,
    /// Only its module knows it. The text says so, too.
    pub is_private: bool,
}

/// Everything that a module declares, except for imports and tests.
pub fn declarations(sources: &SourceMap, file: FileId, module: &Module) -> Vec<Declaration> {
    let source = Source(&sources.file(file).text);
    let mut all = Vec::new();
    for item in &module.items {
        if let ItemKind::Extern(block) = &item.kind {
            for mut found in source.foreign(block) {
                found.exported = item.exported;
                found.file = file;
                all.push(found);
            }
        } else if let Some(mut found) = source.item(&item.kind) {
            found.exported = item.exported;
            found.docs = item.docs.clone().unwrap_or_default();
            found.file = file;
            found.whole = item.span;
            all.push(found);
        }
    }
    all
}

/// The first sentence of a documentation text, on one line.
pub fn first_sentence(docs: &str) -> String {
    let paragraph = docs.split("\n\n").next().unwrap_or_default();
    let text = paragraph.split_whitespace().collect::<Vec<_>>().join(" ");
    // A period ends a sentence if a capital letter or code follows, which `e.g. this` and `2.0` don't have.
    let end = text.match_indices(". ").find(|(at, _)| {
        let next = text[at + 2..].chars().next();
        next.is_some_and(|c| c.is_uppercase() || c == '`')
    });
    match end {
        Some((at, _)) => text[..=at].to_owned(),
        None => text,
    }
}

impl Declaration {
    fn new(kind: Kind, name: Ident) -> Self {
        Self {
            kind,
            name: name.name.to_string(),
            head: format!("{} {}", kind.name(), name.name),
            exported: false,
            docs: String::new(),
            file: FileId::default(),
            span: name.span,
            whole: name.span,
            parts: Vec::new(),
            of: None,
        }
    }

    /// The parts of these kinds.
    pub fn parts_of<'a>(&'a self, kinds: &'a [PartKind]) -> impl Iterator<Item = &'a Part> {
        self.parts.iter().filter(|part| kinds.contains(&part.kind))
    }

    /// The form for programs.
    pub fn json(&self, sources: &SourceMap) -> Json {
        let file = sources.file(self.file);
        let mut answer = obj! {
            "kind" => self.kind.name(),
            "name" => self.name.as_str(),
            "signature" => self.head.as_str(),
            "exported" => self.exported,
            "file" => file.path.as_str(),
            "line" => crate::position::line_col(file, self.span.start).line,
        };
        if let Json::Obj(fields) = &mut answer {
            if !self.docs.is_empty() {
                fields.push(("docs".into(), self.docs.as_str().into()));
            }
            if !self.parts.is_empty() {
                let parts = self.parts.iter().map(Part::json);
                fields.push(("parts".into(), Json::Arr(parts.collect())));
            }
        }
        answer
    }
}

impl Part {
    /// The form for programs.
    pub fn json(&self) -> Json {
        let mut answer = obj! {
            "kind" => self.kind.name(),
            "name" => self.name.as_str(),
            "signature" => self.text.as_str(),
        };
        if let Json::Obj(fields) = &mut answer
            && !self.docs.is_empty()
        {
            fields.push(("docs".into(), self.docs.as_str().into()));
        }
        answer
    }
}

/// The text of a file, to quote from.
struct Source<'a>(&'a str);

impl Source<'_> {
    /// What is written at a place, on one line.
    fn text(&self, span: Span) -> String {
        let text = self.0.get(span.start as usize..span.end as usize);
        let words: Vec<_> = text.unwrap_or_default().split_whitespace().collect();
        words.join(" ")
    }

    /// The same for a value, which is only shown if it is short.
    fn value(&self, span: Span) -> String {
        let text = self.text(span);
        if text.chars().count() > LONGEST_VALUE {
            "…".into()
        } else {
            text
        }
    }

    fn item(&self, kind: &ItemKind) -> Option<Declaration> {
        let mut found;
        match kind {
            // The checker knows about modules, and tests declare nothing.
            ItemKind::Import(_) | ItemKind::Test(_) | ItemKind::Explore(_) => return None,
            ItemKind::Extern(_) => return None,
            ItemKind::Const(c) => {
                found = Declaration::new(Kind::Const, c.name);
                found.head = format!("const {}", self.constant(c));
            }
            ItemKind::Func(f) => {
                found = Declaration::new(Kind::Func, f.name);
                found.head = self.func(f);
            }
            ItemKind::Kernel(k) => {
                found = Declaration::new(Kind::Func, k.name);
                let ret = self.text(k.ret.span);
                found.head = format!("kernel {}{} -> {ret}", k.name.name, self.params(&k.params));
            }
            ItemKind::Struct(s) => {
                found = Declaration::new(Kind::Struct, s.name);
                found.head.push_str(&self.generics(&s.generics));
                found.parts = s.fields.iter().map(|field| self.field(field)).collect();
                found.parts.extend(self.members(&s.members));
            }
            ItemKind::Enum(e) => {
                found = Declaration::new(Kind::Enum, e.name);
                found.head.push_str(&self.generics(&e.generics));
                if let Some(ty) = &e.number_type {
                    found.head.push_str(&format!(": {}", self.text(ty.span)));
                }
                found.parts = e.cases.iter().map(|case| self.case(case)).collect();
                found.parts.extend(self.members(&e.members));
            }
            ItemKind::Alias(a) => {
                found = Declaration::new(Kind::Type, a.name);
                found.head.push_str(&self.generics(&a.generics));
                if let Some(ty) = &a.ty {
                    found.head.push_str(&format!(" = {}", self.text(ty.span)));
                }
                if let Some(condition) = &a.condition {
                    let condition = self.text(condition.span);
                    found.head.push_str(&format!(" where {condition}"));
                }
            }
            ItemKind::IntrinsicType(name, generics) => {
                found = Declaration::new(Kind::Type, *name);
                found.head.push_str(&self.generics(generics));
            }
            ItemKind::Trait(t) => {
                found = Declaration::new(Kind::Trait, t.name);
                found.head.push_str(&self.generics(&t.generics));
                if !t.above.is_empty() {
                    let above: Vec<String> = t.above.iter().map(|ty| self.text(ty.span)).collect();
                    found.head.push_str(&format!(": {}", above.join(" + ")));
                }
                found.parts = t.members.iter().map(|m| self.trait_part(m)).collect();
            }
            ItemKind::Extend(e) => {
                let ty = self.text(e.ty.span);
                let name = match &e.ty.kind {
                    ast::TypeKind::Named(path, _) => *path.parts.last()?,
                    _ => Ident {
                        name: mosaic_base::Symbol::new(&ty),
                        span: e.ty.span,
                    },
                };
                found = Declaration::new(Kind::Extend, name);
                found.head = format!("extend{} {ty}", self.generics(&e.generics));
                if let Some(implements) = &e.implements {
                    let implements = self.text(implements.span);
                    found.head.push_str(&format!(": {implements}"));
                    found.of = Some(implements);
                }
                found.parts = self.members(&e.members).collect();
            }
            ItemKind::Component(c) => {
                found = Declaration::new(Kind::Component, c.name);
                found.head.push_str(&self.generics(&c.generics));
                let interface =
                    |part: &Part| matches!(part.kind, PartKind::Property | PartKind::Event);
                found.parts = self
                    .component_members(&c.members)
                    .filter(interface)
                    .collect();
            }
            ItemKind::Platform(p) => {
                found = Declaration::new(Kind::Component, p.name);
                found.head = format!("platform {}", p.name.name);
                found.parts = self.component_members(&p.members).collect();
            }
            ItemKind::Layout(p) | ItemKind::Draw(p) => {
                found = Declaration::new(Kind::Component, p.name);
                let word = if matches!(kind, ItemKind::Layout(_)) {
                    "layout"
                } else {
                    "draw"
                };
                found.head = format!("{word} {}", p.name.name);
                found.parts = p
                    .params
                    .iter()
                    .map(|param| self.property(param, None))
                    .collect();
            }
            ItemKind::Gesture(g) => {
                found = Declaration::new(Kind::Gesture, g.name);
                found.parts = g
                    .params
                    .iter()
                    .map(|param| self.property(param, None))
                    .collect();
                let members = self.component_members(&g.members);
                found
                    .parts
                    .extend(members.filter(|part| part.kind == PartKind::Event));
            }
            ItemKind::Template(t) => {
                found = Declaration::new(Kind::Template, t.name);
                if !t.params.is_empty() {
                    found.head.push_str(&self.params(&t.params));
                }
                let target = self.text(t.target.span);
                found.head.push_str(&format!(" for {target}"));
                found.of = Some(target);
            }
            ItemKind::Theme(t) => {
                found = Declaration::new(Kind::Theme, t.name);
                if let Some(base) = &t.base {
                    let base = path(base);
                    found.head.push_str(&format!(": {base}"));
                    found.of = Some(base);
                }
                self.tokens("", &t.entries, &mut found.parts);
            }
            ItemKind::Context(c) => {
                found = Declaration::new(Kind::Context, c.name);
                let ty = self.text(c.ty.span);
                found.head.push_str(&format!(": {ty}"));
                if let Some(default) = &c.default {
                    let default = self.value(default.span);
                    found.head.push_str(&format!(" = {default}"));
                }
            }
            ItemKind::Service(s) => {
                found = Declaration::new(Kind::Service, s.name);
                if let Some(implements) = &s.implements {
                    let implements = path(implements);
                    found.head.push_str(&format!(" for {implements}"));
                    found.of = Some(implements);
                }
                found.parts = self.component_members(&s.members).collect();
            }
            ItemKind::App(a) => {
                found = Declaration::new(Kind::App, a.name);
                self.app(a, &mut found.parts);
            }
        }
        Some(found)
    }

    fn app(&self, app: &ast::App, parts: &mut Vec<Part>) {
        let mut add = |name: String, text: String, span| {
            parts.push(Part {
                kind: PartKind::Token,
                name,
                text,
                docs: String::new(),
                span,
                value: None,
                is_private: false,
            });
        };
        for (name, value) in &app.settings {
            let text = format!("{} = {}", name.name, self.value(value.span));
            add(name.name.to_string(), text, name.span);
        }
        if let Some(first) = app.targets.first() {
            let targets: Vec<_> = app.targets.iter().map(|t| t.name.to_string()).collect();
            add(
                "targets".into(),
                format!("targets {{ {} }}", targets.join(", ")),
                first.span,
            );
        }
        self.routes(&app.routes, "", &mut add);
        for (name, value) in &app.provides {
            let text = format!("provide {} = {}", path(name), self.value(value.span));
            add(path(name), text, value.span);
        }
        for window in &app.windows {
            let name = window.name.name.to_string();
            add(name.clone(), format!("window {name}"), window.name.span);
        }
        for handler in &app.handlers {
            let event = handler.event.name;
            add(event.to_string(), format!("on {event}"), handler.event.span);
        }
    }

    /// Adds routes. `around` are the loops around them, as in ` for post in posts`.
    fn routes(
        &self,
        routes: &[AppRoute],
        around: &str,
        add: &mut impl FnMut(String, String, Span),
    ) {
        for route in routes {
            match route {
                AppRoute::One(route) => {
                    let span = route.pattern.span;
                    let name = match route.address() {
                        Some(address) => address.to_owned(),
                        None => self.text(span).trim_matches('"').to_owned(),
                    };
                    let shows = self.value(route.shows.span);
                    add(
                        name.clone(),
                        format!("route \"{name}\" => {shows}{around}"),
                        span,
                    );
                }
                AppRoute::Each(each) => {
                    let names = self.text(each.pattern.span);
                    let list = self.value(each.list.span);
                    self.routes(
                        &each.routes,
                        &format!("{around} for {names} in {list}"),
                        add,
                    );
                }
            }
        }
    }

    fn foreign(&self, block: &Extern) -> Vec<Declaration> {
        let items = block.items.iter().map(|item| {
            let mut found;
            let docs;
            match item {
                ExternItem::Type { docs: d, name, .. } => {
                    found = Declaration::new(Kind::Type, *name);
                    docs = d;
                }
                ExternItem::Struct(d, s) => {
                    found = Declaration::new(Kind::Struct, s.name);
                    found.parts = s.fields.iter().map(|field| self.field(field)).collect();
                    docs = d;
                }
                ExternItem::Enum(d, e) => {
                    found = Declaration::new(Kind::Enum, e.name);
                    found.parts = e.cases.iter().map(|case| self.case(case)).collect();
                    docs = d;
                }
                ExternItem::Const(d, name, ty) => {
                    found = Declaration::new(Kind::Const, *name);
                    found.head.push_str(&format!(": {}", self.text(ty.span)));
                    docs = d;
                }
                ExternItem::Func(f, _) => {
                    found = Declaration::new(Kind::Func, f.name);
                    found.head = self.func(f);
                    docs = &f.docs;
                }
            }
            found.docs = docs.clone().unwrap_or_default();
            found
        });
        items.collect()
    }

    fn field(&self, field: &ast::Field) -> Part {
        let mut text = format!("{}: {}", field.name.name, self.text(field.ty.span));
        if let Some(default) = &field.default {
            text.push_str(&format!(" = {}", self.value(default.span)));
        }
        part(PartKind::Field, field.name, text, &field.docs)
            .with_value(field.default.as_ref())
            .private(field.is_private)
    }

    fn case(&self, case: &ast::Case) -> Part {
        let mut text = case.name.name.to_string();
        if !case.payload.is_empty() {
            let payload = case.payload.iter().map(|part| {
                let mut text = match part.name {
                    Some(name) => format!("{}: {}", name.name, self.text(part.ty.span)),
                    None => self.text(part.ty.span),
                };
                if let Some(default) = &part.default {
                    text.push_str(&format!(" = {}", self.value(default.span)));
                }
                text
            });
            text.push_str(&format!("({})", payload.collect::<Vec<_>>().join(", ")));
        }
        if let Some(number) = &case.number {
            text.push_str(&format!(" = {}", self.text(number.span)));
        }
        part(PartKind::Case, case.name, text, &case.docs)
    }

    fn trait_part(&self, member: &ast::TraitMember) -> Part {
        match member {
            ast::TraitMember::Type(of) => {
                let mut text = format!("type {}", of.name.name);
                if !of.bounds.is_empty() {
                    let bounds: Vec<String> = of.bounds.iter().map(|b| self.text(b.span)).collect();
                    text.push_str(&format!(": {}", bounds.join(" + ")));
                }
                if let Some(ty) = &of.default {
                    text.push_str(&format!(" = {}", self.text(ty.span)));
                }
                part(PartKind::Type, of.name, text, &of.docs)
            }
            ast::TraitMember::Const(of) => {
                let mut text = format!("const {}: {}", of.name.name, self.text(of.ty.span));
                if let Some(value) = &of.value {
                    text.push_str(&format!(" = {}", self.value(value.span)));
                }
                part(PartKind::Const, of.name, text, &of.docs).with_value(of.value.as_ref())
            }
            ast::TraitMember::Func(f) => self.func_part(f),
        }
    }

    fn members<'a>(&'a self, members: &'a [TypeMember]) -> impl Iterator<Item = Part> + 'a {
        members.iter().map(|member| {
            let part = match member {
                TypeMember::Const { docs, decl: c, .. } => {
                    let text = format!("const {}", self.constant(c));
                    part(PartKind::Const, c.name, text, docs).with_value(Some(&c.value))
                }
                TypeMember::Computed {
                    docs,
                    name,
                    ty,
                    value,
                    ..
                } => {
                    let text = format!("computed {}: {}", name.name, self.text(ty.span));
                    part(PartKind::Computed, *name, text, docs).with_value(value.as_ref())
                }
                TypeMember::Func(f) => self.func_part(f),
                TypeMember::Type { docs, name, ty } => {
                    let text = format!("type {} = {}", name.name, self.text(ty.span));
                    part(PartKind::Type, *name, text, docs)
                }
            };
            part.private(member.is_private())
        })
    }

    /// What users of a component or service see.
    fn component_members<'a>(&'a self, members: &'a [Member]) -> impl Iterator<Item = Part> + 'a {
        members.iter().filter_map(|member| {
            let docs = &member.docs;
            let part = match &member.kind {
                MemberKind::Property(param) => self.property(param, docs.clone()),
                MemberKind::Event {
                    name,
                    optional,
                    params,
                } => {
                    let mark = if *optional { "?" } else { "" };
                    let text = format!("on {}{mark}{}", name.name, self.params(params));
                    part(PartKind::Event, *name, text, docs)
                }
                MemberKind::State(c) => {
                    let text = format!("state {}", self.constant(c));
                    part(PartKind::State, c.name, text, docs).with_value(Some(&c.value))
                }
                MemberKind::Computed { is_async, decl } => {
                    let word = if *is_async {
                        "async computed"
                    } else {
                        "computed"
                    };
                    let mut text = format!("{word} {}", decl.name.name);
                    if let Some(ty) = &decl.ty {
                        text.push_str(&format!(": {}", self.text(ty.span)));
                    }
                    part(PartKind::Computed, decl.name, text, docs).with_value(Some(&decl.value))
                }
                MemberKind::Open {
                    is_computed,
                    name,
                    ty,
                } => {
                    let (kind, word) = match is_computed {
                        true => (PartKind::Computed, "computed"),
                        false => (PartKind::State, "state"),
                    };
                    let text = format!("{word} {}: {}", name.name, self.text(ty.span));
                    part(kind, *name, text, docs)
                }
                MemberKind::Func(f) => {
                    let mut part = self.func_part(f);
                    if part.docs.is_empty() {
                        part.docs = docs.clone().unwrap_or_default();
                    }
                    part
                }
                _ => return None,
            };
            Some(part.private(member.is_private))
        })
    }

    fn property(&self, param: &Param, docs: Option<String>) -> Part {
        part(PartKind::Property, param.name, self.param(param), &docs)
            .with_value(param.default.as_ref())
    }

    fn func_part(&self, f: &Func) -> Part {
        part(PartKind::Func, f.name, self.func(f), &f.docs)
    }

    fn tokens(&self, group: &str, entries: &[ThemeEntry], parts: &mut Vec<Part>) {
        for entry in entries {
            match entry {
                ThemeEntry::Group(name, entries) => {
                    self.tokens(&format!("{group}{}.", name.name), entries, parts);
                }
                ThemeEntry::Token(token) => {
                    let mut text = format!("{group}{}", token.name.name);
                    if let Some(ty) = &token.ty {
                        text.push_str(&format!(": {}", self.text(ty.span)));
                    }
                    text.push_str(&format!(" = {}", self.value(token.value.span)));
                    let mut part = part(PartKind::Token, token.name, text, &token.docs)
                        .with_value(Some(&token.value));
                    part.name = format!("{group}{}", token.name.name);
                    parts.push(part);
                }
                ThemeEntry::Use(using, target) => {
                    let name = path(&using.name);
                    let text = format!("use {name} for {}", self.text(target.span));
                    parts.push(Part {
                        kind: PartKind::Token,
                        name,
                        text,
                        docs: String::new(),
                        span: target.span,
                        value: None,
                        is_private: false,
                    });
                }
                // Nobody else can call them.
                ThemeEntry::Func(_) => {}
            }
        }
    }

    /// `name: T = value`
    fn constant(&self, c: &Const) -> String {
        let ty = match &c.ty {
            Some(ty) => format!(": {}", self.text(ty.span)),
            None => String::new(),
        };
        format!("{}{ty} = {}", c.name.name, self.value(c.value.span))
    }

    fn func(&self, f: &Func) -> String {
        let mut out = String::new();
        for (is_there, word) in [
            (f.is_async, "async "),
            (f.is_static, "static "),
            (f.is_const, "const "),
            (f.is_mutating, "mutating "),
        ] {
            if is_there {
                out.push_str(word);
            }
        }
        out.push_str(&format!("func {}", f.name.name));
        out.push_str(&self.generics(&f.generics));
        out.push_str(&self.params(&f.params));
        if let Some(ret) = &f.ret {
            out.push_str(&format!(" -> {}", self.text(ret.span)));
        }
        if !f.needs.is_empty() {
            let needs: Vec<_> = f.needs.iter().map(|need| need.name.to_string()).collect();
            out.push_str(&format!(" needs {{ {} }}", needs.join(", ")));
        }
        out
    }

    fn generics(&self, generics: &[Generic]) -> String {
        if generics.is_empty() {
            return String::new();
        }
        let generics = generics.iter().map(|generic| {
            let bounds: Vec<_> = generic.bounds.iter().map(|b| self.text(b.span)).collect();
            let mut text = generic.name.name.to_string();
            if !bounds.is_empty() {
                text.push_str(&format!(": {}", bounds.join(" + ")));
            }
            if let Some(default) = &generic.default {
                text.push_str(&format!(" = {}", self.text(default.span)));
            }
            text
        });
        format!("<{}>", generics.collect::<Vec<_>>().join(", "))
    }

    fn params(&self, params: &[Param]) -> String {
        let params: Vec<_> = params.iter().map(|param| self.param(param)).collect();
        format!("({})", params.join(", "))
    }

    fn param(&self, param: &Param) -> String {
        let mut out = match (param.is_out, param.is_kept) {
            (true, _) => "out ",
            (_, true) => "keep ",
            _ => "",
        }
        .to_owned();
        out.push_str(&param.name.name.to_string());
        if let Some(ty) = &param.ty {
            out.push_str(&format!(": {}", self.text(ty.span)));
        }
        if let Some(default) = &param.default {
            out.push_str(&format!(" = {}", self.value(default.span)));
        }
        out
    }
}

fn part(kind: PartKind, name: Ident, text: String, docs: &Option<String>) -> Part {
    Part {
        kind,
        name: name.name.to_string(),
        text,
        docs: docs.clone().unwrap_or_default(),
        span: name.span,
        value: None,
        is_private: false,
    }
}

impl Part {
    fn with_value(mut self, value: Option<&Expr>) -> Self {
        self.value = value.map(|value| value.span);
        self
    }

    fn private(mut self, is_private: bool) -> Self {
        if is_private {
            self.is_private = true;
            self.text.insert_str(0, "private ");
        }
        self
    }
}

fn path(path: &ast::Path) -> String {
    let parts: Vec<_> = path
        .parts
        .iter()
        .map(|part| part.name.to_string())
        .collect();
    parts.join(".")
}
