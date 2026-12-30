//! Components, prepared for making and updating instances: what each piece of their code reads, and compiled code.

mod reads;
mod views;

use std::cell::OnceCell;
use std::rc::Rc;

use mosaic_abi::EventId;
use mosaic_base::{BitSet, Idx, IndexVec, Symbol};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompKind, ContextId, Expr, FuncId, HandlerEvent,
    Local, LocalId, PageFact, Program, ServiceId, Sides,
};

use crate::cells::CellPlace;
use crate::code::{Chunk, Op, Text};
use crate::compile::{self, Home, Source};
use crate::{Trap, Value};

use reads::Reads;
pub(crate) use views::*;

/// Everything about a component, prepared when its first instance is made.
pub(crate) struct CompPlan {
    pub comp: CompId,
    /// The service that it is an implementation of.
    pub implements: Option<ServiceId>,
    /// The code of `computed`, `let` and defaults, by cell.
    pub lazy: IndexVec<CellId, Option<Rc<Lazy>>>,
    /// First values in the order of the declarations, and which cell gets them.
    pub states: Vec<(u16, Quick)>,
    /// Where properties without an argument get their value from.
    pub defaults: Vec<(CellId, Default)>,
    pub loads: Vec<LoadPlan>,
    pub watches: Vec<WatchPlan>,
    pub mounts: Vec<FuncId>,
    /// The title that it gives the page it is shown on.
    pub title: Option<Piece>,
    pub blocks: IndexVec<BlockId, BlockPlan>,
    /// The services that it uses, in the order in which it finds them.
    pub services: Vec<ServiceId>,
    pub contexts: Vec<ContextId>,
    /// What reads each cell.
    pub readers: IndexVec<CellId, Readers>,
    /// The cells of an instance and of its blocks, by place.
    pub cells: IndexVec<BlockId, Vec<CellId>>,
    /// The cells whose values can have functions or views in them, so that they are never identical to anything.
    pub opaque: BitSet,
    /// What depends on each service: on its cells or its functions.
    pub service_readers: Vec<(ServiceId, Readers)>,
    pub context_readers: Vec<(ContextId, Readers)>,
    /// What depends on the tokens.
    pub theme_readers: Readers,
    pub size_readers: Readers,
    /// What depends on `self.hovered` and its like.
    pub state_readers: Readers,
    /// What depends on facts about the window and the system.
    pub environment_readers: Readers,
    /// It has cells that are such facts. Who uses a service with some hears of them too.
    pub has_facts: bool,
    /// The sides that it hears of when the size of its root changes. If there is one, the scene has to watch it.
    pub uses_size: Sides,
    /// It hears when the pointer, a press or the focus comes to its root or leaves it.
    pub uses_state: bool,
    pub gesture: Option<GesturePlan>,
    /// The function that draws or places, and what it reads.
    pub look: Option<(FuncId, Box<[Dep]>)>,
    /// What the `pixel` of a drawing reads itself.
    pub pixel_cells: Vec<CellId>,
    /// What its place in the tree has as long as its root view waits for its size.
    pub stand_in: OnceCell<mosaic_scene::StyleDef>,
}

/// Where a default comes from.
pub(crate) enum Default {
    /// Always this.
    Value(Value),
    /// Its code runs when it is read. See [`CompPlan::lazy`].
    Lazy,
}

/// What has to be looked at when something changes.
#[derive(Clone, Default, Debug)]
pub(crate) struct Readers {
    /// Blocks whose own views read it.
    pub blocks: BitSet,
    /// These, and all blocks around them.
    pub through: BitSet,
    pub watches: bool,
    pub loads: bool,
}

/// Code whose value is kept until something it read has changed.
pub(crate) struct Lazy {
    pub piece: Piece,
}

/// Pure code that runs again when something it read has changed.
pub(crate) struct Piece {
    pub code: Quick,
    pub deps: Box<[Dep]>,
    /// Needs the size of the instance.
    pub waits: bool,
}

/// Compiled code, with shorter ways for what is simple.
pub(crate) enum Quick {
    Value(Value),
    /// A cell that is simply there.
    Cell {
        hops: u8,
        index: u16,
    },
    /// One of the values that a function gave with a component: see [`crate::views::Made`].
    Given(u16),
    /// The text of a number in a cell that is simply there, and code that does the same.
    Text {
        hops: u8,
        index: u16,
        how: Text,
        chunk: Rc<Chunk>,
    },
    Chunk(Rc<Chunk>),
}

