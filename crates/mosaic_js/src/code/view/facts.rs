//! What the generator of views has to know about the whole program: which properties can change after an instance was made, and whether anybody can
//! notice the order in which views are made.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{EventId, PropId};
use mosaic_base::{BitSet, Idx};
use mosaic_ir::style::Constant;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Const, Expr, ExprKind, Func,
    FuncBody, FuncId, HandlerEvent, Pattern, PatternVar, Program, ServiceId, ThemeId, Ty, View,
};

use crate::css::Pair;

use super::super::calls::{Calls, cells_of, cells_of_expr, does_something};
use super::Moving;
use super::laid::Laid;
use super::values::reads_tokens;

/// Facts about all components.
pub(in crate::code) struct Facts {
    /// Properties that can get another value.
    pub moving: Moving,
    /// Effects can run while views are made or removed, so everything has to happen in exactly the order of the source.
    pub is_ordered: bool,
    /// Some view has a theme of its own.
    pub has_parts: bool,
    /// The themes that the program can have anywhere, the usual one first.
    pub themes: Vec<ThemeId>,
    /// Those that parts of the page can have, or all of it if code sets that.
    pub given: Vec<Pair>,
    /// What themes make of each other.
    pub laid: Laid,
    /// Tokens that aren't the same constant in all of [`Facts::themes`], so that code has to ask the theme for them.
    pub varying: BitSet,
    /// Components that look for views by their `id`.
    pub asks_focus: AsksFocus,
}

/// Which components use `focus.to`, themselves, by a gesture that they attach, or by a component that they use: it looks in those around it, too.
#[derive(Default)]
pub(in crate::code) struct AsksFocus {
    by: HashSet<CompId>,
    /// Functions do so that belong to no component, so it can be any.
    anywhere: bool,
}

impl AsksFocus {
    fn of(program: &Program) -> Self {
        struct Look<'a> {
            asks: &'a dyn Fn(FuncId) -> bool,
            /// Functions of services that do.
            services: &'a HashSet<(ServiceId, u32)>,
            found: bool,
            /// The components that are used, among them the gestures.
            used: Vec<CompId>,
        }
        impl Visitor for Look<'_> {
            fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
                self.found |= (self.asks)(*id);
            }
            fn comp_use(&mut self, usage: &CompUse) {
                self.used.push(usage.comp);
                walk::walk_comp_use(self, usage);
            }
            fn expr(&mut self, e: &Expr) {
                if let ExprKind::CallService(service, method, ..) = &e.kind {
                    self.found |= self.services.contains(&(*service, *method));
                }
                walk::walk_expr(self, e);
            }
        }
        let asks = |id: FuncId| {
            matches!(&program.funcs[id].body, FuncBody::Intrinsic(name)
                if matches!(mosaic_ir::intrinsics::normalized(name.as_str()).as_str(), "focus.back" | "focus.to"))
        };
        let made = (program.comps.iter()).filter_map(|comp| comp.implements.as_ref());
        let methods = made.flat_map(|of| (0..).zip(&of.methods).map(|(i, id)| (of.service, i, id)));
        let methods = methods.filter(|(_, _, id)| asks(**id));
        let services = methods.map(|(service, i, _)| (service, i)).collect();
        let look = || Look {
            asks: &asks,
            services: &services,
            found: false,
            used: Vec::new(),
        };
        let mut out = Self::default();
        // Who uses a component. Functions that belong to no component are `None`.
        let mut users: HashMap<CompId, Vec<Option<CompId>>> = HashMap::new();
        for (id, comp) in program.comps.iter_enumerated() {
            let mut look = look();
            look.component(comp);
            for other in look.used {
                users.entry(other).or_default().push(Some(id));
            }
            if look.found {
                out.by.insert(id);
            }
        }
        for func in program.funcs.iter() {
            let mut look = look();
            look.func(func);
            let owner = func.owner.map(|(comp, _)| comp);
            for other in look.used {
                users.entry(other).or_default().push(owner);
            }
            if look.found {
                match func.owner {
                    Some((comp, _)) => drop(out.by.insert(comp)),
                    None => out.anywhere = true,
                }
            }
        }
        let mut next: Vec<CompId> = out.by.iter().copied().collect();
        while let Some(comp) = next.pop() {
            for user in users.remove(&comp).into_iter().flatten() {
                match user {
                    Some(user) if out.by.insert(user) => next.push(user),
                    Some(_) => {}
                    None => out.anywhere = true,
                }
            }
        }
        out
    }

    pub fn has(&self, comp: CompId) -> bool {
        self.anywhere || self.by.contains(&comp)
    }
}

