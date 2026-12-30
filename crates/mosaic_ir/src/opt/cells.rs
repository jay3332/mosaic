//! Cells: which ones never change, and taking out those that nothing reads, with the properties and blocks that only they needed.

use mosaic_base::{BitSet, Idx, IndexVec};

use super::eval::Eval;
use super::facts::Facts;
use super::value::{Value, from_expr, is_constant};
use crate::{
    Block, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Component, ContextId,
    Expr, ExprKind, Func, FuncBody, FuncId, Program, Provided, ServiceId, Ty, View,
    visit::{Visitor, VisitorMut, read, write},
};

/// Components that something outside of the program gives properties to.
pub(super) fn open_comps(program: &Program) -> BitSet {
    let own = program
        .comps
        .iter_enumerated()
        // A native view reads its properties itself.
        .filter(|(_, c)| c.exported || matches!(c.kind, CompKind::Platform(_)))
        .map(|(id, _)| id);
    let routes = program.app.iter().flat_map(|app| &app.routes);
    own.chain(program.explores.iter().map(|x| x.comp))
        .chain(routes.map(|route| route.comp))
        .map(Idx::index)
        .collect()
}

/// What a property is given in all uses of a component, or a context by its declaration and everybody who provides it.
#[derive(Clone)]
pub(super) enum Given {
    /// There was no use yet.
    Nothing,
    /// Always this.
    Always(Value),
    /// Different things, or something that isn't constant.
    Varies,
}

impl Given {
    pub fn add(&mut self, value: Option<Value>) {
        *self = match (&*self, value) {
            (Self::Nothing, Some(value)) => Self::Always(value),
            (Self::Always(old), Some(value)) if old.same(&value) => return,
            _ => Self::Varies,
        };
    }

    pub fn always(&self) -> Option<Value> {
        match self {
            Self::Always(value) => Some(value.clone()),
            _ => None,
        }
    }
}

/// Goes through all uses of components, and all places that provide a context.
struct Uses<'a> {
    program: &'a Program,
    globals: &'a [Option<Value>],
    /// Values of cells that are known so far.
    known: &'a Known,
    given: IndexVec<CompId, Vec<Given>>,
    contexts: IndexVec<ContextId, Given>,
    /// The component whose code this is.
    inside: Option<CompId>,
    next: u32,
}

impl Uses<'_> {
    /// The value of an expression in this component, or in none.
    fn constant(&self, inside: Option<CompId>, e: &Expr) -> Option<Value> {
        if is_constant(e) {
            return from_expr(self.program, e).filter(Value::is_data);
        }
        let known = &self.known[inside?];
        if known.iter().all(Option::is_none) {
            return None;
        }
        let mut eval = Eval::new(self.program, self.globals, LITTLE_WORK);
        eval.cells = known;
        let value = eval.run(e, &mut Vec::new()).ok()?;
        (value.is_data() && value.size(SMALL).is_some()).then_some(value)
    }

    fn usage<'e>(&mut self, comp: CompId, values: impl Iterator<Item = (CellId, &'e Expr)>) {
        let values: Vec<_> = values.collect();
        for prop in &self.program.comps[comp].props {
            let given = values.iter().find(|(cell, _)| *cell == prop.cell);
            let value = match (given, &prop.default) {
                (Some((_, e)), _) => self.constant(self.inside, e),
                (None, Some(default)) => self.constant(Some(comp), &default.expr),
                (None, None) => None,
            };
            self.given[comp][prop.cell.index()].add(value);
        }
    }

    fn provides(&mut self, context: ContextId, value: &Expr) {
        let value = self.constant(self.inside, value);
        self.contexts[context].add(value);
    }
}

