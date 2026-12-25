//! Giving something another name, everywhere.
//!
//! The change must not break anything, nor let a name mean something else. A new name that stands nowhere yet can't do that, so most changes
//! need no check. Every other one is made in memory, and the files with either name are checked again.

use std::collections::BTreeMap;
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{FileId, Severity, Span, obj};
use mosaic_check::{DefinitionId, DefinitionKind, Project};
use mosaic_syntax::ast::{Item, ItemKind};
use mosaic_syntax::parse;
use mosaic_syntax::token::TokenKind;

use crate::analysis::Analysis;
use crate::hover::name_at;
use crate::protocol::{Problem, Reply, range};
use crate::question::Question;
use crate::references::{everywhere, has_word, words};

/// Answers `textDocument/prepareRename`.
pub fn prepare(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let (span, id) = named(question, analysis)?;
    may_rename(question, analysis, id)?;
    Ok(obj! {
        "range" => range(question.source(), span),
        "placeholder" => analysis.text(span),
    })
}

/// Answers `textDocument/rename`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let (name, id) = named(question, analysis)?;
    may_rename(question, analysis, id)?;
    let new = question.params.get("newName").and_then(Json::as_str);
    let new = new.ok_or_else(|| Problem::Invalid("a rename needs `newName`".into()))?;
    let new = new.trim().trim_start_matches(['.', '$']);
    let old = analysis.text(name).to_owned();
    if new == old {
        return Ok(Json::Null);
    }
    good_name(&old, new)?;
    let (before, id) = everywhere(question, analysis, name)?;
    // Another name for it in an import (`a as b`) stays, or is what is renamed.
    let mut places: Vec<Span> = before
        .index()
        .references_to(id)
        .filter(|span| !span.is_empty() && before.text(*span) == old)
        .collect();
    let is_alias = old != before.definition(id).name.as_str();
    if is_alias {
        places.retain(|span| span.file == question.file());
    }
    places.sort_by_key(|span| (span.file, span.start));
    places.dedup();
    if let Some(span) = places
        .iter()
        .find(|span| !question.package().can_edit(span.file))
    {
        let file = in_package(question, span.file);
        return refuse(format!(
            "`{old}` is also in `{file}`, which isn't yours to change"
        ));
    }
    if !is_certain(&question.project, &before, id, &places, new) {
        check(question, &before, &places, new)?;
    }
    edits(question, &places, new)
}

/// Whether nothing can break or mean something else: nobody finds the definition by its name alone, everything that has the old name is
/// known, and nothing has the new one, neither here nor in the library.
fn is_certain(
    project: &Project,
    before: &Analysis,
    id: DefinitionId,
    places: &[Span],
    new: &str,
) -> bool {
    if TokenKind::of_word(new) != TokenKind::Ident || is_looked_for(project, before, id) {
        return false;
    }
    let sources = project.sources();
    let old = before.definition(id).name.as_str();
    project.files().all(|file| {
        let text = &sources.file(file).text;
        let is_known = |at| is_known(project, before, id, places, Span::new(file, at, at));
        !has_word(text, new) && (project.is_std(file) || words(text, old).all(is_known))
    })
}

/// Whether it is known what a word means, and it isn't both what gets another name and something else.
fn is_known(
    project: &Project,
    before: &Analysis,
    id: DefinitionId,
    places: &[Span],
    at: Span,
) -> bool {
    let tokens = &project.parsed(at.file).tokens;
    let next = tokens.partition_point(|token| token.span.end <= at.start);
    let token = tokens.get(next).filter(|t| t.span.start <= at.start);
    let is_name = |kind: TokenKind| kind.is_word() || kind == TokenKind::StrName;
    if !token.is_some_and(|token| is_name(token.kind)) {
        // In a comment or a text it means nothing.
        return true;
    }
    let mut meanings = before.index().definitions_at(at.file, at.start).peekable();
    let is_place = places
        .iter()
        .any(|place| place.start == at.start && place.file == at.file);
    meanings.peek().is_some() && meanings.all(|meaning| (meaning == id) == is_place)
}

