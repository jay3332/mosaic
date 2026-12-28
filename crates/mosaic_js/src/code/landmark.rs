//! The part of a page that it is for, `<main>`, which people can jump to.
//!
//! A program says it with `role: .main`, as `SidebarLayout` does. In one that doesn't, it is the outermost view of the window. A `Bar` at the top or at the
//! bottom has a meaning of its own for the whole page and can't be in it, so then it is what else stands beside the bar. Where several things do, nobody but
//! the program can know which one it is, and there is none.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use mosaic_abi::{EventId, NodeKind, PropId, Role};
use mosaic_base::{Idx, Span};
use mosaic_ir::visit::{Visitor, each_expr, read};
use mosaic_ir::{
    Attr, BlockId, Code, CompId, CompUse, Const, Expr, ExprKind, FuncBody, FuncId, HandlerEvent,
    Node, Program, Ty, TyId, TypeTable, View,
};

use super::view::plan::outermost;
use crate::Entry;

const ROOT: BlockId = BlockId(0);

/// Where a view is: its component, its block, and its number in each list of views on the way to it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Place {
    comp: CompId,
    block: BlockId,
    path: Vec<usize>,
}

/// The program, in which something has the role `.main`.
pub(crate) fn with_main(mut program: Cow<'_, Program>) -> Cow<'_, Program> {
    let places = Search::of(&program);
    if places.is_empty() {
        return program;
    }
    let changed = program.to_mut();
    for Place { comp, block, path } in places {
        let mut views = &mut changed.comps[comp].blocks[block].views;
        let (last, around) = path.split_last().expect("a view");
        for at in around {
            let View::Node(node) = &mut views[*at] else {
                unreachable!("the search goes through nodes");
            };
            views = &mut node.children;
        }
        let role = |span: Span| Attr {
            prop: PropId::Role,
            // The enum isn't in every program. For constants its numbers mean the same.
            value: Code::constant(Expr {
                kind: ExprKind::Const(Const::Int(Role::Main as i128)),
                ty: TypeTable::INT,
                span,
            }),
        };
        match &mut views[*last] {
            View::Node(node) => node.attrs.push(role(node.span)),
            View::Comp(usage) => usage.outer.push(role(usage.span)),
            _ => unreachable!("only these have attributes"),
        }
    }
    program
}

struct Search<'p> {
    program: &'p Program,
    found: Vec<Place>,
    /// The components that were looked at.
    seen: HashSet<CompId>,
    /// How many calls each component has.
    calls: HashMap<CompId, usize>,
    /// How many of the calls of a component are in the found places or on the way to them.
    taken: HashMap<CompId, usize>,
}

impl<'p> Search<'p> {
    fn of(program: &'p Program) -> Vec<Place> {
        let start = outermost(program, &Entry::App).first().copied();
        let routes = program.app.iter().flat_map(|app| &app.routes);
        let routes: Vec<CompId> = routes.map(|route| route.comp).collect();
        let Some(start) = start else {
            return Vec::new();
        };
        let mut says = Says::new(program, |role| role == Role::Main);
        for comp in routes.iter().chain([&start]) {
            says.inside(*comp);
        }
        if says.found {
            return Vec::new();
        }
        let mut calls = Calls(HashMap::new());
        read::walk_program(&mut calls, program);
        let mut out = Self {
            program,
            calls: calls.0,
            found: Vec::new(),
            seen: HashSet::new(),
            taken: HashMap::new(),
        };
        out.inside(start);
        // A component that is shown elsewhere too would be the main part there as well.
        let count = |all: &HashMap<CompId, usize>, comp| all.get(&comp).copied().unwrap_or(0);
        let (calls, taken) = (out.calls, out.taken);
        out.found
            .retain(|place| count(&calls, place.comp) <= count(&taken, place.comp));
        out.found
    }

    /// Whether something in a view has a meaning for the whole page.
    fn has_bar(&self, comp: CompId, view: &View) -> bool {
        let mut says = Says::new(self.program, |role| {
            matches!(role, Role::Banner | Role::Footer)
        });
        says.comp = comp;
        says.view(ROOT, view);
        says.found
    }

