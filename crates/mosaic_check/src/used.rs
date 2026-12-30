//! Checking only as much of the library as a program uses: see [`diagnose`].

use mosaic_base::{FileId, Span, Symbol};
use mosaic_ir::{CompId, EnumId, FuncId, GlobalId, ServiceId, StructId};
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::ItemKind;

use crate::checker::{Checked, Checker, Mention};
use crate::comps::Sort;
use crate::decl::{ModuleId, Owner};
use crate::hash::Set;
use crate::icons::used_icons;
use crate::look::{Look, on_large_stack};
use crate::project::Project;

/// What checked code uses of the library.
#[derive(Clone, Default)]
pub(crate) struct Used<'a> {
    /// The code of the library waits until something uses it.
    is_on: bool,
    /// So does all other code but that of this file.
    shown: Option<FileId>,
    /// Everything that was found, whether it is checked already or not.
    funcs: Set<FuncId>,
    globals: Set<GlobalId>,
    comps: Set<CompId>,
    /// Types that values are read into, such as those out of JSON. What isn't there gets its default, though no code asks for that.
    structs: Set<StructId>,
    enums: Set<EnumId>,
    // What is left to look at.
    open_funcs: Vec<FuncId>,
    open_globals: Vec<GlobalId>,
    open_comps: Vec<CompId>,
    open_structs: Vec<StructId>,
    open_enums: Vec<EnumId>,
    /// Names of components and functions of the library that count as used.
    wanted: Set<Symbol>,
    /// What the themes and the translations of the program need was looked for.
    has_begun: bool,
    /// The files of the library that were read without some of their icons.
    pub icons: &'a [(FileId, Parsed)],
    /// A message needs the names of all icons, so this check stops, and another one has them.
    pub lacks_icons: bool,
}

impl<'a> Used<'a> {
    /// What is needed when the code of the library waits, or is checked with everything else.
    pub fn new(is_on: bool) -> Self {
        Self {
            is_on,
            ..Self::default()
        }
    }

    /// While the library itself is declared, which needs the values of a few constants.
    pub fn of_library(icons: &'a [(FileId, Parsed)]) -> Self {
        Self {
            icons,
            ..Self::new(true)
        }
    }

    /// The same with what the declarations of the library have used, if that matters.
    pub fn after(self, library: Self) -> Self {
        if !self.is_on {
            return self;
        }
        Self {
            is_on: true,
            shown: self.shown,
            wanted: self.wanted,
            icons: self.icons,
            ..library
        }
    }
}

/// Finds everything that is wrong, like [`crate::check`], in a fraction of the time for small programs: of the library, only
/// the code that the program uses is checked.
///
/// The library has no mistakes, so the diagnostics are the same. In the program, functions, constants and components of the
/// library that nothing uses have no code, and the index has no references from there. So this is for telling what is wrong.
/// To run the program, take [`check_for`].
///
/// ```
/// let project = mosaic_check::Project::single("a.mos", "const a: int(where it > 1) = \"b\".count\n");
/// let all = mosaic_check::check(&project).diagnostics;
/// assert_eq!(mosaic_check::diagnose(&project).diagnostics, all);
/// ```
pub fn diagnose(project: &Project) -> Checked {
    check_for(project, &[])
}

/// The same for running parts of a program: components, service implementations and functions of the library with these names have
/// all of their code too, whether the program uses them or not.
///
/// What [`mosaic_ir::mono`] reaches from the program and from them is complete. So don't let it keep more than that, as
/// [`keep_all`](mosaic_ir::mono::MonoOptions::keep_all) and [`exported`](mosaic_ir::mono::MonoOptions::exported) do.
///
/// ```
/// use mosaic_ir::mono::{MonoOptions, mono_with};
///
/// let project = mosaic_check::Project::new();
/// let checked = mosaic_check::check_for(&project, &["Badge"]);
/// let badge = checked.program.comps.iter().find(|comp| comp.name.as_str() == "Badge").unwrap();
/// let options = MonoOptions { roots: vec![badge.path], ..MonoOptions::app() };
/// assert!(mono_with(checked.program, &options).is_ok());
/// ```
pub fn check_for(project: &Project, library: &[&str]) -> Checked {
    check_what_is_used(project, library, None)
}

/// The same for running one file of a program, while somebody writes it: of all others too, only the code that this one uses is checked,
/// and nothing is said about the rest. Tests have no code, and the app has its windows and routes only if it is in this file or if the
/// file shows its routes. What takes the look of the whole program, such as the contrast of colors in the library, isn't looked at.
///
/// So this is as fast as the file and what it needs are small, however large the program is. Mistakes in declarations are still found
/// everywhere.
///
/// ```
/// let mut project = mosaic_check::Project::new();
/// let app = project.add_package("app", "");
/// let shown = project.add_file(app, "row.mos", "import size.{size}\nexport component Row { Text(\"$size\") }\n");
/// project.add_file(app, "size.mos", "export const size = 3\nconst other: int = \"4\"\n");
/// assert!(mosaic_check::check_shown(&project, &[], shown).diagnostics.iter().all(|d| !d.is_error()));
/// ```
pub fn check_shown(project: &Project, library: &[&str], shown: FileId) -> Checked {
    check_what_is_used(project, library, Some(shown))
}

