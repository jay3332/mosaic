//! Makes the [`Plan`] of a component.

use std::collections::{BTreeMap, BTreeSet};

use mosaic_abi::{EventId, PropId};
use mosaic_base::{BitSet, Idx, IndexVec};
use mosaic_ir::style::{Layer, Styles};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Handler, HandlerEvent, Node,
    ServiceId, View, lets,
};

use super::facts::Facts;
use super::plan::*;
use super::reads;
use crate::analysis::can_stop;
use crate::code::Problem;
use crate::context::Cx;
use crate::names::{self, Names};

/// Makes the plan of a component.
pub(crate) fn plan<'p>(
    cx: &Cx<'p>,
    styles: &mut Styles,
    names: &mut Names,
    id: CompId,
    name: String,
    facts: &Facts,
) -> Plan<'p> {
    let program = cx.program;
    let comp = &program.comps[id];
    let mut fields = Names::default();
    for name in [
        "inst", "block", "shown", "shows", "on", "cx", "given", "dress", "dress_cx", "source",
        "calls", "asked", "has_size", "size", "heard", "is_old",
    ] {
        fields.reserve(name);
    }
    let mut builder = Builder {
        cx,
        styles,
        names,
        fields,
        id,
        comp,
        frames: Vec::new(),
        frame_of: comp.blocks.iter().map(|_| usize::MAX).collect(),
        sees_theme: facts.sees_theme,
        targets: &facts.targets,
        spots: Vec::new(),
        spot_of: comp.blocks.iter().map(|_| None).collect(),
        spot: None,
        pos: 1,
        frame: 0,
        problems: Vec::new(),
    };
    builder.frames.push(Frame {
        kind: FrameKind::Inst,
        up: 0,
        depth: 0,
        name: name.clone(),
        block: None,
        views: Vec::new(),
        yields: Yield::Many,
    });
    // The fields of cells come first, so that they keep the names of the program.
    let mut cells: IndexVec<CellId, CellPlan> = (comp.cells.iter())
        .map(|cell| CellPlan {
            frame: 0,
            field: match &cell.kind {
                CellKind::Context(_) | CellKind::Service(..) | CellKind::Environment(_) => {
                    String::new()
                }
                CellKind::SelfWidth => "size.width".into(),
                CellKind::SelfHeight => "size.height".into(),
                CellKind::SelfIs(what) => builder.field(&format!("is_{}", what.name())),
                _ => builder.field(cell.name.as_str()),
            },
            how: How::Stored,
            get: String::new(),
            set: String::new(),
        })
        .collect();
    let links = builder.links();
    let watches = (comp.watches.iter())
        .map(|w| builder.piece_name("watch", w.value.expr.span))
        .collect();
    let mut loads: Vec<LoadPlan> = Vec::new();
    for (cell, of) in comp.cells.iter_enumerated() {
        let CellKind::Async { call, text, .. } = &of.kind else {
            continue;
        };
        loads.push(LoadPlan {
            cell,
            last: (comp.cells.iter_enumerated())
                .find(|(_, c)| matches!(c.kind, CellKind::LastValue(of) if of == cell))
                .map(|(last, _)| last),
            name: builder.field(&format!("{}_load", names::plain(of.name.as_str()))),
            inputs: (text.as_ref()).map_or_else(Vec::new, |text| text.inputs.clone()),
            waits: call.needs_size,
            only_computes: text.as_ref().is_some_and(|text| text.only_computes),
        });
    }
    if !comp.blocks.is_empty() {
        let root = BlockId::new(0);
        let views = builder.block(root, 0);
        builder.frames[0].block = Some(root);
        builder.frames[0].views = views;
        builder.frames[0].yields = yield_of(cx, id, &mut Vec::new());
        if builder.frames[0].yields == Yield::Changing {
            let mut views = std::mem::take(&mut builder.frames[0].views);
            builder.stand_ins(&mut views);
            builder.frames[0].views = views;
        }
        builder.shown_blocks();
    }
    let uses_size = builder.uses_size();
    let sides = (
        builder.styles.uses_width(id),
        builder.styles.uses_height(id),
    );
    let Builder {
        names,
        frames,
        frame_of,
        problems,
        spots,
        spot_of,
        ..
    } = builder;
    let new = names.unique(format!("{name}_new"));
    for frame in &frames {
        for part in PARTS {
            names.reserve(&format!("{}_{part}", frame.name));
        }
    }
    let lazy = lazy_lets(cx, id, &frame_of);
    let mut given = 0;
    for (cell, of) in comp.cells.iter_enumerated() {
        cells[cell].frame = of.block.map_or(0, |b| frame_of[b]);
        cells[cell].how = match &of.kind {
            CellKind::Computed(_) => How::Computed,
            CellKind::Let(_) if comp.kept.contains(cell.index()) => How::Kept,
            CellKind::Let(_) if cells[cell].frame == 0 => How::Computed,
            CellKind::Let(_) if lazy.contains(cell.index()) => How::Fresh,
            CellKind::Let(_) => How::Let,
            CellKind::Prop
                if facts.omitted.contains(&(id, cell))
                    && reads::changing_default(program, id, cell).is_some() =>
            {
                given += 1;
                How::Given(1 << (given - 1))
            }
            CellKind::Context(context) => How::Context(*context),
            CellKind::Service(service, n) => How::Service(*service, *n),
            CellKind::Environment(name) => around(name.as_str()),
            _ => How::Stored,
        };
        let field = cells[cell].field.clone();
        if matches!(
            cells[cell].how,
            How::Computed | How::Given(_) | How::Let | How::Fresh
        ) {
            let start = &frames[cells[cell].frame].name;
            cells[cell].get = names.unique(format!("{start}_{field}"));
        }
        if matches!(of.kind, CellKind::Prop) {
            cells[cell].set = names.unique(format!("{name}_set_{field}"));
        }
    }
    let states = (comp.cells.iter_enumerated())
        .filter_map(|(cell, of)| match of.kind {
            CellKind::SelfIs(what) => Some((cell, what)),
            _ => None,
        })
        .collect();
    let mut plan = Plan {
        id,
        comp,
        name,
        new,
        frames,
        frame_of,
        cells,
        links,
        spots,
        spot_of,
        watches,
        loads,
        is_dressed: facts.dressed.contains(&id),
        seen: BTreeSet::new(),
        dirty: BTreeMap::new(),
        stale: BTreeMap::new(),
        from: BTreeMap::new(),
        tells: BTreeMap::new(),
        may_stop: 0,
        gives: BTreeMap::new(),
        gives_from: BTreeMap::new(),
        events: crate::types::layout::members(comp.events.iter().map(|e| e.name.as_str())),
        uses_size,
        sides,
        states,
        problems,
    };
    number(cx, &mut plan);
    plan
}