impl Visitor for Uses<'_> {
    fn view(&mut self, block: BlockId, view: &View) {
        if let View::ProvideContext { context, value, .. } = view {
            self.provides(*context, &value.expr);
        }
        read::walk_view(self, block, view);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.usage(
            usage.comp,
            usage.props.iter().map(|(cell, code)| (*cell, &code.expr)),
        );
        read::walk_comp_use(self, usage);
    }
    fn provided(&mut self, provided: &Provided) {
        self.usage(
            provided.comp,
            provided
                .props
                .iter()
                .map(|(cell, code)| (*cell, &code.expr)),
        );
        read::walk_provided(self, provided);
    }
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::MakeService(comp, props) => {
                self.usage(*comp, props.iter().map(|(cell, e)| (*cell, e)));
            }
            ExprKind::Render(render) => {
                self.usage(render.comp, render.props.iter().map(|(cell, e)| (*cell, e)));
                for (context, value) in &render.contexts {
                    self.provides(*context, value);
                }
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
    fn component(&mut self, comp: &Component) {
        self.inside = Some(CompId(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.inside = None;
    }
    fn func(&mut self, func: &Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.inside = None;
    }
}

/// `.left_to_right`
fn left_to_right() -> Value {
    Value::Variant(0, Vec::new().into())
}

/// Values of cells, by component and [`CellId`].
type Known = IndexVec<CompId, Vec<Option<Value>>>;

/// How much work it may be to find out whether a value that is made of cells is a constant, and how large it can be then.
const LITTLE_WORK: u64 = 1_000;
const SMALL: usize = 16;

/// Most times that cells are looked at again, because others that they are made of have turned out to be constants.
const DEEPEST: usize = 6;

/// Values of the cells that never change, for every component. Needs up-to-date effects.
///
/// A context is one of them if nothing in the program provides another value than the one that it is declared with. Where a `provide` stands
/// doesn't matter: behind an `if` or on another route it can still be around an instance some day. Nobody outside of the program can provide
/// one. Who shows an exported component, in a library or a page, gives it properties and hears its events, and there are no others.
pub(super) fn constant_cells(program: &Program, globals: &[Option<Value>]) -> Known {
    let mut written: IndexVec<CompId, BitSet> =
        program.comps.iter().map(|_| BitSet::new()).collect();
    for func in &program.funcs {
        if let Some((comp, _)) = func.owner {
            written[comp].union_with(&func.writes);
        }
    }
    let mut known: Known = (program.comps.iter())
        .map(|comp| vec![None; comp.cells.len()])
        .collect();
    let count = |known: &Known| known.iter().flatten().flatten().count();
    for _ in 0..DEEPEST {
        let more = constant_with(program, globals, &written, &known);
        let is_more = count(&more) > count(&known);
        known = more;
        if !is_more {
            break;
        }
    }
    known
}

/// Cells that never change, if those that are `known` don't.
fn constant_with(
    program: &Program,
    globals: &[Option<Value>],
    written: &IndexVec<CompId, BitSet>,
    known: &Known,
) -> Known {
    let mut uses = Uses {
        program,
        globals,
        known,
        given: program
            .comps
            .iter()
            .map(|c| vec![Given::Nothing; c.cells.len()])
            .collect(),
        contexts: program.contexts.iter().map(|_| Given::Nothing).collect(),
        inside: None,
        next: 0,
    };
    // Where nothing provides a context, it has the value of its declaration.
    let declared = program.contexts.iter_enumerated();
    let declared = declared.map(|(id, context)| (id, &context.default));
    let tests = program.tests.iter().flat_map(|test| &test.contexts);
    for (id, code) in declared.chain(tests.map(|(id, code)| (*id, code))) {
        uses.provides(id, &code.expr);
    }
    read::walk_program(&mut uses, program);
    let app = program
        .app
        .iter()
        .flat_map(|app| &app.windows)
        .map(|w| w.comp);
    let services = program.services.iter().filter_map(|s| s.default);
    // Whoever runs a test gives it a clock and random numbers that nobody has written.
    let comps = program.comps.iter_enumerated();
    let stand_ins = comps.filter(|(_, comp)| !program.tests.is_empty() && comp.is_stand_in());
    let stand_ins = stand_ins.map(|(id, _)| id);
    for comp in app.chain(services).chain(stand_ins) {
        uses.usage(comp, std::iter::empty());
    }
    let open = open_comps(program);
    let is_left_to_right = program.is_left_to_right();
    program
        .comps
        .iter_enumerated()
        .map(|(id, comp)| {
            let constant = |code: &Code| uses.constant(Some(id), &code.expr);
            let value = |(cell, decl): (CellId, &Cell)| match &decl.kind {
                CellKind::State(code) if !written[id].contains(cell.index()) => constant(code),
                CellKind::Computed(code) | CellKind::Let(code) => constant(code),
                CellKind::Prop if !open.contains(id.index()) => {
                    uses.given[id][cell.index()].always()
                }
                CellKind::Environment(name) if is_left_to_right && name == "direction" => {
                    Some(left_to_right())
                }
                CellKind::Context(id) if is_left_to_right && program.is_direction(*id) => {
                    Some(Value::Some(left_to_right().into()))
                }
                CellKind::Context(id) => uses.contexts[*id].always(),
                _ => None,
            };
            comp.cells.iter_enumerated().map(value).collect()
        })
        .collect()
}

/// Finds what a component uses, starting from what it can't do without.
struct Live<'a> {
    comp: &'a Component,
    /// The `let`s that are computed whether somebody reads them or not, where this could be noticed.
    noticed: &'a BitSet,
    /// Functions that run in each block.
    funcs: &'a [Vec<&'a Func>],
    blocks: BitSet,
    cells: BitSet,
    todo: Vec<Item>,
}

