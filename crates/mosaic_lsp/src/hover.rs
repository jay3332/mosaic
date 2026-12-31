//! What something is, when the mouse points to it.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Span, obj};
use mosaic_check::library::MODULES;
use mosaic_check::{DefinitionId, DefinitionKind};
use mosaic_ir::{Ty, TyId, TypeTable};
use mosaic_syntax::ast::{Expr, ExprKind, ItemKind, ThemeEntry, TypeMember};
use mosaic_syntax::token::TokenKind;
use mosaic_tools::docs::{Entry, entry_of};

use crate::analysis::Analysis;
use crate::completion::words;
use crate::declared::{docs, item_at, short, signature};
use crate::facts;
use crate::pictures;
use crate::protocol::{Reply, markdown, range};
use crate::question::Question;
use crate::theme::Look;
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
    if let Some((span, text)) = word_at(question, offset) {
        return Ok(obj! {
            "contents" => markdown(text),
            "range" => range(question.source(), span),
        });
    }
    if let Some((span, text)) = not_imported(question, analysis, offset) {
        return Ok(obj! {
            "contents" => markdown(text),
            "range" => range(question.source(), span),
        });
    }
    Ok(Json::Null)
}

/// Something of the library that the program doesn't import yet, by its name alone.
fn not_imported(question: &Question, analysis: &Analysis, offset: u32) -> Option<(Span, String)> {
    let tokens = &question.parsed().tokens;
    let mut names = tokens.iter();
    let at = names.position(|t| t.kind.is_name() && t.span.touches(offset))?;
    let kind = |at: usize| tokens.get(at).map(|t| t.kind);
    let before = at.checked_sub(1).and_then(kind);
    let is_member = matches!(before, Some(TokenKind::Dot | TokenKind::QuestionDot));
    if is_member || kind(at + 1) == Some(TokenKind::Colon) {
        return None;
    }
    let span = tokens[at].span;
    let name = analysis.text(span);
    let mut all = analysis.index().definitions.iter_enumerated();
    let (id, _) = all.find(|(id, d)| d.name == name && home(analysis, *id).is_some())?;
    Some((span, about(analysis, id, None)))
}

/// What a word of the language means, or a setting of an app.
fn word_at(question: &Question, offset: u32) -> Option<(Span, String)> {
    let parsed = question.parsed();
    let first = parsed.tokens.partition_point(|t| t.span.end < offset);
    let mut near = parsed.tokens[first..].iter().enumerate().take(2);
    let (i, token) = near.find(|(_, t)| t.kind.is_word() && t.span.touches(offset))?;
    let text = |span: Span| &question.text()[span.start as usize..span.end as usize];
    let name = text(token.span);
    if let Some(path) = path_to(&parsed.module, token.span) {
        return Some((token.span, name_in(&path, name)?));
    }
    // `async computed` is something else than `async`.
    let at = first + i;
    let pairs = [(at, at + 1), (at.wrapping_sub(1), at)];
    let together = pairs.into_iter().find_map(|(first, second)| {
        let first = parsed.tokens.get(first)?.span;
        let second = parsed.tokens.get(second)?.span;
        let entry = entry_of(&format!("{} {}", text(first), text(second)))?;
        Some((first.to(second), entry))
    });
    let (span, entry) = match together {
        Some(together) => together,
        None => (token.span, entry_of(name)?),
    };
    Some((span, explained(text(span), entry)))
}

/// What a name means that no program has declared: a setting of an app, or a type of the language.
fn name_in(path: &[Node], name: &str) -> Option<String> {
    let is_app = matches!(path, [Node::Item(item), ..] if matches!(item.kind, ItemKind::App(_)));
    let is_window = match path {
        [_, Node::Setting(..), Node::Ident(_)] if is_app => false,
        [_, Node::Arg(_), Node::Ident(_)] if is_app => true,
        _ => {
            let is_type = path.iter().any(|node| matches!(node, Node::Type(_)));
            let entry = entry_of(name).filter(|entry| is_type && entry.kind == "type")?;
            return Some(explained(name, entry));
        }
    };
    let about = words::about_setting(name, is_window)?;
    let ty = words::type_of_setting(name, is_window)?;
    Some(format!("```mosaic\n{name}: {ty}\n```\n\n{about}"))
}

fn explained(name: &str, entry: &Entry) -> String {
    let mut out = format!("```mosaic\n{name}\n```\n\n{}", entry.docs);
    if let Some(example) = entry.example {
        out.push_str(&format!("\n\n```mosaic\n{example}\n```"));
    }
    out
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
    let is_of_window = matches!(path.as_slice(), [.., Node::Expr(e), Node::Ident(_)]
        if matches!(&e.kind, ExprKind::Member { object, .. }
            if matches!(&object.kind, ExprKind::Name(name) if *name == "window")));
    let docs = if is_of_window {
        facts::docs_of_window(text)
    } else {
        facts::docs(text).filter(|_| is_fact)
    };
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
    } else if let Some(module) = home(analysis, id) {
        out.push_str(&format!("\n\n*From `{module}`*"));
    }
    out
}

/// The public module of the library that something has to be imported from.
fn home(analysis: &Analysis, id: DefinitionId) -> Option<String> {
    let (project, definition) = (&analysis.project, analysis.definition(id));
    let (name, file) = (definition.name.as_str(), definition.span.file);
    if !project.is_std(file) || definition.parent.is_some() {
        return None;
    }
    let path = project.import_path(name, file, file)?;
    let module = MODULES.iter().find(|module| module.path() == path)?;
    module.names().any(|known| known == name).then_some(path)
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
    let types = &analysis.checked.program.types;
    // The type of a constant is only known when its value was checked, and what a color or an icon is can be seen without that.
    match analysis.type_of(id).map(|ty| types.get(ty)) {
        None | Some(Ty::Struct(..))
            if analysis.source(span.file).path.starts_with("std/icons/") =>
        {
            let path = pictures::icon_path(value)?;
            Some(pictures::icon(path, 48))
        }
        None | Some(Ty::Color) => {
            let color = pictures::color_of(value).or_else(|| token_color(analysis, id))?;
            Some(format!(
                "{} `{}`",
                pictures::swatch(color),
                pictures::hex(color)
            ))
        }
        Some(_) => None,
    }
}

/// The color of a token that is made from others.
fn token_color(analysis: &Analysis, id: DefinitionId) -> Option<u32> {
    let definition = analysis.definition(id);
    let (project, name) = (&analysis.project, definition.name);
    let path = path_to(
        &project.parsed(definition.span.file).module,
        definition.span,
    )?;
    let group = path.iter().find_map(|node| match node {
        Node::ThemeEntry(ThemeEntry::Group(group, _)) => Some(group.name),
        _ => None,
    })?;
    let color = Look::of(project).color(group, name);
    // Where the theme of the app has none, it is that of the one that declares it.
    color.or_else(|| {
        let declared = analysis.definition(definition.parent?).name;
        Look::with(project, Some(declared)).color(group, name)
    })
}

/// The value in the declaration of a constant or token.
pub fn value_of(analysis: &Analysis, name: Span) -> Option<&Expr> {
    let parsed = analysis.project.parsed(name.file);
    let item = item_at(&parsed.module.items, name.start)?;
    if let ItemKind::Extend(extend) = &item.kind {
        // Icons are the longest list that there is.
        let find = |member: &TypeMember| match member {
            TypeMember::Const { decl: c, .. } => c.name.span.start,
            TypeMember::Computed { name, .. } | TypeMember::Type { name, .. } => name.span.start,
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
