//! Code that calls functions which a cell has kept.
//!
//! Code is out of date when a cell changes that its text names, directly or in what it calls. The text of `Text("${saved()}")` names `saved`,
//! but not what the function in there reads, which can be a cell of any instance. Where functions go from component to component, nothing is
//! missing: the text that gives a property names what the function reads, so the property gets another function. A `state` keeps the one that it has.
//!
//! For such code there is one more fact about the surroundings, [`NAME`]. It has no value. It counts as changed whenever a cell changes that a
//! function reads which can be kept ([`Answers::read`]), and code that calls one depends on it ([`Answers::follows`]). So backends only have to tell
//! those who follow the fact. A program where no function that reads a cell is kept is left as it is, which is nearly every program.
//!
//! A function that gives a view doesn't count: all that it does is in a block, which follows its cells by itself.

use std::collections::{BTreeSet, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec, Symbol};

use crate::effects::acts;
use crate::visit::{
    Visitor,
    read::{self, walk_expr},
};
use crate::{
    Cell, CellId, CellKind, CompId, Component, ContextId, Expr, ExprKind, Func, FuncBody, FuncId,
    Place, PlaceRoot, Program, ServiceId, Stmt, StmtKind, Ty, TyId, TypeTable,
};

/// The name of the fact.
pub const NAME: &str = "answers";

/// Whether a cell is this fact.
pub fn is_fact(cell: &Cell) -> bool {
    matches!(cell.kind, CellKind::Environment(name) if name == NAME)
}

/// The fact in a component, if code there depends on it.
pub fn fact_of(comp: &Component) -> Option<CellId> {
    let mut cells = comp.cells.iter_enumerated();
    cells.find(|(_, cell)| is_fact(cell)).map(|(cell, _)| cell)
}

/// Whether another value of a cell comes from an update of the views, and may be the same as before without a way to see it: a property that is a
/// function. Then it counts as a change only in the first update after code of the program ran. `Child(show: chosen(kept()))` gives `Child` another
/// function whenever `kept` is asked again, so if a kept function reads `show`, this would go on for ever.
pub fn is_loose(program: &Program, cell: &Cell) -> bool {
    let is_given = matches!(
        cell.kind,
        CellKind::Prop | CellKind::Item | CellKind::Bound | CellKind::SlotParam
    );
    is_given && !program.can_be_compared(cell.ty)
}

/// What is known about functions that cells keep.
pub struct Answers {
    /// Types of functions that a cell can have kept, or that call one of those. Their answers can change while they stay the same.
    types: HashSet<TyId>,
    /// Types of which a value can have such a function in it.
    holders: BitSet,
    graph: Graph,
    /// What the code of each node does, with everything that it calls.
    done: Vec<Done>,
    read: IndexVec<CompId, BitSet>,
    contexts: BitSet,
    facts: BTreeSet<Symbol>,
    reads_theme: bool,
}

/// What some code does with functions of [`Answers::types`], directly or in what it calls.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Done {
    calls: bool,
    /// It names a cell that can have one. This counts also in functions that it only makes, because whoever calls them has them from here.
    names: bool,
}

impl Answers {
    /// The same for a program after `mono`: `None` if no code depends on the fact.
    pub fn in_program(program: &Program) -> Option<Self> {
        let mut comps = program.comps.iter();
        if comps.any(|comp| fact_of(comp).is_some()) {
            Self::of(program)
        } else {
            None
        }
    }

    /// `None` if no cell of the program keeps a function that reads a cell.
    pub fn of(program: &Program) -> Option<Self> {
        let kept = kept_types(program);
        if kept.is_empty() {
            return None;
        }
        let made = made_functions(program);
        if !made.iter().any(|(ty, _)| kept.contains(ty)) {
            return None;
        }
        let graph = Graph::of(program);
        let is_fixed = |func: FuncId| {
            let reads = graph.reach([func]);
            reads.cells.is_empty() && !reads.theme
        };
        let types: HashSet<TyId> = (made.iter())
            .filter(|(ty, func)| kept.contains(ty) && !is_fixed(*func))
            .map(|(ty, _)| *ty)
            .collect();
        if types.is_empty() {
            return None;
        }
        let mut answers = Self {
            types,
            holders: BitSet::new(),
            graph,
            done: Vec::new(),
            read: program.comps.iter().map(|_| BitSet::new()).collect(),
            contexts: BitSet::new(),
            facts: BTreeSet::new(),
            reads_theme: false,
        };
        // `() => saved() + 1` is as `saved` is, wherever it goes.
        loop {
            answers.look(program);
            let count = answers.types.len();
            for (ty, func) in &made {
                if answers.done[func.index()].follows() {
                    answers.types.insert(*ty);
                }
            }
            if answers.types.len() == count {
                break;
            }
        }
        let roots = made.iter().filter(|(ty, _)| answers.types.contains(ty));
        let reads = answers.graph.reach(roots.map(|(_, func)| *func));
        for (comp, cell) in reads.cells {
            match &program.comps[comp].cells[cell].kind {
                CellKind::Context(context) => _ = answers.contexts.insert(context.index()),
                CellKind::Environment(name) if *name != NAME => _ = answers.facts.insert(*name),
                // The cell of the service itself is among them.
                CellKind::Environment(_) | CellKind::Service(..) => {}
                _ => _ = answers.read[comp].insert(cell.index()),
            }
        }
        answers.reads_theme = reads.theme;
        Some(answers)
    }

