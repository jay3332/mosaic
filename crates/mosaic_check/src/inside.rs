//! What stands behind the dot of a module, whether it is a file or a public module of the library.

use mosaic_base::Symbol;
use mosaic_ir::TyId;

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

    /// Its path in messages: `cards.track_row` or `std.ui`.
    pub fn path_of(&self, inside: Inside) -> String {
        match inside {
            Inside::Module(id) => {
                let module = &self.modules[id];
                match module.path.strip_prefix("core.") {
                    // `asset` is reached behind the word with this name.
                    Some(name) if module.is_std => name.to_owned(),
                    None if module.is_std => format!("std.{}", module.path),
                    _ => module.path.clone(),
                }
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

    /// Whether only the names of the small prelude are known without an import, and the rules that come with it hold.
    pub fn is_strict(&self) -> bool {
        self.project.has_small_prelude()
    }

    /// Whether something in a type isn't known, so that a mistake there would only follow from another one. With many imports missing,
    /// that happens all the time.
    pub fn is_unclear(&mut self, ty: TyId) -> bool {
        self.is_strict() && self.has_error(ty)
    }

    /// What a module knows without an import.
    pub fn known_in(&self, module: ModuleId) -> &Map<Symbol, Entry> {
        match self.modules[module].is_std || !self.is_strict() {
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
