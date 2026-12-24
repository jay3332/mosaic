//! Where something is declared.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::{DefinitionId, DefinitionKind};
use mosaic_ir::{Ty, TyId};

use crate::analysis::Analysis;
use crate::hover::{name_at, type_ending};
use crate::protocol::{Reply, range};
use crate::question::Question;

/// Answers `textDocument/definition`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let found = name_at(analysis, question, question.offset()?);
    Ok(match found {
        Some((name, id)) => place(question, name, &[analysis.definition(id).span]),
        None => Json::Null,
    })
}

/// Answers `textDocument/typeDefinition`.
pub fn of_type(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let offset = question.offset()?;
    let mut name = Span::new(question.file(), offset, offset);
    let mut ty = analysis
        .index()
        .type_at(question.file(), offset)
        .map(|(_, ty)| ty);
    if let Some((span, id)) = name_at(analysis, question, offset) {
        name = span;
        ty = analysis.type_of(id).or(type_ending(analysis, span));
    }
    let Some(ty) = ty else {
        return Ok(Json::Null);
    };
    let mut found = Vec::new();
    named(analysis, ty, &mut found);
    let found: Vec<Span> = found
        .into_iter()
        .map(|id| analysis.definition(id).span)
        .collect();
    Ok(place(question, name, &found))
}

/// The types that a type is made of, as far as they are declared somewhere.
fn named(analysis: &Analysis, ty: TyId, found: &mut Vec<DefinitionId>) {
    let types = &analysis.checked.program.types;
    let parts = match types.get(ty) {
        Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) | Ty::Task(ty) => vec![*ty],
        Ty::Map(key, value) => vec![*key, *value],
        Ty::Tuple(parts) => parts.clone(),
        kind => {
            let program = &analysis.checked.program;
            let (name, declared) = match kind {
                Ty::Struct(id, _) => (program.structs[*id].name, Some(program.structs[*id].span)),
                Ty::Enum(id, _) => (program.enums[*id].name, Some(program.enums[*id].span)),
                Ty::Refined(id) => (program.refined[*id].name, Some(program.refined[*id].span)),
                Ty::Opaque(id) => (program.opaques[*id].name, None),
                _ => return,
            };
            let mut all = analysis.index().definitions.iter_enumerated();
            let of = all.find(|(_, definition)| {
                matches!(
                    definition.kind,
                    DefinitionKind::Struct
                        | DefinitionKind::Enum
                        | DefinitionKind::Refinement
                        | DefinitionKind::Opaque
                ) && definition.name == name
                    && declared.is_none_or(|span| {
                        span.file == definition.span.file && span.touches(definition.span.start)
                    })
            });
            found.extend(of.map(|(id, _)| id));
            return;
        }
    };
    parts
        .into_iter()
        .for_each(|part| named(analysis, part, found));
}

fn place(question: &Question, name: Span, found: &[Span]) -> Json {
    let places = found.iter().filter_map(|span| {
        let mut place = question.location(*span)?;
        if question.client.links {
            let get = |key: &str| place.get(key).cloned().unwrap_or_default();
            place = obj! {
                "originSelectionRange" => range(question.source(), name),
                "targetUri" => get("uri"),
                "targetRange" => get("range"),
                "targetSelectionRange" => get("range"),
            };
        }
        Some(place)
    });
    let places: Vec<Json> = places.collect();
    match places.is_empty() {
        true => Json::Null,
        false => places.into(),
    }
}