enum Item {
    Block(BlockId),
    Cell(CellId),
}

impl Visitor for Live<'_> {
    fn cell(&mut self, id: &CellId) {
        if self.cells.insert(id.index()) {
            self.todo.push(Item::Cell(*id));
        }
    }
    fn block_id(&mut self, id: &BlockId) {
        if self.blocks.insert(id.index()) {
            self.todo.push(Item::Block(*id));
        }
    }
}

impl Live<'_> {
    fn run(&mut self) {
        while let Some(item) = self.todo.pop() {
            match item {
                Item::Cell(id) => {
                    let cell = &self.comp.cells[id];
                    if let Some(block) = &cell.block {
                        self.block_id(block);
                    }
                    read::walk_cell(self, cell);
                    if let Some(prop) = self.comp.props.iter().find(|p| p.cell == id)
                        && let Some(default) = &prop.default
                    {
                        self.code(default);
                    }
                }
                Item::Block(id) => {
                    let block = &self.comp.blocks[id];
                    if let Some(parent) = &block.parent {
                        self.block_id(parent);
                    }
                    for cell in &block.lets {
                        if self.noticed.contains(cell.index()) {
                            self.cell(cell);
                        }
                    }
                    for view in &block.views {
                        self.view(id, view);
                    }
                    for func in &self.funcs[id.index()] {
                        // Not its owner, since that is this block.
                        if let FuncBody::Expr(body) = &func.body {
                            self.expr(body);
                        }
                    }
                }
            }
        }
    }
}

/// New numbers for the cells and blocks of a component; `None` for those that are gone.
struct Renamed {
    cells: Vec<Option<CellId>>,
    blocks: Vec<Option<BlockId>>,
}

/// Takes out cells, properties and blocks that nothing uses.
pub(super) fn remove_unused(program: &mut Program, facts: &Facts) {
    let open = open_comps(program);
    // A property can only go when nothing that computes it for any use could be noticed.
    let needed = needed_props(program, facts);
    let services = service_types(program);
    let read_elsewhere = read_elsewhere(program, &services);
    let mut by_block: IndexVec<CompId, Vec<Vec<&Func>>> = program
        .comps
        .iter()
        .map(|c| vec![Vec::new(); c.blocks.len().max(1)])
        .collect();
    for func in &program.funcs {
        if let Some((comp, block)) = func.owner {
            by_block[comp][block.index()].push(func);
        }
    }
    let mut renamed: IndexVec<CompId, Option<Renamed>> = IndexVec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        let noticed = facts.noticed_lets(program, id, comp);
        let mut live = Live {
            comp,
            noticed: &noticed,
            funcs: &by_block[id],
            blocks: BitSet::new(),
            cells: BitSet::new(),
            todo: Vec::new(),
        };
        if comp.blocks.is_empty() {
            for func in &by_block[id][0] {
                if let FuncBody::Expr(body) = &func.body {
                    live.expr(body);
                }
            }
        } else {
            live.block_id(&BlockId(0));
        }
        members(&mut live, comp);
        for cell in read_elsewhere[id].iter() {
            live.cell(&CellId::new(cell));
        }
        for prop in &comp.props {
            if open.contains(id.index()) || needed[id].contains(prop.cell.index()) {
                live.cell(&prop.cell);
            }
        }
        for (cell, decl) in comp.cells.iter_enumerated() {
            let stays = match &decl.kind {
                // Has effects.
                CellKind::Async { .. } => true,
                CellKind::State(code) => !facts.droppable(program, Some(id), &code.expr),
                _ => false,
            };
            if stays && decl.block.is_none() {
                live.cell(&cell);
            }
        }
        live.run();
        // What a block is given is part of how it is made.
        let blocks = live.blocks.clone();
        for (i, block) in comp.blocks.iter().enumerate() {
            if blocks.contains(i) {
                block.params.iter().for_each(|cell| live.cell(cell));
            }
        }
        live.run();
        let all = live.cells.len() == comp.cells.len() && live.blocks.len() == comp.blocks.len();
        renamed.push((!all).then(|| Renamed {
            cells: numbered(comp.cells.len(), &live.cells, CellId),
            blocks: numbered(comp.blocks.len(), &live.blocks, BlockId),
        }));
    }
    if renamed.iter().all(Option::is_none) {
        return;
    }
    // Functions of blocks that are gone are gone too; nothing else could mention them.
    for func in program.funcs.iter_mut() {
        if let Some((comp, block)) = func.owner
            && let Some(names) = &renamed[comp]
            && names.blocks.get(block.index()).is_some_and(Option::is_none)
        {
            func.owner = None;
            func.locals
                .raw
                .truncate((func.captures + func.params) as usize);
            func.body = FuncBody::None;
        }
    }
    for (comp, names) in program.comps.iter_mut().zip(&renamed) {
        if let Some(names) = names {
            shrink(comp, names);
        }
    }
    let mut rename = Rename {
        renamed: &renamed,
        services: &services,
        inside: None,
        next: 0,
    };
    write::walk_program(&mut rename, program);
}

