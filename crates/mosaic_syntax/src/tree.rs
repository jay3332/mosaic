//! The syntax tree in a uniform shape, for tests and tools.
//!
//! [`Tree`] prints as S-expressions without positions, so two sources with the same meaning print the same: the
//! formatter's tests compare them, and `mosaic parse` shows them. Everything in [`crate::ast`] appears, including
//! how something was written where the tree keeps it (parentheses, `=>`).

use std::borrow::Cow;
use std::fmt;

use mosaic_base::Span;

use crate::ast::{
    Annotation, AnnotationPart, App, AppRoute, Arg, ArgKind, ArgMode, Block, Call, Case, Component,
    Condition, ConditionPart, Const, Enum, Explore, Expr, ExprKind, Extend, Extern, ExternItem,
    Field, Func, FuncBody, Generic, Gesture, Given, Handler, Ident, Import, Item, ItemKind, Kernel,
    Lambda, Match, Member, MemberKind, Module, Number, NumberValue, Param, Path, Pattern,
    PatternKind, Platform, Primitive, Quantifier, Render, Service, Spec, SpecClauseKind, Stmt,
    StmtKind, StrLit, StrPart, Struct, Style, StyleKind, Template, Test, Theme, ThemeEntry, Trait,
    TraitMember, Type, TypeKind, TypeMember, UnaryOp, Use, is_key_view,
};

/// A node: a label, where it is, and what is in it.
#[derive(Clone, Debug)]
pub struct Tree {
    /// `call`, `name x`, `"text"`, …
    pub label: Cow<'static, str>,
    /// Where it is, for nodes that have a position in the tree.
    pub span: Option<Span>,
    /// Its parts in order.
    pub children: Vec<Tree>,
}

impl Tree {
    fn new(label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            label: label.into(),
            span: None,
            children: Vec::new(),
        }
    }

    fn at(mut self, span: Span) -> Self {
        self.span = Some(span);
        self
    }

    fn with(mut self, child: impl Into<Tree>) -> Self {
        self.children.push(child.into());
        self
    }

    fn all<T: Into<Tree>>(mut self, children: impl IntoIterator<Item = T>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }

    /// Adds a labeled group unless it is empty.
    fn group<T: Into<Tree>>(
        self,
        label: &'static str,
        children: impl IntoIterator<Item = T>,
    ) -> Self {
        let group = Tree::new(label).all(children);
        if group.children.is_empty() {
            self
        } else {
            self.with(group)
        }
    }

    /// Adds `label` as a leaf when `yes`.
    fn flag(self, yes: bool, label: &'static str) -> Self {
        if yes {
            self.with(Tree::new(label))
        } else {
            self
        }
    }

    fn docs(self, docs: Option<&String>) -> Self {
        self.group("docs", docs.map(|d| Tree::new(format!("{d:?}"))))
    }

    /// Length when printed on one line, up to `limit`.
    fn width(&self, limit: usize) -> usize {
        let mut width = self.label.len() + 2;
        for child in &self.children {
            if width > limit {
                break;
            }
            width += 1 + child.width(limit - width.min(limit));
        }
        width
    }

    fn write(&self, f: &mut fmt::Formatter<'_>, indent: usize) -> fmt::Result {
        if self.children.is_empty() {
            return f.write_str(&self.label);
        }
        write!(f, "({}", self.label)?;
        let one_line = indent + self.width(100) <= 100;
        for child in &self.children {
            if one_line {
                f.write_str(" ")?;
            } else {
                write!(f, "\n{:1$}", "", indent + 2)?;
            }
            child.write(f, indent + 2)?;
        }
        f.write_str(")")
    }
}

impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, 0)
    }
}

impl From<&Module> for Tree {
    fn from(module: &Module) -> Self {
        Tree::new("module")
            .docs(module.docs.as_ref())
            .all(&module.annotations)
            .all(&module.items)
    }
}

impl From<&Annotation> for Tree {
    fn from(annotation: &Annotation) -> Self {
        Tree::new("annotation")
            .at(annotation.span)
            .with(&annotation.name)
            .all(&annotation.parts)
    }
}

