//! What is carried where nothing takes it, targets that nothing is carried to, and targets with places that have none.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::carry::Takes;
use mosaic_ir::{
    Attr, BlockId, CellKind, CompId, CompUse, Conversion, Expr, ExprKind, Handler, HandlerEvent,
    Node, Program, Ty, TyId, View, print,
};

use super::around::{Each, Step, each_view};
use super::dragging::Does;
use crate::comps::rules::walk::blocks_of;
use crate::hash::{Map, Set};
use crate::text::list_of_names;

/// Views in views in components can be many. Nothing is said after this many of them.
const MOST_STEPS: u32 = 10_000;

/// Looks at the views of the whole program.
pub(super) fn carried(program: &Program, is_library: &dyn Fn(Span) -> bool) -> Vec<Diagnostic> {
    let mut all = All {
        program,
        of: CompId(0),
        carries: Vec::new(),
        drops: Vec::new(),
        grips: Vec::new(),
        uses: Vec::new(),
        has_carry: Set::default(),
        found: Vec::new(),
    };
    for comp in program.comps.indices() {
        all.of = comp;
        each_view(program, comp, &mut all);
    }
    all.spread_carry();
    all.lonely_grips();
    all.without_partner(is_library);
    all.plain();
    all.copies();
    let mut found = all.found;
    found.retain(|(span, _)| !is_library(*span));
    found
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .collect()
}

/// `carry: task`
struct Carry {
    comp: CompId,
    ty: TyId,
    span: Span,
}

/// `on drop(task: Task) => …`
struct Target {
    comp: CompId,
    handler: Handler,
    item: TyId,
    takes: Takes,
}

/// `grip: true`, where nothing in the component itself carries something around it.
struct Grip {
    comp: CompId,
    span: Span,
    given_to: Vec<CompId>,
}

/// A component in the views of another.
struct Used {
    by: CompId,
    comp: CompId,
    span: Span,
    is_in_carry: bool,
    given_to: Vec<CompId>,
}

struct All<'p> {
    program: &'p Program,
    of: CompId,
    carries: Vec<Carry>,
    drops: Vec<Target>,
    grips: Vec<Grip>,
    uses: Vec<Used>,
    /// Components with a view that carries something, themselves or in one that they use.
    has_carry: Set<CompId>,
    found: Vec<(Span, Diagnostic)>,
}

/// Where the value is that a view carries.
fn carry_of(attrs: &[Attr]) -> Option<&Attr> {
    attrs.iter().find(|attr| attr.prop == PropId::Carry)
}

