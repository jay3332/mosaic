//! What editors ask while a program is written: only some files matter, and what could stand in a place.

use std::sync::atomic::{AtomicBool, Ordering};

use mosaic_base::{FileId, Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};

use crate::checker::{Checked, Checker};
use crate::decl::{Def, Inside, ModuleId, TypeDef};
use crate::index::DefinitionId;
use crate::library::EVERYTHING;
use crate::project::Project;
use crate::syms::sym;
use crate::types::{TypeScope, Wanted};
use crate::used::Used;

/// What [`look`] looks at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Look<'a> {
    /// The code of these files is checked. Of all others only what can be seen from outside is known, so the diagnostics
    /// and the program are incomplete. The index has everything about these files, and all definitions of others.
    pub files: Option<&'a [FileId]>,
    /// Of these files, only the code of the declaration at this place is checked, with everything in it. The index has everything
    /// about that, and of the other declarations what can be seen from outside.
    pub code: Option<Span>,
    /// A name for which [`Looked::here`] tells what could stand in its place. It should be one that doesn't exist, because
    /// the program is checked with it. An empty span asks only for the call around it.
    pub at: Option<Span>,
    /// The work ends early, without a result, when this becomes true.
    pub stop: Option<&'a AtomicBool>,
    /// If [`Look::files`] says nothing, only the code of the library that the program uses is checked, as by [`crate::diagnose`].
    pub only_used: bool,
    /// What programs see of the library is taken from an earlier look in this process, if that wasn't changed. The result is the same, sooner,
    /// for some memory. This is for somebody who looks again and again.
    pub is_kept: bool,
    /// What is said about [`Look::files`] is the same as when everything is looked at, as far as [`crate::first_look`] tells it. This takes more
    /// time.
    pub is_first: bool,
}

/// What [`look`] gives.
#[derive(Debug)]
pub struct Looked {
    /// What was found out, complete if [`Look::files`] says nothing.
    pub checked: Checked,
    /// What could stand in the place of [`Look::at`].
    pub here: Here,
}

/// What could stand in a place. Types and definitions are those of [`Looked::checked`].
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// The type that is expected there, as far as it is known.
    pub wanted: Option<TyId>,
    /// All that has a name there, from the nearest: a name that is there twice means the first one.
    pub choices: Vec<Choice>,
    /// Where a value can stand: the members of the expected type that have it, which stand after a `.` alone.
    pub implied: Vec<Choice>,
    /// Where a value can stand: the tokens of the expected type, with their groups.
    pub tokens: Vec<(Symbol, Choice)>,
    /// The innermost call around the place.
    pub call: Option<Called>,
}

/// Something with a name that could stand in a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choice {
    /// Its name.
    pub name: Symbol,
    /// What it is.
    pub kind: ChoiceKind,
    /// The type of the value, or of what a function gives, with the type arguments of the place in it.
    pub ty: Option<TyId>,
    /// Its definition. Things that are built into the language have none.
    pub definition: Option<DefinitionId>,
    /// Where it comes from.
    pub origin: Origin,
}

/// What a [`Choice`] is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChoiceKind {
    /// A variable, parameter or name in a pattern.
    Variable,
    /// `property` of a component.
    Property,
    /// `state`
    State,
    /// `computed`
    Computed,
    /// `event` of a component.
    Event,
    /// A field of a struct.
    Field,
    /// Something that is called.
    Func,
    /// A case of an enum. With a payload it is called.
    Case {
        /// It has a payload.
        payload: bool,
    },
    /// A constant.
    Const,
    /// A type.
    Type,
    /// A trait.
    Trait,
    /// A module, whose items stand after a `.`.
    Module,
    /// `component`, `layout`, `draw` and `platform`
    Component,
    /// `service`
    Service,
    /// `context`
    Context,
    /// A group of tokens, which stand after a `.`.
    Group,
    /// A token.
    Token,
    /// A fact such as `dark` or `hovered`.
    Fact,
    /// Everything else: `template`, `theme`, `gesture`, `kernel` and `app`.
    Other,
}

/// Where a [`Choice`] comes from, from the nearest.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Origin {
    /// It is a member of what stands before the dot, or of the type that is expected.
    Member,
    /// The function around the place.
    Local,
    /// The component, service or type around it.
    Instance,
    /// The module.
    Module,
    /// The standard library.
    Library,
    /// This public module of the library, such as `ui`. It has to be imported first.
    Importable(&'static str),
}

/// A call around a place.
#[derive(Clone, Debug)]
pub struct Called {
    /// The name of what is called.
    pub name: Span,
    /// The parentheses with everything between them.
    pub parens: Span,
    /// Its parameters or properties.
    pub params: Vec<Parameter>,
    /// How many of the parameters are its own. The others are those that every view has.
    pub own_params: usize,
    /// Events of a view that can be handled.
    pub events: Vec<Parameter>,
    /// How many of the events are its own.
    pub own_events: usize,
    /// What it gives. A view has no type here.
    pub gives: Option<TyId>,
}

