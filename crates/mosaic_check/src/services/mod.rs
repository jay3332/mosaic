//! Which services the views of a component need, and whether somebody provides them.

#[cfg(test)]
mod tests;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{
    Block, BlockId, CellKind, Code, CompId, CompUse, Component, ExprKind, Program, ServiceId, View,
};

use crate::checker::Checker;
use crate::comps::rules::walk::{Look, blocks_of};
use crate::decl::Needed;
use crate::hash::Set;

/// A service without an implementation, where it is used.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Missing {
    /// The service.
    pub service: ServiceId,
    /// The component that uses it.
    pub user: CompId,
    /// The view in the component that everything starts from that leads there.
    pub span: Span,
}

/// Finds services that views need and nobody provides.
///
/// A program runs from its `app`, from the only component that it exports, or from the `render` of a test. All views that
/// these can show are followed, through every branch, with what `provide` gives on the way. `provided` are the
/// services that the app or test provides itself. Their implementations are instances too, so ask about each of them as well.
pub fn missing_services(program: &Program, root: CompId, provided: &[ServiceId]) -> Vec<Missing> {
    let mut reach = Reach {
        program,
        seen: Set::default(),
        given: Set::default(),
        missing: Vec::new(),
    };
    let mut provided = provided.to_vec();
    provided.sort_unstable();
    let of = &program.comps[root];
    // An implementation that uses its own service gets the one around.
    let own = of.implements.as_ref().map(|i| i.service);
    let around = provided.iter().copied().filter(|s| Some(*s) != own);
    let around: Vec<ServiceId> = around.collect();
    reach.instance(root, &around, &provided, of.span);
    reach.missing
}

struct Reach<'p> {
    program: &'p Program,
    seen: Set<(CompId, Vec<ServiceId>)>,
    /// Blocks in values, also with the services there: a function can show itself.
    given: Set<(*const Block, Vec<ServiceId>)>,
    missing: Vec<Missing>,
}

/// A sorted list with one more.
fn with(provided: &[ServiceId], service: ServiceId) -> Vec<ServiceId> {
    let mut all = provided.to_vec();
    if let Err(at) = all.binary_search(&service) {
        all.insert(at, service);
    }
    all
}

impl<'p> Reach<'p> {
    /// Follows an instance that is shown where `provided` are there. `top` are those of the app or test.
    fn instance(&mut self, id: CompId, provided: &[ServiceId], top: &[ServiceId], at: Span) {
        if !self.seen.insert((id, provided.to_vec())) {
            return;
        }
        let comp = &self.program.comps[id];
        for service in &comp.consumes {
            if provided.contains(service) {
                continue;
            }
            match self.program.services[*service].default {
                // It sees only what the whole program provides.
                Some(default) => self.instance(default, top, top, at),
                None if self
                    .missing
                    .iter()
                    .any(|m| m.service == *service && m.user == id) => {}
                None => self.missing.push(Missing {
                    service: *service,
                    user: id,
                    span: at,
                }),
            }
        }
        for cell in &comp.cells {
            if let CellKind::Computed(code) = &cell.kind {
                self.value(comp, code, provided, top, Some(at));
            }
        }
        if !comp.blocks.is_empty() {
            self.block(comp, BlockId(0), provided, top, Some(at));
        }
    }

    fn block(
        &mut self,
        comp: &'p Component,
        block: BlockId,
        provided: &[ServiceId],
        top: &[ServiceId],
        at: Option<Span>,
    ) {
        for cell in &comp.blocks[block].lets {
            if let CellKind::Let(code) = &comp.cells[*cell].kind {
                self.value(comp, code, provided, top, at);
            }
        }
        for view in &comp.blocks[block].views {
            self.view(comp, view, provided, top, at);
        }
    }

