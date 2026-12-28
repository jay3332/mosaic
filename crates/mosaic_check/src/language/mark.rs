//! Which parts of a type are `Words`.
//!
//! For the rest of the checker, `Words` is `string`, so the types of a program don't say where it was written. A [`Mark`] says it for one
//! type, and [`Checker::mark`] makes it from the type as it is written.

use std::sync::Arc;

use mosaic_base::{Span, Symbol};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, TypeKind};

use super::NAME;
use crate::checker::Checker;
use crate::decl::{Def, Entry, ModuleId, TypeDef, TypeParams};

/// Which parts of a type are `Words`. The parts are those of [`parts`], in the same order.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) enum Mark {
    /// None of it.
    #[default]
    None,
    /// The type itself.
    Words,
    /// Some of its parts.
    Parts(Arc<[Mark]>),
}

impl Mark {
    pub fn of_parts(parts: Vec<Mark>) -> Mark {
        if parts.iter().all(|part| *part == Mark::None) {
            return Mark::None;
        }
        Mark::Parts(parts.into())
    }

    /// The mark of a part.
    pub fn part(&self, index: usize) -> Mark {
        match self {
            Mark::Parts(parts) => parts.get(index).cloned().unwrap_or_default(),
            _ => Mark::None,
        }
    }

    /// What one of the two says.
    pub fn or(&self, other: &Mark) -> Mark {
        match (self, other) {
            (Mark::None, mark) | (mark, Mark::None) => mark.clone(),
            (Mark::Words, _) | (_, Mark::Words) => Mark::Words,
            (Mark::Parts(a), Mark::Parts(b)) => {
                let all = a.len().max(b.len());
                Mark::of_parts((0..all).map(|i| self.part(i).or(&other.part(i))).collect())
            }
        }
    }

    /// Whether something is `Words` here that isn't in `other`.
    pub fn wants_more_than(&self, other: &Mark) -> bool {
        match self {
            Mark::None => false,
            Mark::Words => *other != Mark::Words,
            Mark::Parts(parts) => {
                let mut parts = parts.iter().enumerate();
                parts.any(|(i, part)| part.wants_more_than(&other.part(i)))
            }
        }
    }
}

/// A type as it is written, and what its names mean there.
#[derive(Clone)]
pub(super) struct WrittenType<'a> {
    pub ast: &'a ast::Type,
    pub module: ModuleId,
    pub names: TypeParams,
}

/// The parts of a type that a [`Mark`] can say something about. That of a refinement type is what it refines.
pub(super) fn parts(checker: &Checker<'_>, ty: TyId) -> Vec<TyId> {
    let kind = checker.kind(ty);
    if let Ty::Refined(id) = kind {
        return vec![checker.program.refined[*id].base];
    }
    let mut parts = Vec::new();
    crate::checker::each_part(kind, &mut |part| parts.push(part));
    parts
}

/// The mark of a type with type arguments: `mark` is that of `ty`, which mentions type parameters, and `args` are the marks of those.
pub(super) fn filled(checker: &Checker<'_>, ty: TyId, mark: &Mark, args: &[Mark]) -> Mark {
    if let Ty::Param(index, _) = checker.kind(ty) {
        return args.get(*index as usize).cloned().unwrap_or_default();
    }
    if args.iter().all(|arg| *arg == Mark::None) || *mark == Mark::Words {
        return mark.clone();
    }
    let parts = parts(checker, ty).into_iter().enumerate();
    Mark::of_parts(
        parts
            .map(|(i, part)| filled(checker, part, &mark.part(i), args))
            .collect(),
    )
}

/// Finds the marks of type parameters: `ty` mentions them, and `mark` is that of a type that it became. What is known already stays.
pub(super) fn find_args(checker: &Checker<'_>, ty: TyId, mark: &Mark, found: &mut [Mark]) {
    if *mark == Mark::None {
        return;
    }
    if let Ty::Param(index, _) = checker.kind(ty) {
        if let Some(slot @ Mark::None) = found.get_mut(*index as usize) {
            *slot = mark.clone();
        }
        return;
    }
    for (i, part) in parts(checker, ty).into_iter().enumerate() {
        find_args(checker, part, &mark.part(i), found);
    }
}

/// The mark of a type all of whose texts are `Words`.
pub(super) fn all_words(checker: &Checker<'_>, ty: TyId) -> Mark {
    if ty == TypeTable::STR {
        return Mark::Words;
    }
    let parts = parts(checker, ty).into_iter();
    Mark::of_parts(parts.map(|part| all_words(checker, part)).collect())
}

