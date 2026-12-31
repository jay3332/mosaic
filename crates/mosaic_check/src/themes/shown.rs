//! Which themes a program can show, and which ones only its tests and explorations do.
//!
//! A theme beside tests says nothing about the program. So it is only looked at together with what these tests show.

use std::sync::Arc;

use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CompId, Const, ContextId, Expr, ExprKind, FuncId, GlobalId, Program, ServiceId, ThemeId,
    TokenId, TyId, TypeTable,
};
use mosaic_syntax::ast::ItemKind;

use crate::checker::Checker;
use crate::hash::{Map, Set};

/// The themes that the project names, by who can show them. Those that only unused code of a library names are missing.
#[derive(Clone, Default)]
pub(crate) struct Shown {
    /// Those of the program. They count for everything in it.
    program: Set<ThemeId>,
    /// Those of tests and explorations alone, each with what they show.
    tests: Map<ThemeId, Arc<InTests>>,
}

/// What the tests and explorations use that name a theme.
#[derive(Default)]
pub(crate) struct InTests {
    pub comps: Set<CompId>,
    pub tokens: Set<TokenId>,
    /// Where expressions stand that are colors.
    pub colors: Set<Span>,
}

impl Checker<'_> {
    /// Finds out who can show the themes that are named. The app must be complete, with its routes.
    pub(super) fn find_shown_themes(&mut self) {
        let Some(ty) = self.theme_ty().filter(|_| !self.themes.named.is_empty()) else {
            return;
        };
        let graph = Graph::of(&self.program, ty);
        let tests = graph.reach(graph.tests.clone());
        let mut program = graph.reach(self.starts(&graph));
        // What nobody uses yet counts as if the program did.
        let left = self.own_nodes(&graph).filter(|node| {
            let is_of_test = graph.owner(*node).is_some_and(|comp| tests.contains(comp));
            !tests.contains(*node) && !program.contains(*node) && !is_of_test
        });
        let left: Vec<usize> = left.collect();
        graph.spread(&mut program, left);

        let mut shown = Shown::default();
        for node in program.iter() {
            shown.program.extend(&graph.nodes[node].themes);
        }
        if let Some(app) = &self.themes.app {
            shown.program.extend([app.light, app.dark]);
            if app.has_terminal {
                shown.program.extend([app.terminal, app.terminal_dark]);
            }
        }
        if self.program.app.is_none() {
            let themes = self.themes.infos.iter_enumerated();
            let exported = themes.filter(|(id, info)| {
                self.is_own_theme(*id)
                    && info
                        .item
                        .is_some_and(|item| self.others[item].item.exported)
            });
            shown.program.extend(exported.map(|(id, _)| id));
        }
        // Names that aren't in the code itself: it only has the dark or light form, or makes that while it runs.
        let mut open = Vec::new();
        for (theme, place) in &self.themes.named {
            if shown.program.contains(theme) {
                continue;
            }
            let naming = |node: &usize| graph.nodes[*node].themes.contains(theme);
            if tests.iter().any(|node| naming(&node)) {
                shown.tests.insert(*theme, Arc::new(graph.in_tests(naming)));
            } else {
                open.push((*theme, *place));
            }
        }
        open.sort_unstable_by_key(|(theme, _)| *theme);
        for (theme, place) in open {
            let is_form = |form: ThemeId, of: ThemeId| self.form_of(form) == Some(of);
            let is_near = |other: &ThemeId| is_form(theme, *other) || is_form(*other, theme);
            let near = shown.tests.keys().copied().filter(is_near).min();
            if shown.program.iter().any(is_near) {
                shown.program.insert(theme);
            } else if let Some(tests) = near.and_then(|near| shown.tests.get(&near)).cloned() {
                shown.tests.insert(theme, tests);
            } else if self.is_own_place(place) {
                shown.program.insert(theme);
            }
        }
        let bases = self.test_bases(&shown);
        shown.tests.extend(bases);
        self.themes.shown = Some(shown);
    }

    /// The themes of the project that nothing names, and that only themes of tests extend.
    fn test_bases(&self, shown: &Shown) -> Vec<(ThemeId, Arc<InTests>)> {
        let mut found = Vec::new();
        for (base, info) in self.themes.infos.iter_enumerated() {
            let is_known = shown.program.contains(&base) || shown.tests.contains_key(&base);
            let extends = |theme: ThemeId| self.theme_chain(theme).any(|id| id == base);
            if is_known
                || info.item.is_none()
                || !self.is_own_theme(base)
                || shown.program.iter().any(|theme| extends(*theme))
            {
                continue;
            }
            let mut all = InTests::default();
            for (_, tests) in shown.tests.iter().filter(|(theme, _)| extends(**theme)) {
                all.comps.extend(&tests.comps);
                all.tokens.extend(&tests.tokens);
                all.colors.extend(&tests.colors);
            }
            if !all.tokens.is_empty() {
                found.push((base, Arc::new(all)));
            }
        }
        found
    }

    /// Whether the program or its tests can show a theme that is named.
    pub(super) fn is_shown(&self, theme: ThemeId) -> bool {
        let shown = self.themes.shown.as_ref();
        shown.is_none_or(|s| s.program.contains(&theme) || s.tests.contains_key(&theme))
    }

    /// What a theme is looked at with, if only tests and explorations show it.
    pub(super) fn in_tests(&self, theme: ThemeId) -> Option<&Arc<InTests>> {
        let shown = self.themes.shown.as_ref()?;
        let mut reached = self.themes.reached.iter().flatten();
        if let Some(of) = reached.find(|of| of.theme == theme) {
            let from = of.from.filter(|_| of.is_of_test)?;
            let of_form = || shown.tests.get(&self.form_of(from)?);
            return shown.tests.get(&from).or_else(of_form);
        }
        if shown.program.contains(&theme) {
            return None;
        }
        let own = shown.tests.get(&theme);
        own.or_else(|| shown.tests.get(&self.form_of(theme)?))
    }

    /// The theme of which this one is only the dark or the light form.
    fn form_of(&self, theme: ThemeId) -> Option<ThemeId> {
        let info = &self.themes.infos[theme];
        info.base.filter(|_| info.item.is_none())
    }

    fn is_own_place(&self, place: Span) -> bool {
        let mut modules = self.modules.iter_enumerated();
        modules.any(|(id, module)| module.file == place.file && self.is_own(id))
    }

    /// Where a program begins: with its app, or with all that others can use if it has none.
    fn starts(&self, graph: &Graph<'_>) -> Vec<usize> {
        if self.program.app.is_some() {
            return vec![graph.app];
        }
        let mut constants: Set<Span> = Set::default();
        for module in &self.modules {
            for item in module.ast.items.iter().filter(|item| item.exported) {
                if let ItemKind::Const(of) = &item.kind {
                    constants.insert(of.name.span);
                }
            }
        }
        let is_exported = |node: &usize| match graph.what(*node) {
            What::Func(id) => self.funcs[id].exported,
            What::Comp(id) => self.program.comps[id].exported,
            What::Global(id) => {
                let info = self.globals.get(id);
                info.is_some_and(|i| i.owner.is_some() || constants.contains(&i.ast.name.span))
            }
        };
        self.own_nodes(graph).filter(is_exported).collect()
    }

    /// The functions, components and constants of the package that is checked.
    fn own_nodes<'g>(&'g self, graph: &'g Graph<'_>) -> impl Iterator<Item = usize> + 'g {
        (0..graph.services).filter(move |node| {
            let module = match graph.what(*node) {
                What::Func(id) => Some(self.funcs[id].module),
                What::Comp(id) => Some(self.comps[id].module),
                // Some are only made while checking.
                What::Global(id) => self.globals.get(id).map(|of| of.module),
            };
            module.is_some_and(|module| self.is_own(module))
        })
    }
}

