//! A program in a world that does what it is told: every service gives the answers of a plan, and somebody looks at the cells of components.
//!
//! The program itself stays as it is. Services get other implementations, whose functions ask the world whether to answer at once. Every
//! component gets a `watch` that shows its cells to the world whenever they change.

use std::collections::HashMap;

use mosaic_abi::PropId;
use mosaic_base::{BitSet, IndexVec, Span, Symbol};
use mosaic_ir::builder::{if_else, make};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{
    Attr, Block, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Component,
    ContextId, Expr, ExprKind, Extern, ExternFunc, ExternId, Func, FuncBody, FuncId, Implements,
    Local, LocalId, Node, Program, ServiceId, Ty, TyId, TypeTable, ViewKind, Watch,
};

/// Asks whether a function of a service answers at once. The number of the function follows.
pub(super) const ASKS: &str = "asks ";
/// The answer that is there at once.
pub(super) const GIVES: &str = "gives ";
/// The answer that comes later.
pub(super) const LATER: &str = "later ";
/// The value of a context.
pub(super) const CONTEXT: &str = "context ";
/// The value of a cell of a service: its number, and that of the cell.
pub(super) const CELL: &str = "cell ";
/// Shows the cells of an instance. The number of the component follows. The first argument is what [`NUMBER`] gave the instance.
pub(super) const SHOW: &str = "show ";
/// Gives each instance another number, in the order in which they are made.
pub(super) const NUMBER: &str = "number";

/// The service that only gives the time. It stays as it is.
const CLOCK: &str = "clock";

/// The cells of a component that code changes, and which the world is shown.
pub(super) fn own_cells(comp: &Component) -> Vec<CellId> {
    let is_own = |kind: &CellKind| {
        matches!(
            kind,
            CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_)
        )
    };
    let all = comp.cells.iter_enumerated();
    let own = all.filter(|(_, cell)| cell.block.is_none() && is_own(&cell.kind));
    own.map(|(id, _)| id).collect()
}

/// Puts a program into such a world. `contexts` get other values than their defaults.
pub(super) fn in_world(program: &Program, contexts: &[ContextId]) -> Program {
    let mut world = World {
        program: program.clone(),
        library: ExternId(program.externs.len() as u32),
    };
    world.program.externs.push(Extern {
        lang: "rust".into(),
        source: "world".into(),
        options: Vec::new(),
        funcs: Vec::new(),
        span: Span::default(),
    });
    for service in world
        .program
        .services
        .iter_enumerated()
        .map(|(id, _)| id)
        .collect::<Vec<_>>()
    {
        world.service(service);
    }
    for id in contexts.iter().copied() {
        let ty = world.program.contexts[id].ty;
        let func = world.outside(format!("{CONTEXT}{}", id.0), &[], ty, false);
        world.program.contexts[id].default = Code::constant(call(func, Vec::new(), ty));
    }
    let number = world.outside(NUMBER.into(), &[], TypeTable::INT, false);
    for comp in (0..program.comps.len()).map(|index| CompId(index as u32)) {
        if program.comps[comp].implements.is_none() {
            world.show(comp, number);
        }
    }
    let comps = world.program.comps.iter();
    let mut marker = Marker {
        names: comps.map(|comp| comp.name).collect(),
        comp: 0,
        prefix: String::new(),
        counts: HashMap::new(),
    };
    write::walk_program(&mut marker, &mut world.program);
    for comp in &mut world.program.comps.raw {
        // Nobody needs them, and they are about things that only a proof knows.
        comp.specs.clear();
    }
    mosaic_ir::effects::compute(&mut world.program);
    world.program
}

/// How a view of a component is marked. `name` is what [`crate::scene::Names`] calls it.
pub(super) fn mark(comp: CompId, name: &str) -> String {
    format!("{}:{name}", comp.0)
}

fn call(func: FuncId, args: Vec<Expr>, ty: TyId) -> Expr {
    make(ExprKind::Call(func, Vec::new(), args), ty)
}

struct World {
    program: Program,
    library: ExternId,
}

