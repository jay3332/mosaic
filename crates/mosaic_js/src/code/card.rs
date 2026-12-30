//! Kernels with `impl gpu`: what a worker needs so that a graphics card can compute one, see `runtime/src/card.js`.

use mosaic_ir::{Expr, ExprKind, FuncBody, IntTy, LocalId, Ty, TyId};
use mosaic_shader::{Kernel, Type};

use super::{Gen, Order};
use crate::js::tree::{Name, Prop};
use crate::js::{self, Item, Stmt, Var};
use crate::runtime::Part;
use crate::{Entry, Workers};

/// A part of a value that is a word on a card.
struct Leaf {
    /// The value there, in what was given for the whole.
    value: js::Expr,
    ty: Type,
}

impl<'p> Gen<'p> {
    /// The constant for a call of `over`, if a card can compute it. The arguments begin with the kernel.
    pub(super) fn on_card(&mut self, args: &'p [Expr], list: TyId) -> Option<Var> {
        if self.options.workers == Workers::Never || self.options.entry == Entry::Tests {
            return None;
        }
        let program = self.program;
        let ExprKind::Closure(func, _) = &args.first()?.kind else {
            return None;
        };
        let FuncBody::Kernel(id) = program.funcs[*func].body else {
            return None;
        };
        let kernel = &program.kernels[id];
        let card = kernel.card?;
        let func = &program.funcs[kernel.func];
        let types: Vec<TyId> = (0..args.len() - 1)
            .map(|p| func.locals[LocalId(p as u32)].ty)
            .collect();
        let each: Vec<bool> = (types.iter().zip(&args[1..]))
            .map(|(ty, arg)| self.types.base(*ty) != self.types.base(arg.ty))
            .collect();
        let lists =
            (each.iter().enumerate()).fold(0_u32, |all, (p, each)| all | u32::from(*each) << p);
        if let Some(known) = self.works.card(id, lists) {
            return known;
        }
        let made = self.card_constant(id, &types, &each, list, card.within);
        self.works.1.push(((id, lists), made));
        made
    }

    fn card_constant(
        &mut self,
        id: mosaic_ir::KernelId,
        types: &[TyId],
        each: &[bool],
        list: TyId,
        within: Option<u32>,
    ) -> Option<Var> {
        let kernel = &self.program.kernels[id];
        // The checker has said why, if there is a reason.
        let made = Kernel::new(self.program, kernel.reference, each).ok()?;
        if !made.exact && within.is_none() {
            return None;
        }
        let words = made.words();
        if words > 64 {
            return None;
        }
        let mut args = Vec::new();
        for (param, ty) in made.params.iter().zip(types) {
            let (of, ty) = match (&param.ty, self.types.get(*ty)) {
                (Type::Buffer { item }, Ty::List(of)) => (&**item, *of),
                (of, _) => (of, *ty),
            };
            let put = self.puts(of, ty, !param.is_list())?;
            args.push(if param.is_list() {
                let mut parts = vec![js::Expr::int(param.words() as i64), put];
                if param.is_whole() {
                    parts.push(js::Expr::Bool(true));
                }
                js::Expr::Array(parts)
            } else {
                put
            });
        }
        let Ty::List(ret) = *self.types.get(list) else {
            return None;
        };
        let take = self.takes(&made.result, ret)?;
        let text: Vec<&str> = made.wgsl.lines().map(str::trim).collect();
        let parts = [
            ("_text", js::Expr::str(&text.join("\n"))),
            ("_words", js::Expr::int(words as i64)),
            ("_args", js::Expr::Array(args)),
            ("_take", take),
        ];
        let parts = parts.map(|(name, value)| Prop::Named(Name::new(name), value));
        let func = &self.program.funcs[kernel.func];
        let var = self.var(func.name.as_str());
        self.count += 1;
        let item = Item {
            var,
            value: js::Expr::Object(parts.into()),
            at: func.span,
            pure: true,
        };
        self.items.push((Order::Constant(self.count), item));
        self.runtime.parts.add(Part::CARD);
        Some(var)
    }

    /// `(x, f, i, at) => { f[at] = x.light; i[at + 1] = x.seen }`: writes the words of a value. With `next`, it gives the place after them.
    fn puts(&mut self, ty: &Type, of: TyId, next: bool) -> Option<js::Expr> {
        let params = ["x", "f", "i", "at"].map(|name| self.var(name));
        let [x, floats, whole, at] = params;
        let mut leaves = Vec::new();
        self.leaves(ty, of, x.into(), &mut leaves)?;
        let count = leaves.len();
        let mut body: Vec<Stmt> = (leaves.into_iter().enumerate())
            .map(|(k, leaf)| {
                let into = if leaf.ty == Type::Float {
                    floats
                } else {
                    whole
                };
                let place = js::Expr::from(into).index(after(at, k));
                Stmt::expr(js::Expr::Assign(None, Box::new((place, leaf.value))))
            })
            .collect();
        if next {
            body.push(Stmt::new(js::tree::StmtKind::Return(Some(after(
                at, count,
            )))));
        }
        Some(js::Func::arrow(params.into(), body).into())
    }

    /// `(f, i, s, at) => ({ light: f[at], seen: i[at + 1] !== 0 })`: a value of its words. `s` has them as numbers with a sign.
    fn takes(&mut self, ty: &Type, of: TyId) -> Option<js::Expr> {
        let params = ["f", "i", "s", "at"].map(|name| self.var(name));
        let mut k = 0;
        let value = self.taken(ty, of, params, &mut k)?;
        Some(js::Func::giving(params.into(), value).into())
    }

    fn taken(&self, ty: &Type, of: TyId, from: [Var; 4], k: &mut usize) -> Option<js::Expr> {
        let [floats, whole, signed, at] = from;
        let mut word = |of: Var| {
            *k += 1;
            js::Expr::from(of).index(after(at, *k - 1))
        };
        Some(match ty {
            Type::Float => word(floats),
            Type::Int(IntTy::U32) | Type::Color | Type::Case => word(whole),
            Type::Int(_) => word(signed),
            Type::Bool => js::Expr::binary(js::tree::Binary::Ne, word(whole), js::Expr::int(0)),
            Type::Struct { fields, .. } => {
                let mut values = Vec::new();
                for (i, (_, ty)) in fields.iter().enumerate() {
                    values.push(self.taken(ty, self.part_type(of, i)?, from, k)?);
                }
                self.struct_of(of, values)
            }
            _ => return None,
        })
    }

    fn leaves(&self, ty: &Type, of: TyId, value: js::Expr, all: &mut Vec<Leaf>) -> Option<()> {
        match ty {
            Type::Bool | Type::Float | Type::Int(_) | Type::Color | Type::Case => {
                all.push(Leaf {
                    value,
                    ty: ty.clone(),
                });
            }
            Type::Struct { fields, .. } => {
                for (i, (_, ty)) in fields.iter().enumerate() {
                    let part = self.part(value.clone(), of, i as u32);
                    self.leaves(ty, self.part_type(of, i)?, part, all)?;
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn part_type(&self, of: TyId, i: usize) -> Option<TyId> {
        match self.types.get(of) {
            Ty::Struct(id, _) => self.program.structs[*id]
                .fields
                .get(i)
                .map(|field| field.ty),
            Ty::Tuple(parts) => parts.get(i).copied(),
            _ => None,
        }
    }
}

/// `at + k`
fn after(at: Var, k: usize) -> js::Expr {
    match k {
        0 => at.into(),
        _ => js::Expr::binary(js::tree::Binary::Add, at.into(), js::Expr::int(k as i64)),
    }
}
