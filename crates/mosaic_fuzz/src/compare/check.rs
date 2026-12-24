//! The type checker: it accepts right programs without a word, and finds the mistake in the others.

use mosaic_base::Severity;
use mosaic_check::{Checked, Project, check};
use mosaic_ir::validate::{Stage, validate};

use super::Finding;

/// The path of the only file.
pub const PATH: &str = "app/main.mos";

/// Checks a program of one file.
pub fn checked(source: &str) -> (Project, Checked) {
    let project = Project::single(PATH, source);
    let checked = check(&project);
    (project, checked)
}

/// All that the checker says, for people.
pub fn rendered(project: &Project, checked: &Checked) -> String {
    checked.diagnostics.iter().map(|d| mosaic_base::render::text(project.sources(), d, false)).collect()
}

/// A right program has no errors and no warnings, and what comes out of the checker is well made.
pub fn accepts(source: &str) -> Result<Checked, Finding> {
    let (project, checked) = checked(source);
    // Those of errors first, because a warning can follow from one.
    let of = |severity| checked.diagnostics.iter().find(move |d| d.severity == severity);
    if let Some(first) = of(Severity::Error).or_else(|| of(Severity::Warning)) {
        return Err(Finding::new(format!("check: {}", first.code), rendered(&project, &checked)));
    }
    if let Some(first) = validate(&checked.program, Stage::Checked).first() {
        return Err(Finding::new("check: invalid IR", first.to_string()));
    }
    Ok(checked)
}
