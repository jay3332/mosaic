//! Structs that cross the border by value.

use super::Decide;
use crate::c::tree::{Kind, Ty};
use crate::model::{Field, ItemKind, Struct, Type};

/// The most fields that a struct can have. One with more is the inside of the library, not something to pass around.
const FIELDS: usize = 32;

impl<'h> Decide<'h> {
    /// The struct for a type, if the library has a name for it and Mosaic a type for each field. Only then the name means
    /// something: `struct timeval` alone has none that a block could say.
    pub(super) fn structure(&mut self, ty: &Ty<'h>) -> Option<Type> {
        let Kind::Named(name) = ty.kind else {
            return None;
        };
        if let Some(known) = self.structs.get(name) {
            return known.is_some().then(|| Type::Named(name.to_owned()));
        }
        // One that is a part of itself isn't possible in C, but a broken header can say it.
        self.structs.insert(name, None);
        let item = self.fields(name, ty)?;
        self.structs.insert(name, Some(item));
        Some(Type::Named(name.to_owned()))
    }

    fn fields(&mut self, name: &'h str, ty: &Ty<'h>) -> Option<crate::model::Item> {
        let tree = self.tree;
        let Kind::Record(id) = *tree.bare(ty).kind else {
            return None;
        };
        let record = &tree.records[id];
        let all = record
            .fields
            .as_ref()
            .filter(|_| !record.is_union && !record.is_broken)?;
        if all.is_empty() || all.len() > FIELDS {
            return None;
        }
        let mut fields = Vec::new();
        // With all on one line, a comment is about the struct.
        let lines: Vec<u32> = all
            .iter()
            .map(|field| field.from.line)
            .chain([record.at.line])
            .collect();
        for field in all {
            if field.is_bits || field.name.is_empty() || !crate::names::is_usable(field.name) {
                return None;
            }
            let is_text = tree.inner(&field.ty).is_some_and(|of| {
                let of = tree.bare(of);
                *of.kind == Kind::Char && of.is_const
            }) && matches!(tree.bare(&field.ty).kind, Kind::Pointer(_));
            let ty = match self.number(&field.ty) {
                Some(ty) => ty,
                None if is_text => Type::String.optional(),
                None => self.structure(&field.ty)?,
            };
            let is_alone = lines
                .iter()
                .filter(|line| **line == field.from.line)
                .count()
                == 1;
            let said = if is_alone {
                crate::c::said::read(self.sources.of(tree, field.from, field.to))
            } else {
                crate::c::said::Said::default()
            };
            fields.push(Field {
                name: field.name.to_owned(),
                ty,
                can_leave_out: false,
                docs: self.docs(&said.text),
            });
        }
        // The name belongs to C, so there is no other one if this one is taken.
        self.names.keep(name).then_some(())?;
        let docs = tree
            .typedefs
            .get(name)
            .map(|(_, at)| *at)
            .filter(|at| self.own.contains(&at.file));
        let docs = docs.map_or(String::new(), |at| {
            let at = if record.at.file == at.file {
                record.at
            } else {
                at
            };
            let said = crate::c::said::read(self.sources.before(tree, at));
            self.docs(&said.text)
        });
        Some(
            ItemKind::Struct(Struct {
                name: name.to_owned(),
                fields,
            })
            .item()
            .docs(docs),
        )
    }
}
