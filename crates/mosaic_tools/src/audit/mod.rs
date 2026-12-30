//! `mosaic audit`: what is known about a program for each criterion of WCAG, what is wrong, and what a person has to look at.
//!
//! No tool can say that a program meets WCAG. So the answer has a line for every criterion: the compiler decides some, others are
//! tried in the running program, and for the rest there is a question with the places it is about. What people answer stands in
//! `audit.md`, and counts until what it is about has changed.

mod appearing;
mod fields;
mod page;
mod questions;
mod running;
mod spacing;
#[cfg(test)]
mod tests;
mod views;
mod walk;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::{Diagnostic, Span, obj};
use mosaic_check::DefinitionId;
use mosaic_check::codes::wcag::{By, CRITERIA, Criterion, criteria};
use mosaic_package::Wcag;
use mosaic_syntax::lexer::lex;

use crate::answer::{Answer, Exit};
use crate::report::{View, count};
use crate::stage::Refusal;
use crate::style::{Style, printable, prose};
use crate::workspace::Workspace;
use page::Given;
pub use page::{Reply, is_ours};
use questions::{About, Question};
use running::Ran;

/// The name of the file for people. That for programs has the same name with another end.
pub const PAGE: &str = "audit.md";
const DATA: &str = "audit.json";

/// What is known about a program.
#[derive(Clone, Debug)]
pub struct Audit<'a> {
    /// The version of WCAG: what `mosaic.toml` asks for, or the newest.
    pub standard: Wcag,
    /// One for each criterion, by their numbers.
    pub rows: Vec<Row>,
    /// What `@allow` leaves out, with the reasons.
    pub exceptions: Vec<Exception>,
    /// What breaks no criterion and still makes it hard for somebody.
    pub advice: Vec<Finding>,
    /// How many states of the program were tried.
    pub states: usize,
    /// Why something wasn't tried.
    pub not_tried: Vec<String>,
    /// How long all of it took.
    pub time: Duration,
    /// The names of the [files](Self::files) that were written, for the answer to say so.
    pub written: Vec<&'static str>,
    /// Open questions count as a problem.
    complete: bool,
    workspace: &'a Workspace,
}

/// What is known about a criterion.
#[derive(Clone, Debug)]
pub struct Row {
    /// Which one.
    pub criterion: &'static Criterion,
    /// How it is.
    pub outcome: Outcome,
    /// How that is known, or what is left to do, as a sentence without its end.
    pub how: String,
    /// What breaks it.
    pub findings: Vec<Finding>,
    /// What a person has to say about it.
    pub question: Option<Asked>,
}

/// How a program is about a criterion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Something breaks it.
    Broken,
    /// A person has to look.
    Open,
    /// Nothing is known that breaks it, and who decides it has looked.
    Held,
    /// The program has nothing that it is about.
    Absent,
}

impl Outcome {
    /// In a word.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Broken => "broken",
            Self::Open => "open",
            Self::Held => "held",
            Self::Absent => "not there",
        }
    }
}

/// Something that breaks a criterion.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Finding {
    /// What is wrong.
    pub message: String,
    /// Where the program makes it.
    pub span: Option<Span>,
    /// In which state and surroundings it was seen, if it was seen while the program ran.
    pub seen: Option<String>,
}

/// A question about a program.
#[derive(Clone, Debug)]
pub struct Asked {
    /// The question, which has the answer yes if all is well.
    pub ask: &'static str,
    /// Where to look. Without places it is about all that is shown.
    pub places: Vec<Span>,
    /// A number for what it is about, which is another one after a change.
    pub about: String,
    /// What somebody has answered.
    pub reply: Reply,
    /// The same as it stands in the file.
    written: String,
}

/// A warning that the program leaves out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Exception {
    /// Its code.
    pub code: String,
    /// Why.
    pub reason: String,
    /// Where that stands.
    pub span: Span,
}