/// How the names of what belongs to a frame end. Cells can have such names too.
const PARTS: &[&str] = &[
    "arrange",
    "as_view",
    "at",
    "call",
    "calls",
    "change",
    "data",
    "dress",
    "drop",
    "drop_fn",
    "each",
    "events",
    "fetch",
    "fn",
    "free",
    "function",
    "get",
    "give",
    "given",
    "in",
    "kind",
    "layer",
    "leave",
    "list",
    "load",
    "made",
    "make",
    "mounted",
    "nodes",
    "of",
    "on",
    "open",
    "paint",
    "pixel",
    "props",
    "provided",
    "read",
    "remove",
    "resized",
    "rules",
    "run",
    "same",
    "seek",
    "seen",
    "set",
    "shader",
    "show",
    "spread",
    "start",
    "started",
    "states",
    "tell",
    "title",
    "told",
    "update",
    "use",
    "value",
    "value_change",
    "value_free",
    "value_kind",
    "value_show",
    "value_visit",
    "values",
    "view",
    "visit",
    "visit_fn",
    "visit_value",
    "waiting",
    "watch",
];

/// How many facts about what is around a view the library tells of: those of [`around`], and [`THEME`].
pub(super) const FACTS: usize = 13;

/// The number of the theme among them.
pub(super) const THEME: usize = 5;

