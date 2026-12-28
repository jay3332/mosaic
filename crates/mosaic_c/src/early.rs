//! Conditions and keys of views run before the cells of their block have a value: the pattern of a branch gives it only once the whole condition is
//! true, and the item of a key may not be there yet. The code itself knows where such a value is, but a function in it would look into the cells. So
//! functions in conditions and keys capture these values here, and belong to the block around it.
//!
//! Values that never arrive get the type of their place back.
//!
//! The guard of an arm is written together with the value of its `match`, and has locals of its own. With any, it becomes a function that gets what the
//! pattern gave.

use std::borrow::Cow;

use mosaic_base::{BitSet, Idx, Symbol};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, CompUse, Component, Expr, ExprKind, Func, FuncBody,
    FuncId, Local, LocalId, Program, Provided, ServiceId, TyId, TypeTable, View,
};

use crate::maps::HashMap;

/// Changes a program that has such functions or guards, or values that never arrive.
pub(crate) fn lower(program: Cow<'_, Program>) -> Cow<'_, Program> {
    let program = typed(program);
    let found: Vec<CompId> = (program.comps.iter_enumerated())
        .filter(|(_, comp)| {
            let mut search = Search(false);
            search.component(comp);
            search.0
        })
        .map(|(id, _)| id)
        .collect();
    if found.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    for comp in found {
        let mut component = program.comps[comp].clone();
        let mut views = Views {
            program: &mut program,
            comp,
            done: HashMap::default(),
        };
        views.component(&mut component);
        program.comps[comp] = component;
    }
    Cow::Owned(program)
}

/// A value that always stops the program has the type of that: the optimizer finds out that nothing comes of it. Here it gets the type of the place that
/// waits for it, which has to be declared.
fn typed(program: Cow<'_, Program>) -> Cow<'_, Program> {
    struct Find(bool);
    impl Visitor for Find {
        fn code(&mut self, code: &Code) {
            self.0 |= code.expr.ty == TypeTable::NEVER;
            read::walk_code(self, code);
        }
    }
    let mut find = Find(false);
    read::walk_program(&mut find, &program);
    if !find.0 {
        return program;
    }
    let mut program = program.into_owned();
    let cells = (program.comps.iter())
        .map(|comp| comp.cells.iter().map(|cell| cell.ty).collect())
        .collect();
    let contexts = program.contexts.iter().map(|context| context.ty).collect();
    let mut places = Places { cells, contexts };
    write::walk_program(&mut places, &mut program);
    Cow::Owned(program)
}

/// The types of places that get values.
struct Places {
    cells: Vec<Vec<TyId>>,
    contexts: Vec<TyId>,
}

/// Says that a value which never arrives would have this type.
fn give(code: &mut Code, ty: TyId) {
    if code.expr.ty == TypeTable::NEVER {
        code.expr.ty = ty;
    }
}

impl VisitorMut for Places {
    fn component(&mut self, comp: &mut Component) {
        for cell in &mut comp.cells.raw {
            let ty = cell.ty;
            if let CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) =
                &mut cell.kind
            {
                give(code, ty);
            }
        }
        for prop in &mut comp.props {
            if let Some(default) = &mut prop.default {
                give(default, comp.cells[prop.cell].ty);
            }
        }
        write::walk_component(self, comp);
    }

    fn view(&mut self, block: BlockId, view: &mut View) {
        if let View::ProvideContext { context, value, .. } = view {
            give(value, self.contexts[context.index()]);
        }
        write::walk_view(self, block, view);
    }

    fn comp_use(&mut self, usage: &mut CompUse) {
        for (cell, code) in &mut usage.props {
            give(code, self.cells[usage.comp.index()][cell.index()]);
        }
        write::walk_comp_use(self, usage);
    }

    fn provided(&mut self, provided: &mut Provided) {
        for (cell, code) in &mut provided.props {
            give(code, self.cells[provided.comp.index()][cell.index()]);
        }
        write::walk_provided(self, provided);
    }
}

/// Looks for a component with something to change.
struct Search(bool);

impl Visitor for Search {
    fn view(&mut self, block: BlockId, view: &View) {
        self.0 |= match view {
            View::If { cond, .. } => has_closure(cond),
            View::Match { arms, .. } => (arms.iter().filter_map(|arm| arm.guard.as_ref()))
                .any(|guard| !guard.locals.is_empty() || has_closure(guard)),
            View::For { key, .. } => key.as_ref().is_some_and(has_closure),
            _ => false,
        };
        read::walk_view(self, block, view);
    }
}

/// Changes the views of a component. The program still has the component as it was.
struct Views<'a> {
    program: &'a mut Program,
    comp: CompId,
    /// What functions that were changed capture in addition.
    done: HashMap<FuncId, Vec<CellId>>,
}

