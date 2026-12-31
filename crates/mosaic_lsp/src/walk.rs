//! Going through a syntax tree without knowing what it consists of.

use mosaic_base::{Span, Symbol};
use mosaic_syntax::ast::{
    Alias, App, AppRoute, Arg, ArgKind, Arm, Block, Call, Component, Condition, ConditionPart,
    Const, Enum, Explore, Expr, ExprKind, Extend, Extern, ExternItem, Func, FuncBody, Generic,
    Gesture, Handler, Ident, If, Import, Item, ItemKind, Kernel, Lambda, Match, Member, MemberKind,
    Module, Param, Path, Pattern, PatternKind, Platform, Primitive, Service, Spec, SpecClauseKind,
    Stmt, StmtKind, StrPart, Struct, Style, StyleKind, Template, Test, Theme, ThemeEntry, Trait,
    TraitMember, Type, TypeKind, TypeMember, Use, is_key_view,
};

/// A part of a syntax tree.
#[derive(Clone, Copy, Debug)]
pub enum Node<'a> {
    /// Something in a module.
    Item(&'a Item),
    /// Something in a component or service.
    Member(&'a Member),
    /// Something in a struct, enum or `extend`.
    TypeMember(&'a TypeMember),
    /// A function with a name.
    Func(&'a Func),
    /// A parameter or property.
    Param(&'a Param),
    /// A value with a name: `const`, `state` and `computed`.
    Const(&'a Const),
    /// An entry of a theme.
    ThemeEntry(&'a ThemeEntry),
    /// A setting of an app.
    Setting(&'a Ident, &'a Expr),
    /// A type.
    Type(&'a Type),
    /// Statements in braces.
    Block(&'a Block),
    /// A statement.
    Stmt(&'a Stmt),
    /// An expression.
    Expr(&'a Expr),
    /// A pattern.
    Pattern(&'a Pattern),
    /// An arm of a `match`.
    Arm(&'a Arm),
    /// An argument.
    Arg(&'a Arg),
    /// `on click => …`
    Handler(&'a Handler),
    /// A line of a template.
    Style(&'a Style),
    /// `use Primary`
    Use(&'a Use),
    /// `a.b.C`
    Path(&'a Path),
    /// A name that isn't an expression or pattern by itself.
    Ident(&'a Ident),
}

impl Node<'_> {
    /// Where it is, for nodes that know it.
    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Item(x) => Some(x.span),
            Self::Member(x) => Some(x.span),
            Self::Func(x) => Some(x.span),
            Self::Type(x) => Some(x.span),
            Self::Block(x) => Some(x.span),
            Self::Stmt(x) => Some(x.span),
            Self::Expr(x) => Some(x.span),
            Self::Pattern(x) => Some(x.span),
            Self::Arm(x) => Some(x.span),
            Self::Arg(x) => Some(x.span),
            Self::Handler(x) => Some(x.span),
            Self::Style(x) => Some(x.span),
            Self::Ident(x) => Some(x.span),
            Self::TypeMember(_)
            | Self::Param(_)
            | Self::Const(_)
            | Self::ThemeEntry(_)
            | Self::Setting(..)
            | Self::Use(_)
            | Self::Path(_) => None,
        }
    }

    /// The name that this is, if it is nothing but a name.
    pub fn name(&self) -> Option<(Symbol, Span)> {
        match self {
            Self::Ident(ident) => Some((ident.name, ident.span)),
            Self::Expr(Expr {
                kind: ExprKind::Name(name),
                span,
            }) => Some((*name, *span)),
            Self::Pattern(Pattern {
                kind: PatternKind::Name(name),
                span,
            }) => Some((*name, *span)),
            _ => None,
        }
    }
}

/// Visits a whole tree, parts after what contains them.
pub fn visit<'a>(module: &'a Module, visitor: &mut dyn FnMut(Node<'a>)) {
    // A list instead of recursion: trees can be deep.
    let mut todo: Vec<Node> = module.items.iter().rev().map(Node::Item).collect();
    while let Some(node) = todo.pop() {
        visitor(node);
        let from = todo.len();
        parts(node, &mut |part| todo.push(part));
        todo[from..].reverse();
    }
}

/// The nodes around a name, from the outermost to the name itself.
pub fn path_to(module: &Module, name: Span) -> Option<Vec<Node<'_>>> {
    let is_around = |node: &Node| node.span().is_none_or(|span| span.contains_span(name));
    // Nodes with how deep they are.
    let mut todo: Vec<(usize, Node)> = Vec::new();
    todo.extend(module.items.iter().map(|item| (0, Node::Item(item))));
    todo.retain(|(_, node)| is_around(node));
    let mut path = Vec::new();
    while let Some((depth, node)) = todo.pop() {
        path.truncate(depth);
        path.push(node);
        if node.name().is_some_and(|(_, span)| span == name) {
            return Some(path);
        }
        parts(node, &mut |part| {
            if is_around(&part) {
                todo.push((depth + 1, part));
            }
        });
    }
    None
}

/// The nodes around a place, from the outermost to the smallest.
pub fn around(module: &Module, place: Span) -> Vec<Node<'_>> {
    let is_around = |node: &Node| node.span().is_none_or(|span| span.contains_span(place));
    let items = module.items.iter().map(|item| (0, Node::Item(item)));
    let mut todo: Vec<(usize, Node)> = items.filter(|(_, node)| is_around(node)).collect();
    let mut path = Vec::new();
    let mut best = Vec::new();
    while let Some((depth, node)) = todo.pop() {
        path.truncate(depth);
        path.push(node);
        // One without a place can be a wrong way.
        if node.span().is_some() && path.len() > best.len() {
            best.clone_from(&path);
        }
        parts(node, &mut |part| {
            if is_around(&part) {
                todo.push((depth + 1, part));
            }
        });
    }
    best
}

pub trait ContainsSpan {
    fn contains_span(self, other: Self) -> bool;
}

impl ContainsSpan for Span {
    fn contains_span(self, other: Self) -> bool {
        self.file == other.file && self.start <= other.start && other.end <= self.end
    }
}

type Visitor<'v, 'a> = &'v mut dyn FnMut(Node<'a>);

/// Visits what a node consists of, in the order of the source.
pub fn parts<'a>(node: Node<'a>, v: Visitor<'_, 'a>) {
    match node {
        Node::Item(item) => self::item(item, v),
        Node::Member(member) => self::member(member, v),
        Node::TypeMember(member) => type_member(member, v),
        Node::Func(func) => self::func(func, v),
        Node::Param(param) => {
            v(Node::Ident(&param.name));
            param.ty.iter().for_each(|ty| v(Node::Type(ty)));
            param.default.iter().for_each(|e| v(Node::Expr(e)));
        }
        Node::Const(decl) => {
            v(Node::Ident(&decl.name));
            decl.ty.iter().for_each(|ty| v(Node::Type(ty)));
            v(Node::Expr(&decl.value));
        }
        Node::ThemeEntry(entry) => theme_entry(entry, v),
        Node::Setting(name, value) => {
            v(Node::Ident(name));
            v(Node::Expr(value));
        }
        Node::Type(ty) => match &ty.kind {
            TypeKind::Named(path, args) => {
                v(Node::Path(path));
                args.iter().for_each(|ty| v(Node::Type(ty)));
            }
            TypeKind::Optional(ty) => v(Node::Type(ty)),
            TypeKind::Fixed(of) => {
                v(Node::Type(&of.item));
                v(Node::Expr(&of.count));
            }
            TypeKind::Tuple(parts) => parts.iter().for_each(|ty| v(Node::Type(ty))),
            TypeKind::Func {
                params, names, ret, ..
            } => {
                for (i, ty) in params.iter().enumerate() {
                    let name = names.get(i).and_then(Option::as_ref);
                    name.into_iter().for_each(|name| v(Node::Ident(name)));
                    v(Node::Type(ty));
                }
                v(Node::Type(ret));
            }
            TypeKind::Given(name, ty) => {
                v(Node::Ident(name));
                v(Node::Type(ty));
            }
            TypeKind::Asked(name, bounds) => {
                v(Node::Ident(name));
                bounds.iter().for_each(|ty| v(Node::Type(ty)));
            }
            TypeKind::Error => {}
        },
        Node::Block(block) => block.stmts.iter().for_each(|stmt| v(Node::Stmt(stmt))),
        Node::Stmt(stmt) => self::stmt(stmt, v),
        Node::Expr(expr) => self::expr(expr, v),
        Node::Pattern(pattern) => self::pattern(pattern, v),
        Node::Arm(arm) => {
            v(Node::Pattern(&arm.pattern));
            arm.guard.iter().for_each(|e| v(Node::Expr(e)));
            v(Node::Block(&arm.body));
        }
        Node::Arg(arg) => match &arg.kind {
            ArgKind::Value { name, value, .. } => {
                name.iter().for_each(|name| v(Node::Ident(name)));
                v(Node::Expr(value));
            }
            ArgKind::On(handler) => v(Node::Handler(handler)),
            ArgKind::Use(it) => v(Node::Use(it)),
            ArgKind::When(cond, rules) => {
                v(Node::Expr(cond));
                rules.iter().for_each(|rule| v(Node::Style(rule)));
            }
        },
        Node::Handler(handler) => {
            v(Node::Ident(&handler.event));
            params(&handler.params, v);
            if let Some(guard) = &handler.guard {
                condition(&guard.cond, v);
            }
            v(Node::Block(&handler.body));
        }
        Node::Style(style) => match &style.kind {
            StyleKind::Use(it) => v(Node::Use(it)),
            StyleKind::Set { name, value, .. } => {
                v(Node::Ident(name));
                v(Node::Expr(value));
            }
            StyleKind::When { cond, rules } => {
                v(Node::Expr(cond));
                rules.iter().for_each(|rule| v(Node::Style(rule)));
            }
        },
        Node::Use(it) => {
            v(Node::Path(&it.name));
            it.args.iter().flatten().for_each(|arg| v(Node::Arg(arg)));
        }
        Node::Path(path) => idents(&path.parts, v),
        Node::Ident(_) => {}
    }
}

fn idents<'a>(names: &'a [Ident], v: Visitor<'_, 'a>) {
    names.iter().for_each(|name| v(Node::Ident(name)));
}

fn generics<'a>(generics: &'a [Generic], v: Visitor<'_, 'a>) {
    for generic in generics {
        v(Node::Ident(&generic.name));
        generic.bounds.iter().for_each(|ty| v(Node::Type(ty)));
        generic.default.iter().for_each(|ty| v(Node::Type(ty)));
    }
}

fn params<'a>(params: &'a [Param], v: Visitor<'_, 'a>) {
    params.iter().for_each(|param| v(Node::Param(param)));
}

fn body<'a>(body: &'a FuncBody, v: Visitor<'_, 'a>) {
    match body {
        FuncBody::Expr(expr) => v(Node::Expr(expr)),
        FuncBody::Block(block) => v(Node::Block(block)),
    }
}

fn item<'a>(item: &'a Item, v: Visitor<'_, 'a>) {
    match &item.kind {
        ItemKind::Import(Import { path, names }) => {
            idents(path, v);
            for name in names.iter().flatten() {
                v(Node::Ident(&name.name));
                name.alias.iter().for_each(|alias| v(Node::Ident(alias)));
            }
        }
        ItemKind::Const(decl) => v(Node::Const(decl)),
        ItemKind::Func(func) => v(Node::Func(func)),
        ItemKind::Struct(decl) => structure(decl, v),
        ItemKind::Enum(decl) => enumeration(decl, v),
        ItemKind::Alias(Alias {
            name,
            generics: of,
            ty,
            condition,
        }) => {
            v(Node::Ident(name));
            generics(of, v);
            ty.iter().for_each(|ty| v(Node::Type(ty)));
            condition.iter().for_each(|e| v(Node::Expr(e)));
        }
        ItemKind::Trait(Trait {
            name,
            generics: of,
            above,
            members,
        }) => {
            v(Node::Ident(name));
            generics(of, v);
            above.iter().for_each(|ty| v(Node::Type(ty)));
            members.iter().for_each(|member| trait_member(member, v));
        }
        ItemKind::Extend(Extend {
            generics: of,
            ty,
            implements,
            members,
        }) => {
            generics(of, v);
            v(Node::Type(ty));
            implements.iter().for_each(|ty| v(Node::Type(ty)));
            members.iter().for_each(|m| v(Node::TypeMember(m)));
        }
        ItemKind::IntrinsicType(name, of) => {
            v(Node::Ident(name));
            generics(of, v);
        }
        ItemKind::Component(Component {
            name,
            generics: of,
            members,
            ..
        }) => {
            v(Node::Ident(name));
            generics(of, v);
            members.iter().for_each(|m| v(Node::Member(m)));
        }
        ItemKind::Template(Template {
            name,
            params: of,
            target,
            rules,
        }) => {
            v(Node::Ident(name));
            params(of, v);
            v(Node::Type(target));
            rules.iter().for_each(|rule| v(Node::Style(rule)));
        }
        ItemKind::Theme(Theme {
            name,
            base,
            entries,
        }) => {
            v(Node::Ident(name));
            base.iter().for_each(|path| v(Node::Path(path)));
            entries.iter().for_each(|entry| v(Node::ThemeEntry(entry)));
        }
        ItemKind::Context(context) => {
            v(Node::Ident(&context.name));
            v(Node::Type(&context.ty));
            context.default.iter().for_each(|e| v(Node::Expr(e)));
        }
        ItemKind::Service(Service {
            name,
            implements,
            members,
        }) => {
            v(Node::Ident(name));
            implements.iter().for_each(|path| v(Node::Path(path)));
            members.iter().for_each(|m| v(Node::Member(m)));
        }
        ItemKind::Layout(it) | ItemKind::Draw(it) => {
            let Primitive {
                name,
                params: of,
                funcs,
                specs,
            } = it;
            v(Node::Ident(name));
            params(of, v);
            funcs.iter().for_each(|func| v(Node::Func(func)));
            specs.iter().for_each(|it| spec(it, v));
        }
        ItemKind::Gesture(Gesture {
            name,
            params: of,
            members,
            phases,
        }) => {
            v(Node::Ident(name));
            params(of, v);
            members.iter().for_each(|m| v(Node::Member(m)));
            for phase in phases {
                v(Node::Ident(&phase.name));
                let handlers = phase.handlers.iter();
                handlers.for_each(|handler| v(Node::Handler(handler)));
            }
        }
        ItemKind::Platform(Platform {
            name,
            members,
            impls,
        }) => {
            v(Node::Ident(name));
            members.iter().for_each(|m| v(Node::Member(m)));
            impls.iter().for_each(|(name, _)| v(Node::Ident(name)));
        }
        ItemKind::Extern(it) => external(it, v),
        ItemKind::Kernel(Kernel {
            name,
            params: of,
            ret,
            reference,
            impls,
            gpu,
            verify,
            within,
            keep,
        }) => {
            v(Node::Ident(name));
            params(of, v);
            v(Node::Type(ret));
            reference.iter().for_each(|it| body(it, v));
            for (name, it) in impls {
                v(Node::Ident(name));
                body(it, v);
            }
            gpu.iter().for_each(|name| v(Node::Ident(name)));
            verify.iter().for_each(|e| v(Node::Expr(e)));
            within.iter().for_each(|e| v(Node::Expr(e)));
            keep.iter().for_each(|e| v(Node::Expr(e)));
        }
        ItemKind::Test(Test { with, body, .. }) => {
            for (name, value) in with {
                v(Node::Ident(name));
                value.iter().for_each(|e| v(Node::Expr(e)));
            }
            v(Node::Block(body));
        }
        ItemKind::Explore(Explore {
            target,
            vary,
            across,
            judge,
        }) => {
            v(Node::Path(target));
            for (what, values) in vary.iter().chain(across) {
                v(Node::Expr(what));
                v(Node::Expr(values));
            }
            judge.iter().for_each(|e| v(Node::Expr(e)));
        }
        ItemKind::App(App {
            name,
            settings,
            targets,
            routes,
            provides,
            windows,
            handlers,
        }) => {
            v(Node::Ident(name));
            let settings = settings.iter();
            settings.for_each(|(name, value)| v(Node::Setting(name, value)));
            idents(targets, v);
            app_routes(routes, v);
            for (path, value) in provides {
                v(Node::Path(path));
                v(Node::Expr(value));
            }
            for window in windows {
                v(Node::Ident(&window.name));
                window.args.iter().for_each(|arg| v(Node::Arg(arg)));
                v(Node::Block(&window.body));
            }
            let handlers = handlers.iter();
            handlers.for_each(|handler| v(Node::Handler(handler)));
        }
    }
}

fn app_routes<'a>(routes: &'a [AppRoute], v: Visitor<'_, 'a>) {
    for route in routes {
        match route {
            AppRoute::One(route) => {
                v(Node::Expr(&route.pattern));
                v(Node::Expr(&route.shows));
            }
            AppRoute::Each(each) => {
                v(Node::Pattern(&each.pattern));
                v(Node::Expr(&each.list));
                app_routes(&each.routes, v);
            }
        }
    }
}

fn structure<'a>(it: &'a Struct, v: Visitor<'_, 'a>) {
    v(Node::Ident(&it.name));
    generics(&it.generics, v);
    for field in &it.fields {
        v(Node::Ident(&field.name));
        v(Node::Type(&field.ty));
        field.default.iter().for_each(|e| v(Node::Expr(e)));
    }
    it.members.iter().for_each(|m| v(Node::TypeMember(m)));
}

fn enumeration<'a>(it: &'a Enum, v: Visitor<'_, 'a>) {
    v(Node::Ident(&it.name));
    generics(&it.generics, v);
    it.number_type.iter().for_each(|ty| v(Node::Type(ty)));
    for case in &it.cases {
        v(Node::Ident(&case.name));
        for part in &case.payload {
            part.name.iter().for_each(|name| v(Node::Ident(name)));
            v(Node::Type(&part.ty));
            part.default.iter().for_each(|e| v(Node::Expr(e)));
        }
        case.number.iter().for_each(|e| v(Node::Expr(e)));
    }
    it.members.iter().for_each(|m| v(Node::TypeMember(m)));
}

fn external<'a>(it: &'a Extern, v: Visitor<'_, 'a>) {
    v(Node::Ident(&it.lang));
    for (name, value) in &it.options {
        v(Node::Setting(name, value));
    }
    for item in &it.items {
        match item {
            ExternItem::Type {
                name,
                close,
                cancel,
                ..
            } => {
                v(Node::Ident(name));
                let funcs = close.iter().chain(cancel);
                funcs.for_each(|name| v(Node::Ident(name)));
            }
            ExternItem::Struct(_, it) => structure(it, v),
            ExternItem::Enum(_, it) => enumeration(it, v),
            ExternItem::Const(_, name, ty) => {
                v(Node::Ident(name));
                v(Node::Type(ty));
            }
            ExternItem::Func(func, _) => v(Node::Func(func)),
        }
    }
}

fn spec<'a>(it: &'a Spec, v: Visitor<'_, 'a>) {
    for clause in &it.clauses {
        match &clause.kind {
            SpecClauseKind::Given(e) | SpecClauseKind::Assert(e) => v(Node::Expr(e)),
            SpecClauseKind::Budget(what, on) => {
                v(Node::Expr(what));
                on.iter().for_each(|e| v(Node::Expr(e)));
            }
        }
    }
}

fn member<'a>(member: &'a Member, v: Visitor<'_, 'a>) {
    match &member.kind {
        MemberKind::Property(param) => v(Node::Param(param)),
        MemberKind::Event {
            name, params: of, ..
        } => {
            v(Node::Ident(name));
            params(of, v);
        }
        MemberKind::State(decl) | MemberKind::Computed { decl, .. } => v(Node::Const(decl)),
        MemberKind::Open { name, ty, .. } => {
            v(Node::Ident(name));
            v(Node::Type(ty));
        }
        MemberKind::Consume(names) => idents(names, v),
        MemberKind::Watch { value, needs, body } => {
            v(Node::Expr(value));
            idents(needs, v);
            v(Node::Block(body));
        }
        MemberKind::Mount { needs, body } => {
            idents(needs, v);
            v(Node::Block(body));
        }
        MemberKind::Semantics(args) | MemberKind::Page(args) => {
            args.iter().for_each(|arg| v(Node::Arg(arg)))
        }
        MemberKind::Func(func) => v(Node::Func(func)),
        MemberKind::Spec(it) => spec(it, v),
        MemberKind::View(stmt) => v(Node::Stmt(stmt)),
    }
}

