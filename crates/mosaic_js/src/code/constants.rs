//! Constants of modules: written where they are used, made when the program starts if that does nothing, or computed at their first use.

use mosaic_base::{Span, Symbol};
use mosaic_ir::{Const, Conversion, Expr, ExprKind, FuncBody, GlobalId};

use super::expr::Dest;
use super::{Body, Gen, Order, Want};
use crate::js::{self, Item};

/// How a constant is used.
pub(super) enum Place {
    /// By this expression: its value, a variable, or a call of the function that computes it once.
    Is(js::Expr),
    /// It is being generated.
    Pending,
}

/// Texts of at most this many bytes are written where they are used.
const SHORT: usize = 16;
/// Texts of this many bytes stand at the top once, however often they are used. They come out of files.
const LONG: usize = 1000;

impl<'p> Gen<'p> {
    /// Generates something that doesn't belong to the current function.
    pub(super) fn outside<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let body = std::mem::replace(&mut self.body, Body::new());
        let out = std::mem::take(&mut self.out);
        let at = std::mem::take(&mut self.at);
        let result = f(self);
        self.body = body;
        self.out = out;
        self.at = at;
        result
    }

    /// The value of a constant.
    pub(super) fn global(&mut self, id: GlobalId) -> js::Expr {
        match self.globals.get(&id) {
            Some(Place::Is(value)) => return value.clone(),
            Some(Place::Pending) => unreachable!("a constant doesn't use itself"),
            None => {}
        }
        self.globals.insert(id, Place::Pending);
        let program = self.program;
        let global = &program.globals[id];
        let expr = &global.value.expr;
        let is_inline = match &expr.kind {
            // A long one is a variable already.
            ExprKind::Const(Const::Str(text)) => !(SHORT + 1..LONG).contains(&text.as_str().len()),
            ExprKind::Const(Const::Bytes(_)) => false,
            ExprKind::Const(_) | ExprKind::None => true,
            _ => false,
        };
        let found = if is_inline {
            self.outside(|g| g.value(expr, Want::Read))
        } else {
            let is_plain = self.is_literal(expr);
            let value = self.outside(|g| {
                if is_plain {
                    let value = g.code(None, &global.value, Want::Keep);
                    assert!(g.out.is_empty(), "a literal needs no statements");
                    return value;
                }
                let (stmts, ()) = g.apart(|g| {
                    g.with_code(None, &global.value, |g| g.into(expr, Dest::Return));
                });
                let compute = js::Func::arrow(Vec::new(), stmts).into();
                g.call("lazy", vec![compute], global.span)
            });
            let var = self.var(global.name.as_str());
            self.count += 1;
            let item = Item {
                var,
                value,
                at: global.span,
                pure: true,
            };
            self.items.push((Order::Constant(self.count), item));
            if is_plain {
                var.into()
            } else {
                js::Expr::call(var.into(), Vec::new(), Span::default())
            }
        };
        self.globals.insert(id, Place::Is(found.clone()));
        found
    }

    /// A text that is written in the program.
    pub(super) fn text(&mut self, text: Symbol) -> js::Expr {
        if text.as_str().len() < LONG {
            return js::Expr::Str(text);
        }
        if let Some(var) = self.texts.get(&text) {
            return (*var).into();
        }
        let var = self.var("text");
        self.constant_item(var, js::Expr::Str(text));
        self.texts.insert(text, var);
        var.into()
    }

    /// Whether making a value does nothing else, can't stop, and needs nothing that is made later.
    fn is_literal(&self, e: &Expr) -> bool {
        let all = |parts: &[Expr]| parts.iter().all(|part| self.is_literal(part));
        match &e.kind {
            ExprKind::Const(Const::Int(_)) => {
                !matches!(self.types.get(e.ty), mosaic_ir::Ty::Opaque(_))
            }
            // Reading a long one takes a while, so it waits until somebody needs it.
            ExprKind::Const(Const::Bytes(_)) => false,
            ExprKind::Const(_) | ExprKind::None => true,
            ExprKind::Global(id) => self.is_literal(&self.program.globals[*id].value.expr),
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts) => all(parts),
            ExprKind::Some(inner)
            | ExprKind::Convert(Conversion::Refine | Conversion::Wrap | Conversion::Retag, inner) => {
                self.is_literal(inner)
            }
            ExprKind::Map(entries) => {
                (entries.iter()).all(|(key, value)| self.is_literal(key) && self.is_literal(value))
            }
            ExprKind::Closure(id, captures) => {
                captures.is_empty()
                    && matches!(self.program.funcs[*id].body, FuncBody::Expr(_))
                    && !self.tasks.needs_owner(*id)
            }
            _ => false,
        }
    }
}