impl From<&AnnotationPart> for Tree {
    fn from(part: &AnnotationPart) -> Self {
        match part {
            AnnotationPart::Name(name) => name.into(),
            AnnotationPart::Text(text) => text.into(),
        }
    }
}

impl From<&Ident> for Tree {
    fn from(name: &Ident) -> Self {
        let text = if name.name.is_empty() {
            Cow::Borrowed("<missing>")
        } else {
            Cow::Owned(name.name.to_string())
        };
        Tree::new(text).at(name.span)
    }
}

impl From<&Path> for Tree {
    fn from(path: &Path) -> Self {
        match path.parts.as_slice() {
            [one] => one.into(),
            parts => Tree::new("path").all(parts),
        }
    }
}

impl From<&StrLit> for Tree {
    fn from(lit: &StrLit) -> Self {
        Tree::new(format!("{:?}", lit.value)).at(lit.span)
    }
}

impl From<&Item> for Tree {
    fn from(item: &Item) -> Self {
        let tree: Tree = match &item.kind {
            ItemKind::Import(i) => i.into(),
            ItemKind::Const(c) => constant("const", c),
            ItemKind::Func(f) => f.into(),
            ItemKind::Struct(s) => s.into(),
            ItemKind::Enum(e) => e.into(),
            ItemKind::Alias(a) => Tree::new("type")
                .with(&a.name)
                .group("generics", &a.generics)
                .all(&a.ty)
                .group("where", &a.condition),
            ItemKind::Trait(t) => t.into(),
            ItemKind::Extend(e) => e.into(),
            ItemKind::IntrinsicType(name, generics) => Tree::new("intrinsic-type")
                .with(name)
                .group("generics", generics),
            ItemKind::Component(c) => c.into(),
            ItemKind::Template(t) => t.into(),
            ItemKind::Theme(t) => t.into(),
            ItemKind::Context(c) => Tree::new("context")
                .with(&c.name)
                .with(&c.ty)
                .all(&c.default),
            ItemKind::Service(s) => s.into(),
            ItemKind::Layout(p) => primitive("layout", p),
            ItemKind::Draw(p) => primitive("draw", p),
            ItemKind::Gesture(g) => g.into(),
            ItemKind::Platform(p) => p.into(),
            ItemKind::Extern(e) => e.into(),
            ItemKind::Kernel(k) => k.into(),
            ItemKind::Test(t) => t.into(),
            ItemKind::Explore(e) => e.into(),
            ItemKind::App(a) => a.into(),
        };
        let mut tree = tree.docs(item.docs.as_ref()).at(item.span);
        if item.exported {
            tree.children.insert(0, Tree::new("export"));
        }
        tree
    }
}

impl From<&Import> for Tree {
    fn from(import: &Import) -> Self {
        let tree = Tree::new("import").group("path", &import.path);
        match &import.names {
            None => tree,
            Some(names) => {
                tree.with(Tree::new("names").all(names.iter().map(|n| match &n.alias {
                    Some(alias) => Tree::new("as").with(&n.name).with(alias),
                    None => (&n.name).into(),
                })))
            }
        }
    }
}

fn constant(label: &'static str, c: &Const) -> Tree {
    Tree::new(label)
        .with(&c.name)
        .group(":", &c.ty)
        .with(&c.value)
}

impl From<&Generic> for Tree {
    fn from(generic: &Generic) -> Self {
        if generic.bounds.is_empty() && generic.default.is_none() {
            return (&generic.name).into();
        }
        Tree::new("bound")
            .with(&generic.name)
            .all(&generic.bounds)
            .group("=", &generic.default)
    }
}

impl From<&Func> for Tree {
    fn from(func: &Func) -> Self {
        let tree = Tree::new("func")
            .at(func.span)
            .flag(func.is_async, "async")
            .flag(func.is_static, "static")
            .flag(func.is_const, "const")
            .flag(func.is_mutating, "mutating")
            .flag(func.is_private, "private")
            .flag(func.is_pure, "pure")
            .flag(func.is_intrinsic, "intrinsic")
            .with(&func.name)
            .docs(func.docs.as_ref())
            .group("generics", &func.generics)
            .group("params", &func.params)
            .group("->", &func.ret)
            .group("given", &func.given)
            .group("needs", &func.needs)
            .flag(func.needs.is_empty() && func.needs_span.is_some(), "needs");
        match &func.body {
            None => tree,
            Some(body) => tree.with(body),
        }
    }
}

