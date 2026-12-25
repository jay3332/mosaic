//! The languages of a program: which there are, what one of them lacks, and changes in their files.
//!
//! The checker finds the texts that people read, and [`mosaic_locale::files`] compares them with the files in `languages`. Here is what
//! somebody who translates wants to know about a text, and everything that writes files.

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;

use mosaic_base::json::Json;
use mosaic_base::{FileId, obj};
use mosaic_check::package::LANGUAGES;
use mosaic_ir::locale::DEFAULT_LANGUAGE;
use mosaic_locale::data;
use mosaic_locale::files::{
    self, Entry, File, Needed, New, Said, State, Texts, Used, compare, tag_problem,
};
use mosaic_package::toml::quote;

use crate::answer::{Answer, Exit, Failure};
use crate::files::{describe, replace, shown};
use crate::position::line_col;
use crate::report::count;
use crate::style::{Style, printable, table};
use crate::workspace::Workspace;

/// How many places of a text people see. Programs get all of them.
const PLACES: usize = 4;

/// How many letters of the texts around another one people see.
const LETTERS: usize = 40;

/// A language.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Language {
    /// `de`, `de-AT`
    pub tag: String,
    /// What it is called in English.
    pub name: String,
}

/// The languages of a program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Languages {
    /// The one that the program is written in.
    pub own: Language,
    /// How many texts it has.
    pub texts: usize,
    /// Those with a file.
    pub files: Vec<Translated>,
}

/// A language with a file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Translated {
    /// The language.
    pub language: Language,
    /// `languages/de.toml`
    pub file: String,
    /// Where a text comes from that isn't in the file.
    pub rest: Rest,
    /// How many texts have no translation. 0 if they come from somewhere else.
    pub missing: usize,
    /// How many translations are for texts that aren't in the program.
    pub unused: usize,
}

/// Where a language has a text from that isn't in its file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Rest {
    /// From nowhere: it is missing.
    Missing,
    /// From this file: `de.toml` has what isn't in `de-AT.toml`.
    File(String),
    /// From the program, because it is the same language: `en-GB.toml` has only what is different there.
    Program,
}

/// What a language lacks.
#[derive(Clone, PartialEq, Debug)]
pub struct Missing {
    /// The language.
    pub language: Language,
    /// `languages/de.toml`
    pub file: String,
    /// How many texts the program has.
    pub texts: usize,
    /// Where a text comes from that isn't in the file.
    pub rest: Rest,
    /// The texts without a translation, in the order of the program.
    pub missing: Vec<Lacking>,
    /// Translations of texts that aren't in the program.
    pub unused: Vec<Old>,
}

/// A text without a translation, with what somebody has to know to translate it.
#[derive(Clone, PartialEq, Debug)]
pub struct Lacking {
    /// The text as it is written in the program and in the file.
    pub text: String,
    /// Where it is.
    pub places: Vec<Place>,
    /// The numbers in it, with the forms that the language has for them.
    pub numbers: Vec<(String, Vec<Needed>)>,
    /// What the program gives with `by`: `female`, `male`. A translation can have a form for each.
    pub cases: Vec<String>,
    /// The translation of a text that was probably this one before somebody changed it.
    pub before: Option<Old>,
    /// Whether the file has a place for it, which is to be filled in.
    pub is_in_file: bool,
}

/// A place where a text is shown.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// The file.
    pub file: String,
    /// The line, from 1 on.
    pub line: u32,
    /// The column, from 1 on.
    pub column: u32,
    /// The component, function, type, service or constant that it is in.
    pub scope: Option<String>,
    /// What it is there: `Button`, `title of Card`. May be empty.
    pub role: String,
    /// The text in front of it in the same component.
    pub previous: Option<String>,
    /// The one behind it.
    pub next: Option<String>,
}

/// An entry of a file whose text isn't in the program any more.
#[derive(Clone, PartialEq, Debug)]
pub struct Old {
    /// The text.
    pub text: String,
    /// The component that it is only for.
    pub scope: Option<String>,
    /// The translation.
    pub said: Said,
}