fn type_member<'a>(member: &'a TypeMember, v: Visitor<'_, 'a>) {
    match member {
        TypeMember::Const { decl, .. } => v(Node::Const(decl)),
        TypeMember::Computed {
            name, ty, value, ..
        } => {
            v(Node::Ident(name));
            v(Node::Type(ty));
            value.iter().for_each(|e| v(Node::Expr(e)));
        }
        TypeMember::Func(func) => v(Node::Func(func)),
        TypeMember::Type { name, ty, .. } => {
            v(Node::Ident(name));
            v(Node::Type(ty));
        }
    }
}

fn trait_member<'a>(member: &'a TraitMember, v: Visitor<'_, 'a>) {
    match member {
        TraitMember::Type(of) => {
            v(Node::Ident(&of.name));
            of.bounds.iter().for_each(|ty| v(Node::Type(ty)));
            of.default.iter().for_each(|ty| v(Node::Type(ty)));
        }
        TraitMember::Const(of) => {
            v(Node::Ident(&of.name));
            v(Node::Type(&of.ty));
            of.value.iter().for_each(|e| v(Node::Expr(e)));
        }
        TraitMember::Func(func) => v(Node::Func(func)),
    }
}

fn func<'a>(func: &'a Func, v: Visitor<'_, 'a>) {
    v(Node::Ident(&func.name));
    generics(&func.generics, v);
    params(&func.params, v);
    func.ret.iter().for_each(|ty| v(Node::Type(ty)));
    idents(&func.needs, v);
    func.body.iter().for_each(|it| body(it, v));
}