impl From<&FuncBody> for Tree {
    fn from(body: &FuncBody) -> Self {
        match body {
            FuncBody::Expr(e) => Tree::new("=").with(e),
            FuncBody::Block(b) => b.into(),
        }
    }
}

impl From<&Param> for Tree {
    fn from(param: &Param) -> Self {
        if param.ty.is_none()
            && param.default.is_none()
            && !param.is_out
            && !param.is_kept
            && !param.is_mutating
        {
            return (&param.name).into();
        }
        Tree::new("param")
            .flag(param.is_out, "out")
            .flag(param.is_kept, "keep")
            .flag(param.is_mutating, "mutating")
            .with(&param.name)
            .group(":", &param.ty)
            .group("given", &param.given)
            .group("=", &param.default)
    }
}

impl From<&Box<Given>> for Tree {
    fn from(given: &Box<Given>) -> Self {
        Tree::new("given")
            .group("count", &given.count)
            .group("free", &given.free)
    }
}

impl From<&Field> for Tree {
    fn from(field: &Field) -> Self {
        Tree::new("field")
            .flag(field.is_private, "private")
            .with(&field.name)
            .docs(field.docs.as_ref())
            .with(&field.ty)
            .group("=", &field.default)
    }
}

impl From<&TypeMember> for Tree {
    fn from(member: &TypeMember) -> Self {
        match member {
            TypeMember::Const {
                docs,
                is_private,
                decl,
            } => constant("const", decl)
                .flag(*is_private, "private")
                .docs(docs.as_ref()),
            TypeMember::Computed {
                docs,
                is_private,
                is_intrinsic,
                name,
                ty,
                value,
            } => Tree::new("computed")
                .flag(*is_private, "private")
                .flag(*is_intrinsic, "intrinsic")
                .with(name)
                .docs(docs.as_ref())
                .with(ty)
                .group("=", value),
            TypeMember::Func(f) => f.into(),
            TypeMember::Type { docs, name, ty } => {
                Tree::new("type").with(name).docs(docs.as_ref()).with(ty)
            }
        }
    }
}

impl From<&Struct> for Tree {
    fn from(item: &Struct) -> Self {
        Tree::new("struct")
            .with(&item.name)
            .group("generics", &item.generics)
            .all(&item.fields)
            .all(&item.members)
    }
}

impl From<&Case> for Tree {
    fn from(case: &Case) -> Self {
        Tree::new("case")
            .with(&case.name)
            .docs(case.docs.as_ref())
            .all(case.payload.iter().map(|part| {
                if part.name.is_none() && part.default.is_none() {
                    return (&part.ty).into();
                }
                Tree::new("param")
                    .all(&part.name)
                    .with(&part.ty)
                    .group("=", &part.default)
            }))
            .group("=", &case.number)
            .group("=", &case.foreign)
    }
}

impl From<&Enum> for Tree {
    fn from(item: &Enum) -> Self {
        Tree::new("enum")
            .with(&item.name)
            .group("generics", &item.generics)
            .group(":", &item.number_type)
            .group("=", &item.foreign)
            .all(&item.cases)
            .all(&item.members)
    }
}

impl From<&Trait> for Tree {
    fn from(item: &Trait) -> Self {
        Tree::new("trait")
            .with(&item.name)
            .group("generics", &item.generics)
            .group(":", &item.above)
            .all(&item.members)
    }
}

impl From<&TraitMember> for Tree {
    fn from(member: &TraitMember) -> Self {
        match member {
            TraitMember::Type(of) => Tree::new("type")
                .with(&of.name)
                .docs(of.docs.as_ref())
                .group(":", &of.bounds)
                .group("=", &of.default),
            TraitMember::Const(of) => Tree::new("const")
                .with(&of.name)
                .docs(of.docs.as_ref())
                .with(&of.ty)
                .group("=", &of.value),
            TraitMember::Func(func) => func.into(),
        }
    }
}