impl Old {
    fn of(entry: &Entry) -> Self {
        Self {
            text: entry.text.to_string(),
            scope: entry.scope.clone(),
            said: entry.said.clone(),
        }
    }
}

/// The texts of a program and its files with translations.
struct Program<'a> {
    workspace: &'a Workspace,
    texts: &'a Texts,
    files: &'a [File],
    /// The language that it is written in.
    own: &'a str,
}

impl<'a> Program<'a> {
    /// It is a failure if the program has mistakes, because nobody knows then which texts it has. Mistakes in the translations are fine.
    fn of(workspace: &'a Workspace) -> Result<Self, Failure> {
        let translations: Vec<FileId> = workspace.project().translations().collect();
        let mut errors = workspace.diagnostics().filter(|d| d.is_error());
        if errors.any(|error| !translations.contains(&error.span.file)) {
            let message = format!(
                "nobody knows the texts of `{}` while it has mistakes",
                workspace.name()
            );
            let mut failure = Failure::usage(message).hint("`mosaic check` shows them.");
            failure.exit = Exit::Problem;
            return Err(failure);
        }
        let checked = workspace.checked();
        let own = checked.program.languages.first();
        Ok(Self {
            workspace,
            texts: &checked.texts,
            files: &checked.translations,
            own: own.map_or(DEFAULT_LANGUAGE, |own| own.as_str()),
        })
    }

    /// The file of a language, however its tag is written.
    fn file(&self, tag: &str) -> Option<&'a File> {
        let plain = data::plain(tag);
        let mut files = self.files.iter();
        files.find(|file| file.tag == tag || plain.is_some() && data::plain(&file.tag) == plain)
    }

    fn path(&self, file: FileId) -> &'a str {
        &self.workspace.sources().file(file).path
    }

    fn rest(&self, file: &File) -> Rest {
        let tags: Vec<&str> = self.files.iter().map(|file| file.tag.as_str()).collect();
        let above = data::above(&file.tag, &tags).and_then(|tag| self.file(tag));
        match above {
            Some(above) => Rest::File(self.path(above.file).to_owned()),
            None if data::language_of(&file.tag) == data::language_of(self.own) => Rest::Program,
            None => Rest::Missing,
        }
    }

    fn state(&self, file: &'a File) -> (Rest, State<'a>) {
        let mut state = compare(self.texts, file, self.files);
        let rest = self.rest(file);
        if rest != Rest::Missing {
            state.missing.clear();
        }
        (rest, state)
    }

    fn place(&self, used: &Used) -> Place {
        let sources = self.workspace.sources();
        let file = sources.file(used.at.file);
        let start = line_col(file, used.at.start);
        let list = self.texts.list();
        let index = list.iter().position(|other| std::ptr::eq(other, used));
        let index = index.unwrap_or(0);
        let is_near = |other: &&Used| other.at.file == used.at.file && other.scope == used.scope;
        let text = |other: &Used| other.text.to_string();
        Place {
            file: file.path.clone(),
            line: start.line,
            column: start.col,
            scope: used.scope.clone(),
            role: used.role.clone(),
            previous: list[..index].last().filter(is_near).map(text),
            next: list[index + 1..].first().filter(is_near).map(text),
        }
    }
}

fn language(tag: &str) -> Language {
    Language {
        tag: tag.to_owned(),
        name: data::english_name(tag).unwrap_or(tag).to_owned(),
    }
}

/// All languages that there are, in the order of their tags.
pub fn all() -> Vec<Language> {
    data::languages().map(language).collect()
}

/// The languages that have a file, without looking at the program.
pub fn known(workspace: &Workspace) -> Vec<Language> {
    let project = workspace.project();
    let own = project.translations().filter(|file| {
        workspace
            .place(*file)
            .is_some_and(|place| place.starts_with(workspace.package().folder.join(LANGUAGES)))
    });
    let name = |file| {
        let path = Path::new(&project.sources().file(file).path);
        Some(language(path.file_stem()?.to_str()?))
    };
    own.filter_map(name).collect()
}