/// A parameter, property or event of something that is called.
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    /// The name, empty if it can't be named.
    pub name: Symbol,
    /// The type of a value. Events have none.
    pub ty: Option<TyId>,
    /// Where it is declared.
    pub declared: Span,
    /// Its definition, if it has one of its own.
    pub definition: Option<DefinitionId>,
    /// The call can leave it out.
    pub is_optional: bool,
    /// The call has it already.
    pub is_given: bool,
}

/// Checks a project like [`crate::check`], with an eye on what an editor needs now. `None` if it was stopped.
///
/// ```
/// # use mosaic_check::{Look, Project, look};
/// # use mosaic_base::Span;
/// let text = "export func half(size: int) -> int = si";
/// let project = Project::single("a.mos", text);
/// let file = project.find("a.mos").unwrap();
/// let end = text.len() as u32;
/// let at = Some(Span::new(file, end - 2, end));
/// let looked = look(&project, &Look { files: Some(&[file]), at, ..Look::default() }).unwrap();
/// assert_eq!(looked.here.choices[0].name, "size");
/// ```
pub fn look(project: &Project, look: &Look) -> Option<Looked> {
    on_large_stack(|| look_on_this_thread(project, look))
}

/// Trees can be as deep as the parser allows, whatever thread this is called on.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn on_large_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(LOOK_STACK)
            .spawn_scoped(scope, work)
            .expect("starting a thread")
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// WebAssembly has no threads. There the module says how large the one stack is.
#[cfg(target_family = "wasm")]
pub(crate) fn on_large_stack<T>(work: impl FnOnce() -> T) -> T {
    work()
}

/// The stack that [`look_on_this_thread`] needs, in bytes.
pub const LOOK_STACK: usize = 256 << 20;

/// The same as [`look`] for callers whose thread has a stack of [`LOOK_STACK`] bytes. One that looks again and again is faster with
/// this, because the allocator keeps its memory ready.
pub fn look_on_this_thread(project: &Project, look: &Look) -> Option<Looked> {
    project.parse_all();
    let used = Used::new(look.only_used && look.files.is_none());
    Checker::new(project, *look, used).run()
}

