//! Statements and functions.

use mosaic_base::Span;

use super::{Printer, level};
use crate::js::tree::{Binding, Expr, Func, FuncKind, Let, Stmt, StmtKind, Var};

impl Printer<'_> {
    /// Writes `const a = …;` or `function* a() { … }` at the top of a program.
    pub fn item(&mut self, var: Var, value: &Expr, at: Span) {
        self.item_at(at);
        if let Expr::Func(f) = value
            && f.kind != FuncKind::Arrow
        {
            self.func(f, Some(var));
            return;
        }
        self.raw(if self.pretty { "const" } else { "let" });
        self.raw(" ");
        self.var(var);
        self.default(Some(value));
        self.sign(";");
    }

    /// Writes more variables in the same declaration, for short text. `first` begins it.
    pub fn joined_item(&mut self, var: Var, value: &Expr, at: Span, first: bool) {
        self.item_at(at);
        self.raw(if first { "let" } else { "," });
        self.var(var);
        self.default(Some(value));
    }

    /// An item without a place, such as those of the runtime, doesn't belong to the one before it.
    fn item_at(&mut self, at: Span) {
        self.map((at != Span::default()).then_some(at));
    }

    /// Statements, one after another.
    pub fn stmts(&mut self, stmts: &[Stmt]) {
        for (i, s) in stmts.iter().enumerate() {
            if i > 0 {
                self.new_line();
            }
            self.stmt(s, i + 1 == stmts.len());
        }
    }

    pub(super) fn braces(&mut self, stmts: &[Stmt]) {
        self.sign("{");
        if !stmts.is_empty() {
            self.indent += 1;
            self.new_line();
            self.stmts(stmts);
            self.indent -= 1;
            self.new_line();
        }
        self.sign("}");
    }

    /// The end of a statement. The last one before `}` needs none in short text.
    pub(super) fn end(&mut self, last: bool) {
        if self.pretty || !last {
            self.sign(";");
        }
    }

    /// What an `if` or loop does. `before_else` when `else` follows.
    pub(super) fn body(&mut self, stmts: &[Stmt], last: bool, before_else: bool) {
        let alone = match stmts {
            [] => {
                self.sign(if self.pretty || before_else {
                    "{}"
                } else {
                    ";"
                });
                return;
            }
            [s] => !matches!(s.kind, StmtKind::Let(..)) && !(before_else && ends_in_open_if(s)),
            _ => false,
        };
        if !alone || self.pretty && !is_short(&stmts[0]) {
            self.space();
            self.braces(stmts);
            return;
        }
        self.space();
        // `else` needs the `;` in front of it.
        self.stmt(&stmts[0], last && !before_else);
    }

    /// `const` or `let`. Short text has only the shorter one.
    pub(super) fn kind(&mut self, kind: Let) {
        let is_const = kind == Let::Const && self.pretty;
        self.raw(if is_const { "const" } else { "let" });
        self.space();
    }

    pub(super) fn declaration(&mut self, kind: Let, parts: &[(Binding, Option<Expr>)]) {
        self.kind(kind);
        self.list(parts, |p, (name, value)| {
            p.binding(name);
            p.default(value.as_ref());
        });
    }

    pub(super) fn stmt(&mut self, s: &Stmt, last: bool) {
        self.at(s.at);
        match &s.kind {
            StmtKind::Expr(e) => {
                self.start = self.out.len();
                self.expr(e, level::SEQ);
                self.end(last);
            }
            StmtKind::Let(kind, parts) => {
                self.declaration(*kind, parts);
                self.end(last);
            }
            StmtKind::Return(value) => {
                self.raw("return");
                if let Some(value) = value {
                    self.space();
                    self.expr(value, level::SEQ);
                }
                self.end(last);
            }
            StmtKind::Throw(value) => {
                self.raw("throw");
                self.space();
                self.expr(value, level::SEQ);
                self.end(last);
            }
            StmtKind::If(test, then, or_else) => {
                self.raw("if");
                self.space();
                self.sign("(");
                self.expr(test, level::SEQ);
                self.sign(")");
                self.body(then, last && or_else.is_empty(), !or_else.is_empty());
                if !or_else.is_empty() {
                    if self.pretty && self.out.ends_with('}') {
                        self.space();
                    } else {
                        self.new_line();
                    }
                    self.raw("else");
                    if let [s] = &or_else[..]
                        && matches!(s.kind, StmtKind::If(..))
                    {
                        self.space();
                        self.stmt(s, last);
                    } else {
                        self.body(or_else, last, false);
                    }
                }
            }
            StmtKind::Block(body) => self.braces(body),
            StmtKind::For(f) => {
                self.raw("for");
                self.space();
                self.sign("(");
                self.no_in = true;
                match f.first.as_ref().map(|first| &first.kind) {
                    Some(StmtKind::Expr(e)) => self.expr(e, level::SEQ),
                    Some(StmtKind::Let(kind, parts)) => self.declaration(*kind, parts),
                    _ => {}
                }
                self.no_in = false;
                self.sign(";");
                if let Some(test) = &f.test {
                    self.space();
                    self.expr(test, level::SEQ);
                }
                self.sign(";");
                if let Some(next) = &f.next {
                    self.space();
                    self.expr(next, level::SEQ);
                }
                self.sign(")");
                self.body(&f.body, last, false);
            }
            StmtKind::ForOf(f) => {
                self.raw("for");
                if f.waits {
                    self.raw("await");
                }
                self.space();
                self.sign("(");
                self.kind(f.kind);
                self.binding(&f.item);
                self.space();
                self.raw(if f.keys { "in" } else { "of" });
                self.space();
                self.expr(&f.items, if f.keys { level::SEQ } else { level::ASSIGN });
                self.sign(")");
                self.body(&f.body, last, false);
            }
            StmtKind::While(test, body) => {
                self.raw("while");
                self.space();
                self.sign("(");
                self.expr(test, level::SEQ);
                self.sign(")");
                self.body(body, last, false);
            }
            StmtKind::DoWhile(body, test) => {
                self.raw("do");
                self.space();
                self.braces(body);
                self.space();
                self.raw("while");
                self.space();
                self.sign("(");
                self.expr(test, level::SEQ);
                self.sign(")");
                self.end(last);
            }
            StmtKind::Break(label) | StmtKind::Continue(label) => {
                self.raw(if matches!(s.kind, StmtKind::Break(_)) {
                    "break"
                } else {
                    "continue"
                });
                if let Some(label) = label {
                    self.var(*label);
                }
                self.end(last);
            }
            StmtKind::Label(label, body) => {
                self.var(*label);
                self.sign(":");
                self.space();
                self.stmt(body, last);
            }
            StmtKind::Try(t) => {
                self.raw("try");
                self.space();
                self.braces(&t.body);
                if let Some((name, body)) = &t.catch {
                    self.space();
                    self.raw("catch");
                    self.space();
                    if let Some(name) = name {
                        self.sign("(");
                        self.binding(name);
                        self.sign(")");
                        self.space();
                    }
                    self.braces(body);
                }
                if let Some(body) = &t.finally {
                    self.space();
                    self.raw("finally");
                    self.space();
                    self.braces(body);
                }
            }
        }
    }

    // Functions

    pub(super) fn func(&mut self, f: &Func, name: Option<Var>) {
        if f.is_async {
            self.raw("async");
        }
        if f.kind != FuncKind::Arrow {
            self.raw("function");
            if f.kind == FuncKind::Generator {
                self.sign("*");
            }
            if let Some(name) = name {
                self.space_after_star();
                self.var(name);
            } else {
                self.space();
            }
        }
        self.parameters(f);
        if f.kind == FuncKind::Arrow {
            self.space();
            self.sign("=>");
            self.space();
            if let [s] = &f.body[..]
                && let StmtKind::Return(Some(value)) = &s.kind
            {
                self.at(s.at);
                self.start = self.out.len();
                self.expr(value, level::ASSIGN);
                return;
            }
        } else {
            self.space();
        }
        // What is inside isn't a part of a `for`.
        let no_in = std::mem::replace(&mut self.no_in, false);
        self.braces(&f.body);
        self.no_in = no_in;
    }

    pub(super) fn space_after_star(&mut self) {
        if self.pretty || !self.out.ends_with('*') {
            self.out.push(' ');
        }
    }

    pub(super) fn parameters(&mut self, f: &Func) {
        if f.kind == FuncKind::Arrow
            && f.rest.is_none()
            && let [(Binding::Var(var), None)] = &f.params[..]
        {
            if f.is_async && self.pretty {
                self.out.push(' ');
            }
            self.var(*var);
            return;
        }
        if f.is_async && self.pretty {
            self.out.push(' ');
        }
        self.sign("(");
        self.list(&f.params, |p, (name, default)| {
            p.binding(name);
            p.default(default.as_ref());
        });
        if let Some(rest) = f.rest {
            if !f.params.is_empty() {
                self.sign(",");
                self.space();
            }
            self.sign("...");
            self.var(rest);
        }
        self.sign(")");
    }
}

/// Whether an `else` after it would belong to an `if` inside.
fn ends_in_open_if(s: &Stmt) -> bool {
    match &s.kind {
        StmtKind::If(_, then, or_else) => match (&then[..], &or_else[..]) {
            (_, []) => true,
            (_, [last]) => ends_in_open_if(last),
            _ => false,
        },
        StmtKind::For(f) => matches!(&f.body[..], [s] if ends_in_open_if(s)),
        StmtKind::ForOf(f) => matches!(&f.body[..], [s] if ends_in_open_if(s)),
        StmtKind::While(_, body) => matches!(&body[..], [s] if ends_in_open_if(s)),
        StmtKind::Label(_, s) => ends_in_open_if(s),
        _ => false,
    }
}

/// Whether readable text has it on the same line as its `if`.
const fn is_short(s: &Stmt) -> bool {
    matches!(
        s.kind,
        StmtKind::Return(_)
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Expr(_)
            | StmtKind::Throw(_)
    )
}
