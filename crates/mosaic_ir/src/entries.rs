//! Values that are taken out of a map, changed, and put back.
//!
//! ```text
//! var list = groups[key] ?? []
//! list.push(x)
//! groups[key] = list
//! ```
//!
//! While `list` changes, the map has the old list too, so all of it would be copied each time. But nobody reads the map in between. So
//! [`take`] makes a call of `map.take` of such a reading: it gives the value as `map.get` does, and leaves an empty one in its entry. That is
//! only right if the entry is written again on every way before somebody can read the map. If the program stops in between, nobody can see the
//! map any more, because this is only for a `var` of a function.
//!
//! `groups[key]?.push(x)` and all other changes of a part of a value in a map are the same three steps here.

use std::collections::HashSet;

use mosaic_base::Symbol;

use crate::visit::{Visitor, VisitorMut, read, write};
use crate::{
    Arm, Const, Expr, ExprKind, FuncBody, FuncId, Iter, LocalId, Pattern, PatternVar, Place,
    PlaceRoot, PlaceStep, Program, Stmt, StmtKind, Ty, UnaryOp, intrinsics::normalized,
};

/// The function: `map.get`, whose map is changed in place.
pub const TAKE: &str = "map.take";

/// Where a reading is in the tree, which stays as it is while [`Look`] goes through it.
type At = *const Expr;

/// Makes calls of [`TAKE`] where they are right.
pub fn take(program: &mut Program) {
    let mut library = Vec::new();
    for id in program.funcs.indices() {
        let func = &program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            continue;
        };
        if !Puts::any(body) {
            continue;
        }
        let mut look = Look {
            program,
            func: id,
            now: State::default(),
            touched: Vec::new(),
            written: Vec::new(),
            failed: HashSet::new(),
            put: HashSet::new(),
            has_defer: false,
        };
        look.expr(body);
        look.fail_all();
        if look.has_defer {
            continue;
        }
        let taken: HashSet<At> = look.put.difference(&look.failed).copied().collect();
        if taken.is_empty() {
            continue;
        }
        let body = std::mem::replace(&mut program.funcs[id].body, FuncBody::None);
        let FuncBody::Expr(mut body) = body else {
            unreachable!("it was one a moment ago");
        };
        let mut change = Change {
            program,
            library: &mut library,
            taken,
        };
        change.expr(&mut body);
        program.funcs[id].body = FuncBody::Expr(body);
    }
}

/// Whether a program has anything for [`take`] to look at.
pub fn are_put(program: &Program) -> bool {
    let mut funcs = program.funcs.iter();
    funcs.any(|func| matches!(&func.body, FuncBody::Expr(body) if Puts::any(body)))
}

/// Whether something writes an entry of a map at all.
struct Puts(bool);

impl Puts {
    fn any(body: &Expr) -> bool {
        let mut puts = Self(false);
        puts.expr(body);
        puts.0
    }
}

impl Visitor for Puts {
    fn stmt(&mut self, s: &Stmt) {
        self.0 |= matches!(&s.kind, StmtKind::Assign(place, _) if matches!(place.path[..], [PlaceStep::Key(_)]));
        read::walk_stmt(self, s);
    }
}

/// A value that is out of its map if the reading becomes a [`TAKE`].
#[derive(Clone)]
struct Open {
    map: LocalId,
    key: Expr,
    at: At,
}

/// What is known at one point of the function.
#[derive(Clone, Default)]
struct State {
    open: Vec<Open>,
    /// Readings that have found nothing here, so nothing is missing in the map.
    absent: Vec<At>,
    /// Nothing gets here.
    is_dead: bool,
}

impl State {
    fn has(&self, at: At) -> bool {
        self.open.iter().any(|open| open.at == at)
    }

    /// The same where this reading has found nothing.
    fn without(&self, at: At) -> Self {
        let mut state = self.clone();
        state.open.retain(|open| open.at != at);
        state.absent.push(at);
        state
    }
}

