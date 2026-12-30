//! Why a program has a script, and why each part of the runtime is in it.
//!
//! While code is generated, [`Asks`] notes where something of the runtime is asked for. [`Search`] looks through the views and cells of the program for
//! everything that can happen after the first screen. A place in the library says little to somebody who has written a program, so it becomes the places
//! where the program uses that component.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::NodeKind;
use mosaic_base::{Idx, SourceMap, Span, Symbol};
use mosaic_ir::outside::FromOutside;
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    CellId, CellKind, CompId, CompKind, CompUse, Expr, ExprKind, FuncId, Handler, HandlerEvent,
    Program, ServiceId, TyId,
};

use super::view::Plan;
use crate::runtime::Part;
use crate::site::launch::schemes_in_pages;

/// Something in the program that needs a script, or a part of one.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Need {
    /// What it is, for people: "the state `count`", or "`on click` of `Button`" for something that a component of the library does.
    pub what: String,
    /// Where the program has it. If only the library has it, that is the place. Nowhere, if no place is known.
    pub at: Span,
    /// What it does, if that doesn't go without saying: "depends on the time". It may be empty.
    pub why: String,
}

/// What a program needs its script for, as far as that can be seen without running it.
#[derive(Default)]
pub(crate) struct Needs {
    /// What can happen after the first screen.
    pub live: Vec<Need>,
    /// Why the program has to show another place itself, if pages without a script would do otherwise.
    pub stays: Vec<Need>,
}

/// Where something is written, and in which component.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Site {
    pub comp: Option<CompId>,
    pub at: Span,
}

/// Something that needs a script, before it is known where the program has it.
pub(super) struct Found {
    what: String,
    /// The view that it is about, if the program has written it itself.
    of: Option<&'static str>,
    site: Site,
    why: &'static str,
}

impl Found {
    pub fn new(what: impl Into<String>, site: Site) -> Self {
        Self {
            what: what.into(),
            of: None,
            site,
            why: "",
        }
    }
}