impl From<&Extend> for Tree {
    fn from(item: &Extend) -> Self {
        Tree::new("extend")
            .group("generics", &item.generics)
            .with(&item.ty)
            .group(":", &item.implements)
            .all(&item.members)
    }
}

impl From<&Component> for Tree {
    fn from(item: &Component) -> Self {
        Tree::new("component")
            .flag(item.is_intrinsic, "intrinsic")
            .with(&item.name)
            .group("generics", &item.generics)
            .all(&item.members)
    }
}

impl From<&Member> for Tree {
    fn from(member: &Member) -> Self {
        let tree = match &member.kind {
            MemberKind::Property(p) => Tree::new("property")
                .with(&p.name)
                .group(":", &p.ty)
                .group("=", &p.default),
            MemberKind::Event {
                name,
                optional,
                params,
            } => Tree::new("event")
                .with(name)
                .flag(*optional, "?")
                .group("params", params),
            MemberKind::State(c) => constant("state", c),
            MemberKind::Computed { is_async, decl } => constant(
                if *is_async {
                    "async-computed"
                } else {
                    "computed"
                },
                decl,
            ),
            MemberKind::Open {
                is_computed,
                name,
                ty,
            } => Tree::new(if *is_computed { "computed" } else { "state" })
                .with(name)
                .group(":", [ty]),
            MemberKind::Consume(names) => Tree::new("consume").all(names),
            MemberKind::Watch { value, needs, body } => {
                Tree::new(if body.is_bare() { "watch=>" } else { "watch" })
                    .with(value)
                    .group("needs", needs)
                    .with(body)
            }
            MemberKind::Mount { needs, body } => {
                Tree::new("mount").group("needs", needs).with(body)
            }
            MemberKind::Semantics(args) => Tree::new("semantics").all(args),
            MemberKind::Page(args) => Tree::new("page").all(args),
            // The function shows its own comments.
            MemberKind::Func(f) => return f.into(),
            MemberKind::Spec(s) => s.into(),
            MemberKind::View(s) => Tree::new("view").with(s),
        };
        tree.flag(member.is_private, "private")
            .docs(member.docs.as_ref())
            .at(member.span)
    }
}

impl From<&Spec> for Tree {
    fn from(spec: &Spec) -> Self {
        Tree::new("spec")
            .at(spec.span)
            .all(spec.clauses.iter().map(|clause| {
                match &clause.kind {
                    SpecClauseKind::Given(e) => Tree::new("given").with(e),
                    SpecClauseKind::Assert(e) => Tree::new("assert").with(e),
                    SpecClauseKind::Budget(e, on) => Tree::new("budget").with(e).group("on", on),
                }
                .at(clause.span)
            }))
    }
}

impl From<&Template> for Tree {
    fn from(item: &Template) -> Self {
        Tree::new("template")
            .with(&item.name)
            .group("params", &item.params)
            .with(Tree::new("for").with(&item.target))
            .all(&item.rules)
    }
}

impl From<&Style> for Tree {
    fn from(style: &Style) -> Self {
        match &style.kind {
            StyleKind::Use(u) => u.into(),
            StyleKind::Set { name, raw, value } => {
                Tree::new("set").with(name).flag(*raw, "raw").with(value)
            }
            StyleKind::When { cond, rules } => Tree::new("when").with(cond).all(rules),
        }
        .at(style.span)
    }
}

impl From<&Use> for Tree {
    fn from(item: &Use) -> Self {
        let tree = Tree::new("use").with(&item.name);
        match &item.args {
            None => tree,
            Some(args) => tree.with(Tree::new("args").all(args)),
        }
    }
}

impl From<&Theme> for Tree {
    fn from(item: &Theme) -> Self {
        Tree::new("theme")
            .with(&item.name)
            .group(":", &item.base)
            .all(&item.entries)
    }
}

