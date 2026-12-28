//! Constants that belong to a trait: `const sides: int` in the trait, `const sides = 4` in the `extend`.
//!
//! In the program they are functions without parameters, as the constants of types with type parameters are.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    Expr, ExprKind, FuncBody, FuncId, GenericParam, Impl, TraitId, Ty, TyId, TypeTable,
};
use mosaic_syntax::ast;

use crate::checker::Checker;
use crate::decl::{ExtendId, FuncInfo, Owner, Sig, Source};
use crate::index::{DefinitionKind, Meaning};
use crate::types::TypeScope;

impl<'a> Checker<'a> {
    /// Whether a function stands for a constant that a trait asks for.
    pub fn is_const_of_trait(&self, id: FuncId) -> bool {
        let info = &self.funcs[id];
        let is_const = |def| self.index.definitions[def].kind == DefinitionKind::Const;
        matches!(info.owner, Owner::Trait(_)) && info.def.is_some_and(is_const)
    }

    /// Declares a constant of a trait.
    pub fn trait_const(
        &mut self,
        of: TraitId,
        ast: &'a ast::TraitConst,
        scope: &TypeScope,
        generics: &[GenericParam],
    ) -> FuncId {
        let place = self.traits[of].expect("it is written");
        let def = self.index.define(
            ast.name.name,
            DefinitionKind::Const,
            ast.name.span,
            ast.docs.as_deref(),
            Some(place.def),
        );
        let from = self.obligations.len();
        let mut ty = self.written(&ast.ty, scope);
        if let Some(diagnostic) = self.no_const_type(ty, ast.ty.span) {
            self.report(diagnostic);
            ty = TypeTable::ERROR;
        }
        let mut generics = generics.to_vec();
        self.settle(from, &mut generics);
        let mut info = FuncInfo::made(place.module, Owner::Trait(of), scope.names.clone());
        info.source = match &ast.value {
            Some(value) => Source::Value(value),
            None => Source::None,
        };
        info.def = Some(def);
        info.exported = place.exported;
        info.sig = Some(Arc::new(Sig {
            name: ast.name.name,
            generics: generics.clone(),
            params: Vec::new(),
            this: None,
            ret: ty,
            is_async: false,
        }));
        let name = Symbol::new(&format!("{}.{}", place.ast.name.name, ast.name.name));
        let id = self.new_func(name, ast.name.span, info);
        let func = &mut self.program.funcs[id];
        func.generics = generics;
        func.ret = ty;
        self.index.definitions[def].meaning = Meaning::Type(ty);
        id
    }

    /// The type of a constant in an `extend` with a trait that doesn't say it: the one in the trait.
    pub fn type_from_trait(&mut self, block: ExtendId, name: Symbol) -> TyId {
        let extend = &self.extends[block];
        let this = extend.ty;
        let Some((of, args)) = extend.implements.clone() else {
            return TypeTable::ERROR;
        };
        let methods = self.program.traits[of].methods.clone();
        let mut methods = methods.into_iter();
        let same = methods.find(|m| self.is_const_of_trait(*m) && self.sig(*m).name == name);
        match same {
            Some(same) => {
                let ret = self.sig(same).ret;
                self.subst(ret, &args, Some(this))
            }
            // Reported with the block.
            None => TypeTable::ERROR,
        }
    }

    /// Whether a constant has the type that the trait asks for. Reports it if not.
    pub fn same_constant(
        &mut self,
        block: ExtendId,
        args: &[TyId],
        wanted: FuncId,
        given: FuncId,
    ) -> bool {
        let this = self.extends[block].ty;
        let (want, have) = (self.sig(wanted), self.sig(given));
        let ty = self.subst(want.ret, args, Some(this));
        if ty == have.ret || self.has_error(ty) || self.has_error(have.ret) {
            return true;
        }
        let at = self.program.funcs[given].span;
        let ast = self.extends[block].ast.expect("written");
        let mut written = ast.members.iter().filter_map(|member| match member {
            ast::TypeMember::Const { decl, .. } if decl.name.span == at => {
                decl.ty.as_ref().map(|ty| ty.span)
            }
            _ => None,
        });
        let written = written.next().unwrap_or(at);
        let shown = self.show(ty);
        let first = self.program.funcs[wanted].span;
        let name = self.func_name(wanted);
        self.report(
            Diagnostic::error(
                "trait.missing_function",
                written,
                format!("the type of `{}` must be `{shown}`", want.name),
            )
            .label(first, format!("`{name}` is declared here"))
            .fix(
                FixStatus::Likely,
                format!("change it to `{shown}`"),
                written,
                shown,
            ),
        );
        false
    }

