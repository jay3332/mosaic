//! Checks components and views.

use mosaic_abi::{EventId, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::Idx;

use super::{
    Stage, Validator,
    code::{At, Want, param_types},
    repeated,
};
use crate::{
    Attr, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Component, Dim,
    Handler, HandlerEvent, Implements, Node, Pixel, Rule, StyleCond, Ty, TyId, TypeTable, View,
    ViewKind,
    types_util::{Env, matches, of_numbers, underlying},
};

/// Blocks shown by something so far.
struct Shown(Vec<u32>);

impl<'a> Validator<'a> {
    pub(super) fn component(&mut self, id: CompId) {
        let program = self.program;
        let c: &'a Component = &program.comps[id];
        self.place = format!("component `{}`", c.path);
        self.ensure(self.stage != Stage::Mono || c.generics.is_empty(), || {
            "still has type parameters".into()
        });
        if c.blocks.is_empty() {
            self.ensure(!matches!(c.kind, CompKind::View), || {
                "has no root block".into()
            });
        } else if !self.blocks(c) {
            return;
        }
        let at = At {
            comp: Some(id),
            block: None,
            generics: c.generics.len(),
            spec: false,
        };
        for (cell, decl) in c.cells.iter_enumerated() {
            self.cell(at, c, cell, decl);
        }
        self.members(at, id, c);
        if let Some(implements) = &c.implements {
            self.implements(id, c, implements);
        }
        let spec = At {
            spec: true,
            block: Some(BlockId(0)),
            ..at
        };
        for s in &c.specs {
            for code in s
                .givens
                .iter()
                .chain(&s.asserts)
                .chain(s.budgets.iter().map(|(c, _)| c))
            {
                self.code(spec, code, TypeTable::BOOL);
            }
        }
        let mut shown = Shown(vec![0; c.blocks.len()]);
        for (block, decl) in c.blocks.iter_enumerated() {
            let at = At {
                block: Some(block),
                ..at
            };
            for view in &decl.views {
                self.view(at, view, &mut shown);
            }
            let kind = self.kind(c, &decl.views);
            self.ensure(
                block != BlockId(0) || kind.is_none_or(|kind| kind == c.shows),
                || format!("isn't of the kind {:?}", c.shows),
            );
        }
        for (block, times) in shown.0.iter().enumerate().skip(1) {
            self.ensure(*times <= 1, || {
                format!("block {block} is shown by {times} views")
            });
        }
    }

    /// The kind of these views, which have to be of the same one. `None` when nothing says it.
    pub(super) fn kind(&mut self, c: &Component, views: &[View]) -> Option<ViewKind> {
        let mut kinds = Vec::new();
        self.kinds(c, views, &mut kinds);
        let first = *kinds.first()?;
        self.ensure(kinds.iter().all(|kind| *kind == first), || {
            "a thing in space and a flat view stand side by side".into()
        });
        Some(first)
    }

    /// The type that views of a kind have at this stage.
    pub(super) fn view_type(&self, kind: ViewKind) -> TyId {
        match self.stage {
            Stage::Checked => kind.ty(),
            Stage::Mono => TypeTable::VIEW,
        }
    }

    fn kinds(&self, c: &Component, views: &[View], out: &mut Vec<ViewKind>) {
        for view in views {
            let mut inside = |block: BlockId| self.kinds(c, &c.blocks[block].views, out);
            match view {
                View::Node(node) => out.push(ViewKind::of_node(node.kind)),
                View::Comp(usage) => out.push(self.program.comps[usage.comp].shows),
                // After `mono` things have the type of flat views.
                View::Slot { value, .. } if self.stage == Stage::Checked => {
                    out.extend(ViewKind::of(value.expr.ty));
                }
                View::Slot { .. } => {}
                View::If { then, or_else, .. } => {
                    inside(*then);
                    or_else.iter().for_each(|block| inside(*block));
                }
                View::Match { arms, .. } => arms.iter().for_each(|arm| inside(arm.body)),
                View::For { body, .. }
                | View::ProvideContext { body, .. }
                | View::ProvideService { body, .. } => inside(*body),
            }
        }
    }

    /// Checks how blocks are nested. False when they can't be followed.
    fn blocks(&mut self, c: &Component) -> bool {
        let before = self.errors.len();
        for (id, block) in c.blocks.iter_enumerated() {
            match block.parent {
                None => self.ensure(id == BlockId(0), || format!("block {} has no parent", id.0)),
                Some(_) if id == BlockId(0) => self.error("the root block has a parent"),
                Some(parent) => {
                    let mut at = parent;
                    let mut steps = 0;
                    while let Some(next) = c.blocks[at].parent {
                        at = next;
                        steps += 1;
                        if steps > c.blocks.len() {
                            self.error(format!("block {} is nested in itself", id.0));
                            return false;
                        }
                    }
                }
            }
            for (cells, lets) in [(&block.params, false), (&block.lets, true)] {
                for cell in cells {
                    let decl = &c.cells[*cell];
                    let fits = decl.block == Some(id)
                        && match decl.kind {
                            CellKind::Let(_) => lets,
                            CellKind::Item | CellKind::Bound | CellKind::SlotParam => !lets,
                            _ => false,
                        };
                    self.ensure(fits, || {
                        format!(
                            "block {} lists cell `{}`, which isn't its own",
                            id.0, decl.name
                        )
                    });
                }
            }
            if let Some(cell) = repeated(block.params.iter().chain(&block.lets)) {
                self.error(format!("block {} lists cell {} twice", id.0, cell.0));
            }
        }
        self.errors.len() == before
    }

    fn cell(&mut self, at: At, c: &'a Component, id: CellId, cell: &'a Cell) {
        let program = self.program;
        let name = cell.name;
        self.value_type(cell.ty);
        let in_block = matches!(
            cell.kind,
            CellKind::Item | CellKind::Bound | CellKind::SlotParam | CellKind::Let(_)
        );
        match cell.block {
            Some(block) if in_block => {
                let decl = &c.blocks[block];
                self.ensure(decl.params.contains(&id) || decl.lets.contains(&id), || {
                    format!("cell `{name}` isn't listed by its block")
                });
            }
            Some(_) => self.error(format!("member cell `{name}` is in a block")),
            None => self.ensure(!in_block, || format!("cell `{name}` has no block")),
        }
        let at = At {
            block: cell.block,
            ..at
        };
        match &cell.kind {
            CellKind::Prop => {
                let times = c.props.iter().filter(|p| p.cell == id).count();
                self.ensure(times == 1, || {
                    format!("property `{name}` is declared {times} times")
                });
            }
            CellKind::State(code) => {
                self.code(at, code, cell.ty);
                // First values are set in order, and async cells start after them.
                for dep in code.deps.iter() {
                    let other = &c.cells.raw[dep];
                    let later = match other.kind {
                        CellKind::State(_) => dep >= id.index(),
                        CellKind::Async { .. } | CellKind::LastValue(_) => true,
                        _ => false,
                    };
                    self.ensure(!later, || {
                        format!(
                            "state `{name}` starts with `{}`, which has no value yet",
                            other.name
                        )
                    });
                }
            }
            CellKind::Computed(code) => {
                self.code(at, code, cell.ty);
            }
            CellKind::Let(code) => {
                self.code(at, code, cell.ty);
                let lets = cell.block.map(|b| &c.blocks[b].lets);
                let later = lets.and_then(|lets| lets.split(|l| *l == id).nth(1));
                for other in later.into_iter().flatten() {
                    self.ensure(!code.deps.contains(other.index()), || {
                        format!(
                            "`let {name}` uses `{}`, which comes after it",
                            c.cells[*other].name
                        )
                    });
                }
            }
            CellKind::Async { call, fallible, .. } => {
                let ty = call.expr.ty;
                self.code(at, call, ty);
                let fits = match program.types.get(ty) {
                    Ty::Task(result) => self.loads(cell.ty, *result, *fallible),
                    Ty::Error => true,
                    _ => false,
                };
                self.ensure(fits, || {
                    format!("`async computed {name}` isn't a `Load` of what its call gives")
                });
            }
            CellKind::LastValue(of) => {
                let fits = matches!(c.cells[*of].kind, CellKind::Async { .. })
                    && match program.types.get(cell.ty) {
                        Ty::Optional(inner) => self
                            .load_parts(c.cells[*of].ty)
                            .is_none_or(|(value, _)| value == *inner),
                        _ => false,
                    };
                self.ensure(fits, || {
                    format!("`{name}` isn't the last value of a `Load`")
                });
            }
            CellKind::Context(context) => {
                let ty = program.contexts[*context].ty;
                self.ensure(cell.ty == ty, || {
                    format!("context `{name}` has another type")
                });
            }
            CellKind::Service(service, i) => {
                let service = &program.services[*service];
                let ty = service.cells.get(*i as usize).map(|(_, ty)| *ty);
                self.ensure(ty == Some(cell.ty), || {
                    format!("`{name}` isn't what service `{}` offers", service.name)
                });
            }
            CellKind::SelfWidth | CellKind::SelfHeight => {
                self.ensure(cell.ty == TypeTable::PX, || {
                    format!("`{name}` isn't a length")
                });
            }
            CellKind::SelfIs(what) => {
                let is_known = matches!(
                    what,
                    Interaction::Hovered | Interaction::Pressed | Interaction::Focused
                );
                self.ensure(is_known && cell.ty == TypeTable::BOOL, || {
                    format!("`{name}` isn't a `bool` about the pointer, a press or the focus")
                });
            }
            CellKind::Environment(of) => {
                let fits = match of.as_str() {
                    "window.width" | "window.height" => cell.ty == TypeTable::PX,
                    "dark" | "reduced_motion" | "can_hover" | "window.visible"
                    | "window.active" | "window.full_screen" | "typing" => {
                        cell.ty == TypeTable::BOOL
                    }
                    "fonts" => cell.ty == TypeTable::INT,
                    "storage_problem" => matches!(program.types.get(cell.ty), Ty::Optional(of)
                        if matches!(program.types.get(*of), Ty::Enum(..))),
                    "direction" => matches!(program.types.get(cell.ty), Ty::Enum(..)),
                    "locale" => matches!(program.types.get(cell.ty), Ty::Struct(..)),
                    _ => false,
                };
                self.ensure(fits, || format!("`{of}` isn't a fact with this type"));
            }
            CellKind::Item | CellKind::Bound | CellKind::SlotParam => {}
        }
    }

    /// The value and error of a `Load`.
    fn load_parts(&self, ty: TyId) -> Option<(TyId, Option<TyId>)> {
        let Ty::Enum(id, args) = self.program.types.get(ty) else {
            return None;
        };
        let cases = &self.program.enums[*id].cases;
        let part = |name: &str| {
            let case = cases.iter().find(|c| c.name == name)?;
            let ty = case.payload.first()?.1;
            match self.program.types.get(ty) {
                Ty::Param(i, _) => args.get(*i as usize).copied(),
                _ => Some(ty),
            }
        };
        Some((part("ready")?, part("failed")))
    }

    /// Whether `load` holds what a call with this result gives.
    fn loads(&self, load: TyId, result: TyId, fallible: bool) -> bool {
        let Some((value, error)) = self.load_parts(load) else {
            return *self.program.types.get(load) == Ty::Error;
        };
        if !fallible {
            return value == result;
        }
        let Ty::Enum(id, args) = self.program.types.get(result) else {
            return false;
        };
        let env = Env::of(args);
        let cases = &self.program.enums[*id].cases;
        let fits = |case: usize, ty: TyId| {
            let payload = cases.get(case).and_then(|c| c.payload.first());
            payload.is_some_and(|(_, p)| matches(self.program, *p, env, ty))
        };
        fits(0, value) && error.is_some_and(|e| fits(1, e))
    }

    fn members(&mut self, at: At, id: CompId, c: &'a Component) {
        let program = self.program;
        for prop in &c.props {
            let cell = &c.cells[prop.cell];
            self.ensure(matches!(cell.kind, CellKind::Prop), || {
                format!("`{}` is listed as a property but isn't one", cell.name)
            });
            if let Some(default) = &prop.default {
                self.code(at, default, cell.ty);
            }
        }
        if let Some(name) = repeated(c.events.iter().map(|e| e.name)) {
            self.error(format!("has two events `{name}`"));
        }
        for (_, func) in &c.funcs {
            let f = &program.funcs[*func];
            self.ensure(f.owner.is_some_and(|(comp, _)| comp == id), || {
                format!("function `{}` belongs elsewhere", f.name)
            });
        }
        let mut started: Vec<(crate::FuncId, &str)> = Vec::new();
        for watch in &c.watches {
            let ty = watch.value.expr.ty;
            self.code(at, &watch.value, ty);
            started.push((watch.func, "watch"));
        }
        for (index, (fact, code)) in c.page.iter().enumerate() {
            self.code(at, code, code.expr.ty);
            self.ensure(c.page[..index].iter().all(|(f, _)| f != fact), || {
                format!("says `{}` of its page twice", fact.name())
            });
        }
        started.extend(c.mounts.iter().map(|m| (*m, "mount")));
        for (func, what) in started {
            let params = self.runs_in(func, id, what);
            let is_async = program.funcs[func].is_async;
            self.ensure(params.is_empty() && is_async, || {
                format!("a {what} isn't an async function without parameters")
            });
        }
        match &c.kind {
            CompKind::View | CompKind::Service | CompKind::Platform(_) => {}
            CompKind::Gesture { phase, phases } => {
                let cell = &c.cells[*phase];
                let fits = cell.ty == TypeTable::INT && matches!(cell.kind, CellKind::State(_));
                self.ensure(fits, || {
                    "the phase isn't a number the gesture can change".into()
                });
                for handlers in phases {
                    self.handlers(at, None, handlers);
                }
            }
            CompKind::Layout(func) | CompKind::Draw(func) => {
                let params = self.runs_in(*func, id, "function");
                self.ensure(params.len() == 2, || {
                    "`arrange` or `paint` doesn't take two values".into()
                });
            }
        }
        if let Some(pixel) = &c.pixel {
            self.pixel(id, c, *pixel);
        }
    }

    fn pixel(&mut self, id: CompId, c: &Component, pixel: Pixel) {
        let params = self.runs_in(pixel.func, id, "function");
        let program = self.program;
        self.ensure(matches!(c.kind, CompKind::Draw(_)), || {
            "only a drawing has `pixel`".into()
        });
        let is_pair = |ty: &TyId| match program.types.get(*ty) {
            Ty::Struct(id, _) => {
                let fields = &program.structs[*id].fields;
                fields.len() == 2 && fields.iter().all(|f| f.ty == TypeTable::PX)
            }
            _ => false,
        };
        let is_layer = |ty: &TyId| matches!(program.types.get(*ty), Ty::Opaque(_));
        let fits = match &params[..] {
            [at, size] => !pixel.behind && is_pair(at) && is_pair(size),
            [at, size, behind] => pixel.behind && is_pair(at) && is_pair(size) && is_layer(behind),
            _ => false,
        };
        let func = &program.funcs[pixel.func];
        self.ensure(
            fits && func.ret == TypeTable::COLOR && !func.is_async,
            || "`pixel` isn't a function from a position and a size to a color".into(),
        );
    }

    fn implements(&mut self, id: CompId, c: &Component, implements: &Implements) {
        let program = self.program;
        let service = &program.services[implements.service];
        if implements.methods.len() != service.methods.len()
            || implements.cells.len() != service.cells.len()
        {
            self.error(format!("doesn't have everything `{}` offers", service.name));
            return;
        }
        for (own, interface) in implements.methods.iter().zip(&service.methods) {
            let interface = &program.funcs[*interface];
            let params = self.runs_in(*own, id, "function");
            let f = &program.funcs[*own];
            let same = params == param_types(interface, 0)
                && f.ret == interface.ret
                && f.is_async == interface.is_async;
            self.ensure(same, || {
                format!("`{}` has another signature than in the service", f.name)
            });
        }
        for (cell, (name, ty)) in implements.cells.iter().zip(&service.cells) {
            self.ensure(c.cells[*cell].ty == *ty, || {
                format!("`{name}` has another type than in the service")
            });
        }
    }

    // Views

    fn view(&mut self, at: At, view: &'a View, shown: &mut Shown) {
        let mut show = |v: &mut Self, block: BlockId| {
            let parent = at
                .comp
                .and_then(|c| v.program.comps[c].blocks[block].parent);
            v.ensure(parent == at.block, || {
                format!(
                    "block {} is shown outside of the block it is nested in",
                    block.0
                )
            });
            shown.0[block.index()] += 1;
        };
        match view {
            View::Node(node) => {
                self.node(at, node);
                for child in &node.children {
                    self.view(at, child, shown);
                }
                if let Some(comp) = at.comp {
                    let program = self.program;
                    let kind = self.kind(&program.comps[comp], &node.children);
                    let fits = ViewKind::in_node(node.kind);
                    self.ensure(kind.is_none_or(|kind| kind == fits), || {
                        format!("a `{}` with children of another kind", node.kind.name())
                    });
                }
            }
            View::Comp(usage) => {
                self.comp_use(at, usage);
                self.use_codes(at, usage);
            }
            View::If {
                cond,
                then,
                or_else,
                ..
            } => {
                show(self, *then);
                if let Some(or_else) = or_else {
                    show(self, *or_else);
                    self.all_bound(at, *or_else, Vec::new());
                }
                // What the condition binds belongs to the branch.
                let inside = At {
                    block: Some(*then),
                    ..at
                };
                let bound = self.code(inside, cond, TypeTable::BOOL);
                self.all_bound(at, *then, bound);
            }
            View::Match { value, arms, .. } => {
                let ty = value.expr.ty;
                self.code(at, value, ty);
                for arm in arms {
                    show(self, arm.body);
                    let inside = At {
                        block: Some(arm.body),
                        ..at
                    };
                    let bound = self.view_pattern(inside, &arm.pattern, ty);
                    self.all_bound(at, arm.body, bound);
                    if let Some(guard) = &arm.guard {
                        self.code(inside, guard, TypeTable::BOOL);
                    }
                }
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                ..
            } => {
                show(self, *body);
                let ty = iter.expr.ty;
                self.code(at, iter, ty);
                let item = match (range, self.program.types.get(ty)) {
                    (Some(_), Ty::Tuple(ends))
                        if ends.len() == 2
                            && ends[0] == ends[1]
                            && matches!(self.program.types.get(ends[0]), Ty::Int(_)) =>
                    {
                        Some(ends[0])
                    }
                    (Some(_), Ty::Error) => Some(TypeTable::ERROR),
                    (Some(_), _) => None,
                    (None, _) => self.item_type(ty),
                };
                let inside = At {
                    block: Some(*body),
                    ..at
                };
                match item {
                    Some(item) => {
                        let bound = self.view_pattern(inside, pattern, item);
                        self.all_bound(at, *body, bound);
                    }
                    None => self.error("a `for` goes through something without items"),
                }
                if let Some(key) = key {
                    self.code(inside, key, key.expr.ty);
                }
            }
            View::Slot { value, .. } => {
                let kind = ViewKind::of(value.expr.ty).unwrap_or_default();
                self.code(at, value, kind.ty());
            }
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                show(self, *body);
                self.all_bound(at, *body, Vec::new());
                self.code(at, value, self.program.contexts[*context].ty);
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                show(self, *body);
                self.all_bound(at, *body, Vec::new());
                self.provided(at, *service, value);
            }
        }
    }

    /// Whoever shows a block must set each of its parameters.
    fn all_bound(&mut self, at: At, block: BlockId, mut bound: Vec<CellId>) {
        let Some(comp) = at.comp else { return };
        let mut params = self.program.comps[comp].blocks[block].params.clone();
        bound.sort_unstable();
        params.sort_unstable();
        self.ensure(bound == params, || {
            format!(
                "block {} has cells {params:?} but {bound:?} are set",
                block.0
            )
        });
    }

    fn node(&mut self, at: At, node: &'a Node) {
        let needs_comp = matches!(
            node.kind,
            NodeKind::Canvas | NodeKind::Custom | NodeKind::Platform
        );
        self.ensure(node.comp.is_some() == needs_comp, || {
            format!("a `{}` with or without a component", node.kind.name())
        });
        if let Some(usage) = &node.comp {
            let fits = matches!(
                (node.kind, &self.program.comps[usage.comp].kind),
                (NodeKind::Canvas, CompKind::Draw(_))
                    | (NodeKind::Custom, CompKind::Layout(_))
                    | (NodeKind::Platform, CompKind::Platform(_))
            );
            self.ensure(fits, || {
                format!("a `{}` of another kind of component", node.kind.name())
            });
            self.comp_use(at, usage);
            self.use_codes(at, usage);
        }
        self.attrs(at, &node.attrs);
        for rule in &node.rules {
            self.rule(at, rule);
        }
        self.handlers(at, None, &node.handlers);
        for gesture in &node.gestures {
            self.gesture(at, gesture);
            self.use_codes(at, gesture);
        }
    }

    fn gesture(&mut self, at: At, usage: &'a CompUse) {
        let kind = &self.program.comps[usage.comp].kind;
        self.ensure(matches!(kind, CompKind::Gesture { .. }), || {
            "something else than a gesture is attached with `use`".into()
        });
        self.comp_use(at, usage);
    }

    fn attrs(&mut self, at: At, attrs: &'a [Attr]) {
        self.once_each(attrs);
        for attr in attrs {
            self.view_code(at, &attr.value, Want::Attr(attr.prop));
        }
    }

    fn once_each(&mut self, attrs: &[Attr]) {
        if let Some(prop) = repeated(attrs.iter().map(|a| a.prop)) {
            self.error(format!("`{}` is given twice", prop.name()));
        }
    }

    fn rule(&mut self, at: At, rule: &'a Rule) {
        self.attrs(at, &rule.attrs);
        let mut codes = Vec::new();
        condition_codes(&rule.cond, &mut codes);
        for (code, want) in codes {
            self.view_code(at, code, want);
        }
    }

    /// Checks handlers for events of the scene, or of `comp`.
    fn handlers(&mut self, at: At, comp: Option<&CompUse>, handlers: &[Handler]) {
        // A view takes different things with different handlers for `drop`.
        let drop = HandlerEvent::Scene(EventId::Drop);
        let events = handlers.iter().map(|h| h.event);
        if let Some(event) = repeated(events.filter(|event| *event != drop)) {
            self.error(format!("{event:?} has two handlers"));
        }
        for handler in handlers {
            let Some(own) = at.comp else {
                self.error("a handler outside of a component");
                return;
            };
            let params = self.runs_in(handler.func, own, "handler");
            let f = &self.program.funcs[handler.func];
            if let Some((_, block)) = f.owner {
                self.ensure(
                    block == BlockId(0) || self.inside(own, at.block, block),
                    || format!("handler `{}` belongs to another block", f.name),
                );
            }
            match (handler.event, comp) {
                (HandlerEvent::Scene(event), None) => {
                    let is_asked = event == EventId::Drop && crate::carry::is_asked(&params, f.ret);
                    let given = &params[..params.len() - usize::from(is_asked)];
                    self.ensure(self.scene_params(event, given), || {
                        format!(
                            "handler `{}` doesn't take what `{}` gives",
                            f.name,
                            event.name()
                        )
                    });
                    let ret = f.ret == TypeTable::VOID
                        || f.ret == TypeTable::NEVER
                        || (event.is_answered() && f.ret == TypeTable::BOOL)
                        || is_asked;
                    self.ensure(ret, || format!("handler `{}` gives a value", f.name));
                }
                (HandlerEvent::Comp(i), Some(usage)) => {
                    let decl = &self.program.comps[usage.comp];
                    let Some(event) = decl.events.get(i as usize) else {
                        self.error(format!("`{}` has no event {i}", decl.path));
                        continue;
                    };
                    let env = Env::for_use(decl.generics.len(), &usage.type_args, at.generics)
                        .unwrap_or(Env::SAME);
                    let fits = params.len() == event.params.len()
                        && (event.params.iter().zip(&params))
                            .all(|((_, a), b)| matches(self.program, *a, env, *b));
                    self.ensure(fits, || {
                        format!(
                            "handler `{}` doesn't take what `{}` gives",
                            f.name, event.name
                        )
                    });
                }
                (event, _) => self.error(format!("{event:?} is handled in the wrong place")),
            }
        }
    }

    /// Whether these are the parameters of an event of the scene.
    fn scene_params(&self, event: EventId, params: &[TyId]) -> bool {
        let named = |want: &str| match params {
            [ty] => match self.program.types.get(*ty) {
                Ty::Struct(id, _) => self.program.structs[*id].name == want,
                Ty::Error => true,
                _ => false,
            },
            _ => false,
        };
        match event {
            EventId::Click | EventId::DoubleClick | EventId::LongPress | EventId::ContextMenu => {
                named("Pointer") || named("Hit")
            }
            EventId::PointerDown
            | EventId::PointerMove
            | EventId::PointerUp
            | EventId::PointerCancel => named("Pointer"),
            EventId::Hover => params == [TypeTable::BOOL],
            EventId::Drag => named("Drag") || named("Drag3D"),
            EventId::WheelZoom => params == [TypeTable::FLOAT],
            EventId::Wheel => named("Wheel"),
            EventId::Key | EventId::KeyUp | EventId::Shortcut | EventId::HasShortcut => {
                named("Key")
            }
            EventId::Resize => named("Size"),
            EventId::Measure => named("Seen"),
            EventId::Scroll => named("ScrollPosition"),
            EventId::Pull => named("Pull"),
            EventId::Change => params == [TypeTable::STR],
            EventId::SelectionChange => named("TextRange"),
            EventId::Paste => match params {
                [items] => matches!(self.program.types.get(*items), Ty::List(_)),
                _ => false,
            },
            EventId::Drop => {
                let types = &self.program.types;
                let is_list = |ty: TyId| matches!(types.get(ty), Ty::List(_));
                match params {
                    [_] => true,
                    [item, before] => {
                        !is_list(*item) && matches!(types.get(*before), Ty::Optional(_) | Ty::Error)
                    }
                    _ => false,
                }
            }
            EventId::Focus
            | EventId::Blur
            | EventId::Appear
            | EventId::Disappear
            | EventId::Submit
            | EventId::Dismiss
            | EventId::Increment
            | EventId::Decrement => params.is_empty(),
        }
    }

    /// Checks everything about a use except its codes.
    pub(super) fn comp_use(&mut self, at: At, usage: &'a CompUse) {
        let decl = &self.program.comps[usage.comp];
        self.ensure(
            self.stage != Stage::Mono || usage.type_args.is_empty(),
            || format!("`{}` still has type arguments", decl.path),
        );
        let given: Vec<CellId> = usage.props.iter().map(|(cell, _)| *cell).collect();
        if let Some(problem) = self.given_props(usage.comp, &given) {
            self.error(problem);
        }
        self.handlers(at, Some(usage), &usage.handlers);
        for (i, event) in decl.events.iter().enumerate() {
            let handled = |h: &Handler| h.event == HandlerEvent::Comp(i as u32);
            self.ensure(event.optional || usage.handlers.iter().any(handled), || {
                format!("`{}` needs a handler for `{}`", decl.path, event.name)
            });
        }
        self.once_each(&usage.outer);
        for rule in &usage.outer_rules {
            self.once_each(&rule.attrs);
        }
        self.handlers(at, None, &usage.outer_handlers);
        for gesture in &usage.outer_gestures {
            self.gesture(at, gesture);
        }
    }

    /// What is wrong with giving a component these properties and no others.
    pub(super) fn given_props(&self, comp: CompId, given: &[CellId]) -> Option<String> {
        let decl = &self.program.comps[comp];
        let name = |cell: CellId| decl.cells[cell].name;
        if let Some(cell) = given
            .iter()
            .find(|c| !decl.props.iter().any(|p| p.cell == **c))
        {
            return Some(format!("`{}` has no property `{}`", decl.path, name(*cell)));
        }
        if let Some(cell) = repeated(given.iter().copied()) {
            return Some(format!("property `{}` is given twice", name(cell)));
        }
        let missing = |p: &&crate::Prop| p.default.is_none() && !given.contains(&p.cell);
        let missing = decl.props.iter().find(missing)?;
        Some(format!(
            "`{}` needs property `{}`",
            decl.path,
            name(missing.cell)
        ))
    }

    fn use_codes(&mut self, at: At, usage: &'a CompUse) {
        let mut codes = Vec::new();
        self.codes_of_use(usage, &mut codes);
        for (code, want) in codes {
            self.view_code(at, code, want);
        }
    }

    /// Every code of a use, with what it has to be, in evaluation order.
    pub(super) fn codes_of_use(&self, usage: &'a CompUse, out: &mut Vec<(&'a Code, Want<'a>)>) {
        let cells = &self.program.comps[usage.comp].cells;
        for (cell, code) in &usage.props {
            out.push((
                code,
                Want::Prop(usage.comp, cells[*cell].ty, &usage.type_args),
            ));
        }
        let attrs = |attrs: &'a [Attr], out: &mut Vec<(&'a Code, Want<'a>)>| {
            out.extend(attrs.iter().map(|a| (&a.value, Want::Attr(a.prop))));
        };
        attrs(&usage.outer, out);
        for rule in &usage.outer_rules {
            condition_codes(&rule.cond, out);
            attrs(&rule.attrs, out);
        }
        for gesture in &usage.outer_gestures {
            self.codes_of_use(gesture, out);
        }
    }

    /// Whether a property can have a value of this type.
    pub(super) fn fits_prop(&self, prop: PropId, ty: TyId) -> bool {
        if prop == PropId::Carry {
            return true;
        }
        if prop != PropId::Theme {
            return self.encodes(prop.kind(), ty);
        }
        // The number of a theme, which the type `Theme` stands for.
        let types = &self.program.types;
        let ty = match types.get(ty) {
            Ty::Optional(inner) => *inner,
            _ => ty,
        };
        matches!(types.get(underlying(self.program, ty)), Ty::Opaque(id)
            if self.program.opaques[*id].name == "Theme")
    }

    /// Whether a value of this type can be sent to the scene as `kind`. An optional leaves the property unset when it is `none`.
    pub(super) fn encodes(&self, kind: ValueKind, ty: TyId) -> bool {
        let ty = match self.program.types.get(ty) {
            Ty::Optional(inner) => *inner,
            _ => ty,
        };
        let ty = underlying(self.program, ty);
        let is_struct = |name: &str| {
            matches!(self.program.types.get(ty), Ty::Struct(id, _)
                if self.program.structs[*id].name == name)
        };
        let is_enum = |name: &str| {
            matches!(self.program.types.get(ty), Ty::Enum(id, _)
                if self.program.enums[*id].name == name)
        };
        match kind {
            ValueKind::F32 => match self.program.types.get(ty) {
                Ty::Float | Ty::Float32 => true,
                Ty::Dim(dim) => *dim != Dim::Bytes,
                _ => false,
            },
            ValueKind::I32 => ty == TypeTable::INT,
            ValueKind::Bool => ty == TypeTable::BOOL,
            ValueKind::Enum => matches!(self.program.types.get(ty), Ty::Enum(id, _)
                if self.program.enums[*id].cases.iter().all(|c| c.payload.is_empty())),
            ValueKind::Color => ty == TypeTable::COLOR,
            ValueKind::Str => ty == TypeTable::STR,
            ValueKind::Image => matches!(self.program.types.get(ty), Ty::Opaque(_)),
            ValueKind::Extent => is_enum("Extent"),
            ValueKind::Paint => is_enum("Paint"),
            ValueKind::Motion => is_enum("Motion") || is_struct("Motions"),
            ValueKind::Loop => is_struct("Loop"),
            ValueKind::Tracks => is_enum("Tracks"),
            ValueKind::Font => is_struct("Font"),
            ValueKind::Shadow => is_struct("Shadow"),
            ValueKind::Transition => is_struct("Transition"),
            ValueKind::Icon => is_struct("IconData"),
            ValueKind::Numbers => of_numbers(self.program, ty),
        }
    }
}

fn condition_codes<'a>(cond: &'a StyleCond, out: &mut Vec<(&'a Code, Want<'a>)>) {
    match cond {
        StyleCond::Code(code) => out.push((code, Want::Condition)),
        StyleCond::Not(c) => condition_codes(c, out),
        StyleCond::All(cs) | StyleCond::Any(cs) => {
            cs.iter().for_each(|c| condition_codes(c, out));
        }
        _ => {}
    }
}