/// The languages of a program, with how much each of them has.
pub fn languages(workspace: &Workspace) -> Result<Languages, Failure> {
    let program = Program::of(workspace)?;
    let files = program.files.iter().map(|file| {
        let (rest, state) = program.state(file);
        Translated {
            language: language(&file.tag),
            file: program.path(file.file).to_owned(),
            rest,
            missing: state.missing.len(),
            unused: state.unused.len(),
        }
    });
    Ok(Languages {
        own: language(program.own),
        texts: program.texts.to_translate().len(),
        files: files.collect(),
    })
}

/// What a language lacks.
pub fn missing(workspace: &Workspace, tag: &str) -> Result<Missing, Failure> {
    let program = Program::of(workspace)?;
    let Some(file) = program.file(tag) else {
        return Err(unknown(&program, tag));
    };
    let (rest, state) = program.state(file);
    let before = |places: &[&Used]| {
        let mut unused = state.unused.iter();
        let old = unused.find(|unused| {
            let near = unused.near.as_ref();
            near.is_some_and(|near| places.iter().any(|used| near.used.text == used.text))
        });
        old.map(|unused| Old::of(unused.entry))
    };
    let lacking = state.missing.iter().map(|places| {
        // All of them have the same text, and nearly always the same numbers and cases.
        let first = places[0];
        let numbers = first.numbers.iter();
        let forms = |shown| files::needed(&file.tag, shown);
        Lacking {
            text: first.text.to_string(),
            places: places.iter().map(|used| program.place(used)).collect(),
            numbers: numbers
                .map(|number| (number.hole.to_string(), forms(number.shown)))
                .collect(),
            cases: first.cases.clone(),
            before: before(places),
            is_in_file: to_add(file, places).is_empty(),
        }
    });
    let lacking = lacking.collect();
    Ok(Missing {
        language: language(&file.tag),
        file: program.path(file.file).to_owned(),
        texts: state.texts,
        rest,
        missing: lacking,
        unused: state.unused.iter().map(|old| Old::of(old.entry)).collect(),
    })
}

/// The entries that a file needs for a text that it lacks. None if they are there and only have to be filled in.
fn to_add(file: &File, places: &[&Used]) -> Vec<New> {
    let first = places[0];
    let new = |scope: Option<&String>, used: &Used| New {
        scope: scope.cloned(),
        text: used.text.clone(),
        said: used.to_fill(&file.tag),
    };
    let own = |used: &Used| {
        let scope = used.scope.as_deref()?;
        file.entry(Some(scope), &used.text)
    };
    match file.entry(None, &first.text) {
        None if places.iter().all(|used| own(used).is_some()) => Vec::new(),
        None => vec![new(None, first)],
        Some(entry) if !entry.said.is_done() => Vec::new(),
        // It is good for other places, but not for these: one has forms for something that isn't there.
        Some(_) => {
            let mut all: Vec<New> = Vec::new();
            for used in places {
                let is_known = all.iter().any(|new| new.scope == used.scope);
                if used.scope.is_some() && own(used).is_none() && !is_known {
                    all.push(new(used.scope.as_ref(), used));
                }
            }
            all
        }
    }
}

/// What to say about a language without a file.
fn unknown(program: &Program, tag: &str) -> Failure {
    if let Some(failure) = not_a_language(tag) {
        return failure;
    }
    let name = language(tag).name;
    if data::plain(tag) == data::plain(program.own) {
        return is_own(program, &name);
    }
    Failure::usage(format!("`{}` has no {name}", program.workspace.name()))
        .hint(format!("`mosaic languages --add {tag}` adds it."))
}

fn is_own(program: &Program, name: &str) -> Failure {
    let own = program.own;
    Failure::usage(format!(
        "`{}` is written in {name}",
        program.workspace.name()
    ))
    .hint(format!(
        "`{LANGUAGES}/{own}.toml` is only for texts with several forms: `\"$count files\" = {{ one = \"$count file\", other = \"$count files\" }}`."
    ))
}