    /// Finds out what every node does.
    fn look(&mut self, program: &Program) {
        self.holders = (program.types.iter())
            .filter(|(ty, _)| program.holds(*ty, &mut |ty| self.types.contains(&ty)))
            .map(|(ty, _)| ty.index())
            .collect();
        self.done = (self.graph.nodes.iter())
            .map(|node| self.does(program, node))
            .collect();
        loop {
            let mut goes_on = false;
            for (i, node) in self.graph.nodes.iter().enumerate() {
                let all = self.with_called(self.done[i], node);
                goes_on |= all != self.done[i];
                self.done[i] = all;
            }
            if !goes_on {
                return;
            }
        }
    }

    /// What code does itself.
    fn does(&self, program: &Program, node: &Node) -> Done {
        Done {
            calls: node.called.iter().any(|ty| self.types.contains(ty)),
            names: (node.cells.iter()).any(|(comp, cell)| {
                self.holders
                    .contains(program.comps[*comp].cells[*cell].ty.index())
            }),
        }
    }

    fn with_called(&self, mut done: Done, node: &Node) -> Done {
        for other in &node.runs {
            done.calls |= self.done[*other].calls;
            done.names |= self.done[*other].names;
        }
        for other in &node.makes {
            done.names |= self.done[*other].names;
        }
        done
    }

    /// Whether the value of an expression of a component can be another one because a kept function gives something else than before.
    pub fn follows(&self, program: &Program, comp: CompId, expr: &Expr) -> bool {
        let mut scan = Scan::new(program, Some(comp), &self.graph.first);
        scan.expr(expr);
        self.with_called(self.does(program, &scan.node), &scan.node)
            .follows()
    }

    /// The same for a call of a function.
    pub fn follows_call(&self, func: FuncId) -> bool {
        self.done[func.index()].follows()
    }

    /// The cells of a component that kept functions read. When one of them changes, the fact does.
    ///
    /// Cells that only stand for something outside of the instance aren't among them. Such a function can still be there when the instance is gone and
    /// follows nothing any more, so whoever changes that thing has to know: the instance of the service, or see [`Self::reads_context`],
    /// [`Self::facts`] and [`Self::reads_theme`].
    pub fn read(&self, comp: CompId) -> &BitSet {
        &self.read[comp]
    }

    /// Whether the fact also changes with a context.
    pub fn reads_context(&self, context: ContextId) -> bool {
        self.contexts.contains(context.index())
    }

    /// The names of the other facts about the surroundings with which it changes.
    pub fn facts(&self) -> impl Iterator<Item = Symbol> {
        self.facts.iter().copied()
    }

    /// Whether it also changes with the theme.
    pub fn reads_theme(&self) -> bool {
        self.reads_theme
    }
}

impl Done {
    const fn follows(self) -> bool {
        self.calls && self.names
    }
}

/// Adds the fact to components whose code depends on it.
pub(crate) fn resolve(program: &mut Program) {
    let Some(answers) = Answers::of(program) else {
        return;
    };
    let mut find = Find {
        program,
        answers: &answers,
        comp: None,
        next_comp: 0,
        found: BitSet::new(),
    };
    read::walk_program(&mut find, program);
    let found = find.found;
    for i in found.iter() {
        let comp = &mut program.comps[CompId::new(i)];
        // `mono` runs again after the optimizer.
        if fact_of(comp).is_none() {
            comp.cells.push(Cell {
                name: Symbol::new(NAME),
                ty: TypeTable::VOID,
                kind: CellKind::Environment(Symbol::new(NAME)),
                block: None,
                span: comp.span,
            });
        }
    }
}

