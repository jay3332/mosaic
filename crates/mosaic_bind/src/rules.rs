//! What can cross the border to C and to JavaScript, by chapter 18 of the specification.
//!
//! The sides ask [`crosses`] to find out what they have to leave out. [`problems`] looks at a whole library before it is
//! written: what it finds is a mistake of this crate.

use std::collections::BTreeMap;

use crate::model::{
    Effect, Func, Handle, Item, ItemKind, Lang, Library, Origin, Pass, Struct, Type,
};
use crate::names;

/// Where a type stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// A parameter that isn't `out`.
    Param,
    /// A parameter with `out`.
    Out,
    /// The result of a function.
    Result,
    /// A field of a struct.
    Field,
    /// A constant.
    Const,
}

/// What a name of the library is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Named {
    /// A handle.
    Handle,
    /// A struct.
    Struct,
    /// An enum without payloads.
    Enum,
}

/// Whether a type can stand somewhere. `named` says what the names in it are.
pub fn crosses(lang: Lang, ty: &Type, place: Place, named: &dyn Fn(&str) -> Option<Named>) -> bool {
    match lang {
        Lang::C => crosses_to_c(ty, place, named),
        Lang::Js => match ty {
            Type::Void => place == Place::Result,
            Type::Result(of) => {
                place == Place::Result && (**of == Type::Void || is_js(of, place, named))
            }
            _ => place != Place::Out && is_js(ty, place, named),
        },
    }
}

fn crosses_to_c(ty: &Type, place: Place, named: &dyn Fn(&str) -> Option<Named>) -> bool {
    match ty {
        Type::Void => place == Place::Result,
        Type::Bool
        | Type::Int(_)
        | Type::Float
        | Type::Float32
        | Type::Char
        | Type::Color
        | Type::Dimension(_) => true,
        Type::String => place != Place::Out,
        Type::Bytes => place == Place::Param,
        Type::List(of) => {
            place == Place::Param && matches!(**of, Type::Int(_) | Type::Float | Type::Float32)
        }
        Type::Optional(of) => match &**of {
            Type::String => place != Place::Out,
            Type::Named(name) => match named(name) {
                Some(Named::Handle) => true,
                // For a number that no case has.
                Some(Named::Enum) => matches!(place, Place::Result | Place::Out),
                _ => false,
            },
            _ => false,
        },
        Type::Named(name) => {
            named(name).is_some_and(|it| it != Named::Enum || place != Place::Const)
        }
        Type::Map(..) | Type::Set(_) | Type::Tuple(_) | Type::Result(_) | Type::Func(..) => false,
    }
}

fn is_js(ty: &Type, place: Place, named: &dyn Fn(&str) -> Option<Named>) -> bool {
    // Inside of another value.
    let part = |ty: &Type| !matches!(ty, Type::Func(..)) && is_js(ty, place, named);
    match ty {
        Type::Void | Type::Result(_) => false,
        Type::Bool
        | Type::Int(_)
        | Type::Float
        | Type::Float32
        | Type::Char
        | Type::String
        | Type::Bytes
        | Type::Color
        | Type::Dimension(_) => true,
        Type::List(of) => part(of),
        Type::Set(of) => is_key(of, named),
        Type::Map(key, value) => is_key(key, named) && part(value),
        Type::Tuple(parts) => parts.len() > 1 && parts.iter().all(part),
        // JavaScript has nothing like `T??`.
        Type::Optional(of) => !matches!(**of, Type::Optional(_)) && is_js(of, place, named),
        Type::Func(params, result) => {
            matches!(place, Place::Param | Place::Result)
                && params.iter().all(part)
                && (**result == Type::Void || part(result))
        }
        Type::Named(name) => named(name).is_some(),
    }
}

/// Whether maps and sets can have it as a key. Handles aren't equal to anything. Structs and lists could be keys, but in
/// JavaScript two of them are never the same, so such a map isn't what the library means.
fn is_key(ty: &Type, named: &dyn Fn(&str) -> Option<Named>) -> bool {
    match ty {
        Type::Bool | Type::Int(_) | Type::Float | Type::Float32 | Type::Char | Type::String => true,
        Type::Named(name) => named(name) == Some(Named::Enum),
        _ => false,
    }
}

