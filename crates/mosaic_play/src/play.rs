//! The program that somebody plays with, and what can be asked about it.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::PathBuf;

use mosaic_base::json::Json;
use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, Edit, FileId, SourceMap, Span, obj};
#[cfg(feature = "ask")]
use mosaic_lsp::Answers;
use mosaic_syntax::token::TokenKind;
use mosaic_tools::files::{line_break, with_breaks};
use mosaic_tools::fix::{Changed, FixReport, fix_in_memory};
use mosaic_tools::report::LIMIT;
use mosaic_tools::workspace::MemoryPackage;
use mosaic_tools::{Answer, Failure, Report, View, Workspace, explain, outline};

use crate::changes::changes;
use crate::places::{add, add_to_problems, byte, field, items, units};

/// Grows when a page that was written for an older one wouldn't understand the answers any more. New requests and new
/// fields don't count.
pub const INTERFACE: u32 = 1;

/// What `do` can be.
const REQUESTS: &[&str] = &[
    "version",
    "files",
    "check",
    "fix",
    "apply",
    "format",
    "outline",
    "explain",
    #[cfg(feature = "ask")]
    "ask",
    "compile",
    #[cfg(feature = "show")]
    "show",
    #[cfg(feature = "show")]
    "input",
    #[cfg(feature = "show")]
    "frame",
    #[cfg(feature = "show")]
    "at",
    "stop",
];

/// The longest text that is taken. Places in it are numbers with 32 bits, also after a fix.
const MOST_BYTES: usize = 16 << 20;

/// A program in memory.
#[derive(Debug)]
pub struct Play {
    pub(crate) workspace: Workspace,
    /// What the program is made of, as somebody has said it.
    packages: Json,
    /// Counts the changes of the files.
    pub(crate) version: u64,
    /// The language server, and the version of the files that it has.
    #[cfg(feature = "ask")]
    answers: (Answers, Option<u64>),
    #[cfg(feature = "show")]
    pub(crate) shown: Option<crate::show::Shown>,
}

impl Default for Play {
    fn default() -> Self {
        Self::new()
    }
}

/// An answer, or why there is none.
pub type Result<T = Json> = std::result::Result<T, Failure>;

impl Play {
    /// Without any files yet.
    pub fn new() -> Self {
        Self {
            workspace: Workspace::in_memory("app"),
            packages: Json::Null,
            version: 0,
            #[cfg(feature = "ask")]
            answers: (Answers::new(), None),
            #[cfg(feature = "show")]
            shown: None,
        }
    }

    /// Answers a request in JSON with an answer in JSON. The documentation of the crate has both.
    pub fn ask(&mut self, request: &str) -> String {
        let answer = Json::parse(request)
            .map_err(|problem| Failure::usage(format!("the request isn't JSON: {problem}")))
            .and_then(|request| self.answer(&request));
        answer.unwrap_or_else(|failure| failure.json()).to_string()
    }

