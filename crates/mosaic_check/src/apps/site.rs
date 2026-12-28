//! Where the app is on the web, and what it has there besides pages.
//!
//! The library has functions for both that the checker writes: `own_site`, `own_files`, `own_text` and `own_bytes`. So `url.full("/menu")` and
//! `http.get("/articles.json")` mean the same in every program, also in one that isn't on the web.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    BinaryOp, Const, Expr, ExprKind, FuncBody, FuncId, GlobalId, LocalId, Ty, TyId, TypeTable,
};

use super::constants::Goal;
use crate::checker::Checker;
use crate::project::FileIx;

impl Checker<'_> {
    /// Finds out what `site` is. That is needed before any constant has a value, because addresses in them can begin with it.
    pub fn settle_site(&mut self) {
        let setting = self
            .apps
            .constants
            .iter()
            .find_map(|constant| match &constant.goal {
                Goal::Setting(name, code) if *name == "site" => Some(code.clone()),
                _ => None,
            });
        let has_site = self.apps.ast.is_some_and(|ast| {
            let mut settings = ast.settings.iter();
            settings.any(|(name, _)| name.name == "site")
        });
        if !has_site {
            self.missing_site();
        }
        let Some(code) = setting else {
            return;
        };
        let (_, value) = self.evaluator().code(&code);
        // What is wrong with the value is said with all settings.
        let Some(ExprKind::Const(Const::Str(text))) = value.map(|value| value.kind) else {
            return;
        };
        let span = code.expr.span;
        let text = text.as_str();
        if let Some(why) = wrong_site(text) {
            let mut diagnostic = Diagnostic::error("site.address", span, why)
                .note("for example `site = \"https://ana.example\"`");
            if let Some(better) = possible_site(text) {
                let title = format!("use `{better}`");
                diagnostic = diagnostic.fix(FixStatus::Likely, title, span, format!("{better:?}"));
            }
            self.report(diagnostic);
            return;
        }
        let site = text.trim_end_matches('/');
        if let Some(func) = self.lang.own_site {
            let site = ExprKind::Const(Const::Str(Symbol::new(site)));
            self.write_body(func, Expr::new(site, TypeTable::STR, span));
        }
        if let Some(app) = &mut self.program.app {
            app.site = Some(site.to_owned());
        }
    }

    /// Reports `url.full` and `feed.write` in an app that doesn't say where it is.
    fn missing_site(&mut self) {
        let (Some(app), Some(root)) = (self.apps.ast, self.project.root()) else {
            return;
        };
        let of = |func: Option<FuncId>| func.and_then(|func| self.funcs[func].def);
        let wanting = [
            (of(self.lang.url_full), "url.full"),
            (of(self.lang.feed_write), "feed.write"),
        ];
        let uses = self.index.references.iter().filter_map(|(span, to)| {
            let (_, name) = wanting.iter().find(|(def, _)| *def == Some(*to))?;
            let is_own = self.project.files[FileIx(span.file.0)].package == root;
            is_own.then_some((*span, *name))
        });
        let first = uses.min_by_key(|(span, _)| (span.file, span.start));
        if let Some((first, name)) = first {
            self.report(
                Diagnostic::error(
                    "site.missing",
                    first,
                    format!("`{name}` needs to know where the site is"),
                )
                .label(app.name.span, "`site = \"https://…\"` is missing here"),
            );
        }
    }

    /// Writes the functions that give the files of the program.
    pub fn own_files(&mut self) {
        let lang = &self.lang;
        let (Some(names), Some(text), Some(bytes)) =
            (lang.own_files, lang.own_text, lang.own_bytes)
        else {
            return;
        };
        let files = self.program.app.as_ref().map(|app| app.files.clone());
        let files = files.unwrap_or_default();
        if files.is_empty() {
            return;
        }
        if let Some(app) = &mut self.program.app {
            app.own_answer = self.lang.own_answer;
        }
        let list = self.program.funcs[names].ret;
        let Ty::List(entry) = *self.kind(list) else {
            return;
        };
        let (mut entries, mut texts, mut all_bytes) = (Vec::new(), Vec::new(), Vec::new());
        for (number, file) in files.iter().enumerate() {
            let ty = self.program.globals[file.content].ty;
            let ty = match *self.kind(ty) {
                Ty::List(item) if file.is_list => item,
                _ => ty,
            };
            let is_text = ty == TypeTable::STR;
            let of = match is_text {
                true => &mut texts,
                false => &mut all_bytes,
            };
            of.push((number, file.content, file.is_list, file.span));
            for (item, place) in file.places.iter().enumerate() {
                let constant = |value, ty| Expr::new(ExprKind::Const(value), ty, file.span);
                let parts = vec![
                    constant(Const::Str(Symbol::new(place)), TypeTable::STR),
                    constant(Const::Int(number as i128), TypeTable::INT),
                    constant(Const::Int(item as i128), TypeTable::INT),
                    constant(Const::Bool(is_text), TypeTable::BOOL),
                ];
                entries.push(Expr::new(ExprKind::Tuple(parts), entry, file.span));
            }
        }
        self.write_body(
            names,
            Expr::new(ExprKind::List(entries), list, files[0].span),
        );
        self.write_content(text, texts);
        self.write_content(bytes, all_bytes);
    }

    /// `if file == 0 { content0 } else if file == 2 { content2[item] } else { … }`, with what stands in the library at the end.
    fn write_content(&mut self, func: FuncId, files: Vec<(usize, GlobalId, bool, Span)>) {
        let of = &self.program.funcs[func];
        let (ret, FuncBody::Expr(otherwise)) = (of.ret, &of.body) else {
            return;
        };
        let mut all = otherwise.clone();
        for (number, content, is_list, span) in files.into_iter().rev() {
            let Some(value) = self.content(content, is_list, ret, span) else {
                continue;
            };
            let int = |kind| Box::new(Expr::new(kind, TypeTable::INT, span));
            let same = ExprKind::Binary(
                BinaryOp::Eq,
                int(ExprKind::Local(LocalId(0))),
                int(ExprKind::Const(Const::Int(number as i128))),
            );
            let same = Expr::new(same, TypeTable::BOOL, span);
            let choice = ExprKind::If(Box::new(same), Box::new(value), Some(Box::new(all)));
            all = Expr::new(choice, ret, span);
        }
        self.write_body(func, all);
    }

    fn content(&self, content: GlobalId, is_list: bool, ty: TyId, span: Span) -> Option<Expr> {
        let whole = self.program.globals[content].ty;
        let whole = Expr::new(ExprKind::Global(content), whole, span);
        if !is_list {
            return Some(whole);
        }
        let item = Expr::new(ExprKind::Local(LocalId(1)), TypeTable::INT, span);
        let at = ExprKind::Call(self.lang.list_at?, vec![ty], vec![whole, item]);
        Some(Expr::new(at, ty, span))
    }

    fn write_body(&mut self, func: FuncId, body: Expr) {
        let func = &mut self.program.funcs[func];
        // Without a body, nothing in the program uses it.
        if let FuncBody::Expr(old) = &mut func.body {
            *old = body;
        }
    }
}