/// Says what is wrong with a tag, if it isn't one.
fn not_a_language(tag: &str) -> Option<Failure> {
    let problem = tag_problem(tag)?;
    let failure = Failure::usage(problem.message);
    Some(match problem.better {
        Some((better, name)) => failure.hint(format!("{name} is `{better}`.")),
        None => failure.hint("Write a tag such as `de`, `pt-BR` or `zh-Hant`."),
    })
}

/// What `mosaic languages --add` did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Added {
    /// The language.
    pub language: Language,
    /// `languages/de.toml`
    pub file: String,
    /// Whether the file was made.
    pub is_new: bool,
    /// Where a text comes from that isn't in the file.
    pub rest: Rest,
    /// The texts that were put into the file, without translations.
    pub added: Vec<String>,
}

/// Adds a language: makes its file with all texts, to be filled in. If the file is there, it gets those that aren't in it.
pub fn add(workspace: &mut Workspace, tag: &str) -> Result<Added, Failure> {
    if let Some(failure) = not_a_language(tag) {
        return Err(failure);
    }
    let program = Program::of(workspace)?;
    let is_new = program.file(tag).is_none();
    if data::plain(tag) == data::plain(program.own) {
        return Err(is_own(&program, &language(tag).name));
    }
    let place = if is_new {
        let package = workspace.package();
        if package.manifest.is_none() {
            return Err(
                Failure::usage("a file by itself can't have other languages").hint(
                    "They are in `languages`, next to `mosaic.toml`. `mosaic new` makes a package.",
                ),
            );
        }
        let place = package.folder.join(LANGUAGES).join(format!("{tag}.toml"));
        // Only a program with languages has a list of its texts.
        workspace.add_language(tag, &shown(&place));
        place
    } else {
        let file = program
            .files
            .iter()
            .find(|file| data::plain(&file.tag) == data::plain(tag));
        let place = file.and_then(|file| workspace.place(file.file));
        place.map(Path::to_owned).unwrap_or_default()
    };

    let program = Program::of(workspace)?;
    let file = program.file(tag).ok_or_else(|| unknown(&program, tag))?;
    let (rest, state) = program.state(file);
    let new: Vec<New> = state
        .missing
        .iter()
        .flat_map(|places| to_add(file, places))
        .collect();
    let added = Added {
        language: language(&file.tag),
        file: program.path(file.file).to_owned(),
        is_new,
        rest,
        added: new.iter().map(|new| new.text.to_string()).collect(),
    };
    let before = &workspace.sources().file(file.file).text;
    if is_new || !new.is_empty() {
        let after = files::set(before, &new).ok_or_else(|| cannot_change(&added.file))?;
        write(&place, &added.file, is_new, before, &after)?;
        workspace.refresh()?;
    }
    Ok(added)
}

/// What `mosaic languages --tidy` did.
#[derive(Clone, PartialEq, Debug)]
pub struct Tidied {
    /// The files with translations of texts that aren't in the program.
    pub files: Vec<TidiedFile>,
}

/// What was taken out of a file.
#[derive(Clone, PartialEq, Debug)]
pub struct TidiedFile {
    /// The language.
    pub language: Language,
    /// `languages/de.toml`
    pub file: String,
    /// What was taken out.
    pub removed: Vec<Old>,
    /// What stays, each with the text that it was probably about before that one was changed. A translator can start with it.
    pub kept: Vec<(Old, String)>,
}