/// Goes through a function in the order in which it runs.
struct Look<'p> {
    program: &'p Program,
    func: FuncId,
    now: State,
    /// Every local that was read or changed so far, and every one that got a value.
    touched: Vec<LocalId>,
    written: Vec<LocalId>,
    failed: HashSet<At>,
    put: HashSet<At>,
    has_defer: bool,
}

impl Look<'_> {
    /// Somebody can see the map now.
    fn touch(&mut self, map: LocalId) {
        self.touched.push(map);
        self.close(|open| open.map == map);
    }

    /// A local gets another value, so a key with it isn't the same any more.
    fn write(&mut self, local: LocalId) {
        self.written.push(local);
        self.close(|open| mentions(&open.key, local));
    }

    fn close(&mut self, which: impl Fn(&Open) -> bool) {
        for open in self.now.open.extract_if(.., |open| which(open)) {
            self.failed.insert(open.at);
        }
    }

    fn fail_all(&mut self) {
        self.close(|_| true);
    }

    fn leave(&mut self) {
        self.fail_all();
        self.now.is_dead = true;
    }

    /// The map and the key, if this reads a map that can be changed in between.
    fn reading<'e>(&self, e: &'e Expr) -> Option<(LocalId, &'e Expr)> {
        let ExprKind::Call(func, _, args) = &e.kind else {
            return None;
        };
        let [
            Expr {
                kind: ExprKind::Local(map),
                ty,
                ..
            },
            key,
        ] = &args[..]
        else {
            return None;
        };
        let is_get = matches!(&self.program.funcs[*func].body, FuncBody::Intrinsic(name) if normalized(name.as_str()) == "map.get");
        let func = &self.program.funcs[self.func];
        // What a function changes in place belongs to its caller, and can be a state.
        let is_of_caller = func.inout_self && map.0 == func.captures;
        let Ty::Map(_, value) = self.program.types.get(*ty) else {
            return None;
        };
        let is_long = matches!(
            self.program.types.get(*value),
            Ty::List(_) | Ty::Map(..) | Ty::Set(_) | Ty::Str
        );
        (is_get && !is_of_caller && is_long && func.locals[*map].mutable && is_simple(key))
            .then_some((*map, key))
    }

    /// Goes through ways of which one is taken, each from its own state, and says what is true after all of them.
    fn join(&mut self, ways: Vec<State>) {
        let ways: Vec<State> = ways.into_iter().filter(|way| !way.is_dead).collect();
        let Some(first) = ways.first() else {
            self.now = State {
                is_dead: true,
                ..State::default()
            };
            return;
        };
        let mut open: Vec<Open> = Vec::new();
        for one in ways.iter().flat_map(|way| &way.open) {
            if open.iter().any(|other| other.at == one.at) {
                continue;
            }
            if ways
                .iter()
                .all(|way| way.has(one.at) || way.absent.contains(&one.at))
            {
                open.push(one.clone());
            } else {
                self.failed.insert(one.at);
            }
        }
        let mut absent = first.absent.clone();
        absent.retain(|at| ways.iter().all(|way| way.absent.contains(at)));
        self.now = State {
            open,
            absent,
            is_dead: false,
        };
    }

    /// Something that runs any number of times.
    fn repeated(&mut self, run: impl FnOnce(&mut Self)) {
        let before = std::mem::take(&mut self.now);
        let (touched, written) = (self.touched.len(), self.written.len());
        run(self);
        self.fail_all();
        self.now = before;
        for i in touched..self.touched.len() {
            self.touch(self.touched[i]);
        }
        for i in written..self.written.len() {
            self.write(self.written[i]);
        }
    }

    /// The reading in a condition that asks whether it has found something, and whether it has if the condition is true.
    fn asked(&self, cond: &Expr) -> Option<(At, bool)> {
        match &cond.kind {
            ExprKind::Unary(UnaryOp::Not, of) => self.asked(of).map(|(at, is)| (at, !is)),
            ExprKind::Is(value, pattern) if self.now.has(&raw const **value) => {
                let has_found = match &**pattern {
                    Pattern::None => false,
                    Pattern::Some(of) if matches!(**of, Pattern::Any | Pattern::Bind(_)) => true,
                    _ => return None,
                };
                Some((&raw const **value, has_found))
            }
            _ => None,
        }
    }

    fn arms(&mut self, value: &Expr, arms: &[Arm]) {
        self.expr(value);
        let mut before = self.now.clone();
        let mut ways = Vec::new();
        for arm in arms {
            let is_absent = matches!(arm.pattern, Pattern::None) && before.has(value);
            self.now = if is_absent {
                before.without(value)
            } else {
                before.clone()
            };
            self.pattern(&arm.pattern);
            if let Some(guard) = &arm.guard {
                self.now = before.clone();
                self.expr(guard);
                before = self.now.clone();
            }
            self.expr(&arm.body);
            ways.push(std::mem::take(&mut self.now));
        }
        self.join(ways);
    }
}