/// What the names of a library are.
pub fn names_of(library: &Library) -> BTreeMap<&str, Named> {
    let enums = library
        .enums
        .iter()
        .map(|it| (it.name.as_str(), Named::Enum));
    let types = library.items().filter_map(|item| match &item.kind {
        ItemKind::Handle(it) => Some((it.name.as_str(), Named::Handle)),
        ItemKind::Struct(it) => Some((it.name.as_str(), Named::Struct)),
        ItemKind::Enum(it) => Some((it.name.as_str(), Named::Enum)),
        ItemKind::Const(_) | ItemKind::Func(_) => None,
    });
    enums.chain(types).collect()
}

/// Everything in a library that the specification forbids. Empty for each one that the sides make.
pub fn problems(library: &Library) -> Vec<String> {
    let named = names_of(library);
    let mut rules = Rules {
        library,
        named,
        found: Vec::new(),
    };
    rules.all();
    rules.found
}

struct Rules<'a> {
    library: &'a Library,
    named: BTreeMap<&'a str, Named>,
    found: Vec<String>,
}

impl Rules<'_> {
    fn ensure(&mut self, holds: bool, problem: impl FnOnce() -> String) {
        if !holds {
            self.found.push(problem());
        }
    }

    fn ty(&mut self, what: &str, ty: &Type, place: Place) {
        let named = |name: &str| self.named.get(name).copied();
        let holds = crosses(self.library.lang(), ty, place, &named);
        self.ensure(holds, || format!("{what}: {ty:?} can't cross the border"));
    }

    fn all(&mut self) {
        let library = self.library;
        match &library.origin {
            Origin::C { .. } => {
                let holds = library.enums.is_empty();
                self.ensure(holds, || "an enum for C is in the block".into());
            }
            Origin::Js { package, version } => {
                self.ensure(library.helpers.is_empty(), || "only C has helpers".into());
                let is_enum = |item: &Item| matches!(item.kind, ItemKind::Enum(_));
                let holds = !library.items().any(is_enum);
                self.ensure(holds, || "only C has enums in the block".into());
                let holds = version.is_some() || package.starts_with("./");
                self.ensure(holds, || format!("{package:?} has no version"));
            }
        }
        let mut seen = Vec::new();
        let names = library.enums.iter().map(|it| it.name.as_str());
        for name in names.chain(library.items().map(|item| item.kind.name())) {
            self.name(name, "the block", &mut seen);
        }
        for it in &library.enums {
            self.cases(&it.name, it.cases.iter().map(String::as_str));
        }
        for item in library.items() {
            match &item.kind {
                ItemKind::Handle(it) => self.close(it),
                ItemKind::Struct(it) => self.fields(it),
                ItemKind::Enum(it) => {
                    self.cases(&it.name, it.cases.iter().map(|case| case.name.as_str()));
                }
                ItemKind::Const(it) => self.ty(&it.name, &it.ty, Place::Const),
                ItemKind::Func(it) => self.func(it),
            }
        }
    }

    fn name<'n>(&mut self, name: &'n str, place: &str, seen: &mut Vec<&'n str>) {
        self.ensure(names::is_usable(name), || {
            format!("{place}: `{name}` can't be a name")
        });
        self.once(name, place, seen);
    }

    fn once<'n>(&mut self, name: &'n str, place: &str, seen: &mut Vec<&'n str>) {
        self.ensure(!seen.contains(&name), || {
            format!("{place}: `{name}` is there twice")
        });
        seen.push(name);
    }

    fn cases<'n>(&mut self, of: &str, cases: impl Iterator<Item = &'n str>) {
        let mut seen = Vec::new();
        for case in cases {
            self.ensure(names::is_case(case), || {
                format!("{of}: `{case}` can't be the name of a case")
            });
            self.once(case, of, &mut seen);
        }
        self.ensure(!seen.is_empty(), || format!("`{of}` has no cases"));
    }

    /// `extern.close`
    fn close(&mut self, it: &Handle) {
        let Some(close) = &it.close else { return };
        let handle = Type::Named(it.name.clone());
        let holds = self.library.items().any(|item| match &item.kind {
            ItemKind::Func(func) => {
                let takes_it = matches!(func.params.as_slice(), [only] if only.ty == handle && only.pass == Pass::In);
                func.name == *close && takes_it && !matches!(func.effect, Effect::Acts { is_async: true, .. })
            }
            _ => false,
        });
        self.ensure(holds, || format!("`{close}` can't close a `{}`", it.name));
    }

    fn fields(&mut self, it: &Struct) {
        self.ensure(!it.fields.is_empty(), || {
            format!("`{}` has no fields", it.name)
        });
        let mut seen = Vec::new();
        for field in &it.fields {
            let name = &field.name;
            self.ensure(names::is_field(name), || {
                format!("{}: `{name}` can't be a name", it.name)
            });
            self.once(name, &it.name, &mut seen);
            self.ty(
                &format!("{}.{}", it.name, field.name),
                &field.ty,
                Place::Field,
            );
            let holds = !field.can_leave_out || matches!(field.ty, Type::Optional(_));
            self.ensure(holds, || {
                format!("{}.{} can't be `none`", it.name, field.name)
            });
        }
        let holds = !self.holds_itself(it, &it.name, 0);
        self.ensure(holds, || format!("`{}` is a part of itself", it.name));
    }

    /// Whether a struct has a field of its own type, directly or in another struct. A list or an optional would end it.
    fn holds_itself(&self, it: &Struct, name: &str, depth: usize) -> bool {
        let inner = |of: &str| {
            self.library.items().find_map(|item| match &item.kind {
                ItemKind::Struct(it) if it.name == of => Some(it),
                _ => None,
            })
        };
        it.fields.iter().any(|field| match &field.ty {
            Type::Named(of) if of == name => true,
            Type::Named(of) if depth < self.named.len() => {
                inner(of).is_some_and(|it| self.holds_itself(it, name, depth + 1))
            }
            _ => false,
        })
    }

    fn func(&mut self, it: &Func) {
        let mut seen = Vec::new();
        for param in &it.params {
            self.name(&param.name, &it.name, &mut seen);
            let place = if param.pass == Pass::Out {
                Place::Out
            } else {
                Place::Param
            };
            self.ty(&format!("{}({})", it.name, param.name), &param.ty, place);
            let holds = match param.pass {
                Pass::Optional => matches!(param.ty, Type::Optional(_)),
                Pass::Empty => param.ty == Type::String,
                Pass::In | Pass::Out => true,
            };
            self.ensure(holds, || {
                format!("{}({}) can't be left out", it.name, param.name)
            });
        }
        self.ty(&it.name, &it.result, Place::Result);
        let holds = crate::js::unsure(&it.result, &it.effect).is_none();
        self.ensure(holds, || {
            format!(
                "{} gives a function, and nobody promises that it has no effects",
                it.name
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Const, Field, Group, Int, Param};

    fn named(name: &str) -> Option<Named> {
        match name {
            "H" => Some(Named::Handle),
            "S" => Some(Named::Struct),
            "E" => Some(Named::Enum),
            _ => None,
        }
    }

    /// The table of the chapter: a type, and the places where it can stand: `p`arameter, `o`ut, `r`esult, `f`ield,
    /// `c`onstant.
    #[test]
    fn the_table() {
        let named_ty = |name: &str| Type::Named(name.into());
        let callback = Type::Func(vec![Type::Float], Box::new(Type::Void));
        for (ty, c, js) in [
            (Type::Void, "r", "r"),
            (Type::Bool, "porfc", "prfc"),
            (Type::Int(Int::Uint64), "porfc", "prfc"),
            (Type::String, "prfc", "prfc"),
            (Type::String.optional(), "prfc", "prfc"),
            (Type::Float.optional(), "", "prfc"),
            (Type::Bytes, "p", "prfc"),
            (Type::Bytes.optional(), "", "prfc"),
            (Type::Float.list(), "p", "prfc"),
            (Type::String.list(), "", "prfc"),
            (Type::Bool.list(), "", "prfc"),
            (
                Type::Map(Box::new(Type::String), Box::new(Type::Float)),
                "",
                "prfc",
            ),
            (
                Type::Map(Box::new(named_ty("H")), Box::new(Type::Float)),
                "",
                "",
            ),
            (Type::Set(Box::new(Type::String)), "", "prfc"),
            (Type::Set(Box::new(named_ty("E"))), "", "prfc"),
            (Type::Set(Box::new(named_ty("S"))), "", ""),
            (Type::Tuple(vec![Type::Float, Type::Bool]), "", "prfc"),
            (Type::Tuple(vec![Type::Float]), "", ""),
            (Type::Optional(Box::new(Type::Float.optional())), "", ""),
            (Type::Result(Box::new(Type::Void)), "", "r"),
            (Type::Result(Box::new(Type::Float)), "", "r"),
            (Type::Result(Box::new(Type::Float)).optional(), "", ""),
            (named_ty("H"), "porfc", "prfc"),
            (named_ty("H").optional(), "porfc", "prfc"),
            (named_ty("S"), "porfc", "prfc"),
            (named_ty("S").optional(), "", "prfc"),
            (named_ty("E"), "porf", "prfc"),
            (named_ty("E").optional(), "or", "prfc"),
            (named_ty("X"), "", ""),
            (callback.clone(), "", "pr"),
            (callback.clone().optional(), "", "pr"),
            (callback.list(), "", ""),
        ] {
            for (lang, wanted) in [(Lang::C, c), (Lang::Js, js)] {
                let places = [
                    (Place::Param, 'p'),
                    (Place::Out, 'o'),
                    (Place::Result, 'r'),
                    (Place::Field, 'f'),
                    (Place::Const, 'c'),
                ];
                let found: String = places
                    .iter()
                    .filter(|(place, _)| crosses(lang, &ty, *place, &named))
                    .map(|(_, c)| c)
                    .collect();
                assert_eq!(found, wanted, "{ty:?} in {lang:?}");
            }
        }
    }

    #[test]
    fn what_a_library_cannot_say() {
        let mut library = Library::new(Origin::Js {
            package: "x".into(),
            version: None,
        });
        let param = |name: &str, ty: Type, pass| Param {
            name: name.into(),
            ty,
            pass,
        };
        let func = |name: &str, params| {
            ItemKind::Func(Func {
                name: name.into(),
                foreign: None,
                params,
                result: Type::Void,
                effect: Effect::UNKNOWN,
            })
        };
        let kinds = vec![
            ItemKind::Handle(Handle {
                name: "H".into(),
                foreign: "h".into(),
                close: Some("f".into()),
            }),
            ItemKind::Struct(Struct {
                name: "S".into(),
                fields: vec![Field {
                    name: "in".into(),
                    ty: Type::Named("S".into()),
                    can_leave_out: true,
                    docs: String::new(),
                }],
            }),
            ItemKind::Const(Const {
                name: "f".into(),
                ty: Type::Named("Unknown".into()),
            }),
            func(
                "f",
                vec![
                    param("a", Type::Float, Pass::Optional),
                    param("a", Type::Float, Pass::Out),
                ],
            ),
        ];
        library.groups.push(Group {
            title: None,
            items: kinds.into_iter().map(ItemKind::item).collect(),
        });
        let found = problems(&library).join("\n");
        for part in [
            "\"x\" has no version",
            "the block: `f` is there twice",
            "`f` can't close a `H`",
            "S: `in` can't be a name",
            "S.in can't be `none`",
            "`S` is a part of itself",
            "f: Named(\"Unknown\") can't cross the border",
            "f(a) can't be left out",
            "f: `a` is there twice",
            "f(a): Float can't cross the border",
        ] {
            assert!(found.contains(part), "{part} isn't in\n{found}");
        }
        assert_eq!(found.lines().count(), 10, "{found}");
    }
}