/// Where a fact about the window is.
fn around(name: &str) -> How {
    match name {
        "window.width" => How::Around("window_width", 0),
        "window.height" => How::Around("window_height", 1),
        "dark" => How::Around("dark", 2),
        "reduced_motion" => How::Around("reduced_motion", 3),
        "can_hover" => How::Around("can_hover", 6),
        "fonts" => How::Around("fonts", 7),
        "storage_problem" => How::Around("storage_problem", 8),
        "window.visible" => How::Around("visible", 9),
        "window.active" => How::Around("active", 10),
        "typing" => How::Around("typing", 11),
        "window.full_screen" => How::Around("full_screen", 12),
        "locale" => How::Locale,
        _ => How::Around("right_to_left", 4),
    }
}

/// The `let`s in frames of items and of views that are values which are only computed when a view asks. Those of the instance's own frame always are, unless
/// a function reads them.
fn lazy_lets(cx: &Cx, id: CompId, frame_of: &IndexVec<BlockId, usize>) -> BitSet {
    let comp = &cx.program.comps[id];
    let mut blocks: Vec<BlockId> = (comp.blocks.indices())
        .filter(|block| frame_of[*block] != 0 && !comp.blocks[*block].lets.is_empty())
        .collect();
    // Those around come first.
    blocks.sort_by_key(|block| {
        std::iter::successors(Some(*block), |b| comp.blocks[*b].parent).count()
    });
    let mut lazy = BitSet::new();
    for block in blocks {
        let is_lazy = |cell: CellId| {
            let of = comp.cells[cell].block;
            let is_own = of.is_some_and(|block| frame_of[block] == 0);
            lazy.contains(cell.index()) || is_own && !comp.kept.contains(cell.index())
        };
        let found = lets::lazy(cx.program, id, block, &|e| cx.proofs.is_safe(e), &is_lazy);
        lazy.union_with(&found);
    }
    lazy
}

/// Most bits that a component uses for what changes. The next one is [`NOTED`](super::inst::NOTED), and all 32 together mean that a frame is new.
pub(super) const BITS: u32 = 30;