/// Takes out what isn't used, of one language or of all.
pub fn tidy(workspace: &mut Workspace, tag: Option<&str>) -> Result<Tidied, Failure> {
    let program = Program::of(workspace)?;
    let files: Vec<&File> = match tag {
        Some(tag) => vec![program.file(tag).ok_or_else(|| unknown(&program, tag))?],
        None => program.files.iter().collect(),
    };
    let mut tidied = Vec::new();
    let mut changes = Vec::new();
    for file in files {
        // What `state` leaves out is only what is missing.
        let state = compare(program.texts, file, program.files);
        if state.unused.is_empty() {
            continue;
        }
        let (mut removed, mut kept, mut gone) = (Vec::new(), Vec::new(), Vec::new());
        // The language of the program has nothing that waits for a translation. A new name for a hole is another matter.
        let needs_all = data::language_of(&file.tag) != data::language_of(program.own);
        for unused in &state.unused {
            let entry = unused.entry;
            let near = unused.near.as_ref();
            let near = near.filter(|near| needs_all || near.renamed.is_some());
            match near.filter(|_| entry.said.is_done()) {
                Some(near) => kept.push((Old::of(entry), near.used.text.to_string())),
                None => {
                    removed.push(Old::of(entry));
                    gone.push((entry.scope.as_deref(), &entry.text));
                }
            }
        }
        let path = program.path(file.file).to_owned();
        if !gone.is_empty() {
            let before = &workspace.sources().file(file.file).text;
            let after = files::remove(before, &gone).ok_or_else(|| cannot_change(&path))?;
            changes.push((file.file, before.clone(), after));
        }
        tidied.push(TidiedFile {
            language: language(&file.tag),
            file: path,
            removed,
            kept,
        });
    }
    for (file, before, after) in &changes {
        let place = workspace.place(*file).unwrap_or(Path::new(""));
        write(place, program.path(*file), false, before, after)?;
    }
    if !changes.is_empty() {
        workspace.refresh()?;
    }
    Ok(Tidied { files: tidied })
}

fn cannot_change(path: &str) -> Failure {
    let mut failure = Failure::usage(format!("`{path}` has mistakes, so it was left alone"));
    failure.exit = Exit::Problem;
    failure.hint("`mosaic check` shows them.")
}

/// Writes a file, unless somebody else has changed it since it was read.
fn write(place: &Path, path: &str, is_new: bool, before: &str, after: &str) -> Result<(), Failure> {
    let failed = |error| {
        let reason = describe(&error);
        Failure::tool(format!("`{path}` can't be written: {reason}"))
    };
    if is_new {
        let folder = place.parent().unwrap_or(place);
        fs::create_dir_all(folder).map_err(failed)?;
        let file = fs::File::options().write(true).create_new(true).open(place);
        let mut file = file.map_err(failed)?;
        return std::io::Write::write_all(&mut file, after.as_bytes()).map_err(failed);
    }
    match fs::read(place) {
        Ok(now) if now == before.as_bytes() => {}
        Ok(_) => {
            return Err(
                Failure::tool(format!("`{path}` was changed in the meantime"))
                    .hint("It was left alone. Run the command again."),
            );
        }
        Err(error) => {
            let reason = describe(&error);
            return Err(Failure::tool(format!("`{path}` can't be read: {reason}")));
        }
    }
    replace(place, after.as_bytes()).map_err(failed)
}

/// A text as it is in a file, in quotes.
fn quoted(text: &str) -> String {
    printable(&quote(text)).into_owned()
}

/// The beginning of a text, for somebody who only wants to know where another one is.
fn beginning(text: &str) -> String {
    if text.chars().count() <= LETTERS {
        return quoted(text);
    }
    let start: String = text.chars().take(LETTERS - 1).collect();
    quoted(&format!("{}…", start.trim_end()))
}

/// `"Open" in DoorStatus`
fn old_text(old: &Old, style: Style) -> String {
    let text = style.info(&beginning(&old.text));
    match &old.scope {
        Some(scope) => format!("{text} in {}", printable(scope)),
        None => text,
    }
}

/// `12 of 214 texts`
fn some_of(number: usize, all: usize) -> String {
    format!("{number} of {}", count(all, "text"))
}