/// Whether a type mentions a type parameter.
pub(super) fn has_params(checker: &Checker<'_>, ty: TyId) -> bool {
    matches!(checker.kind(ty), Ty::Param(..) | Ty::SelfTy)
        || parts(checker, ty)
            .into_iter()
            .any(|part| has_params(checker, part))
}

/// Whether a value of this type is a text or holds texts, apart from what is in the fields of a type of its own.
pub(super) fn holds_text(checker: &Checker<'_>, ty: TyId) -> bool {
    ty == TypeTable::STR
        || parts(checker, ty)
            .into_iter()
            .any(|part| holds_text(checker, part))
}

impl<'a> Checker<'a> {
    /// Which parts of a written type are `Words`.
    pub(super) fn mark(&self, ty: &WrittenType<'a>) -> Mark {
        let params = ty.names.iter().map(|(name, _)| (*name, Mark::None));
        let params: Vec<(Symbol, Mark)> = params.collect();
        self.mark_in(ty.ast, ty.module, &params, 0)
    }

    /// The same, where type parameters have marks of their own. `depth` stops types that stand for themselves.
    fn mark_in(
        &self,
        ty: &'a ast::Type,
        module: ModuleId,
        params: &[(Symbol, Mark)],
        depth: u32,
    ) -> Mark {
        let all = |types: &'a [ast::Type]| {
            let parts = types
                .iter()
                .map(|t| self.mark_in(t, module, params, depth + 1));
            parts.collect::<Vec<Mark>>()
        };
        if depth > 64 {
            return Mark::None;
        }
        match &ty.kind {
            TypeKind::Error | TypeKind::Given(..) | TypeKind::Asked(..) => Mark::None,
            TypeKind::Optional(inner) => {
                let mark = self.mark_in(inner, module, params, depth + 1);
                // `T??` is `T?`.
                if matches!(inner.kind, TypeKind::Optional(_)) {
                    return mark;
                }
                Mark::of_parts(vec![mark])
            }
            TypeKind::Tuple(parts) => Mark::of_parts(all(parts)),
            TypeKind::Fixed(of) => {
                Mark::of_parts(vec![self.mark_in(&of.item, module, params, depth + 1)])
            }
            TypeKind::Func { params, ret, .. } => {
                let mut marks = all(params);
                marks.extend(all(std::slice::from_ref(ret)));
                Mark::of_parts(marks)
            }
            TypeKind::Named(path, args) => {
                let Some(name) = path.parts.last() else {
                    return Mark::None;
                };
                if path.parts.len() == 1
                    && let Some((_, mark)) = params.iter().rev().find(|(p, _)| *p == name.name)
                {
                    return mark.clone();
                }
                match self.type_of_path(path, module) {
                    Some(TypeDef::Plain(TypeTable::STR)) if name.name == NAME => Mark::Words,
                    Some(TypeDef::Alias(id)) => {
                        let decl = &self.aliases[id];
                        let Some(ty) = &decl.ast.ty else {
                            return Mark::None;
                        };
                        let args = all(args).into_iter().chain(std::iter::repeat(Mark::None));
                        let generics = decl.ast.generics.iter().map(|g| g.name.name);
                        let params: Vec<_> = generics.zip(args).collect();
                        let mark = self.mark_in(ty, decl.module, &params, depth + 1);
                        match decl.ast.condition {
                            Some(_) => Mark::of_parts(vec![mark]),
                            None => mark,
                        }
                    }
                    // Types with functions of their own keep nothing about their arguments.
                    Some(TypeDef::Opaque(_)) | None => Mark::None,
                    Some(_) => Mark::of_parts(all(args)),
                }
            }
        }
    }

    /// What the name of a type means, without a word about it.
    fn type_of_path(&self, path: &ast::Path, module: ModuleId) -> Option<TypeDef> {
        let (first, rest) = path.parts.split_first()?;
        let own = |module: ModuleId, name: Symbol| self.modules[module].names.get(&name).copied();
        let is_reserved = crate::collect::is_reserved(first.name);
        let mut entry: Entry = (!is_reserved)
            .then_some(first.name)
            .and_then(|name| own(module, name))
            .or_else(|| self.prelude.get(&first.name).copied())?;
        for part in rest {
            let Def::Module(inside) = entry.def else {
                return None;
            };
            entry = own(inside, part.name)?;
        }
        match entry.def {
            Def::Type(def) => Some(def),
            _ => None,
        }
    }
}

/// Where a written type begins, which tells it apart from all others.
pub(super) fn beginning(span: Span) -> (u32, u32) {
    (span.file.0, span.start)
}