/// Whether something else can look for a definition by its name: a trait for the functions of a type, a service for its members, or the
/// library for `arrange` in a layout.
fn is_looked_for(project: &Project, before: &Analysis, id: DefinitionId) -> bool {
    use DefinitionKind as Kind;
    let definition = before.definition(id);
    if matches!(definition.kind, Kind::Let | Kind::Var | Kind::TypeParam) {
        return false;
    }
    let is_inside = |item: &&Item| {
        let (item, name) = (item.span, definition.span);
        item.start <= name.start && name.end <= item.end
    };
    let mut items = project.tree(definition.span.file).items.iter();
    let Some(item) = items.find(is_inside) else {
        return true;
    };
    match &item.kind {
        ItemKind::Const(_) | ItemKind::Func(_) | ItemKind::Component(_) => false,
        ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Alias(_) | ItemKind::Extend(_) => {
            let is_of_trait = |id: DefinitionId| before.definition(id).kind == Kind::Trait;
            let mut all = before.index().definitions.iter();
            definition.kind == Kind::Param
                || all.any(|d| d.name == definition.name && d.parent.is_some_and(is_of_trait))
        }
        _ => true,
    }
}

fn refuse<T>(message: String) -> Result<T, Problem> {
    Err(Problem::Refused(message))
}

fn named(question: &Question, analysis: &Analysis) -> Result<(Span, DefinitionId), Problem> {
    match name_at(analysis, question, question.offset()?) {
        Some(found) => Ok(found),
        None => refuse("there is nothing here that has a name of its own".into()),
    }
}

fn may_rename(question: &Question, analysis: &Analysis, id: DefinitionId) -> Result<(), Problem> {
    let definition = analysis.definition(id);
    let name = definition.name;
    if definition.kind == DefinitionKind::Module {
        return refuse(format!("`{name}` is a file: rename that instead"));
    }
    if question.project.is_std(definition.span.file) {
        return refuse(format!("`{name}` belongs to the standard library"));
    }
    if !question.package().can_edit(definition.span.file) {
        return refuse(format!("`{name}` belongs to another package"));
    }
    Ok(())
}

fn good_name(old: &str, new: &str) -> Result<(), Problem> {
    if new.is_empty() {
        return refuse("the new name is empty".into());
    }
    let parsed = parse(FileId(0), new);
    let is_name = match parsed.tokens.as_slice() {
        [token, end] => {
            token.kind.is_name()
                && token.span.len() as usize == new.len()
                && end.kind == TokenKind::Eof
        }
        [token] => token.kind.is_name() && token.span.len() as usize == new.len(),
        _ => false,
    };
    if !is_name {
        return match TokenKind::of_word(new).is_keyword() {
            true => refuse(format!("`{new}` is a word of the language")),
            false => refuse(format!("`{new}` isn't a name")),
        };
    }
    // Names of types and components are told apart from others by their first letter.
    let is_upper = |name: &str| name.starts_with(char::is_uppercase);
    if is_upper(old) != is_upper(new) {
        let size = if is_upper(old) {
            "an upper-case"
        } else {
            "a lower-case"
        };
        return refuse(format!(
            "like `{old}`, the new name has to start with {size} letter"
        ));
    }
    Ok(())
}

/// Makes the change in memory, and refuses it if something would mean something else.
fn check(
    question: &Question,
    before: &Arc<Analysis>,
    places: &[Span],
    new: &str,
) -> Result<(), Problem> {
    let mut project = (*question.project).clone();
    let mut by_file: BTreeMap<FileId, Vec<Span>> = BTreeMap::new();
    for span in places {
        by_file.entry(span.file).or_default().push(*span);
    }
    for (file, spans) in &by_file {
        let old = &before.source(*file).text;
        let mut text = String::with_capacity(old.len());
        let mut done = 0;
        for span in spans {
            text.push_str(&old[done..span.start as usize]);
            text.push_str(new);
            done = span.end as usize;
        }
        text.push_str(&old[done..]);
        project.set_file(*file, text);
    }
    // Files that have the new name already can be the ones where it means something else now.
    let mut files: Vec<FileId> = by_file.keys().copied().collect();
    let sources = question.project.sources();
    for file in question.project.files() {
        let is_candidate = !question.project.is_std(file) && !by_file.contains_key(&file);
        if is_candidate && sources.file(file).text.contains(new) {
            files.push(file);
        }
    }
    let look = |project| Analysis::among(project, &files, question.stop);
    let changed = look(Arc::new(project)).ok_or(Problem::Canceled)?;
    let full = question.package().full();
    let old = match full.filter(|full| Arc::ptr_eq(full, before)) {
        Some(full) => full.clone(),
        None => Arc::new(look(question.project.clone()).ok_or(Problem::Canceled)?),
    };
    let moved = |span: Span| moved(by_file.get(&span.file), span, new);
    // Everything has to refer to the same places as before.
    let means = |analysis: &Analysis, moved: &dyn Fn(Span) -> Span| {
        let index = analysis.index();
        let references = index.references.iter();
        let mut all: Vec<(Span, Span)> = references
            .map(|(span, id)| (moved(*span), moved(index.definitions[*id].span)))
            .filter(|(span, _)| files.contains(&span.file))
            .collect();
        all.sort_by_key(|(a, b)| (a.file, a.start, a.end, b.file, b.start));
        all
    };
    let (was, is) = (means(&old, &moved), means(&changed, &|span| span));
    // A look at some files finds only what is wrong with their code by itself.
    let errors = |analysis: &Analysis| {
        let all = analysis.checked.diagnostics.iter();
        let all = all.filter(|d| d.is_early && files.contains(&d.span.file));
        all.filter(|d| d.severity == Severity::Error).count()
    };
    if was == is && errors(&changed) <= errors(&old) {
        return Ok(());
    }
    // The place that is nearest to whoever asks says the most.
    let first = |from: &[(Span, Span)], other: &[(Span, Span)]| {
        let mut all = from.iter().filter(|one| !other.contains(one));
        let own = all.clone().find(|(span, _)| span.file == question.file());
        own.or_else(|| all.next()).copied()
    };
    let (gone, new_ones) = (first(&was, &is), first(&is, &was));
    let is_own = |one: &(Span, Span)| one.0.file == question.file();
    let different = gone.filter(is_own).or(new_ones.filter(is_own));
    let different = different.or(gone).or(new_ones);
    let place = different.map(|(span, _)| {
        let file = changed.project.sources().file(span.file);
        let line = file.line_index(span.start) + 1;
        match span.file == question.file() {
            true => format!(" in line {line}"),
            false => format!(" in `{}`, line {line}", in_package(question, span.file)),
        }
    });
    let place = place.unwrap_or_default();
    refuse(format!("`{new}` already means something else{place}"))
}

