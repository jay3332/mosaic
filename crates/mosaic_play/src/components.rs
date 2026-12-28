//! Which component is meant when a program has no `app`.

use mosaic_base::FileId;
use mosaic_syntax::ast::ItemKind;

use crate::play::Play;

/// Why there is no picture and no page of a program that has no component.
pub(crate) const NOTHING: &str = "there is nothing to see, because the program has no component";

/// A component that can be shown alone.
pub(crate) struct Component {
    /// `cards.row.Row`
    pub path: String,
    /// `Row`
    pub name: String,
    pub file: FileId,
}

/// The component with a name or a path. When several modules have one with this name, it is the last.
pub(crate) fn called<'a>(all: &'a [Component], name: &str) -> Option<&'a Component> {
    let is_it = |one: &&Component| one.path == name || one.name == name;
    all.iter().rfind(is_it)
}

impl Play {
    /// The components of the program itself that can be shown alone. The last one is what the file is for, if there is such a thing: one
    /// that others can use, and that comes after what it is made of.
    pub(crate) fn components(&self) -> Vec<Component> {
        let mut all = Vec::new();
        for file in self.workspace.files() {
            let module = self.workspace.module_path(file).unwrap_or_default();
            for item in &self.workspace.project().parsed(file).module.items {
                let name = match &item.kind {
                    ItemKind::Component(one) if one.generics.is_empty() => one.name,
                    ItemKind::Layout(one) | ItemKind::Draw(one) => one.name,
                    _ => continue,
                };
                let name = name.name.to_string();
                let path = format!("{module}.{name}");
                all.push((item.exported, Component { path, name, file }));
            }
        }
        // One with the name `App` is what is run and built, too.
        all.sort_by_key(|(exported, one)| (one.name == "App", *exported));
        all.into_iter().map(|(_, one)| one).collect()
    }

    /// Whether the program itself has an `app`.
    pub(crate) fn has_app(&self) -> bool {
        self.workspace.files().any(|file| {
            let items = &self.workspace.project().parsed(file).module.items;
            items
                .iter()
                .any(|item| matches!(item.kind, ItemKind::App(_)))
        })
    }
}
