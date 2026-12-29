//! What every program sees of the standard library from outside: its names and types.
//!
//! They are the same for every program. [`Checker::declare`] always gets the files of the library first, by themselves, and then those of the
//! program. So a check can begin with a copy of what an earlier one has made of the library, see [`Look::is_kept`], and gives the same as one
//! that makes it anew.

use std::sync::{LazyLock, OnceLock};

use mosaic_base::{FileId, Span};
use mosaic_syntax::Parsed;

use crate::checker::Checker;
use crate::language::Notes;
use crate::look::Look;
use crate::project::Project;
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

/// The library alone, for programs that know all of it without an import, and for those that know the small prelude.
static ALONE: [LazyLock<Project>; 2] = [
    LazyLock::new(|| Project::with_prelude(false)),
    LazyLock::new(|| Project::with_prelude(true)),
];

/// The library as checks begin with it, for each of [`ALONE`]: without and with what is kept to find texts for people.
static KEPT: [[OnceLock<Checker<'static>>; 2]; 2] = [
    [OnceLock::new(), OnceLock::new()],
    [OnceLock::new(), OnceLock::new()],
];

/// The library for programs with one of the preludes, from an earlier check if there was one.
fn kept(has_small_prelude: bool, has_notes: bool) -> Checker<'static> {
    let of = usize::from(has_small_prelude);
    let kept = KEPT[of][usize::from(has_notes)].get_or_init(|| {
        // A copy has no spare room in its lists.
        Checker::with_library(&ALONE[of], None, has_notes, &[]).clone()
    });
    kept.clone()
}

impl<'a> Checker<'a> {
    /// A checker that knows the library of a project.
    pub fn new(project: &'a Project, look: Look<'a>, used: Used<'a>) -> Self {
        project.listed.clear();
        let has_notes = Notes::are_needed(project);
        // Somebody can have changed the library, ask about a place in it, or have read only a part of it.
        let at = look.at.filter(|at| project.is_std(at.file));
        let is_kept =
            look.is_kept && at.is_none() && used.icons.is_empty() && project.has_usual_library();
        let mut checker: Checker<'a> = match is_kept {
            true => kept(project.has_small_prelude(), has_notes),
            false => Self::with_library(project, at, has_notes, used.icons),
        };
        checker.project = project;
        checker.opener.turn_to(project);
        checker.look = look;
        checker.used = used.after(checker.used);
        checker
    }

    /// Declares the library. Nothing here may depend on anything else in the project.
    fn with_library(
        project: &'a Project,
        at: Option<Span>,
        has_notes: bool,
        icons: &'a [(FileId, Parsed)],
    ) -> Self {
        let look = Look {
            at,
            ..Look::default()
        };
        let mut checker = Self::empty(project, look);
        checker.notes.is_on = has_notes;
        checker.used = Used::of_library(icons);
        let files: Vec<FileId> = project.files().filter(|f| project.is_std(*f)).collect();
        checker.take_syntax(&files);
        checker.declare(&files);
        checker.index.settle();
        checker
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
