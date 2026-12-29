//! Foreign code, kernels, exploration and apps.

use std::collections::HashSet;

use mosaic_base::{Diagnostic, FixStatus, Symbol};

use super::Parser;
use super::expr::RANGE;
use super::func::{Hiding, Modifiers};
use super::naming::Case;
use crate::ast::{
    App, AppRoute, Explore, Expr, ExprKind, Extern, ExternItem, Func, FuncBody, Ident, Kernel,
    Route, Routes, StrLit, StrPart, Window,
};
use crate::token::TokenKind as T;

impl Parser<'_> {
    /// `extern c "lib.h" link "lib" { … }`
    pub(super) fn external(&mut self) -> Extern {
        self.bump();
        let lang = if self.tok.kind.is_name() && self.same_line() {
            self.ident()
        } else if self.at(T::Str) && self.same_line() {
            self.quoted_language()
        } else {
            self.expected("a language such as `c`, `rust` or `js` after `extern`");
            self.missing_ident()
        };
        let source = self.str_lit("the header or package in quotes");
        let mut options = Vec::new();
        while self.tok.kind.is_name() && self.nth(1) != T::LBrace {
            let name = self.ident();
            if self.at(T::Colon) || self.at(T::Eq) {
                let span = self.tok.span;
                self.report(
                    Diagnostic::error(
                        "syntax.extern",
                        span,
                        format!("options are written `{} \"…\"`", name.name),
                    )
                    .fix(FixStatus::Certain, "remove it", span, ""),
                );
                self.bump();
            }
            let value = if self.starts_operand() && !self.at(T::LBrace) {
                let value = self.beside(|p| p.head(Self::postfix));
                self.check_option(&value);
                value
            } else {
                self.expected(&format!("a value after `{}`", name.name));
                self.missing_expr()
            };
            options.push((name, value));
        }
        let mut items = Vec::new();
        self.naming.off = true;
        self.is_foreign = true;
        self.members(
            "`type`, `struct`, `enum`, `const`, `func` or `}`",
            |p, _| {
                items.extend(p.extern_item());
            },
        );
        self.naming.off = false;
        self.is_foreign = false;
        Extern {
            lang,
            source,
            options,
            items,
        }
    }

    /// `extern "C" { … }`, from Rust and C++, at the text.
    #[cold]
    fn quoted_language(&mut self) -> Ident {
        let span = self.tok.span;
        let name = self.word().trim_matches('"').to_lowercase();
        let mut diagnostic = Diagnostic::error(
            "syntax.extern",
            span,
            "the language stands without quotes, and the header or package in quotes behind it: `extern c \"lib.h\" { … }`",
        );
        if ["c", "js", "rust"].contains(&name.as_str()) {
            let title = format!("write `{name}`");
            diagnostic = diagnostic.fix(FixStatus::Certain, title, span, name.clone());
        }
        self.report(diagnostic);
        self.bump();
        let name = Symbol::new(&name);
        Ident { name, span }
    }

    fn check_option(&mut self, value: &Expr) {
        let plain = match &value.kind {
            ExprKind::Str(parts) => parts.iter().all(|p| matches!(p, StrPart::Text(_))),
            ExprKind::Number(_) | ExprKind::Bool(_) | ExprKind::Error => true,
            _ => false,
        };
        if !plain {
            self.report(Diagnostic::error(
                "syntax.extern",
                value.span,
                "the value of an option is a string, a number, `true` or `false`",
            ));
        }
    }

    fn extern_item(&mut self) -> Option<ExternItem> {
        let docs = self.docs();
        self.member_words(Hiding::Public);
        let modifiers = self.modifiers(Modifiers::default());
        self.foreign_func_word();
        if self.at(T::Func) || modifiers.start.is_some() {
            let mut func = self.func(docs, modifiers);
            let foreign = self.foreign_spelling(&mut func);
            return Some(ExternItem::Func(func, foreign));
        }
        match self.tok.kind {
            T::Struct => Some(ExternItem::Struct(docs, self.structure())),
            T::Enum => Some(ExternItem::Enum(docs, self.enumeration())),
            T::Const => {
                self.bump();
                let name = self.name("`const`", Case::Snake, "constant");
                let ty = if self.expect(T::Colon) {
                    self.ty_after("`:`")
                } else {
                    self.missing_type()
                };
                if self.at(T::Eq) {
                    let from = self.prev.span.end;
                    let sign = self.tok.span;
                    self.bump();
                    self.expr_after("`=`");
                    let edit = self.edit(from, self.prev.span.end, "");
                    self.report(
                        Diagnostic::error(
                            "syntax.extern",
                            sign,
                            "the value of a foreign constant comes from the foreign code",
                        )
                        .fix_edits(
                            FixStatus::Likely,
                            "remove the value",
                            vec![edit],
                        ),
                    );
                }
                Some(ExternItem::Const(docs, name, ty))
            }
            T::Type if self.nth(1).is_word() => {
                self.bump();
                let name = self.name("`type`", Case::Upper, "type");
                let foreign = self
                    .eat(T::Eq)
                    .then(|| self.str_lit("the foreign type in quotes"));
                let (mut close, mut cancel) = (None, None);
                while self.same_line() {
                    let word = self.tok.span;
                    let (of, wanted) = match self.slice(word) {
                        "close" => (&mut close, "the function that frees it"),
                        "cancel" => (&mut cancel, "the function that ends a call with it"),
                        _ => break,
                    };
                    let is_again = of.is_some();
                    let func = self.handle_function(wanted);
                    *of = func.or(of.take());
                    if is_again {
                        self.twice(word);
                    }
                }
                Some(ExternItem::Type {
                    docs,
                    name,
                    foreign,
                    close,
                    cancel,
                })
            }
            _ => None,
        }
    }

    /// `close: f` or `cancel: f`, at the first word.
    fn handle_function(&mut self, wanted: &str) -> Option<Ident> {
        let word = self.word();
        self.bump();
        if !self.eat(T::Colon) && self.tok.kind.is_name() {
            let at = self.missing();
            self.report(
                Diagnostic::error(
                    "syntax.extern",
                    self.tok.span,
                    format!("`{word}` is written `{word}: {}`", self.word()),
                )
                .fix(FixStatus::Certain, "add `:`", at, ":"),
            );
        }
        if self.tok.kind.is_name() {
            return Some(self.ident());
        }
        self.expected(wanted);
        None
    }

    /// Takes the string after `=` out of a foreign function.
    fn foreign_spelling(&mut self, func: &mut Func) -> Option<StrLit> {
        match func.body.take()? {
            FuncBody::Expr(Expr {
                span,
                kind: ExprKind::Str(mut parts),
            }) if parts.len() <= 1 && !matches!(parts.first(), Some(StrPart::Expr(_))) => {
                let value = match parts.pop() {
                    Some(StrPart::Text(text)) => text,
                    _ => String::new(),
                };
                Some(StrLit { value, span })
            }
            FuncBody::Expr(Expr {
                kind: ExprKind::Error,
                ..
            }) => None,
            body => {
                let span = match body {
                    FuncBody::Expr(e) => e.span,
                    FuncBody::Block(b) => b.span,
                };
                let end = self.text[..span.start as usize]
                    .trim_end_matches(['=', ' ', '\t'])
                    .len();
                let edit = self.edit(end as u32, span.end, "");
                self.report(
                    Diagnostic::error(
                        "syntax.extern",
                        span,
                        "a foreign function has no body here, only its foreign spelling in quotes",
                    )
                    .fix_edits(
                        FixStatus::Likely,
                        "remove the body",
                        vec![edit],
                    ),
                );
                None
            }
        }
    }

    /// `kernel k(…) -> T { … }`
    pub(super) fn kernel(&mut self) -> Kernel {
        self.bump();
        let name = self.name("`kernel`", Case::Snake, "kernel");
        let params = if self.at(T::LParen) && self.same_line() {
            self.params()
        } else {
            if !name.name.is_empty() {
                self.missing_params("kernel");
            }
            Vec::new()
        };
        let ret = if self.expect(T::Arrow) {
            self.ty_after("`->`")
        } else {
            self.missing_type()
        };
        let mut reference = None;
        let mut impls = Vec::new();
        let mut known = HashSet::new();
        let mut gpu = None;
        let mut verify = None;
        let mut within = None;
        let mut keep = None;
        self.members("`reference`, `impl`, `verify`, `keep if` or `}`", |p, _| {
            let span = p.tok.span;
            match p.tok.kind {
                T::Reference => {
                    p.bump();
                    let body = p.kernel_body();
                    if reference.replace(body).is_some() {
                        p.twice(span);
                    }
                }
                T::Impl => {
                    p.bump();
                    let name = p.name("`impl`", Case::Snake, "instruction set");
                    // Made from the reference, so it has nothing after it.
                    if name.name == "gpu" && !p.at(T::Eq) && !(p.at(T::LBrace) && p.same_line()) {
                        if gpu.replace(name).is_some() {
                            p.twice(name.span);
                        }
                        return;
                    }
                    let body = p.kernel_body();
                    if !name.name.is_empty() && !known.insert(name.name) {
                        p.twice(name.span);
                    }
                    impls.push((name, body));
                }
                T::Verify => {
                    p.bump();
                    if verify.replace(p.expr_after("`verify`")).is_some() {
                        p.twice(span);
                    }
                    if p.word() == "within" && p.same_line() {
                        p.bump();
                        within = Some(p.expr_after("`within`"));
                    }
                }
                T::Keep => {
                    p.bump();
                    p.expect(T::If);
                    if keep.replace(p.expr_after("`keep if`")).is_some() {
                        p.twice(span);
                    }
                }
                _ => {}
            }
        });
        if reference.is_none() && !name.name.is_empty() {
            self.report(
                Diagnostic::error(
                    "syntax.missing_body",
                    name.span,
                    format!("kernel `{}` needs its `reference {{ … }}`", name.name),
                )
                .note(
                    "It says what the kernel computes; every `impl` has to give the same result.",
                ),
            );
        }
        Kernel {
            name,
            params,
            ret,
            reference,
            impls,
            gpu,
            verify,
            within,
            keep,
        }
    }

    /// `= e` or `{ … }`
    fn kernel_body(&mut self) -> FuncBody {
        if self.at(T::Eq) {
            self.bump();
            FuncBody::Expr(self.expr_after("`=`"))
        } else {
            FuncBody::Block(self.block())
        }
    }

    /// Reports the word at `span` as given before in the same block.
    #[cold]
    fn twice(&mut self, span: mosaic_base::Span) {
        let word = self.slice(span);
        self.report(Diagnostic::error(
            "syntax.duplicate",
            span,
            format!("`{word}` is given twice"),
        ));
    }

    /// `explore C { vary … across … judge … }`
    pub(super) fn explore(&mut self) -> Explore {
        self.bump();
        let target = self.path();
        let mut vary = Vec::new();
        let mut across = Vec::new();
        let mut judge = None;
        self.members("`vary`, `across`, `judge` or `}`", |p, _| {
            let span = p.tok.span;
            match p.tok.kind {
                T::Vary => {
                    p.bump();
                    vary.push(p.dimension("`vary`"));
                }
                T::Across => {
                    p.bump();
                    across.push(p.dimension("`across`"));
                }
                T::Judge => {
                    p.bump();
                    if judge.replace(p.expr_after("`judge`")).is_some() {
                        p.twice(span);
                    }
                }
                _ => {}
            }
        });
        Explore {
            target,
            vary,
            across,
            judge,
        }
    }

    /// `x in list`
    fn dimension(&mut self, after: &str) -> (Expr, Expr) {
        let value = if self.starts_operand() {
            self.beside(|p| p.binary(RANGE))
        } else {
            self.expr_after(after)
        };
        let list = if self.eat(T::In) {
            self.expr_after("`in`")
        } else {
            self.expected("`in` and the values to try");
            self.missing_expr()
        };
        (value, list)
    }

    /// `app A { … }`
    pub(super) fn app(&mut self) -> App {
        self.bump();
        let mut app = App {
            name: self.type_name("`app`", "app"),
            settings: Vec::new(),
            targets: Vec::new(),
            routes: Vec::new(),
            provides: Vec::new(),
            windows: Vec::new(),
            handlers: Vec::new(),
        };
        self.members(
            "a setting such as `title = \"…\"`, `route`, `window` or `}`",
            |p, open| {
                p.app_member(open, &mut app);
            },
        );
        app
    }

    fn app_member(&mut self, open: usize, app: &mut App) {
        let next = self.nth(1);
        if self.tok.kind.is_name() && matches!(next, T::Eq | T::Colon) {
            let name = self.ident();
            if self.at(T::Colon) {
                self.colon_equals(open, "settings are written `name = value`");
            } else {
                self.bump();
            }
            let value = self.expr_after("`=`");
            app.settings.push((name, value));
            return;
        }
        match self.tok.kind {
            T::Targets => {
                self.bump();
                if self.at(T::LBrace) {
                    let targets = self.list("a target such as `web`", |p| {
                        p.tok.kind.is_name().then(|| p.ident())
                    });
                    app.targets.extend(targets);
                } else {
                    self.expected("`{` and the targets");
                }
            }
            T::Route => {
                let route = self.route();
                app.routes.push(AppRoute::One(route));
            }
            T::For => {
                let routes = self.routes();
                app.routes.push(AppRoute::Each(routes));
            }
            T::Provide => {
                self.bump();
                if !self.same_line() {
                    self.expected("a context to set");
                    return;
                }
                let name = self.path();
                let value = if self.expect(T::Eq) {
                    self.expr_after("`=`")
                } else {
                    self.missing_expr()
                };
                app.provides.push((name, value));
            }
            T::Window => {
                self.bump();
                let name = self.type_name("`window`", "window");
                let args = if self.at(T::LParen) && self.same_line() {
                    self.args()
                } else {
                    Vec::new()
                };
                let body = self.block();
                app.windows.push(Window { name, args, body });
            }
            T::On => {
                let start = self.tok.span.start;
                self.bump();
                let handler = self.handler(start);
                app.handlers.push(handler);
            }
            kind if kind.is_name() && !matches!(next, T::LParen | T::LBrace | T::Dot) => {
                let name = self.ident();
                let binding = self.binding(name, "a setting");
                app.settings.push((name, binding.value));
            }
            _ => {}
        }
    }

    /// `route "/" => Home()`
    fn route(&mut self) -> Route {
        self.bump();
        let pattern = match self.tok.kind {
            T::Str | T::StrStart => self.beside(Self::string),
            _ => self.address_without_quotes(),
        };
        if (self.at(T::Arrow) || self.at(T::Colon) || self.at(T::Eq)) && self.same_line() {
            self.read_as_arrow();
        }
        let shows = if self.expect(T::FatArrow) {
            self.expr_after("`=>`")
        } else {
            self.missing_expr()
        };
        Route { pattern, shows }
    }

    /// `for post in posts { route "/${post.name}" => … }`
    fn routes(&mut self) -> Routes {
        let start = self.tok.span.start;
        self.bump();
        let pattern = self.for_names();
        let list = self.beside(|p| p.head(|p| p.expr_after("`in`")));
        let list = self.foreign_range(list);
        let mut routes = Vec::new();
        self.members("`route`, `for` or `}`", |p, _| match p.tok.kind {
            T::Route => {
                let route = p.route();
                routes.push(AppRoute::One(route));
            }
            T::For => {
                let inner = p.routes();
                routes.push(AppRoute::Each(inner));
            }
            T::If => p.no_if_between_routes(),
            _ => {}
        });
        Routes {
            pattern,
            list,
            routes,
            span: self.span_from(start),
        }
    }

    /// `route post.address => …`
    #[cold]
    fn address_without_quotes(&mut self) -> Expr {
        if !self.same_line() || !self.starts_operand() || self.at(T::LBrace) {
            self.expected("a path in quotes");
            return self.missing_expr();
        }
        let start = self.tok.span.start;
        while !matches!(self.tok.kind, T::FatArrow | T::LBrace | T::RBrace | T::Eof)
            && (self.same_line() || self.tok.span.start == start)
        {
            self.skip_one();
        }
        let span = self.span_from(start);
        let text = self.slice(span);
        self.report(
            Diagnostic::error(
                "syntax.expected",
                span,
                "the address of a route is a text in quotes: `route \"/${…}\" => …`",
            )
            .fix(
                FixStatus::Likely,
                "put it in quotes",
                span,
                format!("\"${{{text}}}\""),
            ),
        );
        self.missing_expr()
    }

    /// `if post.is_ready { route … }`
    #[cold]
    fn no_if_between_routes(&mut self) {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.expected",
                span,
                "there is no `if` between routes: the list says which pages there are",
            )
            .note("leave items out of it: `for post in posts.filter(post => !post.draft) { … }`"),
        );
        self.bump();
        while !matches!(self.tok.kind, T::LBrace | T::RBrace | T::Eof) {
            self.skip_one();
        }
        if self.at(T::LBrace) {
            self.skip_one();
        }
    }

    /// Another sign where `=>` belongs.
    #[cold]
    fn read_as_arrow(&mut self) {
        let span = self.tok.span;
        self.report(
            Diagnostic::error(
                "syntax.operator",
                span,
                "a route is written `route \"/\" => View()`",
            )
            .fix(FixStatus::Certain, "write `=>`", span, "=>"),
        );
        self.tok.kind = T::FatArrow;
    }
}
