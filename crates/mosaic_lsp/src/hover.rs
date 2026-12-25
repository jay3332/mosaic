//! What something is, when the mouse points to it.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::{DefinitionId, DefinitionKind};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{Expr, ExprKind, ItemKind, ThemeEntry, TypeMember};
use mosaic_syntax::token::TokenKind;

use crate::analysis::Analysis;
use crate::declared::{docs, item_at, short, signature};
use crate::facts;
use crate::pictures;
use crate::protocol::{Reply, markdown, range};
use crate::question::Question;
use crate::walk::{Node, parts, path_to};

/// Answers `textDocument/hover`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let offset = question.offset()?;
    if let Some((span, id)) = name_at(analysis, question, offset) {
        let ty = use_type(analysis, span, id);
        let given = value_here(question, analysis, span, id);
        return Ok(obj! {
            "contents" => markdown(given.unwrap_or_else(|| about(analysis, id, ty))),
            "range" => range(question.source(), span),
        });
    }
    // Names that are built into the language have no definition, but a type.
    let mut names = question.parsed().tokens.iter();
    let is_name = |kind: TokenKind| kind.is_name() || kind == TokenKind::StrName;
    if let Some(token) = names.find(|t| is_name(t.kind) && t.span.touches(offset))
        && let Some(text) = built_in(question, analysis, token.span)
    {
        return Ok(obj! {
            "contents" => markdown(text),
            "range" => range(question.source(), token.span),
        });
    }
    Ok(Json::Null)
}

/// About a name that nothing declares: its type, and what it says if it is a fact.
fn built_in(question: &Question, analysis: &Analysis, name: Span) -> Option<String> {
    let text = analysis.text(name).trim_start_matches('$');
    let ty = type_ending(analysis, name);
    let ty = ty.filter(|ty| *ty != TypeTable::ERROR && *ty != TypeTable::VOID);
    let path = path_to(&question.parsed().module, name)?;
    let is_member = matches!(path.as_slice(), [.., Node::Expr(e), Node::Ident(_)]
        if matches!(e.kind, ExprKind::Member { .. }));
    let is_explored = matches!(path.as_slice(), [Node::Item(item), ..]
        if matches!(item.kind, ItemKind::Explore(_)));
    let is_fact = is_member || is_explored || ty.is_some();
    let docs = facts::docs(text).filter(|_| is_fact);
    let head = match (facts::call(text).filter(|_| is_member), ty) {
        (Some(call), _) => call.to_owned(),
        (None, Some(ty)) => format!("{text}: {}", analysis.show(ty)),
        (None, None) => docs.map(|_| text.to_owned())?,
    };
    let docs = docs.map(|docs| format!("\n\n{docs}")).unwrap_or_default();
    Some(format!("```mosaic\n{head}\n```{docs}"))
}

/// About a token where a theme gives it another value than the theme that declares it.
fn value_here(
    question: &Question,
    analysis: &Analysis,
    span: Span,
    id: DefinitionId,
) -> Option<String> {
    if analysis.definition(id).span == span {
        return None;
    }
    let path = path_to(&question.parsed().module, span)?;
    let [
        ..,
        Node::ThemeEntry(ThemeEntry::Group(group, _)),
        Node::ThemeEntry(ThemeEntry::Token(token)),
        _,
    ] = path.as_slice()
    else {
        return None;
    };
    let value = short(analysis.text(token.value.span));
    let ty = analysis.type_of(id).map(|ty| analysis.show(ty));
    let ty = ty.map(|ty| format!(": {ty}")).unwrap_or_default();
    let mut out = format!(
        "```mosaic\n{}.{}{ty} = {value}\n```",
        group.name, token.name.name
    );
    let color = pictures::color_of(&token.value);
    let color = color.map(|color| {
        let picture = pictures::swatch(color);
        format!("{picture} `{}`", pictures::hex(color))
    });
    let docs = docs(analysis, id);
    let of = of(analysis, id);
    let parts = color.iter().map(String::as_str).chain([docs]);
    for part in parts.chain(of.as_deref()).filter(|part| !part.is_empty()) {
        out.push_str("\n\n");
        out.push_str(part);
    }
    Some(out)
}

/// The name at a position, and what it refers to.
pub fn name_at(
    analysis: &Analysis,
    question: &Question,
    offset: u32,
) -> Option<(Span, DefinitionId)> {
    let file = question.file();
    let id = analysis.index().definition_at(file, offset)?;
    // Modules are declared by a whole file, which has no name in itself.
    let references = &analysis.index().references;
    let after = references.partition_point(|(s, _)| (s.file, s.start) <= (file, offset));
    let mut near = references[..after].iter().rev().take(4);
    let span = near.find(|(span, to)| *to == id && span.touches(offset))?.0;
    (!span.is_empty()).then_some((span, id))
}