/// Gives numbers to what changes.
fn number(cx: &Cx, plan: &mut Plan) {
    let (program, id) = (cx.program, plan.id);
    let bit = |n: usize| 1u32 << n.min(BITS as usize - 1);
    // The cells of a service have the numbers of its interface, for those who follow it.
    let interface = plan.comp.implements.as_ref().map_or(&[][..], |i| &i.cells);
    let mut next = 0;
    if plan.comp.implements.is_some() {
        let any = bit(interface.len());
        for (cell, _) in plan.comp.cells.iter_enumerated() {
            let own = (interface.iter().position(|c| *c == cell)).map_or(0, bit);
            match plan.cells[cell].how {
                How::Stored => _ = plan.dirty.insert(Source::Cell(cell), own | any),
                How::Computed if own != 0 => {
                    plan.stale.insert(cell, own);
                    plan.tells.insert(cell, own);
                    if let CellKind::Computed(code) = &plan.comp.cells[cell].kind
                        && can_stop(cx, id, &code.expr)
                    {
                        plan.may_stop |= own;
                    }
                }
                _ => {}
            }
        }
        next = interface.len() + 1;
    }
    // Computed cells that are remembered. Few components have more of them than there are bits.
    let mut provided = Vec::new();
    super::codes::each_provided(&plan.frames[0].views, &mut |pos, code| {
        provided.push((pos, reads::of(program, id, &code.expr)));
    });
    for (pos, reads) in provided {
        // Whoever asks for it could do so before the views have set the `let`.
        if reads.cells.intersects(&plan.comp.kept) {
            continue;
        }
        plan.gives.insert(pos, bit(next));
        plan.gives_from.insert(pos, plan.sources(&reads));
        next += 1;
    }
    for (cell, _) in plan.comp.cells.iter_enumerated() {
        if !matches!(plan.cells[cell].how, How::Computed | How::Given(_))
            || plan.stale.contains_key(&cell)
        {
            continue;
        }
        // An `async computed` compares its inputs, so somebody has to own them.
        let is_input = plan.loads.iter().any(|load| load.inputs.contains(&cell));
        if next >= BITS as usize && plan.cells[cell].how == How::Computed && !is_input {
            plan.cells[cell].how = How::Fresh;
            continue;
        }
        plan.stale.insert(cell, bit(next));
        next += 1;
    }
    plan.from = (plan.stale.keys())
        .map(|cell| {
            let reads = reads::of_cell(program, id, *cell);
            let mut from = plan.sources(&reads);
            if !matches!(plan.cells[*cell].how, How::Given(_)) {
                from.remove(&Source::Cell(*cell));
            }
            (*cell, from)
        })
        .collect();
    for watch in &plan.comp.watches {
        plan.seen
            .extend(plan.sources(&reads::of(program, id, &watch.value.expr)));
    }
    if let Some(title) = plan.title() {
        plan.seen
            .extend(plan.sources(&reads::of(program, id, &title.expr)));
    }
    for load in plan.loads.clone() {
        for cell in load.inputs {
            plan.seen
                .extend(plan.sources(&reads::of_cell(program, id, cell)));
        }
    }
    if plan.comp.implements.is_some() {
        return;
    }
    // What views look at. When there are too many, those that are looked at least often share a bit. Values that are provided have bits of their own,
    // which must not mean anything else.
    let mut counts: BTreeMap<Source, usize> = BTreeMap::new();
    super::codes::each_shown(cx, plan, &mut |reads| {
        for source in plan.sources(reads) {
            *counts.entry(source).or_default() += 1;
        }
    });
    let start = plan.gives.len();
    let room = BITS as usize - start.min(16);
    let mut order: Vec<(Source, usize)> = counts.into_iter().collect();
    if order.len() > room {
        order.sort_by_key(|(source, count)| (std::cmp::Reverse(*count), *source));
        let shared = order.split_off(room - 1);
        order.sort();
        order.extend(shared);
    }
    for (i, (source, _)) in order.into_iter().enumerate() {
        plan.dirty.insert(source, bit(start + i));
    }
}

struct Builder<'a, 'c, 'p> {
    cx: &'c Cx<'p>,
    styles: &'a mut Styles,
    names: &'a mut Names,
    fields: Names,
    id: CompId,
    comp: &'p Component,
    frames: Vec<Frame<'p>>,
    frame_of: IndexVec<BlockId, usize>,
    /// Code of the program looks at themes.
    sees_theme: bool,
    targets: &'a BTreeSet<(i32, i32)>,
    spots: Vec<Spot>,
    spot_of: IndexVec<BlockId, Option<usize>>,
    /// The spot around the views that are looked at.
    spot: Option<usize>,
    /// The next position in the frame.
    pos: u32,
    frame: usize,
    problems: Vec<Problem>,
}

impl<'p> Builder<'_, '_, 'p> {
    /// A field with this name, or one like it.
    fn field(&mut self, name: &str) -> String {
        self.fields.unique(names::member(name))
    }

    /// A field for something in the source: `text_77`.
    fn piece_name(&mut self, kind: &str, span: mosaic_base::Span) -> String {
        let line = self.cx.line(span).map_or(0, |(_, line)| line);
        self.field(&format!("{kind}_{line}"))
    }

    /// A new global name that starts with that of the component.
    fn global(&mut self, name: &str) -> String {
        let name = format!("{}_{name}", self.frames[0].name);
        self.names.unique(name)
    }

