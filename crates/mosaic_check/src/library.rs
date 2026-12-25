//! What every program sees of the standard library from outside: its names and types.
//!
//! They are the same for every program, so they are made once for the whole process, and each check begins with a copy of them. The large
//! tables of it are shared (see [`mosaic_base::table`]). [`Checker::declare`] always gets the files of the library first, by themselves, and
//! then those of the program. It does so without a copy too, for somebody who changes the library. So a program gets the same from both.

use std::sync::LazyLock;

use mosaic_base::{FileId, Span};

use crate::checker::Checker;
use crate::hash::Set;
use crate::language::Notes;
use crate::look::Look;
use crate::project::{ONLY_STD, Project};
use crate::used::Used;

/// How many entries the tables of the [`Checker`] had when the files came that are being declared. What comes after them is new. What comes
/// before is the library, for which everything is done already.
#[derive(Clone, Copy, Default)]
pub(crate) struct Known {
    pub modules: usize,
    pub structs: usize,
    pub enums: usize,
    pub traits: usize,
    pub contexts: usize,
    pub services: usize,
    pub others: usize,
    pub aliases: usize,
    pub opaque_decls: usize,
    pub funcs: usize,
    pub globals: usize,
    pub extends: usize,
    pub members: usize,
    pub externs: usize,
    pub impls: usize,
    pub kernels: usize,
    pub themes: usize,
}

impl Known {
    fn of(c: &Checker) -> Self {
        Self {
            modules: c.modules.len(),
            structs: c.structs.len(),
            enums: c.enums.len(),
            traits: c.traits.len(),
            contexts: c.contexts.len(),
            services: c.services.len(),
            others: c.others.len(),
            aliases: c.aliases.len(),
            opaque_decls: c.opaque_decls.len(),
            funcs: c.funcs.len(),
            globals: c.globals.len(),
            extends: c.extends.len(),
            members: c.members.len(),
            externs: c.externs.len(),
            impls: c.program.impls.len(),
            kernels: c.kernels.all.len(),
            themes: c.themes.infos.len(),
        }
    }

    /// Whether the library itself is being declared.
    pub fn is_nothing(&self) -> bool {
        self.modules == 0
    }
}

/// The ids of what is new in a table, for the loops that make names and types: see [`Known`].
macro_rules! added {
    ($checker:ident.$table:ident) => {
        $checker.$table.indices_from($checker.known.$table)
    };
}
pub(crate) use added;

/// Makes what every check begins with. Otherwise the first one does it, which takes that one longer.
pub fn get_ready() {
    LazyLock::force(&KEPT[0]);
}

/// The library as every check begins with it, and the same with what is kept to find texts for people.
static KEPT: [LazyLock<Checker<'static>>; 2] = [
    // A copy has no spare room in its lists.
    LazyLock::new(|| Checker::with_library(&ONLY_STD, None, false).clone()),
    LazyLock::new(|| Checker::with_library(&ONLY_STD, None, true).clone()),
];

impl<'a> Checker<'a> {
    /// A checker that knows the library of a project, and checks the code of these files, or of all.
    pub fn new(project: &'a Project, look: Look<'a>, files: Option<Set<FileId>>) -> Self {
        let has_notes = Notes::are_needed(project);
        // Somebody can have changed the library, or ask about a place in it.
        let at = look.at.filter(|at| project.is_std(at.file));
        let is_kept = !look.is_anew && at.is_none() && project.has_usual_library();
        let mut checker = match is_kept {
            true => KEPT[usize::from(has_notes)].clone(),
            false => Self::with_library(project, at, has_notes),
        };
        checker.project = project;
        checker.used = Used::new(&look);
        checker.look = look;
        let is_looked_at = |file| files.as_ref().is_none_or(|files| files.contains(file));
        for module in checker.modules.iter_mut() {
            module.is_looked_at = is_looked_at(&module.file);
        }
        checker.looked_at = files;
        checker
    }

    /// Declares the library. Nothing here may depend on anything else in the project.
    fn with_library(project: &'a Project, at: Option<Span>, has_notes: bool) -> Self {
        let look = Look {
            at,
            ..Look::default()
        };
        let mut checker = Self::empty(project, look);
        checker.notes.is_on = has_notes;
        let files: Vec<FileId> = project.files().filter(|f| project.is_std(*f)).collect();
        checker.take_syntax(&files);
        checker.declare(&files);
        checker.index.settle();
        checker.share();
        checker
    }

    /// Lets the copies for the checks share what is large here. The rest is copied each time, which only takes longer.
    fn share(&mut self) {
        self.program.funcs.share();
        self.program.comps.share();
        self.program.globals.share();
        self.funcs.share();
        self.comps.share();
        self.globals.share();
        self.members.share();
        self.by_name.share();
        self.by_head.share();
        self.index.share();
    }

    /// Finds the names of files and the type of everything that others can see of them: all but code.
    pub fn declare(&mut self, files: &[FileId]) {
        self.known = Known::of(self);
        self.collect(files);
        self.signatures();
        self.declare_templates();
        self.declarations();
    }
}