/// Whether what is around a view carries something for certain, and else the components that may.
fn around_carries(around: &[Step<'_>]) -> Result<(), Vec<CompId>> {
    let mut given_to = Vec::new();
    for step in around {
        match step {
            Step::Node(node) if carry_of(&node.attrs).is_some() => return Ok(()),
            Step::Node(_) => {}
            Step::Given(usage) if carry_of(&usage.outer).is_some() => return Ok(()),
            Step::Given(usage) => given_to.push(usage.comp),
            Step::Unknown => return Ok(()),
        }
    }
    Err(given_to)
}

impl Each for All<'_> {
    fn node(&mut self, node: &Node, around: &[Step<'_>]) {
        self.attrs(&node.attrs, around, None);
        let of = self.of;
        self.handlers(&node.handlers, &|places| {
            places.views(of, &node.children, Some(node.kind));
        });
    }

    fn usage(&mut self, usage: &CompUse, around: &[Step<'_>]) {
        self.attrs(&usage.outer, around, Some(usage.comp));
        let of = self.of;
        self.handlers(&usage.outer_handlers, &|places| {
            places.usage(of, usage, None);
        });
        let around = match carry_of(&usage.outer) {
            Some(_) => Ok(()),
            None => around_carries(around),
        };
        self.uses.push(Used {
            by: self.of,
            comp: usage.comp,
            span: usage.span,
            is_in_carry: around.is_ok(),
            given_to: around.err().unwrap_or_default(),
        });
    }
}

impl All<'_> {
    /// `of` is the component that they are given to.
    fn attrs(&mut self, attrs: &[Attr], around: &[Step<'_>], of: Option<CompId>) {
        let carry = carry_of(attrs);
        if let Some(attr) = carry {
            self.has_carry.insert(self.of);
            let value = &attr.value.expr;
            self.carries.push(Carry {
                comp: self.of,
                ty: self.program.types.without_optional(value.ty),
                span: value.span,
            });
        }
        let grip = attrs.iter().find(|attr| attr.prop == PropId::Grip);
        if let Some(grip) = grip.filter(|_| carry.is_none())
            && let Err(mut given_to) = around_carries(around)
        {
            given_to.extend(of);
            self.grips.push(Grip {
                comp: self.of,
                span: grip.value.expr.span,
                given_to,
            });
        }
    }

    /// `look` searches for places in the view that has the handlers.
    fn handlers(&mut self, handlers: &[Handler], look: &dyn Fn(&mut Places<'_>)) {
        let mut found = Vec::new();
        for handler in handlers {
            if handler.event != HandlerEvent::Scene(EventId::Drop) {
                continue;
            }
            let takes = self.program.takes(handler.func);
            let Some(item) = takes.item else { continue };
            self.drops.push(Target {
                comp: self.of,
                handler: handler.clone(),
                item,
                takes,
            });
            if let Some(before) = takes.before {
                let mut places = Places {
                    program: self.program,
                    of: self.of,
                    item,
                    before,
                    found: Vec::new(),
                    has_carry: false,
                    is_open: self.program.is_open(before) || self.program.is_open(item),
                    is_given: false,
                    around: Vec::new(),
                    steps: MOST_STEPS,
                };
                look(&mut places);
                if let Some(problem) = places.problem(handler) {
                    found.push((handler.span, problem));
                }
            }
        }
        self.found.append(&mut found);
    }

    fn spread_carry(&mut self) {
        loop {
            let before = self.has_carry.len();
            for used in &self.uses {
                if self.has_carry.contains(&used.comp) {
                    self.has_carry.insert(used.by);
                }
            }
            if self.has_carry.len() == before {
                return;
            }
        }
    }

    /// The components that are used in a view that carries something.
    fn in_carry(&self) -> Set<CompId> {
        let mut inside = Set::default();
        loop {
            let before = inside.len();
            for used in &self.uses {
                let is_inside = used.is_in_carry
                    || inside.contains(&used.by)
                    || used.given_to.iter().any(|of| self.has_carry.contains(of));
                if is_inside {
                    inside.insert(used.comp);
                }
            }
            if inside.len() == before {
                return inside;
            }
        }
    }

    fn lonely_grips(&mut self) {
        if self.grips.is_empty() {
            return;
        }
        let inside = self.in_carry();
        let is_exported = |comp: CompId| self.program.comps[comp].exported;
        let may_carry = |given_to: &[CompId]| given_to.iter().any(|of| self.has_carry.contains(of));
        let mut lonely = Vec::new();
        // Such as `Grip`: whether it has something to pick up is another question for each use.
        let mut asking = Vec::new();
        for grip in self.grips.iter().filter(|grip| !may_carry(&grip.given_to)) {
            if is_exported(grip.comp) {
                asking.push(grip.comp);
            } else if !inside.contains(&grip.comp) {
                lonely.push(grip.span);
            }
        }
        let mut seen: Set<CompId> = asking.iter().copied().collect();
        while let Some(comp) = asking.pop() {
            for used in self.uses.iter().filter(|used| used.comp == comp) {
                if used.is_in_carry || may_carry(&used.given_to) {
                    continue;
                }
                if is_exported(used.by) {
                    if seen.insert(used.by) {
                        asking.push(used.by);
                    }
                } else if !inside.contains(&used.by) {
                    lonely.push(used.span);
                }
            }
        }
        self.found.extend(lonely.into_iter().map(|span| {
            let problem = Diagnostic::error(
                "grip.alone",
                span,
                "there is nothing to pick up: no view around this one has `carry`",
            )
            .note("write `carry: …` on the view that goes on its way, with this one in it");
            (span, problem)
        }));
    }

    /// Whether others can bring what isn't in the program: it is a library.
    fn can_be_elsewhere(&self, comp: CompId) -> bool {
        self.program.app.is_none() && self.program.comps[comp].exported
    }

    fn without_partner(&mut self, is_library: &dyn Fn(Span) -> bool) {
        let program = self.program;
        let taken: Vec<TyId> = self.drops.iter().map(|target| target.item).collect();
        let carried: Vec<TyId> = self.carries.iter().map(|carry| carry.ty).collect();
        // The library carries types of its own, which nobody else can name.
        let names = |types: &mut dyn Iterator<Item = (Span, TyId)>| {
            let mut names: Vec<String> = Vec::new();
            for (_, ty) in types.filter(|(span, _)| !is_library(*span)) {
                let name = print::ty(program, ty);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            names
        };
        // What can't be carried is an error already.
        let is_open = |ty: TyId| program.is_open(ty) || !program.can_be_carried(ty);
        let has_open = |types: &[TyId]| types.iter().any(|ty| is_open(*ty));
        for carry in &self.carries {
            let is_known = taken.contains(&carry.ty) || has_open(&taken) || is_open(carry.ty);
            if is_known || self.can_be_elsewhere(carry.comp) {
                continue;
            }
            let shown = print::ty(program, carry.ty);
            let message = format!("nothing in the program takes a `{shown}`");
            let mut problem = Diagnostic::warning("carry.nowhere", carry.span, message);
            problem = match names(&mut self.drops.iter().map(|to| (to.handler.span, to.item))) {
                taken if taken.is_empty() => problem.note(format!(
                    "a view takes it with `on drop(item: {shown}) => …`"
                )),
                taken => problem.note(format!(
                    "there are targets for {}",
                    list_of_names(taken.iter())
                )),
            };
            self.found.push((carry.span, problem));
        }
        for target in &self.drops {
            let is_known =
                carried.contains(&target.item) || has_open(&carried) || is_open(target.item);
            if is_known || self.can_be_elsewhere(target.comp) {
                continue;
            }
            let at = target.handler.span;
            let shown = print::ty(program, target.item);
            let message = format!("nothing in the program carries a `{shown}`");
            let mut problem = Diagnostic::warning("drop.nothing", at, message);
            problem = match names(&mut self.carries.iter().map(|carry| (carry.span, carry.ty))) {
                carried if carried.is_empty() => {
                    problem.note(format!("a view with `carry: …` brings a `{shown}`"))
                }
                carried => problem.note(format!("views carry {}", list_of_names(carried.iter()))),
            };
            self.found.push((at, problem));
        }
    }

    /// Different things that are carried as the same plain type, so that they go to the same places.
    fn plain(&mut self) {
        let mut first: Map<TyId, Span> = Map::default();
        for carry in &self.carries {
            let is_plain = matches!(
                self.program.types.get(carry.ty),
                Ty::Str
                    | Ty::Int(_)
                    | Ty::Float
                    | Ty::Float32
                    | Ty::Bool
                    | Ty::Char
                    | Ty::Color
                    | Ty::Dim(_)
            );
            if !is_plain {
                continue;
            }
            let known = *first.entry(carry.ty).or_insert(carry.span);
            if known == carry.span {
                continue;
            }
            let shown = print::ty(self.program, carry.ty);
            let message = format!("every `{shown}` that is carried goes to the same places");
            let problem = Diagnostic::warning("carry.plain", carry.span, message)
                .label(known, format!("this is a `{shown}`, too"))
                .note("carry the thing itself, or give its `id` a type of its own");
            self.found.push((carry.span, problem));
        }
    }

    /// Places in a list that only a component knows, where an item of another list of the same kind can be put.
    fn copies(&mut self) {
        let program = self.program;
        let has_places = |target: &&Target| target.takes.before.is_some();
        if !self.drops.iter().any(|target| has_places(&target)) {
            return;
        }
        let several = self.several();
        for target in self.drops.iter().filter(has_places) {
            let func = &program.funcs[target.handler.func];
            let comp = &program.comps[target.comp];
            let is_own = |cell: usize| {
                let cell = &comp.cells.raw[cell];
                let holds = match program.types.get(cell.ty) {
                    Ty::List(item) => *item == target.item,
                    _ => false,
                };
                holds && matches!(cell.kind, CellKind::State(_))
            };
            let is_alone = target.takes.is_asked
                || !several.contains(&target.comp)
                || !func.needs.is_empty()
                || !func.writes.iter().any(is_own)
                || Does::of(program, target.handler.func).is_more;
            if is_alone {
                continue;
            }
            let shown = print::ty(program, target.item);
            let message = format!(
                "a `{shown}` from another `{}` can be let go here, and stays there too",
                comp.name
            );
            let at = target.handler.span;
            let problem = Diagnostic::warning("drop.copies", at, message)
                .note("take only what is in the list: `on drop(item: …, before: …) if items.contains(item) => …`")
                .note("or keep all lists in one place, such as a `service`");
            self.found.push((at, problem));
        }
    }

    /// The components of which there can be several.
    fn several(&self) -> Set<CompId> {
        let mut once = Set::default();
        let mut several: Set<CompId> = Set::default();
        for used in &self.uses {
            if !once.insert(used.comp) {
                several.insert(used.comp);
            }
        }
        for (id, comp) in self.program.comps.iter_enumerated() {
            if comp.exported && !once.contains(&id) && self.program.app.is_none() {
                several.insert(id);
            }
            for block in comp.blocks.iter() {
                for view in &block.views {
                    if let View::For { body, .. } = view {
                        self.used_in(id, *body, &mut several);
                    }
                    if let View::Node(node) = view {
                        self.used_in_loops(id, &node.children, &mut several);
                    }
                }
            }
        }
        loop {
            let before = several.len();
            for used in &self.uses {
                if several.contains(&used.by) {
                    several.insert(used.comp);
                }
            }
            if several.len() == before {
                return several;
            }
        }
    }

    fn used_in_loops(&self, comp: CompId, views: &[View], out: &mut Set<CompId>) {
        for view in views {
            match view {
                View::Node(node) => self.used_in_loops(comp, &node.children, out),
                View::For { body, .. } => self.used_in(comp, *body, out),
                _ => {}
            }
        }
    }

    /// The components that a block uses, also in what it gives to others.
    fn used_in(&self, comp: CompId, block: BlockId, out: &mut Set<CompId>) {
        crate::comps::rules::walk::each_in_block(self.program, comp, block, &mut |part| {
            if let crate::comps::rules::walk::Part::View(View::Comp(usage)) = part {
                out.insert(usage.comp);
            }
        });
    }
}

/// Whether a value of the type `View` is known to be only text, or nothing.
fn is_text(value: &Expr) -> bool {
    matches!(
        value.kind,
        ExprKind::Convert(Conversion::TextView, _) | ExprKind::None
    )
}

/// A `for` whose items are carried.
struct Loop {
    span: Span,
    /// The view that it stands in directly, if that is one of the runtime.
    holder: Option<NodeKind>,
    has_one_view: bool,
}

/// Looks for the items of a target.
struct Places<'p> {
    program: &'p Program,
    /// The component with the target.
    of: CompId,
    item: TyId,
    before: TyId,
    found: Vec<Loop>,
    /// Something here is carried, and not in a `for` further inside.
    has_carry: bool,
    /// Something isn't known.
    is_open: bool,
    /// What the component that is looked at was given to show carries something.
    is_given: bool,
    /// The components around it.
    around: Vec<CompId>,
    steps: u32,
}

impl Places<'_> {
    fn block(&mut self, comp: CompId, block: BlockId, holder: Option<NodeKind>) {
        let program = self.program;
        self.views(comp, &program.comps[comp].blocks[block].views, holder);
    }

    fn views(&mut self, comp: CompId, views: &[View], holder: Option<NodeKind>) {
        for view in views {
            self.steps = self.steps.saturating_sub(1);
            if self.steps == 0 {
                self.is_open = true;
                return;
            }
            match view {
                View::Node(node) => self.node(comp, node),
                View::Comp(usage) => {
                    self.attrs(&usage.outer);
                    self.usage(comp, usage, holder);
                }
                View::For { body, span, .. } => {
                    let outer = std::mem::take(&mut self.has_carry);
                    self.block(comp, *body, holder);
                    if std::mem::replace(&mut self.has_carry, outer) {
                        let views = &self.program.comps[comp].blocks[*body].views;
                        self.found.push(Loop {
                            span: *span,
                            holder,
                            has_one_view: views.len() == 1,
                        });
                    }
                }
                View::Slot { value, .. } if is_text(&value.expr) => {}
                View::Slot { .. } => self.shown_from_outside(comp),
                _ => {
                    let mut blocks = Vec::new();
                    blocks_of(view, &mut |block, _| blocks.push(block));
                    for block in blocks {
                        self.block(comp, block, holder);
                    }
                }
            }
        }
    }

    fn node(&mut self, comp: CompId, node: &Node) {
        self.attrs(&node.attrs);
        let is_same = |handler: &Handler| {
            handler.event == HandlerEvent::Scene(EventId::Drop) && {
                let takes = self.program.takes(handler.func);
                (takes.item, takes.before) == (Some(self.item), Some(self.before))
            }
        };
        // The items of a target inside belong to that one.
        if !node.handlers.iter().any(is_same) {
            self.views(comp, &node.children, Some(node.kind));
        }
    }

    /// Something that `comp` was given is shown in it.
    fn shown_from_outside(&mut self, comp: CompId) {
        self.is_open |= comp == self.of;
        self.has_carry |= self.is_given;
    }

    fn usage(&mut self, comp: CompId, usage: &CompUse, holder: Option<NodeKind>) {
        let outer = std::mem::take(&mut self.has_carry);
        for (_, value) in &usage.props {
            let mut blocks = Vec::new();
            mosaic_ir::visit::each_expr(&value.expr, &mut |e| {
                if let ExprKind::ViewBlock(block) = e.kind {
                    blocks.push(block);
                }
            });
            if blocks.is_empty() && self.shows_views(value.expr.ty) && !is_text(&value.expr) {
                self.shown_from_outside(comp);
            }
            for block in blocks {
                self.block(comp, block, None);
            }
        }
        // The component can show that for each of its items.
        let is_given = std::mem::replace(&mut self.has_carry, outer);
        let has_views = !self.program.comps[usage.comp].blocks.is_empty();
        if !has_views || usage.comp == self.of || self.around.contains(&usage.comp) {
            self.has_carry |= is_given;
            return;
        }
        let given_before = std::mem::replace(&mut self.is_given, is_given);
        self.around.push(usage.comp);
        self.block(usage.comp, BlockId(0), holder);
        self.around.pop();
        self.is_given = given_before;
    }

    /// Whether a value of this type is made of views.
    fn shows_views(&self, ty: TyId) -> bool {
        let types = &self.program.types;
        match types.get(types.without_optional(ty)) {
            Ty::View => true,
            Ty::Func { ret, .. } => matches!(types.get(*ret), Ty::View),
            _ => false,
        }
    }

    fn attrs(&mut self, attrs: &[Attr]) {
        let Some(attr) = carry_of(attrs) else { return };
        let ty = self.program.types.without_optional(attr.value.expr.ty);
        self.has_carry |= ty == self.before;
        self.is_open |= self.program.is_open(ty);
    }

    fn problem(&self, handler: &Handler) -> Option<Diagnostic> {
        let shown = print::ty(self.program, self.before);
        let error = |message: String| Diagnostic::error("drop.items", handler.span, message);
        let first = match self.found.as_slice() {
            [] if self.is_open => return None,
            [] => {
                let message =
                    format!("there are no places here: no `for` in this view carries a `{shown}`");
                return Some(
                    error(message)
                        .note("write `carry: …` on the view of each item, or leave out the second parameter to take it as a whole"),
                );
            }
            [first] => first,
            [first, second, ..] => {
                let message = format!(
                    "two lists of `{shown}` are in this view, and only one can have the places"
                );
                return Some(
                    error(message)
                        .label(first.span, "this is one of them")
                        .label(second.span, "this is another one")
                        .note("write `on drop` on the view around each of them"),
                );
            }
        };
        if !first.has_one_view {
            return Some(
                error(
                    "the places are between views, and this `for` makes several for an item".into(),
                )
                .label(first.span, "put them into a `Column` or `Row`"),
            );
        }
        let holder = first.holder?;
        let is_list = matches!(
            holder,
            NodeKind::Column | NodeKind::Row | NodeKind::Flow | NodeKind::Grid
        );
        (!is_list).then(|| {
            let message = format!(
                "the items stand in a `{}`, which has no places between them",
                holder.name()
            );
            error(message).label(
                first.span,
                "put them into a `Column`, `Row`, `Flow` or `Grid`",
            )
        })
    }
}
