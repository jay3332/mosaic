//! Loops of works that several threads or web workers can do together: those that only add to a list, such as what is left of `map`, `filter`, `compact_map` and
//! `flat_map` when they were put in place. What the loop does for a part of the items becomes a function, and the program asks `mos_may_split` each
//! time whether that is worth it:
//!
//! ```text
//! if pieces.may(0, xs.count, true) { out = out.concat(pieces.do(0, xs.count, true, piece)) } else { for x in xs { … out.push(…) … } }
//! ```
//!
//! The result, what is printed, and which stop is the first are the same in both ways.

use std::collections::{HashMap, HashSet};

use mosaic_base::index::IndexVec;
use mosaic_base::{BitSet, Span, Symbol};

use crate::visit::{Visitor, VisitorMut, read, write};
use crate::{
    BinaryOp, Const, Expr, ExprKind, Func, FuncBody, FuncId, Iter, Local, LocalId, Pattern, Place,
    PlaceRoot, Program, Stmt, StmtKind, Ty, TyId, TypeTable,
};

/// The name of the function that asks. The number of the function for a piece follows.
pub const MAY: &str = "pieces.may.";
/// The function that does the loop.
pub const DO: &str = "pieces.do";
/// The name of a function for a piece of a list that is all that a work gives. Only [`Cut::Outer`] says so.
pub const WHOLE: &str = "whole_piece";

/// Which loops are cut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cut {
    /// Up to two inside of each other. Each is there twice.
    Nested,
    /// Only those that are in no other loop of the works and of what they call outside of loops.
    Outer,
}

impl Cut {
    const fn deepest(self) -> u32 {
        match self {
            Self::Nested => 2,
            Self::Outer => 1,
        }
    }
}

/// Cuts the loops of everything that `works` can call. `all`: also those that do little for each item.
pub fn cut(program: &mut Program, works: Vec<FuncId>, which: Cut, all: bool) {
    let own: HashSet<FuncId> = works.iter().copied().collect();
    let mut library = Library::default();
    // How many loops around a function for a piece were cut. The others aren't here.
    let mut depths: HashMap<FuncId, u32> = HashMap::default();
    let mut waiting = works;
    let mut seen: HashSet<FuncId> = HashSet::new();
    while let Some(func) = waiting.pop() {
        if !seen.insert(func) {
            continue;
        }
        let f = &mut program.funcs[func];
        if f.is_async || !matches!(f.body, FuncBody::Expr(_)) {
            continue;
        }
        let FuncBody::Expr(mut body) = std::mem::replace(&mut f.body, FuncBody::None) else {
            continue;
        };
        let locals = std::mem::take(&mut f.locals);
        let mut cutter = Cutter {
            program,
            library: &mut library,
            all,
            which,
            whole: None,
            locals,
            depth: depths.get(&func).copied().unwrap_or(0),
            made: Vec::new(),
        };
        if which == Cut::Outer && own.contains(&func) {
            cutter.whole = only_list(&body);
        }
        match &mut body.kind {
            // The loop of a piece is cut already.
            ExprKind::Block(stmts, _) if cutter.depth > 0 => {
                for stmt in stmts {
                    write::walk_stmt(&mut cutter, stmt);
                }
            }
            _ => cutter.expr(&mut body),
        }
        let Cutter { locals, made, .. } = cutter;
        let mut calls = Calls(Vec::new(), which);
        calls.expr(&body);
        depths.extend(made);
        waiting.extend(calls.0);
        let f = &mut program.funcs[func];
        (f.body, f.locals) = (FuncBody::Expr(body), locals);
    }
}

