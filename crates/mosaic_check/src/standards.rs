//! What `[standards]` in `mosaic.toml` changes.

use mosaic_base::Severity;

use crate::checker::Checker;

/// The codes that WCAG makes errors begin with this. Which criteria each belongs to is in [`crate::codes::wcag`].
const ACCESS: &str = "access.";

impl Checker<'_> {
    /// Makes the warnings that a program can't have, if it is to meet a standard, errors. They hold for all that is shown, also for what other packages
    /// bring.
    ///
    /// Whoever leaves out warnings that the program allows does so before this. And nothing that asks whether there are errors comes after it, except
    /// for what puts them in order.
    pub fn raise_for_standards(&mut self) {
        let Some(wcag) = self.project.standards().wcag else {
            return;
        };
        let note = format!(
            "it is an error because `mosaic.toml` asks for WCAG {}",
            wcag.name()
        );
        for found in &mut self.diagnostics {
            let is_warning = found.severity == Severity::Warning;
            if is_warning && found.code.starts_with(ACCESS) && !self.project.is_std(found.span.file)
            {
                found.severity = Severity::Error;
                found.notes.push(note.clone());
            }
        }
    }
}