fn theme_entry<'a>(entry: &'a ThemeEntry, v: Visitor<'_, 'a>) {
    match entry {
        ThemeEntry::Group(name, entries) => {
            v(Node::Ident(name));
            entries.iter().for_each(|entry| v(Node::ThemeEntry(entry)));
        }
        ThemeEntry::Token(token) => {
            v(Node::Ident(&token.name));
            token.ty.iter().for_each(|ty| v(Node::Type(ty)));
            v(Node::Expr(&token.value));
        }
        ThemeEntry::Use(it, ty) => {
            v(Node::Use(it));
            v(Node::Type(ty));
        }
        ThemeEntry::Func(func) => v(Node::Func(func)),
    }
}

fn condition<'a>(cond: &'a Condition, v: Visitor<'_, 'a>) {
    for part in &cond.parts {
        match part {
            ConditionPart::Expr(e) => v(Node::Expr(e)),
            ConditionPart::Let(pattern, e) => {
                v(Node::Pattern(pattern));
                v(Node::Expr(e));
            }
        }
    }
}

fn stmt<'a>(stmt: &'a Stmt, v: Visitor<'_, 'a>) {
    match &stmt.kind {
        StmtKind::Let {
            pattern,
            ty,
            value,
            or_else,
            ..
        } => {
            v(Node::Pattern(pattern));
            ty.iter().for_each(|ty| v(Node::Type(ty)));
            v(Node::Expr(value));
            or_else.iter().for_each(|block| v(Node::Block(block)));
        }
        StmtKind::Assign { target, value, .. } => {
            v(Node::Expr(target));
            v(Node::Expr(value));
        }
        StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => v(Node::Expr(e)),
        StmtKind::Return(value) => value.iter().for_each(|e| v(Node::Expr(e))),
        StmtKind::Break | StmtKind::Continue => {}
        StmtKind::While(cond, block) => {
            condition(cond, v);
            v(Node::Block(block));
        }
        StmtKind::For {
            pattern,
            iter,
            key,
            body,
        } => {
            if !key.as_ref().is_some_and(|key| is_key_view(iter, key)) {
                v(Node::Pattern(pattern));
                v(Node::Expr(iter));
            }
            key.iter().for_each(|e| v(Node::Expr(e)));
            v(Node::Block(body));
        }
        StmtKind::Provide { name, value, body } => {
            v(Node::Path(name));
            v(Node::Expr(value));
            v(Node::Block(body));
        }
        StmtKind::Go(name) => v(Node::Ident(name)),
    }
}