    fn answer(&mut self, request: &Json) -> Result {
        let text = |name: &str| optional(request, name, Json::as_str, "a string");
        let flag = |name: &str| {
            optional(request, name, Json::as_bool, "true or false").map(Option::unwrap_or_default)
        };
        let Some(what) = text("do")? else {
            return Err(unknown("the request has no `do`"));
        };
        // Before anything is changed.
        if !REQUESTS.contains(&what) {
            return Err(unknown(&format!("there is no request `{what}`")));
        }
        let files = optional(request, "files", Json::as_arr, "a list")?;
        if let Some(packages) = optional(request, "packages", Some, "")? {
            self.set_packages(packages)?;
        }
        if let Some(gone) = optional(request, "gone", Json::as_arr, "a list")? {
            let gone = gone.iter().map(|path| Some(PathBuf::from(path.as_str()?)));
            let gone = gone.collect::<Option<Vec<_>>>();
            let gone = gone.ok_or_else(|| Failure::usage("`gone` has to be a list of paths"))?;
            let changed = read_files(files.unwrap_or_default())?;
            self.check_files(&changed)?;
            self.version += u64::from(self.workspace.change_modules(&changed, &gone));
        } else if let Some(files) = files {
            self.set_files(&read_files(files)?)?;
        }
        match what {
            "version" => Ok(version()),
            "files" => Ok(obj! { "ok" => true }),
            "check" => {
                let limit = optional(request, "limit", Json::as_i64, "a number")?;
                let limit = limit.map(|n| usize::try_from(n).unwrap_or(0));
                self.check(limit.unwrap_or(LIMIT), text("first")?)
            }
            "fix" => Ok(self.fix(flag("likely")?)),
            "apply" => {
                let edits = optional(request, "edits", Json::as_arr, "a list")?;
                self.apply(&edits.map(read_edits).unwrap_or(Ok(Vec::new()))?)
            }
            "format" => self.format(text("file")?),
            "outline" => self.outline(text("file")?),
            "explain" => explain::explain(text("code")?.unwrap_or_default()).map(|e| e.json()),
            #[cfg(feature = "ask")]
            "ask" => {
                let message = needed(request, "message", Some, "a message")?;
                Ok(obj! { "ok" => true, "said" => self.said(message) })
            }
            "compile" => Ok(self.compile(flag("dev")?, text("run")?, text("component")?)),
            #[cfg(feature = "show")]
            "show" => self.show(request),
            #[cfg(feature = "show")]
            "input" => {
                self.input(optional(request, "events", Json::as_arr, "a list")?.unwrap_or_default())
            }
            #[cfg(feature = "show")]
            "frame" => self.frame(needed(request, "now", Json::as_f64, "a number")?),
            #[cfg(feature = "show")]
            "at" => self.at(request),
            _ => panic!("somebody asked for it"),
        }
    }

    /// Makes these all the files of the program: pairs of a path and a text.
    ///
    /// # Errors
    /// When a path isn't that of a module, or comes twice. Then everything stays as it was.
    pub fn set_files(&mut self, files: &[(&str, &str)]) -> Result<()> {
        self.check_files(files)?;
        self.version += u64::from(self.workspace.set_modules(files));
        Ok(())
    }

    fn check_files(&self, files: &[(&str, &str)]) -> Result<()> {
        let mut paths = BTreeSet::new();
        for (path, text) in files {
            // Whoever knows the packages has found the files on a disk, where they can be called anything.
            if self.packages == Json::Null {
                check_path(path)?;
            }
            if !paths.insert(path) {
                return Err(Failure::usage(format!("`{path}` is there twice")));
            }
            if text.len() > MOST_BYTES {
                return Err(Failure::usage(format!("`{path}` is too large")));
            }
        }
        Ok(())
    }

    /// Says which packages the files are in, the first being the one that is opened. When that is somewhere else than before, there are no
    /// files any more.
    fn set_packages(&mut self, packages: &Json) -> Result<()> {
        if self.packages == *packages {
            return Ok(());
        }
        let all = packages.as_arr().filter(|all| !all.is_empty());
        let all = all.and_then(|all| all.iter().map(read_package).collect::<Option<Vec<_>>>());
        let all = all.ok_or_else(|| {
            Failure::usage("`packages` has to be a list as the language server makes it")
        })?;
        let place = |packages: &Json| packages.as_arr()?.first()?.get("uri").cloned();
        let is_other = place(&self.packages) != place(packages);
        let mut workspace = Workspace::in_memory_with(&all);
        if is_other {
            // State that has the same name there means something else.
            #[cfg(feature = "show")]
            drop(self.shown.take());
        } else {
            let (project, sources) = (self.workspace.project(), self.workspace.sources());
            let files = project.files().filter(|file| !project.is_std(*file));
            let files = files.chain(project.translations());
            let files = files.map(|file| sources.file(file));
            let files: Vec<_> = files.map(|file| (&*file.path, &*file.text)).collect();
            workspace.set_modules(&files);
        }
        self.workspace = workspace;
        self.packages = packages.clone();
        self.version += 1;
        Ok(())
    }

    /// The texts of all files, with their paths.
    pub fn files(&self) -> impl Iterator<Item = (&str, &str)> {
        let files = self.workspace.files();
        files.map(|file| {
            let file = self.workspace.sources().file(file);
            (&*file.path, &*file.text)
        })
    }

    /// What is wrong with the program, at most `limit` problems. Those in the file `first` come before others.
    ///
    /// # Errors
    /// When there is no file `first`.
    pub fn check(&self, limit: usize, first: Option<&str>) -> Result {
        let first = first.map(|path| self.file(path)).transpose()?;
        Ok(problems(&self.workspace.report(View { limit, first })))
    }

