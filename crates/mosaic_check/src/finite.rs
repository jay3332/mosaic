//! Types of which there is no value, because each one would contain another one: `struct A { next: A }`.
//!
//! Whether a struct or enum has values depends on which of its type parameters stand for types that have some. So the answers
//! belong to a declaration together with a set of parameters, and there are never more of them than uses in the program, also
//! for a type that contains itself with ever larger arguments.

use std::collections::hash_map::Entry;

use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{EnumId, Program, RefinedId, StructId, Ty, TyId};
use mosaic_syntax::ast::Ident;

use crate::checker::Checker;
use crate::hash::{Map, Set};
use crate::text::list_of_names;

/// Types with more parts than this only grow, and don't lead back to a declaration.
const LARGE: usize = 300;
/// How many types are looked at for the way back to a declaration.
const FAR: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Declared {
    Struct(StructId),
    Enum(EnumId),
}

/// A set of type parameters, by their places. All from the 64th on share the last bit.
type Params = u64;

/// A declaration, with the parameters that stand for types with values.
type Key = (Declared, Params);

/// What is known about types so far.
#[derive(Default)]
pub(crate) struct Finite {
    /// Whether there are values. What isn't settled yet has `false`.
    has_values: Map<Key, bool>,
    /// In the order in which they were found.
    keys: Vec<Key>,
}

/// What a value of a refinement type can't be without: an item for `T[2]`, and otherwise a value of the type below it.
fn needed(program: &Program, id: RefinedId) -> TyId {
    let refined = &program.refined[id];
    match (program.types.get(refined.base), refined.count) {
        (Ty::List(item), Some(1..)) => *item,
        _ => refined.base,
    }
}

impl Finite {
    /// Whether a type has values. Type parameters stand for types that do.
    pub(crate) fn has_values(&mut self, program: &Program, ty: TyId) -> bool {
        let from = self.keys.len();
        if self.holds(program, ty, Params::MAX) {
            return true;
        }
        // What is found first contains what is found later, so the answers come from the end.
        let mut next = from;
        while next < self.keys.len() {
            self.settle(program, next);
            next += 1;
        }
        loop {
            let count = self.keys.len();
            let mut has_news = false;
            for i in (from..count).rev() {
                has_news |= self.settle(program, i);
            }
            if !has_news && self.keys.len() == count {
                if self.holds(program, ty, Params::MAX) {
                    return true;
                }
                // With what is known about its arguments now, it can be another question than at first.
                if self.keys.len() == count {
                    return false;
                }
            }
        }
    }

    /// Looks at a declaration again. Says whether it has values, which wasn't known.
    fn settle(&mut self, program: &Program, i: usize) -> bool {
        let key = self.keys[i];
        if self.has_values[&key] {
            return false;
        }
        let (of, params) = key;
        let holds = match of {
            Declared::Struct(id) => {
                let mut fields = program.structs[id].fields.iter();
                fields.all(|field| self.holds(program, field.ty, params))
            }
            // One case is enough.
            Declared::Enum(id) => {
                let cases = &program.enums[id].cases;
                cases.is_empty()
                    || cases.iter().any(|case| {
                        let mut parts = case.payload.iter();
                        parts.all(|(_, ty)| self.holds(program, *ty, params))
                    })
            }
        };
        if holds {
            self.has_values.insert(key, true);
        }
        holds
    }

    /// Whether a type is known to have values if those type parameters do.
    fn holds(&mut self, program: &Program, ty: TyId, params: Params) -> bool {
        let (of, args) = match program.types.get(ty) {
            Ty::Param(i, _) => return params & bit(*i as usize) != 0,
            Ty::Struct(id, args) => (Declared::Struct(*id), args),
            Ty::Enum(id, args) => (Declared::Enum(*id), args),
            Ty::Tuple(parts) => return parts.iter().all(|part| self.holds(program, *part, params)),
            Ty::Refined(id) => return self.holds(program, needed(program, *id), params),
            // Whatever can be empty ends it.
            _ => return true,
        };
        let mut with = Params::MAX;
        for (i, arg) in args.iter().enumerate() {
            if !self.holds(program, *arg, params) {
                with &= !bit(i);
            }
        }
        let key = (of, with);
        if let Some(known) = self.has_values.get(&key) {
            return *known;
        }
        self.has_values.insert(key, false);
        self.keys.push(key);
        false
    }
}

fn bit(param: usize) -> Params {
    1 << param.min(Params::BITS as usize - 1)
}

/// Whether a type has more than `left` parts, which is counted down.
fn is_large(program: &Program, ty: TyId, left: &mut usize) -> bool {
    if *left == 0 {
        return true;
    }
    *left -= 1;
    match program.types.get(ty) {
        Ty::Struct(_, parts) | Ty::Enum(_, parts) | Ty::Tuple(parts) => {
            parts.iter().any(|part| is_large(program, *part, left))
        }
        Ty::Optional(part) | Ty::List(part) | Ty::Set(part) | Ty::Task(part) => {
            is_large(program, *part, left)
        }
        Ty::Map(key, value) => is_large(program, *key, left) || is_large(program, *value, left),
        Ty::Func { params, ret, .. } => {
            let mut parts = params.iter().chain([ret]);
            parts.any(|part| is_large(program, *part, left))
        }
        _ => false,
    }
}

