//! Types of the new program.

use mosaic_base::{Diagnostic, Idx, Span, Symbol};

use super::{Args, Mono};
use crate::{Ty, TyId, print};

/// Nothing sensible nests types deeper than this.
const MOST_NESTED: u32 = 40;
/// Or mentions this many other types in one.
const LARGEST: u32 = 2000;

/// How large a type is, counting the arguments that specialized types were made with.
#[derive(Clone, Copy, Default)]
pub(super) struct Extent {
    depth: u32,
    size: u32,
}

impl Extent {
    fn around(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut whole = Self { depth: 0, size: 1 };
        for part in parts {
            whole.depth = whole.depth.max(part.depth);
            whole.size = whole.size.saturating_add(part.size);
        }
        whole.depth += 1;
        whole
    }
}

impl Mono<'_> {
    /// The new id of a type of the old program, with type parameters replaced.
    pub(super) fn ty(&mut self, id: TyId, args: &Args, at: Span) -> TyId {
        if let Some(new) = self.closed[id.index()] {
            return new;
        }
        let old = self.old.types.get(id).clone();
        // Whether anything inside depends on `args`; if not, the answer is always the same.
        let mut open = false;
        let new = match old {
            Ty::Param(i, name) => {
                let Some(ty) = args.params.get(i as usize) else {
                    self.fail(Diagnostic::error(
                        "generic.missing",
                        at,
                        format!("Nothing says what `{name}` is here."),
                    ));
                    return crate::TypeTable::ERROR;
                };
                return *ty;
            }
            Ty::SelfTy => {
                let Some(ty) = args.self_ty else {
                    self.fail(Diagnostic::error(
                        "generic.missing",
                        at,
                        "`Self` has no meaning outside of a trait.",
                    ));
                    return crate::TypeTable::ERROR;
                };
                return ty;
            }
            Ty::Optional(t) => Ty::Optional(self.part(t, args, at, &mut open)),
            Ty::List(t) => Ty::List(self.part(t, args, at, &mut open)),
            Ty::Set(t) => Ty::Set(self.part(t, args, at, &mut open)),
            Ty::Task(t) => Ty::Task(self.part(t, args, at, &mut open)),
            Ty::Map(k, v) => {
                let k = self.part(k, args, at, &mut open);
                Ty::Map(k, self.part(v, args, at, &mut open))
            }
            Ty::Tuple(ts) => Ty::Tuple(self.parts(&ts, args, at, &mut open)),
            Ty::Func {
                is_async,
                params,
                ret,
            } => Ty::Func {
                is_async,
                params: self.parts(&params, args, at, &mut open),
                ret: self.part(ret, args, at, &mut open),
            },
            Ty::Struct(id, ts) => {
                let params = self.parts(&ts, args, at, &mut open);
                Ty::Struct(self.struct_id(id, params, at), Vec::new())
            }
            Ty::Enum(id, ts) => {
                let params = self.parts(&ts, args, at, &mut open);
                Ty::Enum(self.enum_id(id, params, at), Vec::new())
            }
            Ty::Refined(id) => Ty::Refined(self.refined_id(id)),
            Ty::Opaque(id) => {
                let name = self.old.opaques[id].name;
                let named = self.with_args(name, args);
                open = named != name;
                Ty::Opaque(if open {
                    self.opaque_named(id, named)
                } else {
                    self.opaque_id(id)
                })
            }
            Ty::Service(service, comp) => {
                let service = self.service_id(service);
                Ty::Service(service, self.instance(comp, args, &mut open, at))
            }
            Ty::Rendered(comp) => {
                let needed = self.old.comps[comp].generics.len();
                if needed > args.params.len() && !self.rendered.contains_key(&comp) {
                    // The local for a `render` further down, which will say what it is.
                    return crate::TypeTable::ERROR;
                }
                Ty::Rendered(self.instance(comp, args, &mut open, at))
            }
            Ty::ScenePart => Ty::View,
            Ty::StateRef(comp) => Ty::StateRef(self.instance(comp, args, &mut open, at)),
            Ty::TransitionRef(comp) => Ty::TransitionRef(self.instance(comp, args, &mut open, at)),
            other => other,
        };
        let new = self.new.types.intern(new);
        if !open {
            self.closed[id.index()] = Some(new);
        }
        new
    }

    fn part(&mut self, id: TyId, args: &Args, at: Span, open: &mut bool) -> TyId {
        let new = self.ty(id, args, at);
        *open |= self.closed[id.index()].is_none();
        new
    }

    fn parts(&mut self, ids: &[TyId], args: &Args, at: Span, open: &mut bool) -> Vec<TyId> {
        ids.iter()
            .map(|id| self.part(*id, args, at, open))
            .collect()
    }

    /// The instance of a component that a type mentions. Types have no place for type arguments, so for a generic one it is that of
    /// the code around, inside of the component, or the one rendered last, in tests.
    fn instance(
        &mut self,
        comp: crate::CompId,
        args: &Args,
        open: &mut bool,
        at: Span,
    ) -> crate::CompId {
        let count = self.old.comps[comp].generics.len();
        if count == 0 {
            return self.comp_id(comp, Vec::new(), at);
        }
        *open = true;
        if let Some(rendered) = self.rendered.get(&comp) {
            return *rendered;
        }
        let params = args.params.iter().copied().take(count).collect();
        self.comp_id(comp, params, at)
    }

    /// Whether `pattern`, a type of the old program, can be `actual`, a type of the new one. Fills in what its type parameters are.
    pub(super) fn unify(
        &mut self,
        pattern: TyId,
        actual: TyId,
        bound: &mut Vec<Option<TyId>>,
    ) -> bool {
        let old = self.old.types.get(pattern).clone();
        let new = self.new.types.get(actual).clone();
        match (old, new) {
            (Ty::Param(i, _), _) => {
                let i = i as usize;
                if bound.len() <= i {
                    bound.resize(i + 1, None);
                }
                *bound[i].get_or_insert(actual) == actual
            }
            (Ty::Optional(a), Ty::Optional(b))
            | (Ty::List(a), Ty::List(b))
            | (Ty::Set(a), Ty::Set(b))
            | (Ty::Task(a), Ty::Task(b)) => self.unify(a, b, bound),
            (Ty::Map(k, v), Ty::Map(l, w)) => self.unify(k, l, bound) && self.unify(v, w, bound),
            (Ty::Tuple(a), Ty::Tuple(b)) => self.unify_all(&a, &b, bound),
            (
                Ty::Func {
                    is_async: a,
                    params: p,
                    ret: r,
                },
                Ty::Func {
                    is_async: b,
                    params: q,
                    ret: s,
                },
            ) => a == b && self.unify_all(&p, &q, bound) && self.unify(r, s, bound),
            (Ty::Struct(a, args), Ty::Struct(b, _)) => {
                let (origin, actual, _) = &self.origins.structs[b];
                let actual = actual.clone();
                *origin == a && self.unify_all(&args, &actual, bound)
            }
            (Ty::Enum(a, args), Ty::Enum(b, _)) => {
                let (origin, actual, _) = &self.origins.enums[b];
                let actual = actual.clone();
                *origin == a && self.unify_all(&args, &actual, bound)
            }
            (Ty::Refined(a), Ty::Refined(b)) => self.origins.refined[b] == a,
            (Ty::Opaque(a), Ty::Opaque(b)) => self.origins.opaques[b] == a,
            (Ty::ScenePart, Ty::View) => true,
            // These have no parts that differ between the programs.
            (old, new) => old == new,
        }
    }

    pub(super) fn unify_all(
        &mut self,
        patterns: &[TyId],
        actual: &[TyId],
        bound: &mut Vec<Option<TyId>>,
    ) -> bool {
        patterns.len() == actual.len()
            && patterns
                .iter()
                .zip(actual)
                .all(|(a, b)| self.unify(*a, *b, bound))
    }

    fn extent(&self, id: TyId) -> Extent {
        let all = |ids: &[TyId]| Extent::around(ids.iter().map(|id| self.extent(*id)));
        match self.new.types.get(id) {
            Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => all(&[*t]),
            Ty::Map(k, v) => all(&[*k, *v]),
            Ty::Tuple(ts) => all(ts),
            Ty::Func { params, ret, .. } => Extent::around([all(params), self.extent(*ret)]),
            Ty::Struct(id, _) => self.origins.structs[*id].2,
            Ty::Enum(id, _) => self.origins.enums[*id].2,
            _ => Extent { depth: 1, size: 1 },
        }
    }

    pub(super) fn extent_of_all(&self, ids: &[TyId]) -> Extent {
        Extent::around(ids.iter().map(|id| self.extent(*id)))
    }

    /// Whether type arguments aren't too large to be meant. Reports ones that are.
    pub(super) fn reasonable(&mut self, name: Symbol, params: &[TyId], at: Span) -> bool {
        let extent = self.extent_of_all(params);
        if extent.depth <= MOST_NESTED && extent.size <= LARGEST {
            return true;
        }
        let mut example = params
            .first()
            .map_or_else(String::new, |p| print::ty(&self.new, *p));
        if let Some((end, _)) = example.char_indices().nth(60) {
            example.truncate(end);
            example.push('…');
        }
        self.fail(
            Diagnostic::error(
                "generic.infinite",
                at,
                format!("`{name}` needs itself with ever larger types, so it can't be specialized."),
            )
            .note(format!("It got as far as `{name}<{example}>`."))
            .note("Generic code is copied for every type it is used with. A function or type that uses itself must do so with the same type arguments, or with ones from a fixed set."),
        );
        false
    }

    /// `Lanes<int>` for `Lanes<T>`. Opaque types have their type arguments only in their names.
    fn with_args(&self, name: Symbol, args: &Args) -> Symbol {
        let text = name.as_str();
        let Some(start) = text.find('<').filter(|_| !args.params.is_empty()) else {
            return name;
        };
        let mut out = text[..start].to_owned();
        let is_part = |c: char| c.is_alphanumeric() || c == '_';
        for part in text[start..].split_inclusive(|c| !is_part(c)) {
            let word = part.trim_end_matches(|c| !is_part(c));
            match self
                .names
                .iter()
                .position(|n| n.as_str() == word)
                .and_then(|i| args.params.get(i))
            {
                Some(ty) => out.extend([print::ty(&self.new, *ty).as_str(), &part[word.len()..]]),
                None => out.push_str(part),
            }
        }
        Symbol::new(&out)
    }

    /// `Pair<int, string>`
    pub(super) fn specialized(&self, name: Symbol, params: &[TyId]) -> Symbol {
        if params.is_empty() {
            return name;
        }
        // Too large to be printed in full, and reported right after.
        if self.extent_of_all(params).size > LARGEST {
            return name;
        }
        let params: Vec<String> = params.iter().map(|p| print::ty(&self.new, *p)).collect();
        Symbol::new(&format!("{name}<{}>", params.join(", ")))
    }
}