impl Answer for Languages {
    fn text(&self, style: Style) -> String {
        let Language { tag, name } = &self.own;
        let texts = count(self.texts, "text");
        let row = |tag: &str, about: String| (style.name(&printable(tag)), about);
        let own = format!("{name}, in which the program is written: {texts}");
        let is_own = |known: &&Translated| known.language.tag == *tag;
        let mut rows = vec![row(
            tag,
            match self.files.iter().find(is_own) {
                Some(own_file) => own + &unused(own_file.unused, style),
                None if self.files.is_empty() => format!("{name}, in which the program is written"),
                None => own,
            },
        )];
        for known in self.files.iter().filter(|known| !is_own(known)) {
            let has = match &known.rest {
                Rest::Missing if known.missing > 0 => {
                    style.warning(&format!("{} missing", some_of(known.missing, self.texts)))
                }
                Rest::Missing if self.texts == 1 => "has the text".to_owned(),
                Rest::Missing => format!("has all {texts}"),
                Rest::File(above) => format!("takes the rest from {}", printable(above)),
                Rest::Program => "takes the rest from the program".to_owned(),
            };
            let about = format!(
                "{}: {has}{}",
                known.language.name,
                unused(known.unused, style)
            );
            rows.push(row(&known.language.tag, about));
        }
        let mut out = table(&rows, style, 0);
        let next = if let Some(lacking) = self.files.iter().find(|known| known.missing > 0) {
            Some((lacking.language.tag.clone(), "shows what is missing"))
        } else if self.files.iter().any(|known| known.unused > 0) {
            Some(("--tidy".to_owned(), "takes out what isn't used"))
        } else {
            let is_first = self.files.is_empty();
            is_first.then(|| ("--add de".to_owned(), "adds a language, here German"))
        };
        if let Some((words, does)) = next {
            let command = style.name(&format!("mosaic languages {words}"));
            out.push_str(&format!("\n{command} {does}\n"));
        }
        out
    }

    fn json(&self) -> Json {
        let files = self.files.iter().map(|known| {
            let mut json = file_json(&known.language, &known.file, &known.rest);
            json.push(("missing".into(), known.missing.into()));
            json.push(("unused".into(), known.unused.into()));
            Json::Obj(json)
        });
        obj! {
            "ok" => true,
            "language" => self.own.tag.as_str(),
            "name" => self.own.name.as_str(),
            "texts" => self.texts,
            "files" => Json::Arr(files.collect()),
        }
    }
}

fn unused(number: usize, style: Style) -> String {
    match number {
        0 => String::new(),
        _ => style.warning(&format!(", {number} not used")),
    }
}

/// What all answers say about a file.
fn file_json(language: &Language, file: &str, rest: &Rest) -> Vec<(String, Json)> {
    let rest = match rest {
        Rest::Missing => Json::Null,
        Rest::File(above) => above.as_str().into(),
        Rest::Program => "program".into(),
    };
    let json = obj! {
        "language" => language.tag.as_str(),
        "name" => language.name.as_str(),
        "file" => file,
        "rest" => rest,
    };
    match json {
        Json::Obj(fields) => fields,
        _ => Vec::new(),
    }
}

impl Answer for Missing {
    fn text(&self, style: Style) -> String {
        let name = &self.language.name;
        let file = printable(&self.file);
        let mut out = match &self.rest {
            Rest::Missing if self.missing.is_empty() => match self.texts {
                0 => format!("the program has no texts: {file}\n"),
                1 => format!("the one text is in {name}: {file}\n"),
                all => format!("all {all} texts are in {name}: {file}\n"),
            },
            Rest::Missing => {
                let are = if self.missing.len() == 1 {
                    "isn't"
                } else {
                    "aren't"
                };
                let missing = some_of(self.missing.len(), self.texts);
                style.bold(&format!("{missing} {are} in {name}")) + &format!(": {file}\n")
            }
            Rest::File(above) => {
                format!(
                    "{file} has only what is different from {}\n",
                    printable(above)
                )
            }
            Rest::Program => format!("{file} has only what is different from the program\n"),
        };
        for lacking in &self.missing {
            out.push_str(&format!("\n{}\n", style.name(&quoted(&lacking.text))));
            out.push_str(&table(&lacking.rows(style), style, 2));
        }
        // What is close to something missing was shown there.
        let is_shown = |old: &&Old| !self.missing.iter().any(|l| l.before.as_ref() == Some(*old));
        let unused: Vec<String> = self
            .unused
            .iter()
            .filter(is_shown)
            .map(|old| old_text(old, style))
            .collect();
        let tag = &self.language.tag;
        if !unused.is_empty() {
            let are = if unused.len() == 1 { "isn't" } else { "aren't" };
            let (what, all) = (count(unused.len(), "translation"), unused.join(", "));
            let command = style.name(&format!("mosaic languages {tag} --tidy"));
            out.push_str(&format!("\n{what} {are} used: "));
            out.push_str(&style.wrap(&format!("{all}. {command} takes this out"), 0, 2));
            out.push('\n');
        }
        if self.missing.iter().any(|lacking| !lacking.is_in_file) {
            let command = style.name(&format!("mosaic languages --add {tag}"));
            out.push_str(&format!(
                "\n{command} writes what is missing into the file, to be filled in\n"
            ));
        }
        out
    }

