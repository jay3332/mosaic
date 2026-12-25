//! Which component is meant when a program has no `app`.

use mosaic_ir::{CompId, CompKind};

use crate::play::Play;

/// Why there is no picture and no page of a program that has no component.
pub(crate) const NOTHING: &str = "there is nothing to see, because the program has no component";

/// The component with a name or a path. When several modules have one with this name, it is the last.
pub(crate) fn called<'a>(all: &'a [String], name: &str) -> Option<&'a String> {
    let is_it = |path: &&String| *path == name || path.rsplit('.').next() == Some(name);
    all.iter().rfind(is_it)
}

impl Play {
    /// The components of the program itself that can be shown alone, by their paths. The last one is what the file is for, if there is
    /// such a thing: one that others can use, and that comes after what it is made of.
    pub(crate) fn components(&self) -> Vec<String> {
        let own: Vec<_> = self.workspace.files().collect();
        let program = &self.workspace.checked().program;
        // The first window is what the app shows, and with it its routes. Other windows can only be seen by their names.
        let of_app: Vec<CompId> = program
            .app
            .iter()
            .flat_map(|app| {
                let window = app.windows.first().map(|window| window.comp);
                window
                    .into_iter()
                    .chain(app.routes.iter().map(|(_, comp)| *comp))
            })
            .collect();
        let mut all: Vec<_> = program
            .comps
            .iter_enumerated()
            .filter(|(id, _)| !of_app.contains(id))
            .map(|(_, comp)| comp)
            .filter(|comp| own.contains(&comp.span.file) && comp.generics.is_empty())
            .filter(|comp| {
                matches!(
                    comp.kind,
                    CompKind::View | CompKind::Layout(_) | CompKind::Draw(_)
                )
            })
            .collect();
        // One with the name `App` is what is run and built, too.
        all.sort_by_key(|comp| (comp.name == "App", comp.exported));
        all.iter().map(|comp| comp.path.to_string()).collect()
    }
}
