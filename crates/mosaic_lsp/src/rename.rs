//! Giving something another name, everywhere.
//!
//! The change must not break anything, nor let a name mean something else. A new name that nothing has yet can't do that, so most changes
//! need no check. Every other one is made in memory, and the files that it can matter to are checked again.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, FileId, Severity, Span, obj};
use mosaic_check::{DefinitionId, DefinitionKind, Project};
use mosaic_syntax::ast::{Item, ItemKind, MemberKind};
use mosaic_syntax::token::{Token, TokenKind};
use mosaic_syntax::{lex, parse};

use crate::analysis::Analysis;
use crate::hover::name_at;
use crate::protocol::{Problem, Reply, range};
use crate::question::Question;
use crate::references::{everywhere, words};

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
        check(question, &before, id, &places, new)?;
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

/// Words of other languages that say something here too, so nothing should be called so.
const FOREIGN: [&str; 4] = ["None", "nil", "null", "undefined"];

/// Whether nothing can break or mean something else: nobody finds the definition by its name alone, everything that has the old name is
/// known, and nothing that the definition could meet has the new one, neither here nor in the library.
fn is_certain(before: &Analysis, id: DefinitionId, places: &[Span], old: &str, new: &str) -> bool {
    let is_name = TokenKind::of_word(new) == TokenKind::Ident && !FOREIGN.contains(&new);
    if !is_name || is_looked_for(before, id) {
        return false;
    }
    let project = &before.project;
    let sources = project.sources();
    let is_near = is_near(before, id);
    project.files().all(|file| {
        let text = &sources.file(file).text;
        let is_apart = |at| is_apart(before, Span::new(file, at, at), is_near);
        let is_known = |at| is_known(before, id, places, Span::new(file, at, at));
        words(text, new).all(is_apart) && (project.is_std(file) || words(text, old).all(is_known))
    })
}

/// Whether code finds a definition before all that the language and the library know, and never after the dot of a value.
fn is_near(before: &Analysis, id: DefinitionId) -> bool {
    use DefinitionKind as Kind;
    let definition = before.definition(id);
    let is_of_component = |of| before.definition(of).kind == Kind::Component;
    match definition.kind {
        Kind::Let | Kind::Var | Kind::Param => true,
        Kind::Cell => definition.parent.is_some_and(is_of_component),
        _ => false,
    }
}

/// Whether a word is no code, or nothing that a name without a dot can mean, which is enough for what [`is_near`]: it stands after one, or
/// declares what is only found that way.
fn is_apart(before: &Analysis, at: Span, is_near: bool) -> bool {
    let project = &before.project;
    let is_std = project.is_std(at.file);
    let source = project.sources().file(at.file);
    let of_line: Vec<Token>;
    // No text or comment of the library goes over several lines, and its tokens aren't kept.
    let (tokens, start) = match is_std {
        true => {
            let line = source.line_index(at.start);
            of_line = lex(at.file, source.line_text(line)).tokens;
            (&of_line, source.line_start(line))
        }
        false => (&project.parsed(at.file).tokens, 0),
    };
    let Some(name) = name_in(tokens, at.start - start) else {
        return true;
    };
    if !is_near {
        return false;
    }
    let mut meanings = before.index().definitions_at(at.file, at.start);
    let is_after_dot = name > 0
        && matches!(
            tokens[name - 1].kind,
            TokenKind::Dot | TokenKind::QuestionDot
        );
    if is_after_dot {
        // Not all code of the library is checked, but what is wrong in there is no business of this program.
        return is_std || meanings.next().is_some();
    }
    let is_declared = |id: &DefinitionId| {
        let span = before.definition(*id).span;
        (span.file, span.start) == (at.file, at.start)
    };
    let is_of_type = |id: DefinitionId| {
        use DefinitionKind as Kind;
        matches!(before.definition(id).kind, Kind::Struct | Kind::Enum)
    };
    let is_found_after_dot = |id: DefinitionId| match before.definition(id).kind {
        DefinitionKind::Case => true,
        DefinitionKind::Cell => {
            let item = item_with(before, at);
            item.is_some_and(|item| matches!(item.kind, ItemKind::Theme(_)))
        }
        // Without a dot, only the type itself calls it.
        DefinitionKind::Func => is_std && before.definition(id).parent.is_some_and(is_of_type),
        _ => false,
    };
    if is_std {
        // The code of the library sees nothing of a program.
        return meanings.filter(is_declared).all(is_found_after_dot);
    }
    let is_apart = |id| is_declared(&id) && is_found_after_dot(id);
    meanings.next().is_some_and(is_apart) && meanings.next().is_none()
}

