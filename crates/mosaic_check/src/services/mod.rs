//! Which services and contexts views and implementations need, and whether they get them.

mod needs;
#[cfg(test)]
mod tests;

pub(crate) use needs::Needs;

use std::collections::VecDeque;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{CellId, CompId, ContextId, Expr, FuncId, Program, ServiceId};

use crate::checker::Checker;
use crate::decl::Needed;
use crate::hash::{Map, Set};

/// What has to be provided: a service, or a context without a value of its own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Need {
    Service(ServiceId),
    Context(ContextId),
}

/// A component that the app or a `render` shows, or an implementation that is made for them. What it shows and makes itself
/// comes with it.
pub(crate) struct Start {
    pub comp: CompId,
    /// The values that a `render` gives its properties, and the function that they are in.
    pub props: Option<(FuncId, Vec<(CellId, Expr)>)>,
    /// What the app or the test provides.
    pub provided: Vec<Need>,
    /// The service among them that this implements, if nothing else provides it. Its own code doesn't get it.
    pub own: Option<ServiceId>,
}

/// Something that nothing provides, and the component that uses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Missing {
    pub what: Need,
    pub user: CompId,
}

/// Services that are provided together: by the app, or in the `with` of a test or a `render`.
pub(crate) struct Level {
    /// Where that is.
    pub span: Span,
    /// The implementations. `None` is one that was made before.
    pub entries: Vec<(ServiceId, Option<CompId>)>,
    /// What is provided around it.
    pub around: Vec<Need>,
}

/// An implementation: one of a level, or the default one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Node {
    service: ServiceId,
    by: CompId,
    is_default: bool,
}

/// The names of the contexts and services that something around a component has to provide, wherever it is shown. The program is one without
/// errors.
///
/// ```
/// let text = "context day: int\ncomponent Today { consume day; Text(\"$day\") }\nexport component Page { Today() }\n";
/// let project = mosaic_check::Project::single("page.mos", text);
/// let program = mosaic_check::check(&project).program;
/// let mut comps = program.comps.iter_enumerated();
/// // The library has a `Page` too.
/// let (page, _) = comps.find(|(_, comp)| comp.name == "Page" && !project.is_std(comp.span.file)).unwrap();
/// assert_eq!(mosaic_check::needed_around(&program, page), ["day"]);
/// ```
pub fn needed_around(program: &Program, comp: CompId) -> Vec<Symbol> {
    let contexts = program.contexts.iter_enumerated();
    let required = contexts.filter(|(_, context)| context.is_required());
    let required = required.map(|(id, _)| id).collect();
    let start = Start {
        comp,
        props: None,
        provided: Vec::new(),
        own: None,
    };
    let missing = Needs::new(program, required).missing(&start);
    let names = missing.iter().map(|missing| match missing.what {
        Need::Service(id) => program.services[id].name,
        Need::Context(id) => program.contexts[id].name,
    });
    names.collect()
}

