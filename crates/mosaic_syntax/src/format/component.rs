//! Declarations with members: components, services, gestures and the like, and the rules of styles.

use mosaic_base::Symbol;

use super::walk::Walker;
use crate::ast::{
    ArgKind, Component, Gesture, Member, MemberKind, Platform, Primitive, Service, Spec,
    SpecClauseKind, Style, StyleKind,
};
use crate::token::TokenKind as T;

impl<'a> Walker<'a> {
    pub fn component(&mut self, item: &'a Component) {
        self.modifiers();
        self.tok(T::Component);
        self.space();
        self.any();
        self.generics(&item.generics);
        self.events = self.own_events(&item.members);
        self.body(|w| w.members(&item.members));
        self.events.clear();
    }

    /// The events of a component that only the event can be meant by, wherever their name stands in it.
    fn own_events(&self, members: &[Member]) -> Vec<Symbol> {
        let end = members.last().map_or(0, |last| last.span.end);
        let events = members.iter().filter_map(|member| match &member.kind {
            MemberKind::Event { name, .. } => Some(name.name),
            _ => None,
        });
        let mut events: Vec<Symbol> = events.collect();
        if events.is_empty() {
            return events;
        }
        let kind = |at: usize| self.tokens.get(at).map_or(T::Eof, |t| t.kind);
        for (at, token) in self.tokens.iter().enumerate().skip(self.at) {
            if token.span.start >= end || events.is_empty() {
                break;
            }
            // A parameter or a variable stands in another way than an event that is declared, handled, called or asked for.
            let is_event = match (kind(at - 1), kind(at + 1)) {
                (T::Event | T::On | T::Dot | T::QuestionDot, _) => true,
                (T::Func, _) => false,
                (_, next) => matches!(next, T::LParen | T::EqEq | T::NotEq),
            };
            if !is_event {
                let text = &self.src[token.span.start as usize..token.span.end as usize];
                events.retain(|event| *event != text);
            }
        }
        events
    }

    pub fn service(&mut self, item: &'a Service) {
        self.tok(T::Service);
        self.space();
        self.any();
        if let Some(path) = &item.implements {
            self.space();
            self.tok(T::For);
            self.space();
            self.path(path.parts.len());
        }
        self.body(|w| w.members(&item.members));
    }

    fn members(&mut self, members: &'a [Member]) {
        for (i, member) in members.iter().enumerate() {
            if i > 0 {
                match &members[i - 1].kind {
                    MemberKind::View(stmt) => self.end_stmt(stmt),
                    _ => self.keep_semi(),
                }
            }
            self.part();
            self.member(member);
        }
    }

    fn member(&mut self, member: &'a Member) {
        // A function writes it by itself.
        self.private(member.is_private && !matches!(member.kind, MemberKind::Func(_)));
        match &member.kind {
            MemberKind::Property(param) => {
                self.tok(T::Property);
                self.space();
                self.param(param);
            }
            MemberKind::Event { params, .. } => {
                self.tok(T::Event);
                self.space();
                self.any();
                self.opt(T::Question);
                self.params(params);
            }
            MemberKind::State(decl) => self.decl(decl),
            MemberKind::Computed { decl, .. } => {
                self.modifiers();
                self.decl(decl);
            }
            MemberKind::Open { ty, .. } => {
                self.any();
                self.space();
                self.any();
                self.type_note(Some(ty));
            }
            MemberKind::Consume(names) => {
                self.tok(T::Consume);
                self.space();
                self.names(names);
            }
            MemberKind::Watch { value, needs, body } => {
                self.tok(T::Watch);
                self.space();
                self.expr_indented(value, 2);
                if self.next() == T::Needs {
                    self.needs(needs);
                }
                self.arrow_or_block(body, body.is_bare());
            }
            MemberKind::Mount { needs, body } => {
                self.tok(T::Mount);
                if self.next() == T::Needs {
                    self.needs(needs);
                }
                self.space();
                self.block(body);
            }
            MemberKind::Semantics(args) => {
                self.tok(T::Semantics);
                self.args(args, true);
            }
            MemberKind::Page(args) => {
                self.tok(T::Page);
                self.args(args, true);
            }
            MemberKind::Func(func) => self.func(func),
            MemberKind::Spec(spec) => self.spec(spec),
            MemberKind::View(stmt) => self.stmt(stmt),
        }
    }

    pub fn spec(&mut self, spec: &'a Spec) {
        self.tok(T::Spec);
        self.body(|w| {
            for clause in &spec.clauses {
                w.part();
                w.any();
                w.space();
                match &clause.kind {
                    SpecClauseKind::Given(value) | SpecClauseKind::Assert(value) => {
                        w.expr(value);
                    }
                    SpecClauseKind::Budget(value, on) => {
                        w.expr(value);
                        if let Some(on) = on {
                            w.space();
                            w.tok(T::On);
                            w.space();
                            w.expr(on);
                        }
                    }
                }
            }
        });
    }

    /// `layout` or `draw`
    pub fn primitive(&mut self, item: &'a Primitive) {
        self.any();
        self.space();
        self.any();
        if self.next() == T::LParen {
            self.params(&item.params);
        }
        let (mut funcs, mut specs) = (item.funcs.iter(), item.specs.iter());
        self.body(|w| {
            w.parts(|w| {
                if w.next() == T::Spec {
                    specs.next().map(|spec| w.spec(spec)).is_some()
                } else {
                    funcs.next().map(|func| w.func(func)).is_some()
                }
            });
        });
    }

    pub fn gesture(&mut self, item: &'a Gesture) {
        self.tok(T::Gesture);
        self.space();
        self.any();
        if self.next() == T::LParen {
            self.params(&item.params);
        }
        let (mut members, mut phases) = (item.members.iter(), item.phases.iter());
        self.body(|w| {
            w.parts(|w| {
                if w.next() != T::When {
                    return members.next().map(|member| w.member(member)).is_some();
                }
                let Some(phase) = phases.next() else {
                    return false;
                };
                w.any();
                w.space();
                w.any();
                w.body(|w| {
                    for handler in &phase.handlers {
                        w.part();
                        w.handler(handler);
                    }
                });
                true
            });
        });
    }

    pub fn platform(&mut self, item: &'a Platform) {
        self.tok(T::Platform);
        self.space();
        self.any();
        let mut members = item.members.iter();
        self.body(|w| {
            w.parts(|w| {
                if w.next() != T::Impl {
                    return members.next().map(|member| w.member(member)).is_some();
                }
                w.any();
                w.space();
                w.any();
                w.space();
                w.plain_string();
                true
            });
        });
    }

    // Styles.

    pub fn style(&mut self, style: &'a Style) {
        match &style.kind {
            StyleKind::Use(inner) => self.use_style(inner),
            StyleKind::Set { raw, value, .. } => {
                self.tok(T::Set);
                self.space();
                self.any();
                self.space();
                self.tok(T::Eq);
                if *raw {
                    self.space();
                    self.tok(T::Raw);
                    self.space();
                    self.expr(value);
                } else {
                    self.value(value);
                }
            }
            StyleKind::When { cond, rules } => self.when(cond, rules),
        }
    }

    pub fn when_arg(&mut self, arg: &'a ArgKind) {
        if let ArgKind::When(cond, rules) = arg {
            self.when(cond, rules);
        }
    }

    /// `when a { set b = c }`
    fn when(&mut self, cond: &'a crate::ast::Expr, rules: &'a [Style]) {
        self.tok(T::When);
        self.space();
        self.expr_indented(cond, 2);
        self.space();
        let group = self.open();
        self.row(";", rules, Self::style);
        self.doc.close(group);
    }
}