/// Takes computed values out of services that nobody reads there, so that [`remove_unused`] can take out what only they needed: a program that never shows
/// `player.picture` has nothing that makes pictures.
pub(super) fn leave_unread(program: &mut Program) {
    let read_elsewhere = read_elsewhere(program, &service_types(program));
    let mut read = ReadOf::default();
    read::walk_program(&mut read, program);
    // State that nobody reads may still have to tell others that something has changed.
    let mut stays: IndexVec<ServiceId, Vec<bool>> = (program.services.iter())
        .map(|of| vec![false; of.cells.len()])
        .collect();
    for (service, n) in read.0 {
        stays[service][n as usize] = true;
    }
    for (id, comp) in program.comps.iter_enumerated() {
        if let Some(of) = &comp.implements {
            for (stays, cell) in stays[of.service].iter_mut().zip(&of.cells) {
                *stays |= read_elsewhere[id].contains(cell.index())
                    || !matches!(comp.cells[*cell].kind, CellKind::Computed(_));
            }
        }
    }
    if stays.iter().flatten().all(|stays| *stays) {
        return;
    }
    let numbers: IndexVec<ServiceId, Vec<u32>> = (stays.iter())
        .map(|stays| {
            let mut next = 0;
            let number = |stays: &bool| {
                next += u32::from(*stays);
                next.saturating_sub(1)
            };
            stays.iter().map(number).collect()
        })
        .collect();
    for (service, stays) in program.services.iter_mut().zip(&stays) {
        let mut stays = stays.iter();
        service.cells.retain(|_| *stays.next().expect("one each"));
    }
    for comp in program.comps.iter_mut() {
        if let Some(of) = &mut comp.implements {
            let mut stays = stays[of.service].iter();
            of.cells.retain(|_| *stays.next().expect("one each"));
        }
    }
    write::walk_program(&mut Renumber(&numbers), program);
}

/// Which values of services components and other code read.
#[derive(Default)]
struct ReadOf(Vec<(ServiceId, u32)>);

impl Visitor for ReadOf {
    fn component(&mut self, comp: &Component) {
        self.0
            .extend(comp.cells.iter().filter_map(|cell| match cell.kind {
                CellKind::Service(service, n) => Some((service, n)),
                _ => None,
            }));
        read::walk_component(self, comp);
    }
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::ServiceCell(service, n) = e.kind {
            self.0.push((service, n));
        }
        read::walk_expr(self, e);
    }
}

/// Gives the values of services their new numbers.
struct Renumber<'a>(&'a IndexVec<ServiceId, Vec<u32>>);

impl VisitorMut for Renumber<'_> {
    fn component(&mut self, comp: &mut Component) {
        for cell in comp.cells.iter_mut() {
            if let CellKind::Service(service, n) = &mut cell.kind {
                *n = self.0[*service][*n as usize];
            }
        }
        write::walk_component(self, comp);
    }
    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::ServiceCell(service, n) = &mut e.kind {
            *n = self.0[*service][*n as usize];
        }
        write::walk_expr(self, e);
    }
}