    fn json(&self) -> Json {
        let mut json = file_json(&self.language, &self.file, &self.rest);
        json.insert(0, ("ok".into(), true.into()));
        json.push(("texts".into(), self.texts.into()));
        json.push((
            "missing".into(),
            Json::Arr(self.missing.iter().map(Lacking::json).collect()),
        ));
        json.push((
            "unused".into(),
            Json::Arr(self.unused.iter().map(Old::json).collect()),
        ));
        Json::Obj(json)
    }
}

impl Lacking {
    fn rows(&self, style: Style) -> Vec<(String, String)> {
        let mut rows = Vec::new();
        let shown = if self.places.len() <= PLACES + 1 {
            self.places.len()
        } else {
            PLACES
        };
        for place in &self.places[..shown] {
            let Place {
                file, line, column, ..
            } = place;
            rows.push((
                format!("{}:{line}:{column}", printable(file)),
                place.about(style),
            ));
        }
        if shown < self.places.len() {
            rows.push((
                format!("and {} more", count(self.places.len() - shown, "place")),
                String::new(),
            ));
        }
        for (hole, forms) in self.numbers.iter().filter(|(_, forms)| forms.len() > 1) {
            let forms = forms.iter().map(|needed| {
                format!(
                    "{} for {}",
                    style.info(needed.form.name()),
                    needed.examples()
                )
            });
            let forms = forms.collect::<Vec<_>>().join("; ");
            rows.push((printable(hole).into_owned(), forms));
        }
        if !self.cases.is_empty() {
            let cases = self.cases.iter().map(|case| style.info(&printable(case)));
            let cases = cases.collect::<Vec<_>>().join(", ");
            rows.push(("by".to_owned(), format!("{cases}, or one text for all")));
        }
        if let Some(old) = &self.before {
            let said = printable(&old.said.to_string()).into_owned();
            rows.push((
                "before".to_owned(),
                format!("{} = {said}", quoted(&old.text)),
            ));
        }
        rows
    }

    fn json(&self) -> Json {
        let numbers = self.numbers.iter().map(|(hole, forms)| {
            let forms = forms.iter().map(|needed| {
                let numbers = needed.numbers.iter().map(|n| n.text.as_str().into());
                obj! { "form" => needed.form.name(), "numbers" => Json::Arr(numbers.collect()) }
            });
            obj! { "hole" => hole.as_str(), "forms" => Json::Arr(forms.collect()) }
        });
        obj! {
            "text" => self.text.as_str(),
            "places" => Json::Arr(self.places.iter().map(Place::json).collect()),
            "numbers" => Json::Arr(numbers.collect()),
            "by" => self.cases.iter().map(String::as_str).collect::<Vec<_>>(),
            "before" => self.before.as_ref().map(Old::json),
            "in_file" => self.is_in_file,
        }
    }
}

impl Place {
    /// `Button in SaveBar, between "Discard" and "Help"`
    fn about(&self, style: Style) -> String {
        let role = printable(&self.role);
        let what = match &self.scope {
            Some(scope) if role.is_empty() => format!("in {}", printable(scope)),
            Some(scope) => format!("{role} in {}", printable(scope)),
            None => role.into_owned(),
        };
        let near = |text: &str| style.dim(&beginning(text));
        let around = match (&self.previous, &self.next) {
            (Some(previous), Some(next)) => {
                format!("between {} and {}", near(previous), near(next))
            }
            (Some(previous), None) => format!("after {}", near(previous)),
            (None, Some(next)) => format!("before {}", near(next)),
            (None, None) => return what,
        };
        if what.is_empty() {
            around
        } else {
            format!("{what}, {around}")
        }
    }

