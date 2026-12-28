//! Enums of the header that become enums in Mosaic. Flags, whose values are added up, stay constants, and so does an enum
//! that no function takes or gives.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::Decide;
use crate::c::said;
use crate::c::tree::{Constant, Enum, Kind, Ty};
use crate::model::{ForeignCase, ForeignEnum, Item, ItemKind, LeftOut, Type};
use crate::names::{is_case, snake};

/// Words in the name of an enum whose values are added up.
const FLAGS: &[&str] = &["flag", "mask", "bits"];

impl<'h> Decide<'h> {
    /// Gives a name to each enum that is one in Mosaic too.
    pub(super) fn name_enums(&mut self) {
        for (id, foreign) in self.find_enums() {
            let name = self.names.ty(foreign);
            self.enums.insert(id, (foreign, name));
        }
    }

    fn find_enums(&self) -> BTreeMap<usize, &'h str> {
        let tree = self.tree;
        let mut used = HashSet::new();
        for known in (self.known.iter()).filter(|known| self.wants(known.func.name)) {
            let sig = &known.func.sig;
            let params = sig.params.iter().map(|param| &param.ty);
            let places = params.clone().filter_map(|ty| tree.inner(ty));
            let all = params.chain([&sig.result]).chain(places);
            used.extend(all.filter_map(|ty| self.enum_of(ty)));
        }
        // C can leave any number in a field, and a struct with one that no case has would stop the program.
        let fields = tree.records.iter().filter_map(|it| it.fields.as_ref());
        for field in fields.flatten() {
            let mut ty = &field.ty;
            while let Kind::Array(of, _) = tree.bare(ty).kind {
                ty = of;
            }
            if let Some(id) = self.enum_of(ty) {
                used.remove(&id);
            }
        }
        let names = used.into_iter().filter_map(|id| {
            let it = &tree.enums[id];
            let typedefs = (tree.typedefs.iter()).filter(|(_, (ty, _))| ty.kind == Kind::Enum(id));
            // The first of several, so that each run gives the same.
            let name = (typedefs.map(|(name, _)| *name).min())
                .or(Some(it.tag).filter(|tag| !tag.is_empty()))?;
            let is_own = (it.constants.iter()).all(|constant| self.own.contains(&constant.at.file));
            (is_own && !is_flags(name, it) && cases(it).len() > 1).then_some((id, name))
        });
        names.collect()
    }

    /// The type of a number or of a case that a function gives. A newer version of the library can have more cases.
    pub(super) fn given_value(&self, ty: &Ty<'_>) -> Option<Type> {
        let case = self.enum_value(ty).map(Type::optional);
        case.or_else(|| self.number(ty))
    }

    /// The type of a case, if the enum is one in Mosaic.
    pub(super) fn enum_value(&self, ty: &Ty<'_>) -> Option<Type> {
        let (_, name) = self.enums.get(&self.enum_of(ty)?)?;
        Some(Type::Named(name.clone()))
    }

    /// The enum that a value of a type is one of.
    fn enum_of(&self, ty: &Ty<'_>) -> Option<usize> {
        match self.tree.bare(ty).kind {
            Kind::Enum(id) => Some(*id),
            _ => None,
        }
    }

    /// Declares an enum. `above` is the comment above it.
    pub(super) fn declared_enum(
        &mut self,
        id: usize,
        above: &str,
        left_out: &mut Vec<LeftOut>,
    ) -> Option<Item> {
        let tree = self.tree;
        let it = &tree.enums[id];
        let (foreign, name) = self.enums.get(&id)?.clone();
        let foreign = if tree.typedefs.contains_key(foreign) {
            foreign.to_owned()
        } else {
            format!("enum {foreign}")
        };
        let shown = cases(it);
        for constant in &it.constants {
            let reason = if constant.is_deprecated {
                "is deprecated"
            } else if shown.iter().all(|shown| shown.name != constant.name) {
                "is another name for a case"
            } else {
                continue;
            };
            left_out.push(LeftOut {
                name: constant.name.to_owned(),
                reason: reason.to_owned(),
            });
        }
        let names: Vec<&str> = shown.iter().map(|constant| constant.name).collect();
        let mut taken = BTreeSet::new();
        let cases = shown
            .iter()
            .zip(case_names(&names))
            .map(|(constant, mut name)| {
                while !taken.insert(name.clone()) {
                    name.push('_');
                }
                let docs = self.docs_of(constant, it, above);
                let said = said::read(&docs);
                let docs = if said.text.trim_end_matches('.') == constant.name
                    || super::constants::is_mark(&said.text)
                {
                    String::new()
                } else {
                    self.docs(&said.text)
                };
                ForeignCase {
                    name,
                    foreign: constant.name.to_owned(),
                    docs,
                }
            })
            .collect();
        let kind = ItemKind::Enum(ForeignEnum {
            name,
            foreign,
            cases,
        });
        Some(kind.item().docs(self.docs(&said::read(above).text)))
    }
}

