//! Links to places in the program that aren't there, as far as their addresses are written out. The build looks at all others when it has the pages.

use mosaic_base::diagnostic::closest;
use mosaic_base::{Diagnostic, FixStatus, Span};

use super::routes::{Place, fits};
use crate::checker::Checker;

/// An address of a link, as it is written.
#[derive(Clone)]
pub(crate) struct Link {
    pub address: String,
    /// The literal with its quotes.
    pub span: Span,
}

impl Checker<'_> {
    /// Warns about links to places that no route has. `/*rest` is for places that aren't there, so it doesn't count.
    pub(super) fn links_to_places(&mut self, all: &[Vec<Place>]) {
        let mut links = std::mem::take(&mut self.apps.links);
        // What is wrong elsewhere can be the reason why a place isn't known.
        let is_wrong = self.diagnostics.iter().any(Diagnostic::is_error);
        let places: Vec<&Place> = all.iter().flatten().collect();
        let mut places = places.into_iter().filter(|place| !place.is_for_all());
        let Some(first) = places.next().filter(|_| !is_wrong) else {
            return;
        };
        let places: Vec<&Place> = std::iter::once(first).chain(places).collect();
        links.sort_by_key(|link| (link.span.file, link.span.start));
        links.dedup_by_key(|link| link.span);
        for link in links {
            let address = link.address.trim();
            let end = address.find(['?', '#']).unwrap_or(address.len());
            let (path, rest) = address.split_at(end);
            // Files of the program are there under this name, and signs that are written as numbers are read by the build.
            let is_other = path.starts_with("/assets/") || path.contains('%');
            if is_other || places.iter().any(|place| fits(place, path)) {
                continue;
            }
            let message = format!("no page of the program has the address `{path}`");
            let mut diagnostic = Diagnostic::warning("link.broken", link.span, message);
            let known = places.iter().filter_map(|place| place.whole());
            if let Some(near) = closest(path, known) {
                let better = format!("{near}{rest}");
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("write `{better}`"),
                    link.span,
                    format!("{better:?}"),
                );
            }
            self.report(diagnostic);
        }
    }
}