impl Visitor for Look<'_> {
    fn local(&mut self, id: &LocalId) {
        self.touch(*id);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Bind(PatternVar::Local(id)) => self.write(*id),
            _ => read::walk_pattern(self, pattern),
        }
    }

    fn place(&mut self, place: &Place) {
        read::walk_place(self, place);
        if let PlaceRoot::Local(id) = place.root {
            self.write(id);
        }
    }

    fn expr(&mut self, e: &Expr) {
        if let Some((map, key)) = self.reading(e) {
            self.expr(key);
            self.touch(map);
            self.now.open.push(Open {
                map,
                key: key.clone(),
                at: e,
            });
            return;
        }
        match &e.kind {
            ExprKind::If(cond, then, other) => {
                self.expr(cond);
                let asked = self.asked(cond);
                let before = std::mem::take(&mut self.now);
                let mut ways = Vec::new();
                for (is_true, way) in [(true, Some(then)), (false, other.as_ref())] {
                    self.now = match asked {
                        Some((at, has_found)) if has_found != is_true => before.without(at),
                        _ => before.clone(),
                    };
                    if let Some(way) = way {
                        self.expr(way);
                    }
                    ways.push(std::mem::take(&mut self.now));
                }
                self.join(ways);
            }
            ExprKind::Match(value, arms) => self.arms(value, arms),
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.expr(a);
                let before = self.now.clone();
                self.expr(b);
                let after = std::mem::take(&mut self.now);
                self.join(vec![before, after]);
            }
            ExprKind::Quantifier(_) => self.repeated(|look| read::walk_expr(look, e)),
            // Others can run in between, or it is the end of the function.
            ExprKind::Await(_) | ExprKind::Spawn(_) | ExprKind::Try { .. } => {
                read::walk_expr(self, e);
                self.fail_all();
            }
            ExprKind::Panic(_) => {
                read::walk_expr(self, e);
                self.leave();
            }
            _ => read::walk_expr(self, e),
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let(id, value) => {
                self.expr(value);
                self.write(*id);
            }
            StmtKind::LetPattern(pattern, value, other) => {
                self.expr(value);
                if let Some(other) = other {
                    let before = self.now.clone();
                    if matches!(pattern, Pattern::Some(_)) && before.has(value) {
                        self.now = before.without(value);
                    }
                    self.expr(other);
                    // It leaves.
                    self.fail_all();
                    self.now = before;
                }
                self.pattern(pattern);
            }
            StmtKind::Assign(place, value) => {
                if let (PlaceRoot::Local(map), [PlaceStep::Key(key)]) =
                    (place.root, &place.path[..])
                {
                    self.expr(key);
                    self.expr(value);
                    let mut found = self.now.open.iter();
                    if let Some(i) = found.position(|open| open.map == map && same(&open.key, key))
                    {
                        self.touched.push(map);
                        self.put.insert(self.now.open.remove(i).at);
                        return;
                    }
                    self.touch(map);
                    self.write(map);
                    return;
                }
                self.expr(value);
                self.place(place);
            }
            StmtKind::While(cond, body) => self.repeated(|look| {
                look.expr(cond);
                look.expr(body);
            }),
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                match iter {
                    Iter::Value(of) => self.expr(of),
                    Iter::Range { start, end, .. } => {
                        self.expr(start);
                        self.expr(end);
                    }
                }
                self.repeated(|look| {
                    look.pattern(pattern);
                    look.expr(body);
                });
            }
            StmtKind::Return(_) | StmtKind::Break | StmtKind::Continue => {
                read::walk_stmt(self, s);
                self.leave();
            }
            StmtKind::Defer(_) => self.has_defer = true,
            StmtKind::AssignOp(..) | StmtKind::Expr(_) | StmtKind::Expect(_) => {
                read::walk_stmt(self, s)
            }
        }
    }
}