/// The list that a function makes with its last loop and gives, if it does nothing else with it.
fn only_list(body: &Expr) -> Option<LocalId> {
    let ExprKind::Block(stmts, last) = &body.kind else {
        return None;
    };
    let (stmts, out) = match (last, stmts.split_last()) {
        (Some(last), _) if let ExprKind::Local(id) = last.kind => (&stmts[..], id),
        (None, Some((last, rest)))
            if let StmtKind::Return(Some(e)) = &last.kind
                && let ExprKind::Local(id) = e.kind =>
        {
            (rest, id)
        }
        (Some(last), _) if stmts.is_empty() => return only_list(last),
        _ => return None,
    };
    let (last, rest) = stmts.split_last()?;
    let (mut made, mut others) = (false, Uses(out, 0));
    for stmt in rest {
        match &stmt.kind {
            StmtKind::Let(id, value) if *id == out => {
                made = matches!(&value.kind, ExprKind::List(items) if items.is_empty());
            }
            _ => others.stmt(stmt),
        }
    }
    (made && others.1 == 0 && matches!(last.kind, StmtKind::For { .. })).then_some(out)
}

/// Counts where a local is used.
struct Uses(LocalId, u32);

impl Visitor for Uses {
    fn local(&mut self, id: &LocalId) {
        self.1 += u32::from(*id == self.0);
    }
}

/// What is called, for [`Cut::Outer`] only outside of loops.
struct Calls(Vec<FuncId>, Cut);

impl Visitor for Calls {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.0.push(*id);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if self.1 == Cut::Nested || !is_loop(stmt) {
            read::walk_stmt(self, stmt);
        }
    }

    fn expr(&mut self, e: &Expr) {
        if self.1 == Cut::Nested || !matches!(e.kind, ExprKind::Closure(..)) {
            read::walk_expr(self, e);
        }
    }
}

const fn is_loop(stmt: &Stmt) -> bool {
    matches!(stmt.kind, StmtKind::For { .. } | StmtKind::While(..))
}

/// Functions for lists that this needs, by their name and type.
#[derive(Default)]
struct Library(HashMap<(&'static str, TyId), FuncId>);

impl Library {
    fn function(
        &mut self,
        program: &mut Program,
        name: &'static str,
        params: &[TyId],
        ret: TyId,
    ) -> FuncId {
        *self.0.entry((name, params[0])).or_insert_with(|| {
            let locals = params.iter().map(|ty| local("x", *ty, false));
            let func = function(name, locals.collect(), 0, params.len(), ret);
            program.funcs.push(Func {
                is_pure: true,
                body: FuncBody::Intrinsic(Symbol::new(name)),
                ..func
            })
        })
    }
}

fn local(name: &str, ty: TyId, mutable: bool) -> Local {
    Local {
        name: Symbol::new(name),
        ty,
        mutable,
        span: Span::default(),
    }
}

fn function(
    name: &str,
    locals: IndexVec<LocalId, Local>,
    captures: usize,
    params: usize,
    ret: TyId,
) -> Func {
    Func {
        name: Symbol::new(name),
        span: Span::default(),
        owner: None,
        generics: Vec::new(),
        locals,
        captures: captures as u32,
        params: params as u32,
        defaults: vec![None; params],
        inout_self: false,
        ret,
        is_async: false,
        body: FuncBody::None,
        needs: Vec::new(),
        reads: BitSet::new(),
        writes: BitSet::new(),
        is_pure: false,
    }
}

struct Cutter<'a> {
    program: &'a mut Program,
    library: &'a mut Library,
    all: bool,
    which: Cut,
    /// See [`only_list`].
    whole: Option<LocalId>,
    /// Those of the function.
    locals: IndexVec<LocalId, Local>,
    /// How many loops around this were cut.
    depth: u32,
    /// The functions for pieces, which can have more loops.
    made: Vec<(FuncId, u32)>,
}

impl VisitorMut for Cutter<'_> {
    fn stmt(&mut self, stmt: &mut Stmt) {
        if self.depth < self.which.deepest()
            && let StmtKind::For {
                pattern,
                iter,
                body,
            } = &stmt.kind
            && let Some((out, used)) = self.only_adds(pattern, body)
            && self.goes_through(iter)
        {
            self.replace(stmt, out, &used);
            return;
        }
        if self.which == Cut::Nested || !is_loop(stmt) {
            write::walk_stmt(self, stmt);
        }
    }
}

