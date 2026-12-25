//! Where something is used, in the whole package.

use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{FileId, Span};
use mosaic_check::{Definition, DefinitionId, DefinitionKind};
use mosaic_syntax::ast::ItemKind;

use crate::analysis::Analysis;
use crate::hover::name_at;
use crate::protocol::{Problem, Reply};
use crate::question::Question;

/// Answers `textDocument/references`.
pub fn reply(question: &Question, analysis: &Arc<Analysis>) -> Reply {
    let Some((name, _)) = name_at(analysis, question, question.offset()?) else {
        return Ok(Json::Null);
    };
    let (analysis, id) = everywhere(question, analysis, name)?;
    let declaration = analysis.definition(id).span;
    let with_declaration = question.params.at("context.includeDeclaration");
    let with_declaration = with_declaration.and_then(Json::as_bool) != Some(false);
    let project = &question.project;
    let is_in_library = project.is_std(question.file());
    let found = analysis.index().references_to(id);
    let found = found.filter(|span| match *span == declaration {
        true => with_declaration && !span.is_empty(),
        // Which of the library's code was checked is chance.
        false => !span.is_empty() && (is_in_library || !project.is_std(span.file)),
    });
    let found = found.filter_map(|span| question.location(span));
    Ok(Json::Arr(found.collect()))
}

/// What a name means, with everything that is said about it in the package. `analysis` knows the file of the name.
pub fn everywhere(
    question: &Question,
    analysis: &Arc<Analysis>,
    name: Span,
) -> Result<(Arc<Analysis>, DefinitionId), Problem> {
    let gone = || Problem::Refused("the name has no meaning".into());
    let find = |analysis: &Analysis| {
        let index = analysis.index();
        index.definition_at(name.file, name.start).ok_or_else(gone)
    };
    let id = find(analysis)?;
    let is_whole = question
        .package()
        .full()
        .is_some_and(|full| Arc::ptr_eq(full, analysis));
    if is_whole || is_of_one_file(question, analysis.definition(id)) {
        return Ok((analysis.clone(), id));
    }
    let word = analysis.definition(id).name;
    let files = files_with(question, word.as_str());
    let analysis = Analysis::among(question.project.clone(), &files, question.stop);
    let analysis = analysis.ok_or(Problem::Canceled)?;
    let id = find(&analysis)?;
    Ok((Arc::new(analysis), id))
}

/// Whether nothing outside of the document can refer to a definition: it is a variable, or in something that isn't exported.
fn is_of_one_file(question: &Question, definition: &Definition) -> bool {
    if definition.span.file != question.file() {
        return false;
    }
    match definition.kind {
        DefinitionKind::Let | DefinitionKind::Var | DefinitionKind::TypeParam => true,
        _ => {
            let mut items = question.parsed().module.items.iter();
            let item = items.find(|item| {
                item.span.start <= definition.span.start && definition.span.end <= item.span.end
            });
            // Values of a type can get further than its name.
            item.is_some_and(|item| {
                !item.exported
                    && matches!(
                        item.kind,
                        ItemKind::Func(_) | ItemKind::Const(_) | ItemKind::Component(_)
                    )
            })
        }
    }
}

/// The files that can refer to something with a name, because the name is in them. Those of the library count only when
/// they are what the question is about.
fn files_with(question: &Question, word: &str) -> Vec<FileId> {
    let project = &question.project;
    let sources = project.sources();
    let own = question.file();
    let is_in_library = project.is_std(own);
    let files = project.files().filter(|file| {
        *file == own
            || (is_in_library || !project.is_std(*file))
                && has_word(&sources.file(*file).text, word)
    });
    files.collect()
}

/// Whether a text has a word, and not just as a part of another one.
pub fn has_word(text: &str, word: &str) -> bool {
    words(text, word).next().is_some()
}

/// Where a word is in a text.
pub fn words(text: &str, word: &str) -> impl Iterator<Item = u32> {
    let is_part = |c: char| c == '_' || c.is_alphanumeric();
    // Most files don't have it, and finding out whether they do is several times faster than finding out where.
    let text = if text.contains(word) { text } else { "" };
    let all = text.match_indices(word).map(|(at, _)| at);
    let whole = all.filter(move |at| {
        !text[..*at].ends_with(is_part) && !text[at + word.len()..].starts_with(is_part)
    });
    whole.map(|at| at as u32)
}

#[cfg(test)]
mod tests {
    use super::has_word;

    #[test]
    fn words() {
        assert!(has_word("a.count_of(b)", "count_of"));
        assert!(!has_word("a.count_of(b)", "count"));
        assert!(!has_word("recount", "count"));
        assert!(has_word("recount count", "count"));
        assert!(!has_word("énom", "nom"));
        assert!(has_word("$nom", "nom"));
    }
}