    /// Makes every fix that is certain, or with `likely` also the best of those that are guesses.
    pub fn fix(&mut self, likely: bool) -> Json {
        let fixes = fix_in_memory(&mut self.workspace, likely);
        let changed = fixes.changed.iter().map(change_of).collect();
        let rest = self.workspace.report(View::default());
        let done = FixReport {
            fixes,
            rest: rest.clone(),
            limit: usize::MAX,
        };
        let mut answer = done.json();
        if let Some(list) = field(&mut answer, "diagnostics") {
            add_to_problems(list, rest.sources, &rest.problems);
        }
        if let Json::Obj(fields) = &mut answer {
            // `changed` has the paths, too.
            fields.retain(|(name, _)| name != "files");
            fields.insert(2, ("changed".into(), Json::Arr(changed)));
            fields.push(("fixable".into(), rest.fixable.into()));
        }
        answer
    }

    /// Makes the edits of one fix. What was formatted before is formatted after it.
    ///
    /// # Errors
    /// When they overlap, or are in a file that isn't there. Then nothing is changed.
    pub fn apply(&mut self, edits: &[NewText<'_>]) -> Result {
        let mut by_file: Vec<(FileId, Vec<Edit>)> = Vec::new();
        for edit in edits {
            let file = self.file(edit.file)?;
            let text = &self.workspace.sources().file(file).text;
            let edit = Edit {
                span: Span::new(file, byte(text, edit.from), byte(text, edit.to)),
                text: with_breaks(edit.text, line_break(text)),
            };
            match by_file.iter_mut().find(|(other, _)| *other == file) {
                Some((_, edits)) => edits.push(edit),
                None => by_file.push((file, vec![edit])),
            }
        }
        let mut new = Vec::new();
        for (file, mut edits) in by_file {
            edits.sort_by_key(|edit| (edit.span.start, edit.span.end));
            new.push((file, self.with_edits(file, &edits)?));
        }
        Ok(obj! { "ok" => true, "changed" => self.replace(&new) })
    }

    /// The text of a file after edits, which are in order.
    fn with_edits(&self, file: FileId, edits: &[Edit]) -> Result<String> {
        let before = &*self.workspace.sources().file(file).text;
        let mut after = String::with_capacity(before.len() + 64);
        let mut at = 0;
        for edit in edits {
            let (start, end) = (edit.span.start as usize, edit.span.end as usize);
            let Some(between) = before.get(at..start).filter(|_| start <= end) else {
                return Err(Failure::usage("the edits overlap"));
            };
            after.push_str(between);
            after.push_str(&edit.text);
            at = end;
        }
        after.push_str(&before[at..]);
        if formatted(before).as_deref() == Some(before)
            && let Some(better) = formatted(&after)
        {
            after = better;
        }
        Ok(after)
    }

    /// Gives files new texts, and says what is different.
    fn replace(&mut self, new: &[(FileId, String)]) -> Json {
        let texts = |play: &Self| -> Vec<(FileId, String, String)> {
            let files = play.workspace.files();
            let file = |id| play.workspace.sources().file(id);
            files
                .map(|id| (id, file(id).path.clone(), file(id).text.to_string()))
                .collect()
        };
        let mut all = texts(self);
        let mut changed = Vec::new();
        for (id, path, text) in &mut all {
            let Some((_, new)) = new.iter().find(|(file, _)| file == id) else {
                continue;
            };
            if new != text {
                changed.push(changed_file(path, text, new));
                text.clone_from(new);
            }
        }
        let modules: Vec<(&str, &str)> = all
            .iter()
            .map(|(_, path, text)| (&**path, &**text))
            .collect();
        self.version += u64::from(self.workspace.set_modules(&modules));
        Json::Arr(changed)
    }

    /// Formats one file, or all of them. Those with syntax errors stay as they are.
    ///
    /// # Errors
    /// When there is no such file.
    pub fn format(&mut self, only: Option<&str>) -> Result {
        let only = only.map(|path| self.file(path)).transpose()?;
        let files = self.workspace.files();
        let files: Vec<FileId> = files
            .filter(|file| only.is_none_or(|only| only == *file))
            .collect();
        let mut new = Vec::new();
        let mut mistakes: Vec<Diagnostic> = Vec::new();
        for file in files {
            match formatted(&self.workspace.sources().file(file).text) {
                Some(text) => new.push((file, text)),
                None => mistakes.extend(
                    self.workspace
                        .project()
                        .parsed(file)
                        .diagnostics
                        .iter()
                        .cloned(),
                ),
            }
        }
        let changed = self.replace(&new);
        let report = Report::new(
            self.workspace.sources(),
            "",
            &mistakes,
            &|file| self.workspace.can_edit(file),
            View::default(),
        );
        let mut answer = problems(&report);
        if let Json::Obj(fields) = &mut answer {
            fields.insert(1, ("changed".into(), changed));
        }
        Ok(answer)
    }

    /// What one file declares, or all of them.
    ///
    /// # Errors
    /// When there is no such file.
    pub fn outline(&self, only: Option<&str>) -> Result {
        let only = only.map(|path| self.file(path)).transpose()?;
        let mut outline = outline::outline(&self.workspace, only);
        outline.version = None;
        let mut answer = outline.json();
        if let Json::Obj(fields) = &mut answer {
            fields.retain(|(name, _)| !matches!(&**name, "version" | "dependencies"));
        }
        let files = field(&mut answer, "files").into_iter().flat_map(items);
        for (json, file) in files.zip(&outline.files) {
            let source = self.workspace.sources().file(file.file);
            let declarations = field(json, "declarations").into_iter().flat_map(items);
            for (json, declaration) in declarations.zip(&file.declarations) {
                add(json, source, declaration.span);
                let parts = field(json, "parts").into_iter().flat_map(items);
                for (json, part) in parts.zip(&declaration.parts) {
                    add(json, source, part.span);
                }
            }
        }
        Ok(answer)
    }

    /// What the language server says to a message about the files.
    #[cfg(feature = "ask")]
    pub fn said(&mut self, message: &Json) -> Vec<Json> {
        let (answers, version) = &mut self.answers;
        if version.replace(self.version) != Some(self.version) {
            let project = self.workspace.project().clone();
            answers.give(project.into());
        }
        // Whatever the last `check` has found out isn't looked for again.
        if let Some(checked) = self.workspace.known() {
            answers.give_checked(checked);
        }
        answers.ask(message.clone())
    }

    /// One of the files of the program.
    fn file(&self, path: &str) -> Result<FileId> {
        let mut files = self.workspace.files();
        let sources = self.workspace.sources();
        files
            .find(|file| sources.file(*file).path == path)
            .ok_or_else(|| Failure::usage(format!("there is no file `{path}`")))
    }
}

/// An edit as JavaScript has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NewText<'a> {
    /// The path of the file.
    pub file: &'a str,
    /// UTF-16 units before it.
    pub from: u32,
    /// UTF-16 units before its end.
    pub to: u32,
    /// What comes there.
    pub text: &'a str,
}