impl From<&ThemeEntry> for Tree {
    fn from(entry: &ThemeEntry) -> Self {
        match entry {
            ThemeEntry::Group(name, entries) => Tree::new("group").with(name).all(entries),
            ThemeEntry::Token(t) => Tree::new("token")
                .with(&t.name)
                .docs(t.docs.as_ref())
                .group(":", &t.ty)
                .with(&t.value),
            ThemeEntry::Use(template, target) => {
                Tree::from(template).with(Tree::new("for").with(target))
            }
            ThemeEntry::Func(f) => f.into(),
        }
    }
}

impl From<&Service> for Tree {
    fn from(item: &Service) -> Self {
        Tree::new("service")
            .with(&item.name)
            .group("for", &item.implements)
            .all(&item.members)
    }
}

fn primitive(label: &'static str, item: &Primitive) -> Tree {
    Tree::new(label)
        .with(&item.name)
        .group("params", &item.params)
        .all(&item.funcs)
        .all(&item.specs)
}

impl From<&Gesture> for Tree {
    fn from(item: &Gesture) -> Self {
        Tree::new("gesture")
            .with(&item.name)
            .group("params", &item.params)
            .all(&item.members)
            .all(
                item.phases
                    .iter()
                    .map(|p| Tree::new("when").with(&p.name).all(&p.handlers)),
            )
    }
}

impl From<&Handler> for Tree {
    fn from(handler: &Handler) -> Self {
        if handler.passed_on {
            return Tree::new("on").at(handler.span).with(&handler.event);
        }
        Tree::new(if handler.arrow { "on=>" } else { "on" })
            .at(handler.span)
            .with(&handler.event)
            .group("params", &handler.params)
            .group("if", handler.guard.iter().map(|guard| &guard.cond))
            .with(&handler.body)
    }
}

impl From<&Platform> for Tree {
    fn from(item: &Platform) -> Self {
        Tree::new("platform")
            .with(&item.name)
            .all(&item.members)
            .all(
                item.impls
                    .iter()
                    .map(|(target, class)| Tree::new("impl").with(target).with(class)),
            )
    }
}

impl From<&Extern> for Tree {
    fn from(item: &Extern) -> Self {
        Tree::new("extern")
            .with(&item.lang)
            .with(&item.source)
            .all(
                item.options
                    .iter()
                    .map(|(name, value)| Tree::new("option").with(name).with(value)),
            )
            .all(&item.items)
    }
}

impl From<&ExternItem> for Tree {
    fn from(item: &ExternItem) -> Self {
        match item {
            ExternItem::Type {
                docs,
                name,
                foreign,
                close,
                cancel,
            } => Tree::new("type")
                .with(name)
                .docs(docs.as_ref())
                .group("=", foreign)
                .group("close", close)
                .group("cancel", cancel),
            ExternItem::Struct(docs, s) => Tree::from(s).docs(docs.as_ref()),
            ExternItem::Enum(docs, e) => Tree::from(e).docs(docs.as_ref()),
            ExternItem::Const(docs, name, ty) => {
                Tree::new("const").with(name).docs(docs.as_ref()).with(ty)
            }
            ExternItem::Func(f, foreign) => Tree::from(f).group("=", foreign),
        }
    }
}

impl From<&Kernel> for Tree {
    fn from(item: &Kernel) -> Self {
        Tree::new("kernel")
            .with(&item.name)
            .group("params", &item.params)
            .with(Tree::new("->").with(&item.ret))
            .group("reference", &item.reference)
            .all(
                item.impls
                    .iter()
                    .map(|(name, body)| Tree::new("impl").with(name).with(body)),
            )
            .all(item.gpu.iter().map(|name| Tree::new("impl").with(name)))
            .group("verify", &item.verify)
            .group("within", &item.within)
            .group("keep", &item.keep)
    }
}

impl From<&Test> for Tree {
    fn from(item: &Test) -> Self {
        Tree::new("test")
            .with(&item.name)
            .group("with", item.with.iter().map(replacement))
            .with(&item.body)
    }
}

