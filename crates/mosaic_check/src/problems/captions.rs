//! Videos that say nothing about captions.

use mosaic_base::Diagnostic;
use mosaic_ir::{CompUse, Const, Expr, ExprKind};

use super::Look;

impl Look<'_> {
    /// Finds a `Video` that is heard, and whose author hasn't thought of who can't hear it: criterion 1.2.2. Whoever writes `captions: none` has.
    pub(super) fn no_captions(&mut self, usage: &CompUse) {
        if !self.is_of_library(usage.comp, "Video") {
            return;
        }
        // Defaults are written in the library.
        let given = |name: &str| {
            let value = self.prop(usage, name);
            value.filter(|value| !(self.in_library)(value.span))
        };
        let is_silent = given("muted").is_some_and(is_yes);
        if given("captions").is_some() || is_silent {
            return;
        }
        let message = "this video says nothing about its captions";
        let found = Diagnostic::warning("access.captions", usage.span, message)
            .note("who can't hear it doesn't know what is said: give it a WebVTT file, such as `captions: asset.text(\"film.vtt\")`")
            .note("if nobody speaks in it, and no other sound of it matters, write `captions: none`");
        self.found.push(found);
    }
}

fn is_yes(value: &Expr) -> bool {
    matches!(value.kind, ExprKind::Const(Const::Bool(true)))
}