fn version() -> Json {
    obj! {
        "ok" => true,
        "version" => env!("CARGO_PKG_VERSION"),
        "interface" => INTERFACE,
        "web" => cfg!(feature = "web"),
        "show" => cfg!(feature = "show"),
        "requests" => REQUESTS.to_vec(),
    }
}

fn unknown(what: &str) -> Failure {
    let mut names = String::from("There are");
    for (i, name) in REQUESTS.iter().enumerate() {
        let before = match i {
            0 => " ",
            _ if i + 1 == REQUESTS.len() => " and ",
            _ => ", ",
        };
        let _ = write!(names, "{before}`{name}`");
    }
    Failure::usage(what).hint(names + ".")
}

/// A field that can be left out, but not be something else than it should.
pub(crate) fn optional<'a, T>(
    json: &'a Json,
    name: &str,
    read: impl Fn(&'a Json) -> Option<T>,
    wanted: &str,
) -> Result<Option<T>> {
    match json.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => match read(value) {
            Some(value) => Ok(Some(value)),
            None => Err(Failure::usage(format!("`{name}` has to be {wanted}"))),
        },
    }
}

/// A field that has to be there.
pub(crate) fn needed<'a, T>(
    json: &'a Json,
    name: &str,
    read: impl Fn(&'a Json) -> Option<T>,
    wanted: &str,
) -> Result<T> {
    optional(json, name, read, wanted)?
        .ok_or_else(|| Failure::usage(format!("`{name}` is missing, which has to be {wanted}")))
}