/// Where the program has asked for parts and functions of the runtime, by their names.
#[derive(Default)]
pub(super) struct Asks(HashMap<&'static str, Vec<Site>>);

/// How many places are kept for each name.
const MOST_SITES: usize = 12;

impl Asks {
    pub fn note(&mut self, name: &'static str, site: Site) {
        if site.comp.is_none() && site.at == Span::default() {
            return;
        }
        let sites = self.0.entry(name).or_default();
        if sites.len() < MOST_SITES && !sites.contains(&site) {
            sites.push(site);
        }
    }

    pub fn of(&self, name: &str) -> &[Site] {
        self.0.get(name).map_or(&[], Vec::as_slice)
    }

    /// The same for several names, in the order of the sources.
    pub fn sites(&self, is_it: impl Fn(&str) -> bool) -> Vec<Site> {
        let of = self.0.iter().filter(|(name, _)| is_it(name));
        let mut all: Vec<Site> = of.flat_map(|(_, sites)| sites).copied().collect();
        all.sort_by_key(|site| (site.at.file.0, site.at.start, site.comp));
        all.dedup();
        all
    }
}

/// Whether the program has written it, and not the library.
fn is_own(at: Span, sources: Option<&SourceMap>) -> bool {
    at != Span::default()
        && sources.is_none_or(|sources| !sources.file(at.file).path.starts_with("std/"))
}

/// Of the calls that were running, the innermost first, the first one that the program has written.
pub(crate) fn nearest(calls: &[Span], sources: Option<&SourceMap>) -> Span {
    let own = calls.iter().find(|at| is_own(**at, sources));
    own.or(calls.first()).copied().unwrap_or_default()
}

/// How far something is from the program's own files: how many components of the library are between them.
type Distance = u32;

/// Finds places in the program.
pub(super) struct Places<'a, 'p> {
    program: &'p Program,
    plan: Option<Rc<Plan<'p>>>,
    sources: Option<&'a SourceMap>,
    /// Where each component is used, and in which other one.
    callers: HashMap<CompId, Vec<Site>>,
}

impl<'a, 'p> Places<'a, 'p> {
    pub fn new(
        program: &'p Program,
        plan: Option<Rc<Plan<'p>>>,
        sources: Option<&'a SourceMap>,
    ) -> Self {
        let mut callers: HashMap<CompId, Vec<Site>> = HashMap::new();
        for of in plan.iter().flat_map(|plan| &plan.uses) {
            callers.entry(of.usage.comp).or_default().push(Site {
                comp: Some(of.comp),
                at: of.usage.span,
            });
        }
        Self {
            program,
            plan,
            sources,
            callers,
        }
    }

    /// Whether the program has it, and not the library.
    pub fn is_own(&self, at: Span) -> bool {
        is_own(at, self.sources)
    }

    /// Where the program calls the function of the library that this place is in, directly or through others of the library.
    pub fn callers_of(&self, at: Span) -> Vec<Span> {
        let mut found = Calls {
            program: self.program,
            of: at,
            within: None,
            at: Span::default(),
            holders: Vec::new(),
            all: Vec::new(),
        };
        for (id, func) in self.program.funcs.iter_enumerated() {
            (found.within, found.at) = (Some(id), func.span);
            walk::walk_func(&mut found, func);
        }
        found.within = None;
        for comp in &self.program.comps {
            found.at = comp.span;
            walk::walk_component(&mut found, comp);
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut next = found.holders;
        while let Some(id) = next.pop() {
            let declared = self.program.funcs[id].span;
            if !seen.insert(id) {
                continue;
            } else if self.is_own(declared) {
                out.push(declared);
                continue;
            }
            for (within, _, at) in found.all.iter().filter(|(_, called, _)| *called == id) {
                if self.is_own(*at) {
                    out.push(*at);
                } else {
                    next.extend(*within);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The places in the program that lead to something, with the names of the components that they use, the nearest first. If there are none, its own.
    fn own(&self, site: Site) -> Vec<(Distance, Option<Symbol>, Span)> {
        if self.is_own(site.at) {
            return vec![(0, None, site.at)];
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut next: Vec<CompId> = site.comp.into_iter().collect();
        let mut distance = 0;
        while !next.is_empty() {
            distance += 1;
            let mut more = Vec::new();
            for comp in next {
                if !seen.insert(comp) {
                    continue;
                }
                for caller in self.callers.get(&comp).into_iter().flatten() {
                    if self.is_own(caller.at) {
                        out.push((distance, Some(self.program.comps[comp].name), caller.at));
                    } else {
                        more.extend(caller.comp);
                    }
                }
            }
            next = more;
        }
        if out.is_empty() {
            let name = site.comp.map(|comp| self.program.comps[comp].name);
            out.push((Distance::MAX, name, site.at));
        }
        out
    }

    /// Who asks for something of the runtime: what the program has written itself comes first, and then each component of the library once. `word` is what
    /// is written for it, if that is always the same.
    pub fn askers(&self, word: &str, sites: Vec<Site>) -> Vec<Need> {
        let (own, others): (Vec<Site>, Vec<Site>) =
            sites.into_iter().partition(|site| self.is_own(site.at));
        let count = own.len();
        let mut out: Vec<Need> = Vec::new();
        for (i, site) in own.into_iter().chain(others).enumerate() {
            let comp = site.comp.map(|comp| &self.program.comps[comp]);
            let at = match comp {
                Some(comp) if site.at == Span::default() => comp.span,
                _ => site.at,
            };
            // Code of one component can stand in another.
            let name = comp.filter(|comp| comp.span.file == at.file);
            let name = name.map(|comp| comp.name.as_str());
            let is_own = i < count;
            let what = match (word, name) {
                ("", Some(name)) => format!("`{name}`"),
                ("", None) => "code".to_owned(),
                (word, Some(name)) if !is_own => format!("{word} of `{name}`"),
                (word, _) => word.to_owned(),
            };
            let is_there = |need: &Need| {
                let is_same = need.what == what && need.at.file == at.file;
                is_same && (!is_own || word.is_empty() || need.at == at)
            };
            if !out.iter().any(is_there) {
                let why = String::new();
                out.push(Need { what, at, why });
            }
        }
        out
    }

    /// The same for several things with the same words, each place once, the nearest first.
    pub fn needs(&self, found: impl IntoIterator<Item = Found>) -> Vec<Need> {
        let mut all = Vec::new();
        for Found {
            what,
            of,
            site,
            why,
        } in found
        {
            for (distance, name, at) in self.own(site) {
                let what = match (name.map(Symbol::as_str), of) {
                    (Some(name), _) | (None, Some(name)) => format!("{what} of `{name}`"),
                    (None, None) => what.clone(),
                };
                let why = why.to_owned();
                all.push((distance, Need { what, at, why }));
            }
        }
        // What has no place comes last.
        all.sort_by_key(|(distance, need)| {
            let nowhere = need.at == Span::default();
            (nowhere, *distance, need.at.file.0, need.at.start)
        });
        let mut seen = HashSet::new();
        let all = all.into_iter().map(|(_, need)| need);
        all.filter(|need| seen.insert(need.clone())).collect()
    }
}

/// Everything in the views and cells of the program that can happen after the first screen, or that only a script can do. Nothing happens for `silent`
/// handlers.
pub(super) fn live(places: &Places<'_, '_>, silent: Option<&HashSet<FuncId>>) -> Vec<Found> {
    let mut out = Vec::new();
    let Some(plan) = &places.plan else {
        return out;
    };
    let program = places.program;
    let name_of = |comp: CompId| program.comps[comp].name;
    let shown: HashSet<CompId> = plan.comps.iter().copied().collect();
    let set = set_cells(program);
    let handlers = |comp: CompId, of: &'static str, handlers: &[Handler], out: &mut Vec<Found>| {
        for handler in handlers {
            if let HandlerEvent::Scene(event) = handler.event
                && !silent.is_some_and(|silent| silent.contains(&handler.func))
            {
                out.push(Found {
                    what: format!("`on {}`", event.name()),
                    of: Some(of),
                    site: Site {
                        comp: Some(comp),
                        at: handler.span,
                    },
                    why: "",
                });
            }
        }
    };
    let gestures = |comp: CompId, uses: &[CompUse], out: &mut Vec<Found>| {
        for of in uses {
            let site = Site {
                comp: Some(comp),
                at: of.span,
            };
            out.push(Found::new(
                format!("the gesture `{}`", name_of(of.comp)),
                site,
            ));
        }
    };
    for of in &plan.nodes {
        handlers(of.comp, of.node.kind.name(), &of.node.handlers, &mut out);
        gestures(of.comp, &of.node.gestures, &mut out);
        let inner = || {
            let inner = of.node.comp.as_ref();
            inner.map_or("", |inner| name_of(inner.comp).as_str())
        };
        let what = match of.node.kind {
            NodeKind::Layer => "`Layer`".to_owned(),
            NodeKind::Scroll => "`Scroll`".to_owned(),
            NodeKind::TextInput => "`TextInput`".to_owned(),
            NodeKind::Canvas => format!("the drawing `{}`", inner()),
            NodeKind::Custom => format!("the layout `{}`", inner()),
            NodeKind::Platform => format!("the native view `{}`", inner()),
            _ => continue,
        };
        let site = Site {
            comp: Some(of.comp),
            at: of.node.span,
        };
        out.push(Found::new(what, site));
    }
    for of in &plan.uses {
        let name = name_of(of.usage.comp).as_str();
        handlers(of.comp, name, &of.usage.outer_handlers, &mut out);
        gestures(of.comp, &of.usage.outer_gestures, &mut out);
    }
    for (id, comp) in program.comps.iter_enumerated() {
        let is_service = matches!(comp.kind, CompKind::Service);
        // What services of the library keep is changed by something else in this list.
        if !shown.contains(&id) && !(is_service && places.is_own(comp.span)) {
            continue;
        }
        let at = |at: Span| Site { comp: Some(id), at };
        for (cell, of) in comp.cells.iter_enumerated() {
            let what = match &of.kind {
                CellKind::State(_) if set.contains(&(id, cell)) => {
                    format!("the state `{}`", of.name)
                }
                CellKind::Async { .. } => format!("the `async computed` `{}`", of.name),
                CellKind::SelfWidth => "`self.width`".to_owned(),
                CellKind::SelfHeight => "`self.height`".to_owned(),
                _ => continue,
            };
            out.push(Found::new(what, at(of.span)));
        }
        for watch in &comp.watches {
            out.push(Found::new("`watch`", at(program.funcs[watch.func].span)));
        }
        for mount in &comp.mounts {
            out.push(Found::new("`mount`", at(program.funcs[*mount].span)));
        }
    }
    out
}

/// The settings of an installed page with which browsers open something in it.
pub(super) fn opened(program: &Program) -> Vec<Found> {
    let Some(app) = &program.app else {
        return Vec::new();
    };
    let has_schemes = !schemes_in_pages(app).is_empty();
    let found = [
        (has_schemes, "`schemes`", "lets browsers open a place"),
        (
            !app.file_types.is_empty(),
            "`file_types`",
            "lets browsers open files",
        ),
    ];
    let site = Site {
        comp: None,
        at: app.span,
    };
    let found = found.into_iter().filter(|(is_there, ..)| *is_there);
    let found = found.map(|(_, what, why)| Found {
        why,
        ..Found::new(what, site)
    });
    found.collect()
}

/// The states that some function of their component gives another value.
fn set_cells(program: &Program) -> HashSet<(CompId, CellId)> {
    let owned = program.funcs.iter().filter_map(|func| {
        let (owner, _) = func.owner?;
        Some(
            func.writes
                .iter()
                .map(move |cell| (owner, CellId::new(cell))),
        )
    });
    owned.flatten().collect()
}

/// What a page that is loaded anew for another place wouldn't know or do, so that the program has to show the place itself. `router` is the service that
/// knows the places.
pub(super) fn stays(places: &Places<'_, '_>, asks: &Asks, router: Option<CompId>) -> Vec<Found> {
    let mut out = Vec::new();
    let program = places.program;
    for (part, what) in [
        (Part::ENTER, "`enter`"),
        (Part::EXIT, "`exit`"),
        (Part::PLACES, "`animate`"),
        (Part::SHARED, "`shared`"),
    ] {
        let sites = asks.of(part.name()).iter();
        out.extend(sites.map(|site| Found {
            why: "can move views when another place is shown",
            ..Found::new(what, *site)
        }));
    }
    let service = FromOutside::Push.find(program).map(|(service, _)| service);
    let mut look = Look {
        program,
        service,
        found: Vec::new(),
    };
    let past = |at: Vec<Span>, comp: Option<CompId>| {
        at.into_iter().map(move |at| Found {
            why: "looks at what was shown before",
            ..Found::new("`router`", Site { comp, at })
        })
    };
    for (id, comp) in program.comps.iter_enumerated() {
        if Some(id) == router {
            continue;
        }
        for watch in &comp.watches {
            let site = Site {
                comp: Some(id),
                at: program.funcs[watch.func].span,
            };
            out.push(Found {
                why: "can hear of other places",
                ..Found::new("`watch`", site)
            });
        }
        look.component(comp);
        for cell in &comp.cells {
            if let CellKind::Service(service, i) = cell.kind {
                look.cell(service, i, cell.span);
            }
        }
        out.extend(past(std::mem::take(&mut look.found), Some(id)));
    }
    for func in program.funcs.iter() {
        let comp = func.owner.map(|(comp, _)| comp);
        if comp.is_none() || comp != router {
            look.func(func);
            out.extend(past(std::mem::take(&mut look.found), comp));
        }
    }
    out
}

/// Which functions name which others, for [`Places::callers_of`].
struct Calls<'p> {
    program: &'p Program,
    /// The place that is looked for, and the functions that have it in them.
    of: Span,
    holders: Vec<FuncId>,
    /// Where it is now.
    within: Option<FuncId>,
    at: Span,
    /// In which function, which one, and where.
    all: Vec<(Option<FuncId>, FuncId, Span)>,
}

impl Visitor for Calls<'_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.all.push((self.within, *id, self.at));
    }

    fn expr(&mut self, e: &Expr) {
        let outer = std::mem::replace(&mut self.at, e.span);
        let is_around = e.span.file == self.of.file
            && e.span.start <= self.of.start
            && self.of.end <= e.span.end;
        if is_around && self.of != Span::default() {
            self.holders.extend(self.within);
        }
        if let ExprKind::CallService(service, method, _) = &e.kind {
            let made = self.program.comps.iter();
            let made = made.filter_map(|comp| comp.implements.as_ref());
            for of in made.filter(|of| of.service == *service) {
                let called = of.methods[*method as usize];
                self.all.push((self.within, called, e.span));
            }
        }
        walk::walk_expr(self, e);
        self.at = outer;
    }
}

/// Looks for what reads the list of visited places.
struct Look<'p> {
    program: &'p Program,
    service: Option<ServiceId>,
    found: Vec<Span>,
}

impl Look<'_> {
    fn cell(&mut self, service: ServiceId, cell: u32, at: Span) {
        let (name, _) = self.program.services[service].cells[cell as usize];
        if Some(service) == self.service && ["history", "can_go_back"].contains(&name.as_str()) {
            self.found.push(at);
        }
    }
}

impl Visitor for Look<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::ServiceCell(service, cell) = e.kind {
            self.cell(service, cell, e.span);
        }
        walk::walk_expr(self, e);
    }
}