/// Finds components with code that depends on the fact.
struct Find<'a> {
    program: &'a Program,
    answers: &'a Answers,
    comp: Option<CompId>,
    next_comp: u32,
    found: BitSet,
}

impl Visitor for Find<'_> {
    fn component(&mut self, comp: &Component) {
        self.comp = Some(CompId(self.next_comp));
        self.next_comp += 1;
        read::walk_component(self, comp);
        self.comp = None;
    }
    fn func(&mut self, func: &Func) {
        self.comp = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.comp = None;
    }
    fn code(&mut self, code: &crate::Code) {
        read::walk_code(self, code);
        if let Some(comp) = self.comp
            && !self.found.contains(comp.index())
            && self.answers.follows(self.program, comp, &code.expr)
        {
            self.found.insert(comp.index());
        }
    }
}

/// Whether calls of functions of this type are only there for their answer, which isn't a view.
fn answers(program: &Program, ty: TyId) -> bool {
    match program.types.get(ty) {
        Ty::Func { ret, .. } => !acts(program, ty) && *program.types.get(*ret) != Ty::View,
        _ => false,
    }
}

/// The types of functions that a cell can keep. What a service is made with counts too: nobody gives it anything else later.
fn kept_types(program: &Program) -> HashSet<TyId> {
    let mut found = HashSet::new();
    for comp in &program.comps {
        for cell in &comp.cells {
            let keeps = match cell.kind {
                CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_) => true,
                CellKind::Prop => comp.implements.is_some(),
                _ => false,
            };
            if keeps {
                program.holds(cell.ty, &mut |ty| {
                    if answers(program, ty) {
                        found.insert(ty);
                    }
                    false
                });
            }
        }
    }
    found
}

/// Every function that code makes as a value and that somebody calls for its answer, with its type.
fn made_functions(program: &Program) -> Vec<(TyId, FuncId)> {
    struct Made<'a>(&'a Program, Vec<(TyId, FuncId)>);
    impl Visitor for Made<'_> {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Closure(func, _) = &e.kind
                && answers(self.0, e.ty)
            {
                self.1.push((e.ty, *func));
            }
            walk_expr(self, e);
        }
    }
    let mut made = Made(program, Vec::new());
    read::walk_program(&mut made, program);
    made.1
}

/// What the code of functions, and then of the cells of each component, does by itself.
struct Graph {
    nodes: Vec<Node>,
    /// The node of the first cell of each component.
    first: IndexVec<CompId, usize>,
}

#[derive(Default)]
struct Node {
    /// Code that runs with it.
    runs: Vec<usize>,
    /// Functions that it makes.
    makes: Vec<usize>,
    /// Types of function values that it calls.
    called: Vec<TyId>,
    /// Cells that it names.
    cells: Vec<(CompId, CellId)>,
    /// It names a token.
    theme: bool,
}

/// What some functions read.
#[derive(Default)]
struct Reads {
    cells: HashSet<(CompId, CellId)>,
    theme: bool,
}

impl Graph {
    fn of(program: &Program) -> Self {
        let mut size = program.funcs.len();
        let mut first = IndexVec::new();
        for comp in &program.comps {
            first.push(size);
            size += comp.cells.len();
        }
        let mut nodes = Vec::with_capacity(size);
        for func in program.funcs.iter() {
            let mut scan = Scan::new(program, func.owner.map(|(comp, _)| comp), &first);
            match &func.body {
                FuncBody::Expr(body) => scan.expr(body),
                FuncBody::Kernel(kernel) => {
                    scan.runs(program.kernels[*kernel].reference);
                }
                // It isn't written in Mosaic, and can call everything that it gets.
                FuncBody::Extern(..) | FuncBody::Intrinsic(_) | FuncBody::None => {
                    let params = func.locals.iter().skip(func.captures as usize);
                    let params = params.take(func.params as usize).map(|local| local.ty);
                    scan.node.called.extend(params);
                }
            }
            nodes.push(scan.node);
        }
        for (id, comp) in program.comps.iter_enumerated() {
            for (cell, decl) in comp.cells.iter_enumerated() {
                let mut scan = Scan::new(program, Some(id), &first);
                match &decl.kind {
                    CellKind::Computed(code) | CellKind::Let(code) => scan.expr(&code.expr),
                    CellKind::Prop => {
                        let mut props = comp.props.iter();
                        let default = props.find(|prop| prop.cell == cell);
                        if let Some(code) = default.and_then(|prop| prop.default.as_ref()) {
                            scan.expr(&code.expr);
                        }
                    }
                    CellKind::LastValue(of) => scan.cell(*of),
                    CellKind::Service(service, i) => scan.service_cell(*service, *i),
                    _ => {}
                }
                nodes.push(scan.node);
            }
        }
        // A head stands for all that implement it.
        for comp in &program.comps {
            if let Some(implements) = &comp.implements {
                let heads = &program.services[implements.service].methods;
                for (head, func) in heads.iter().zip(&implements.methods) {
                    nodes[head.index()].runs.push(func.index());
                }
            }
        }
        for implementation in &program.impls {
            let heads = &program.traits[implementation.of].methods;
            for (head, func) in heads.iter().zip(&implementation.methods) {
                if head != func {
                    nodes[head.index()].runs.push(func.index());
                }
            }
        }
        Self { nodes, first }
    }