enum What {
    Func(FuncId),
    Comp(CompId),
    Global(GlobalId),
}

/// What something in the program mentions.
#[derive(Default)]
struct Mentions {
    /// The numbers of other things.
    others: Vec<usize>,
    themes: Vec<ThemeId>,
    tokens: Vec<TokenId>,
    colors: Vec<Span>,
}

/// Everything with code in a program, by numbers: functions, components, constants, services, contexts, tests,
/// explorations, and the app.
struct Graph<'p> {
    program: &'p Program,
    /// The type `Theme`.
    theme: TyId,
    nodes: Vec<Mentions>,
    // Where each kind begins.
    comps: usize,
    globals: usize,
    services: usize,
    contexts: usize,
    /// Those of tests and explorations.
    tests: Vec<usize>,
    app: usize,
}

impl<'p> Graph<'p> {
    fn of(program: &'p Program, theme: TyId) -> Self {
        let comps = program.funcs.len();
        let globals = comps + program.comps.len();
        let services = globals + program.globals.len();
        let contexts = services + program.services.len();
        let tests = contexts + program.contexts.len();
        let app = tests + program.tests.len() + program.explores.len();
        let mut graph = Self {
            program,
            theme,
            nodes: Vec::with_capacity(app + 1),
            comps,
            globals,
            services,
            contexts,
            tests: (tests..app).collect(),
            app,
        };
        for func in &program.funcs {
            graph.add(|v| v.func(func));
        }
        for comp in &program.comps {
            graph.add(|v| v.component(comp));
        }
        for global in &program.globals {
            graph.add(|v| v.code(&global.value));
        }
        for service in &program.services {
            // Another implementation is there only where something makes it.
            graph.add(|v| {
                if let Some(comp) = &service.default {
                    v.comp_id(comp, None);
                }
            });
        }
        for context in &program.contexts {
            graph.add(|v| v.code(&context.default));
        }
        for test in &program.tests {
            graph.add(|v| {
                v.func_id(&test.func, None);
                for (id, code) in &test.services {
                    v.service_id(id);
                    v.code(code);
                }
                for (id, code) in &test.contexts {
                    v.context_id(id);
                    v.code(code);
                }
            });
        }
        for explore in &program.explores {
            graph.add(|v| {
                v.comp_id(&explore.comp, None);
                for dimension in explore.vary.iter().chain(&explore.across) {
                    v.code(&dimension.values);
                }
            });
        }
        graph.add(|v| {
            let Some(app) = &program.app else { return };
            for window in &app.windows {
                v.comp_id(&window.comp, None);
                window.args.iter().for_each(|(_, e)| v.expr(e));
            }
            for route in &app.routes {
                if let Some(items) = &route.items {
                    v.global_id(items);
                }
                v.comp_id(&route.comp, None);
            }
            for file in &app.files {
                v.global_id(&file.content);
            }
            for (service, provided) in &app.provides {
                v.service_id(service);
                v.provided(provided);
            }
            for (context, value) in &app.contexts {
                v.context_id(context);
                v.code(value);
            }
            for func in app.own_answer.iter().chain(&app.on_stop) {
                v.func_id(func, None);
            }
        });
        // Whoever calls a function of a trait may get any that stands for it.
        for of in &program.impls {
            let methods = &program.traits[of.of].methods;
            for (method, own) in methods.iter().zip(&of.methods) {
                graph.nodes[method.index()].others.push(own.index());
            }
        }
        graph
    }