impl Checker<'_> {
    /// Whether nobody waits for the result any more, or needs another one.
    pub fn is_stopped(&self) -> bool {
        let stop = self.look.stop;
        self.used.lacks_icons || stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }

    /// Whether the code of a module is checked.
    pub fn is_looked_at(&self, module: ModuleId) -> bool {
        let file = self.modules[module].file;
        self.look.files.is_none_or(|files| files.contains(&file))
    }

    /// The same for a declaration, or for code in it, whose place is this, if that is known.
    pub fn is_code_looked_at(&self, module: ModuleId, place: Option<Span>) -> bool {
        let is_there = |only: Span| {
            place.is_none_or(|place| {
                place.file == only.file && only.start <= place.start && place.end <= only.end
            })
        };
        self.is_looked_at(module) && self.only.is_none_or(is_there)
    }

    /// Finds the declarations for [`Look::code`]. A place between two belongs to both.
    pub fn find_only(&mut self) {
        let Some(at) = self.look.code else {
            return;
        };
        let items = self.project.parsed(at.file).module.items.iter();
        let touched = items.map(|item| item.span);
        let touched = touched.filter(|item| item.start <= at.end && at.start <= item.end);
        self.only = Some(touched.reduce(Span::to).unwrap_or(at));
    }

    /// Whether an editor asks what could stand in the place of this name.
    pub fn is_here(&self, name: Span) -> bool {
        self.look.at == Some(name)
    }

    /// Notes what could stand in the place that an editor asks about. Code can be checked several times, and what was
    /// found with an expected type says more.
    pub fn found_here(&mut self, wanted: Option<TyId>, choices: Vec<Choice>) {
        let wanted = wanted.filter(|w| !self.has_error(*w) && *w != TypeTable::VOID);
        if self.here.choices.is_empty() || wanted.is_some() || self.here.wanted.is_none() {
            self.here.wanted = wanted;
            self.here.choices = choices;
        }
    }

    /// Notes a call around the place that an editor asks about.
    pub fn call_here(&mut self, called: Called) {
        let outer = self.here.call.as_ref();
        if outer.is_none_or(|outer| called.parens.len() <= outer.parens.len()) {
            self.here.call = Some(called);
        }
    }

    /// Whether an editor asks about a place in these parentheses.
    pub fn is_here_in(&self, parens: Span) -> bool {
        self.look.at.is_some_and(|at| {
            at.file == parens.file && parens.start < at.start && at.end <= parens.end
        })
    }

    /// The items of another module, when an editor asks about the name after its dot.
    pub fn items_here(&mut self, inside: Inside, name: Span, from: ModuleId) {
        if !self.is_here(name) {
            return;
        }
        let is_own = inside == Inside::Module(from);
        let names = self.names_in(inside).iter();
        let names = names.filter(|(_, e)| e.import.is_none() && (e.exported || is_own));
        let entries: Vec<(Symbol, Def)> = names.map(|(name, e)| (*name, e.def)).collect();
        let choices = entries.into_iter();
        let choices = choices.filter_map(|(name, def)| self.choice(name, def, Origin::Member));
        let choices = sorted(choices.collect());
        self.found_here(None, choices);
    }

    /// The names of a module and the library, for the place of a name that an editor asks about.
    pub fn names_here(&mut self, name: Span, module: ModuleId, wanted: Wanted) {
        if self.is_here(name) {
            let choices = self.module_choices(module, wanted);
            self.found_here(None, choices);
        }
    }

    /// The types that can be named, for the place of a type that an editor asks about.
    pub fn types_here(&mut self, name: Span, scope: &TypeScope) {
        if !self.is_here(name) {
            return;
        }
        let mut choices = Vec::new();
        for (i, (param, def)) in scope.names.iter().enumerate().rev() {
            choices.push(Choice {
                name: *param,
                kind: ChoiceKind::Type,
                ty: Some(self.ty(Ty::Param(i as u32, *param))),
                definition: Some(*def),
                origin: Origin::Local,
            });
        }
        if scope.this.is_some() {
            choices.push(Choice {
                name: sym().self_type,
                kind: ChoiceKind::Type,
                ty: scope.this,
                definition: None,
                origin: Origin::Local,
            });
        }
        choices.extend(self.module_choices(scope.module, Wanted::Type));
        self.found_here(None, choices);
    }

    /// The names of a module and the library that can stand where this is wanted.
    pub fn module_choices(&mut self, module: ModuleId, wanted: Wanted) -> Vec<Choice> {
        let own = self.modules[module].names.iter();
        let own = own.map(|(name, e)| (*name, e.def, Origin::Module));
        let library = self.known_in(module).iter();
        let library = library.map(|(name, e)| (*name, e.def, Origin::Library));
        let mut all: Vec<(Symbol, Def, Origin)> = own.chain(library).collect();
        if !self.modules[module].is_std {
            let services = self.behind_words.iter();
            let services = services.filter(|_| wanted == Wanted::Need);
            all.extend(services.map(|(name, e)| (*name, e.def, Origin::Library)));
            let known = &self.modules[module].names;
            for public in self.publics.iter().filter(|p| p.about.name != EVERYTHING) {
                let origin = Origin::Importable(public.about.name);
                let others = public.names.iter();
                let others = others.filter(|(name, _)| !known.contains_key(*name));
                all.extend(others.map(|(name, e)| (*name, e.def, origin)));
            }
        }
        let mut out = Vec::new();
        for (name, def, origin) in all {
            // Modules have something of any kind.
            if wanted.accepts(def) || def.inside().is_some() {
                out.extend(self.choice(name, def, origin));
            }
        }
        sorted(out)
    }

    fn choice(&mut self, name: Symbol, def: Def, origin: Origin) -> Option<Choice> {
        use mosaic_syntax::ast::ItemKind;
        let mut ty = None;
        let kind = match def {
            Def::Error => return None,
            Def::Type(def) => {
                if let TypeDef::Plain(plain) = def {
                    ty = Some(plain);
                }
                ChoiceKind::Type
            }
            Def::Trait(_) => ChoiceKind::Trait,
            Def::Func(id) => {
                ty = self.funcs[id].sig.as_ref().map(|sig| sig.ret);
                match self.is_foreign_const(id) {
                    true => ChoiceKind::Const,
                    false => ChoiceKind::Func,
                }
            }
            Def::Const(id) => {
                self.global(id);
                ty = Some(self.program.globals[id].ty);
                ChoiceKind::Const
            }
            Def::Module(_) | Def::Public(_) => ChoiceKind::Module,
            Def::Service(_) => ChoiceKind::Service,
            Def::Context(id) => {
                ty = Some(self.program.contexts[id].ty);
                ChoiceKind::Context
            }
            Def::Other(id) => match &self.others[id].item.kind {
                ItemKind::Component(_)
                | ItemKind::Layout(_)
                | ItemKind::Draw(_)
                | ItemKind::Platform(_) => {
                    let sig = self.view_sig(id);
                    ty = Some(sig.map_or(TypeTable::VIEW, |sig| sig.shows().ty()));
                    ChoiceKind::Component
                }
                _ => ChoiceKind::Other,
            },
        };
        Some(Choice {
            name,
            kind,
            ty: ty.filter(|ty| *ty != TypeTable::ERROR),
            definition: self.definition_of(def),
            origin,
        })
    }
}

/// Brings choices into an order that doesn't depend on hashes: by where they come from, then by name.
pub(crate) fn sorted(mut choices: Vec<Choice>) -> Vec<Choice> {
    choices.sort_by_key(|c| (c.origin, c.name.as_str()));
    choices
}