impl VisitorMut for Views<'_> {
    fn view(&mut self, block: BlockId, view: &mut View) {
        match view {
            View::If { cond, then, .. } => self.change(cond, *then, false),
            View::Match { arms, .. } => {
                for arm in arms {
                    if let Some(guard) = &mut arm.guard {
                        self.change(guard, arm.body, true);
                    }
                }
            }
            View::For {
                key: Some(key),
                body,
                ..
            } => self.change(key, *body, false),
            _ => {}
        }
        write::walk_view(self, block, view);
    }
}

fn has_closure(code: &Code) -> bool {
    struct Closures(bool);
    impl Visitor for Closures {
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(e.kind, ExprKind::Closure(..));
            read::walk_expr(self, e);
        }
    }
    let mut search = Closures(false);
    search.expr(&code.expr);
    search.0
}

impl Views<'_> {
    /// Changes a condition or key. The cells of `block` have no value yet.
    fn change(&mut self, code: &mut Code, block: BlockId, is_guard: bool) {
        let mut lift = Lift {
            program: self.program,
            comp: self.comp,
            block,
            inner: None,
            done: &mut self.done,
        };
        if !is_guard || code.locals.is_empty() {
            lift.expr(&mut code.expr);
        } else {
            lift.inner = Some(Inner {
                first: code.locals.len(),
                cells: Vec::new(),
            });
            lift.expr(&mut code.expr);
            let cells = lift.inner.take().map_or(Vec::new(), |inner| inner.cells);
            let (ty, span) = (code.expr.ty, code.expr.span);
            let mut reads = code.deps.clone();
            cells.iter().for_each(|cell| {
                reads.remove(cell.index());
            });
            let none = Expr::new(ExprKind::None, ty, span);
            let mut func = Func {
                name: Symbol::new("guard"),
                span,
                owner: Some((lift.comp, lift.around())),
                generics: Vec::new(),
                locals: std::mem::take(&mut code.locals),
                captures: 0,
                params: cells.len() as u32,
                defaults: vec![None; cells.len()],
                inout_self: false,
                ret: ty,
                is_async: false,
                needs: needs(lift.program, &code.expr),
                body: FuncBody::Expr(std::mem::replace(&mut code.expr, none)),
                reads,
                writes: BitSet::new(),
                is_pure: false,
            };
            lift.insert_locals(&mut func, 0, &cells);
            let id = lift.program.funcs.push(func);
            let args = (cells.iter()).map(|cell| lift.value(*cell, span)).collect();
            code.expr.kind = ExprKind::Call(id, Vec::new(), args);
        }
    }
}

/// The services that an expression uses, directly or through calls.
fn needs(program: &Program, e: &Expr) -> Vec<ServiceId> {
    struct Services<'p>(&'p Program, Vec<ServiceId>);
    impl Visitor for Services<'_> {
        fn service_id(&mut self, id: &ServiceId) {
            self.1.push(*id);
        }
        fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
            self.1.extend(&self.0.funcs[*id].needs);
        }
    }
    let mut search = Services(program, Vec::new());
    search.expr(e);
    search.1.sort();
    search.1.dedup();
    search.1
}

/// The function that is being changed.
struct Inner {
    /// How many locals it had. The new ones are numbered from there until it is done.
    first: usize,
    /// The cells that it needs the values of.
    cells: Vec<CellId>,
}