impl World {
    /// Declares a function that the world implements.
    fn outside(&mut self, name: String, params: &[TyId], ret: TyId, is_async: bool) -> FuncId {
        let library = &mut self.program.externs[self.library].funcs;
        let body = FuncBody::Extern(self.library, library.len() as u32);
        let func = self
            .program
            .funcs
            .push(func(&name, params, ret, is_async, body, None));
        library.push(ExternFunc {
            func,
            foreign: None,
            outs: Vec::new(),
            memory: Vec::new(),
            keeps: Vec::new(),
            is_const: false,
        });
        func
    }

    /// Gives a service an implementation that asks the world.
    fn service(&mut self, id: ServiceId) {
        let service = self.program.services[id].clone();
        let is_clock = service.is_library && service.name.as_str() == CLOCK;
        if is_clock && service.default.is_some() {
            return;
        }
        let comp = self.program.comps.next_id();
        let mut methods = Vec::new();
        for method in &service.methods {
            let interface = &self.program.funcs[*method];
            let first = interface.captures as usize;
            let params = interface.locals.iter().skip(first);
            let params = params.take(interface.params as usize);
            let params: Vec<TyId> = params.map(|local| local.ty).collect();
            let (name, ret, is_async) = (interface.name, interface.ret, interface.is_async);
            let body = if is_clock {
                let name = name.as_str().rsplit('.').next().unwrap_or_default();
                FuncBody::Intrinsic(format!("{CLOCK}.{name}").as_str().into())
            } else {
                FuncBody::Expr(self.method(*method, &params, ret, is_async))
            };
            let func = func(
                name.as_str(),
                &params,
                ret,
                is_async,
                body,
                Some((comp, BlockId(0))),
            );
            methods.push(self.program.funcs.push(func));
        }
        let mut cells = IndexVec::new();
        for (index, (name, ty)) in service.cells.iter().enumerate() {
            let value = self.outside(format!("{CELL}{} {index}", id.0), &[], *ty, false);
            cells.push(Cell {
                name: *name,
                ty: *ty,
                kind: CellKind::State(Code::constant(call(value, Vec::new(), *ty))),
                block: None,
                span: Span::default(),
            });
        }
        let implements = Implements {
            service: id,
            methods,
            cells: (0..service.cells.len() as u32).map(CellId).collect(),
        };
        self.program.comps.push(Component {
            name: service.name,
            path: format!("world.{}", service.name).as_str().into(),
            kind: CompKind::Service,
            shows: ViewKind::Flat,
            pixel: None,
            exported: false,
            generics: Vec::new(),
            cells,
            props: Vec::new(),
            events: Vec::new(),
            consumes: Vec::new(),
            funcs: Vec::new(),
            watches: Vec::new(),
            mounts: Vec::new(),
            page: Vec::new(),
            blocks: [Block {
                parent: None,
                params: Vec::new(),
                lets: Vec::new(),
                views: Vec::new(),
            }]
            .into_iter()
            .collect(),
            implements: Some(implements),
            specs: Vec::new(),
            uses_size: None,
            kept: BitSet::new(),
            span: Span::default(),
        });
        self.program.services[id].default = Some(comp);
    }

    /// What a function of a service does: `if asks(…) { gives() } else { await later() }`.
    fn method(&mut self, of: FuncId, params: &[TyId], ret: TyId, is_async: bool) -> Expr {
        let args = params.iter().enumerate();
        let args = args.map(|(i, ty)| make(ExprKind::Local(LocalId(i as u32)), *ty));
        let args: Vec<Expr> = args.collect();
        let asks = self.outside(format!("{ASKS}{}", of.0), params, TypeTable::BOOL, false);
        let gives = self.outside(format!("{GIVES}{}", of.0), &[], ret, false);
        let asks = call(asks, args, TypeTable::BOOL);
        let gives = call(gives, Vec::new(), ret);
        if !is_async {
            // It is there at once in any case.
            return if_else(asks, gives.clone(), gives);
        }
        let later = self.outside(format!("{LATER}{}", of.0), &[], ret, true);
        let task = self.program.types.intern(Ty::Task(ret));
        let later = make(
            ExprKind::Await(Box::new(call(later, Vec::new(), task))),
            ret,
        );
        if_else(asks, gives, later)
    }

