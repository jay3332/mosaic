//! Checking only as much of the library as a program uses: see [`diagnose`].

use mosaic_ir::{CompId, FuncId, GlobalId};
use mosaic_syntax::ast::{Item, ItemKind};

use crate::checker::{Checked, Checker, Mention};
use crate::comps::Sort;
use crate::decl::{ModuleId, Owner};
use crate::hash::Set;
use crate::look::{Look, on_large_stack};
use crate::project::Project;

/// What checked code uses of the library.
#[derive(Default)]
pub(crate) struct Used {
    /// The code of the library waits until something uses it.
    is_on: bool,
    /// Everything that was found, whether it is checked already or not.
    funcs: Set<FuncId>,
    globals: Set<GlobalId>,
    comps: Set<CompId>,
    // What is left to look at.
    open_funcs: Vec<FuncId>,
    open_globals: Vec<GlobalId>,
    open_comps: Vec<CompId>,
}

/// Finds everything that is wrong, like [`crate::check`], in a fraction of the time for small programs: of the library, only
/// the code that the program uses is checked. With a theme of its own it takes as long as `check`.
///
/// The library has no mistakes, so the diagnostics are the same. In the program, functions, constants and components of the
/// library that nothing uses have no code, and the index has no references from there. So this is for telling what is wrong,
/// and not for running the program.
///
/// ```
/// let project = mosaic_check::Project::single("a.mos", "const a: int(where it > 1) = \"b\".count\n");
/// let all = mosaic_check::check(&project).diagnostics;
/// assert_eq!(mosaic_check::diagnose(&project).diagnostics, all);
/// ```
pub fn diagnose(project: &Project) -> Checked {
    project.parse_all();
    let looked = on_large_stack(|| {
        let mut checker = Checker::new(project, Look::default());
        checker.used.is_on = true;
        checker.run()
    });
    looked.expect("nothing stops it").checked
}

impl Checker<'_> {
    /// Looks at the whole library after all if the program has a theme. Its colors have to fit everything that shows them, also
    /// components that the program doesn't use.
    pub fn themes_need_all(&mut self) {
        let is_theme = |item: &Item| matches!(item.kind, ItemKind::Theme(_));
        let own = self.modules.iter().filter(|module| !module.is_std);
        if own.flat_map(|module| &module.ast.items).any(is_theme) {
            self.used.is_on = false;
        }
    }

    /// Whether the code of a module is left alone until something uses it, and has no mistakes.
    pub fn is_known_right(&self, module: ModuleId) -> bool {
        self.used.is_on && self.modules[module].is_std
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

    /// Checks the code of the library that was used so far, and what that uses in turn.
    pub fn used_code(&mut self) {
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
            } else {
                return;
            }
        }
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
            }
            Owner::Service(of) => {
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