impl From<&Explore> for Tree {
    fn from(item: &Explore) -> Self {
        let pair = |label: &'static str| {
            move |(value, list): &(Expr, Expr)| Tree::new(label).with(value).with(list)
        };
        Tree::new("explore")
            .with(&item.target)
            .all(item.vary.iter().map(pair("vary")))
            .all(item.across.iter().map(pair("across")))
            .group("judge", &item.judge)
    }
}

impl From<&App> for Tree {
    fn from(item: &App) -> Self {
        Tree::new("app")
            .with(&item.name)
            .all(
                item.settings
                    .iter()
                    .map(|(name, value)| Tree::new("set").with(name).with(value)),
            )
            .group("targets", &item.targets)
            .all(&item.routes)
            .all(
                item.provides
                    .iter()
                    .map(|(name, value)| Tree::new("provide").with(name).with(value)),
            )
            .all(item.windows.iter().map(|w| {
                Tree::new("window")
                    .with(&w.name)
                    .group("args", &w.args)
                    .with(&w.body)
            }))
            .all(&item.handlers)
    }
}

impl From<&AppRoute> for Tree {
    fn from(route: &AppRoute) -> Self {
        match route {
            AppRoute::One(route) => Tree::new("route").with(&route.pattern).with(&route.shows),
            AppRoute::Each(each) => Tree::new("for")
                .with(&each.pattern)
                .with(&each.list)
                .all(&each.routes)
                .at(each.span),
        }
    }
}

impl From<&Type> for Tree {
    fn from(ty: &Type) -> Self {
        match &ty.kind {
            TypeKind::Named(path, args) if args.is_empty() => path.into(),
            TypeKind::Named(path, args) => Tree::new("<>").with(path).all(args),
            TypeKind::Optional(inner) => Tree::new("?").with(&**inner),
            TypeKind::Tuple(parts) => Tree::new("tuple").all(parts),
            TypeKind::Fixed(of) => Tree::new("[]").with(&of.item).with(&of.count),
            TypeKind::Func {
                is_async,
                params,
                names,
                ret,
            } => Tree::new(if *is_async { "async->" } else { "->" })
                .all(params.iter().enumerate().map(|(i, ty)| match names.get(i) {
                    Some(Some(name)) => Tree::new("name").with(name).with(ty),
                    _ => ty.into(),
                }))
                .with(&**ret),
            TypeKind::Given(name, ty) => Tree::new("given").with(name).with(&**ty),
            TypeKind::Asked(name, bounds) => Tree::new("asked").with(name).all(bounds),
            TypeKind::Error => Tree::new("<error>"),
        }
        .at(ty.span)
    }
}

impl From<&Block> for Tree {
    fn from(block: &Block) -> Self {
        // A pair of braces with nothing inside still differs from no block at all.
        Tree::new("block").at(block.span).all(&block.stmts)
    }
}

impl From<&Stmt> for Tree {
    fn from(stmt: &Stmt) -> Self {
        match &stmt.kind {
            StmtKind::Let {
                mutable,
                pattern,
                ty,
                value,
                or_else,
            } => Tree::new(if *mutable { "var" } else { "let" })
                .with(pattern)
                .group(":", ty)
                .with(value)
                .group("else", or_else),
            StmtKind::Assign { target, op, value } => {
                let label = match op {
                    None => Cow::Borrowed("="),
                    Some(op) => Cow::Owned(format!("{}=", op.text())),
                };
                Tree::new(label).with(target).with(value)
            }
            StmtKind::Expr(e) => return e.into(),
            StmtKind::Return(value) => Tree::new("return").all(value),
            StmtKind::Break => Tree::new("break"),
            StmtKind::Continue => Tree::new("continue"),
            StmtKind::While(cond, body) => Tree::new("while").with(cond).with(body),
            StmtKind::For {
                iter,
                key: Some(key),
                body,
                ..
            } if is_key_view(iter, key) => Tree::new("key").with(key).with(body),
            StmtKind::For {
                pattern,
                iter,
                key,
                body,
            } => Tree::new("for")
                .with(pattern)
                .with(iter)
                .group("key", key)
                .with(body),
            StmtKind::Provide { name, value, body } => {
                Tree::new("provide").with(name).with(value).with(body)
            }
            StmtKind::Defer(e) => Tree::new("defer").with(e),
            StmtKind::Expect(e) => Tree::new("expect").with(e),
            StmtKind::Go(name) => Tree::new("go").with(name),
        }
        .at(stmt.span)
    }
}