    fn add(&mut self, visit: impl FnOnce(&mut Links<'_, 'p>)) {
        let mut links = Links {
            graph: self,
            found: Mentions::default(),
        };
        visit(&mut links);
        let found = links.found;
        self.nodes.push(found);
    }

    /// What a number below [`Self::services`] stands for.
    fn what(&self, node: usize) -> What {
        if node < self.comps {
            What::Func(FuncId::new(node))
        } else if node < self.globals {
            What::Comp(CompId::new(node - self.comps))
        } else {
            What::Global(GlobalId::new(node - self.globals))
        }
    }

    /// The component that a function belongs to.
    fn owner(&self, node: usize) -> Option<usize> {
        let What::Func(id) = self.what(node) else {
            return None;
        };
        let (comp, _) = self.program.funcs[id].owner?;
        Some(self.comps + comp.index())
    }

    /// Everything that is used from some places on, with these.
    fn reach(&self, from: Vec<usize>) -> BitSet {
        let mut found = BitSet::new();
        self.spread(&mut found, from);
        found
    }

    fn spread(&self, found: &mut BitSet, mut open: Vec<usize>) {
        open.retain(|node| found.insert(*node));
        while let Some(node) = open.pop() {
            let others = self.nodes[node].others.iter().copied();
            open.extend(others.filter(|node| found.insert(*node)));
        }
    }

    /// What those tests and explorations use that get to one of some places.
    fn in_tests(&self, is_wanted: impl Fn(&usize) -> bool) -> InTests {
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); self.nodes.len()];
        for (node, of) in self.nodes.iter().enumerate() {
            of.others.iter().for_each(|other| users[*other].push(node));
        }
        let mut open: Vec<usize> = (0..self.nodes.len()).filter(is_wanted).collect();
        let mut before: BitSet = open.iter().copied().collect();
        while let Some(node) = open.pop() {
            open.extend(users[node].iter().filter(|user| before.insert(**user)));
        }
        let tests = self.tests.iter().copied();
        let used = self.reach(tests.filter(|test| before.contains(*test)).collect());
        let mut found = InTests::default();
        for node in used.iter() {
            found.tokens.extend(&self.nodes[node].tokens);
            found.colors.extend(&self.nodes[node].colors);
            if (self.comps..self.globals).contains(&node) {
                found.comps.insert(CompId::new(node - self.comps));
            }
        }
        // Every window has these.
        let tokens = self.program.tokens.iter_enumerated();
        let usual =
            tokens.filter(|(_, of)| matches!(of.name.as_str(), "color.text" | "color.surface"));
        found.tokens.extend(usual.map(|(id, _)| id));
        found
    }
}

/// Finds what one thing mentions.
struct Links<'g, 'p> {
    graph: &'g Graph<'p>,
    found: Mentions,
}

impl Visitor for Links<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Const(Const::Int(id)) = e.kind
            && e.ty == self.graph.theme
            && let Ok(id) = u32::try_from(id)
        {
            self.found.themes.push(ThemeId(id));
        }
        if e.ty == TypeTable::COLOR {
            self.found.colors.push(e.span);
        }
        read::walk_expr(self, e);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        // A layout without `arrange` and a drawing without `paint` have a number of no function.
        if id.index() < self.graph.comps {
            self.found.others.push(id.index());
        }
    }
    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        if *id != CompId::ANY {
            self.found.others.push(self.graph.comps + id.index());
        }
    }
    fn global_id(&mut self, id: &GlobalId) {
        self.found.others.push(self.graph.globals + id.index());
    }
    fn service_id(&mut self, id: &ServiceId) {
        self.found.others.push(self.graph.services + id.index());
    }
    fn context_id(&mut self, id: &ContextId) {
        self.found.others.push(self.graph.contexts + id.index());
    }
    fn token_id(&mut self, id: &TokenId) {
        self.found.tokens.push(*id);
    }
}
