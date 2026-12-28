//! Names of places with clocks of their own, as `facts.is_open` takes them: `Europe/Vienna`.

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus};
use mosaic_ir::{Const, Expr, ExprKind};

use super::Body;

/// All names of the time zone database, version 2025b, sorted. Systems take a few others too, and names are added now and then, so one that isn't here
/// may still be right.
const KNOWN: &str = include_str!("../zones.txt");

impl Body<'_, '_> {
    /// Warns about a name that is written out and that nobody knows, because the place would never be open.
    pub(super) fn must_be_zone(&mut self, zone: &Expr) {
        let ExprKind::Const(Const::Str(name)) = &zone.kind else {
            return;
        };
        let name = name.as_str();
        if KNOWN.lines().any(|known| known == name) {
            return;
        }
        let message = format!("systems know no time zone with the name `{name}`");
        let mut diagnostic = Diagnostic::warning("zone.unknown", zone.span, message);
        let city = name.rsplit('/').next().unwrap_or(name).replace(' ', "_");
        let of_city = |known: &&str| {
            let last = known.rsplit('/').next();
            last.is_some_and(|last| last.eq_ignore_ascii_case(&city))
        };
        let better = (KNOWN.lines().find(of_city)).or_else(|| closest(name, KNOWN.lines()));
        if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("use `{better}`"),
                zone.span,
                format!("{better:?}"),
            );
        } else {
            diagnostic = diagnostic
                .note("it is a continent and a large city with the same clocks: `Europe/Vienna`");
        }
        self.report(diagnostic);
    }
}