/// Looks at everything that is known, and tries the program. `given` is what `audit.md` had until now. With `complete`, open questions count
/// as a problem.
///
/// ```
/// use mosaic_tools::Workspace;
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("main.mos", "export component App { Text(\"Hello\") }\n")]);
/// let audit = mosaic_tools::audit::audit(&workspace, "", false)?;
/// let contrast = audit.rows.iter().find(|row| row.criterion.number == "1.4.3").unwrap();
/// assert_eq!(contrast.outcome.name(), "held");
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub fn audit<'a>(
    workspace: &'a Workspace,
    given: &str,
    complete: bool,
) -> Result<Audit<'a>, Refusal> {
    let start = Instant::now();
    // With `[standards]`, what this is about is an error, too.
    workspace.checked();
    let is_other = |d: &&Diagnostic| d.is_error() && criteria(d.code).next().is_none();
    if workspace.diagnostics().find(is_other).is_some() {
        return Err(Refusal::Errors(View::default()));
    }
    let standard = workspace.project().standards().wcag.unwrap_or(Wcag::V22);
    let exceptions = exceptions(workspace);
    let problems: Vec<Diagnostic> = workspace.diagnostics().cloned().collect();
    let has_errors = problems.iter().any(Diagnostic::is_error);
    let ran = match has_errors {
        true => Ran {
            is_in_cells: running::is_in_cells(workspace),
            ..Ran::not("it has errors, and runs again without them")
        },
        false => running::run(workspace)?,
    };
    let given = page::read(given);
    let all = CRITERIA.iter();
    let all = all.filter(|one| standard == Wcag::V22 || !one.is_new);
    let rows = all.map(|criterion| row(workspace, criterion, &problems, &ran, &given));
    Ok(Audit {
        standard,
        rows: rows.collect(),
        exceptions,
        advice: ran.advice,
        states: ran.states,
        not_tried: ran.not_tried,
        time: start.elapsed(),
        written: Vec::new(),
        complete,
        workspace,
    })
}

/// Where `audit.md` belongs, or nothing for a file that belongs to no package.
pub fn place(workspace: &Workspace) -> Option<PathBuf> {
    let package = workspace.package();
    package.version.as_ref().map(|_| package.folder.join(PAGE))
}

/// What the program leaves out of what this is about.
fn exceptions(workspace: &Workspace) -> Vec<Exception> {
    let mut all = Vec::new();
    for file in workspace.files() {
        let parsed = workspace.project().parsed(file);
        for annotation in &parsed.module.annotations {
            let Some((code, reason)) = annotation.allowed() else {
                continue;
            };
            if criteria(code.name.as_str()).next().is_some() {
                all.push(Exception {
                    code: code.name.to_string(),
                    reason: reason.to_owned(),
                    span: annotation.span,
                });
            }
        }
    }
    all
}

/// Whether the program leaves out one of these codes at a place.
fn is_allowed(workspace: &Workspace, codes: &[&str], at: Span) -> bool {
    let parsed = workspace.project().parsed(at.file);
    parsed.module.annotations.iter().any(|annotation| {
        let code = annotation.allowed().map(|(code, _)| code.name);
        code.is_some_and(|code| codes.contains(&code.as_str())) && annotation.is_about(at)
    })
}