fn read_package(json: &Json) -> Option<MemoryPackage> {
    let text = |name| json.get(name).and_then(Json::as_str).map(str::to_owned);
    let uses = match json.get("uses") {
        Some(Json::Obj(uses)) => &uses[..],
        _ => &[],
    };
    let uses = uses
        .iter()
        .map(|(name, folder)| Some((name.clone(), folder.as_str()?.to_owned())));
    let assets = json
        .get("assets")
        .and_then(Json::as_arr)
        .unwrap_or_default()
        .iter();
    Some(MemoryPackage {
        name: text("name")?,
        folder: text("folder")?,
        version: text("version"),
        language: text("language"),
        uses: uses.collect::<Option<_>>()?,
        assets: assets
            .filter_map(|path| path.as_str().map(str::to_owned))
            .collect(),
    })
}

fn read_files(files: &[Json]) -> Result<Vec<(&str, &str)>> {
    let one = |file| {
        let text = |name| needed(file, name, Json::as_str, "a string");
        Ok((text("path")?, text("text")?))
    };
    files.iter().map(one).collect()
}

fn read_edits(edits: &[Json]) -> Result<Vec<NewText<'_>>> {
    let place = |json: &Json| json.as_i64().and_then(|n| u32::try_from(n).ok());
    let one = |edit| {
        Ok(NewText {
            file: needed(edit, "file", Json::as_str, "a string")?,
            from: needed(edit, "from", place, "a place in the text")?,
            to: needed(edit, "to", place, "a place in the text")?,
            text: needed(edit, "text", Json::as_str, "a string")?,
        })
    };
    edits.iter().map(one).collect()
}

/// Whether a path is one that a module can have, and an import can name.
fn check_path(path: &str) -> Result<()> {
    let wrong = |what: String| {
        Err(Failure::usage(what).hint(
            "Paths look like `main.mos` or `cards/track_row.mos`: names that start with a lower-case letter.",
        ))
    };
    let Some(inside) = without_ending(path) else {
        return wrong(format!("`{path}` doesn't end in `.mos`"));
    };
    for part in inside.split('/') {
        let lexed = mosaic_syntax::lex(FileId(0), part);
        let mut tokens = lexed
            .tokens
            .iter()
            .filter(|token| token.kind != TokenKind::Eof);
        let is_name = tokens
            .next()
            .is_some_and(|token| token.kind.is_name() && token.span.len() as usize == part.len());
        if !is_name || !part.starts_with(|c: char| c.is_ascii_lowercase()) {
            return wrong(format!(
                "`{part}` in `{path}` can't be the name of a module"
            ));
        }
    }
    Ok(())
}

/// A text as the formatter writes it, with its own line breaks. `None` with syntax errors.
fn formatted(text: &str) -> Option<String> {
    mosaic_tools::format::format_text(text).ok()
}

/// A report with places for JavaScript.
pub(crate) fn problems(report: &Report<'_>) -> Json {
    let mut answer = report.json();
    if let Some(list) = field(&mut answer, "diagnostics") {
        add_to_problems(list, report.sources, &report.problems);
    }
    if let Json::Obj(fields) = &mut answer {
        fields.insert(3, ("fixable".into(), report.fixable.into()));
    }
    answer
}

fn change_of(changed: &Changed) -> Json {
    changed_file(&changed.path, &changed.before, &changed.after)
}

/// A file that is different now.
fn changed_file(path: &str, before: &str, after: &str) -> Json {
    let changes = changes(before, after).into_iter().map(|change| {
        obj! {
            "from" => units(before, change.start as u32),
            "to" => units(before, change.end as u32),
            "text" => change.text,
        }
    });
    obj! { "file" => path, "text" => after, "changes" => Json::Arr(changes.collect()) }
}

/// A place for people and for JavaScript, for what isn't a [`Diagnostic`].
#[cfg_attr(not(feature = "web"), allow(dead_code))]
pub(crate) fn place(sources: &SourceMap, span: Span) -> Json {
    let file = sources.file(span.file);
    let at = mosaic_tools::position::line_col(file, span.start);
    let mut json = obj! { "file" => file.path.as_str(), "line" => at.line, "column" => at.col };
    add(&mut json, file, span);
    json
}