const INT: TyId = TypeTable::INT;

fn int(value: i128, span: Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Int(value)), INT, span)
}

impl Cutter<'_> {
    fn goes_through(&self, iter: &Iter) -> bool {
        match iter {
            Iter::Value(list) => matches!(self.program.types.get(list.ty), Ty::List(_)),
            Iter::Range { start, end, .. } => start.ty == INT && end.ty == INT,
        }
    }

    /// The list that a loop adds to, and what else it reads from outside, if it does nothing more.
    fn only_adds(&self, pattern: &Pattern, body: &Expr) -> Option<(LocalId, Vec<LocalId>)> {
        let mut look = Look {
            program: self.program,
            inside: HashSet::default(),
            used: Vec::new(),
            out: None,
            is_fine: true,
            is_long: self.all,
            names: false,
            loops: 0,
        };
        look.pattern(pattern);
        look.expr(body);
        let out = look.out?;
        let is_list = matches!(self.program.types.get(self.locals[out].ty), Ty::List(_));
        (look.is_fine && look.is_long && is_list && !look.used.contains(&out))
            .then_some((out, look.used))
    }

    fn read(&self, id: LocalId, span: Span) -> Expr {
        Expr::new(ExprKind::Local(id), self.locals[id].ty, span)
    }

    fn replace(&mut self, stmt: &mut Stmt, out: LocalId, used: &[LocalId]) {
        let span = stmt.span;
        let void = |kind| Expr::new(kind, TypeTable::VOID, span);
        let statement = |kind| Stmt { kind, span };
        let place = std::mem::replace(&mut stmt.kind, StmtKind::Continue);
        let StmtKind::For {
            pattern,
            iter,
            mut body,
        } = place
        else {
            unreachable!("the caller has looked");
        };
        let mut all = Vec::new();
        let mut keep = |this: &mut Self, name: &str, value: Expr| {
            let id = this.locals.push(local(name, value.ty, false));
            all.push(statement(StmtKind::Let(id, value)));
            id
        };
        // Which items there are, for both ways.
        let (iter, list, first, last, exclusive) = match iter {
            Iter::Value(value) => {
                let id = match value.kind {
                    ExprKind::Local(id) if !self.locals[id].mutable => id,
                    _ => keep(self, "all", value),
                };
                let ty = self.locals[id].ty;
                let count = self
                    .library
                    .function(self.program, "list.count", &[ty], INT);
                let count = ExprKind::Call(count, Vec::new(), vec![self.read(id, span)]);
                (
                    Iter::Value(self.read(id, span)),
                    Some(id),
                    int(0, span),
                    Expr::new(count, INT, span),
                    true,
                )
            }
            Iter::Range {
                start,
                end,
                exclusive,
            } => {
                let (start, end) = (keep(self, "first", start), keep(self, "last", end));
                let (start, end) = (self.read(start, span), self.read(end, span));
                let iter = Iter::Range {
                    start: start.clone(),
                    end: end.clone(),
                    exclusive,
                };
                (iter, None, start, end, exclusive)
            }
        };
        let out_ty = self.locals[out].ty;
        let piece = self.piece(&pattern, &body, out, used, list);
        self.made.push((piece, self.depth + 1));

        let truth = Expr::new(
            ExprKind::Const(Const::Bool(exclusive)),
            TypeTable::BOOL,
            span,
        );
        let mut asks = vec![first, last, truth];
        let types = [INT, INT, TypeTable::BOOL].map(|ty| local("x", ty, false));
        let may = Func {
            body: FuncBody::Intrinsic(Symbol::new(&format!("{MAY}{}", piece.0))),
            ..function(
                "may_split",
                types.iter().cloned().collect(),
                0,
                3,
                TypeTable::BOOL,
            )
        };
        let may = self.program.funcs.push(may);
        let may = ExprKind::Call(may, Vec::new(), asks.clone());

        let ty = self.program.types.intern(Ty::Func {
            is_async: false,
            params: vec![INT, INT],
            ret: out_ty,
        });
        let captures = (list.iter().chain(used)).map(|id| self.read(*id, span));
        let closure = ExprKind::Closure(piece, captures.collect());
        asks.push(Expr::new(closure, ty, span));
        let types = types.into_iter().chain([local("x", ty, false)]);
        let does = Func {
            body: FuncBody::Intrinsic(Symbol::new(DO)),
            ..function("in_pieces", types.collect(), 0, 4, out_ty)
        };
        let does = self.program.funcs.push(does);
        let added = Expr::new(ExprKind::Call(does, Vec::new(), asks), out_ty, span);
        let concat =
            (self.library).function(self.program, "list.concat", &[out_ty, out_ty], out_ty);
        let both = ExprKind::Call(concat, Vec::new(), vec![self.read(out, span), added]);
        let to = Place {
            root: PlaceRoot::Local(out),
            path: Vec::new(),
            ty: out_ty,
        };
        let split = StmtKind::Assign(to, Expr::new(both, out_ty, span));

        self.depth += 1;
        self.expr(&mut body);
        self.depth -= 1;
        let whole = StmtKind::For {
            pattern,
            iter,
            body,
        };
        let block = |kind| Box::new(void(ExprKind::Block(vec![statement(kind)], None)));
        let may = Box::new(Expr::new(may, TypeTable::BOOL, span));
        let choice = void(ExprKind::If(may, block(split), Some(block(whole))));
        all.push(statement(StmtKind::Expr(choice)));
        stmt.kind = StmtKind::Expr(void(ExprKind::Block(all, None)));
    }

    /// The function that does the loop from an item to another one, and gives what it adds.
    fn piece(
        &mut self,
        pattern: &Pattern,
        body: &Expr,
        out: LocalId,
        used: &[LocalId],
        list: Option<LocalId>,
    ) -> FuncId {
        let span = body.span;
        let mut locals = IndexVec::new();
        let mut known = HashMap::default();
        let list = list.map(|id| locals.push(self.locals[id].clone()));
        for id in used {
            let new = Local {
                mutable: false,
                ..self.locals[*id].clone()
            };
            known.insert(*id, locals.push(new));
        }
        let captures = locals.len();
        let [first, last] = ["from", "to"].map(|name| locals.push(local(name, INT, false)));
        let ty = self.locals[out].ty;
        let new_out = locals.push(local("out", ty, true));
        known.insert(out, new_out);
        let (mut pattern, mut body) = (pattern.clone(), body.clone());
        let mut renumber = Renumber {
            from: &self.locals,
            to: &mut locals,
            known,
        };
        renumber.pattern(&mut pattern);
        renumber.expr(&mut body);

        let read = |id: LocalId, ty| Expr::new(ExprKind::Local(id), ty, span);
        let (first, last) = (read(first, INT), read(last, INT));
        let iter = match list {
            None => Iter::Range {
                start: first,
                end: last,
                exclusive: false,
            },
            Some(list) => {
                let ty = locals[list].ty;
                let slice =
                    (self.library).function(self.program, "list.slice", &[ty, INT, INT], ty);
                let one = Box::new(int(1, span));
                let end = ExprKind::Binary(BinaryOp::Add, Box::new(last), one);
                let part = vec![read(list, ty), first, Expr::new(end, INT, span)];
                Iter::Value(Expr::new(ExprKind::Call(slice, Vec::new(), part), ty, span))
            }
        };
        let empty = Expr::new(ExprKind::List(Vec::new()), ty, span);
        let kinds = [
            StmtKind::Let(new_out, empty),
            StmtKind::For {
                pattern,
                iter,
                body,
            },
        ];
        let stmts = kinds.map(|kind| Stmt { kind, span }).into();
        let whole = ExprKind::Block(stmts, Some(Box::new(read(new_out, ty))));
        let name = if self.whole == Some(out) {
            WHOLE
        } else {
            "piece"
        };
        self.program.funcs.push(Func {
            span,
            body: FuncBody::Expr(Expr::new(whole, ty, span)),
            ..function(name, locals, captures, 2, ty)
        })
    }
}

