//! `@allow(code, "why")`: a warning that is right in general and wrong in one place.

use mosaic_base::{Diagnostic, FixStatus, Severity, Span, Symbol};
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::{Annotation, AnnotationPart, Ident};

use crate::checker::Checker;
use crate::codes;
use crate::suggest::similar;

/// The prover gives this one too, after the checker, which then can't say that nothing gives it.
const GIVEN_LATER: &str = "layout.overflow";

/// What an annotation allows, if it is written as it should be.
struct Allowed<'a> {
    at: &'a Annotation,
    code: Symbol,
    is_used: bool,
}

/// The code in an annotation, if there is a reason for it.
fn code(annotation: &Annotation) -> Option<Ident> {
    match &annotation.parts[..] {
        [AnnotationPart::Name(code), AnnotationPart::Text(reason)] => {
            (!reason.value.trim().is_empty()).then_some(*code)
        }
        _ => None,
    }
}

fn covers(annotation: &Annotation, at: Span) -> bool {
    let mut covers = annotation.covers.iter();
    covers.any(|part| part.start <= at.start && at.start <= part.end)
}

/// Whether the program allows a warning at its place, for warnings that come from elsewhere than the checker.
pub fn is_allowed(parsed: &Parsed, warning: &Diagnostic) -> bool {
    warning.severity == Severity::Warning
        && parsed.module.annotations.iter().any(|annotation| {
            covers(annotation, warning.span)
                && code(annotation).is_some_and(|code| code.name == warning.code)
        })
}

impl Checker<'_> {
    /// Leaves out the warnings that the program allows, and reports what is wrong with that.
    pub fn allow_warnings(&mut self) {
        // Where something is wrong, or wasn't looked at, a warning may only be missing for the time being.
        let is_whole = self.look.files.is_none()
            && !self.is_for_show()
            && !self.diagnostics.iter().any(Diagnostic::is_error);
        let mut problems = Vec::new();
        for module in &self.modules {
            let parsed = self.parsed(module.file);
            if parsed.module.annotations.is_empty() {
                continue;
            }
            let text = &self.project.sources.file(module.file).text;
            let mut allowed: Vec<Allowed<'_>> = Vec::new();
            for annotation in &parsed.module.annotations {
                match code(annotation) {
                    Some(code) => match wrong_code(code) {
                        Some(problem) => problems.push(problem),
                        None => allowed.push(Allowed {
                            at: annotation,
                            code: code.name,
                            is_used: false,
                        }),
                    },
                    // The parser has said what is wrong with it.
                    None if !parsed.is_ok() => {}
                    None => problems.push(odd_parts(annotation)),
                }
            }
            self.diagnostics.retain(|d| {
                if d.span.file != module.file || d.severity != Severity::Warning {
                    return true;
                }
                let mut is_shown = true;
                let of_this = |one: &&mut Allowed<'_>| one.code == d.code && covers(one.at, d.span);
                for one in allowed.iter_mut().filter(of_this) {
                    one.is_used = true;
                    is_shown = false;
                }
                is_shown
            });
            let is_own = (self.project.root()).is_none_or(|root| root == module.package);
            if is_whole && is_own {
                let unused = allowed.iter().filter(|one| !one.is_used);
                let unused = unused.filter(|one| one.code != GIVEN_LATER);
                problems.extend(unused.map(|one| not_needed(text, one)));
            }
        }
        self.diagnostics.extend(problems);
    }
}

fn wrong_code(code: Ident) -> Option<Diagnostic> {
    let (code, at) = (code.name.as_str(), code.span);
    let error = |message: String| Diagnostic::error("annotation.argument", at, message);
    match codes::explain(code) {
        Some(entry) if entry.severity == Severity::Warning => None,
        Some(_) => Some(error(format!(
            "`{code}` is an error, and only warnings can be allowed"
        ))),
        None => {
            let warnings = codes::all().filter(|entry| entry.severity == Severity::Warning);
            let diagnostic = error(format!("there is no warning `{code}`"));
            Some(match similar(code, warnings.map(|entry| entry.code)) {
                Some(known) => {
                    diagnostic.fix(FixStatus::Likely, format!("use `{known}`"), at, known)
                }
                None => diagnostic,
            })
        }
    }
}

fn odd_parts(annotation: &Annotation) -> Diagnostic {
    let example = "`@allow(layout.overflow, \"it is meant to run off the edge\")`";
    let (at, message) = match &annotation.parts[..] {
        [AnnotationPart::Name(code)] => (code.span, "`@allow` needs a reason"),
        [AnnotationPart::Name(_), AnnotationPart::Text(reason)] => (
            reason.span,
            "`@allow` needs a reason, and this text is empty",
        ),
        _ => (
            annotation.span,
            "`@allow` takes the name of one warning and a reason",
        ),
    };
    Diagnostic::error("annotation.argument", at, message).note(format!(
        "whoever reads it later sees why the warning is wrong here: {example}"
    ))
}

fn not_needed(text: &str, one: &Allowed<'_>) -> Diagnostic {
    let span = one.at.span;
    let after = &text[span.end as usize..];
    let gap = after.len() - after.trim_start().len();
    let all = Span {
        end: span.end + gap as u32,
        ..span
    };
    let message = format!(
        "nothing here gives `{}`, so there is nothing to allow",
        one.code
    );
    Diagnostic::warning("annotation.unused", span, message).fix(
        FixStatus::Certain,
        "remove it",
        all,
        "",
    )
}
