//! What stands behind the dot of a module, whether it is a file or a public module of the library.

use mosaic_base::Symbol;

use crate::checker::Checker;
use crate::decl::{Entry, Inside, ModuleId, PublicId};
use crate::hash::Map;
use crate::library::{MODULES, module_called};

impl Checker<'_> {
    /// All names of a module, also those that it imports or keeps to itself.
    pub fn names_in(&self, inside: Inside) -> &Map<Symbol, Entry> {
        match inside {
            Inside::Module(id) => &self.modules[id].names,
            Inside::Public(id) => &self.publics[id].names,
        }
    }

    /// Something that a module has itself, exported or not.
    pub fn item_in(&self, inside: Inside, name: Symbol) -> Option<Entry> {
        let entry = self.names_in(inside).get(&name).copied();
        entry.filter(|entry| entry.import.is_none())
    }

    /// The names that a module exports, sorted.
    pub fn exported_names(&self, inside: Inside) -> Vec<&'static str> {
        let names = self.names_in(inside).iter();
        let names = names.filter(|(_, entry)| entry.exported && entry.import.is_none());
        let mut names: Vec<&str> = names.map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// Its path as a program writes it: `cards.track_row` or `std.ui`.
    pub fn path_of(&self, inside: Inside) -> String {
        match inside {
            Inside::Module(id) => {
                let module = &self.modules[id];
                // Only `asset` is reached this way, behind the word with this name.
                let word = module.path.strip_prefix("core.").filter(|_| module.is_std);
                word.unwrap_or(&module.path).to_owned()
            }
            Inside::Public(id) => self.publics[id].about.path(),
        }
    }

    /// The public module of the library with a name such as `ui`.
    pub fn public_called(&self, name: &str) -> Option<PublicId> {
        Some(PublicId(module_called(name)? as u32))
    }

    /// Something of the library by its name. What the program declares is never found.
    pub fn library_item(&self, name: &str) -> Option<Entry> {
        self.library.get(&Symbol::new(name)).copied()
    }

    /// What a module knows without an import.
    pub fn known_in(&self, module: ModuleId) -> &Map<Symbol, Entry> {
        match self.modules[module].is_std || !self.project.has_small_prelude() {
            true => &self.library,
            false => &self.prelude,
        }
    }
}

impl PublicId {
    /// `std.ui`
    pub fn is_ui(self) -> bool {
        MODULES[self.0 as usize].name == "ui"
    }
}