impl Facts {
    /// Somebody outside of the program gives the properties of the `open` components. `has_tests` is for a program that is made for its tests.
    pub fn of(program: &Program, services: &Calls, open: &[CompId], has_tests: bool) -> Self {
        let mut looks = Looks {
            program,
            has_parts: false,
            themes: Vec::new(),
            theme: program.opaques.iter().position(|ty| ty.name == "Theme"),
        };
        walk::walk_program(&mut looks, program);
        let mut themes = usual_themes(program);
        let laid = match (looks.has_parts, themes.first(), themes.last()) {
            (true, Some(&light), Some(&dark)) => Laid::of(program, Pair { light, dark }, has_tests),
            _ => Laid::default(),
        };
        let mut given: Vec<Pair> = Vec::new();
        for id in &looks.themes {
            // A test can also give it to the page.
            let alone = has_tests.then(|| Pair::from(*id));
            for part in alone.into_iter().chain(laid.all_of(*id)) {
                if !given.contains(&part) {
                    given.push(part);
                }
            }
        }
        for id in given.iter().flat_map(|part| [part.light, part.dark]) {
            if !themes.contains(&id) {
                themes.push(id);
            }
        }
        let more: Vec<ThemeId> = (themes.iter())
            .filter_map(|theme| program.with_contrast(*theme))
            .collect();
        themes.extend(more);
        let mut varying = BitSet::new();
        for token in program.tokens.indices() {
            let mut values = themes
                .iter()
                .map(|theme| &program.themes[*theme].values[token]);
            let first = values.next().and_then(Constant::new);
            if first.is_none() || !values.all(|value| Constant::new(value) == first) {
                varying.insert(token.index());
            }
        }
        let about = About {
            program,
            services,
            varying: &varying,
        };
        let mut uses = Uses {
            about: &about,
            comp: None,
            is_free: false,
            found: Vec::new(),
        };
        walk::walk_program(&mut uses, program);
        let mut next: Vec<(CompId, CellId)> = Vec::new();
        // The properties that others are made of.
        let mut follow: HashMap<(CompId, CellId), Vec<(CompId, CellId)>> = HashMap::new();
        for (from, usage) in &uses.found {
            for (reads, asks, comp, cell) in usage {
                let given = (*comp, *cell);
                // Properties of a call in a function have the values that the function has then.
                let Some(from) = *from else {
                    next.push(given);
                    continue;
                };
                let (mut seen, mut props) = (BitSet::new(), Vec::new());
                let mut read = reads.iter().map(CellId::new);
                if *asks || read.any(|id| about.changes(from, id, &mut seen, &mut props)) {
                    next.push(given);
                    continue;
                }
                for prop in props {
                    follow.entry((from, prop)).or_default().push(given);
                }
            }
        }
        // Routes are shown with new parameters as long as they are the same, and so is what they give these to.
        let routes = program.app.iter().flat_map(|app| &app.routes);
        for comp in routes.map(|route| &route.comp).chain(open) {
            let props = &program.comps[*comp].props;
            next.extend(props.iter().map(|prop| (*comp, prop.cell)));
        }
        let mut moving = Moving::new();
        while let Some(prop) = next.pop() {
            if moving.insert(prop) {
                next.extend(follow.get(&prop).into_iter().flatten());
            }
        }
        Self {
            moving,
            is_ordered: is_ordered(program),
            has_parts: looks.has_parts,
            themes,
            given,
            laid,
            varying,
            asks_focus: AsksFocus::of(program),
        }
    }

    /// Whether a code of a component can give another value later.
    pub fn can_change(
        &self,
        program: &Program,
        services: &Calls,
        comp: CompId,
        code: &Code,
    ) -> bool {
        self.can_change_expr(program, services, comp, &code.expr)
    }

    /// The same for an expression.
    pub fn can_change_expr(
        &self,
        program: &Program,
        services: &Calls,
        comp: CompId,
        e: &Expr,
    ) -> bool {
        let about = About {
            program,
            services,
            varying: &self.varying,
        };
        let read = cells_of_expr(program, e);
        // Names that a pattern in it gives to something aren't read from elsewhere.
        let mut named = Named(BitSet::new());
        named.expr(e);
        let (mut seen, mut props) = (BitSet::new(), Vec::new());
        let mut read = read.iter().filter(|id| !named.0.contains(*id));
        about.asks(e)
            || read.any(|id| about.changes(comp, CellId::new(id), &mut seen, &mut props))
            || props
                .iter()
                .any(|prop| self.moving.contains(&(comp, *prop)))
    }
}

/// The cells that patterns give a value to.
struct Named(BitSet);

impl Visitor for Named {
    fn pattern(&mut self, pattern: &Pattern) {
        if let Pattern::Bind(PatternVar::Cell(id)) = pattern {
            self.0.insert(id.index());
        }
        walk::walk_pattern(self, pattern);
    }
}

/// The themes of the page, for light and dark.
pub(super) fn usual_themes(program: &Program) -> Vec<ThemeId> {
    let (light, dark) = match &program.app {
        Some(app) => (Some(app.theme), Some(app.dark_theme)),
        None if program.themes.is_empty() => (None, None),
        None => (Some(program.usual.light), Some(program.usual.dark)),
    };
    let mut out: Vec<ThemeId> = light.into_iter().collect();
    out.extend(dark.filter(|id| light != Some(*id)));
    out
}

/// Looks for themes in views and code.
struct Looks<'p> {
    program: &'p Program,
    has_parts: bool,
    themes: Vec<ThemeId>,
    /// The number of the type `Theme`.
    theme: Option<usize>,
}