/// Whether a key is only made of locals and constants, so that it is the same again while they are.
fn is_simple(key: &Expr) -> bool {
    match &key.kind {
        ExprKind::Local(_) | ExprKind::Const(_) | ExprKind::None => true,
        ExprKind::Unary(_, a) | ExprKind::Convert(_, a) | ExprKind::Field(a, _) => is_simple(a),
        ExprKind::Some(a) => is_simple(a),
        ExprKind::Binary(_, a, b) => is_simple(a) && is_simple(b),
        ExprKind::Struct(all) | ExprKind::Tuple(all) | ExprKind::Variant(_, all) => {
            all.iter().all(is_simple)
        }
        _ => false,
    }
}

/// Whether two of them are the same.
fn same(a: &Expr, b: &Expr) -> bool {
    use ExprKind as E;
    let all =
        |a: &[Expr], b: &[Expr]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b));
    a.ty == b.ty
        && match (&a.kind, &b.kind) {
            (E::Local(a), E::Local(b)) => a == b,
            // 0.0 and -0.0 are equal, but no key.
            (E::Const(Const::Float(a)), E::Const(Const::Float(b))) => a.to_bits() == b.to_bits(),
            (E::Const(a), E::Const(b)) => a == b,
            (E::None, E::None) => true,
            (E::Unary(x, a), E::Unary(y, b)) => x == y && same(a, b),
            (E::Convert(x, a), E::Convert(y, b)) => x == y && same(a, b),
            (E::Field(a, x), E::Field(b, y)) => x == y && same(a, b),
            (E::Some(a), E::Some(b)) => same(a, b),
            (E::Binary(x, a, c), E::Binary(y, b, d)) => x == y && same(a, b) && same(c, d),
            (E::Struct(a), E::Struct(b)) | (E::Tuple(a), E::Tuple(b)) => all(a, b),
            (E::Variant(x, a), E::Variant(y, b)) => x == y && all(a, b),
            _ => false,
        }
}

fn mentions(e: &Expr, local: LocalId) -> bool {
    struct Find(LocalId, bool);
    impl Visitor for Find {
        fn local(&mut self, id: &LocalId) {
            self.1 |= *id == self.0;
        }
    }
    let mut find = Find(local, false);
    find.expr(e);
    find.1
}

struct Change<'p> {
    program: &'p mut Program,
    /// For each `map.get` the function that takes.
    library: &'p mut Vec<(FuncId, FuncId)>,
    taken: HashSet<At>,
}

impl VisitorMut for Change<'_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        if !self.taken.contains(&(&raw const *e)) {
            return;
        }
        let ExprKind::Call(get, types, args) = &mut e.kind else {
            unreachable!("only calls are taken");
        };
        let known = self.library.iter().find(|(of, _)| of == get);
        let take = known.map(|(_, take)| *take).unwrap_or_else(|| {
            let mut func = self.program.funcs[*get].clone();
            func.name = Symbol::new(TAKE);
            func.body = FuncBody::Intrinsic(func.name);
            func.inout_self = true;
            let take = self.program.funcs.push(func);
            self.library.push((*get, take));
            take
        });
        let key = args.pop().expect("a key");
        let map = args.pop().expect("a map");
        let ExprKind::Local(id) = map.kind else {
            unreachable!("only maps in locals are read like this");
        };
        let place = Place {
            root: PlaceRoot::Local(id),
            path: Vec::new(),
            ty: map.ty,
        };
        let types = std::mem::take(types);
        e.kind = ExprKind::CallMut(take, types, Box::new(place), vec![key]);
    }
}