fn expr<'a>(expr: &'a Expr, v: Visitor<'_, 'a>) {
    match &expr.kind {
        ExprKind::Number(_)
        | ExprKind::Bool(_)
        | ExprKind::None
        | ExprKind::Char(_)
        | ExprKind::Color(_)
        | ExprKind::Name(_)
        | ExprKind::SelfValue
        | ExprKind::Error => {}
        ExprKind::Str(parts) => {
            for part in parts {
                if let StrPart::Expr(e) = part {
                    v(Node::Expr(e));
                }
            }
        }
        ExprKind::Implied(name) => v(Node::Ident(name)),
        ExprKind::List(items) | ExprKind::Tuple(items) => {
            items.iter().for_each(|e| v(Node::Expr(e)));
        }
        ExprKind::Map(entries) => {
            for (key, value) in entries {
                v(Node::Expr(key));
                v(Node::Expr(value));
            }
        }
        ExprKind::Paren(e)
        | ExprKind::Raw(e)
        | ExprKind::Unary(_, e)
        | ExprKind::Try(e)
        | ExprKind::Await(e)
        | ExprKind::Spawn(e) => v(Node::Expr(e)),
        ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
            v(Node::Expr(a));
            v(Node::Expr(b));
        }
        ExprKind::Range { start, end, .. } => {
            v(Node::Expr(start));
            v(Node::Expr(end));
        }
        ExprKind::Is(e, pattern) => {
            v(Node::Expr(e));
            v(Node::Pattern(pattern));
        }
        ExprKind::Member { object, name, .. } => {
            v(Node::Expr(object));
            v(Node::Ident(name));
        }
        ExprKind::Call(call) => {
            let Call {
                callee,
                type_args,
                args,
                children,
                ..
            } = &**call;
            v(Node::Expr(callee));
            type_args.iter().for_each(|ty| v(Node::Type(ty)));
            args.iter().flatten().for_each(|arg| v(Node::Arg(arg)));
            children.iter().for_each(|block| v(Node::Block(block)));
        }
        ExprKind::Lambda(lambda) => {
            let Lambda {
                params: of, body, ..
            } = &**lambda;
            params(of, v);
            v(Node::Expr(body));
        }
        ExprKind::If(it) => {
            let If {
                cond,
                then,
                or_else,
            } = &**it;
            condition(cond, v);
            v(Node::Block(then));
            or_else.iter().for_each(|block| v(Node::Block(block)));
        }
        ExprKind::Match(it) => {
            let Match { value, arms } = &**it;
            v(Node::Expr(value));
            arms.iter().for_each(|arm| v(Node::Arm(arm)));
        }
        ExprKind::Block(block) | ExprKind::Views(block) => v(Node::Block(block)),
        ExprKind::Quantifier(it) => {
            idents(&it.names, v);
            v(Node::Expr(&it.domain));
            it.filter.iter().for_each(|e| v(Node::Expr(e)));
            v(Node::Expr(&it.body));
        }
        ExprKind::Render(it) => {
            v(Node::Expr(&it.view));
            for (name, value) in &it.with {
                v(Node::Ident(name));
                value.iter().for_each(|e| v(Node::Expr(e)));
            }
            it.at.iter().for_each(|e| v(Node::Expr(e)));
        }
    }
}