    /// Everything that the instance follows.
    fn links(&mut self) -> Vec<(LinkTo, String)> {
        let program = self.cx.program;
        let mut found = BTreeSet::new();
        for cell in &self.comp.cells {
            match &cell.kind {
                CellKind::Context(context) => _ = found.insert(LinkTo::Context(*context)),
                CellKind::Service(service, _) => _ = found.insert(LinkTo::Service(*service)),
                CellKind::Environment(name) if *name == "locale" => {}
                CellKind::Environment(_) | CellKind::SelfWidth | CellKind::SelfHeight => {
                    found.insert(LinkTo::Around);
                }
                _ => {}
            }
        }
        if self.uses_size() {
            found.insert(LinkTo::Around);
        }
        let uses = super::codes::uses_of(self.cx, self.id);
        found.extend(uses.services.into_iter().map(LinkTo::Service));
        // Others are made with it too if somebody can notice that, or if it can ask for one after that has gone with it.
        let services = &self.cx.services;
        let is_needed = |service: ServiceId| {
            services.looks_around() && services.is_in_views(service)
                || super::codes::is_noticed(self.cx, service, &mut Vec::new())
        };
        found.extend(
            (self.comp.consumes.iter())
                .filter(|service| is_needed(**service))
                .map(|service| LinkTo::Service(*service)),
        );
        if uses.theme {
            found.insert(LinkTo::Around);
        }
        found
            .into_iter()
            .map(|to| {
                let name = match to {
                    LinkTo::Around => "around".to_owned(),
                    LinkTo::Context(id) => program.contexts[id].name.as_str().to_owned(),
                    LinkTo::Service(id) => program.services[id].name.as_str().to_owned(),
                };
                let mut name = self.field(name.rsplit('.').next().unwrap_or(""));
                // Its link has the same name with something before it.
                while self.fields.unique(format!("link_{name}")) != format!("link_{name}") {
                    name = self.field(&name);
                }
                (to, name)
            })
            .collect()
    }

    fn uses_size(&self) -> bool {
        self.styles.uses_size(self.id)
    }

    /// Puts a box in the place of each root view that waits for the size.
    fn stand_ins(&mut self, views: &mut [Piece<'p>]) {
        for piece in views {
            match piece {
                Piece::Choice(choice) => {
                    if choice.waits {
                        choice.stand_in = Some(self.piece_name("waiting", choice.line));
                    }
                    for branch in &mut choice.branches {
                        self.stand_ins(&mut branch.views);
                    }
                }
                Piece::Provide(provide) => self.stand_ins(&mut provide.views),
                _ => {}
            }
        }
    }

    /// Takes a position, and a second one if the nodes there can change.
    fn position(&mut self, changes: bool) -> u32 {
        let pos = self.pos;
        self.pos += 1 + u32::from(changes);
        pos
    }

    /// The views of a block that belongs to a frame.
    fn block(&mut self, block: BlockId, frame: usize) -> Vec<Piece<'p>> {
        self.frame_of[block] = frame;
        self.spot_of[block] = self.spot;
        let comp = self.comp;
        self.list(&comp.blocks[block].views)
    }