    /// Whether everything that a view shows is in front of the page, as messages and dialogs are.
    fn is_in_front(&self, comp: CompId, view: &View, seen: &mut Vec<CompId>) -> bool {
        let mut are = |comp: CompId, block: BlockId| {
            let views = &self.program.comps[comp].blocks[block].views;
            views.iter().all(|view| self.is_in_front(comp, view, seen))
        };
        match view {
            View::Node(node) => node.kind == NodeKind::Layer,
            View::Comp(usage) => {
                let of = &self.program.comps[usage.comp];
                if of.blocks.is_empty() || seen.contains(&usage.comp) {
                    return false;
                }
                seen.push(usage.comp);
                of.blocks[ROOT]
                    .views
                    .iter()
                    .all(|view| self.is_in_front(usage.comp, view, seen))
            }
            View::If { then, or_else, .. } => {
                are(comp, *then) && or_else.is_none_or(|block| are(comp, block))
            }
            View::Match { arms, .. } => arms.iter().all(|arm| are(comp, arm.body)),
            View::For { body, .. }
            | View::ProvideContext { body, .. }
            | View::ProvideService { body, .. } => are(comp, *body),
            View::Slot { .. } => false,
        }
    }

    fn inside(&mut self, comp: CompId) {
        if self.is_router(comp) {
            let routes = self.program.app.iter().flat_map(|app| &app.routes);
            return routes.for_each(|route| self.inside(route.comp));
        }
        let of = &self.program.comps[comp];
        if !of.blocks.is_empty() && self.seen.insert(comp) {
            self.block(comp, ROOT);
        }
    }

    fn block(&mut self, comp: CompId, block: BlockId) {
        let program = self.program;
        let views = &program.comps[comp].blocks[block].views;
        self.among(comp, block, &[], views);
    }

    /// Looks for it in views that stand beside each other.
    fn among(&mut self, comp: CompId, block: BlockId, around: &[usize], views: &'p [View]) {
        let of_page = |at: &usize| !self.is_in_front(comp, &views[*at], &mut Vec::new());
        let all: Vec<usize> = (0..views.len()).filter(of_page).collect();
        let others: Vec<usize> = (all.iter().copied())
            .filter(|at| !self.has_bar(comp, &views[*at]))
            .collect();
        let at = match (&others[..], &all[..]) {
            ([one], _) | ([], [one]) => *one,
            _ => return,
        };
        let is_whole = !others.is_empty();
        let path = [around, &[at]].concat();
        match &views[at] {
            View::Node(node) if is_whole => {
                if can_be_main(node) {
                    self.found.push(Place { comp, block, path });
                }
            }
            View::Node(node) => self.among(comp, block, &path, &node.children),
            View::Comp(usage) => {
                *self.taken.entry(usage.comp).or_default() += 1;
                if is_whole
                    && !self.is_router(usage.comp)
                    && self.calls.get(&usage.comp).is_some_and(|count| *count > 1)
                    && self.takes_role(usage, &mut Vec::new())
                {
                    // Its other calls are something else. One that has no others says it itself, so that this call stays as simple as it was.
                    self.found.push(Place { comp, block, path });
                } else {
                    self.inside(usage.comp);
                }
            }
            View::If { then, or_else, .. } => {
                self.block(comp, *then);
                if let Some(block) = or_else {
                    self.block(comp, *block);
                }
            }
            View::Match { arms, .. } => arms.iter().for_each(|arm| self.block(comp, arm.body)),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.block(comp, *body);
            }
            View::For { .. } | View::Slot { .. } => {}
        }
    }

    /// Whether a component shows the place that the program is at.
    fn is_router(&self, comp: CompId) -> bool {
        self.program.comps[comp].name.as_str() == "Router"
    }

    /// Whether the outermost view of a call has no other role.
    fn takes_role(&self, usage: &CompUse, seen: &mut Vec<CompId>) -> bool {
        let of = &self.program.comps[usage.comp];
        let is_given = usage.outer.iter().any(|attr| says_more(attr.prop))
            || usage.outer_handlers.iter().any(|on| is_click(on.event));
        if is_given || of.blocks.is_empty() || seen.contains(&usage.comp) {
            return false;
        }
        seen.push(usage.comp);
        match &of.blocks[ROOT].views[..] {
            [View::Node(node)] => can_be_main(node),
            [View::Comp(inner)] => self.takes_role(inner, seen),
            _ => false,
        }
    }
}