impl Quick {
    /// Writing a number is done without the loop, which has more to do before and after it than for it. That is only for code that calls nothing,
    /// because calls are counted.
    fn from_chunk(chunk: Rc<Chunk>) -> Self {
        match chunk.ops[..] {
            [
                Op::CellN { d, hops, i },
                Op::ToText { d: text, s, how },
                Op::RetV { s: result },
            ] if d == s && text == result => Self::Text {
                hops,
                index: i,
                how,
                chunk,
            },
            _ => Self::Chunk(chunk),
        }
    }
}

/// Something that code reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Dep {
    /// A cell that is simply there.
    Cell {
        hops: u8,
        index: u16,
    },
    /// Any other cell of the component.
    Lazy(CellId),
    /// A function of a service, which can read all of its cells.
    Service(ServiceId),
    Theme,
    /// The size of the instance.
    Size,
    /// What `self.hovered` and its like say.
    State,
}

pub(crate) struct LoadPlan {
    /// The cells for the `Load` and for the last value.
    pub cell: u16,
    pub last: Option<u16>,
    pub call: Quick,
    /// The arguments of the call without the call, if they could stop the program.
    pub args: Option<Quick>,
    /// The call gives a `Result`.
    pub fallible: bool,
    pub inputs: Vec<CellId>,
    /// A run may go on for a while though its inputs have changed.
    pub only_computes: bool,
    pub waits: bool,
    pub id: CellId,
    pub span: mosaic_base::Span,
}

pub(crate) struct WatchPlan {
    pub value: Piece,
    /// There can be functions or views in it.
    pub is_opaque: bool,
    pub func: FuncId,
    /// Where the value is written, or the block if the value came from somewhere else.
    pub span: mosaic_base::Span,
}

pub(crate) struct GesturePlan {
    pub phase: u16,
    /// The handlers of each phase.
    pub phases: Vec<Vec<(EventId, FuncId)>>,
}

/// Makes plans.
#[derive(Clone, Copy)]
pub(crate) struct Planner<'p> {
    pub source: Source<'p>,
    pub comp: CompId,
}

