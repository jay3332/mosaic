//! Which parts of a statement make it wrong in an example.

use mosaic_base::IndexVec;
use mosaic_ir::{
    BinaryOp, Code, Expr, ExprKind, FuncBody, Local, LocalId, Quantifier, Ty, TyId, UnaryOp,
};

use crate::answer::{Fact, Part, Shown};
use crate::boxes::NodeId;
use crate::exec::{Frame, Machine};
use crate::math::is_true;
use crate::scope::Scope;
use crate::spec::IN_LINE;
use crate::value::{List, Value};

/// How many calls inside of calls are looked into.
const DEEPEST: usize = 6;

/// The most items of a list that are shown.
const MOST_ITEMS: usize = 100;

/// Looks for the parts that matter.
struct Why<'a, 'p> {
    m: &'a mut Machine<'p>,
    locals: &'a IndexVec<LocalId, Local>,
    parts: Vec<Part>,
    depth: usize,
}

impl Machine<'_> {
    /// Why a statement doesn't hold. Everything must be constant, and lengths are judged as in [`Machine::judge`].
    pub(super) fn explain(&mut self, statement: &Code, scope: &Scope) -> Vec<Part> {
        let mut frame = Frame::new(&statement.locals, Some(scope.clone()));
        let mut why = Why {
            m: self,
            locals: &statement.locals,
            parts: Vec::new(),
            depth: 0,
        };
        why.look(&statement.expr, &mut frame, false);
        why.parts
    }

    /// A value of an example as data.
    pub(crate) fn shown(&mut self, value: &Value, ty: TyId) -> Shown {
        let settled = self.settle(value);
        let program = self.program;
        let ty = self.base(ty).clone();
        match (&settled, &ty) {
            (Value::Bool(holds), _) => Shown::Truth(is_true(holds)),
            (Value::Num(number), ty) => {
                let Some(number) = number.as_constant() else {
                    return Shown::Nothing;
                };
                match ty {
                    Ty::Color => {
                        let bits = number.to_i64().and_then(|v| u32::try_from(v).ok());
                        Shown::Color(bits.unwrap_or(0))
                    }
                    Ty::Char => {
                        let code = number.to_i64().and_then(|v| u32::try_from(v).ok());
                        let char = code.and_then(char::from_u32);
                        Shown::Text(char.map(String::from).unwrap_or_default())
                    }
                    Ty::Dim(dim) => Shown::Number(number.to_f64(), Some(*dim)),
                    _ => Shown::Number(number.to_f64(), None),
                }
            }
            (Value::Str(text), _) => match text.as_const() {
                Some(text) => Shown::Text(text.into()),
                None => Shown::Nothing,
            },
            (Value::Node(id), _) => Shown::View(self.scene.nodes[id.0 as usize].path.clone()),
            (Value::Cases(cases), ty) => {
                let Some(case) = cases.iter().find(|case| is_true(&case.when)) else {
                    return Shown::Nothing;
                };
                match ty {
                    Ty::Optional(item) => match case.parts.first() {
                        Some(value) => self.shown(value, *item),
                        None => Shown::Case("none".into(), Vec::new()),
                    },
                    Ty::Enum(id, _) => {
                        let decl = &program.enums[*id].cases[case.tag as usize];
                        let parts = case.parts.iter().zip(&decl.payload);
                        let parts = parts.map(|(v, (_, ty))| self.shown(v, *ty)).collect();
                        Shown::Case(decl.name.to_string(), parts)
                    }
                    _ => Shown::Nothing,
                }
            }
            (Value::Parts(parts), Ty::Struct(id, _)) => {
                let fields = program.structs[*id].fields.iter();
                let parts = parts.iter().zip(fields);
                Shown::Parts(parts.map(|(v, field)| self.shown(v, field.ty)).collect())
            }
            (Value::Parts(parts), Ty::Tuple(types)) => {
                let parts = parts.iter().zip(types);
                Shown::Parts(parts.map(|(v, ty)| self.shown(v, *ty)).collect())
            }
            (Value::List(List::Known(items)), ty) => {
                let item = match ty {
                    Ty::List(item) | Ty::Set(item) => *item,
                    _ => mosaic_ir::TypeTable::VIEW_REF,
                };
                let items = items.iter().take(MOST_ITEMS);
                Shown::List(items.map(|v| self.shown(v, item)).collect())
            }
            _ => Shown::Nothing,
        }
    }
}

impl Why<'_, '_> {
    fn add(&mut self, e: &Expr, fact: Fact) {
        self.parts.push(Part { span: e.span, fact });
    }

    /// Whether a condition holds, without looking for the reason.
    fn holds(&mut self, e: &Expr, frame: &mut Frame) -> bool {
        is_true(&self.m.condition(e, frame))
    }