fn check_what_is_used(project: &Project, library: &[&str], shown: Option<FileId>) -> Checked {
    project.parse(project.files().filter(|file| !project.has_icons(*file)));
    let icons = used_icons(project);
    let checked = on_large_stack(|| {
        check_with(project, library, shown, &icons)
            .or_else(|| check_with(project, library, shown, &[]))
    });
    checked.expect("nothing stops it with all icons")
}

/// The same with some of the icons, or all of them without a file in `icons`. `None` if a message needs all.
pub(crate) fn check_with(
    project: &Project,
    library: &[&str],
    shown: Option<FileId>,
    icons: &[(FileId, Parsed)],
) -> Option<Checked> {
    let used = Used {
        shown,
        wanted: library.iter().map(|name| Symbol::new(name)).collect(),
        icons,
        ..Used::new(true)
    };
    Some(Checker::new(project, Look::default(), used).run()?.checked)
}

impl Checker<'_> {
    /// Whether the code of a module is left alone until something uses it, and has no mistakes.
    pub fn is_known_right(&self, module: ModuleId) -> bool {
        let of = &self.modules[module];
        self.used.is_on && (of.is_std || self.used.shown.is_some_and(|shown| shown != of.file))
    }

    /// The same for the library alone.
    pub fn is_of_library(&self, module: ModuleId) -> bool {
        self.used.is_on && self.modules[module].is_std
    }

    /// Whether only one file is shown, which isn't this one.
    pub fn is_out_of_sight(&self, module: ModuleId) -> bool {
        let shown = self.used.shown;
        shown.is_some_and(|shown| shown != self.modules[module].file)
    }

    /// Whether the program runs only as far as one file needs it.
    pub fn is_for_show(&self) -> bool {
        self.used.shown.is_some()
    }

    /// Whether something uses a component.
    pub fn is_used(&self, comp: CompId) -> bool {
        self.used.comps.contains(&comp)
    }

    /// Whether the code of a function waits until something uses it. What an implementation takes over from a service of the
    /// library belongs to the implementation.
    pub fn func_waits(&self, id: FuncId) -> bool {
        let info = &self.funcs[id];
        self.is_known_right(match info.owner {
            Owner::Component(comp) => self.comps[comp].module,
            _ => info.module,
        })
    }

    /// Notes that code uses a function or constant.
    pub fn uses(&mut self, what: Mention) {
        if !self.used.is_on {
            return;
        }
        match what {
            Mention::Func(id) if self.used.funcs.insert(id) => self.used.open_funcs.push(id),
            Mention::Const(id) if self.used.globals.insert(id) => self.used.open_globals.push(id),
            _ => {}
        }
    }

    /// Notes that code makes an instance.
    pub fn uses_comp(&mut self, id: CompId) {
        if self.used.is_on && self.used.comps.insert(id) {
            self.used.open_comps.push(id);
        }
    }

    /// Notes that values of a type may come out of JSON.
    pub fn reads_struct(&mut self, id: StructId) {
        if self.is_of_library(self.structs[id].module) && self.used.structs.insert(id) {
            self.used.open_structs.push(id);
        }
    }

    /// The same for an enum.
    pub fn reads_enum(&mut self, id: EnumId) {
        if self.is_of_library(self.enums[id].module) && self.used.enums.insert(id) {
            self.used.open_enums.push(id);
        }
    }

    /// Notes that code outside of components uses a service, such as `on stop` of an app or a function. For what components consume
    /// see [`Self::uses_defaults`].
    pub fn uses_service(&mut self, id: ServiceId) {
        if let Some(comp) = self.program.services[id].default {
            self.uses_comp(comp);
        }
    }

    /// Checks the code of the library that was used so far, and what that uses in turn.
    pub fn used_code(&mut self) {
        if self.used.is_on && !std::mem::replace(&mut self.used.has_begun, true) {
            // For one file, the look of the whole program isn't looked at.
            if self.used.shown.is_none() {
                self.uses_shaded();
            }
            self.uses_forms();
        }
        let wanted = std::mem::take(&mut self.used.wanted);
        if !wanted.is_empty() {
            let comps = self.comps.iter_enumerated();
            let named =
                comps.filter(|(_, c)| wanted.contains(&c.name) && self.is_known_right(c.module));
            for id in named.map(|(id, _)| id).collect::<Vec<_>>() {
                self.uses_comp(id);
            }
            let funcs = self.funcs.iter_enumerated();
            let funcs = funcs.filter(|(_, f)| self.is_known_right(f.module));
            let named = funcs.filter(|(id, _)| wanted.contains(&self.program.funcs[*id].name));
            for id in named.map(|(id, _)| id).collect::<Vec<_>>() {
                self.uses(Mention::Func(id));
            }
        }
        loop {
            // Components come last, as they do when everything is checked: the types of functions are all known then.
            if let Some(id) = self.used.open_funcs.pop() {
                self.used_func(id);
            } else if let Some(id) = self.used.open_globals.pop() {
                self.global(id);
            } else if let Some(id) = self.used.open_comps.pop() {
                let info = &self.comps[id];
                let is_other = matches!(info.sort, Sort::Made | Sort::Template(_));
                if !is_other && self.is_known_right(info.module) {
                    for (_, func) in self.program.comps[id].funcs.clone() {
                        self.uses(Mention::Func(func));
                        self.function_body(func);
                    }
                    self.member_code(id);
                }
            } else if let Some(id) = self.used.open_structs.pop() {
                self.defaults_of_struct(id);
            } else if let Some(id) = self.used.open_enums.pop() {
                self.defaults_of_enum(id);
            } else if !self.uses_services() {
                return;
            }
        }
    }

    /// Notes everything of the library that has a background, if the program has a theme of its own: its colors must be right there
    /// too, whether the program uses it or not. See [`Self::note_shades`].
    fn uses_shaded(&mut self) {
        let mut themes = self.themes.infos.indices();
        if !themes.any(|theme| self.is_own_theme(theme)) {
            return;
        }
        let mut names: Set<Span> = Set::default();
        for module in self.modules.iter().filter(|module| module.is_std) {
            for item in &module.ast.items {
                let name = match &item.kind {
                    ItemKind::Component(component) => component.name.span,
                    ItemKind::Template(template) => template.name.span,
                    _ => continue,
                };
                if self.text(item.span).contains("background") {
                    names.insert(name);
                }
            }
        }
        for id in self.comps.indices() {
            if names.contains(&self.program.comps[id].span)
                && self.comps[id].sort == Sort::Component
            {
                self.uses_comp(id);
            }
        }
        for id in self.templates.infos.indices() {
            if names.contains(&self.templates.infos[id].ast.name.span) {
                self.template_says(id, None);
            }
        }
    }

    /// Notes the implementations that services have by themselves, for all services that checked components consume, and the functions
    /// of services that others implement: what those say decides what these may do. Says whether there is something new.
    fn uses_services(&mut self) -> bool {
        let (mut found, mut funcs) = (Vec::new(), Vec::new());
        for (id, comp) in self.program.comps.iter_enumerated() {
            if self.used.comps.contains(&id) || !self.is_known_right(self.comps[id].module) {
                let services = comp.consumes.iter();
                found
                    .extend(services.filter_map(|service| self.program.services[*service].default));
                if let Some(implements) = &comp.implements {
                    let service = &self.program.services[implements.service];
                    found.extend(service.default);
                    funcs.extend(&service.methods);
                }
            }
        }
        found.into_iter().for_each(|comp| self.uses_comp(comp));
        for func in funcs {
            self.uses(Mention::Func(func));
        }
        !self.used.open_comps.is_empty() || !self.used.open_funcs.is_empty()
    }

    fn used_func(&mut self, id: FuncId) {
        if self.func_waits(id) {
            self.function_body(id);
        }
        // Whoever implements it decides what it does.
        let mut behind: Vec<FuncId> = Vec::new();
        let place = |methods: &[FuncId]| methods.iter().position(|method| *method == id);
        match self.funcs[id].owner {
            Owner::Trait(of) => {
                if let Some(at) = place(&self.program.traits[of].methods) {
                    let impls = self.program.impls.iter().filter(|i| i.of == of);
                    behind.extend(impls.filter_map(|i| i.methods.get(at)));
                }
                // `mono` writes functions of these for structs, and they call the others.
                if [self.lang.hashed, self.lang.binary].contains(&Some(of)) {
                    behind.extend(&self.program.traits[of].methods);
                }
            }
            Owner::Service(of) => {
                self.uses_service(of);
                if let Some(at) = place(&self.program.services[of].methods) {
                    let all = self
                        .program
                        .comps
                        .iter()
                        .filter_map(|c| c.implements.as_ref());
                    let all = all.filter(|i| i.service == of);
                    behind.extend(all.filter_map(|i| i.methods.get(at)));
                }
            }
            _ => {}
        }
        for func in behind {
            self.uses(Mention::Func(func));
        }
    }
}