/// Gives the locals of a loop their numbers in the function for a piece.
struct Renumber<'a> {
    from: &'a IndexVec<LocalId, Local>,
    to: &'a mut IndexVec<LocalId, Local>,
    known: HashMap<LocalId, LocalId>,
}

impl VisitorMut for Renumber<'_> {
    fn local(&mut self, id: &mut LocalId) {
        let (from, to) = (self.from, &mut *self.to);
        *id = *(self.known.entry(*id)).or_insert_with(|| to.push(from[*id].clone()));
    }
}

/// Looks through what a loop does.
struct Look<'p> {
    program: &'p Program,
    /// The locals that begin in the loop.
    inside: HashSet<LocalId>,
    /// The others that it reads, each once.
    used: Vec<LocalId>,
    out: Option<LocalId>,
    /// Nothing else can be seen from outside, and it goes through all items.
    is_fine: bool,
    /// It calls something or has a loop. Anything else is over sooner than it is cut.
    is_long: bool,
    /// A pattern is being walked, which sets locals.
    names: bool,
    /// Loops inside of this one, around what is looked at.
    loops: u32,
}

impl Visitor for Look<'_> {
    fn local(&mut self, id: &LocalId) {
        if self.names {
            self.inside.insert(*id);
        } else if !self.inside.contains(id) && !self.used.contains(id) {
            self.used.push(*id);
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        let outer = std::mem::replace(&mut self.names, true);
        read::walk_pattern(self, pattern);
        self.names = outer;
    }

    fn place(&mut self, place: &Place) {
        self.is_fine &= matches!(&place.root, PlaceRoot::Local(id) if self.inside.contains(id));
        read::walk_place(self, place);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let(id, value) => {
                self.expr(value);
                self.inside.insert(*id);
                return;
            }
            StmtKind::Return(_) | StmtKind::Expect(_) => self.is_fine = false,
            StmtKind::Break => self.is_fine &= self.loops > 0,
            StmtKind::While(..) | StmtKind::For { .. } => {
                self.is_long = true;
                self.loops += 1;
                read::walk_stmt(self, stmt);
                self.loops -= 1;
                return;
            }
            _ => {}
        }
        read::walk_stmt(self, stmt);
    }

    fn expr(&mut self, e: &Expr) {
        use ExprKind as E;
        match &e.kind {
            E::CallMut(func, _, place, values)
                if let PlaceRoot::Local(id) = place.root
                    && !self.inside.contains(&id) =>
            {
                let is_push = matches!(&self.program.funcs[*func].body, FuncBody::Intrinsic(name)
                    if crate::intrinsics::normalized(name.as_str()) == "list.push");
                self.is_fine &=
                    is_push && place.path.is_empty() && *self.out.get_or_insert(id) == id;
                values.iter().for_each(|value| self.expr(value));
                return;
            }
            E::Call(func, ..) | E::CallMut(func, ..) => {
                self.is_long |= !matches!(self.program.funcs[*func].body, FuncBody::Intrinsic(_));
            }
            E::CallValue(..) | E::Json(..) => self.is_long = true,
            E::Try { .. }
            | E::Await(_)
            | E::Spawn(_)
            | E::Cell(_)
            | E::Reload(_)
            | E::Known(_)
            | E::Emit(..)
            | E::CallTrait { .. }
            | E::CallService(..)
            | E::ServiceCell(..)
            | E::Background(..)
            | E::ViewBlock(_)
            | E::MakeView(_)
            | E::MakeService(..)
            | E::Render(_)
            | E::Quantifier(_)
            | E::SpecAttr(..)
            | E::SpecCall(..)
            | E::SpecSelf
            | E::SpecStateIs(..)
            | E::Error => self.is_fine = false,
            _ => {}
        }
        read::walk_expr(self, e);
    }
}