impl CompPlan {
    pub(crate) fn new(source: Source<'_>, comp: CompId) -> Result<Self, Trap> {
        let planner = Planner { source, comp };
        let program = source.program;
        let decl = &program.comps[comp];
        let place = |cell: CellId| source.facts.places[comp][cell];
        let index = |cell: CellId| place(cell).index;
        let root = BlockId(0);

        let mut lazy = IndexVec::new();
        for (id, cell) in decl.cells.iter_enumerated() {
            let block = place(id).block.unwrap_or(root);
            let code = match &cell.kind {
                // Its block runs it: see [`views::BlockPlan::kept`].
                CellKind::Let(_) if decl.kept.contains(id.index()) => None,
                CellKind::Computed(code) | CellKind::Let(code) => Some(code),
                CellKind::Prop => source.facts.changing_default(program, comp, id),
                _ => None,
            };
            lazy.push(code.map(|code| {
                Rc::new(Lazy {
                    piece: planner.piece(code, block),
                })
            }));
        }
        let mut defaults = Vec::new();
        for prop in &decl.props {
            if let Some(code) = &prop.default {
                let default = match &lazy[prop.cell] {
                    Some(_) => Default::Lazy,
                    None => Default::Value(
                        compile::constant::value(program, &code.expr).unwrap_or_default(),
                    ),
                };
                defaults.push((prop.cell, default));
            }
        }

        let (mut states, mut loads) = (Vec::new(), Vec::new());
        let mut contexts = Vec::new();
        for (id, cell) in decl.cells.iter_enumerated() {
            match &cell.kind {
                CellKind::State(code) => states.push((index(id), planner.quick(code, root))),
                CellKind::Async {
                    call,
                    fallible,
                    text,
                } => {
                    let last = decl
                        .cells
                        .iter_enumerated()
                        .find(|(_, c)| matches!(c.kind, CellKind::LastValue(of) if of == id));
                    let text = text.as_deref().cloned().unwrap_or_default();
                    loads.push(LoadPlan {
                        cell: index(id),
                        last: last.map(|(id, _)| index(id)),
                        call: Quick::Chunk(Rc::new(compile::awaited(
                            source,
                            planner.home(root),
                            &call.locals,
                            &call.expr,
                        ))),
                        args: compile::arguments(
                            source,
                            planner.home(root),
                            &call.locals,
                            &call.expr,
                            &text.inputs,
                        )
                        .map(|chunk| Quick::Chunk(Rc::new(chunk))),
                        fallible: *fallible,
                        inputs: text.inputs,
                        only_computes: text.only_computes,
                        waits: call.needs_size,
                        id,
                        span: call.expr.span,
                    });
                }
                CellKind::Context(context) if !contexts.contains(context) => {
                    contexts.push(*context)
                }
                _ => {}
            }
        }
        let watches: Vec<WatchPlan> = decl
            .watches
            .iter()
            .map(|watch| WatchPlan {
                value: planner.piece(&watch.value, root),
                is_opaque: planner.source.facts.opaque[watch.value.expr.ty],
                func: watch.func,
                span: {
                    let (value, block) = (watch.value.expr.span, program.funcs[watch.func].span);
                    let is_before = value.file == block.file && value.end <= block.start;
                    if is_before { value } else { block }
                },
            })
            .collect();

        let mut services = decl.consumes.clone();
        for cell in &decl.cells {
            if let CellKind::Service(service, _) = cell.kind {
                services.push(service);
            }
        }
        for (_, func) in &decl.funcs {
            services.extend(&program.funcs[*func].needs);
        }
        for func in decl
            .mounts
            .iter()
            .chain(decl.watches.iter().map(|w| &w.func))
        {
            services.extend(&program.funcs[*func].needs);
        }
        let mut seen = Vec::new();
        services.retain(|s| {
            !seen.contains(s) && {
                seen.push(*s);
                true
            }
        });

        let mut plan = Self {
            comp,
            implements: decl.implements.as_ref().map(|i| i.service),
            lazy,
            states,
            defaults,
            mounts: decl.mounts.clone(),
            title: (decl.page.iter())
                .find(|(fact, _)| *fact == PageFact::Title)
                .map(|(_, code)| planner.piece(code, root)),
            blocks: IndexVec::new(),
            services,
            contexts,
            readers: decl.cells.iter().map(|_| Readers::default()).collect(),
            cells: decl.blocks.iter().map(|_| Vec::new()).collect(),
            opaque: decl
                .cells
                .iter_enumerated()
                .filter(|(_, cell)| source.facts.opaque[cell.ty])
                .map(|(id, _)| id.index())
                .collect(),
            service_readers: Vec::new(),
            context_readers: Vec::new(),
            theme_readers: Readers::default(),
            size_readers: Readers::default(),
            state_readers: Readers::default(),
            environment_readers: Readers::default(),
            has_facts: (decl.cells.iter())
                .any(|cell| matches!(cell.kind, CellKind::Environment(_))),
            uses_size: decl.uses_size.unwrap_or_default(),
            uses_state: (decl.cells.iter()).any(|cell| matches!(cell.kind, CellKind::SelfIs(_))),
            gesture: match &decl.kind {
                CompKind::Gesture { phase, phases } => Some(GesturePlan {
                    phase: index(*phase),
                    phases: phases
                        .iter()
                        .map(|handlers| {
                            let scene = |h: &mosaic_ir::Handler| match h.event {
                                HandlerEvent::Scene(event) => Some((event, h.func)),
                                HandlerEvent::Comp(_) => None,
                            };
                            handlers.iter().filter_map(scene).collect()
                        })
                        .collect(),
                }),
                _ => None,
            },
            look: None,
            pixel_cells: Vec::new(),
            stand_in: OnceCell::new(),
            loads,
            watches,
        };
        if plan.cells.is_empty() {
            plan.cells.push(Vec::new());
        }
        for (id, _) in decl.cells.iter_enumerated() {
            // Their places count from 0 in the order of the cells.
            plan.cells[place(id).block.unwrap_or(root)].push(id);
        }
        let (blocks, reads) = views::blocks(planner)?;
        plan.blocks = blocks;
        plan.note_readers(planner, reads);
        if let CompKind::Draw(func) | CompKind::Layout(func) = &decl.kind {
            let reads = reads::of_func(source, comp, decl.pixel.map_or(*func, |pixel| pixel.func));
            if decl.pixel.is_some() {
                plan.pixel_cells.clone_from(&reads.direct);
            }
            plan.look = Some((*func, planner.deps(&reads, root)));
            plan.note(decl, &reads, &|readers| {
                readers.blocks.insert(root.index());
                readers.through.insert(root.index());
            });
        }
        Ok(plan)
    }

