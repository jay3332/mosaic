//! Giving something another name, everywhere.
//!
//! The change must not break anything, nor let a name mean something else. A new name that stands nowhere yet can't do that, so most changes
//! need no check. Every other one is made in memory, and the files with either name are checked again.

use std::collections::{BTreeMap, HashSet};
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
    let places = places_of(&before, id, &old, question.file());
    if let Some(span) = places
        .iter()
        .find(|span| !question.package().can_edit(span.file))
    {
        let file = in_package(question, span.file);
        return refuse(format!(
            "`{old}` is also in `{file}`, which isn't yours to change"
        ));
    }
    if !is_certain(&before, id, &places, &old, new) {
        check(question, &before, &places, new)?;
    }
    edits(question, &places, new)
}

/// Where a definition is called by a name. Another name for it in an import (`a as b`) stays, or is what is renamed in a file.
fn places_of(before: &Analysis, id: DefinitionId, name: &str, file: FileId) -> Vec<Span> {
    let is_alias = name != before.definition(id).name.as_str();
    let mut places: Vec<Span> = before
        .index()
        .references_to(id)
        .filter(|span| !is_alias || span.file == file)
        .filter(|span| !span.is_empty() && before.text(*span) == name)
        .collect();
    places.sort_by_key(|span| (span.file, span.start));
    places.dedup();
    places
}

/// Whether nothing can break or mean something else: nobody finds the definition by its name alone, everything that has the old name is
/// known, and nothing has the new one, neither here nor in the library.
fn is_certain(before: &Analysis, id: DefinitionId, places: &[Span], old: &str, new: &str) -> bool {
    let project = &before.project;
    if TokenKind::of_word(new) != TokenKind::Ident || is_looked_for(before, id) {
        return false;
    }
    let sources = project.sources();
    project.files().all(|file| {
        let text = &sources.file(file).text;
        let is_known = |at| is_known(before, id, places, Span::new(file, at, at));
        !has_word(text, new) && (project.is_std(file) || words(text, old).all(is_known))
    })
}