impl From<&Condition> for Tree {
    fn from(cond: &Condition) -> Self {
        let part = |part: &ConditionPart| match part {
            ConditionPart::Expr(e) => e.into(),
            ConditionPart::Let(pattern, value) => Tree::new("let").with(pattern).with(value),
        };
        match cond.parts.as_slice() {
            [one] => part(one),
            parts => Tree::new(",").all(parts.iter().map(part)),
        }
    }
}

fn number(n: Number) -> String {
    let unit = n.unit.map_or("", crate::ast::Unit::text);
    match n.value {
        NumberValue::Int(v) => format!("{v}{unit}"),
        NumberValue::Float(v) => format!("{v:?}{unit}"),
    }
}

impl From<&Expr> for Tree {
    fn from(expr: &Expr) -> Self {
        match &expr.kind {
            ExprKind::Number(n) => Tree::new(number(*n)),
            ExprKind::Bool(b) => Tree::new(if *b { "true" } else { "false" }),
            ExprKind::None => Tree::new("none"),
            ExprKind::Char(c) => Tree::new(format!("{c:?}")),
            ExprKind::Str(parts) => match parts.as_slice() {
                [] => Tree::new("\"\""),
                [StrPart::Text(text)] => Tree::new(format!("{text:?}")),
                parts => Tree::new("str").all(parts.iter().map(|p| match p {
                    StrPart::Text(text) => Tree::new(format!("{text:?}")),
                    StrPart::Expr(e) => e.into(),
                })),
            },
            ExprKind::Color(c) => Tree::new(format!("#{c:08x}")),
            ExprKind::Name(name) => Tree::new(name.to_string()),
            ExprKind::SelfValue => Tree::new("self"),
            ExprKind::Implied(name) => {
                let mut tree = Tree::from(name);
                tree.label = Cow::Owned(format!(".{}", tree.label));
                tree
            }
            ExprKind::List(items) => Tree::new("list").with(Tree::new("[]")).all(items),
            ExprKind::Map(entries) => Tree::new("map").with(Tree::new("[:]")).all(
                entries
                    .iter()
                    .map(|(key, value)| Tree::new(":").with(key).with(value)),
            ),
            ExprKind::Tuple(parts) => Tree::new("tuple").all(parts),
            ExprKind::Paren(inner) => Tree::new("paren").with(&**inner),
            ExprKind::Raw(inner) => Tree::new("raw").with(&**inner),
            ExprKind::Unary(op, inner) => Tree::new(match op {
                UnaryOp::Not => "!",
                UnaryOp::Neg => "neg",
            })
            .with(&**inner),
            ExprKind::Binary(op, a, b) => Tree::new(op.text()).with(&**a).with(&**b),
            ExprKind::Range {
                exclusive,
                start,
                end,
            } => Tree::new(if *exclusive { "..<" } else { ".." })
                .with(&**start)
                .with(&**end),
            ExprKind::Is(value, pattern) => Tree::new("is").with(&**value).with(pattern),
            ExprKind::Member {
                object,
                name,
                optional,
            } => Tree::new(if *optional { "?." } else { "." })
                .with(&**object)
                .with(name),
            ExprKind::Index(object, index) => Tree::new("index").with(&**object).with(&**index),
            ExprKind::Call(call) => (&**call).into(),
            ExprKind::Try(inner) => Tree::new("try").with(&**inner),
            ExprKind::Await(inner) => Tree::new("await").with(&**inner),
            ExprKind::Spawn(inner) => Tree::new("spawn").with(&**inner),
            ExprKind::Lambda(lambda) => (&**lambda).into(),
            ExprKind::If(cond) => Tree::new("if")
                .with(&cond.cond)
                .with(&cond.then)
                .group("else", &cond.or_else),
            ExprKind::Match(m) => (&**m).into(),
            ExprKind::Block(block) | ExprKind::Views(block) => block.into(),
            ExprKind::Quantifier(q) => (&**q).into(),
            ExprKind::Render(r) => (&**r).into(),
            ExprKind::Error => Tree::new("<error>"),
        }
        .at(expr.span)
    }
}