/// The constants that are cases: the first one with each number.
fn cases<'a, 'h>(it: &'a Enum<'h>) -> Vec<&'a Constant<'h>> {
    let mut seen = HashSet::new();
    let known = it.constants.iter().filter(|it| !it.is_deprecated);
    // The compiler of C has the last word about a number that this reader can't compute.
    known
        .filter(|it| it.value.is_none_or(|value| seen.insert(value)))
        .collect()
}

/// Whether the values of an enum are added up: 1, 2, 4 and what they give together.
fn is_flags(name: &str, it: &Enum<'_>) -> bool {
    let name = name.to_lowercase();
    if FLAGS.iter().any(|word| name.contains(word)) {
        return true;
    }
    let values: Option<BTreeSet<i128>> = it.constants.iter().map(|it| it.value).collect();
    let Some(mut values) = values else {
        return false;
    };
    values.remove(&0);
    // 1, 2, 3 are counted.
    let is_counted = (1..).zip(&values).all(|(i, value)| i == *value);
    if is_counted || values.first().is_none_or(|first| *first < 0) {
        return false;
    }
    let single = values.iter().filter(|value| value.count_ones() == 1);
    let all = single.clone().fold(0, |all, value| all | value);
    // `0xffffffff` stands for all of them.
    let fits = |value: &i128| value & !all == 0 || value & all == all;
    single.count() > 1 && values.iter().all(fits)
}

/// The names of cases without what all of them begin with: `circle` for `SHAPE_CIRCLE`. One that can't stand alone keeps
/// the word in front: `shape_none`, `scancode_1`.
fn case_names(names: &[&str]) -> Vec<String> {
    let first = names.first().copied().unwrap_or_default();
    let same = |end: &usize| {
        names
            .iter()
            .all(|name| name.get(..*end) == first.get(..*end))
    };
    let ends = first.char_indices().filter(|(_, c)| *c == '_');
    let start = (ends.map(|(i, _)| i + 1))
        .filter(|end| same(end) && names.iter().all(|name| name.len() > *end))
        .next_back()
        .unwrap_or(0);
    let word = first[..start].trim_end_matches('_');
    let word = word.rsplit('_').next().unwrap_or_default();
    let all = names.iter().map(|name| {
        let short = snake(&name[start..]);
        let longer = format!("{}_{short}", snake(word));
        [short, longer]
            .into_iter()
            .find(|name| is_case(name))
            .unwrap_or_else(|| format!("{}_", snake(name)))
    });
    all.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::c::lexer::At;

    fn of(values: &[i128]) -> Enum<'static> {
        Enum {
            tag: "",
            base: None,
            constants: (values.iter())
                .map(|value| Constant {
                    name: "A",
                    value: Some(*value),
                    is_deprecated: false,
                    at: At::default(),
                })
                .collect(),
            at: At::default(),
        }
    }

    #[test]
    fn flags() {
        for (name, values, wanted) in [
            ("kind", &[0, 1, 2][..], false),
            ("kind", &[1, 2, 3], false),
            ("kind", &[1, 2], false),
            ("kind_flags", &[1, 2], true),
            ("kind", &[1, 2, 4], true),
            ("kind", &[0, 1, 2, 4, 7], true),
            ("kind", &[1, 2, 4, 0xffff_ffff], true),
            ("kind", &[-1, 1, 2, 4], false),
            ("kind", &[0, 64], false),
            ("kind", &[10, 20, 30], false),
            ("kind", &[0], false),
        ] {
            assert_eq!(is_flags(name, &of(values)), wanted, "{name} {values:?}");
        }
    }

    #[test]
    fn names_of_cases() {
        for (names, wanted) in [
            (&["SHAPE_NONE", "SHAPE_CIRCLE"][..], "shape_none circle"),
            (&["CURLE_OK", "CURLE_FAILED_INIT"], "ok failed_init"),
            (&["SDL_SCANCODE_A", "SDL_SCANCODE_1"], "a scancode_1"),
            (
                &["CXCursor_StructDecl", "CXCursor_EnumDecl"],
                "struct_decl enum_decl",
            ),
            (&["RED", "GREEN"], "red green"),
            (&["A_B", "A_B_C"], "b b_c"),
        ] {
            assert_eq!(case_names(names).join(" "), wanted);
        }
    }
}