/// For every type, which component its values are instances of, if they are services.
fn service_types(program: &Program) -> Vec<Option<CompId>> {
    let mut comps = vec![None; program.types.len()];
    for (id, ty) in program.types.iter() {
        if let Ty::Service(_, comp) = ty {
            comps[id.index()] = Some(*comp);
        }
    }
    comps
}

/// Cells of services that are read through a value, as in `clock.time`.
fn read_elsewhere(program: &Program, services: &[Option<CompId>]) -> IndexVec<CompId, BitSet> {
    struct Read<'a> {
        services: &'a [Option<CompId>],
        cells: IndexVec<CompId, BitSet>,
    }
    impl Visitor for Read<'_> {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Field(of, cell) = &e.kind
                && let Some(comp) = self.services[of.ty.index()]
            {
                self.cells[comp].insert(*cell as usize);
            }
            read::walk_expr(self, e);
        }
    }
    let mut read = Read {
        services,
        cells: program.comps.iter().map(|_| BitSet::new()).collect(),
    };
    read::walk_program(&mut read, program);
    read.cells
}

/// Visits everything about a component except cells and blocks.
fn members(live: &mut Live<'_>, comp: &Component) {
    for watch in &comp.watches {
        live.code(&watch.value);
    }
    for (_, code) in &comp.page {
        live.code(code);
    }
    if let CompKind::Gesture { phase, .. } = &comp.kind {
        live.cell(phase);
    }
    if let Some(implements) = &comp.implements {
        implements.cells.iter().for_each(|cell| live.cell(cell));
    }
    comp.specs.iter().for_each(|spec| live.spec(spec));
}

fn numbered<I: Idx>(count: usize, live: &BitSet, id: fn(u32) -> I) -> Vec<Option<I>> {
    let mut next = 0;
    (0..count)
        .map(|i| {
            live.contains(i).then(|| {
                next += 1;
                id(next - 1)
            })
        })
        .collect()
}

/// Properties that are given a value whose evaluation might be noticed.
fn needed_props(program: &Program, facts: &Facts) -> IndexVec<CompId, BitSet> {
    struct Needed<'a> {
        program: &'a Program,
        facts: &'a Facts,
        needed: IndexVec<CompId, BitSet>,
        /// The component whose code this is.
        inside: Option<CompId>,
        next: u32,
    }
    impl Needed<'_> {
        fn check(&mut self, comp: CompId, cell: CellId, e: &Expr) {
            if !self.facts.droppable(self.program, self.inside, e) {
                self.needed[comp].insert(cell.index());
            }
        }
        /// A call waits for the size that it gives to a property, whether that is used or not.
        fn given(&mut self, comp: CompId, props: &[(CellId, Code)]) {
            for (cell, code) in props {
                self.check(comp, *cell, &code.expr);
                if code.needs_size {
                    self.needed[comp].insert(cell.index());
                }
            }
        }
    }
    impl Visitor for Needed<'_> {
        fn comp_use(&mut self, usage: &CompUse) {
            self.given(usage.comp, &usage.props);
            read::walk_comp_use(self, usage);
        }
        fn provided(&mut self, provided: &Provided) {
            self.given(provided.comp, &provided.props);
            read::walk_provided(self, provided);
        }
        fn expr(&mut self, e: &Expr) {
            let props = match &e.kind {
                ExprKind::MakeService(comp, props) => Some((*comp, props)),
                ExprKind::Render(render) => Some((render.comp, &render.props)),
                _ => None,
            };
            if let Some((comp, props)) = props {
                for (cell, value) in props {
                    self.check(comp, *cell, value);
                }
            }
            read::walk_expr(self, e);
        }
        fn component(&mut self, comp: &Component) {
            self.inside = Some(CompId(self.next));
            self.next += 1;
            read::walk_component(self, comp);
            self.inside = None;
        }
        fn func(&mut self, func: &Func) {
            self.inside = func.owner.map(|(comp, _)| comp);
            read::walk_func(self, func);
            self.inside = None;
        }
    }
    let mut needed = Needed {
        program,
        facts,
        needed: program.comps.iter().map(|_| BitSet::new()).collect(),
        inside: None,
        next: 0,
    };
    read::walk_program(&mut needed, program);
    // A default is evaluated by an instance that isn't given a value.
    for (id, comp) in program.comps.iter_enumerated() {
        for prop in &comp.props {
            if let Some(default) = &prop.default
                && !facts.droppable(program, Some(id), &default.expr)
            {
                needed.needed[id].insert(prop.cell.index());
            }
        }
    }
    // Functions of the library that aren't written in Mosaic read the properties of their instance, as those of `TestClock(at: …)` do.
    for func in program.funcs.iter() {
        if let (Some((comp, _)), FuncBody::Intrinsic(_)) = (func.owner, &func.body) {
            for prop in &program.comps[comp].props {
                needed.needed[comp].insert(prop.cell.index());
            }
        }
    }
    needed.needed
}