impl From<&Call> for Tree {
    fn from(call: &Call) -> Self {
        let tree = Tree::new("call")
            .with(&call.callee)
            .group("<>", &call.type_args);
        let tree = match &call.args {
            None => tree,
            Some(args) => {
                let mut list = Tree::new("()").all(args);
                list.span = call.args_span;
                tree.with(list)
            }
        };
        match &call.children {
            None => tree,
            Some(block) => tree.with(block),
        }
    }
}

impl From<&Arg> for Tree {
    fn from(arg: &Arg) -> Self {
        match &arg.kind {
            ArgKind::Value { name, mode, value } => {
                let value = match mode {
                    ArgMode::Plain => value.into(),
                    ArgMode::Bind => Tree::new("bind").with(value),
                    ArgMode::Raw => Tree::new("raw").with(value),
                    ArgMode::Lent => Tree::new("&").with(value),
                };
                match name {
                    Some(name) => Tree::new(":").with(name).with(value),
                    None => Tree::new("arg").with(value),
                }
            }
            ArgKind::On(handler) => handler.into(),
            ArgKind::Use(u) => u.into(),
            ArgKind::When(cond, rules) => Tree::new("when").with(cond).all(rules),
        }
        .at(arg.span)
    }
}

impl From<&Lambda> for Tree {
    fn from(lambda: &Lambda) -> Self {
        Tree::new(if lambda.is_async { "async=>" } else { "=>" })
            .with(Tree::new("params").all(&lambda.params))
            .with(&lambda.body)
    }
}

impl From<&Match> for Tree {
    fn from(m: &Match) -> Self {
        Tree::new("match")
            .with(&m.value)
            .all(m.arms.iter().map(|arm| {
                Tree::new(if arm.arrow { "case=>" } else { "case" })
                    .at(arm.span)
                    .with(&arm.pattern)
                    .group("if", &arm.guard)
                    .with(&arm.body)
            }))
    }
}

impl From<&Pattern> for Tree {
    fn from(pattern: &Pattern) -> Self {
        match &pattern.kind {
            PatternKind::Any => Tree::new("_"),
            PatternKind::Name(name) => Tree::new(name.to_string()),
            PatternKind::Case { path, name, args } => {
                let tree = Tree::new("case-of").all(path).with(name);
                match args {
                    None => tree,
                    Some(args) => tree.with(Tree::new("()").all(args)),
                }
            }
            PatternKind::Literal(e) => (&**e).into(),
            PatternKind::Range {
                exclusive,
                start,
                end,
            } => Tree::new(if *exclusive { "..<" } else { ".." })
                .with(&**start)
                .with(&**end),
            PatternKind::Tuple(parts) => Tree::new("tuple").all(parts),
            PatternKind::Or(parts) => Tree::new("|").all(parts),
            PatternKind::Error => Tree::new("<error>"),
        }
        .at(pattern.span)
    }
}

impl From<&Quantifier> for Tree {
    fn from(q: &Quantifier) -> Self {
        Tree::new(if q.exists { "exists" } else { "forall" })
            .with(Tree::new("names").all(&q.names))
            .with(&q.domain)
            .group("where", &q.filter)
            .with(&q.body)
    }
}

impl From<&Render> for Tree {
    fn from(render: &Render) -> Self {
        Tree::new("render")
            .with(&render.view)
            .group("with", render.with.iter().map(replacement))
            .group("at", &render.at)
    }
}

/// `clock: c` or `clock` after `with`
fn replacement((name, value): &(Ident, Option<Expr>)) -> Tree {
    match value {
        Some(value) => Tree::new(":").with(name).with(value),
        None => name.into(),
    }
}