    fn view(
        &mut self,
        comp: &'p Component,
        view: &'p View,
        provided: &[ServiceId],
        top: &[ServiceId],
        at: Option<Span>,
    ) {
        match view {
            View::Node(node) => {
                for child in &node.children {
                    self.view(comp, child, provided, top, at);
                }
                for usage in node.comp.as_deref().into_iter().chain(&node.gestures) {
                    self.usage(comp, usage, provided, top, at);
                }
            }
            View::Comp(usage) => self.usage(comp, usage, provided, top, at),
            View::Slot { value, .. } => self.value(comp, value, provided, top, at),
            View::ProvideService {
                service,
                value,
                body,
            } => {
                let outside: Vec<ServiceId> =
                    provided.iter().copied().filter(|s| s != service).collect();
                // An implementation that uses its own service gets the one around.
                let around = match provided.contains(service) {
                    true => provided,
                    false => &outside[..],
                };
                self.instance(value.comp, around, top, at.unwrap_or(comp.span));
                self.block(comp, *body, &with(provided, *service), top, at);
            }
            _ => blocks_of(view, &mut |block, _| {
                self.block(comp, block, provided, top, at)
            }),
        }
    }

    /// Views in a value. What a component shows of what it was given is followed where it was given.
    fn value(
        &mut self,
        comp: &'p Component,
        value: &'p Code,
        provided: &[ServiceId],
        top: &[ServiceId],
        at: Option<Span>,
    ) {
        let mut look = Look::new(self.program);
        look.views_in(&value.expr);
        for block in look.blocks {
            let of = std::ptr::from_ref(&comp.blocks[block]);
            if self.given.insert((of, provided.to_vec())) {
                self.block(comp, block, provided, top, at);
            }
        }
        for usage in &look.comps {
            self.instance(usage.comp, provided, top, at.unwrap_or(usage.span));
        }
    }

    fn usage(
        &mut self,
        comp: &'p Component,
        usage: &'p CompUse,
        provided: &[ServiceId],
        top: &[ServiceId],
        at: Option<Span>,
    ) {
        self.instance(usage.comp, provided, top, usage.span);
        // What the component provides around its slots is there too.
        let mut inside = provided.to_vec();
        for service in around_slots(self.program, usage.comp, 0).unwrap_or_default() {
            inside = with(&inside, service);
        }
        for (_, code) in &usage.props {
            self.value(comp, code, &inside, top, at);
        }
        for gesture in &usage.outer_gestures {
            self.usage(comp, gesture, provided, top, at);
        }
        let called = &self.program.comps[usage.comp];
        for prop in &called.props {
            if let Some(default) = &prop.default
                && usage.props.iter().all(|(cell, _)| *cell != prop.cell)
            {
                self.value(called, default, &inside, top, Some(usage.span));
            }
        }
    }
}

/// The services that a component provides around everything that it is given, or `None` if it shows nothing of it.
fn around_slots(program: &Program, id: CompId, depth: usize) -> Option<Vec<ServiceId>> {
    if depth > program.comps.len().min(16) {
        return None;
    }
    let comp = &program.comps[id];
    let mut common: Option<Vec<ServiceId>> = None;
    let mut add = |here: &[ServiceId]| {
        common = Some(match common.take() {
            Some(before) => before.into_iter().filter(|s| here.contains(s)).collect(),
            None => here.to_vec(),
        });
    };
    let mut open: Vec<(BlockId, Vec<ServiceId>)> = Vec::new();
    // Blocks that were given to other components: a function can show itself.
    let mut seen: Set<(BlockId, Vec<ServiceId>)> = Set::default();
    if !comp.blocks.is_empty() {
        open.push((BlockId(0), Vec::new()));
    }
    let given = |code: &Code| {
        let mut found = false;
        each_expr(&code.expr, &mut |e| {
            found |= matches!(&e.kind, ExprKind::Cell(cell)
                if matches!(comp.cells[*cell].kind, CellKind::Prop | CellKind::Bound));
        });
        found
    };
    while let Some((block, here)) = open.pop() {
        let mut views: Vec<&View> = comp.blocks[block].views.iter().collect();
        while let Some(view) = views.pop() {
            match view {
                View::Node(node) => views.extend(&node.children),
                View::Slot { value, .. } => {
                    if given(value) {
                        add(&here);
                    }
                }
                View::Comp(usage) => {
                    for (_, code) in &usage.props {
                        let mut look = Look::new(program);
                        look.views_in(&code.expr);
                        let passes_on = is_view(program, code) && given(code);
                        if look.blocks.is_empty() && !passes_on {
                            continue;
                        }
                        let mut inside = here.clone();
                        for service in
                            around_slots(program, usage.comp, depth + 1).unwrap_or_default()
                        {
                            inside = with(&inside, service);
                        }
                        if passes_on {
                            add(&inside);
                        }
                        let blocks = look.blocks.into_iter().map(|b| (b, inside.clone()));
                        open.extend(blocks.filter(|of| seen.insert(of.clone())));
                    }
                }
                View::ProvideService { service, body, .. } => {
                    open.push((*body, with(&here, *service)));
                }
                _ => blocks_of(view, &mut |block, _| open.push((block, here.clone()))),
            }
        }
    }
    common
}