    /// Turns around who reads what.
    fn note_readers(&mut self, planner: Planner<'_>, blocks: Vec<(BlockId, Reads)>) {
        let decl = &planner.source.program.comps[self.comp];
        for watch in &decl.watches {
            let reads = planner.reads(&watch.value);
            self.note(decl, &reads, &|readers| readers.watches = true);
        }
        for cell in &decl.cells {
            if let CellKind::Async { call, text, .. } = &cell.kind {
                let mut reads = planner.reads(call);
                if let Some(text) = text {
                    for input in &text.inputs {
                        reads.all.insert(input.index());
                        // What a computed value reads changes it.
                        if let CellKind::Computed(code) = &decl.cells[*input].kind {
                            reads.all.union_with(&planner.reads(code).all);
                        }
                    }
                }
                self.note(decl, &reads, &|readers| readers.loads = true);
            }
        }
        for (block, reads) in blocks {
            self.note(decl, &reads, &|readers| {
                readers.blocks.insert(block.index());
                let mut at = Some(block);
                while let Some(block) = at {
                    readers.through.insert(block.index());
                    at = decl.blocks[block].parent;
                }
            });
        }
    }

    fn note(&mut self, decl: &mosaic_ir::Component, reads: &Reads, f: &dyn Fn(&mut Readers)) {
        for cell in reads.all.iter().map(|cell| CellId(cell as u32)) {
            f(&mut self.readers[cell]);
            match &decl.cells[cell].kind {
                CellKind::Service(service, _) => f(entry(&mut self.service_readers, *service)),
                CellKind::Context(context) => f(entry(&mut self.context_readers, *context)),
                CellKind::Environment(name) => {
                    f(&mut self.environment_readers);
                    if Environment::named(*name) == Some(Environment::Dark) {
                        f(&mut self.theme_readers);
                    }
                }
                CellKind::SelfWidth | CellKind::SelfHeight => {
                    f(&mut self.size_readers);
                    // Until it is known, it is that of the window.
                    f(&mut self.environment_readers);
                }
                CellKind::SelfIs(_) => f(&mut self.state_readers),
                _ => {}
            }
        }
        for service in &reads.services {
            f(entry(&mut self.service_readers, *service));
        }
        if reads.theme {
            f(&mut self.theme_readers);
        }
        if reads.width || reads.waits {
            f(&mut self.size_readers);
        }
        if reads.width {
            f(&mut self.environment_readers);
        }
    }

    /// What is found under a service or context.
    pub(crate) fn readers_of<K: PartialEq>(list: &[(K, Readers)], key: K) -> Option<&Readers> {
        list.iter()
            .find(|(k, _)| *k == key)
            .map(|(_, readers)| readers)
    }
}

fn entry<K: PartialEq>(list: &mut Vec<(K, Readers)>, key: K) -> &mut Readers {
    let at = list.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
        list.push((key, Readers::default()));
        list.len() - 1
    });
    &mut list[at].1
}