/// What is wrong with the address of a site.
fn wrong_site(text: &str) -> Option<String> {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    let Some(rest) = rest else {
        return Some("`site` has to be a whole address, which begins with `https://`".to_owned());
    };
    if let Some(sign) = rest
        .chars()
        .find(|c| matches!(c, '?' | '#') || c.is_whitespace())
    {
        return Some(format!(
            "`site` is where the pages begin, so it has no {sign:?}"
        ));
    }
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.starts_with(['.', ':']) {
        return Some("this address has no name of a computer after the `//`".to_owned());
    }
    None
}

/// The address that was most likely meant.
fn possible_site(text: &str) -> Option<String> {
    let text = text.trim().split(['?', '#']).next()?.trim_end_matches('/');
    let better = match text.contains("://") {
        true => text.to_owned(),
        false => format!("https://{}", text.trim_start_matches('/')),
    };
    let has_name = better.contains('.') || better.contains("//localhost");
    (has_name && wrong_site(&better).is_none()).then_some(better)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_sites() {
        for right in [
            "https://ana.example",
            "https://ana.example/",
            "http://localhost:8080",
            "https://ana.example/notes",
        ] {
            assert_eq!(wrong_site(right), None, "{right}");
        }
        for (wrong, better) in [
            ("ana.example", Some("https://ana.example")),
            ("//ana.example/", Some("https://ana.example")),
            ("https://ana.example/?a", Some("https://ana.example")),
            ("https://", None),
            ("", None),
            ("ftp://ana.example", None),
        ] {
            assert!(wrong_site(wrong).is_some(), "{wrong}");
            assert_eq!(possible_site(wrong).as_deref(), better, "{wrong}");
        }
    }
}