/// Takes the cells and blocks that are gone out of the lists of a component.
fn shrink(comp: &mut Component, names: &Renamed) {
    let kept = |cell: &CellId| names.cells[cell.index()].is_some();
    let mut i = 0;
    comp.cells.raw.retain(|_| {
        i += 1;
        names.cells[i - 1].is_some()
    });
    let mut i = 0;
    comp.blocks.raw.retain(|_| {
        i += 1;
        names.blocks[i - 1].is_some()
    });
    comp.props.retain(|p| kept(&p.cell));
    for block in comp.blocks.iter_mut() {
        block.params.retain(kept);
        block.lets.retain(kept);
    }
}

struct Rename<'a> {
    renamed: &'a IndexVec<CompId, Option<Renamed>>,
    services: &'a [Option<CompId>],
    /// The component whose code this is.
    inside: Option<CompId>,
    next: u32,
}

impl Rename<'_> {
    fn names(&self) -> Option<&Renamed> {
        self.renamed[self.inside?].as_ref()
    }

    /// Whether a property of a component is still there.
    fn has(&self, comp: CompId, cell: CellId) -> bool {
        self.renamed[comp]
            .as_ref()
            .is_none_or(|names| names.cells[cell.index()].is_some())
    }
}

impl VisitorMut for Rename<'_> {
    fn cell(&mut self, id: &mut CellId) {
        if let Some(new) = self.names().and_then(|n| n.cells[id.index()]) {
            *id = new;
        }
    }
    fn cells(&mut self, set: &mut BitSet) {
        if let Some(names) = self.names() {
            let new = set
                .iter()
                .filter_map(|i| names.cells.get(i).copied().flatten());
            *set = new.map(Idx::index).collect();
        }
    }
    fn block_id(&mut self, id: &mut BlockId) {
        if let Some(new) = self
            .names()
            .and_then(|n| n.blocks.get(id.index()).copied().flatten())
        {
            *id = new;
        }
    }
    fn foreign_cell(&mut self, comp: CompId, id: &mut CellId) {
        if let Some(new) = self.renamed[comp]
            .as_ref()
            .and_then(|n| n.cells[id.index()])
        {
            *id = new;
        }
    }
    fn comp_use(&mut self, usage: &mut CompUse) {
        let comp = usage.comp;
        usage.props.retain(|(cell, _)| self.has(comp, *cell));
        write::walk_comp_use(self, usage);
    }
    fn provided(&mut self, provided: &mut Provided) {
        let comp = provided.comp;
        provided.props.retain(|(cell, _)| self.has(comp, *cell));
        write::walk_provided(self, provided);
    }
    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::MakeService(comp, props) => props.retain(|(cell, _)| self.has(*comp, *cell)),
            ExprKind::Render(render) => {
                let comp = render.comp;
                render.props.retain(|(cell, _)| self.has(comp, *cell));
            }
            ExprKind::Field(of, i) => {
                if let Some(comp) = self.services[of.ty.index()] {
                    let mut cell = CellId(*i);
                    self.foreign_cell(comp, &mut cell);
                    *i = cell.0;
                }
            }
            _ => {}
        }
        write::walk_expr(self, e);
    }
    fn component(&mut self, comp: &mut Component) {
        self.inside = Some(CompId(self.next));
        self.next += 1;
        write::walk_component(self, comp);
        self.inside = None;
    }
    fn func(&mut self, func: &mut Func) {
        self.inside = func.owner.map(|(comp, _)| comp);
        write::walk_func(self, func);
        self.inside = None;
    }
    fn view(&mut self, block: BlockId, view: &mut View) {
        write::walk_view(self, block, view);
    }
    fn block(&mut self, block: &mut Block) {
        write::walk_block(self, block);
    }
    fn func_id(&mut self, _: &mut FuncId, _: Option<&mut Vec<crate::TyId>>) {}
}