    fn list(&mut self, views: &'p [View]) -> Vec<Piece<'p>> {
        views.iter().map(|view| self.view(view)).collect()
    }

    fn view(&mut self, view: &'p View) -> Piece<'p> {
        let (cx, id) = (self.cx, self.id);
        match view {
            View::Node(node) => {
                let does_wait = (node.comp.as_ref()).is_some_and(|c| waits_any(cx, id, &c.props));
                if does_wait {
                    return self.after_size(node.span, |b| Piece::Node(b.node(node)));
                }
                Piece::Node(self.node(node))
            }
            View::Comp(usage) => {
                if waits_any(cx, id, &usage.props) {
                    return self.after_size(usage.span, |b| Piece::Comp(b.usage(usage, true)));
                }
                Piece::Comp(self.usage(usage, true))
            }
            View::If {
                cond,
                then,
                or_else,
                span,
            } => {
                let (name, pos) = (self.piece_name("if", *span), self.position(true));
                let blocks: Vec<BlockId> = [Some(*then), *or_else].into_iter().flatten().collect();
                self.choice(name, pos, On::If(cond), &blocks, waits(cx, id, cond), *span)
            }
            View::Match { value, arms, span } => {
                let (name, pos) = (self.piece_name("match", *span), self.position(true));
                let blocks: Vec<BlockId> = arms.iter().map(|a| a.body).collect();
                let waits = waits(cx, id, value)
                    || arms
                        .iter()
                        .filter_map(|a| a.guard.as_ref())
                        .any(|g| waits(cx, id, g));
                self.choice(name, pos, On::Match(value, arms), &blocks, waits, *span)
            }
            View::For {
                iter,
                range,
                pattern,
                key,
                body,
                span,
            } => {
                let name = self.piece_name("for", *span);
                let pos = self.position(true);
                let frame = self.new_frame(FrameKind::Item, *body, *span);
                Piece::For(ForPiece {
                    name,
                    pos,
                    iter,
                    range: *range,
                    pattern,
                    key: key.as_ref(),
                    frame,
                    lazy: false,
                    places: super::carry::places(cx.program, self.targets, id, *body),
                    waits: waits(cx, id, iter) || key.as_ref().is_some_and(|k| waits(cx, id, k)),
                    line: *span,
                })
            }
            View::Slot { value, span } => Piece::Slot(SlotPiece {
                name: self.piece_name("slot", *span),
                pos: self.position(true),
                value,
                waits: waits(cx, id, value),
            }),
            View::ProvideContext {
                context,
                value,
                body,
            } => {
                let name = cx.program.contexts[*context].name.as_str();
                self.provide(
                    name,
                    Provides::Context(*context, value),
                    *body,
                    waits(cx, id, value),
                    value.expr.span,
                )
            }
            View::ProvideService {
                service,
                value,
                body,
            } => {
                let name = cx.program.services[*service].name.as_str();
                let span = cx.program.comps[value.comp].span;
                self.provide(
                    name,
                    Provides::Service(*service, value),
                    *body,
                    waits_any(cx, id, &value.props),
                    span,
                )
            }
        }
    }

    /// Something that is only made when the size is known, because it depends on it.
    fn after_size(
        &mut self,
        span: mosaic_base::Span,
        make: impl FnOnce(&mut Self) -> Piece<'p>,
    ) -> Piece<'p> {
        let (name, pos) = (self.piece_name("sized", span), self.position(true));
        let views = vec![make(self)];
        Piece::Choice(ChoicePiece {
            name,
            pos,
            on: On::Size,
            branches: vec![Branch { block: None, views }],
            waits: true,
            stand_in: None,
            line: span,
        })
    }

    fn provide(
        &mut self,
        name: &str,
        what: Provides<'p>,
        body: BlockId,
        waits: bool,
        span: mosaic_base::Span,
    ) -> Piece<'p> {
        if waits {
            return self.after_size(span, |b| b.provide(name, what, body, false, span));
        }
        let name = name.rsplit('.').next().unwrap_or("").to_owned();
        let name = self.field(&name);
        let pos = self.position(false);
        let views = self.block(body, self.frame);
        Piece::Provide(ProvidePiece {
            name,
            pos,
            end: self.pos,
            what,
            block: body,
            views,
        })
    }