struct Lift<'a> {
    program: &'a mut Program,
    comp: CompId,
    /// The block whose cells have no value yet.
    block: BlockId,
    /// None in the code of the view, which knows where the values are.
    inner: Option<Inner>,
    /// What functions that were changed capture in addition.
    done: &'a mut HashMap<FuncId, Vec<CellId>>,
}

impl Lift<'_> {
    /// The block around the one whose cells have no value yet.
    fn around(&self) -> BlockId {
        let blocks = &self.program.comps[self.comp].blocks;
        blocks[self.block].parent.unwrap_or(self.block)
    }

    fn value(&self, cell: CellId, span: mosaic_base::Span) -> Expr {
        let ty = self.program.comps[self.comp].cells[cell].ty;
        Expr::new(ExprKind::Cell(cell), ty, span)
    }

    /// Lets a function capture the values. Gives the cells that they are from.
    fn function(&mut self, id: FuncId) -> Vec<CellId> {
        if let Some(cells) = self.done.get(&id) {
            return cells.clone();
        }
        let FuncBody::Expr(mut body) = self.program.funcs[id].body.clone() else {
            return Vec::new();
        };
        let outside = self.inner.replace(Inner {
            first: self.program.funcs[id].locals.len(),
            cells: Vec::new(),
        });
        self.expr(&mut body);
        let inner = std::mem::replace(&mut self.inner, outside);
        let cells = inner.map_or(Vec::new(), |inner| inner.cells);
        let mut func = self.program.funcs[id].clone();
        func.body = FuncBody::Expr(body);
        cells.iter().for_each(|cell| {
            func.reads.remove(cell.index());
        });
        if func.owner == Some((self.comp, self.block)) {
            func.owner = Some((self.comp, self.around()));
        }
        let at = func.captures;
        self.insert_locals(&mut func, at, &cells);
        func.captures += cells.len() as u32;
        self.program.funcs[id] = func;
        self.done.insert(id, cells.clone());
        cells
    }

    /// Makes room for the values of `cells` from local `at` on. The body has them behind all others.
    fn insert_locals(&self, func: &mut Func, at: u32, cells: &[CellId]) {
        struct Renumber {
            at: u32,
            first: u32,
            more: u32,
        }
        impl VisitorMut for Renumber {
            fn local(&mut self, id: &mut LocalId) {
                if id.0 >= self.first {
                    id.0 = id.0 - self.first + self.at;
                } else if id.0 >= self.at {
                    id.0 += self.more;
                }
            }
            // It has locals of its own.
            fn code(&mut self, _: &mut Code) {}
        }
        if cells.is_empty() {
            return;
        }
        let comp = &self.program.comps[self.comp];
        let new = cells.iter().map(|cell| Local {
            name: comp.cells[*cell].name,
            ty: comp.cells[*cell].ty,
            mutable: false,
            span: comp.cells[*cell].span,
        });
        let mut renumber = Renumber {
            at,
            first: func.locals.len() as u32,
            more: cells.len() as u32,
        };
        if let FuncBody::Expr(body) = &mut func.body {
            renumber.expr(body);
        }
        let at = at as usize;
        func.locals.raw.splice(at..at, new);
    }
}

impl VisitorMut for Lift<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let (comp, block) = (self.comp, self.block);
        match &mut e.kind {
            ExprKind::Cell(cell) => {
                let blocks = &self.program.comps[comp].blocks;
                if let Some(inner) = &mut self.inner
                    && blocks[block].params.contains(cell)
                {
                    let known = inner.cells.iter().position(|c| c == cell);
                    let n = known.unwrap_or_else(|| {
                        inner.cells.push(*cell);
                        inner.cells.len() - 1
                    });
                    e.kind = ExprKind::Local(LocalId((inner.first + n) as u32));
                }
            }
            ExprKind::Closure(func, captures) => {
                if self.program.funcs[*func].owner.map(|(of, _)| of) != Some(comp) {
                    return;
                }
                for cell in self.function(*func) {
                    let mut value = self.value(cell, e.span);
                    self.expr(&mut value);
                    captures.push(value);
                }
            }
            _ => {}
        }
    }

    // Views that a function makes have codes with cells of another component.
    fn code(&mut self, _: &mut Code) {}
}
