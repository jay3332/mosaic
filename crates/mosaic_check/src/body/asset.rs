//! `asset("logo.png")`, `asset.text("notes.md")` and `asset.names("chapters")`

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{Const, Expr, ExprKind, FuncId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind};

use super::Body;
use super::infer::{Called, Given};
use crate::assets::{Asset, Wanted, Written};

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

    /// Something of the package. Its path is known while compiling, so that it comes with the program.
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
            self.report(not_written(wanted, written.span));
            return wrong;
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
        let made = match wanted {
            Wanted::Text => place
                .read_text()
                .map(|text| ExprKind::Const(Const::Str(text))),
            Wanted::Names => place.read_names().map(|names| {
                let names = names.into_iter().map(|name| constant(name, written.span));
                ExprKind::List(names.collect())
            }),
            Wanted::Picture | Wanted::Icon => match place.problem() {
                Some(problem) => Err(Box::new(problem)),
                None => {
                    let name = self.shipped(package, path);
                    let name = constant(name, written.span);
                    Ok(ExprKind::Call(func, Vec::new(), vec![name]))
                }
            },
        };
        match made {
            Ok(made) => Expr::new(made, called.ret, span),
            Err(problem) => {
                self.report(*problem);
                wrong
            }
        }
    }

    /// Lets a file come with the program, and gives its name there.
    fn shipped(&mut self, package: crate::project::PackageId, path: &str) -> Symbol {
        let asset = Asset {
            name: self.c.project.asset_name(package, path),
            package,
            path: path.to_owned(),
        };
        let name = Symbol::new(&asset.name);
        if !self.c.assets.contains(&asset) {
            self.c.assets.push(asset);
        }
        name
    }
}

fn constant(text: Symbol, span: Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Str(text)), TypeTable::STR, span)
}

/// For a path that isn't a string without computed parts, and for one of the functions without a path.
pub(super) fn not_written(wanted: Wanted, span: Span) -> Diagnostic {
    let error = |message| Diagnostic::error("asset.constant", span, message);
    match wanted {
        Wanted::Picture | Wanted::Icon => {
            error("the path of an asset is written out, as in `asset(\"logo.png\")`")
                .note("the file comes with the program, so it must be known while compiling; to choose between several, write each: `if dark { asset(\"night.png\") } else { asset(\"day.png\") }`")
        }
        Wanted::Text => {
            error("the path of a text is written out, as in `asset.text(\"notes.md\")`")
                .note("the text is read while compiling, so its path must be known then; to choose between several, write each: `if is_long { asset.text(\"long.md\") } else { asset.text(\"short.md\") }`")
        }
        Wanted::Names => {
            error("the path of a folder is written out, as in `asset.names(\"chapters\")`")
                .note("the folder is read while compiling, so its path must be known then")
        }
    }
}