    /// All that these functions read, also in what they call and in functions that they make.
    fn reach(&self, funcs: impl IntoIterator<Item = FuncId>) -> Reads {
        let mut open: Vec<usize> = funcs.into_iter().map(Idx::index).collect();
        let mut seen = BitSet::new();
        let mut reads = Reads::default();
        while let Some(node) = open.pop() {
            if seen.insert(node) {
                let node = &self.nodes[node];
                open.extend(node.runs.iter().chain(&node.makes));
                reads.cells.extend(&node.cells);
                reads.theme |= node.theme;
            }
        }
        reads
    }
}

/// Finds what code does by itself.
struct Scan<'a> {
    program: &'a Program,
    comp: Option<CompId>,
    first: &'a IndexVec<CompId, usize>,
    node: Node,
}

impl<'a> Scan<'a> {
    fn new(program: &'a Program, comp: Option<CompId>, first: &'a IndexVec<CompId, usize>) -> Self {
        Self {
            program,
            comp,
            first,
            node: Node::default(),
        }
    }

    fn runs(&mut self, func: FuncId) {
        self.node.runs.push(func.index());
    }

    fn cell(&mut self, cell: CellId) {
        if let Some(comp) = self.comp {
            self.cell_in(comp, cell);
        }
    }

    fn cell_in(&mut self, comp: CompId, cell: CellId) {
        self.node.cells.push((comp, cell));
        self.node.runs.push(self.first[comp] + cell.index());
    }

    /// The cells that can be behind one of a service.
    fn service_cell(&mut self, service: ServiceId, i: u32) {
        for (id, comp) in self.program.comps.iter_enumerated() {
            if let Some(implements) = &comp.implements
                && implements.service == service
            {
                self.cell_in(id, implements.cells[i as usize]);
            }
        }
    }

    fn place(&mut self, place: &Place) {
        if let PlaceRoot::Cell(cell) = place.root {
            self.cell(cell);
        }
    }
}

impl Visitor for Scan<'_> {
    fn expr(&mut self, e: &Expr) {
        let program = self.program;
        match &e.kind {
            ExprKind::Cell(cell) | ExprKind::Known(cell) => self.cell(*cell),
            ExprKind::Token(_) => self.node.theme = true,
            ExprKind::ServiceCell(service, i) => self.service_cell(*service, *i),
            // A cell of the instance of a service that is at hand, as in `clock.time`.
            ExprKind::Field(of, i) => {
                if let Ty::Service(_, comp) = program.types.get(of.ty) {
                    self.cell_in(*comp, CellId(*i));
                }
            }
            ExprKind::Call(func, ..) | ExprKind::Background(func, _) => self.runs(*func),
            ExprKind::CallMut(func, _, place, _) => {
                self.runs(*func);
                self.place(place);
            }
            ExprKind::Closure(func, _) => self.node.makes.push(func.index()),
            ExprKind::CallValue(callee, _) => self.node.called.push(callee.ty),
            ExprKind::CallTrait { of, method, .. } => {
                if let Some(func) = program.traits[*of].methods.get(*method as usize) {
                    self.runs(*func);
                }
            }
            ExprKind::CallService(service, method, _) => {
                if let Some(func) = program.services[*service].methods.get(*method as usize) {
                    self.runs(*func);
                }
            }
            ExprKind::CheckRefined(id, _) => self.runs(program.refined[*id].condition),
            _ => {}
        }
        walk_expr(self, e);
    }

    fn stmt(&mut self, s: &Stmt) {
        if let StmtKind::AssignOp(_, place, _) = &s.kind {
            self.place(place);
        }
        read::walk_stmt(self, s);
    }
}