fn is_click(event: HandlerEvent) -> bool {
    event == HandlerEvent::Scene(EventId::Click)
}

/// Whether a property gives a view a meaning.
fn says_more(prop: PropId) -> bool {
    matches!(prop, PropId::Role | PropId::Href)
}

fn can_be_main(node: &Node) -> bool {
    let is_container = matches!(
        node.kind,
        NodeKind::Row
            | NodeKind::Column
            | NodeKind::Box
            | NodeKind::Grid
            | NodeKind::Flow
            | NodeKind::Scroll
            | NodeKind::Custom
    );
    let of_rules = node.rules.iter().flat_map(|rule| &rule.attrs);
    is_container
        && !(node.attrs.iter().chain(of_rules)).any(|attr| says_more(attr.prop))
        && !node.handlers.iter().any(|on| is_click(on.event))
}

/// Counts the calls of each component.
struct Calls(HashMap<CompId, usize>);

impl Visitor for Calls {
    fn comp_use(&mut self, usage: &CompUse) {
        *self.0.entry(usage.comp).or_default() += 1;
        read::walk_comp_use(self, usage);
    }
}

/// Finds out whether something can have one of some roles, with everything that it shows.
struct Says<'p> {
    program: &'p Program,
    wanted: fn(Role) -> bool,
    found: bool,
    /// The component of what is looked at.
    comp: CompId,
    comps: HashSet<CompId>,
    funcs: HashSet<FuncId>,
    blocks: HashSet<(CompId, BlockId)>,
}

impl<'p> Says<'p> {
    fn new(program: &'p Program, wanted: fn(Role) -> bool) -> Self {
        Self {
            program,
            wanted,
            found: false,
            comp: CompId(0),
            comps: HashSet::new(),
            funcs: HashSet::new(),
            blocks: HashSet::new(),
        }
    }

    fn inside(&mut self, comp: CompId) {
        if self.comps.insert(comp) {
            let outer = std::mem::replace(&mut self.comp, comp);
            read::walk_component(self, &self.program.comps[comp]);
            self.comp = outer;
        }
    }
}

impl Visitor for Says<'_> {
    fn attr(&mut self, attr: &Attr) {
        if attr.prop == PropId::Role {
            let program = self.program;
            each_expr(&attr.value.expr, &mut |e| {
                let is_role = matches!(program.types.get(e.ty), Ty::Enum(id, _)
                    if program.enums[*id].name.as_str() == "Role");
                if let ExprKind::Variant(case, _) = e.kind
                    && is_role
                {
                    self.found |= Role::from_u8(case as u8).is_some_and(self.wanted);
                }
            });
        }
        self.code(&attr.value);
    }
    fn comp_use(&mut self, usage: &CompUse) {
        self.inside(usage.comp);
        read::walk_comp_use(self, usage);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        let func = &self.program.funcs[*id];
        if let FuncBody::Expr(body) = &func.body
            && self.funcs.insert(*id)
        {
            let comp = func.owner.map_or(self.comp, |(comp, _)| comp);
            let outer = std::mem::replace(&mut self.comp, comp);
            self.expr(body);
            self.comp = outer;
        }
    }
    fn block_id(&mut self, id: &BlockId) {
        let program = self.program;
        let blocks = &program.comps[self.comp].blocks;
        if id.index() < blocks.len() && self.blocks.insert((self.comp, *id)) {
            for view in &blocks[*id].views {
                self.view(*id, view);
            }
        }
    }
}
