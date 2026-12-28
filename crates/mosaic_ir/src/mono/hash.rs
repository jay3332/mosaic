//! `hash()` of `Hashable` for structs, tuples and enums, made from those of their parts. All other types have theirs from the library.

use mosaic_base::{BitSet, Span};

use super::{Args, Mono};
use crate::{
    Arm, Const, Expr, ExprKind, Func, FuncBody, FuncId, Local, LocalId, Pattern, PatternVar,
    TraitId, Ty, TyId, TypeTable, print,
};

/// The functions of the trait `Hashed`, by their places in it.
const HASH: u32 = 0;
const JOIN: u32 = 1;

impl Mono<'_> {
    /// Whether this is the trait of the library. A program can have one with the same name.
    pub(super) fn is_hashed(&self, of: TraitId) -> bool {
        let declared = &self.old.traits[of];
        declared.name == "Hashed"
            && declared.methods.len() == 2
            && self.old.funcs[declared.methods[JOIN as usize]].name == "Hashed.join_hashes"
    }

    /// Makes a function of the trait for a type.
    pub(super) fn hashed(&mut self, of: TraitId, method: u32, ty: TyId, at: Span) -> FuncId {
        if method != HASH {
            let declared = self.old.traits[of].methods[method as usize];
            let args = Args {
                params: Vec::new(),
                self_ty: Some(ty),
            };
            return self.func_id(declared, &args, at);
        }
        let value = Local {
            name: "self".into(),
            ty,
            mutable: false,
            span: at,
        };
        let id = self.new.funcs.push(Func {
            name: format!("{}.hash", print::ty(&self.new, ty)).as_str().into(),
            span: at,
            owner: None,
            generics: Vec::new(),
            locals: std::iter::once(value).collect(),
            captures: 0,
            params: 1,
            defaults: Vec::new(),
            inout_self: false,
            ret: TypeTable::INT,
            is_async: false,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: BitSet::new(),
            writes: BitSet::new(),
            is_pure: true,
        });
        // A type can contain itself.
        self.made.insert((of, HASH, ty), id);
        let e = |kind, ty| Expr::new(kind, ty, at);
        let number = |n: usize| e(ExprKind::Const(Const::Int(n as i128)), TypeTable::INT);
        let whole = e(ExprKind::Local(LocalId(0)), ty);
        let body = match self.new.types.get(ty).clone() {
            Ty::Tuple(parts) => self.hash_fields(of, ty, whole, &parts, at),
            Ty::Struct(new, _) => {
                let (old, params, _) = self.origins.structs[new].clone();
                let args = Args {
                    params,
                    self_ty: None,
                };
                let fields = self.old.structs[old].fields.iter();
                let fields: Vec<TyId> = fields.map(|field| field.ty).collect();
                let parts: Vec<TyId> = fields.iter().map(|ty| self.ty(*ty, &args, at)).collect();
                self.hash_fields(of, ty, whole, &parts, at)
            }
            Ty::Enum(new, _) => {
                let (old, params, _) = self.origins.enums[new].clone();
                let args = Args {
                    params,
                    self_ty: None,
                };
                let cases = self.old.enums[old].cases.iter();
                let cases: Vec<Vec<TyId>> = cases
                    .map(|case| case.payload.iter().map(|(_, ty)| *ty).collect())
                    .collect();
                let mut arms = Vec::with_capacity(cases.len());
                for (i, parts) in cases.into_iter().enumerate() {
                    let mut all = number(i);
                    let mut patterns = Vec::with_capacity(parts.len());
                    for part in parts {
                        let part = self.ty(part, &args, at);
                        if part == TypeTable::VOID {
                            patterns.push(Pattern::Any);
                            continue;
                        }
                        let local = self.new.funcs[id].locals.push(Local {
                            name: "part".into(),
                            ty: part,
                            mutable: false,
                            span: at,
                        });
                        patterns.push(Pattern::Bind(PatternVar::Local(local)));
                        all = self.hash_with(of, ty, all, e(ExprKind::Local(local), part), at);
                    }
                    arms.push(Arm {
                        pattern: Pattern::Variant(i as u32, patterns),
                        guard: None,
                        body: all,
                    });
                }
                e(ExprKind::Match(Box::new(whole), arms), TypeTable::INT)
            }
            // Of a picture, only `==` knows what is in it. The same number for all is right, and slow in a table.
            _ => number(0),
        };
        self.new.funcs[id].body = FuncBody::Expr(body);
        id
    }

    fn hash_fields(
        &mut self,
        of: TraitId,
        ty: TyId,
        whole: Expr,
        parts: &[TyId],
        at: Span,
    ) -> Expr {
        let count = Const::Int(parts.len() as i128);
        let mut all = Expr::new(ExprKind::Const(count), TypeTable::INT, at);
        for (i, part) in parts.iter().enumerate() {
            let field = ExprKind::Field(Box::new(whole.clone()), i as u32);
            all = self.hash_with(of, ty, all, Expr::new(field, *part, at), at);
        }
        all
    }

    /// `join_hashes(all, part.hash())`
    fn hash_with(&mut self, of: TraitId, ty: TyId, all: Expr, part: Expr, at: Span) -> Expr {
        let hash = self.call_implementation(of, HASH, part.ty, vec![part], TypeTable::INT, at);
        let join = self.hashed(of, JOIN, ty, at);
        let call = ExprKind::Call(join, Vec::new(), vec![all, hash]);
        Expr::new(call, TypeTable::INT, at)
    }
}