    /// Finds what makes a condition the opposite of what it should be. `is` says what it is.
    fn look(&mut self, e: &Expr, frame: &mut Frame, is: bool) {
        match &e.kind {
            ExprKind::Unary(UnaryOp::Not, inner) => {
                let side = self.m.side().map(|side| !side);
                let before = self.m.side();
                self.m.set_side(side);
                self.look(inner, frame, !is);
                self.m.set_side(before);
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                let decided_by_one = matches!(e.kind, ExprKind::And(..)) != is;
                let first = self.holds(a, frame);
                if first == is || !decided_by_one {
                    self.look(a, frame, first);
                }
                if !(decided_by_one && first == is) {
                    self.look(b, frame, is);
                }
            }
            ExprKind::Binary(op, a, b) if is_comparison(*op) => {
                let before = self.m.side();
                self.m.set_side(None);
                let (x, y) = (self.m.expr(a, frame), self.m.expr(b, frame));
                self.m.set_side(before);
                let (x, y) = (self.m.shown(&x, a.ty), self.m.shown(&y, b.ty));
                self.add(e, Fact::Compared(*op, x, y, is));
            }
            ExprKind::SpecCall(of, name, args) => {
                let side = self.m.side();
                self.m.set_side(None);
                let view = self.m.expr(of, frame);
                let values: Vec<_> = args.iter().map(|arg| self.m.expr(arg, frame)).collect();
                let sticks_out = match (&view, &values[..]) {
                    (Value::Node(view), [Value::Node(around)])
                        if !is && (*name == "inside" || *name == IN_LINE) =>
                    {
                        self.m
                            .sticks_out(*view, *around)
                            .map(|(side, by)| (*view, *around, side, by))
                    }
                    _ => None,
                };
                self.m.set_side(side);
                let fact = if let Some((view, around, side, by)) = sticks_out {
                    let path = |id: NodeId| self.m.scene.nodes[id.0 as usize].path.clone();
                    Fact::SticksOut(path(view), path(around), side, by)
                } else {
                    let of = self.m.shown(&view, of.ty);
                    let args = values.iter().zip(args);
                    let args = args.map(|(v, arg)| self.m.shown(v, arg.ty)).collect();
                    Fact::Related(of, name.to_string(), args, is)
                };
                self.add(e, fact);
            }
            ExprKind::Quantifier(q) if q.exists == is => {
                if !self.find(e, q, frame) {
                    self.add(e, Fact::Is(is));
                }
            }
            ExprKind::Block(stmts, value) => {
                for stmt in stmts {
                    self.m.stmt(stmt, frame);
                }
                match value {
                    Some(value) => self.look(value, frame, is),
                    None => self.add(e, Fact::Is(is)),
                }
            }
            ExprKind::If(cond, then, Some(otherwise)) => {
                let side = self.m.side();
                self.m.set_side(None);
                let first = self.holds(cond, frame);
                self.m.set_side(side);
                self.look(if first { then } else { otherwise }, frame, is);
            }
            ExprKind::Call(func, _, args) if self.depth < DEEPEST => {
                let func = &self.m.program.funcs[*func];
                let FuncBody::Expr(body) = &func.body else {
                    return self.add(e, Fact::Is(is));
                };
                let side = self.m.side();
                self.m.set_side(None);
                let args: Vec<_> = args.iter().map(|arg| self.m.expr(arg, frame)).collect();
                self.m.set_side(side);
                let mut inner = Frame::new(&func.locals, None);
                for (i, arg) in args.into_iter().enumerate() {
                    inner.set(LocalId(func.captures + i as u32), arg);
                }
                let mut why = Why {
                    m: self.m,
                    locals: &func.locals,
                    parts: Vec::new(),
                    depth: self.depth + 1,
                };
                why.look(body, &mut inner, is);
                let parts = why.parts;
                self.parts.extend(parts);
            }
            _ => self.add(e, Fact::Is(is)),
        }
    }

    /// Finds the items that decide a quantifier, and what is wrong with them.
    fn find(&mut self, e: &Expr, q: &Quantifier, frame: &mut Frame) -> bool {
        let side = self.m.side();
        self.m.set_side(None);
        let domain = self.m.expr(&q.domain, frame);
        self.m.set_side(side);
        let Value::List(List::Known(items)) = self.m.settle(&domain) else {
            return false;
        };
        let item_ty = match self.m.base(q.domain.ty) {
            Ty::List(item) | Ty::Set(item) => *item,
            _ => mosaic_ir::TypeTable::VIEW_REF,
        };
        // Every choice of items for the names, the first name slowest.
        let mut chosen = vec![0; q.names.len()];
        if items.is_empty() {
            return false;
        }
        loop {
            for (name, at) in q.names.iter().zip(&chosen) {
                frame.set(*name, items[*at].clone());
            }
            let of_filter = if q.exists { side } else { side.map(|s| !s) };
            let counts = q.filter.as_ref().is_none_or(|filter| {
                self.m.set_side(of_filter);
                let holds = is_true(&self.m.condition(filter, frame));
                self.m.set_side(side);
                holds
            });
            if counts && self.holds(&q.body, frame) == q.exists {
                for (name, at) in q.names.iter().zip(&chosen) {
                    let shown = self.m.shown(&items[*at], item_ty);
                    let name = self.locals[*name].name.to_string();
                    self.add(e, Fact::Named(name, shown));
                }
                self.look(&q.body, frame, q.exists);
                return true;
            }
            let Some(next) = chosen.iter().rposition(|at| at + 1 < items.len()) else {
                return false;
            };
            chosen[next] += 1;
            chosen[next + 1..].fill(0);
        }
    }
}

fn is_comparison(op: BinaryOp) -> bool {
    use BinaryOp::*;
    matches!(op, Lt | Le | Gt | Ge | Eq | Ne)
}