fn is_view(program: &Program, code: &Code) -> bool {
    let ty = program.types.get(code.expr.ty);
    let ty = match ty {
        mosaic_ir::Ty::Optional(inner) => program.types.get(*inner),
        other => other,
    };
    match ty {
        mosaic_ir::Ty::View => true,
        mosaic_ir::Ty::Func { ret, .. } => *ret == mosaic_ir::TypeTable::VIEW,
        _ => false,
    }
}

/// Implementations on the same level that need each other to be made: for each circle, the services in it, and where the
/// first one says that it needs the next. `needs` has the services that each implementation of `level` uses.
fn circles(level: &[ServiceId], uses: &[Vec<(ServiceId, Span)>]) -> Vec<(Vec<ServiceId>, Span)> {
    let needs: Vec<Vec<(usize, Span)>> = level
        .iter()
        .zip(uses)
        .map(|(own, uses)| {
            // An implementation that uses its own service gets the one around.
            let others = uses.iter().filter(|(service, _)| service != own);
            others
                .filter_map(|(service, span)| {
                    let at = level.iter().position(|s| s == service)?;
                    Some((at, *span))
                })
                .collect()
        })
        .collect();
    let mut found = Vec::new();
    let mut reported = vec![false; level.len()];
    for start in 0..level.len() {
        if reported[start] {
            continue;
        }
        let mut before: Vec<Option<(usize, Span)>> = vec![None; level.len()];
        let mut open = std::collections::VecDeque::from([start]);
        while let Some(at) = open.pop_front() {
            for (next, span) in &needs[at] {
                if before[*next].is_none() {
                    before[*next] = Some((at, *span));
                    open.push_back(*next);
                }
            }
        }
        if before[start].is_none() {
            continue;
        }
        let mut way = Vec::new();
        let mut at = start;
        while let Some((from, span)) = before[at] {
            way.push((from, span));
            reported[from] = true;
            at = from;
            if at == start {
                break;
            }
        }
        way.reverse();
        let span = way[0].1;
        found.push((way.into_iter().map(|(i, _)| level[i]).collect(), span));
    }
    found
}

impl Checker<'_> {
    /// Reports default implementations that need each other to be made.
    pub fn service_circles(&mut self) {
        let services = self.program.services.iter_enumerated();
        let level: Vec<(ServiceId, CompId)> = services
            .filter_map(|(id, service)| Some((id, service.default?)))
            .collect();
        for (service, comp) in &level {
            let uses = self.uses_of(*comp);
            let Some((_, span)) = uses.iter().find(|(used, _)| used == service) else {
                continue;
            };
            let name = self.program.services[*service].name;
            self.report(
                Diagnostic::error(
                    "service.cycle",
                    *span,
                    format!("`{name}` can't be made, because it needs itself"),
                )
                .note(format!(
                    "inside of `{name}`, its members are known without `{name}.`"
                )),
            );
        }
        self.circles_among(&level);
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

    /// Reports implementations on the same level, such as all of an `app`, that need each other to be made. An
    /// implementation gets all services that it uses before its first values.
    pub fn circles_among(&mut self, level: &[(ServiceId, CompId)]) {
        let services: Vec<ServiceId> = level.iter().map(|l| l.0).collect();
        let uses: Vec<_> = level.iter().map(|l| self.uses_of(l.1)).collect();
        for (circle, span) in circles(&services, &uses) {
            let names: Vec<Symbol> = circle
                .iter()
                .map(|s| self.program.services[*s].name)
                .collect();
            let first = names[0];
            let steps: Vec<String> = names[1..]
                .iter()
                .chain([&first])
                .map(|name| format!("uses `{name}`"))
                .collect();
            self.report(
                Diagnostic::error(
                    "service.cycle",
                    span,
                    format!("`{first}` can't be made, because it needs itself"),
                )
                .note(format!("`{first}` {}", steps.join(", which ")))
                .note("a service gets all others that it uses before it begins, so one of them has to do without"),
            );
        }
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