/// A type, and the place of the part in it that leads on.
type Step = (TyId, Option<Span>);

impl Checker<'_> {
    /// Reports structs and enums that no value can have.
    pub(crate) fn infinite_types(&mut self) {
        let mut finite = Finite::default();
        let mut reported: Set<TyId> = Set::default();
        let structs = (0..self.structs.len()).map(|i| Declared::Struct(StructId(i as u32)));
        let enums = (0..self.enums.len()).map(|i| Declared::Enum(EnumId(i as u32)));
        for of in structs.chain(enums).collect::<Vec<_>>() {
            let (ty, name) = match of {
                Declared::Struct(id) => (self.struct_type(id), self.structs[id].ast.name),
                Declared::Enum(id) => match self.enums[id].ast {
                    Some(ast) => (self.enum_type(id), ast.name),
                    None => continue,
                },
            };
            if !reported.contains(&ty) {
                reported.extend(self.report_endless(ty, name, &mut finite));
            }
        }
    }

    /// Reports a type of which there is no value, for one that is made after the others.
    pub(crate) fn has_end(&mut self, ty: TyId, name: Ident) {
        self.report_endless(ty, name, &mut Finite::default());
    }

    /// Reports a type that contains itself. Gives all types on the way back to it, so that this is said once.
    fn report_endless(&mut self, ty: TyId, name: Ident, finite: &mut Finite) -> Vec<TyId> {
        if finite.has_values(&self.program, ty) {
            return Vec::new();
        }
        // Only types on the circle are reported. A type that contains itself with larger arguments needs infinitely many
        // copies, which is another mistake.
        let Some(path) = self.circle(ty, finite) else {
            return Vec::new();
        };
        let through: Vec<String> = path.iter().map(|(ty, _)| self.show(*ty)).collect();
        let what = match &through[1..] {
            [] => "without end".to_owned(),
            through if through.len() > 6 => {
                let names = through[..5].join("`, `");
                format!("through `{names}` and {} more", through.len() - 5)
            }
            through => format!("through {}", list_of_names(through.iter())),
        };
        let message = format!("every `{}` would contain another one, {what}", name.name);
        let mut diagnostic = Diagnostic::error("type.infinite", name.span, message);
        if let Some((_, Some(span))) = path.first() {
            diagnostic = diagnostic
                .label(*span, "this part")
                .note("an optional or a list can be empty, which ends it")
                .fix(
                    FixStatus::Likely,
                    "make this part optional",
                    span.at_end(),
                    "?",
                );
        }
        self.report(diagnostic);
        path.iter().map(|(step, _)| *step).collect()
    }

    /// The parts of every value of a type that have no values themselves, with the places where they are written.
    fn endless_parts(&mut self, ty: TyId, finite: &mut Finite) -> Vec<Step> {
        let (parts, args): (Vec<Step>, _) = match self.kind(ty).clone() {
            Ty::Struct(id, args) => {
                let types = self.program.structs[id].fields.iter().map(|f| f.ty);
                let spans = self.structs[id].ast.fields.iter().map(|f| Some(f.ty.span));
                (types.zip(spans).collect(), args)
            }
            Ty::Enum(id, args) => {
                let ast = self.enums[id].ast;
                let mut parts = Vec::new();
                for (i, case) in self.program.enums[id].cases.iter().enumerate() {
                    let written = ast.map_or(&[][..], |ast| &ast.cases[i].payload);
                    let spans = (0..).map(|i| written.get(i).map(|part| part.ty.span));
                    parts.extend(case.payload.iter().map(|(_, ty)| *ty).zip(spans));
                }
                (parts, args)
            }
            Ty::Tuple(parts) => (parts.iter().map(|part| (*part, None)).collect(), [].into()),
            Ty::Refined(id) => (vec![(needed(&self.program, id), None)], [].into()),
            _ => return Vec::new(),
        };
        let types: Vec<TyId> = parts.iter().map(|(ty, _)| *ty).collect();
        let types = self.subst_all(&types, &args, None);
        let parts = types.into_iter().zip(parts.iter().map(|(_, span)| *span));
        parts
            .filter(|(ty, _)| {
                !is_large(&self.program, *ty, &mut LARGE.clone())
                    && !finite.has_values(&self.program, *ty)
            })
            .collect()
    }

    /// The shortest way from a type back to itself through parts without which there is no value.
    fn circle(&mut self, to: TyId, finite: &mut Finite) -> Option<Vec<Step>> {
        // How each type was found first.
        let mut before: Map<TyId, Step> = Map::default();
        let mut open = vec![to];
        let mut next = 0;
        while next < open.len() && open.len() < FAR {
            let at = open[next];
            next += 1;
            for (part, span) in self.endless_parts(at, finite) {
                if part == to {
                    let mut path = vec![(at, span)];
                    while path[path.len() - 1].0 != to {
                        path.push(before[&path[path.len() - 1].0]);
                    }
                    path.reverse();
                    return Some(path);
                }
                if let Entry::Vacant(place) = before.entry(part) {
                    place.insert((at, span));
                    open.push(part);
                }
            }
        }
        None
    }
}