/// The type of what stands in a place, if that says more than the definition: `List<int>` for something that is
/// declared as `List<T>`.
fn use_type(analysis: &Analysis, name: Span, id: DefinitionId) -> Option<TyId> {
    let definition = analysis.definition(id);
    let is_value = matches!(
        definition.kind,
        DefinitionKind::Field
            | DefinitionKind::Computed
            | DefinitionKind::Cell
            | DefinitionKind::Param
            | DefinitionKind::Let
            | DefinitionKind::Var
            | DefinitionKind::Const
    );
    if !is_value || definition.span == name {
        return None;
    }
    let ty = type_ending(analysis, name)?;
    (Some(ty) != analysis.type_of(id) && ty != TypeTable::ERROR).then_some(ty)
}

/// The type of the smallest expression that ends with a name.
pub fn type_ending(analysis: &Analysis, name: Span) -> Option<TyId> {
    let types = &analysis.index().types;
    let after = types.partition_point(|(s, _)| (s.file, s.start) <= (name.file, name.start));
    let before = types[..after]
        .iter()
        .rev()
        .take_while(|(s, _)| s.file == name.file);
    // What starts far before the name is a whole block.
    let mut near = before.take(64).filter(|(s, _)| s.end == name.end);
    near.next().map(|(_, ty)| *ty)
}

/// The signature and documentation of a definition.
pub fn about(analysis: &Analysis, id: DefinitionId, here: Option<TyId>) -> String {
    let mut out = format!("```mosaic\n{}\n```", signature(analysis, id));
    if let Some(ty) = here {
        let definition = analysis.definition(id);
        let is_known = signature(analysis, id).ends_with(&analysis.show(ty));
        if definition.kind != DefinitionKind::Const && !is_known {
            out.push_str(&format!("\n\nHere: `{}`", analysis.show(ty)));
        }
    }
    if let Some(picture) = picture(analysis, id) {
        out.push_str("\n\n");
        out.push_str(&picture);
    }
    let docs = docs(analysis, id);
    if !docs.is_empty() {
        out.push_str("\n\n");
        out.push_str(docs);
    }
    if let Some(of) = of(analysis, id) {
        out.push_str("\n\n");
        out.push_str(&of);
    }
    out
}

/// Where a definition of another module comes from.
fn of(analysis: &Analysis, id: DefinitionId) -> Option<String> {
    let definition = analysis.definition(id);
    if matches!(
        definition.kind,
        DefinitionKind::Module | DefinitionKind::Param
    ) {
        return None;
    }
    let parent = analysis.definition(definition.parent?);
    match parent.kind {
        DefinitionKind::Module | DefinitionKind::Func => None,
        _ => Some(format!("*In `{}`*", parent.name)),
    }
}

/// A picture of an icon or color.
pub fn picture(analysis: &Analysis, id: DefinitionId) -> Option<String> {
    let definition = analysis.definition(id);
    let span = definition.span;
    let value = value_of(analysis, span)?;
    match analysis.checked.program.types.get(analysis.type_of(id)?) {
        Ty::Color => {
            let color = pictures::color_of(value)?;
            Some(format!(
                "{} `{}`",
                pictures::swatch(color),
                pictures::hex(color)
            ))
        }
        Ty::Struct(..) if analysis.source(span.file).path.starts_with("std/icons/") => {
            let path = pictures::icon_path(value)?;
            Some(pictures::icon(path, 48))
        }
        _ => None,
    }
}

/// The value in the declaration of a constant or token.
pub fn value_of(analysis: &Analysis, name: Span) -> Option<&Expr> {
    let parsed = analysis.project.parsed(name.file);
    let item = item_at(&parsed.module.items, name.start)?;
    if let ItemKind::Extend(extend) = &item.kind {
        // Icons are the longest list that there is.
        let find = |member: &TypeMember| match member {
            TypeMember::Const { decl: c, .. } => c.name.span.start,
            TypeMember::Computed { name, .. } => name.span.start,
            TypeMember::Func(func) => func.name.span.start,
        };
        let at = extend
            .members
            .binary_search_by_key(&name.start, find)
            .ok()?;
        return match &extend.members[at] {
            TypeMember::Const { decl: c, .. } => Some(&c.value),
            _ => None,
        };
    }
    let mut todo = vec![Node::Item(item)];
    while let Some(node) = todo.pop() {
        let mut found = None;
        let mut is_named = false;
        parts(node, &mut |part| match part {
            Node::Ident(ident) if ident.span == name => is_named = true,
            Node::Expr(value) if is_named && found.is_none() => found = Some(value),
            part => {
                if part
                    .span()
                    .is_none_or(|s| s.start <= name.start && name.end <= s.end)
                {
                    todo.push(part);
                }
            }
        });
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Whether an expression says by itself what type it has.
pub fn is_obvious(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Number(_)
        | ExprKind::Bool(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Raw(_)
        | ExprKind::Color(_) => true,
        ExprKind::Paren(value) | ExprKind::Unary(_, value) => is_obvious(value),
        // `Letter(…)` makes a `Letter`.
        ExprKind::Call(call) => match &call.callee.kind {
            ExprKind::Name(name) => name.as_str().starts_with(char::is_uppercase),
            _ => false,
        },
        _ => false,
    }
}
