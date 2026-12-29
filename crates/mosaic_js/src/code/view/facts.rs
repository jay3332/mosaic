//! What the generator of views has to know about the whole program: which properties can change after an instance was made, and whether anybody can
//! notice the order in which views are made.

use std::collections::{HashMap, HashSet};

use mosaic_abi::{EventId, PropId};
use mosaic_base::{BitSet, Idx};
use mosaic_ir::style::Constant;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, CompUse, Component, Const, Expr, ExprKind, Func, FuncBody,
    FuncId, HandlerEvent, Program, ServiceId, ThemeId, Ty,
};

use super::super::calls::{Calls, cells_of, does_something};
use super::Moving;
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
    /// Those that code uses as values, for a view or for the page.
    pub given: Vec<ThemeId>,
    /// Tokens that aren't the same constant in all of [`Facts::themes`], so that code has to ask the theme for them.
    pub varying: BitSet,
    /// Components that look for views by their `id`.
    pub asks_focus: AsksFocus,
}

/// Which components use `focus.to`.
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
        }
        impl Visitor for Look<'_> {
            fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
                self.found |= (self.asks)(*id);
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
                if mosaic_ir::intrinsics::normalized(name.as_str()) == "focus.to")
        };
        let made = (program.comps.iter()).filter_map(|comp| comp.implements.as_ref());
        let methods = made.flat_map(|of| (0..).zip(&of.methods).map(|(i, id)| (of.service, i, id)));
        let methods = methods.filter(|(_, _, id)| asks(**id));
        let services = methods.map(|(service, i, _)| (service, i)).collect();
        let look = || Look {
            asks: &asks,
            services: &services,
            found: false,
        };
        let mut out = Self::default();
        for (id, comp) in program.comps.iter_enumerated() {
            let mut look = look();
            look.component(comp);
            if look.found {
                out.by.insert(id);
            }
        }
        for func in program.funcs.iter() {
            let mut look = look();
            look.func(func);
            if look.found {
                match func.owner {
                    Some((comp, _)) => drop(out.by.insert(comp)),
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
    pub fn of(program: &Program, services: &Calls) -> Self {
        let mut looks = Looks {
            program,
            has_parts: false,
            themes: Vec::new(),
            theme: program.opaques.iter().position(|ty| ty.name == "Theme"),
        };
        walk::walk_program(&mut looks, program);
        let mut themes = usual_themes(program);
        for id in &looks.themes {
            if !themes.contains(id) {
                themes.push(*id);
            }
        }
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
        let mut moving = Moving::new();
        while let Some(prop) = next.pop() {
            if moving.insert(prop) {
                next.extend(follow.get(&prop).into_iter().flatten());
            }
        }
        // Routes are shown with new parameters as long as they are the same.
        for (_, comp) in program.app.iter().flat_map(|app| &app.routes) {
            moving.extend(
                program.comps[*comp]
                    .props
                    .iter()
                    .map(|prop| (*comp, prop.cell)),
            );
        }
        Self {
            moving,
            is_ordered: is_ordered(program),
            has_parts: looks.has_parts,
            themes,
            given: looks.themes,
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
        let about = About {
            program,
            services,
            varying: &self.varying,
        };
        let read = cells_of(program, code);
        let (mut seen, mut props) = (BitSet::new(), Vec::new());
        let mut read = read.iter().map(CellId::new);
        about.asks(code)
            || read.any(|id| about.changes(comp, id, &mut seen, &mut props))
            || props
                .iter()
                .any(|prop| self.moving.contains(&(comp, *prop)))
    }
}

/// The themes of the page, for light and dark.
pub(super) fn usual_themes(program: &Program) -> Vec<ThemeId> {
    let named = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes
            .find(|(_, theme)| theme.name == name)
            .map(|(id, _)| id)
    };
    let (light, dark) = match &program.app {
        Some(app) => (Some(app.theme), Some(app.dark_theme)),
        None => (named("Base"), named("BaseDark")),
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
    /// Whether a code asks something that isn't a cell of the instance: a service, or the theme.
    fn asks(&self, code: &Code) -> bool {
        !self.services.in_expr(&code.expr).is_empty()
            || reads_tokens(self.program, self.varying, &code.expr, &|_| false)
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
                self.asks(code) || read.any(|id| self.changes(comp, id, seen, props))
            }
            _ => true,
        }
    }
}

/// What a property is given: the cells that it reads, whether it depends on something else that can change, and which property it is.
type Given = Vec<(BitSet, bool, CompId, CellId)>;

/// Finds every call of a component.
struct Uses<'p> {
    about: &'p About<'p>,
    comp: Option<CompId>,
    /// In a function, whose variables can be part of the properties.
    is_free: bool,
    found: Vec<(Option<CompId>, Given)>,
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
        let given = usage.props.iter().map(|(cell, code)| {
            // Codes of a view that is a value can use locals of the code around them.
            let asks = self.about.asks(code) || reads_locals(code);
            (cells_of(self.about.program, code), asks, usage.comp, *cell)
        });
        self.found.push((from, given.collect()));
        walk::walk_comp_use(self, usage);
    }
}

/// Whether a code reads a local that isn't its own, as those of a view that is a value do.
pub(super) fn reads_locals(code: &Code) -> bool {
    let mut found = false;
    mosaic_ir::visit::each_expr(&code.expr, &mut |e| {
        found |= matches!(e.kind, ExprKind::Local(id) if id.index() >= code.locals.len());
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