fn pattern<'a>(pattern: &'a Pattern, v: Visitor<'_, 'a>) {
    match &pattern.kind {
        PatternKind::Any | PatternKind::Name(_) | PatternKind::Error => {}
        PatternKind::Case { path, name, args } => {
            path.iter().for_each(|path| v(Node::Path(path)));
            v(Node::Ident(name));
            let args = args.iter().flatten();
            args.for_each(|pattern| v(Node::Pattern(pattern)));
        }
        PatternKind::Literal(e) => v(Node::Expr(e)),
        PatternKind::Range { start, end, .. } => {
            v(Node::Expr(start));
            v(Node::Expr(end));
        }
        PatternKind::Tuple(parts) | PatternKind::Or(parts) => {
            parts.iter().for_each(|pattern| v(Node::Pattern(pattern)));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use mosaic_base::FileId;
    use mosaic_check::Project;
    use mosaic_syntax::parse;
    use mosaic_syntax::token::TokenKind;

    use super::*;

    /// Every name of the library is found, except words of the language.
    #[test]
    fn finds_every_name() {
        let project = Project::new();
        let mut left = HashSet::new();
        for file in project.files() {
            let parsed = project.parsed(file);
            let mut names = HashSet::new();
            visit(&parsed.module, &mut |node| {
                names.extend(node.name().map(|(_, span)| span));
            });
            for token in &parsed.tokens {
                let is_name = matches!(token.kind, TokenKind::Ident | TokenKind::StrName);
                // `$name` in a string is an expression without the `$`.
                let start = token.span.start + u32::from(token.kind == TokenKind::StrName);
                let span = Span::new(file, start, token.span.end);
                let text = project.sources().slice(span);
                // `self` among parameters names nothing.
                if is_name && !names.contains(&span) && text != "self" {
                    left.insert(text.to_owned());
                }
            }
        }
        assert_eq!(left, HashSet::new());
    }

    #[test]
    fn finds_the_way_to_a_name() {
        let text = "component A {\n  Row { Button(on click => { save(x + it) }) }\n}\nimport std.ui.{Button}";
        let parsed = parse(FileId(0), text);
        let at = text.find("it)").unwrap() as u32;
        let path = path_to(&parsed.module, Span::new(FileId(0), at, at + 2)).unwrap();
        let kinds: Vec<&str> = path
            .iter()
            .map(|node| match node {
                Node::Item(_) => "item",
                Node::Member(_) => "member",
                Node::Stmt(_) => "stmt",
                Node::Block(_) => "block",
                Node::Arg(_) => "arg",
                Node::Handler(_) => "handler",
                Node::Expr(_) => "expr",
                _ => "?",
            })
            .collect();
        let wanted =
            "item member stmt expr block stmt expr arg handler block stmt expr arg expr expr";
        assert_eq!(kinds.join(" "), wanted);
        assert!(path_to(&parsed.module, Span::new(FileId(0), 0, 9)).is_none());
    }
}