impl<'p> Planner<'p> {
    pub(crate) fn program(self) -> &'p Program {
        self.source.program
    }

    /// Prepares pure code that stands in a block.
    pub(crate) fn piece(self, code: &Code, block: BlockId) -> Piece {
        Piece {
            code: self.quick(code, block),
            deps: self.deps(&self.reads(code), block),
            waits: code.needs_size,
        }
    }

    pub(crate) fn quick(self, code: &Code, block: BlockId) -> Quick {
        self.quick_of(&code.expr, &code.locals, block)
    }

    pub(crate) fn quick_of(
        self,
        expr: &Expr,
        locals: &IndexVec<LocalId, Local>,
        block: BlockId,
    ) -> Quick {
        if let Some(value) = compile::constant::value(self.source.program, expr) {
            return Quick::Value(value);
        }
        if let mosaic_ir::ExprKind::Cell(cell) = expr.kind
            && self
                .source
                .facts
                .is_plain(self.source.program, self.comp, cell)
        {
            let CellPlace { block: to, index } = self.source.facts.places[self.comp][cell];
            let hops = crate::cells::hops(self.source.program, self.comp, block, to);
            return Quick::Cell { hops, index };
        }
        Quick::from_chunk(Rc::new(compile::expression(
            self.source,
            self.home(block),
            locals,
            expr,
        )))
    }

    pub(crate) fn home(self, block: BlockId) -> Home {
        Some((self.comp, block))
    }

    pub(crate) fn reads(self, code: &Code) -> Reads {
        self.reads_of(&code.expr)
    }

    pub(crate) fn reads_of(self, expr: &Expr) -> Reads {
        reads::of(self.source, Some(self.comp), expr)
    }

    /// What to look at to find out whether code in `block` is out of date. Names that blocks further inside bind are left out: they change
    /// only with something else that it reads.
    pub(crate) fn deps(self, reads: &Reads, block: BlockId) -> Box<[Dep]> {
        let (program, facts) = (self.source.program, self.source.facts);
        let around = |to: Option<BlockId>| {
            let mut at = Some(block);
            let to = to.unwrap_or(BlockId(0));
            while let Some(b) = at {
                if b == to {
                    return true;
                }
                at = program.comps[self.comp].blocks[b].parent;
            }
            to == BlockId(0)
        };
        let mut deps = Vec::new();
        let decl = &program.comps[self.comp];
        for cell in &reads.direct {
            let own = match decl.cells[*cell].kind {
                CellKind::SelfWidth | CellKind::SelfHeight => Some(Dep::Size),
                CellKind::SelfIs(_) => Some(Dep::State),
                _ => None,
            };
            if let Some(own) = own {
                deps.push(own);
                continue;
            }
            let place = facts.places[self.comp][*cell];
            if !around(place.block) {
                continue;
            }
            deps.push(if facts.is_plain(program, self.comp, *cell) {
                let hops = crate::cells::hops(program, self.comp, block, place.block);
                Dep::Cell {
                    hops,
                    index: place.index,
                }
            } else {
                Dep::Lazy(*cell)
            });
        }
        deps.extend(reads.services.iter().map(|s| Dep::Service(*s)));
        if reads.theme {
            deps.push(Dep::Theme);
        }
        if reads.width {
            deps.push(Dep::Size);
        }
        deps.into()
    }
}

/// Remembers the plans of components that were used.
#[derive(Default)]
pub(crate) struct Plans(IndexVec<CompId, Option<Rc<CompPlan>>>);

impl Plans {
    pub(crate) fn get(&mut self, source: Source<'_>, comp: CompId) -> Result<Rc<CompPlan>, Trap> {
        while self.0.len() <= comp.index() {
            self.0.push(None);
        }
        if let Some(plan) = &self.0[comp] {
            return Ok(plan.clone());
        }
        let plan = Rc::new(CompPlan::new(source, comp)?);
        self.0[comp] = Some(plan.clone());
        Ok(plan)
    }
}

/// The facts about the surroundings that a program can read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Environment {
    Width,
    Height,
    Visible,
    Active,
    FullScreen,
    Dark,
    ReducedMotion,
    CanHover,
    Direction,
    Locale,
    Fonts,
    StorageProblem,
    Typing,
}

impl Environment {
    pub(crate) fn named(name: Symbol) -> Option<Self> {
        Some(match name.as_str() {
            "window.width" => Self::Width,
            "window.height" => Self::Height,
            "window.visible" => Self::Visible,
            "window.active" => Self::Active,
            "window.full_screen" => Self::FullScreen,
            "dark" => Self::Dark,
            "reduced_motion" => Self::ReducedMotion,
            "can_hover" => Self::CanHover,
            "direction" => Self::Direction,
            "locale" => Self::Locale,
            "fonts" => Self::Fonts,
            "storage_problem" => Self::StorageProblem,
            "typing" => Self::Typing,
            _ => return None,
        })
    }
}