impl Visitor for Looks<'_> {
    fn attr(&mut self, attr: &mosaic_ir::Attr) {
        self.has_parts |= attr.prop == PropId::Theme;
        self.code(&attr.value);
    }
    fn expr(&mut self, e: &Expr) {
        if let Ty::Opaque(ty) = self.program.types.get(e.ty)
            && Some(ty.index()) == self.theme
            && let ExprKind::Const(Const::Int(id)) = &e.kind
            && let Ok(id) = u32::try_from(*id)
            && !self.themes.contains(&ThemeId(id))
        {
            self.themes.push(ThemeId(id));
        }
        walk::walk_expr(self, e);
    }
}

/// What decides whether values can be others later.
struct About<'a> {
    program: &'a Program,
    services: &'a Calls,
    varying: &'a BitSet,
}

impl About<'_> {
    /// Whether an expression asks something that isn't a cell of the instance: a service, or the theme.
    fn asks(&self, e: &Expr) -> bool {
        !self.services.in_expr(e).is_empty()
            || reads_tokens(self.program, self.varying, e, &|_| false)
    }

    /// Whether a cell can have another value later, whatever the properties do that it depends on. Those go into `props`.
    fn changes(
        &self,
        comp: CompId,
        id: CellId,
        seen: &mut BitSet,
        props: &mut Vec<CellId>,
    ) -> bool {
        if !seen.insert(id.index()) {
            return false;
        }
        match &self.program.comps[comp].cells[id].kind {
            CellKind::Prop => {
                props.push(id);
                false
            }
            CellKind::Computed(code) | CellKind::Let(code) => {
                let read = cells_of(self.program, code);
                let mut read = read.iter().map(CellId::new);
                self.asks(&code.expr) || read.any(|id| self.changes(comp, id, seen, props))
            }
            _ => true,
        }
    }
}

/// What a property is given: the cells that it reads, whether it depends on something else that can change, and which property it is.
type Given = Vec<(BitSet, bool, CompId, CellId)>;

/// Finds every call of a component, and every service that views provide.
struct Uses<'p> {
    about: &'p About<'p>,
    comp: Option<CompId>,
    /// In a function, whose variables can be part of the properties.
    is_free: bool,
    found: Vec<(Option<CompId>, Given)>,
}

impl Uses<'_> {
    fn given(&self, comp: CompId, props: &[(CellId, Code)]) -> Given {
        let given = props.iter().map(|(cell, code)| {
            // Codes of a view that is a value can use locals of the code around them.
            let asks = self.about.asks(&code.expr) || reads_locals(code);
            (cells_of(self.about.program, code), asks, comp, *cell)
        });
        given.collect()
    }
}

impl Visitor for Uses<'_> {
    fn component(&mut self, comp: &Component) {
        self.comp = Some(CompId(self.comp.map_or(0, |id| id.0 + 1)));
        walk::walk_component(self, comp);
    }
    fn func(&mut self, func: &Func) {
        self.is_free = true;
        walk::walk_func(self, func);
        self.is_free = false;
    }
    fn comp_use(&mut self, usage: &CompUse) {
        let from = if self.is_free { None } else { self.comp };
        self.found
            .push((from, self.given(usage.comp, &usage.props)));
        walk::walk_comp_use(self, usage);
    }
    fn view(&mut self, block: BlockId, view: &View) {
        // What the app or a test provides keeps its first values, and isn't among the views.
        if let View::ProvideService { value, .. } = view {
            let from = if self.is_free { None } else { self.comp };
            self.found
                .push((from, self.given(value.comp, &value.props)));
        }
        walk::walk_view(self, block, view);
    }
}

/// Whether a code reads a local that isn't its own, as those of a view that is a value do.
pub(super) fn reads_locals(code: &Code) -> bool {
    reads_locals_from(&code.expr, code.locals.len())
}

/// Whether an expression reads a local with this number or a higher one.
pub(super) fn reads_locals_from(e: &Expr, first: usize) -> bool {
    let mut found = false;
    mosaic_ir::visit::each_expr(e, &mut |e| {
        found |= matches!(e.kind, ExprKind::Local(id) if id.index() >= first);
    });
    found
}

/// Whether something happens when views are made, updated or removed that a person or another part of the program can notice.
fn is_ordered(program: &Program) -> bool {
    struct Search<'p>(&'p Program, bool);
    impl Visitor for Search<'_> {
        fn component(&mut self, comp: &Component) {
            self.1 |= !comp.mounts.is_empty();
            for cell in &comp.cells {
                match &cell.kind {
                    CellKind::Async { .. } => self.1 = true,
                    CellKind::State(code) => self.1 |= does_something(self.0, &code.expr),
                    _ => {}
                }
            }
            walk::walk_component(self, comp);
        }
        fn handler(&mut self, handler: &mosaic_ir::Handler) {
            self.1 |= matches!(
                handler.event,
                HandlerEvent::Scene(EventId::Appear | EventId::Disappear)
            );
            self.func_id(&handler.func, None);
        }
    }
    let mut search = Search(program, false);
    for comp in &program.comps {
        search.component(comp);
    }
    search.1
}