    /// Reports constants of types with a trait that need their own value. The constant of a trait can use others of `Self`, and
    /// which those are depends on the type.
    pub fn circles_in_traits(&mut self) -> bool {
        let mut found = Vec::new();
        let this = self.ty(Ty::SelfTy);
        for one in &self.program.impls {
            let declared = &self.program.traits[one.of].methods;
            let is_const = |i: usize| self.is_const_of_trait(declared[i]);
            // 0: not looked at, 1: on the way, 2: done.
            let mut marks = vec![0u8; declared.len()];
            for start in (0..declared.len()).filter(|i| is_const(*i)) {
                if marks[start] != 0 {
                    continue;
                }
                let mut path = vec![(start, self.uses_of_self(one.methods[start], one, this), 0)];
                marks[start] = 1;
                while let Some((at, uses, next)) = path.last_mut() {
                    let Some((to, span)) = uses.get(*next).copied() else {
                        marks[*at] = 2;
                        path.pop();
                        continue;
                    };
                    *next += 1;
                    if !is_const(to) {
                        continue;
                    }
                    match marks[to] {
                        0 => {
                            marks[to] = 1;
                            path.push((to, self.uses_of_self(one.methods[to], one, this), 0));
                        }
                        1 => found.push((declared[to], one.ty, span)),
                        _ => {}
                    }
                }
            }
        }
        let mut reported: Vec<Span> = Vec::new();
        for (constant, ty, span) in &found {
            if reported.contains(span) {
                continue;
            }
            reported.push(*span);
            let name = self.sig(*constant).name;
            let shown = self.show(*ty);
            self.report(Diagnostic::error(
                "const.cycle",
                *span,
                format!("the constant `{name}` of `{shown}` needs its own value"),
            ));
        }
        !found.is_empty()
    }

    /// The members of its trait that the code of an implementation uses for the same type, by their places in the trait.
    fn uses_of_self(&self, func: FuncId, one: &Impl, this: TyId) -> Vec<(usize, Span)> {
        struct Uses<'b> {
            of: TraitId,
            methods: &'b [FuncId],
            types: [TyId; 2],
            found: Vec<(usize, Span)>,
        }
        impl Visitor for Uses<'_> {
            fn expr(&mut self, e: &Expr) {
                match &e.kind {
                    ExprKind::CallTrait {
                        of,
                        method,
                        self_ty,
                        ..
                    } if *of == self.of && self.types.contains(self_ty) => {
                        self.found.push((*method as usize, e.span));
                    }
                    ExprKind::Call(func, ..) => {
                        let at = self.methods.iter().position(|method| method == func);
                        self.found.extend(at.map(|at| (at, e.span)));
                    }
                    _ => {}
                }
                read::walk_expr(self, e);
            }
        }
        let FuncBody::Expr(code) = &self.program.funcs[func].body else {
            return Vec::new();
        };
        let mut uses = Uses {
            of: one.of,
            methods: &one.methods,
            types: [one.ty, this],
            found: Vec::new(),
        };
        uses.expr(code);
        uses.found
    }

    /// Something to begin with, for a constant that is missing.
    pub fn first_value(&self, ty: TyId) -> Option<&'static str> {
        Some(match self.kind(ty) {
            Ty::Int(_) | Ty::Float | Ty::Float32 => "0",
            Ty::Str => "\"\"",
            Ty::Bool => "false",
            Ty::Optional(_) => "none",
            Ty::List(_) => "[]",
            Ty::Map(..) => "[:]",
            _ => return None,
        })
    }
}
