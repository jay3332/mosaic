//! Views written as in React, SwiftUI and other frameworks.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span};

use super::super::Parser;
use super::super::args::foreign_event;
use super::super::component::Owner;
use super::super::func::Modifiers;
use super::super::naming::to_snake;
use super::super::recover::is_closer;
use super::decl::PRIVATE_WORDS;
use super::func::FUNC_WORDS;
use crate::ast::{
    Component, Const, Expr, ExprKind, Ident, Member, MemberKind, Param, Type, TypeKind,
};
use crate::token::{Token, TokenKind as T};

/// Bases that make a class a view.
const VIEW_BASES: &[&str] = &[
    "View",
    "Component",
    "PureComponent",
    "StatelessWidget",
    "StatefulWidget",
    "Widget",
    "UIView",
    "UIViewController",
    "LitElement",
    "HTMLElement",
];

/// Keywords that start a member of a component.
const MEMBERS: &[T] = &[
    T::Property,
    T::Event,
    T::State,
    T::Computed,
    T::Consume,
    T::Watch,
    T::Func,
    T::Let,
];

/// True for words that name a base class of views.
pub(super) fn is_view_base(word: &str) -> bool {
    VIEW_BASES.contains(&word)
}

impl Parser<'_> {
    // Functions that are views, from React, Compose and others.

    /// Reads a function or constant that holds a view as a component.
    #[inline]
    pub(in super::super) fn component_as_value(
        &mut self,
        modifiers: Modifiers,
    ) -> Option<Component> {
        if !matches!(
            self.tok.kind,
            T::Ident | T::Func | T::Const | T::Let | T::Var
        ) || !self.same_line_name(1)
            || !self.nth_word(1).starts_with(char::is_uppercase)
        {
            return None;
        }
        if self.at_function_component(modifiers) {
            Some(self.function_component())
        } else if self.at_arrow_component() {
            Some(self.arrow_component())
        } else {
            None
        }
    }

    /// At `func` or a foreign word for it: true for `function Card(…) { return <Text>…` and the like.
    fn at_function_component(&mut self, modifiers: Modifiers) -> bool {
        if modifiers.is_intrinsic
            || !(self.at(T::Func) || self.func_word_at(0))
            || self.nth(2) != T::LParen
        {
            return false;
        }
        let Some(close) = self.pair(self.pos + 2) else {
            return false;
        };
        // A `{` after `=` or on a later line is of something else, such as the next item.
        let is_head = |t: &&Token| t.kind != T::Eq && (t.kind == T::LBrace || !t.newline_before);
        let brace = self.tokens[close + 1..]
            .iter()
            .take(16)
            .take_while(is_head)
            .position(|t| t.kind == T::LBrace)
            .map(|i| close + 1 + i);
        brace.is_some_and(|brace| self.shows_views(brace))
    }

    /// `const Card = (…) => { return <Text>…`
    fn at_arrow_component(&mut self) -> bool {
        if !(self.nth(2) == T::Eq && self.nth(3) == T::LParen) {
            return false;
        }
        let Some(close) = self.pair(self.pos + 3) else {
            return false;
        };
        let kind = |i: usize| self.tokens.get(i).map_or(T::Eof, |t| t.kind);
        if kind(close + 1) != T::FatArrow {
            return false;
        }
        match kind(close + 2) {
            T::LBrace => self.shows_views(close + 2),
            T::LParen => self.is_view(close + 3),
            _ => self.is_view(close + 2),
        }
    }

    /// True for `<` or `Name(` or `Name {`.
    fn is_view(&self, i: usize) -> bool {
        let (Some(first), Some(second)) = (self.tokens.get(i), self.tokens.get(i + 1)) else {
            return false;
        };
        match first.kind {
            T::Lt => first.span.end == second.span.start,
            kind => {
                kind.is_name()
                    && matches!(second.kind, T::LParen | T::LBrace)
                    && self.slice(first.span).starts_with(char::is_uppercase)
            }
        }
    }

    /// True when the braces at `open` directly hold or return a view.
    fn shows_views(&mut self, open: usize) -> bool {
        // One that isn't closed would reach to the end of the file, and so would the next.
        let last = self.tokens.len() - 1;
        let close = self.pair(open).unwrap_or(last.min(open + 256));
        let mut depth = 0u32;
        for i in open + 1..close {
            let token = self.tokens[i];
            match token.kind {
                T::LBrace | T::LParen | T::LBracket => depth += 1,
                T::RBrace | T::RParen | T::RBracket => depth = depth.saturating_sub(1),
                T::Return if depth == 0 => {
                    let inner = i + 1 + usize::from(self.tokens[i + 1].kind == T::LParen);
                    return self.is_view(inner) && self.tokens[inner].kind == T::Lt;
                }
                _ if depth == 0 && token.newline_before && self.is_view(i) => return true,
                _ => {}
            }
        }
        false
    }

    /// `function Card(title: string) { … }`, at its first word.
    #[cold]
    fn function_component(&mut self) -> Component {
        self.view_type();
        self.component(false)
    }

    /// `const Card = (…) => …`, at `const`.
    #[cold]
    fn arrow_component(&mut self) -> Component {
        self.view_type();
        self.bump();
        let name = self.type_name("`component`", "component");
        let sign = self.tok.span;
        let edit = self.edit(self.prev.span.end, sign.end, "");
        let mut members = Vec::new();
        self.component_edit(sign, "", edit);
        self.bump();
        self.properties_in_parens(&mut members);
        let arrow = self.tok.span;
        self.bump();
        if self.at(T::LBrace) {
            let edit = self.edit(self.prev.span.start, self.tok.span.start, "");
            self.component_edit(arrow, "", edit);
            self.members("a view, a member such as `state`, or `}`", |p, _| {
                p.member(Owner::Component, &mut members);
            });
        } else {
            let edit = self.edit(arrow.start, arrow.end, "{");
            self.component_edit(arrow, "", edit);
            if self.at(T::LParen) {
                for edit in self.view_in_parens() {
                    self.component_edit(arrow, "", edit);
                }
            }
            if let Some(stmt) = self.one_stmt() {
                members.push(Member {
                    is_private: false,
                    docs: None,
                    span: stmt.span,
                    kind: MemberKind::View(stmt),
                });
            }
            self.after_view_in_parens();
            let end = self.prev.span.end;
            let edit = self.edit(end, end, " }");
            self.component_edit(arrow, "", edit);
        }
        Component {
            is_intrinsic: false,
            name,
            generics: Vec::new(),
            members,
        }
    }

    /// Adds to the fix that makes a component of the current item, or reports `message` when there is none yet.
    #[cold]
    pub(in super::super) fn component_edit(&mut self, span: Span, message: &str, edit: Edit) {
        self.grouped(
            self.recovery.item,
            Diagnostic::error("syntax.component", span, message).fix_edits(
                FixStatus::Certain,
                "remove it",
                vec![edit],
            ),
        );
    }

    /// `onClick: () -> Unit` among the properties: an event, with the line that declares it.
    #[cold]
    pub(in super::super) fn callback_property(
        &mut self,
        param: &Param,
    ) -> Option<(MemberKind, String)> {
        let Some(Type {
            kind: TypeKind::Func { params: types, .. },
            ..
        }) = &param.ty
        else {
            return None;
        };
        let event = foreign_event(self.slice(param.name.span))?;
        // Its name will be another one.
        self.naming.forget(param.name);
        let types: Vec<&str> = types.iter().map(|t| self.slice(t.span)).collect();
        let list = match types.as_slice() {
            [one] => format!("value: {one}"),
            _ => {
                let named = types.iter().enumerate();
                let named: Vec<String> =
                    named.map(|(i, t)| format!("value{}: {t}", i + 1)).collect();
                named.join(", ")
            }
        };
        let text = format!("\n  event {event}({list})");
        let name = Ident {
            name: event.as_str().into(),
            span: param.name.span,
        };
        let kind = MemberKind::Event {
            name,
            optional: false,
            params: Vec::new(),
        };
        Some((kind, text))
    }

    /// `-> Element` or `: JSX.Element` after the parameters of a component.
    #[cold]
    pub(in super::super) fn component_result(&mut self) {
        let from = self.prev.span.end;
        let sign = self.tok.span;
        self.bump();
        if self.word_in(&["some", "impl"]) || self.at(T::Impl) {
            self.bump();
        }
        if self.starts_type() {
            self.ty();
        }
        let edit = self.edit(from, self.prev.span.end, "");
        self.component_edit(sign, "a component has no result type", edit);
    }

    /// `return View()` or `return ( … )` in a component, at `return`.
    #[cold]
    pub(in super::super) fn returned_view(&mut self) {
        let span = self.tok.span;
        let end = self.nth_token(1).span.start;
        let newline = self.tok.newline_before;
        let mut edits = vec![self.edit(span.start, end, "")];
        self.bump();
        if self.at(T::LParen) && self.is_view(self.pos + 1) {
            edits.extend(self.view_in_parens());
        }
        self.tok.newline_before |= newline;
        self.report(
            Diagnostic::error(
                "syntax.keyword",
                span,
                "a component shows its views directly, without `return`",
            )
            .fix_edits(FixStatus::Certain, "remove `return`", edits),
        );
    }

    /// At `(` around a single view: passes it and gives the edits that remove both parentheses.
    fn view_in_parens(&mut self) -> Vec<Edit> {
        let Some(close) = self.pair(self.pos) else {
            return Vec::new();
        };
        let last = self.tokens[close].span;
        let mut start = self.tok.span.start;
        // The space before it was removed with `return`, and that after it is the new one.
        let mut end = self.nth_token(1).span.start;
        if self.prev.kind != T::Return {
            start = self.prev.span.end;
            end = self.tok.span.end;
        }
        let mut from = last.start;
        while self.text[..from as usize].ends_with([' ', '\n', '\t', '\r']) {
            from -= 1;
        }
        self.recovery.view_end = Some(close);
        self.bump();
        vec![self.edit(start, end, ""), self.edit(from, last.end, "")]
    }

    /// Passes the `)` that belongs to the last [`Self::view_in_parens`].
    #[inline]
    pub(in super::super) fn after_view_in_parens(&mut self) {
        if self.recovery.view_end.take() == Some(self.pos) {
            self.bump();
        }
    }

    /// At `title: string` in a component, without `property`.
    pub(in super::super) fn at_untyped_member(&self) -> bool {
        if !(self.tok.kind.is_name() && self.nth(1) == T::Colon) || self.nth_token(1).newline_before
        {
            return false;
        }
        let ty = self.nth_word(2);
        super::func::is_type_name(ty)
            && self.scan_type(self.pos + 2, 0).is_some_and(|end| {
                let after = self.tokens[end];
                after.newline_before
                    || is_closer(after.kind)
                    || matches!(after.kind, T::Eq | T::Semi)
            })
    }

    #[cold]
    pub(in super::super) fn member_without_word(&mut self, owner: Owner) {
        let span = self.tok.span;
        let kind = match owner {
            Owner::Component | Owner::Platform => T::Property,
            Owner::Service | Owner::Gesture => T::State,
        };
        let word = kind.text().unwrap_or_default();
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.declaration",
                span,
                format!("`{}` is declared with `{word}`", self.word()),
            )
            .fix(
                FixStatus::Likely,
                format!("add `{word}`"),
                span.at_start(),
                format!("{word} "),
            )
            .note("A `property` is given from outside, a `state` is remembered inside."),
        );
    }

    /// `X: View {`, `X extends React.Component {`, from the word before the name.
    pub(super) fn extends_view(&self) -> bool {
        self.tokens[self.pos + 2..]
            .iter()
            .take(12)
            .take_while(|t| !matches!(t.kind, T::LBrace | T::Eof))
            .any(|t| t.kind.is_name() && VIEW_BASES.contains(&self.slice(t.span)))
    }

    /// At `struct` or `class` of a view: reads it as `component`. True when it is one.
    pub(in super::super) fn struct_view(&mut self) -> bool {
        let view = self.nth(2) == T::Colon && self.extends_view();
        if view {
            self.view_type();
        }
        view
    }

    #[cold]
    pub(super) fn view_type(&mut self) {
        let span = self.tok.span;
        self.grouped(
            self.recovery.item,
            Diagnostic::error(
                "syntax.component",
                span,
                format!("a view is written `component {} {{ … }}`", self.nth_word(1)),
            )
            .fix(FixStatus::Certain, "make it a component", span, "component"),
        );
        self.tok.kind = T::Component;
    }

    /// `@State private var x`, from Swift, and similar. True when it was read as a member word.
    #[cold]
    pub(super) fn property_wrapper(&mut self) -> bool {
        let start = self.tok.span.start;
        let word = self.nth_word(1);
        let (kind, note) = match word {
            "State" | "StateObject" | "Published" | "state" | "observable" => (T::State, None),
            "Prop" | "Input" | "Property" | "property" => (T::Property, None),
            "Binding" => (
                T::Property,
                Some("To let the parent bind it, also declare `event change(value: T)`."),
            ),
            _ => return false,
        };
        let mut n = 2;
        while self.nth(n) == T::Ident && PRIVATE_WORDS.contains(&self.nth_word(n)) {
            n += 1;
        }
        let mut last = n - 1;
        if matches!(self.nth(n), T::Var | T::Let) {
            last = n;
            n += 1;
        }
        if !self.nth(n).is_name() {
            return false;
        }
        for _ in 0..last {
            self.bump();
        }
        let span = Span::new(self.file, start, self.tok.span.end);
        let better = kind.text().unwrap_or_default();
        let mut diagnostic = Diagnostic::error(
            "syntax.attribute",
            span,
            format!("`{}` is written `{better}`", self.slice(span)),
        )
        .fix(
            if note.is_some() {
                FixStatus::Likely
            } else {
                FixStatus::Certain
            },
            format!("write `{better}`"),
            span,
            better,
        );
        if let Some(note) = note {
            diagnostic = diagnostic.note(note);
        }
        self.report(diagnostic);
        self.tok.kind = kind;
        true
    }

    /// `var body: some View { … }`, `render() { … }` and `body { … }`: reads what is inside as members.
    pub(in super::super) fn body_block(&mut self, out: &mut Vec<Member>) -> bool {
        let word = |n: usize| self.nth_word(n);
        let open = match self.tok.kind {
            T::Var
                if word(1) == "body"
                    && self.nth(2) == T::Colon
                    && word(3) == "some"
                    && self.nth(5) == T::LBrace =>
            {
                5
            }
            T::Render
                if self.nth(1) == T::LParen
                    && self.nth(2) == T::RParen
                    && self.nth(3) == T::LBrace =>
            {
                3
            }
            T::Ident
                if matches!(self.word(), "body" | "view" | "template" | "content")
                    && self.nth(1) == T::LBrace =>
            {
                1
            }
            _ => return false,
        };
        let start = self.tok.span;
        for _ in 0..open {
            self.bump();
        }
        let head = start.to(self.prev.span);
        let brace = self.tok.span;
        self.members("a view, a member such as `state`, or `}`", |p, _| {
            p.member(Owner::Component, out);
        });
        let close = self.prev;
        if close.kind == T::RBrace {
            let edits = vec![
                self.edit(start.start, brace.end, ""),
                self.edit(close.span.start, close.span.end, ""),
            ];
            self.report(
                Diagnostic::error(
                    "syntax.component",
                    head,
                    "a component shows its views directly in its braces",
                )
                .fix_edits(FixStatus::Certain, "remove what is around them", edits),
            );
        }
        true
    }

    /// Words that start a member of a component elsewhere, at a word or `var`, `let`, `const`.
    #[cold]
    pub(in super::super) fn foreign_member(&mut self, out: &mut Vec<Member>) -> bool {
        match self.tok.kind {
            T::Const | T::Let | T::Var if self.nth(1) == T::LBracket => {
                return self.use_state(out);
            }
            T::Var if self.nth(1).is_name() => {
                let span = self.tok.span;
                self.report(
                    Diagnostic::error(
                        "syntax.keyword",
                        span,
                        "what a component remembers is declared with `state`",
                    )
                    .fix(FixStatus::Certain, "write `state`", span, "state"),
                );
                self.tok.kind = T::State;
            }
            T::Let if self.nth(1).is_name() && self.nth(2) == T::Colon => {
                let end = self.scan_type(self.pos + 3, 0);
                if end.is_some_and(|end| {
                    let after = self.tokens[end];
                    after.kind != T::Eq
                        && (after.newline_before || is_closer(after.kind) || after.kind == T::Semi)
                }) {
                    let span = self.tok.span;
                    self.report(
                        Diagnostic::error(
                            "syntax.keyword",
                            span,
                            "what a component is given is declared with `property`",
                        )
                        .fix(
                            FixStatus::Certain,
                            "write `property`",
                            span,
                            "property",
                        ),
                    );
                    self.tok.kind = T::Property;
                }
            }
            T::Ident if self.same_line_name(1) => {
                let after = self.nth(2);
                let kind = match self.word() {
                    word if FUNC_WORDS.contains(&word) => T::Func,
                    "prop" | "props" | "param" | "attr" | "input" if after == T::Colon => {
                        T::Property
                    }
                    "signal" | "output" | "emit" | "emits" if after == T::LParen => T::Event,
                    "signal" | "mutable" | "reactive" | "ref"
                        if matches!(after, T::Colon | T::Eq) =>
                    {
                        T::State
                    }
                    "derived" | "memo" | "get" if matches!(after, T::Colon | T::Eq) => T::Computed,
                    "inject" | "uses" | "requires" => T::Consume,
                    _ => {
                        self.misspelled(MEMBERS);
                        return false;
                    }
                };
                self.read_as(kind);
            }
            _ => {}
        }
        false
    }

    /// `const [x, set_x] = useState(0)`, from React.
    #[cold]
    fn use_state(&mut self, out: &mut Vec<Member>) -> bool {
        let shape = [
            (2, T::Ident),
            (3, T::Comma),
            (4, T::Ident),
            (5, T::RBracket),
            (6, T::Eq),
        ];
        if !shape.iter().all(|(n, kind)| self.nth(*n) == *kind) {
            return false;
        }
        let call = self.tokens[self.pos + 7..]
            .iter()
            .take(6)
            .position(|t| t.kind == T::LParen)
            .filter(|n| {
                self.nth_word(7 + n - 1).starts_with("use") || self.nth_word(7 + n - 1) == "ref"
            });
        let Some(call) = call else {
            return false;
        };
        let start = self.tok.span;
        self.bump();
        self.bump();
        let name = self.ident();
        for _ in 0..call + 4 {
            self.bump();
        }
        let mut values = self.list("a value", |p| p.starts_operand().then(|| p.expr()));
        let value = if values.is_empty() {
            Expr {
                span: self.missing(),
                kind: ExprKind::None,
            }
        } else {
            values.swap_remove(0)
        };
        let better = to_snake(name.name.as_str());
        let text = if value.span.is_empty() {
            "none"
        } else {
            self.slice(value.span)
        };
        let text = format!("state {better} = {text}");
        let span = self.span_from(start.start);
        self.report(
            Diagnostic::error(
                "syntax.component",
                span,
                format!("a component remembers a value with `state {better} = …`"),
            )
            .note(format!("Change it by assigning: `{better} = …`."))
            .fix(
                FixStatus::Likely,
                format!("write `{text}`"),
                span,
                text.clone(),
            ),
        );
        out.push(Member {
            is_private: false,
            docs: None,
            span,
            kind: MemberKind::State(Const {
                name,
                ty: None,
                value,
            }),
        });
        true
    }
}
