//! Work in the background becomes the call of an async function of the library that gets a function value, as `list.map_async` does. So the rest of the
//! generator has nothing else to know.
//!
//! A work runs on another thread if [`apart`] says so. All others run in place, which gives the same.

use std::borrow::Cow;
use std::collections::BTreeMap;

use mosaic_base::{BitSet, Symbol};
use mosaic_ir::pieces::{self, Cut};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, GlobalId, Local, Program, Ty, TyId};

use crate::context::{Cx, Options};
use crate::maps::{HashMap, HashSet};
use crate::target::System;

/// The function: `async func in_background<T>(work: () -> T) -> T`.
pub(crate) const WORK: &str = "in_background";

/// Changes a program that has works. What is [known](ExprKind::Known) of a cell is nothing: then the work finds it out itself.
pub(crate) fn lower<'p>(program: Cow<'p, Program>, options: &Options) -> Cow<'p, Program> {
    let mut found = Search(Vec::new());
    read::walk_program(&mut found, &program);
    if found.0.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    let works = (found.0.iter())
        .filter_map(|e| match e.kind {
            ExprKind::Background(func, _) => Some(func),
            _ => None,
        })
        .collect();
    let mut funcs = BTreeMap::new();
    for e in found.0 {
        let Ty::Task(ret) = *program.types.get(e.ty) else {
            continue;
        };
        funcs.entry(e.ty).or_insert_with(|| {
            let work = program.types.intern(Ty::Func {
                is_async: false,
                params: Vec::new(),
                ret,
            });
            (program.funcs.push(function(&e, work, ret)), work, ret)
        });
    }
    write::walk_program(&mut Lower(funcs), &mut program);
    if has_threads(options) {
        pieces::cut(&mut program, works, Cut::Nested, options.cut_all);
    }
    Cow::Owned(program)
}

fn function(e: &Expr, work: TyId, ret: TyId) -> Func {
    let param = Local {
        name: Symbol::new("work"),
        ty: work,
        mutable: false,
        span: e.span,
    };
    Func {
        name: Symbol::new(WORK),
        span: e.span,
        owner: None,
        generics: Vec::new(),
        locals: [param].into_iter().collect(),
        captures: 0,
        params: 1,
        defaults: vec![None],
        inout_self: false,
        ret,
        is_async: true,
        body: FuncBody::Intrinsic(Symbol::new(WORK)),
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: false,
    }
}

/// The works of a program, without what they capture.
struct Search(Vec<Expr>);

impl Visitor for Search {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Background(func, _) = e.kind {
            let kind = ExprKind::Background(func, Vec::new());
            self.0.push(Expr::new(kind, e.ty, e.span));
        }
        read::walk_expr(self, e);
    }
}

/// For each type of a task, the function, its parameter and its result.
struct Lower(BTreeMap<TyId, (FuncId, TyId, TyId)>);

impl VisitorMut for Lower {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        match &mut e.kind {
            ExprKind::Background(func, captures) => {
                let Some((call, ty, ret)) = self.0.get(&e.ty) else {
                    return;
                };
                let work = ExprKind::Closure(*func, std::mem::take(captures));
                let work = Expr::new(work, *ty, e.span);
                e.kind = ExprKind::Call(*call, vec![*ret], vec![work]);
            }
            ExprKind::Known(_) => e.kind = ExprKind::None,
            _ => {}
        }
    }
}

/// Whether works can run on other threads at all.
fn has_threads(options: &Options) -> bool {
    let has_none = matches!(options.target.system, System::Wasm | System::Device) || options.page;
    !options.tests && !has_none && options.library.is_none()
}

/// The works that run on another thread, by the functions that do them: what goes in and comes out is data, and everything that they reach is made for
/// several threads. Tests run them in place, so that they are the same each time.
/// Also gives all functions that they reach.
pub(crate) fn apart(cx: &Cx) -> (HashMap<FuncId, Work>, HashSet<FuncId>) {
    let (mut all, mut reached) = (HashMap::default(), HashSet::default());
    if !has_threads(cx.options) {
        return (all, reached);
    }
    let mut works = Works {
        program: cx.program,
        name: WORK,
        found: Vec::new(),
    };
    read::walk_program(&mut works, cx.program);
    for func in works.found {
        let f = &cx.program.funcs[func];
        let mut captures = f.locals.iter().take(f.captures as usize);
        if cx.can_come_out(f.ret)
            && captures.all(|local| cx.can_go_in(local.ty))
            && let Some((work, funcs)) = can_be_apart(cx, func)
        {
            all.insert(func, work);
            reached.extend(funcs);
        }
    }
    (all, reached)
}

/// The loops that several threads do together, by the functions that do a piece: those that only compute, with nothing but data.
pub(crate) fn pieces(cx: &Cx) -> HashSet<FuncId> {
    if cx.apart.is_empty() {
        return HashSet::default();
    }
    let mut pieces = Works {
        program: cx.program,
        name: pieces::DO,
        found: Vec::new(),
    };
    read::walk_program(&mut pieces, cx.program);
    (pieces.found.into_iter())
        .filter(|func| {
            cx.is_data(cx.program.funcs[*func].ret)
                && can_be_shared(cx, *func)
                && can_be_apart(cx, *func).is_some_and(|(work, _)| work.apart == Apart::Computes)
        })
        .collect()
}

