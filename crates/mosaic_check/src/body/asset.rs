//! `asset("logo.png")`

use mosaic_base::{Diagnostic, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, FuncId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind};

use super::Body;
use super::infer::{Called, Given};
use crate::assets::{Asset, Written};

impl<'a> Body<'_, 'a> {
    /// A file of the package. Its path is known while compiling, so that the file comes with the program.
    pub(super) fn asset(&mut self, func: FuncId, called: Called, given: Given<'a>) -> Expr {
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
            self.report(
                Diagnostic::error(
                    "asset.constant",
                    written.span,
                    "the path of an asset is written out, as in `asset(\"logo.png\")`",
                )
                .note("the file comes with the program, so it must be known while compiling; to choose between several, write each: `if dark { asset(\"night.png\") } else { asset(\"day.png\") }`"),
            );
            return wrong;
        };
        let package = self.c.modules[self.env.module].package;
        let place = Written {
            project: self.c.project,
            package,
            path,
            literal: written.span,
        };
        if let Some(problem) = place.problem() {
            self.report(problem);
            return wrong;
        }
        let asset = Asset {
            name: self.c.project.asset_name(package, path),
            package,
            path: path.to_owned(),
        };
        let name = Const::Str(Symbol::new(&asset.name));
        if !self.c.assets.contains(&asset) {
            self.c.assets.push(asset);
        }
        let name = Expr::new(ExprKind::Const(name), TypeTable::STR, written.span);
        Expr::new(
            ExprKind::Call(func, Vec::new(), vec![name]),
            called.ret,
            span,
        )
    }
}