fn row(
    workspace: &Workspace,
    criterion: &'static Criterion,
    problems: &[Diagnostic],
    ran: &Ran,
    given: &[Given],
) -> Row {
    // A pointer in a terminal is on a whole cell.
    let is_there = !(ran.is_in_cells && criterion.number == "2.5.8");
    let is_of = |d: &&Diagnostic| is_there && criterion.codes.contains(&d.code);
    let found = problems.iter().filter(is_of).map(|d| Finding {
        message: d.message.clone(),
        span: Some(d.span),
        seen: None,
    });
    let mut findings: Vec<Finding> = found.collect();
    let is_in = |part: Span, whole: Span| {
        part.file == whole.file && whole.start <= part.start && part.end <= whole.end
    };
    for (number, finding) in &ran.findings {
        // The compiler has said it already, for all states: about the view, or about an argument of it. Or somebody is asked, because
        // it is like that only in some states, such as in a test of a part alone.
        let is_known = finding.span.is_some_and(|whole| {
            let mut said = findings.iter().filter_map(|other| other.span);
            said.any(|part| is_in(part, whole)) || ran.unsure.contains(&(*number, whole))
        });
        if *number == criterion.number && !is_known {
            findings.push(finding.clone());
        }
    }
    // The compiler looks whether something else changes what a drag changes.
    let has_no_other_way = |whole: Span| {
        let mut found = problems.iter().filter(|d| d.code == "access.only_drag");
        found.any(|d| is_in(d.span, whole))
    };
    let mut unsure = Vec::new();
    for (number, span) in &ran.unsure {
        if *number != criterion.number {
            continue;
        }
        if has_no_other_way(*span) {
            let message = "this can only be done by dragging, and not with the keyboard";
            findings.push(Finding {
                message: message.to_owned(),
                span: Some(*span),
                seen: None,
            });
        } else {
            unsure.push(*span);
        }
    }
    let was_tried = ran.states > 0 && running::TRIED.contains(&criterion.number);
    let given = given.iter().find(|one| one.number == criterion.number);
    let question = questions::about(criterion.number).filter(|_| !was_tried);
    let asked = if ran.is_in_cells && criterion.number == "1.4.4" {
        let why = "the terminal decides how large text is";
        Some(Wanted::Absent(why.to_owned()))
    } else if unsure.is_empty() {
        question.map(|question| asked(workspace, question, given))
    } else {
        Some(ask(workspace, questions::PULLED, unsure, given))
    };
    let states = count(ran.states, "state");
    let (outcome, how) = match (&asked, criterion.by) {
        _ if !findings.is_empty() => (Outcome::Broken, count(findings.len(), "place")),
        (None, By::Compiler) => (Outcome::Held, "decided by the compiler".to_owned()),
        (None, _) => (Outcome::Held, format!("tried in {states}")),
        (Some(Wanted::Absent(why)), _) => (Outcome::Absent, why.clone()),
        (Some(Wanted::Library), _) => (Outcome::Held, "the library does it".to_owned()),
        (Some(Wanted::Asked(asked)), _) => match &asked.reply {
            Reply::Yes { who, day } => (Outcome::Held, format!("{who} said so on {day}")),
            Reply::No { who, .. } => (Outcome::Broken, format!("{who} said that it isn't so")),
            Reply::Old(_) => (
                Outcome::Open,
                "what the answer was about has changed".to_owned(),
            ),
            Reply::Unclear(why) => (Outcome::Open, why.clone()),
            Reply::None => (Outcome::Open, "a person has to look".to_owned()),
        },
    };
    Row {
        criterion,
        outcome,
        how,
        findings,
        question: match asked {
            Some(Wanted::Asked(asked)) => Some(asked),
            _ => None,
        },
    }
}

/// What comes of a question for a program.
enum Wanted {
    Asked(Asked),
    /// There is nothing to ask about.
    Absent(String),
    /// The library does it, and the program doesn't go around that.
    Library,
}

fn asked(workspace: &Workspace, question: &'static Question, given: Option<&Given>) -> Wanted {
    let places = match question.about {
        About::Nothing(why) => return Wanted::Absent(why.to_owned()),
        About::All => Vec::new(),
        About::Uses(names) => uses(workspace, names),
        About::Words(words) => said(workspace, words),
        About::UsesOrWords(names, words) => {
            let mut places = uses(workspace, names);
            let line = |span: &Span| {
                let file = workspace.sources().file(span.file);
                (span.file, file.line_col(span.start).line)
            };
            // `Link("Pears", href: "/pears")` is one place.
            let known: Vec<_> = places.iter().map(line).collect();
            let more = said(workspace, words).into_iter();
            places.extend(more.filter(|span| !known.contains(&line(span))));
            places
        }
    };
    if places.is_empty() && question.about != About::All {
        return match question.about {
            About::Words(_) => Wanted::Library,
            _ => Wanted::Absent("the program has nothing like that".to_owned()),
        };
    }
    ask(workspace, question.ask, places, given)
}

fn ask(
    workspace: &Workspace,
    ask: &'static str,
    places: Vec<Span>,
    given: Option<&Given>,
) -> Wanted {
    let about = digest(workspace, ask, &places);
    let reply = given.map_or(Reply::None, |given| given.reply(&about));
    Wanted::Asked(Asked {
        ask,
        places,
        about,
        reply,
        written: given.map(|given| given.text.clone()).unwrap_or_default(),
    })
}

