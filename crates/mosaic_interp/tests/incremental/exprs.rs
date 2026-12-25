//! Random expressions and functions.

use mosaic_ir::builder::*;
use mosaic_ir::{
    Arm, BinaryOp, CellId, CompUse, Conversion, Expr, ExprKind, FuncId, Iter, JsonOp, LocalId,
    Pattern, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, TyId, TypeTable as T, UnaryOp,
};

use crate::make::{Make, Of, Scope, small};

impl Make<'_> {
    /// Something that has this type and a name.
    pub fn named(&mut self, of: Of, s: &Scope) -> Option<Expr> {
        let ty = self.ty(of);
        let locals = s.locals.iter().filter(|(o, _)| *o == of);
        let locals = locals.map(|(_, local)| make(ExprKind::Local(*local), ty));
        let cells = s.cells.iter().filter(|(o, _)| *o == of);
        // What came last is the most interesting.
        let mut all: Vec<Expr> = locals.chain(cells.map(|(_, id)| cell(*id, ty))).collect();
        all.reverse();
        self.c.pick(&all).cloned()
    }

    /// An expression.
    pub fn expr(&mut self, of: Of, s: &Scope, depth: usize) -> Expr {
        if (self.c.below(3) > 0 || depth == 0)
            && let Some(named) = self.named(of, s)
        {
            return named;
        }
        if depth == 0 {
            return self.plain(of);
        }
        let less = depth - 1;
        if self.c.once_in(7) {
            let cond = self.expr(Of::Bool, s, less);
            let then = self.expr(of, s, less);
            return if_else(cond, then, self.expr(of, s, less));
        }
        match of {
            Of::Int => self.int(s, less),
            Of::Bool => self.bool(s, less),
            Of::Str => self.str(s, less),
            Of::Ints => self.ints(s, less),
            Of::Maybe => self.maybe(s, less),
            Of::Shape => match self.c.below(3) {
                0 => self.plain(of),
                1 => {
                    let n = self.expr(Of::Int, s, less);
                    self.call(self.helpers.shape, vec![n])
                }
                _ => {
                    let parts = vec![self.expr(Of::Int, s, less), self.expr(Of::Str, s, less)];
                    make(ExprKind::Variant(2, parts), self.t.shape)
                }
            },
            Of::Map | Of::Shown | Of::Action => self.closure(of, s, less),
            Of::View => self.free_view(s, less),
            Of::Load => self.plain(of),
        }
    }

    /// The simplest value of a type.
    pub fn plain(&mut self, of: Of) -> Expr {
        let ty = self.ty(of);
        match of {
            Of::Int => int(self.c.below(6) as i32),
            Of::Bool => boolean(self.c.once_in(2)),
            Of::Str => string(["a", "b", "word", ""][self.c.below(4)]),
            Of::Ints => {
                let count = self.c.below(5);
                let items = (0..count).map(|_| int(self.c.below(4) as i32));
                make(ExprKind::List(items.collect()), ty)
            }
            Of::Maybe => make(ExprKind::None, ty),
            Of::Shape | Of::Load => make(ExprKind::Variant(0, vec![]), ty),
            Of::View => convert(Conversion::TextView, string("t"), ty),
            Of::Map | Of::Shown | Of::Action => {
                let body = match of {
                    Of::Map => make(ExprKind::Local(LocalId(0)), T::INT),
                    Of::Shown => convert(Conversion::TextView, string("s"), T::VIEW),
                    _ => steps(Vec::new()),
                };
                let params: &[(&str, TyId)] = match of {
                    Of::Action => &[],
                    _ => &[("n", T::INT)],
                };
                let func = self.b.func("plain", params, body.ty, |_| body);
                make(ExprKind::Closure(func, vec![]), ty)
            }
        }
    }

    fn int(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(11) {
            0 => self.plain(Of::Int),
            1 => {
                let (a, b) = (self.expr(Of::Int, s, less), self.expr(Of::Int, s, less));
                small(add(a, b))
            }
            2 => {
                let (a, b) = (self.expr(Of::Int, s, less), self.expr(Of::Int, s, less));
                small(mul(a, b))
            }
            3 => {
                let xs = self.expr(Of::Ints, s, less);
                self.call(self.helpers.total, vec![xs])
            }
            4 => {
                let xs = self.expr(Of::Ints, s, less);
                self.call(self.helpers.count, vec![xs])
            }
            5 => {
                let value = self.expr(Of::Maybe, s, less);
                let x = self.local(T::INT, false);
                let mut inner = s.clone();
                inner.locals.push((Of::Int, x));
                let some = self.expr(Of::Int, &inner, less);
                let none = self.expr(Of::Int, s, less);
                let some_x = Pattern::Some(Box::new(bound(x)));
                match_on(value, vec![(some_x, some), (Pattern::None, none)])
            }
            6 => self.method(Of::Int, s, less),
            7 | 8 => {
                let f = self.expr(Of::Map, s, less);
                let n = self.expr(Of::Int, s, less);
                make(ExprKind::CallValue(Box::new(f), vec![n]), T::INT)
            }
            9 => {
                let value = self.expr(Of::Shape, s, less);
                let (n, m) = (self.local(T::INT, false), self.local(T::INT, false));
                let mut inner = s.clone();
                inner.locals.push((Of::Int, n));
                let line = self.expr(Of::Int, &inner, less);
                let get = |local| make(ExprKind::Local(local), T::INT);
                let arm = |pattern, guard, body| Arm {
                    pattern,
                    guard,
                    body,
                };
                let arms = vec![
                    arm(Pattern::Variant(1, vec![bound(n)]), None, line),
                    arm(
                        Pattern::Variant(2, vec![bound(m), Pattern::Any]),
                        Some(lt(get(m), int(4))),
                        get(m),
                    ),
                    arm(Pattern::Any, None, int(7)),
                ];
                make(ExprKind::Match(Box::new(value), arms), T::INT)
            }
            _ if s.has_service => {
                let n = self.expr(Of::Int, s, less);
                make(ExprKind::CallService(self.shared, 0, vec![n]), T::INT)
            }
            _ => self.expr(Of::Int, s, less),
        }
    }

    /// A call of a function of the component, if there is one.
    pub fn method(&mut self, of: Of, s: &Scope, less: usize) -> Expr {
        let fitting: Vec<FuncId> = s
            .methods
            .iter()
            .filter(|(o, _)| *o == of)
            .map(|(_, id)| *id)
            .collect();
        match self.c.pick(&fitting).copied() {
            Some(func) => {
                let n = self.expr(Of::Int, s, less);
                self.call(func, vec![n])
            }
            None => self.expr(of, s, less),
        }
    }

    fn bool(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(8) {
            0 => {
                let of = [Of::Int, Of::Str, Of::Ints, Of::Maybe, Of::Shape][self.c.below(5)];
                let (a, b) = (self.expr(of, s, less), self.expr(of, s, less));
                eq(a, b)
            }
            1 | 2 => {
                let (a, b) = (self.expr(Of::Int, s, less), self.expr(Of::Int, s, less));
                lt(a, b)
            }
            3 => unary(UnaryOp::Not, self.expr(Of::Bool, s, less)),
            4 => {
                let (a, b) = (self.expr(Of::Bool, s, less), self.expr(Of::Bool, s, less));
                make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL)
            }
            5 => {
                let (a, b) = (self.expr(Of::Bool, s, less), self.expr(Of::Bool, s, less));
                make(ExprKind::Or(Box::new(a), Box::new(b)), T::BOOL)
            }
            6 => {
                let value = self.expr(Of::Maybe, s, less);
                let is_some = Pattern::Some(Box::new(Pattern::Any));
                make(ExprKind::Is(Box::new(value), Box::new(is_some)), T::BOOL)
            }
            _ => self.method(Of::Bool, s, less),
        }
    }

    fn str(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(5) {
            0 => {
                let n = self.expr(Of::Int, s, less);
                convert(Conversion::ToString, n, T::STR)
            }
            1 => {
                let parts = vec![self.expr(Of::Str, s, less), self.expr(Of::Str, s, less)];
                // Strings that contain themselves could grow with every turn.
                make(ExprKind::Concat(parts), T::STR)
            }
            2 | 3 => {
                let of = [Of::Ints, Of::Maybe, Of::Shape, Of::Bool][self.c.below(4)];
                let value = self.expr(of, s, less);
                json(value)
            }
            _ => self.method(Of::Str, s, less),
        }
    }

    fn ints(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(6) {
            0 => self.plain(Of::Ints),
            1 => {
                let count = 1 + self.c.below(3);
                let items = (0..count).map(|_| self.expr(Of::Int, s, less)).collect();
                make(ExprKind::List(items), self.t.ints)
            }
            2 => {
                let xs = self.expr(Of::Ints, s, less);
                self.call(self.helpers.turned, vec![xs])
            }
            3 => {
                let xs = self.expr(Of::Ints, s, less);
                let x = self.expr(Of::Int, s, less);
                self.call(self.helpers.with, vec![xs, x])
            }
            4 => {
                let n = self.expr(Of::Int, s, less);
                self.call(self.helpers.upto, vec![binary(BinaryOp::Rem, n, int(5))])
            }
            _ => self.method(Of::Ints, s, less),
        }
    }

    fn maybe(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(3) {
            0 => {
                let n = self.expr(Of::Int, s, less);
                make(ExprKind::Some(Box::new(n)), self.t.maybe)
            }
            1 => {
                let xs = self.expr(Of::Ints, s, less);
                self.call(self.helpers.first, vec![xs])
            }
            _ => self.method(Of::Maybe, s, less),
        }
    }

    /// A function value that keeps what is around it.
    pub fn closure(&mut self, of: Of, s: &Scope, less: usize) -> Expr {
        let captured: Vec<(Of, LocalId)> = s.locals.clone();
        let func = match of {
            Of::Map => self.func(s, &captured, &[T::INT], T::INT, |make, s, _| {
                make.expr(Of::Int, s, less)
            }),
            Of::Shown => self.func(s, &captured, &[T::INT], T::VIEW, |make, s, _| {
                make.free_view(s, less)
            }),
            _ => self.func(s, &captured, &[], T::VOID, |make, s, _| make.acts(s, less)),
        };
        let values = captured
            .iter()
            .map(|(of, local)| make(ExprKind::Local(*local), self.ty(*of)));
        make(ExprKind::Closure(func, values.collect()), self.ty(of))
    }

    /// A view outside of any block.
    fn free_view(&mut self, s: &Scope, less: usize) -> Expr {
        match self.c.below(5) {
            0 => {
                let text = self.expr(Of::Str, s, less);
                convert(Conversion::TextView, text, T::VIEW)
            }
            1 => {
                if let Some(f) = self.named(Of::Shown, s) {
                    let n = self.expr(Of::Int, s, less);
                    return make(ExprKind::CallValue(Box::new(f), vec![n]), T::VIEW);
                }
                self.expr(Of::View, s, less)
            }
            2 => self.method(Of::View, s, less),
            _ => {
                let Some(at) = self.c.below(self.comps.len() + 1).checked_sub(1) else {
                    return self.plain(Of::View);
                };
                let comp = self.comps[at].id;
                let props = self.comps[at].props.clone();
                let props = props
                    .into_iter()
                    .map(|(of, cell)| (cell, self.expr(of, s, less)));
                let usage: CompUse = instance(comp, props.collect());
                make(ExprKind::MakeView(Box::new(usage)), T::VIEW)
            }
        }
    }

    /// What a handler does.
    pub fn acts(&mut self, s: &Scope, depth: usize) -> Expr {
        let count = 1 + self.c.below(3);
        let stmts = (0..count).map(|_| self.act(s, depth)).collect();
        steps(stmts)
    }

    fn act(&mut self, s: &Scope, depth: usize) -> Stmt {
        let what = self.c.below(8);
        if what < 5
            && let Some((of, state)) = self.c.pick(&s.states).copied()
        {
            return self.assign(of, state, s, depth);
        }
        if what == 5
            && let Some(action) = self.named(Of::Action, s)
        {
            return discard(make(ExprKind::CallValue(Box::new(action), vec![]), T::VOID));
        }
        let n = self.expr(Of::Int, s, depth);
        if what == 6 && s.tells {
            return discard(make(ExprKind::Emit(0, vec![n]), T::VOID));
        }
        if what == 7 && depth > 0 {
            let cond = self.expr(Of::Bool, s, depth - 1);
            return discard(if_only(cond, self.acts(s, depth - 1)));
        }
        let call = ExprKind::CallService(self.shared, 1, vec![n]);
        discard(make(call, T::VOID))
    }

    fn assign(&mut self, of: Of, state: CellId, s: &Scope, depth: usize) -> Stmt {
        let ty = self.ty(of);
        if of == Of::Ints && self.c.once_in(3) {
            // One item, if there is any.
            let count = self.call(self.helpers.count, vec![cell(state, ty)]);
            let place = Place {
                root: PlaceRoot::Cell(state),
                path: vec![PlaceStep::Index(int(0))],
                ty: T::INT,
            };
            let value = self.expr(Of::Int, s, depth);
            let set = steps(vec![stmt(StmtKind::Assign(place, value))]);
            return discard(if_only(lt(int(0), count), set));
        }
        let mut value = self.expr(of, s, depth);
        if of == Of::Str {
            // So that they don't grow for ever.
            value = self.shortened(value);
        }
        assign_cell(state, value)
    }

    /// The same text, or another one if it is long.
    fn shortened(&mut self, value: Expr) -> Expr {
        let text = self.local(T::STR, false);
        let letters = self.local(T::INT, true);
        let c = self.local(T::CHAR, false);
        let get = |local, ty| make(ExprKind::Local(local), ty);
        let each = StmtKind::For {
            pattern: bound(c),
            iter: Iter::Value(get(text, T::STR)),
            body: steps(vec![assign_op(BinaryOp::Add, letters, int(1))]),
        };
        block(
            vec![
                stmt(StmtKind::Let(text, value)),
                stmt(StmtKind::Let(letters, int(0))),
                stmt(each),
            ],
            if_else(
                lt(get(letters, T::INT), int(12)),
                get(text, T::STR),
                string("long"),
            ),
        )
    }
}

/// A value as text that can be read again.
pub fn json(value: Expr) -> Expr {
    make(ExprKind::Json(JsonOp::Encode, Box::new(value)), T::STR)
}