/// Whether several threads can call a function value at the same time, by what it captures. Other function values say it when the program runs.
/// Everything that a work calls is made for threads, except that a handle only does one thing at a time.
pub(crate) fn can_be_shared(cx: &Cx, func: FuncId) -> bool {
    let f = &cx.program.funcs[func];
    let calls = (cx.apart.values()).any(|work| work.apart == Apart::Calls);
    let mut captures = f.locals.iter().take(f.captures as usize);
    cx.in_works.contains(&func)
        && !f.is_async
        && !cx.has_instance(func)
        && captures.all(|local| cx.is_data(local.ty) || !calls && cx.layouts.is_function(local.ty))
}

/// A work that runs on another thread.
pub(crate) struct Work {
    pub apart: Apart,
    /// The constants that it reaches and that are made when they are needed first: that happens before it begins, on the thread of the window. Otherwise
    /// two works could make one at the same time, and one that is left would take it along.
    pub constants: Vec<GlobalId>,
}

/// How a work runs on another thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Apart {
    /// It only computes.
    Computes,
    /// It can call functions of C.
    Calls,
}

/// The functions that are given last to the one with this name.
struct Works<'p> {
    program: &'p Program,
    name: &'static str,
    found: Vec<FuncId>,
}

impl Visitor for Works<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Call(func, _, args) = &e.kind
            && matches!(&self.program.funcs[*func].body, FuncBody::Intrinsic(name) if name.as_str() == self.name)
            && let Some(work) = args.last()
            && let ExprKind::Closure(func, _) = &work.kind
        {
            self.found.push(*func);
        }
        read::walk_expr(self, e);
    }
}

/// By what it reaches, which this gives too.
fn can_be_apart(cx: &Cx, work: FuncId) -> Option<(Work, HashSet<FuncId>)> {
    if cx.has_instance(work) {
        return None;
    }
    let mut reach = Reach {
        cx,
        waiting: vec![work],
        funcs: HashSet::default(),
        globals: HashSet::default(),
        is_free: true,
        calls: false,
    };
    while let Some(func) = reach.waiting.pop() {
        if reach.funcs.insert(func) {
            reach.function(func);
        }
        if !reach.is_free {
            return None;
        }
    }
    let apart = if reach.calls {
        Apart::Calls
    } else {
        Apart::Computes
    };
    let mut constants: Vec<GlobalId> = (reach.globals.into_iter())
        .filter(|id| cx.is_made_later(*id))
        .collect();
    constants.sort_unstable();
    Some((Work { apart, constants }, reach.funcs))
}

/// Everything that a work can call.
struct Reach<'c, 'p> {
    cx: &'c Cx<'p>,
    waiting: Vec<FuncId>,
    funcs: HashSet<FuncId>,
    globals: HashSet<GlobalId>,
    is_free: bool,
    /// Foreign functions.
    calls: bool,
}

impl Reach<'_, '_> {
    fn function(&mut self, func: FuncId) {
        let program = self.cx.program;
        let f = &program.funcs[func];
        match &f.body {
            FuncBody::Expr(_) => read::walk_func(self, f),
            FuncBody::Kernel(kernel) => {
                let kernel = &program.kernels[*kernel];
                self.waiting.push(kernel.reference);
                self.waiting
                    .extend(kernel.impls.iter().map(|(_, func)| *func));
            }
            // What belongs to the window is known to its thread alone.
            FuncBody::Intrinsic(name) => {
                let name = name.as_str();
                let of_window = [
                    "canvas.",
                    "clipboard.",
                    "clock.",
                    "files.",
                    "focus.",
                    "haptics.",
                    "http.",
                    "image.",
                    "layer.",
                    "locale.",
                    "location.",
                    "log.",
                    "notifications.",
                    "random.",
                    "router.",
                    "share.",
                    "speech.",
                    "storage.",
                    "system.",
                    "theme.",
                    "window.",
                ];
                self.is_free &=
                    name != WORK && !of_window.iter().any(|start| name.starts_with(start));
            }
            // A function that C gets can come back to the thread of the program later.
            FuncBody::Extern(of, _) => {
                let gives_functions = (f.locals.iter())
                    .any(|local| matches!(program.types.get(local.ty), Ty::Func { .. }));
                // What C keeps for a handle belongs to the program, too, and a function that it kept is called by others.
                let keeps = (program.externs.iter())
                    .flat_map(|of| &of.funcs)
                    .any(|func| func.keeps.contains(&true));
                self.calls = true;
                self.is_free &=
                    program.externs[*of].lang.as_str() == "c" && !gives_functions && !keeps;
            }
            FuncBody::None => self.is_free = false,
        }
    }
}

impl Visitor for Reach<'_, '_> {
    fn expr(&mut self, e: &Expr) {
        use ExprKind as E;
        self.is_free &= !matches!(
            e.kind,
            E::CallService(..) | E::ServiceCell(..) | E::Background(..) | E::CallTrait { .. }
        ) && self.cx.is_known_everywhere(e.ty);
        read::walk_expr(self, e);
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.waiting.push(*id);
    }

    fn global_id(&mut self, id: &GlobalId) {
        if self.globals.insert(*id) {
            self.code(&self.cx.program.globals[*id].value);
        }
    }
}