/// Where the program uses something with one of these names from the library.
fn uses(workspace: &Workspace, names: &[&str]) -> Vec<Span> {
    let index = &workspace.checked().index;
    let files: Vec<_> = workspace.files().collect();
    let is_meant = |id: DefinitionId| {
        let one = &index.definitions[id];
        workspace.project().is_std(one.span.file) && names.contains(&one.name.as_str())
    };
    let mut places: Vec<Span> = Vec::new();
    for (span, id) in &index.references {
        // An import isn't a use.
        let is_import = || {
            let items = &workspace.project().parsed(span.file).module.items;
            let around = items
                .iter()
                .find(|item| item.span.start <= span.start && span.end <= item.span.end);
            around.is_some_and(|item| matches!(item.kind, mosaic_syntax::ast::ItemKind::Import(_)))
        };
        if files.contains(&span.file) && is_meant(*id) && !is_import() {
            places.push(*span);
        }
    }
    places.dedup();
    places
}

/// Where the program has one of these words.
fn said(workspace: &Workspace, words: &[&str]) -> Vec<Span> {
    let mut places = Vec::new();
    for file in workspace.files() {
        let text = &workspace.sources().file(file).text;
        let tokens = lex(file, text).tokens.into_iter();
        let names = tokens.filter(|token| token.kind.is_name());
        let spans = names.map(|token| token.span);
        places.extend(spans.filter(|span| {
            let word = &text[span.start as usize..span.end as usize];
            words.contains(&word)
        }));
    }
    places
}