    fn choice(
        &mut self,
        name: String,
        pos: u32,
        on: On<'p>,
        blocks: &[BlockId],
        waits: bool,
        line: mosaic_base::Span,
    ) -> Piece<'p> {
        let branches = blocks
            .iter()
            .map(|block| Branch {
                block: Some(*block),
                views: self.block(*block, self.frame),
            })
            .collect();
        Piece::Choice(ChoicePiece {
            name,
            pos,
            on,
            branches,
            waits,
            stand_in: None,
            line,
        })
    }

    /// The use of a component. `has_nodes` is false for gestures and what is behind a node.
    fn usage(&mut self, usage: &'p CompUse, has_nodes: bool) -> UsePiece<'p> {
        let of = &self.cx.program.comps[usage.comp];
        let kind = names::plain(of.name.as_str()).to_lowercase();
        let name = self.piece_name(&kind, usage.span);
        let is_one = yield_of(self.cx, usage.comp, &mut Vec::new()) == Yield::One;
        let program = self.cx.program;
        let theme = attr_of(&usage.outer, PropId::Theme);
        let carry = attr_of(&usage.outer, PropId::Carry);
        let around = self.spot;
        self.enter_spot(theme, &kind, usage.span);
        let pos = self.position(has_nodes && !is_one);
        let outer = match self.styles.outer(program, usage) {
            Ok(Some(made)) => {
                let base = self.piece_name(&format!("{kind}_outer"), usage.span);
                Some(self.layer(
                    &base,
                    made,
                    &usage.outer_handlers,
                    &usage.outer_gestures,
                    theme,
                    carry,
                ))
            }
            Ok(None) => None,
            Err(e) => {
                self.problems.push(Problem {
                    span: e.span,
                    text: e.to_string(),
                });
                None
            }
        };
        self.leave_spot(around);
        UsePiece {
            name,
            pos,
            usage,
            outer,
        }
    }

    fn layer(
        &mut self,
        name: &str,
        made: Layer<'p>,
        handlers: &'p [Handler],
        gestures: &'p [CompUse],
        theme: Option<&'p Code>,
        carry: Option<&'p Code>,
    ) -> LayerPiece<'p> {
        let program = self.cx.program;
        let sees = |event: EventId| {
            handlers
                .iter()
                .any(|h| h.event == HandlerEvent::Scene(event))
        };
        let wait = (sees(EventId::Appear) || sees(EventId::Disappear))
            .then(|| self.field(&format!("{name}_seen")));
        LayerPiece {
            name: self.global(name),
            made,
            handlers,
            gestures: gestures.iter().map(|g| self.usage(g, false)).collect(),
            theme,
            carry: carry.map(|value| Carry {
                value,
                what: program.carried(value.expr.ty),
                is_optional: program.types.without_optional(value.expr.ty) != value.expr.ty,
            }),
            wait,
            spot: self.spot.filter(|_| theme.is_some() && self.sees_theme),
        }
    }

    /// From here on, everything is in a view with this theme.
    fn enter_spot(&mut self, theme: Option<&Code>, kind: &str, span: mosaic_base::Span) {
        if theme.is_none() || !self.sees_theme {
            return;
        }
        let mut field = self.piece_name(&format!("{kind}_around"), span);
        while self.fields.unique(format!("link_{field}")) != format!("link_{field}") {
            field = self.field(&field);
        }
        self.spots.push(Spot {
            field,
            frame: self.frame,
            pos: self.pos,
            end: self.pos,
        });
        self.spot = Some(self.spots.len() - 1);
    }

    /// Ends the spot that was entered since `around`.
    fn leave_spot(&mut self, around: Option<usize>) {
        if self.spot != around
            && let Some(spot) = self.spot
        {
            self.spots[spot].end = self.pos;
        }
        self.spot = around;
    }

    fn node(&mut self, node: &'p Node) -> NodePiece<'p> {
        let kind = names::plain(node.kind.name()).to_lowercase();
        let name = self.piece_name(&kind, node.span);
        let program = self.cx.program;
        let theme = attr_of(&node.attrs, PropId::Theme);
        let carry = attr_of(&node.attrs, PropId::Carry);
        let around = self.spot;
        self.enter_spot(theme, &kind, node.span);
        let pos = if node.handlers.iter().any(|h| {
            matches!(
                h.event,
                HandlerEvent::Scene(EventId::Appear | EventId::Disappear)
            )
        }) {
            self.position(false)
        } else {
            0
        };
        let inner = node.comp.as_ref().map(|usage| self.usage(usage, false));
        let made = match self.styles.node(program, node) {
            Ok(made) => made,
            Err(e) => {
                self.problems.push(Problem {
                    span: e.span,
                    text: e.to_string(),
                });
                Layer {
                    style: mosaic_ir::style::StyleId::new(0),
                    slots: Vec::new(),
                    events: Default::default(),
                }
            }
        };
        let layer = self.layer(&name, made, &node.handlers, &node.gestures, theme, carry);
        let mut children = self.list(&node.children);
        self.leave_spot(around);
        let is_lazy = node.kind == mosaic_abi::NodeKind::Column
            && node
                .attrs
                .iter()
                .any(|a| a.prop == PropId::Lazy && is_true(&a.value.expr));
        if let ([Piece::For(piece)], true) = (children.as_mut_slice(), is_lazy) {
            let body = self.frames[piece.frame].views.as_slice();
            // The scene counts one view for each item. Without a word from here it lays out all views that are there.
            piece.lazy = matches!(body, [Piece::Node(_) | Piece::Comp(_)])
                && self.frames[piece.frame].yields == Yield::One;
        }
        NodePiece {
            name,
            node,
            layer,
            inner,
            children,
            pos,
        }
    }

    /// A frame of its own for a block.
    fn new_frame(&mut self, kind: FrameKind, block: BlockId, span: mosaic_base::Span) -> usize {
        let line = self.cx.line(span).map_or(0, |(_, line)| line);
        let up = self.frame;
        let frame = self.frames.len();
        let name = self.global(&line.to_string());
        self.frames.push(Frame {
            kind,
            up,
            depth: self.frames[up].depth + 1,
            name,
            block: Some(block),
            views: Vec::new(),
            yields: yield_of_block(self.cx, self.id, block, &mut vec![self.id]),
        });
        let pos = std::mem::replace(&mut self.pos, 1);
        self.frame = frame;
        self.frames[frame].views = self.block(block, frame);
        self.frame = up;
        self.pos = pos;
        frame
    }

    /// Blocks that no view has are values that code gives away.
    fn shown_blocks(&mut self) {
        let comp = self.comp;
        loop {
            let mut found = false;
            for (block, of) in comp.blocks.iter_enumerated() {
                let up = of.parent.map_or(0, |p| self.frame_of[p]);
                if self.frame_of[block] != usize::MAX || up == usize::MAX {
                    continue;
                }
                found = true;
                self.frame = up;
                let span = first_span(comp, block).unwrap_or(comp.span);
                self.new_frame(FrameKind::Shown, block, span);
            }
            if !found {
                break;
            }
        }
        // Blocks that nothing can show any more.
        for frame in &mut self.frame_of.raw {
            if *frame == usize::MAX {
                *frame = 0;
            }
        }
    }
}

/// Where the first view of a block is.
fn first_span(comp: &Component, block: BlockId) -> Option<mosaic_base::Span> {
    Some(match comp.blocks[block].views.first()? {
        View::Node(node) => node.span,
        View::Comp(usage) => usage.span,
        View::If { span, .. }
        | View::Match { span, .. }
        | View::For { span, .. }
        | View::Slot { span, .. } => *span,
        View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
            return first_span(comp, *body);
        }
    })
}

/// The value of a property that isn't part of the style.
fn attr_of(attrs: &[mosaic_ir::Attr], prop: PropId) -> Option<&Code> {
    let attr = attrs.iter().find(|a| a.prop == prop);
    attr.map(|a| &a.value)
}

fn is_true(e: &mosaic_ir::Expr) -> bool {
    match &e.kind {
        mosaic_ir::ExprKind::Const(mosaic_ir::Const::Bool(on)) => *on,
        mosaic_ir::ExprKind::Some(of) => is_true(of),
        _ => false,
    }
}
