//! `cli.parse<Options>(args)`: what a type needs to be read from a command line, and what its source says about it.

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::shape::{Source, Sources, shape_of};
use mosaic_ir::{Expr, FuncId, ServiceId, Ty, TyId};
use mosaic_syntax::ast;

use super::infer::Given;
use super::{Body, Want};
use crate::checker::Checker;

impl Checker<'_> {
    /// `cli.parse`, `cli.show`, `storage.save` and `storage.load`: functions beside the service, because functions of services have no type parameters.
    pub(super) fn beside_service(&self, service: ServiceId, name: Symbol) -> Option<FuncId> {
        let module = self.services[service].place.module;
        let of = self.program.services[service].name;
        match (of.as_str(), name.as_str()) {
            ("cli", "parse") if Some(module) == self.lang.cli => self.lang.cli_parse,
            ("cli", "show") if Some(module) == self.lang.cli => self.lang.cli_show,
            ("storage", "save") if self.modules[module].is_std => self.lang.storage_save,
            ("storage", "load") if self.modules[module].is_std => self.lang.storage_load,
            ("http", "download") if self.modules[module].is_std => self.lang.http_download,
            ("http", "subscribe") if self.modules[module].is_std => self.lang.http_subscribe,
            ("http", "upload") if self.modules[module].is_std => self.lang.http_upload,
            _ => None,
        }
    }

    /// Notes the comments and defaults of all types, once.
    fn show_sources(&mut self) {
        let shown = &self.program.shown;
        if !shown.structs.is_empty() || !shown.enums.is_empty() {
            return;
        }
        let docs = |docs: &Option<String>| docs.clone().unwrap_or_default();
        let default =
            |value: &Option<ast::Expr>| value.as_ref().map(|value| as_word(self.text(value.span)));
        let of_type = |def| {
            let docs = &self.index.definitions[def].docs;
            docs.as_deref().unwrap_or_default().to_owned()
        };
        let mut found = Sources::default();
        for (id, place) in self.structs.iter_enumerated() {
            let fields = place.ast.fields.iter().map(|field| Source {
                docs: docs(&field.docs),
                default: default(&field.default),
                parts: Vec::new(),
            });
            let source = Source {
                docs: of_type(place.def),
                default: None,
                parts: fields.collect(),
            };
            found.structs.insert(id, source);
        }
        for (id, place) in self.enums.iter_enumerated() {
            let Some(ast) = place.ast else {
                continue;
            };
            let cases = ast.cases.iter().map(|case| Source {
                docs: docs(&case.docs),
                default: None,
                parts: (case.payload.iter())
                    .map(|part| Source {
                        default: default(&part.default),
                        ..Source::default()
                    })
                    .collect(),
            });
            let source = Source {
                docs: of_type(place.def),
                default: None,
                parts: cases.collect(),
            };
            found.enums.insert(id, source);
        }
        self.program.shown = found;
    }
}

impl<'a> Body<'_, 'a> {
    /// `cli.show(close => …)`: nothing says what type an answer has, so there is none.
    pub(super) fn has_no_answer(&self, func: FuncId, given: Given<'a>, want: Want) -> bool {
        let is_answer = |want: TyId| matches!(self.c.kind(want), Ty::Optional(_));
        self.c.lang.cli_show == Some(func)
            && given.type_args.is_empty()
            && !want.is_some_and(is_answer)
            && untyped_lambda(given).is_some()
    }

    /// Calls what `cli.show` is then.
    pub(super) fn show_alone(&mut self, given: Given<'a>, want: Want) -> Expr {
        let Some(func) = self.c.lang.cli_show_alone else {
            return self.error(given.span);
        };
        let marks = self.c.diagnostics.len();
        let shown = self.call_func(func, Vec::new(), None, given, want);
        let close = untyped_lambda(given).and_then(|lambda| lambda.params.first());
        let start = close.map(|close| format!("`{}` takes no arguments", close.name.name));
        for diagnostic in self.c.diagnostics.iter_mut().skip(marks) {
            if start
                .as_ref()
                .is_some_and(|start| diagnostic.message.starts_with(start))
            {
                *diagnostic = diagnostic
                    .clone()
                    .note("an answer needs a type: `cli.show<string>(answer => …)`");
            }
        }
        shown
    }

    /// Reports a type that can't be read from a command line. In a generic function it isn't known.
    pub(super) fn must_be_options(&mut self, ty: TyId, span: Span) {
        self.c.show_sources();
        if self.c.has_error(ty) || self.c.is_open(ty) || self.c.has_params(ty) {
            return;
        }
        let kind = self.c.kind(ty).clone();
        let Err(unfit) = shape_of(&self.c.program, &kind) else {
            return;
        };
        let shown = self.show(ty);
        let what = match unfit.part {
            Some((of, part)) if of == part => format!("`{of}`"),
            Some((of, part)) => format!("`{part}` of `{of}`"),
            None => format!("`{shown}`"),
        };
        let diagnostic = Diagnostic::error(
            "cli.options",
            span,
            format!("{what} {}, so arguments can't be read into it", unfit.why),
        );
        self.report(diagnostic.note(
            "a field can be a `bool`, a number, a text, a `Duration`, a day or a time, an enum, or a list of these",
        ));
    }
}

/// The lambda that is the first argument of a call, if none of its parameters has a type.
fn untyped_lambda<'a>(given: Given<'a>) -> Option<&'a ast::Lambda> {
    let ast::ArgKind::Value { value, .. } = &given.args.first()?.kind else {
        return None;
    };
    match &value.kind {
        ast::ExprKind::Lambda(lambda) => {
            let mut params = lambda.params.iter();
            params.all(|param| param.ty.is_none()).then_some(&**lambda)
        }
        _ => None,
    }
}

/// A default as people write it on a command line, or an empty text for what they wouldn't understand.
fn as_word(source: &str) -> String {
    let is_name = |text: &str| {
        !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let is_number = source
        .trim_start_matches('-')
        .starts_with(|c: char| c.is_ascii_digit());
    if source == "true" || source == "false" {
        return source.to_owned();
    }
    if is_number && !source.contains([' ', '(']) {
        return source.replace('_', "");
    }
    if let Some(text) = source
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    {
        let is_plain = !text.contains(['$', '\\', '"', '\n']);
        return if is_plain {
            text.to_owned()
        } else {
            String::new()
        };
    }
    // `.name`, or `Order.name`.
    match source.split_once('.') {
        Some((of, case)) if is_name(case) && (of.is_empty() || is_name(of)) => {
            case.replace('_', "-")
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::as_word;

    #[test]
    fn defaults_as_people_write_them() {
        for (source, word) in [
            ("100", "100"),
            ("1_000", "1000"),
            ("-2.5", "-2.5"),
            ("5s", "5s"),
            ("\"here\"", "here"),
            ("\"$a\"", ""),
            (".last_change", "last-change"),
            ("Order.name", "name"),
            ("true", "true"),
            ("none", ""),
            ("[]", ""),
            ("two()", ""),
            ("1 + 2", ""),
        ] {
            assert_eq!(as_word(source), word, "{source}");
        }
    }
}