/// The number of the name at a place. In a comment or a text there is none.
fn name_in(tokens: &[Token], at: u32) -> Option<usize> {
    let next = tokens.partition_point(|token| token.span.end <= at);
    let token = tokens.get(next).filter(|t| t.span.start <= at)?;
    (token.kind.is_word() || token.kind == TokenKind::StrName).then_some(next)
}

/// Whether it is known what a word means, and it isn't both what gets another name and something else. A setting has no definition.
fn is_known(before: &Analysis, id: DefinitionId, places: &[Span], at: Span) -> bool {
    if name_in(&before.project.parsed(at.file).tokens, at.start).is_none() {
        return true;
    }
    let mut meanings = before.index().definitions_at(at.file, at.start).peekable();
    let place = places.binary_search_by_key(&(at.file, at.start), |p| (p.file, p.start));
    if meanings.peek().is_none() {
        return is_setting(before, at);
    }
    meanings.all(|meaning| (meaning == id) == place.is_ok())
}

/// Whether a word is the name of a setting of the app or of its window: `title = "Notes"`, `window Main(title: "Notes")`.
fn is_setting(before: &Analysis, at: Span) -> bool {
    let item = item_with(before, at);
    let Some(ItemKind::App(app)) = item.map(|item| &item.kind) else {
        return false;
    };
    let args = app.windows.iter().flat_map(|window| &window.args);
    let names = args.filter_map(|arg| arg.name);
    let mut names = names.chain(app.settings.iter().map(|(name, _)| *name));
    names.any(|name| name.span.start == at.start)
}

/// The item of a module that a place is in.
fn item_with(before: &Analysis, at: Span) -> Option<&Item> {
    let mut items = before.project.tree(at.file).items.iter();
    items.find(|item| item.span.start <= at.start && at.end <= item.span.end)
}