/// A number for the declarations around these places, or for everything that is shown. White space doesn't change it.
fn digest(workspace: &Workspace, ask: &str, places: &[Span]) -> String {
    // FNV-1a: the same in every version and on every computer.
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |text: &str| {
        for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
            sum = (sum ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    add(ask);
    for file in workspace.files() {
        let text = &workspace.sources().file(file).text;
        for item in &workspace.project().parsed(file).module.items {
            let is_in = |place: &Span| {
                place.file == file && item.span.start <= place.start && place.end <= item.span.end
            };
            let is_meant = match places {
                [] => !matches!(item.kind, mosaic_syntax::ast::ItemKind::Test(_)),
                _ => places.iter().any(is_in),
            };
            if is_meant {
                add(&text[item.span.start as usize..item.span.end as usize]);
            }
        }
    }
    format!("{sum:016x}")
}

impl Audit<'_> {
    /// How many criteria are like this.
    pub fn count(&self, outcome: Outcome) -> usize {
        let rows = self.rows.iter();
        rows.filter(|row| row.outcome == outcome).count()
    }

    /// The two files, each with its name and what is in it.
    pub fn files(&self) -> [(&'static str, String); 2] {
        let data = self.data(&|span| self.in_package(span));
        [(PAGE, self.page()), (DATA, data.pretty() + "\n")]
    }

    fn at(&self, span: Span) -> String {
        self.workspace.sources().locate(span)
    }

    /// A place as the files have it: the same from whichever folder the command runs.
    fn in_package(&self, span: Span) -> String {
        let folder = &self.workspace.package().folder;
        let place = self.workspace.place(span.file);
        let Some(inside) = place.and_then(|place| place.strip_prefix(folder).ok()) else {
            return self.at(span);
        };
        let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
        let at = self
            .workspace
            .sources()
            .file(span.file)
            .line_col(span.start);
        format!("{}:{}:{}", parts.join("/"), at.line, at.col)
    }

    fn summary(&self) -> String {
        let parts = [
            (Outcome::Broken, "broken"),
            (Outcome::Open, "for a person"),
            (Outcome::Held, "held"),
            (Outcome::Absent, "about nothing here"),
        ];
        let parts = parts.map(|(outcome, words)| format!("{} {words}", self.count(outcome)));
        parts.join(", ")
    }

    fn lines(&self, out: &mut String, findings: &[Finding], style: Style) {
        for finding in findings {
            let place = finding.span.map(|span| self.at(span) + ": ");
            let seen = finding.seen.as_ref().map(|seen| format!(" ({seen})"));
            let line = format!(
                "{}{}{}",
                place.unwrap_or_default(),
                finding.message,
                seen.unwrap_or_default()
            );
            let _ = writeln!(out, "  {}", style.wrap(&printable(&line), 2, 4));
        }
    }

    /// What is wrong, what wasn't tried, and how many criteria are how.
    pub fn overview(&self, style: Style) -> String {
        let mut out = String::new();
        for row in &self.rows {
            if row.outcome != Outcome::Broken {
                continue;
            }
            let Criterion { number, name, .. } = row.criterion;
            let _ = writeln!(out, "{} {}", style.bad(number), style.bold(name));
            if row.findings.is_empty() {
                let _ = writeln!(out, "  {}", printable(&row.how));
            }
            self.lines(&mut out, &row.findings, style);
            out.push('\n');
        }
        if !self.advice.is_empty() {
            let _ = writeln!(out, "{}, which breaks no criterion", style.bold("Advice"));
            self.lines(&mut out, &self.advice, style);
            out.push('\n');
        }
        for why in &self.not_tried {
            let _ = writeln!(out, "{}: {}", style.warning("not tried"), printable(why));
        }
        let sum = self.summary();
        let sum = match self.exit() {
            Exit::Fine => style.good(&sum),
            _ => style.error(&sum),
        };
        let _ = writeln!(
            out,
            "{sum}: WCAG {} for {}, {} tried, {:.2} s",
            self.standard.name(),
            self.workspace.name(),
            count(self.states, "state"),
            self.time.as_secs_f64()
        );
        out
    }
}

impl Answer for Audit<'_> {
    fn text(&self, style: Style) -> String {
        let mut out = self.overview(style);
        if !self.written.is_empty() {
            let names: Vec<_> = self.written.iter().map(|name| style.name(name)).collect();
            let why = match self.written.contains(&PAGE) {
                true => ". Keep `audit.md` with the code, because people answer in it",
                false => "",
            };
            let _ = writeln!(
                out,
                "wrote {} into the package{}",
                names.join(" and "),
                prose(why, style)
            );
        }
        if self.count(Outcome::Open) > 0 && place(self.workspace).is_some() {
            let _ = writeln!(
                out,
                "The questions for a person are in {}",
                style.name(PAGE)
            );
        }
        out
    }

    fn json(&self) -> Json {
        let mut answer = self.data(&|span| self.at(span));
        if let Json::Obj(fields) = &mut answer {
            fields.push(("written".into(), self.written.clone().into()));
        }
        answer
    }

    fn exit(&self) -> Exit {
        let is_open = self.complete && self.count(Outcome::Open) > 0;
        match self.count(Outcome::Broken) > 0 || is_open {
            true => Exit::Problem,
            false => Exit::Fine,
        }
    }
}

impl Audit<'_> {
    /// All of it for programs, with places as `at` writes them.
    fn data(&self, at: &dyn Fn(Span) -> String) -> Json {
        let list = |findings: &[Finding]| {
            let findings = findings.iter().map(|finding| {
                obj! {
                    "message" => finding.message.as_str(),
                    "at" => finding.span.map(at),
                    "seen" => finding.seen.clone(),
                }
            });
            Json::Arr(findings.collect())
        };
        let rows = self.rows.iter().map(|row| {
            let mut fields = vec![
                ("number".to_owned(), row.criterion.number.into()),
                ("name".to_owned(), row.criterion.name.into()),
                ("level".to_owned(), row.criterion.level.name().into()),
                ("outcome".to_owned(), row.outcome.name().into()),
                ("how".to_owned(), row.how.as_str().into()),
            ];
            if !row.findings.is_empty() {
                fields.push(("findings".to_owned(), list(&row.findings)));
            }
            if let Some(asked) = &row.question {
                let places: Vec<String> = asked.places.iter().map(|span| at(*span)).collect();
                fields.push(("question".to_owned(), asked.ask.into()));
                fields.push(("places".to_owned(), places.into()));
            }
            Json::Obj(fields)
        });
        let exceptions = self.exceptions.iter().map(|one| {
            obj! {
                "code" => one.code.as_str(),
                "reason" => one.reason.as_str(),
                "at" => at(one.span),
            }
        });
        obj! {
            "ok" => self.exit() == Exit::Fine,
            "standard" => format!("WCAG {}", self.standard.name()),
            "broken" => self.count(Outcome::Broken),
            "open" => self.count(Outcome::Open),
            "held" => self.count(Outcome::Held),
            "not_there" => self.count(Outcome::Absent),
            "states" => self.states,
            "not_tried" => self.not_tried.clone(),
            "criteria" => Json::Arr(rows.collect()),
            "advice" => list(&self.advice),
            "exceptions" => Json::Arr(exceptions.collect()),
        }
    }
}