/// The path of a file as somebody sees it in an editor: from the folder of its package.
fn in_package(question: &Question, file: FileId) -> String {
    let package = question.package();
    let place = package.workspace().and_then(|w| w.place(file));
    let inside = place.and_then(|place| place.strip_prefix(package.folder()?).ok());
    match inside {
        Some(inside) => inside.to_string_lossy().replace('\\', "/"),
        None => question.project.sources().file(file).path.clone(),
    }
}

/// Where a place is when the names before it have become longer or shorter.
fn moved(renamed: Option<&Vec<Span>>, span: Span, new: &str) -> Span {
    let Some(renamed) = renamed else {
        return span;
    };
    let new = new.len() as u32;
    let at = |offset: u32, is_end: bool| {
        let before = renamed
            .iter()
            .take_while(|r| r.end < offset || (r.end == offset && is_end));
        before.fold(offset, |at, r| at + new - r.len())
    };
    Span::new(span.file, at(span.start, false), at(span.end, true))
}

fn edits(question: &Question, places: &[Span], new: &str) -> Reply {
    let mut by_uri: Vec<(String, FileId, Vec<Json>)> = Vec::new();
    for span in places {
        let file = question.project.sources().file(span.file);
        let edit = crate::protocol::text_edit(file, *span, new);
        if let Some((_, _, edits)) = by_uri.last_mut().filter(|(_, last, _)| *last == span.file) {
            edits.push(edit);
        } else if let Some(uri) = question.packages.uri(question.package(), span.file) {
            by_uri.push((uri, span.file, vec![edit]));
        }
    }
    Ok(workspace_edit(
        by_uri.into_iter().map(|(uri, _, edits)| (uri, edits)),
    ))
}

/// Edits of several files.
pub fn workspace_edit(files: impl Iterator<Item = (String, Vec<Json>)>) -> Json {
    let changes = files.map(|(uri, edits)| (uri, Json::Arr(edits)));
    obj! { "changes" => Json::Obj(changes.collect()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(good_name("a", "b_2").is_ok());
        assert!(good_name("a", "größe").is_ok());
        assert!(good_name("a", "state").is_ok());
        assert!(good_name("Row", "Line").is_ok());
        for new in ["", "a b", "1a", "let", "a.b", "\"a\"", "A", "a//"] {
            assert!(good_name("a", new).is_err(), "{new}");
        }
        assert!(good_name("Row", "line").is_err());
    }

    #[test]
    fn places_after_a_rename() {
        let span = |start, end| Span::new(FileId(0), start, end);
        let renamed = vec![span(2, 4), span(8, 10)];
        for (old, new) in [
            (span(0, 1), span(0, 1)),
            (span(2, 4), span(2, 7)),
            (span(5, 7), span(8, 10)),
            (span(8, 10), span(11, 16)),
            (span(0, 12), span(0, 18)),
            (span(4, 4), span(4, 7)),
        ] {
            assert_eq!(moved(Some(&renamed), old, "abcde"), new);
        }
    }
}