/// Whether it is known what a word means, and it isn't both what gets another name and something else.
fn is_known(before: &Analysis, id: DefinitionId, places: &[Span], at: Span) -> bool {
    let tokens = &before.project.parsed(at.file).tokens;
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
fn is_looked_for(before: &Analysis, id: DefinitionId) -> bool {
    use DefinitionKind as Kind;
    let definition = before.definition(id);
    if matches!(definition.kind, Kind::Let | Kind::Var | Kind::TypeParam) {
        return false;
    }
    let is_inside = |item: &&Item| {
        let (item, name) = (item.span, definition.span);
        item.start <= name.start && name.end <= item.end
    };
    let tree = before.project.tree(definition.span.file);
    let mut items = tree.items.iter();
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
    let renamed = Renamed::new(&question.project, places, new);
    // Files that have the new name already can be the ones where it means something else now.
    let sources = question.project.sources();
    let others = question.project.files().filter(|file| {
        let is_other = !question.project.is_std(*file) && !renamed.places.contains_key(file);
        is_other && sources.file(*file).text.contains(new)
    });
    let files: Vec<FileId> = renamed.places.keys().copied().chain(others).collect();
    let look = |project| {
        let analysis = Analysis::among(project, &files, question.stop);
        analysis.ok_or(Problem::Canceled)
    };
    let changed = look(renamed.project.clone())?;
    let full = question.package().full();
    let old = match full.filter(|full| Arc::ptr_eq(full, before)) {
        Some(full) => full.clone(),
        None => Arc::new(look(question.project.clone())?),
    };
    let Some(different) = renamed.different(&old, &changed, &files) else {
        return Ok(());
    };
    // The file that somebody looks at says it best.
    let first = different
        .iter()
        .min_by_key(|span| span.file != question.file());
    let place = first.map(|span| {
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

/// A project in which a name has become another one.
struct Renamed<'a> {
    project: Arc<Project>,
    new: &'a str,
    /// Where the old name was.
    places: BTreeMap<FileId, Vec<Span>>,
}

impl<'a> Renamed<'a> {
    fn new(before: &Project, all: &[Span], new: &'a str) -> Self {
        let mut project = before.clone();
        let mut places: BTreeMap<FileId, Vec<Span>> = BTreeMap::new();
        for span in all {
            places.entry(span.file).or_default().push(*span);
        }
        for (file, spans) in &places {
            let old = &before.sources().file(*file).text;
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
        Self {
            project: Arc::new(project),
            new,
            places,
        }
    }

    /// Where a place is now.
    fn moved(&self, span: Span) -> Span {
        moved(self.places.get(&span.file), span, self.new)
    }

    /// Where something in these files means something else now. `None` if nothing does, and nothing is wrong that wasn't before.
    fn different(&self, old: &Analysis, now: &Analysis, files: &[FileId]) -> Option<Vec<Span>> {
        let files: HashSet<FileId> = files.iter().copied().collect();
        // Everything has to refer to the same places as before.
        let means = |analysis: &Analysis, moved: &dyn Fn(Span) -> Span| {
            let index = analysis.index();
            let references = index.references.iter();
            let references = references.filter(|(span, _)| files.contains(&span.file));
            let mut all: Vec<(Span, Span)> = references
                .map(|(span, id)| (moved(*span), moved(index.definitions[*id].span)))
                .collect();
            all.sort_by_key(|(a, b)| (a.file, a.start, a.end, b.file, b.start));
            all
        };
        let (was, is) = (
            means(old, &|span| self.moved(span)),
            means(now, &|span| span),
        );
        // A look at some files finds only what is wrong with their code by itself.
        let errors = |analysis: &Analysis| {
            let all = analysis.checked.diagnostics.iter();
            let all = all.filter(|d| d.is_early && files.contains(&d.span.file));
            all.filter(|d| d.severity == Severity::Error).count()
        };
        if was == is && errors(now) <= errors(old) {
            return None;
        }
        let (old, new): (HashSet<_>, HashSet<_>) = (was.iter().collect(), is.iter().collect());
        let lost = was.iter().filter(|one| !new.contains(one));
        let added = is.iter().filter(|one| !old.contains(one));
        Some(lost.chain(added).map(|(span, _)| *span).collect())
    }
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
    use std::path::Path;
    use std::sync::Mutex;
    use std::{fs, thread};

    use mosaic_base::source::is_code;
    use mosaic_check::{LOOK_STACK, LibraryCode, Look, codes, look_on_this_thread, package};

    use super::*;

    /// How many definitions of one program get another name.
    const MOST: usize = 60;

    /// The programs of the checker's tests, and the examples.
    fn programs(root: &Path) -> Vec<(String, Project)> {
        let entries = |folder: &str| {
            let entries = fs::read_dir(root.join(folder)).expect("a folder");
            entries.map(|entry| entry.expect("an entry").path())
        };
        let mut all = Vec::new();
        for path in entries("crates/mosaic_check/tests/cases") {
            let text = fs::read_to_string(&path).expect("a text");
            for case in format!("\n{text}").split("\n## ").skip(1) {
                let (name, code) = case.split_once('\n').unwrap_or((case, ""));
                let code = code.lines().filter(|line| !line.starts_with(">>"));
                let code: String = code.flat_map(|line| [line, "\n"]).collect();
                let mut project = Project::new();
                let package = project.add_package("example", "example/");
                for (path, text) in codes::files(&code).into_iter().filter(|(p, _)| is_code(p)) {
                    project.add_file(package, path, text);
                }
                all.push((format!("{}, {name}", path.display()), project));
            }
        }
        for path in ["examples", "examples/apps"].into_iter().flat_map(entries) {
            let name = path.display().to_string();
            if is_code(&name) || path.join("mosaic.toml").exists() {
                all.push((name, package::load(&path).project));
            }
        }
        all
    }

    fn everything(project: &Arc<Project>) -> Analysis {
        let look = Look {
            library: LibraryCode::Used(&[]),
            ..Look::default()
        };
        let looked = look_on_this_thread(project, &look).expect("nothing stops it");
        Analysis {
            project: project.clone(),
            checked: looked.checked,
        }
    }

    /// Gives definitions of a program other names. Says how many there were, and how many of them needed no check.
    fn rename_in(project: Project, name: &str, words: &[&str]) -> (usize, usize) {
        let before = everything(&Arc::new(project));
        let own: Vec<FileId> = before
            .project
            .files()
            .filter(|file| !before.project.is_std(*file))
            .collect();
        let definitions = before.index().definitions.iter_enumerated();
        let of_program: Vec<_> = definitions
            .filter(|(_, d)| own.contains(&d.span.file) && d.kind != DefinitionKind::Module)
            .filter(|(_, d)| !d.span.is_empty())
            .collect();
        let step = of_program.len().div_ceil(MOST).max(1);
        let (mut all, mut certain) = (0, 0);
        for (i, (id, definition)) in of_program.into_iter().step_by(step).enumerate() {
            let old = definition.name.as_str();
            let places = places_of(&before, id, old, definition.span.file);
            // What the documentation has could be known to the checker, though nobody has declared it.
            let known = words.iter().cycle().skip(i * 7919 % words.len());
            let fitting = |new: &&&str| good_name(old, new).is_ok();
            let known = known.take(words.len()).find(fitting).expect("a word");
            let new = match i % 2 {
                0 => known,
                _ if old.starts_with(char::is_uppercase) => "Zyx_1",
                _ => "zyx_1",
            };
            all += 1;
            if !is_certain(&before, id, &places, old, new) {
                continue;
            }
            certain += 1;
            let renamed = Renamed::new(&before.project, &places, new);
            let after = everything(&renamed.project);
            assert_eq!(
                renamed.different(&before, &after, &own),
                None,
                "{name}: `{old}` to `{new}`"
            );
            let errors = |analysis: &Analysis, moved: &dyn Fn(Span) -> Span| -> Vec<_> {
                let all = analysis.checked.diagnostics.iter();
                let all = all.filter(|d| d.severity == Severity::Error);
                all.map(|d| (moved(d.span), d.code)).collect()
            };
            assert_eq!(
                errors(&before, &|span| renamed.moved(span)),
                errors(&after, &|span| span),
                "{name}: `{old}` to `{new}`"
            );
        }
        (all, certain)
    }

    #[test]
    fn what_needs_no_check_breaks_nothing() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let language = fs::read_to_string(root.join("docs/design/language.md")).expect("a text");
        let mut words: Vec<&str> = language
            .split(|c: char| c != '_' && !c.is_alphanumeric())
            .collect();
        words.sort_unstable();
        words.dedup();
        let programs = Mutex::new(programs(&root));
        let next = || programs.lock().expect("no other panicked").pop();
        let work = || {
            let mut sums = (0, 0);
            while let Some((name, project)) = next() {
                let (all, certain) = rename_in(project, &name, &words);
                sums = (sums.0 + all, sums.1 + certain);
            }
            sums
        };
        let threads = thread::available_parallelism().map_or(1, usize::from);
        let sums = thread::scope(|scope| {
            let start = |_| {
                let thread = thread::Builder::new().stack_size(LOOK_STACK);
                thread.spawn_scoped(scope, work).expect("a thread")
            };
            let threads: Vec<_> = (0..threads).map(start).collect();
            let sums = threads.into_iter().map(|t| t.join().expect("no panic"));
            sums.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        });
        println!("{} of {} names needed no check", sums.1, sums.0);
        assert!(sums.1 * 3 > sums.0, "{sums:?}");
    }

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