    fn json(&self) -> Json {
        obj! {
            "file" => self.file.as_str(),
            "line" => self.line,
            "column" => self.column,
            "scope" => self.scope.as_deref(),
            "role" => self.role.as_str(),
            "previous" => self.previous.as_deref(),
            "next" => self.next.as_deref(),
        }
    }
}

impl Old {
    fn json(&self) -> Json {
        obj! {
            "text" => self.text.as_str(),
            "scope" => self.scope.as_deref(),
            "translation" => said_json(&self.said),
        }
    }
}

/// A translation as JSON: a text, or an object with its forms as in the file.
fn said_json(said: &Said) -> Json {
    match said {
        Said::Nothing => "".into(),
        Said::Text(text) => text.to_string().into(),
        Said::Forms(forms) => {
            let cases = forms
                .cases
                .iter()
                .map(|(case, said)| (case.name(), said_json(said)));
            let cases = Json::Obj(cases.collect());
            match &forms.by {
                Some(by) => Json::Obj(vec![(by.to_string(), cases)]),
                None => cases,
            }
        }
    }
}

impl Answer for Added {
    fn text(&self, style: Style) -> String {
        let (file, name) = (printable(&self.file), &self.language.name);
        let texts = count(self.added.len(), "text");
        let above = match &self.rest {
            Rest::Missing => None,
            Rest::File(above) => Some(printable(above)),
            Rest::Program => Some("the program".into()),
        };
        match above {
            Some(above) if self.is_new => {
                return format!(
                    "{} {file} for {name}. It is empty: write into it only what is different from {above}\n",
                    style.good("made")
                );
            }
            Some(above) => {
                return format!("{file} has only what is different from {above}\n");
            }
            None => {}
        }
        let mut out = match (self.is_new, self.added.is_empty()) {
            (true, _) => format!(
                "{} {file} for {name}, with {texts} to be filled in\n",
                style.good("made")
            ),
            (false, false) => format!(
                "{} {texts} to {file}, to be filled in\n",
                style.good("added")
            ),
            (false, true) => format!("{file} has all texts already\n"),
        };
        if !self.added.is_empty() {
            let command = style.name(&format!("mosaic languages {}", self.language.tag));
            out.push_str(&format!(
                "{command} shows where they are and what they are for\n"
            ));
        }
        out
    }

    fn json(&self) -> Json {
        let mut json = file_json(&self.language, &self.file, &self.rest);
        json.insert(0, ("ok".into(), true.into()));
        json.push(("new".into(), self.is_new.into()));
        let added = self.added.iter().map(|text| text.as_str().into());
        json.push(("added".into(), Json::Arr(added.collect())));
        Json::Obj(json)
    }
}

impl Answer for Tidied {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for file in &self.files {
            let path = printable(&file.file);
            for old in &file.removed {
                let what = old_text(old, style);
                out.push_str(&format!("{} {what} from {path}\n", style.bad("removed")));
            }
            for (old, now) in &file.kept {
                let (what, now) = (old_text(old, style), style.info(&beginning(now)));
                out.push_str(&format!(
                    "{} {what} in {path}, for whoever translates {now}\n",
                    style.good("kept")
                ));
            }
        }
        if out.is_empty() {
            "all translations are used\n".into()
        } else {
            out
        }
    }

    fn json(&self) -> Json {
        let files = self.files.iter().map(|file| {
            let kept = file.kept.iter().map(|(old, now)| {
                let mut json = old.json();
                if let Json::Obj(fields) = &mut json {
                    fields.push(("now".into(), now.as_str().into()));
                }
                json
            });
            obj! {
                "language" => file.language.tag.as_str(),
                "file" => file.file.as_str(),
                "removed" => Json::Arr(file.removed.iter().map(Old::json).collect()),
                "kept" => Json::Arr(kept.collect()),
            }
        });
        obj! { "ok" => true, "files" => Json::Arr(files.collect()) }
    }
}
