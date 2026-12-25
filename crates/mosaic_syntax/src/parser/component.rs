//! Components, services, gestures, platform views, layouts and drawings: everything with members.

use mosaic_base::{Diagnostic, FixStatus, Span};

use super::Parser;
use super::func::{Hiding, Modifiers};
use super::naming::Case;
use super::recover::is_closer;
use crate::ast::{
    Component, Const, Expr, ExprKind, Gesture, Ident, Member, MemberKind, Param, Phase, Platform,
    Primitive, Service, Spec, SpecClause, SpecClauseKind, Type, TypeKind,
};
use crate::token::TokenKind as T;

/// Whose members are being read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    Component,
    Service,
    Gesture,
    Platform,
}

impl Parser<'_> {
    /// `component C<T> { … }`
    pub(super) fn component(&mut self, is_intrinsic: bool) -> Component {
        self.bump();
        let name = self.type_name("`component`", "component");
        let generics = self.generics();
        let mut members = Vec::new();
        if self.at(T::LParen) && self.same_line() {
            self.properties_in_parens(&mut members);
        }
        self.conformance(name);
        self.members("a view, a member such as `state`, or `}`", |p, _| {
            p.member(Owner::Component, &mut members);
        });
        Component {
            is_intrinsic,
            name,
            generics,
            members,
        }
    }

    /// `service s { … }` or `service S for s { … }`
    pub(super) fn service(&mut self) -> Service {
        self.bump();
        let known = self.tok.kind.is_name() && self.same_line();
        let implementation = known && matches!(self.nth(1), T::For | T::Colon);
        let name = if implementation {
            self.type_name("`service`", "service implementation")
        } else if known && self.word().starts_with(char::is_uppercase) {
            // A service that is made where it is needed, such as `TestLog()`, rather than declared by name.
            self.type_name("`service`", "service")
        } else {
            self.name("`service`", Case::Snake, "service")
        };
        let implements = if implementation {
            if self.at(T::Colon) {
                self.colon_for("a service that implements another is written `service A for b`");
            } else {
                self.bump();
            }
            Some(self.path())
        } else {
            None
        };
        let mut members = Vec::new();
        self.members("`state`, `computed`, `func`, `consume` or `}`", |p, _| {
            p.member(Owner::Service, &mut members);
        });
        let leaves_open = |m: &Member| matches!(&m.kind, MemberKind::Func(f) if f.body.is_none() && !f.is_intrinsic);
        if implementation || !members.iter().any(leaves_open) {
            self.need_values(&mut members, implementation);
        }
        Service {
            name,
            implements,
            members,
        }
    }

    /// Reports values that are left open where nothing else is, or in an implementation.
    fn need_values(&mut self, members: &mut [Member], implementation: bool) {
        for member in members {
            let MemberKind::Open {
                is_computed,
                name,
                ty,
            } = &member.kind
            else {
                continue;
            };
            let (is_computed, name, ty) = (*is_computed, *name, ty.clone());
            let word = if is_computed { "computed" } else { "state" };
            let at = ty.span.at_end();
            let mut diagnostic = Diagnostic::error(
                "syntax.missing_value",
                at,
                format!("`{word}` needs a value: `{} = …`", name.name),
            );
            if !implementation {
                diagnostic = diagnostic.note(
                    "a service leaves values to its implementations only if it has a function without a body, too",
                );
            }
            self.report(diagnostic);
            let value = Expr {
                span: at,
                kind: ExprKind::Error,
            };
            let decl = Const {
                name,
                ty: Some(ty),
                value,
            };
            member.kind = match is_computed {
                true => MemberKind::Computed {
                    is_async: false,
                    decl,
                },
                false => MemberKind::State(decl),
            };
        }
    }

    /// `layout L(…) { … }` or `draw D(…) { … }`
    pub(super) fn primitive(&mut self, word: &'static str) -> Primitive {
        self.bump();
        let name = self.type_name(&format!("`{word}`"), word);
        self.no_type_params(&format!("a `{word}`"));
        let after_name = self.prev.span.end;
        let open = self.pos;
        let mut params = self.optional_params();
        // Where another parameter would be written, and what stands before it. Nobody knows without the `)`.
        let place = match self.prev.span {
            last if last.end == after_name => Some((last.end, "(")),
            last => self
                .pair(open)
                .filter(|close| self.tokens[*close].span == last)
                .map(|_| (last.end - 1, if params.is_empty() { "" } else { ", " })),
        };
        let mut properties = Vec::new();
        let mut funcs = Vec::new();
        let mut specs = Vec::new();
        self.members("`func`, `spec` or `}`", |p, _| {
            let docs = p.docs();
            if p.at(T::Property) && p.nth(1).is_word() {
                properties.push(p.property_as_param(docs.is_some(), &mut params));
                return;
            }
            p.member_words(Hiding::Needless);
            if p.at(T::Spec) && p.nth(1) == T::LBrace {
                specs.push(p.spec());
                return;
            }
            let modifiers = p.modifiers(Modifiers::default());
            p.foreign_func_word();
            if p.at(T::Func) || modifiers.start.is_some() {
                let func = p.func(docs, modifiers);
                p.need_body(&func);
                funcs.push(func);
            }
        });
        if !properties.is_empty() {
            self.move_to_params(word, name, place, &properties);
        }
        Primitive {
            name,
            params,
            funcs,
            specs,
        }
    }

    /// `property x: T = e` in a `draw` or `layout`, which is read as a parameter. Gives its place, and whether it must
    /// stay there: it has no name, or is described, which a parameter can't be.
    #[cold]
    fn property_as_param(&mut self, has_docs: bool, params: &mut Vec<Param>) -> (Span, Span, bool) {
        let word = self.tok.span;
        self.bump();
        let start = self.tok.span;
        let name = self.name("`property`", Case::Snake, "property");
        params.push(self.param_rest(false, name));
        if name.name.is_empty() {
            return (word, word.at_end(), true);
        }
        (word, start.to(self.prev.span), has_docs)
    }

    /// Says that what a `draw` or `layout` takes stands in its parentheses.
    #[cold]
    fn move_to_params(
        &mut self,
        word: &str,
        name: Ident,
        place: Option<(u32, &str)>,
        properties: &[(Span, Span, bool)],
    ) {
        let written = properties.iter().map(|p| self.slice(p.1));
        let written: Vec<&str> = written.filter(|p| !p.is_empty()).collect();
        let written = written.join(", ");
        let (at, before) = place.unwrap_or((name.span.end, "("));
        // With what is there already.
        let there = &self.text[name.span.end as usize..at as usize];
        let long = written.contains('\n') || there.contains('\n');
        let shown = match long || written.is_empty() {
            true => "(…)".into(),
            false => format!("{there}{before}{written})"),
        };
        let mut diagnostic = Diagnostic::error(
            "syntax.misplaced",
            properties[0].0,
            format!(
                "what a `{word}` takes stands in its parentheses: `{word} {}{shown}`",
                name.name
            ),
        );
        for (word, ..) in &properties[1..] {
            diagnostic = diagnostic.label(*word, "and this");
        }
        if place.is_some() && properties.iter().all(|p| !p.2) {
            let end = if before == "(" { ")" } else { "" };
            let mut edits = vec![self.edit(at, at, format!("{before}{written}{end}"))];
            for (word, rest, _) in properties {
                // With its line, if nothing else is on it.
                let (mut start, mut end) = (word.start as usize, rest.end as usize);
                let line = self.text[..start].rfind('\n').map_or(0, |n| n + 1);
                let is_alone = self.text[line..start].trim().is_empty()
                    && self.text[end..]
                        .trim_start_matches([' ', '\t', '\r'])
                        .starts_with('\n');
                if is_alone {
                    start = line;
                    end += self.text[end..].find('\n').map_or(0, |n| n + 1);
                }
                edits.push(self.edit(start as u32, end as u32, ""));
            }
            diagnostic = diagnostic.fix_edits(FixStatus::Certain, "move it there", edits);
        }
        self.report(diagnostic);
    }

    pub(super) fn optional_params(&mut self) -> Vec<Param> {
        if self.at(T::LParen) && self.same_line() {
            self.params()
        } else {
            Vec::new()
        }
    }

    /// `gesture G(…) { … }`
    pub(super) fn gesture(&mut self) -> Gesture {
        self.bump();
        let name = self.type_name("`gesture`", "gesture");
        self.no_type_params("a `gesture`");
        let params = self.optional_params();
        let mut members = Vec::new();
        let mut phases = Vec::new();
        self.members("`event`, `state`, `func`, `when` or `}`", |p, _| {
            let has_dot = p.nth(1) == T::Dot && p.same_line_name(2) && p.nth(3) == T::LBrace;
            if p.at(T::When) && (p.same_line_name(1) || has_dot) {
                p.bump();
                if has_dot {
                    let message = "a phase is a name, without a dot in front of it";
                    p.drop_word("syntax.unexpected", message.to_owned(), None);
                }
                phases.push(p.phase());
            } else {
                p.member(Owner::Gesture, &mut members);
            }
        });
        Gesture {
            name,
            params,
            members,
            phases,
        }
    }

    /// `name { on … }`
    fn phase(&mut self) -> Phase {
        let name = self.ident();
        self.declare(name, Case::Snake, "gesture state");
        let mut handlers = Vec::new();
        self.members("`on` or `}`", |p, _| {
            if p.at(T::On) {
                let start = p.tok.span.start;
                p.bump();
                handlers.push(p.handler(start));
            }
        });
        Phase { name, handlers }
    }

    /// `platform P { … }`
    pub(super) fn platform(&mut self) -> Platform {
        self.bump();
        let name = self.type_name("`platform`", "platform view");
        self.no_type_params("a `platform` view");
        let mut members = Vec::new();
        let mut impls = Vec::new();
        self.members("`property`, `event`, `impl` or `}`", |p, _| {
            if p.at(T::Impl) && p.same_line_name(1) {
                p.bump();
                let target = p.ident();
                let class = p.str_lit("the name of the native view in quotes");
                impls.push((target, class));
            } else {
                p.member(Owner::Platform, &mut members);
            }
        });
        Platform {
            name,
            members,
            impls,
        }
    }

    // Members.

    /// Reads a member, or several where one line declares more than one by mistake.
    pub(super) fn member(&mut self, owner: Owner, out: &mut Vec<Member>) {
        let first = self.tok.span;
        let known = out.len();
        self.any_member(owner, out);
        if owner != Owner::Component
            && let Some(member) = out.get(known)
        {
            self.check_owner(owner, &member.kind, first);
        }
    }

    /// Reports a member that only something else can have.
    fn check_owner(&mut self, owner: Owner, kind: &MemberKind, word: Span) {
        let (message, note) = match (owner, kind) {
            (Owner::Component, _)
            | (
                Owner::Service,
                MemberKind::Property(_)
                | MemberKind::State(_)
                | MemberKind::Computed { .. }
                | MemberKind::Open { .. }
                | MemberKind::Consume(_)
                | MemberKind::Watch { .. }
                | MemberKind::Mount { .. }
                | MemberKind::Func(_),
            )
            | (
                Owner::Gesture,
                MemberKind::Event { .. }
                | MemberKind::State(_)
                | MemberKind::Computed { .. }
                | MemberKind::Consume(_)
                | MemberKind::Func(_),
            )
            | (Owner::Platform, MemberKind::Property(_) | MemberKind::Event { .. }) => return,
            (Owner::Service, MemberKind::Event { .. }) => (
                "a service has no events",
                "Components read what has changed from its `state` and `computed` values.",
            ),
            (Owner::Service, _) => (
                "a service has no place on the screen, so this belongs in a component",
                "A service has `property`, `state`, `computed`, `consume`, `watch`, `mount` and `func`.",
            ),
            (Owner::Gesture, MemberKind::Property(_)) => (
                "a gesture takes its settings as parameters",
                "For example `gesture Hold(delay: Duration = 500ms) { … }`.",
            ),
            (Owner::Gesture, _) => (
                "this belongs in a component",
                "A gesture has `event`, `state`, `computed`, `consume`, `func` and `when`.",
            ),
            (Owner::Platform, _) => (
                "this belongs in a component",
                "A platform view has only `property`, `event` and `impl`; a component around it can have the rest.",
            ),
        };
        self.report(Diagnostic::error("syntax.misplaced", word, message).note(note));
    }

    fn any_member(&mut self, owner: Owner, out: &mut Vec<Member>) {
        let docs = self.docs();
        let mut hiding = self.member_words(match owner {
            Owner::Service => Hiding::Open,
            _ => Hiding::Needless,
        });
        let first = out.len();
        if hiding == Hiding::Private && matches!(self.tok.kind, T::Consume | T::Watch | T::Mount) {
            self.private_action();
            hiding = Hiding::Open;
        }
        self.member_after_words(owner, hiding, docs, out);
        if hiding != Hiding::Private {
            return;
        }
        if out.len() == first {
            self.expected("`property`, `state`, `computed` or `func`");
        }
        for member in &mut out[first..] {
            member.is_private = true;
            member.span.start = self.with_private(member.span.start);
        }
    }

    fn member_after_words(
        &mut self,
        owner: Owner,
        hiding: Hiding,
        mut docs: Option<String>,
        out: &mut Vec<Member>,
    ) {
        if matches!(self.tok.kind, T::Ident | T::Watch)
            && self.nth(1) == T::LBrace
            && !self.word().starts_with(char::is_uppercase)
        {
            self.foreign_mount();
        }
        if self.at(T::Async)
            && match self.nth(1) {
                T::Mount => matches!(self.nth(2), T::LBrace | T::Needs),
                T::Watch => self.same_line_name(2),
                _ => false,
            }
        {
            let message = format!("`{}` can wait as it is, without `async`", self.nth_word(1));
            self.drop_word("syntax.modifier", message, None);
        }
        if matches!(
            self.tok.kind,
            T::Ident | T::Var | T::Let | T::Const | T::Render
        ) {
            if owner == Owner::Component && self.body_block(out) {
                return;
            }
            if self.foreign_member(out) {
                return self.end_member(owner);
            }
        }
        let start = self.tok.span.start;
        let before = self.pos;
        match self.tok.kind {
            T::Property if self.declares() => {
                let word = self.tok.kind;
                self.bump();
                let mut from = start;
                loop {
                    let name = self.name("`property`", Case::Snake, "property");
                    let param = self.param_rest(false, name);
                    if param.ty.is_none() && !name.name.is_empty() && !self.quiet() {
                        self.untyped("a property", name, param.default.as_ref());
                    }
                    let kind = MemberKind::Property(param);
                    out.push(self.finish_member(from, &mut docs, kind));
                    if !self.another(word) {
                        break;
                    }
                    from = self.tok.span.start;
                }
            }
            T::Event if self.declares() => {
                self.bump();
                let name = self.name("`event`", Case::Snake, "event");
                let optional = self.eat(T::Question);
                let params = if self.at(T::LParen) && self.same_line() {
                    self.params()
                } else {
                    self.event_without_parens(name);
                    Vec::new()
                };
                let kind = MemberKind::Event {
                    name,
                    optional,
                    params,
                };
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::State if self.declares() => {
                let word = self.tok.kind;
                self.bump();
                let mut from = start;
                loop {
                    let name = self.name("`state`", Case::Snake, "state");
                    let kind = match self.type_note() {
                        Some(ty) if self.is_open(owner, name, &ty) => MemberKind::Open {
                            is_computed: false,
                            name,
                            ty,
                        },
                        ty => MemberKind::State(self.initial(name, ty, "`state`")),
                    };
                    out.push(self.finish_member(from, &mut docs, kind));
                    if !self.another(word) {
                        break;
                    }
                    from = self.tok.span.start;
                }
            }
            T::Computed if self.declares() => {
                let kind = self.computed_member(owner, false);
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Async if self.nth(1) == T::Computed => {
                self.bump();
                let kind = self.computed_member(owner, true);
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Consume if self.nth(1) == T::LBrace && self.at_member() => {
                self.bump();
                let kind = MemberKind::Consume(self.consumed_in_braces());
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Consume if self.declares() => {
                self.bump();
                let mut names = Vec::new();
                loop {
                    if !self.tok.kind.is_name() {
                        self.expected("the name of a service or context");
                        break;
                    }
                    names.push(self.ident());
                    if self.at(T::Dot) && self.same_line_name(1) {
                        self.consumed_member(&mut names);
                    } else if self.at(T::As) && self.same_line_name(1) {
                        self.consumed_as();
                    }
                    if !self.eat(T::Comma) {
                        break;
                    }
                }
                let kind = MemberKind::Consume(names);
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Watch if self.at_prefix() => {
                self.bump();
                let from = self.tok.span.start;
                let mut value = self.watched("`watch`");
                if self.prev.kind == T::RParen {
                    value = self.without_old_value(value);
                }
                if self.at(T::Comma) && self.same_line() {
                    value = self.watch_several(value, from);
                }
                let needs = self.optional_needs();
                let body = if self.eat(T::FatArrow) {
                    self.arrow_body().0
                } else {
                    self.beside(Self::block)
                };
                let kind = MemberKind::Watch { value, needs, body };
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Mount if matches!(self.nth(1), T::LBrace | T::Needs) => {
                self.bump();
                let needs = self.optional_needs();
                let body = self.beside(Self::block);
                let kind = MemberKind::Mount { needs, body };
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Semantics if self.nth(1) == T::LBrace && self.at_member() => {
                let message =
                    "what `semantics` says stands in parentheses: `semantics(label: \"…\")`";
                self.report(Diagnostic::error("syntax.argument", self.tok.span, message));
                self.bump();
                self.skip_one();
            }
            T::Semantics if self.at_member() => {
                self.bump();
                let args = self.args();
                let kind = MemberKind::Semantics(args);
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Spec if self.nth(1) == T::LBrace => {
                let spec = self.spec();
                let kind = MemberKind::Spec(spec);
                out.push(self.finish_member(start, &mut docs, kind));
            }
            T::Func | T::Async | T::Static | T::Const | T::Mutating | T::Pure | T::Intrinsic
                if self.at_func() =>
            {
                let modifiers = self.modifiers(Modifiers {
                    hiding,
                    ..Modifiers::default()
                });
                let is_private = modifiers.hiding == Hiding::Private;
                self.foreign_func_word();
                let func = self.func(docs.clone(), modifiers);
                if owner != Owner::Service {
                    self.need_body(&func);
                }
                let kind = MemberKind::Func(func);
                let mut member = self.finish_member(start, &mut docs, kind);
                member.is_private = is_private;
                out.push(member);
            }
            // In a component, a word alone is the name of a value.
            T::Property | T::Event | T::State | T::Computed | T::Consume
                if owner != Owner::Component && self.word_alone() =>
            {
                let word = self.tok.kind.describe();
                self.bump();
                self.expected(&format!("a name after {word}"));
                return;
            }
            kind if kind.is_name() && self.nth(1) == T::Colon && self.at_untyped_member() => {
                self.member_without_word(owner);
                let name = self.ident();
                self.declare(name, Case::Snake, "property");
                let kind = if matches!(owner, Owner::Component | Owner::Platform) {
                    MemberKind::Property(self.param_rest(false, name))
                } else {
                    MemberKind::State(self.binding(name, "`state`"))
                };
                out.push(self.finish_member(start, &mut docs, kind));
            }
            _ if owner == Owner::Component => {
                if self.at(T::Return) && !self.nth_token(1).newline_before {
                    self.returned_view();
                }
                if let Some(stmt) = self.one_stmt() {
                    out.push(Member {
                        docs,
                        is_private: false,
                        span: stmt.span,
                        kind: MemberKind::View(stmt),
                    });
                }
                self.after_view_in_parens();
                return;
            }
            _ => return,
        }
        if self.pos > before {
            self.end_member(owner);
        }
    }

    fn finish_member(&self, start: u32, docs: &mut Option<String>, kind: MemberKind) -> Member {
        Member {
            docs: docs.take(),
            is_private: false,
            span: self.span_from(start),
            kind,
        }
    }

    /// Whether a value is left open here: `state s: T` in a service.
    fn is_open(&self, owner: Owner, name: Ident, ty: &Type) -> bool {
        owner == Owner::Service
            && !name.name.is_empty()
            && !matches!(ty.kind, TypeKind::Error)
            && !matches!(self.tok.kind, T::Eq | T::LBrace)
            && !self.quiet()
    }

    fn computed_member(&mut self, owner: Owner, is_async: bool) -> MemberKind {
        self.bump();
        let name = self.name("`computed`", Case::Snake, "computed value");
        let ty = self.type_note();
        match ty {
            Some(ty) if !is_async && self.is_open(owner, name, &ty) => MemberKind::Open {
                is_computed: true,
                name,
                ty,
            },
            ty => MemberKind::Computed {
                is_async,
                decl: self.initial(name, ty, "`computed`"),
            },
        }
    }

    /// At a contextual keyword: true when a declaration follows rather than an expression.
    pub(super) fn declares(&self) -> bool {
        let next = self.nth_token(1);
        !next.newline_before
            && (next.kind.is_name()
                || (next.kind.is_keyword() && matches!(self.nth(2), T::Colon | T::Eq | T::LParen)))
    }

    /// At `property` and the like with nothing after it, as while typing.
    fn word_alone(&self) -> bool {
        let next = self.nth_token(1);
        next.newline_before || is_closer(next.kind)
    }

    /// At `func` or modifiers in front of it.
    pub(super) fn at_func(&self) -> bool {
        // There are six modifiers; a long row of them is something else.
        if self.at(T::Const) {
            return self.at_const_func();
        }
        let mut n = 0;
        while n < 8
            && matches!(
                self.nth(n),
                T::Async | T::Static | T::Const | T::Mutating | T::Pure | T::Intrinsic
            )
            && self.nth(n + 1).is_word()
            && !self.nth_token(n + 1).newline_before
        {
            n += 1;
        }
        self.nth(n) == T::Func || (n > 0 && self.func_word_at(n))
    }

    fn optional_needs(&mut self) -> Vec<Ident> {
        if self.at(T::Needs) {
            self.needs()
        } else {
            Vec::new()
        }
    }

    /// Checks that a member is followed by a new line or something that may share the line.
    fn end_member(&mut self, owner: Owner) {
        let kind = self.tok.kind;
        if kind == T::Comma && self.thousands() {
            return self.end_member(owner);
        }
        if kind == T::Comma || self.at_member() {
            return;
        }
        // Without views, whatever else follows is a mistake of its own.
        if owner != Owner::Component && (kind.is_keyword() || kind.is_contextual()) {
            return;
        }
        self.end_stmt();
    }

    /// At the first token of a member of a component that isn't a view.
    fn at_member(&self) -> bool {
        match self.tok.kind {
            T::Consume if self.nth(1) == T::LBrace => !self.nth_token(1).newline_before,
            T::Property | T::Event | T::State | T::Computed | T::Consume => self.declares(),
            T::Watch => self.at_prefix(),
            T::Mount => matches!(self.nth(1), T::LBrace | T::Needs),
            T::Semantics => {
                matches!(self.nth(1), T::LParen | T::LBrace) && !self.nth_token(1).newline_before
            }
            T::Spec => self.nth(1) == T::LBrace,
            T::Async if self.nth(1) == T::Computed => true,
            T::Func | T::Async | T::Static | T::Const | T::Mutating | T::Pure | T::Intrinsic => {
                self.at_func()
            }
            _ => false,
        }
    }

    /// `consume a.size`, at the dot. `names` ends with the `a`.
    #[cold]
    fn consumed_member(&mut self, names: &mut Vec<Ident>) {
        let Some(module) = names.pop() else {
            return;
        };
        self.bump();
        let name = self.ident();
        let message = format!(
            "`consume` takes the name of a context: `import {}.{{{}}}`, and then `consume {}`",
            module.name, name.name, name.name
        );
        let span = module.span.to(name.span);
        self.report(Diagnostic::error("syntax.expected", span, message).fix(
            FixStatus::Likely,
            format!("write `{}`", name.name),
            module.span.to(name.span),
            name.name.to_string(),
        ));
        names.push(name);
    }

    // Specs.

    /// `spec { given … assert … budget … }`
    pub(super) fn spec(&mut self) -> Spec {
        let start = self.tok.span.start;
        self.bump();
        let mut clauses = Vec::new();
        self.members("`given`, `assert`, `budget` or `}`", |p, _| {
            let mut start = p.tok.span.start;
            let word = p.tok.kind.describe();
            let kind = match p.tok.kind {
                T::Given => {
                    p.bump();
                    let mut value = p.expr_after(word);
                    while p.at(T::Comma) && p.same_line() && !p.quiet() {
                        clauses.push(SpecClause {
                            span: p.span_from(start),
                            kind: SpecClauseKind::Given(value),
                        });
                        p.second_given();
                        start = p.tok.span.start;
                        value = p.expr_after("`,`");
                        // A missing value stands right after the comma.
                        start = start.min(value.span.start);
                    }
                    SpecClauseKind::Given(value)
                }
                T::Assert => {
                    p.bump();
                    SpecClauseKind::Assert(p.expr_after(word))
                }
                T::Expect => {
                    p.keyword_mistake(p.tok.span, "assert");
                    p.bump();
                    SpecClauseKind::Assert(p.expr_after("`assert`"))
                }
                T::Budget => {
                    p.bump();
                    let limit = p.expr_after(word);
                    let on = p.at(T::On).then(|| {
                        p.bump();
                        p.expr_after("`on`")
                    });
                    SpecClauseKind::Budget(limit, on)
                }
                _ => return,
            };
            clauses.push(SpecClause {
                span: p.span_from(start),
                kind,
            });
        });
        Spec {
            span: self.span_from(start),
            clauses,
        }
    }

    // Mistakes.

    /// At the `,` of `given a, b`.
    #[cold]
    fn second_given(&mut self) {
        let comma = self.tok.span;
        self.bump();
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.separator",
                comma,
                "each `given` names one condition",
            )
            .fix(
                FixStatus::Certain,
                "write `given` before each",
                comma,
                "; given",
            ),
        );
    }

    /// `component C(title: string) { … }`
    #[cold]
    pub(super) fn properties_in_parens(&mut self, members: &mut Vec<Member>) {
        let from = self.prev.span.end;
        let open = self.tok.span;
        let mut lines = String::new();
        let mut complete = true;
        let mut destructured = false;
        let known = self.diagnostics.len();
        self.list("a property", |p| {
            let start = p.tok.span.start;
            if p.at(T::LBrace) || (p.word() == "props" && !matches!(p.nth(1), T::Colon)) {
                // `({ title, size }: Props)` or `(props)`, from React.
                destructured = true;
                p.skip_one();
                if p.eat(T::Colon) {
                    if p.at(T::LBrace) {
                        p.skip_one();
                    } else if p.starts_type() {
                        p.ty();
                    }
                }
                return Some(());
            }
            let param = p.param()?;
            complete &= param.ty.is_some();
            let span = p.span_from(start);
            let kind = if let Some((event, text)) = p.callback_property(&param) {
                lines.push_str(&text);
                event
            } else {
                lines.push_str("\n  property ");
                lines.push_str(&p.param_text(&param));
                MemberKind::Property(param)
            };
            members.push(Member {
                is_private: false,
                docs: None,
                span,
                kind,
            });
            Some(())
        });
        if self.quiet() {
            return;
        }
        self.only_params_changed(known);
        let end = self.prev.span.end;
        if self.same_line() && matches!(self.tok.kind, T::Arrow | T::Colon) {
            self.component_result();
        }
        if members.is_empty() && !destructured {
            let edit = self.edit(from, end, "");
            return self.component_edit(
                open,
                "a component has no parentheses after its name",
                edit,
            );
        }
        let mut diagnostic = Diagnostic::error(
            "syntax.component",
            open,
            "a component declares its properties inside its braces: `property title: string`",
        );
        if destructured {
            let edit = self.edit(from, end, "");
            diagnostic = diagnostic
                .note("Afterwards the name of the property is used directly: `Text(title)`.")
                .fix_edits(FixStatus::Likely, "remove the parentheses", vec![edit]);
        } else if self.at(T::LBrace) && complete {
            if !self.nth_token(1).newline_before && self.nth(1) != T::RBrace {
                lines.push_str("\n ");
            }
            let brace = self.tok.span.end;
            let edits = vec![self.edit(from, end, ""), self.edit(brace, brace, lines)];
            diagnostic =
                diagnostic.fix_edits(FixStatus::Certain, "move them into the braces", edits);
        }
        self.report(diagnostic);
    }

    /// `event save`
    #[cold]
    fn event_without_parens(&mut self, name: Ident) {
        if name.name.is_empty() || self.quiet() {
            return;
        }
        if self.at(T::Colon) && self.same_line() {
            // `event change: string` or `event change: (string) -> void`
            self.structural(|p| {
                Diagnostic::error(
                    "syntax.event",
                    p.tok.span,
                    format!(
                        "an event lists its parameters: `event {}(value: T)`",
                        name.name
                    ),
                )
            });
            self.skip_line();
            return;
        }
        let at = self.missing();
        self.report(
            Diagnostic::error(
                "syntax.event",
                name.span,
                format!("an event has parentheses: `event {}()`", name.name),
            )
            .fix(FixStatus::Certain, "add `()`", at, "()"),
        );
    }

    /// `property a: int, b: int`, at `,`: consumes it when another declaration follows.
    fn another(&mut self, word: T) -> bool {
        if !(self.at(T::Comma)
            && self.same_line()
            && self.same_line_name(1)
            && matches!(self.nth(2), T::Colon | T::Eq))
        {
            return false;
        }
        let word = word.text().unwrap_or_default();
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.declaration",
                span,
                format!("each `{word}` declares one name"),
            )
            .fix(
                FixStatus::Certain,
                format!("start another `{word}`"),
                span,
                format!("; {word}"),
            ),
        );
        self.bump();
        true
    }

    /// A value after `watch`, where `=>` starts what to do and never a lambda.
    fn watched(&mut self, after: &str) -> crate::ast::Expr {
        let ctx = super::Ctx {
            head: true,
            guard: true,
            key: false,
            ..self.ctx
        };
        self.beside(|p| p.within(ctx, |p| p.expr_after(after)))
    }

    /// `watch a, b { … }`, at `,`.
    #[cold]
    fn watch_several(&mut self, first: crate::ast::Expr, start: u32) -> crate::ast::Expr {
        let mut parts = vec![first];
        while self.eat(T::Comma) {
            parts.push(self.watched("`,`"));
        }
        let end = self.prev.span.end;
        let edits = vec![self.edit(start, start, "("), self.edit(end, end, ")")];
        let span = self.span_from(start);
        self.report(
            Diagnostic::error(
                "syntax.watch",
                span,
                "several values are watched together as `watch (a, b)`",
            )
            .fix_edits(FixStatus::Certain, "add parentheses", edits),
        );
        crate::ast::Expr {
            span,
            kind: crate::ast::ExprKind::Tuple(parts),
        }
    }

    /// `name: other` where `name for other` is meant, at `:`.
    #[cold]
    pub(super) fn colon_for(&mut self, message: &str) {
        let span = self.tok.span;
        let edit = self.edit(self.prev.span.end, span.end, " for");
        self.report(
            Diagnostic::error("syntax.for_colon", span, message).fix_edits(
                FixStatus::Certain,
                "write `for`",
                vec![edit],
            ),
        );
        self.bump();
    }
}
