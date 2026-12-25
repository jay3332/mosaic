//! `asset("logo.png")`, `asset.text("notes.md")` and `asset.names("chapters")`

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{Expr, ExprKind, FuncId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind};

use super::Body;
use super::infer::{Called, Given};
use crate::assets::{Wanted, Written};
use crate::checker::Mention;
use crate::paths::Computed;

impl<'a> Body<'_, 'a> {
    /// What the path of a function is for, if it is one of those that take the path of an asset.
    pub(super) fn takes_asset(&self, func: FuncId) -> Option<Wanted> {
        let lang = &self.c.lang;
        match Some(func) {
            of if of == lang.asset => Some(Wanted::Picture),
            of if of == lang.asset_text => Some(Wanted::Text),
            of if of == lang.asset_names => Some(Wanted::Names),
            _ => None,
        }
    }

    /// Something of the package. A path that is written out is known at once, and another one in [`Checker::open_files`].
    ///
    /// [`Checker::open_files`]: crate::checker::Checker::open_files
    pub(super) fn asset(
        &mut self,
        func: FuncId,
        wanted: Wanted,
        called: Called,
        given: Given<'a>,
    ) -> Expr {
        let span = given.span;
        let wrong = Expr::new(ExprKind::Error, called.ret, span);
        let [value] = &called.values[..] else {
            return wrong;
        };
        if value.ty != TypeTable::STR || super::has_errors(value) {
            return wrong;
        }
        let ArgKind::Value { value: written, .. } = &given.args[0].kind else {
            return wrong;
        };
        let mut written = written;
        while let ast::ExprKind::Paren(inner) | ast::ExprKind::Raw(inner) = &written.kind {
            written = inner;
        }
        let path = match &written.kind {
            ast::ExprKind::Str(parts) => match &parts[..] {
                [] => Some(""),
                [ast::StrPart::Text(text)] => Some(text.as_str()),
                _ => None,
            },
            _ => None,
        };
        let Some(path) = path else {
            return self.computed_asset(func, wanted, called, given.span, written.span);
        };
        let package = self.c.modules[self.env.module].package;
        let place = Written {
            project: self.c.project,
            package,
            path,
            literal: written.span,
            wanted,
        };
        if let Some(seen) = place.see()
            && !self.c.seen.contains(&seen)
        {
            self.c.seen.push(seen);
        }
        match crate::paths::read(func, place, &mut self.c.assets) {
            Ok(made) => Expr::new(made, called.ret, span),
            Err(problem) => {
                self.report(*problem);
                wrong
            }
        }
    }

    /// The path is found out when all code is there.
    fn computed_asset(
        &mut self,
        func: FuncId,
        wanted: Wanted,
        called: Called,
        call: Span,
        path: Span,
    ) -> Expr {
        let ty = called.ret;
        let is_choice = |path: &Expr| matches!(path.kind, ExprKind::If(..) | ExprKind::Match(..));
        let computed = Computed {
            func,
            wanted,
            ty,
            path,
            is_choice: called.values.first().is_some_and(is_choice),
        };
        self.c.opener.add(call, computed);
        if let Some(lookup) = self.c.lang.asset_opened {
            self.c.uses(Mention::Func(lookup));
        }
        let expr = Expr::new(ExprKind::Call(func, Vec::new(), called.values), ty, call);
        super::call::after(called.before, expr)
    }
}

/// For one of the functions without a path.
pub(super) fn not_called(wanted: Wanted, span: Span) -> Diagnostic {
    let name = match wanted {
        Wanted::Picture | Wanted::Icon => "asset",
        Wanted::Text => "asset.text",
        Wanted::Names => "asset.names",
    };
    let message = format!("`{name}` is called with a path, and can't be a value itself");
    let lambda = format!("name => {name}(name)");
    Diagnostic::error("asset.constant", span, message).fix(
        FixStatus::Likely,
        format!("write `{lambda}`"),
        span,
        lambda,
    )
}