    /// Lets the world see the cells of a component whenever they change.
    fn show(&mut self, comp: CompId, number: FuncId) {
        let mut cells = own_cells(&self.program.comps[comp]);
        cells.insert(
            0,
            self.program.comps[comp].cells.push(Cell {
                name: NUMBER.into(),
                ty: TypeTable::INT,
                kind: CellKind::State(Code::constant(call(number, Vec::new(), TypeTable::INT))),
                block: None,
                span: Span::default(),
            }),
        );
        let types: Vec<TyId> = {
            let all = &self.program.comps[comp].cells;
            cells.iter().map(|id| all[*id].ty).collect()
        };
        let show = self.outside(format!("{SHOW}{}", comp.0), &types, TypeTable::BOOL, false);
        let args = cells.iter().zip(&types);
        let args = args
            .map(|(id, ty)| make(ExprKind::Cell(*id), *ty))
            .collect();
        let nothing = make(ExprKind::Block(Vec::new(), None), TypeTable::VOID);
        let func = self.program.funcs.push(func(
            "shown",
            &[],
            TypeTable::VOID,
            true,
            FuncBody::Expr(nothing),
            Some((comp, BlockId(0))),
        ));
        // It comes last, so that nothing else changes places.
        self.program.comps[comp].watches.push(Watch {
            value: Code::constant(call(show, args, TypeTable::BOOL)),
            func,
        });
    }
}

fn func(
    name: &str,
    params: &[TyId],
    ret: TyId,
    is_async: bool,
    body: FuncBody,
    owner: Option<(CompId, BlockId)>,
) -> Func {
    let locals = params.iter().enumerate().map(|(index, ty)| Local {
        name: format!("p{index}").as_str().into(),
        ty: *ty,
        mutable: false,
        span: Span::default(),
    });
    Func {
        name: name.into(),
        span: Span::default(),
        owner,
        generics: Vec::new(),
        locals: locals.collect(),
        captures: 0,
        params: params.len() as u32,
        defaults: Vec::new(),
        inout_self: false,
        ret,
        is_async,
        body,
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: false,
    }
}

/// Marks every view with its place in the program, in a property that nothing but assistive technology looks at. It counts like
/// [`crate::scene::Names`].
struct Marker {
    /// The names of all components.
    names: Vec<Symbol>,
    comp: u32,
    prefix: String,
    counts: HashMap<Symbol, u32>,
}

impl Marker {
    fn count(&mut self, what: Symbol) -> u32 {
        let count = self.counts.entry(what).or_default();
        *count += 1;
        *count
    }
}

impl VisitorMut for Marker {
    fn component(&mut self, comp: &mut Component) {
        self.counts.clear();
        self.prefix.clear();
        write::walk_component(self, comp);
        self.comp += 1;
    }

    fn func(&mut self, func: &mut Func) {
        self.counts.clear();
        self.prefix = format!("{}.", func.name);
        write::walk_func(self, func);
        self.prefix.clear();
    }

    fn node(&mut self, block: BlockId, node: &mut Node) {
        let kind = node.kind.name();
        let count = self.count(kind.into());
        let name = format!("{}{kind}#{count}", self.prefix);
        let mark = mark(CompId(self.comp), &name);
        node.attrs.retain(|attr| attr.prop != PropId::Hint);
        for rule in &mut node.rules {
            rule.attrs.retain(|attr| attr.prop != PropId::Hint);
        }
        node.attrs.push(Attr {
            prop: PropId::Hint,
            value: Code::constant(mosaic_ir::builder::string(&mark)),
        });
        write::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &mut CompUse) {
        // It can have the name of a view.
        self.count(self.names[usage.comp.0 as usize]);
        usage.outer.retain(|attr| attr.prop != PropId::Hint);
        for rule in &mut usage.outer_rules {
            rule.attrs.retain(|attr| attr.prop != PropId::Hint);
        }
        write::walk_comp_use(self, usage);
    }
}