/// Whether something else can look for a definition by its name: a trait for the functions of a type, a service for its members, or the
/// library for `arrange` in a layout.
fn is_looked_for(before: &Analysis, id: DefinitionId) -> bool {
    use DefinitionKind as Kind;
    let definition = before.definition(id);
    if matches!(definition.kind, Kind::Let | Kind::Var | Kind::TypeParam) {
        return false;
    }
    let Some(item) = item_with(before, definition.span) else {
        return true;
    };
    match &item.kind {
        ItemKind::Const(_) | ItemKind::Func(_) => false,
        // Views in braces are for `children`, an address stands for `click`, and `bind` looks for the event that brings back a property.
        ItemKind::Component(component) => {
            let is_change = |name: &str| name == "change" || name.ends_with("_change");
            let mut members = component.members.iter();
            definition.name == "children"
                || members.any(|member| match &member.kind {
                    MemberKind::Event { name, .. } => {
                        name.span == definition.span || is_change(name.name.as_str())
                    }
                    _ => false,
                })
        }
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
    id: DefinitionId,
    places: &[Span],
    new: &str,
) -> Result<(), Problem> {
    let renamed = Renamed::new(&question.project, places, new);
    // Files that have the new name already can be the ones where it means something else now. Those that look for the old one don't have to
    // have either.
    let sources = question.project.sources();
    let is_looked_for = is_looked_for(before, id);
    let others = question.project.files().filter(|file| {
        let is_other = !question.project.is_std(*file) && !renamed.places.contains_key(file);
        is_other && (is_looked_for || sources.file(*file).text.contains(new))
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
    let place = |span: Span| {
        let file = changed.project.sources().file(span.file);
        let line = file.line_index(span.start) + 1;
        match span.file == question.file() {
            true => format!("in line {line}"),
            false => format!("in `{}`, line {line}", in_package(question, span.file)),
        }
    };
    // The file that somebody looks at says it best.
    let is_elsewhere = |span: Span| span.file != question.file();
    let other = different.others.iter().min_by_key(|s| is_elsewhere(**s));
    let mistakes = different.mistakes.iter();
    let mistake = mistakes.min_by_key(|(span, _)| is_elsewhere(*span));
    refuse(match (other, mistake) {
        (Some(other), _) => format!("`{new}` already means something else {}", place(*other)),
        (None, Some((at, message))) => {
            format!(
                "with this name, there is a mistake {}: {message}",
                place(*at)
            )
        }
        (None, None) => format!("`{new}` already means something else"),
    })
}

/// What another name would change.
#[derive(Debug, PartialEq)]
struct Different {
    /// Where something means something else then.
    others: Vec<Span>,
    /// What is wrong then, and wasn't before.
    mistakes: Vec<(Span, String)>,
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

    /// What is different in these files, if something is.
    fn different(&self, old: &Analysis, now: &Analysis, files: &[FileId]) -> Option<Different> {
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
        fn errors(analysis: &Analysis) -> impl Iterator<Item = &Diagnostic> {
            let all = analysis.checked.diagnostics.iter();
            all.filter(|d| d.is_early && d.severity == Severity::Error)
        }
        // What was wrong already can be wrong in another way.
        let line = |of: &Analysis, d: &Diagnostic| {
            let source = of.project.sources().file(d.span.file);
            (d.span.file, source.line_index(d.span.start))
        };
        let known: HashSet<(FileId, usize)> = errors(old).map(|d| line(old, d)).collect();
        let mistakes = errors(now)
            .filter(|d| files.contains(&d.span.file) && !known.contains(&line(now, d)))
            .map(|d| (d.span, d.message.clone()));
        let mistakes: Vec<(Span, String)> = mistakes.collect();
        if was == is && mistakes.is_empty() {
            return None;
        }
        let (old, new): (HashSet<_>, HashSet<_>) = (was.iter().collect(), is.iter().collect());
        let lost = was.iter().filter(|one| !new.contains(one));
        let added = is.iter().filter(|one| !old.contains(one));
        Some(Different {
            others: lost.chain(added).map(|(span, _)| *span).collect(),
            mistakes,
        })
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
    let at = |offset: u32| {
        let before = renamed.iter().take_while(|r| r.start < offset);
        before.fold(offset, |at, r| at + new - r.len())
    };
    Span::new(span.file, at(span.start), at(span.end))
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
    use std::collections::{BTreeSet, HashMap};
    use std::path::{Path, PathBuf};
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

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// The texts of all files in a folder and those in it.
    fn texts(folder: PathBuf) -> Vec<String> {
        let (mut texts, mut folders) = (Vec::new(), vec![folder]);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).expect("a folder") {
                let path = entry.expect("an entry").path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => texts.push(fs::read_to_string(path).expect("a text")),
                }
            }
        }
        texts
    }

    fn names_in(text: &str) -> impl Iterator<Item = &str> {
        let names = text.split(|c: char| c != '_' && !c.is_alphanumeric());
        names.filter(|name| TokenKind::of_word(name) == TokenKind::Ident)
    }

    /// All names that stand between quotes in the parser and the checker. They look for some of them.
    fn quoted() -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for part in ["crates/mosaic_syntax/src", "crates/mosaic_check/src"] {
            for text in texts(root().join(part)) {
                let quoted = text.split('"').filter(|q| !q.contains([' ', '\n']));
                names.extend(quoted.flat_map(names_in).map(str::to_owned));
            }
        }
        names
    }

    /// Gives definitions of a program other names, and says which ones needed no check though something broke. Also how many names were
    /// ones that nothing has, and how many of those needed no check.
    fn rename_in(project: Project, name: &str, known: &[String]) -> (usize, usize, Vec<String>) {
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
        let of_same: Vec<&str> = of_program.iter().map(|(_, d)| d.name.as_str()).collect();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        let step = of_program.len().div_ceil(MOST).max(1);
        let (mut fresh, mut certain, mut broken) = (0, 0, Vec::new());
        // Every program begins at another place of the list.
        let first = name.bytes().fold(0, |sum, b| sum * 31 % 9973 + b as usize);
        for (i, (id, definition)) in of_program.into_iter().step_by(step).enumerate() {
            let old = definition.name.as_str();
            let places = places_of(&before, id, old, definition.span.file);
            let from: &[&str] = match i % 3 {
                0 => &known,
                1 => &of_same,
                _ => &[],
            };
            let new = from
                .iter()
                .cycle()
                .skip((first + i * 7919) % from.len().max(1))
                .take(from.len())
                .find(|new| **new != old && good_name(old, new).is_ok());
            let is_fresh = new.is_none();
            let new = new.copied().unwrap_or_else(|| {
                let is_upper = old.starts_with(char::is_uppercase);
                if is_upper { "Zyx1" } else { "zyx_1" }
            });
            fresh += usize::from(is_fresh);
            if !is_certain(&before, id, &places, old, new) {
                continue;
            }
            certain += usize::from(is_fresh);
            let renamed = Renamed::new(&before.project, &places, new);
            let after = everything(&renamed.project);
            let different = renamed.different(&before, &after, &own);
            // Also what is only wrong with the whole program. What isn't wrong any more doesn't matter.
            let errors = |analysis: &Analysis, moved: &dyn Fn(Span) -> Span| -> HashSet<_> {
                let all = analysis.checked.diagnostics.iter();
                let all = all.filter(|d| d.severity == Severity::Error);
                all.map(|d| (moved(d.span), d.code)).collect()
            };
            let was = errors(&before, &|span| renamed.moved(span));
            let is = errors(&after, &|span| span);
            let mistakes: Vec<_> = is.difference(&was).collect();
            // Whoever gives one of two things with the same name another one hears more about the rest then.
            let is_place = |(at, _): &(Span, _)| places.iter().any(|p| renamed.moved(*p) == *at);
            if !was.is_empty() && was.iter().any(is_place) {
                continue;
            }
            let is_right = was.is_empty();
            if different.is_some() || is_right && !mistakes.is_empty() {
                let what = format!("{different:?} {mistakes:?}");
                broken.push(format!("{name}: `{old}` to `{new}`: {what}"));
            }
        }
        (fresh, certain, broken)
    }

    #[test]
    fn what_needs_no_check_breaks_nothing() {
        let mut known = quoted();
        for text in texts(root().join("std")) {
            known.extend(names_in(&text).map(str::to_owned));
        }
        let language = root().join("docs/design/language.md");
        let language = fs::read_to_string(language).expect("a text");
        known.extend(names_in(&language).map(str::to_owned));
        let known: Vec<String> = known.into_iter().collect();
        let programs = Mutex::new(programs(&root()));
        let sums = Mutex::new((0, 0, Vec::new()));
        let next = || programs.lock().expect("no other panicked").pop();
        let work = || {
            while let Some((name, project)) = next() {
                let (fresh, certain, broken) = rename_in(project, &name, &known);
                let mut sums = sums.lock().expect("no other panicked");
                sums.0 += fresh;
                sums.1 += certain;
                sums.2.extend(broken);
            }
        };
        let threads = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 0..threads {
                let thread = thread::Builder::new().stack_size(LOOK_STACK);
                thread.spawn_scoped(scope, work).expect("a thread");
            }
        });
        let (fresh, certain, broken) = sums.into_inner().expect("nobody panicked");
        assert!(broken.is_empty(), "{}\n{}", broken.len(), broken.join("\n"));
        println!("{certain} of {fresh} names that nothing has needed no check");
        assert!(certain * 2 > fresh, "{certain} of {fresh}");
    }

    /// Every kind of definition with a name, and what uses it. The text of each module ends with `number`, which makes the other names
    /// different from those of other words.
    fn all_kinds(name: &str, number: usize) -> Vec<String> {
        let kinds: &[&str] = match name.starts_with(char::is_uppercase) {
            true => &[
                "component W { property a: int; Text(\"$a\") }\ncomponent Use# { W(a: 1) }\n",
                "struct W { a: int }\nfunc use#(x: W) -> int = x.a + W(a: 1).a\n",
                "enum W { case a; case b(int) }\n\
                 func use#(x: W) -> W = match x { case a => .a  case b(n) => W.b(n) }\n",
                "type W = int\nfunc use#(x: W) -> W = x\n",
            ],
            false => &[
                "func use#(a: int) -> int { let w = a\n  return w }\n\
                 func ask#(w: int) -> int = if w > 1 { w } else { 0 }\n\
                 func turn#(w: bool) -> bool = !w\n\
                 func loop#(xs: List<int>) -> int { var w = 0\n  for x in xs { w += x }\n  w = w + 1\n  return w }\n\
                 func each#(xs: List<int>) -> List<int> = xs.map(w => w + 1)\n\
                 func both#(xs: List<int>) -> int { for w in xs { print(\"$w ${w + 1}\") }\n  return 0 }\n\
                 func some#(a: int?) -> int = if let w = a { w } else { 0 }\n\
                 func one#(a: int?) -> int = match a { case none => 0  case w => w }\n\
                 func given#() -> int = use#(a: 1) + ask#(w: 1)\n",
                "component Show# { property w: int = 1; Text(\"$w ${w + 1}\"); if w > 1 { Text(\"a\") } }\n\
                 component Use# { state w = false; Show#(w: 2); Text(\"b\", on click => w = !w); if w { Text(\"c\") } }\n\
                 component Each# { property xs: List<int>; for w in xs { Text(\"$w\") }; computed w = xs.count; Text(\"$w\") }\n\
                 component Part# { property w: View; Column { w; w } }\n",
                "struct Has# { w: int }\nfunc use#(x: Has#) -> int = x.w + Has#(w: 1).w\n\
                 enum One# { case w; case a(int) }\n\
                 func turn#(x: One#) -> One# = match x { case w => .a(1)  case a(_) => .w }\n",
                "func w(a: int) -> int = a\nfunc use#() -> int = w(1) + w(a: 2)\n",
                "const w = 1\nfunc use#() -> int = w + 1\n",
            ],
        };
        let is_word = |c: char| c == '_' || c.is_alphanumeric();
        let with_name = |kind: &&str| {
            let mut text = String::new();
            let mut last = ' ';
            let mut letters = kind.chars().peekable();
            while let Some(c) = letters.next() {
                let is_alone = !is_word(last) && letters.peek().is_none_or(|c| !is_word(*c));
                match c {
                    'w' | 'W' if is_alone => text.push_str(name),
                    '#' => text.push_str(&number.to_string()),
                    c => text.push(c),
                }
                last = c;
            }
            text
        };
        kinds.iter().map(with_name).collect()
    }

    /// The names after which one of [`all_kinds`] has a mistake.
    fn wrong<'a>(names: &[&'a str]) -> BTreeSet<&'a str> {
        let mut modules: Vec<(String, Vec<(u32, &str)>)> = Vec::new();
        for (number, name) in names.iter().enumerate() {
            for (i, text) in all_kinds(name, number).into_iter().enumerate() {
                // Names of types and others are apart.
                let i = 2 * i + usize::from(name.starts_with(char::is_uppercase));
                if modules.len() <= i {
                    modules.resize_with(i + 1, Default::default);
                }
                let (whole, of) = &mut modules[i];
                of.push((whole.len() as u32, name));
                whole.push_str(&text);
            }
        }
        let mut project = Project::new();
        let package = project.add_package("example", "example/");
        let mut starts = HashMap::new();
        for (i, (text, of)) in modules.iter().enumerate() {
            starts.insert(
                project.add_file(package, &format!("m{i}.mos"), text.as_str()),
                of,
            );
        }
        let analysis = everything(&Arc::new(project));
        let errors = analysis.checked.diagnostics.iter().filter(|d| d.is_error());
        let name = |d: &Diagnostic| {
            let of = &starts[&d.span.file];
            of[of.partition_point(|(start, _)| *start <= d.span.start) - 1].1
        };
        errors.map(name).collect()
    }

    #[test]
    fn words_of_other_languages_need_a_check() {
        let library: HashSet<String> = texts(root().join("std"))
            .iter()
            .flat_map(|text| names_in(text).map(str::to_owned).collect::<Vec<_>>())
            .collect();
        let quoted = quoted();
        let free = quoted.iter().map(String::as_str);
        let free: Vec<&str> = free.filter(|name| !library.contains(*name)).collect();
        assert!(free.len() > 500, "{}", free.len());
        // After a mistake in the syntax, what comes next can seem to be wrong too.
        let wrong = wrong(&free)
            .into_iter()
            .filter(|name| !wrong(&[name]).is_empty());
        assert_eq!(wrong.collect::<Vec<_>>(), FOREIGN);
    }

    #[test]
    fn what_a_new_name_can_meet() {
        let text = "const limit = 3\n\
                    struct Shape { corners: int }\n\
                    component Panel {\n  \
                      property title: string\n  \
                      Text(title, font: font.heading, max_lines: limit)\n\
                    }\n\
                    component Field {\n  \
                      property value: string\n  \
                      event change(value: string)\n  \
                      Row(on click => change(value)) { Text(value) }\n\
                    }\n\
                    component Main {\n  \
                      let first = Shape(corners: 3)\n  \
                      Panel(title: \"${first.corners}\")\n\
                    }\n";
        let mut project = Project::new();
        let package = project.add_package("example", "example/");
        project.add_file(package, "main.mos", text);
        let before = everything(&Arc::new(project));
        let errors: Vec<_> = before.checked.diagnostics.iter().collect();
        assert!(errors.iter().all(|d| !d.is_error()), "{errors:?}");
        for (old, new, is_free) in [
            ("title", "zyx", true),
            // In this program and in the library, it stands after dots, and is a token and a case.
            ("title", "heading", true),
            ("first", "heading", true),
            // A type could have a member with this name, which its functions find first.
            ("limit", "heading", false),
            ("corners", "heading", false),
            ("corners", "zyx", true),
            // Only in comments of the library.
            ("corners", "leafy", true),
            // Groups of tokens, what the library calls so, and what stands here.
            ("title", "font", false),
            ("title", "children", false),
            ("title", "first", false),
            ("first", "limit", false),
            // `bind` looks for the event by the name of the property.
            ("value", "zyx", false),
            ("change", "zyx", false),
            ("title", "null", false),
        ] {
            let mut all = before.index().definitions.iter_enumerated();
            let own = |file| !before.project.is_std(file);
            let found = all.find(|(_, d)| d.name.as_str() == old && own(d.span.file));
            let (id, definition) = found.expect("a definition");
            let places = places_of(&before, id, old, definition.span.file);
            let is_certain = is_certain(&before, id, &places, old, new);
            assert_eq!(is_certain, is_free, "`{old}` to `{new}`");
        }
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
            // Right after a name.
            (span(4, 4), span(7, 7)),
            (span(4, 5), span(7, 8)),
        ] {
            assert_eq!(moved(Some(&renamed), old, "abcde"), new);
        }
    }
}