impl Checker<'_> {
    /// Reports implementations that need each other to be made: default ones, and those that are provided together. An
    /// implementation gets all services that it uses before its first values.
    pub fn service_circles(&mut self, levels: &[Level]) {
        let services = self.program.services.iter_enumerated();
        let defaults: Vec<Node> = services
            .filter_map(|(service, of)| {
                Some(Node {
                    service,
                    by: of.default?,
                    is_default: true,
                })
            })
            .collect();
        // Many tests can provide the same.
        let mut seen = Set::default();
        self.circles_from(&defaults, None, &mut seen);
        for level in levels {
            let entries = level.entries.iter().filter_map(|(service, by)| {
                Some(Node {
                    service: *service,
                    by: (*by)?,
                    is_default: false,
                })
            });
            self.circles_from(&entries.collect::<Vec<_>>(), Some(level), &mut seen);
        }
        for (name, span) in std::mem::take(&mut self.service_value_cycles) {
            // Services that need each other to be made are the larger mistake.
            if self.diagnostics.iter().any(|d| d.code == "service.cycle") {
                break;
            }
            self.report(
                Diagnostic::error(
                    "computed.cycle",
                    span,
                    format!("`{name}` needs its own value"),
                )
                .note("what it is computed from uses it again"),
            );
        }
    }

    fn circles_from(&mut self, starts: &[Node], level: Option<&Level>, seen: &mut Set<Span>) {
        let mut reported = Set::default();
        for start in starts {
            if reported.contains(start) {
                continue;
            }
            let Some(way) = self.way_back(*start, level) else {
                continue;
            };
            reported.extend(way.iter().map(|(node, _)| *node));
            let span = way[0].1;
            if !seen.insert(span) {
                continue;
            }
            let names: Vec<Symbol> = (way.iter())
                .map(|(node, _)| self.program.services[node.service].name)
                .collect();
            let first = names[0];
            let mut diagnostic = Diagnostic::error(
                "service.cycle",
                span,
                format!("`{first}` can't be made, because it needs itself"),
            );
            if let Some(level) = level {
                diagnostic = diagnostic.label(level.span, "with what is provided here");
            }
            diagnostic = if names.len() == 1 {
                diagnostic.note(format!(
                    "inside of `{first}`, its members are known without `{first}.`"
                ))
            } else {
                let steps = names[1..].iter().chain([&first]);
                let steps: Vec<String> = steps.map(|name| format!("uses `{name}`")).collect();
                diagnostic
                    .note(format!("`{first}` {}", steps.join(", which ")))
                    .note("a service gets all others that it uses before it begins, so one of them has to do without")
            };
            self.report(diagnostic);
        }
    }

    /// The shortest circle that an implementation is in: from itself on, each with the place where it says that it uses the
    /// next one.
    fn way_back(&self, start: Node, level: Option<&Level>) -> Option<Vec<(Node, Span)>> {
        let mut before: Map<Node, (Node, Span)> = Map::default();
        let mut open = VecDeque::from([start]);
        while let Some(at) = open.pop_front() {
            for (service, span) in self.uses_of(at.by) {
                if let Some(next) = self.used_by(at, service, level)
                    && !before.contains_key(&next)
                {
                    before.insert(next, (at, span));
                    open.push_back(next);
                }
            }
        }
        let mut way = Vec::new();
        let mut at = start;
        loop {
            let step = *before.get(&at)?;
            way.push(step);
            at = step.0;
            if at == start {
                way.reverse();
                return Some(way);
            }
        }
    }

    /// The implementation that another one gets for a service, if a circle can go through it.
    fn used_by(&self, user: Node, service: ServiceId, level: Option<&Level>) -> Option<Node> {
        let is_own = user.service == service;
        if let Some(level) = level {
            if is_own && user.is_default {
                // That is a circle on every level, and reported once.
                return None;
            }
            // One that is provided and uses its own service gets the one around it.
            let mut entries = level.entries.iter().filter(|_| !is_own);
            if let Some((_, by)) = entries.find(|(of, _)| *of == service) {
                return Some(Node {
                    service,
                    by: (*by)?,
                    is_default: false,
                });
            }
            if level.around.contains(&Need::Service(service)) {
                return None;
            }
        }
        Some(Node {
            service,
            by: self.program.services[service].default?,
            is_default: true,
        })
    }

    /// The services that an implementation uses, and where it says so.
    fn uses_of(&self, comp: CompId) -> Vec<(ServiceId, Span)> {
        let consumed = self.comps[comp].consumed.iter();
        let mut uses: Vec<(ServiceId, Span)> = consumed
            .filter_map(|c| match c.what {
                Needed::Service(service) => Some((service, c.name.span)),
                Needed::Context(_) | Needed::Error => None,
            })
            .collect();
        let of = &self.program.comps[comp];
        let funcs = of.funcs.iter().map(|(_, func)| *func);
        let funcs = funcs.chain(of.mounts.iter().copied());
        for func in funcs.chain(of.watches.iter().map(|w| w.func)) {
            let func = &self.program.funcs[func];
            uses.extend(func.needs.iter().map(|service| (*service, func.span)));
        }
        uses
    }
}
