//! `mosaic test`: runs the `test` blocks of a package, and says what a failed one has seen.
//!
//! The interpreter runs them, as chapter 19 of the specification says. Here is what is around that: which tests are meant, and what
//! people and programs get to read.

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, FileId, SourceMap, Span, obj};
use mosaic_interp::tools::{Outcome, TestOptions, TestResult, run_tests};
use mosaic_interp::{Asked, Code, Items, Trap, Warning};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, Sizes, opt};
use mosaic_syntax::ast::ItemKind;

use crate::answer::{Answer, Exit, Failure, there_are};
use crate::report::{self, View, count};
use crate::stage::{OwnFonts, Refusal};
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// Steps after which a test counts as endless. That is some seconds. The time itself doesn't count, because it isn't the same on every machine.
pub(crate) const STEPS: u64 = 500_000_000;
/// What every test has in place of `clock` and `random`, whether the program names them or not.
pub(crate) const GIVEN: [&str; 2] = ["TestClock", "TestRandom"];
/// As many lines of a window as a text shows.
const LINES: usize = 40;
/// As many characters of a value as a text shows.
const VALUE: usize = 300;
/// As many characters of an expression as stand in front of its value.
const NAME: usize = 60;
/// As many characters of a value as are searched for what is nearly in it.
const SEARCHED: usize = 100_000;
/// As many names as a message lists.
const LISTED: usize = 8;

/// The name of the threads that tests run in. If the interpreter breaks in one of them, only that test has failed.
pub const THREADS: &str = "tests";

/// What came of the tests of a package.
#[derive(Clone, Debug)]
pub struct Tested {
    /// What was tested, such as `mail, 5 files`.
    pub subject: String,
    /// What has failed or is worth a word, in the order of the source.
    pub results: Vec<TestResult>,
    /// How many tests were as they should be.
    pub passed: usize,
    /// How many weren't.
    pub failed: usize,
    /// How many didn't run, because something else was asked for.
    pub left_out: usize,
    /// How long all of them took.
    pub time: Duration,
    /// The files, for saying where something is.
    sources: SourceMap,
    /// Where each test begins and ends. What is known of one that ran is the place of its name.
    blocks: Vec<Span>,
}

/// Runs the tests of a package: those in the file or folder `place`, or all without one, whose name has `filter` in it.
///
/// ```
/// use mosaic_tools::{Answer, Style, Workspace};
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("sums.mos", "test \"adds\" {\n  expect 1 + 1 == 2\n}\n")]);
/// let tested = mosaic_tools::test::run(&workspace, None, None)?;
/// assert_eq!((tested.passed, tested.failed), (1, 0));
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub fn run(
    workspace: &Workspace,
    place: Option<&Path>,
    filter: Option<&str>,
) -> Result<Tested, Refusal> {
    let files = workspace.files_in(place);
    let (program, assets) = program(workspace, &files)?;
    let own: Vec<&str> = program
        .tests
        .iter()
        .filter(|test| files.contains(&test.span.file))
        .map(|test| test.name.as_str())
        .collect();
    if let Some(filter) = filter
        && !own.is_empty()
        && !own.iter().any(|name| name.contains(filter))
    {
        return Err(no_such_test(&workspace.name(), &own, filter).into());
    }
    let subject = format!("{}, {}", workspace.name(), count(files.len(), "file"));
    let mut tested = Tested {
        subject,
        results: Vec::new(),
        passed: 0,
        failed: 0,
        left_out: 0,
        time: Duration::ZERO,
        sources: workspace.sources().clone(),
        blocks: blocks(workspace, &files),
    };
    // Without a file, the interpreter would take all there are, also those of other packages.
    if own.is_empty() {
        return Ok(tested);
    }
    let folders = folders(workspace, &files);
    let options = TestOptions {
        filter: filter.map(str::to_owned),
        files,
        time_limit: Duration::MAX,
        step_limit: Some(STEPS),
        folders,
        assets,
        own_fonts: OwnFonts::of(workspace).read(),
        ..TestOptions::default()
    };
    let step = progress::begin(What::Testing);
    let is_meant = |name: &&&str| filter.is_none_or(|filter| name.contains(filter));
    step.expect(own.iter().filter(is_meant).count());
    let report = run_tests(&program, workspace.sources(), &options, &mut |_| {
        step.done();
    });
    drop(step);
    tested.failed = report.failed();
    tested.passed = report.results.len() - tested.failed;
    tested.left_out = own.len() - report.results.len();
    tested.time = report.time;
    tested.results = report.results;
    tested.results.retain(|result| {
        !matches!(result.outcome, Outcome::Passed)
            || !result.warnings.is_empty()
            || !result.new_pictures.is_empty()
    });
    Ok(tested)
}

/// All `test` blocks of some files.
fn blocks(workspace: &Workspace, files: &[FileId]) -> Vec<Span> {
    let items = files
        .iter()
        .flat_map(|file| &workspace.project().parsed(*file).module.items);
    let tests = items.filter(|item| matches!(item.kind, ItemKind::Test(_)));
    tests.map(|item| item.span).collect()
}

/// The program with its tests and where its assets are by name, or that it has errors.
fn program(
    workspace: &Workspace,
    files: &[FileId],
) -> Result<(Program, HashMap<String, PathBuf>), Refusal> {
    let errors = || {
        let first = match files {
            [file] => Some(*file),
            _ => None,
        };
        Refusal::Errors(View {
            first,
            ..View::default()
        })
    };
    let mut of_package = workspace.loaded().diagnostics.iter();
    if of_package.any(Diagnostic::is_error) {
        return Err(errors());
    }
    let step = progress::begin(What::Checking);
    let checked = mosaic_check::check_for(workspace.project(), &GIVEN);
    drop(step);
    if checked.diagnostics.iter().any(Diagnostic::is_error) {
        return Err(errors());
    }
    let assets = checked.assets.iter().filter_map(|asset| {
        let place = workspace.project().place_of_asset(asset)?;
        Some((asset.name.clone(), place))
    });
    let assets = assets.collect();
    let options = MonoOptions {
        tests: true,
        advice: true,
        ..MonoOptions::app()
    };
    let _step = progress::begin(What::Optimizing);
    let program = mono_with(checked.program, &options)
        .map_err(|wrong| Failure::tool(wrong.message.clone()))?;
    let options = OptOptions {
        sizes: Sizes::Running,
        ..OptOptions::default()
    };
    Ok((opt(program, &options), assets))
}

/// That no test of a package or a file has this in its name.
pub(crate) fn no_such_test(of: &str, all: &[&str], filter: &str) -> Failure {
    let failure = Failure::usage(format!("no test of {of} has `{filter}` in its name"));
    match closest(filter, all.iter().copied()) {
        Some(close) => failure.hint(format!("Is it `{close}`?")),
        None => failure.hint(there_are(all.len(), &listed(all))),
    }
}

/// The names of tests in a message: `a long name`, `no name` and 3 more.
pub(crate) fn listed(all: &[&str]) -> String {
    let named = all.iter().take(LISTED).map(|name| format!("`{name}`"));
    let named: Vec<String> = named.collect();
    let more = match all.len().saturating_sub(LISTED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    named.join(", ") + &more
}

/// The folder of each of some files, where the pictures are that tests compare with.
pub(crate) fn folders(workspace: &Workspace, files: &[FileId]) -> HashMap<FileId, PathBuf> {
    let folders = files.iter().filter_map(|file| {
        let folder = workspace.place(*file)?.parent()?;
        Some((*file, folder.to_owned()))
    });
    folders.collect()
}

/// What stopped a test, for people.
pub(crate) fn what(trap: &Trap) -> &str {
    match (trap.code(), trap.sides()) {
        (Code::TestExpect, _) | (_, Some(_)) => "this isn't true",
        (Code::Interrupted, _) => "this doesn't end, or needs far too long",
        _ => trap.message(),
    }
}

impl Tested {
    /// `3 tests passed`, `1 test failed, 2 passed`
    fn summary(&self) -> String {
        match (self.failed, self.passed) {
            (0, 0) => "no tests".to_owned(),
            (0, passed) => format!("{} passed", count(passed, "test")),
            (failed, passed) => format!("{} failed, {passed} passed", count(failed, "test")),
        }
    }

    /// Why a test has failed, in the form of a problem that `mosaic check` finds.
    fn problem(&self, result: &TestResult) -> Option<Diagnostic> {
        let Outcome::Failed(failure) = &result.outcome else {
            return None;
        };
        let trap = &failure.trap;
        let is_own = |span| report::is_of_program(&self.sources, span);
        let place = report::stop_place(&self.sources, trap, is_own);
        let (span, inside) = place.unwrap_or((result.span, None));
        let mut found = Diagnostic::error(trap.code().name(), span, what(trap));
        found.notes.extend(inside);
        let has = |block: &Span, inner: Span| {
            block.file == inner.file && block.start <= inner.start && inner.end <= block.end
        };
        let mut blocks = self.blocks.iter();
        if !blocks.any(|block| has(block, result.span) && has(block, span)) {
            found = found.label(result.span, "the test");
        }
        Some(found)
    }

    fn failure_text(&self, result: &TestResult, style: Style) -> String {
        let (Outcome::Failed(failure), Some(mut problem)) = (&result.outcome, self.problem(result))
        else {
            return String::new();
        };
        // What is on the screen stands in lines of its own, below the place.
        let below = problem.message.find('\n');
        let below = below.map(|at| problem.message.split_off(at));
        let mut out = format!(
            "{} {}\n",
            style.error("failed:"),
            style.bold(&printable(&result.name))
        );
        out += &report::text(&self.sources, &problem, style);
        if let Some(below) = below {
            lines(&mut out, &below[1..]);
        }
        if let Some([left, right]) = failure.trap.sides() {
            let (left, right) = apart(left, right);
            let _ = writeln!(out, "  left:  {}", printable(&left));
            let _ = writeln!(out, "  right: {}", printable(&right));
        }
        for (what, value) in given(&failure.trap, &self.sources) {
            let _ = writeln!(out, "  {}: {}", printable(&what), printable(&value));
        }
        if let Some(items) = failure.trap.items() {
            for line in items.lines(shortened) {
                let _ = writeln!(out, "  {}", printable(&line));
            }
        }
        if let Some(turn) = failure.trap.turn() {
            let _ = writeln!(out, "  it ran because of {}", printable(turn));
        }
        for picture in &failure.pictures {
            let place = crate::files::shown(picture);
            let _ = writeln!(out, "  the new picture: {}", printable(&place));
        }
        if !result.printed.is_empty() {
            let _ = writeln!(out, "  printed:");
            lines(&mut out, &result.printed.join("\n"));
        }
        for (heading, text) in ["written:", "complaints:"].iter().zip(&failure.written) {
            if !text.is_empty() {
                let _ = writeln!(out, "  {heading}");
                lines(&mut out, text);
            }
        }
        for screen in &failure.screens {
            let _ = writeln!(out, "  on the screen:");
            lines(&mut out, &without_closed(screen));
        }
        out
    }

    fn failure_json(&self, result: &TestResult) -> Option<Json> {
        let (Outcome::Failed(failure), Some(problem)) = (&result.outcome, self.problem(result))
        else {
            return None;
        };
        let mut fields = vec![
            ("test".to_owned(), result.name.as_str().into()),
            (
                "test_at".to_owned(),
                self.sources.locate(result.span).into(),
            ),
        ];
        if let Json::Obj(more) = report::json(&self.sources, &problem) {
            fields.extend(more);
        }
        if let Some([left, right]) = failure.trap.sides() {
            fields.push(("left".into(), left.as_str().into()));
            fields.push(("right".into(), right.as_str().into()));
        }
        let given = given(&failure.trap, &self.sources);
        if !given.is_empty() {
            let given = given.into_iter();
            let given = given.map(|(what, value)| obj! { "what" => what, "value" => value });
            fields.push(("given".into(), Json::Arr(given.collect())));
        }
        match failure.trap.items() {
            Some(Items::For(items)) => {
                let items = items.iter().map(|item| {
                    let mut fields = Vec::new();
                    if let Some(name) = &item.name {
                        fields.push(("name".to_owned(), name.as_str().into()));
                    }
                    fields.push(("value".into(), item.value.as_str().into()));
                    if let Some(at) = item.at {
                        fields.push(("at".into(), at.into()));
                    }
                    Json::Obj(fields)
                });
                fields.push(("items".into(), Json::Arr(items.collect())));
            }
            Some(Items::NoneOf { count, first }) => {
                fields.push(("none_of".into(), (*count).into()));
                fields.push(("first".into(), first.clone().into()));
            }
            None => {}
        }
        if let Some(turn) = failure.trap.turn() {
            fields.push(("after".into(), turn.into()));
        }
        let mut list = |name: &str, all: Vec<String>| {
            if !all.is_empty() {
                fields.push((name.into(), all.into()));
            }
        };
        list("pictures", places(&failure.pictures));
        list("printed", result.printed.clone());
        for (name, text) in ["written", "complaints"].iter().zip(&failure.written) {
            list(name, text.lines().map(str::to_owned).collect());
        }
        let screens = failure.screens.iter();
        list(
            "screens",
            screens.map(|screen| without_closed(screen)).collect(),
        );
        Some(Json::Obj(fields))
    }

    /// What is probably a mistake, each once with the first test that has seen it.
    fn warnings(&self) -> Vec<(&TestResult, &Warning)> {
        let mut all: Vec<(&TestResult, &Warning)> = Vec::new();
        for result in &self.results {
            for warning in &result.warnings {
                if !all.iter().any(|(_, known)| *known == warning) {
                    all.push((result, warning));
                }
            }
        }
        all
    }

    fn new_pictures(&self) -> Vec<String> {
        let all = self.results.iter();
        all.flat_map(|result| places(&result.new_pictures))
            .collect()
    }
}

impl Answer for Tested {
    fn text(&self, style: Style) -> String {
        let mut out = String::new();
        for result in &self.results {
            let text = self.failure_text(result, style);
            if !text.is_empty() {
                out += &text;
                out.push('\n');
            }
        }
        for (result, warning) in self.warnings() {
            let place = match warning.span == Span::default() {
                true => String::new(),
                false => format!("{}: ", self.sources.locate(warning.span)),
            };
            let _ = writeln!(
                out,
                "{} {}{} (in {:?})",
                style.warning("warning:"),
                printable(&place),
                printable(&warning.message),
                result.name
            );
        }
        for picture in self.new_pictures() {
            let _ = writeln!(
                out,
                "new picture, right from now on: {}",
                printable(&picture)
            );
        }
        let summary = self.summary();
        let summary = match (self.failed, self.passed) {
            (0, 0) => style.warning(&summary),
            (0, _) => style.good(&summary),
            _ => style.error(&summary),
        };
        let _ = write!(out, "{summary} in {}", self.subject);
        if self.left_out > 0 {
            let _ = write!(out, ", {} left out", self.left_out);
        }
        if self.passed + self.failed > 0 {
            let _ = write!(out, ", {:.2} s", self.time.as_secs_f64());
        }
        out.push('\n');
        out
    }

    fn json(&self) -> Json {
        let failures = self.results.iter();
        let failures = failures.filter_map(|result| self.failure_json(result));
        let mut answer = obj! {
            "ok" => self.failed == 0,
            "passed" => self.passed,
            "failed" => self.failed,
            "left_out" => self.left_out,
            "ms" => self.time.as_millis() as u64,
            "failures" => Json::Arr(failures.collect()),
        };
        let Json::Obj(fields) = &mut answer else {
            return answer;
        };
        let warnings: Vec<Json> = self
            .warnings()
            .into_iter()
            .map(|(result, warning)| {
                let mut found = obj! {
                    "test" => result.name.as_str(),
                    "message" => warning.message.as_str(),
                };
                if warning.span != Span::default()
                    && let Json::Obj(fields) = &mut found
                {
                    let place = self.sources.locate(warning.span);
                    fields.push(("at".into(), place.into()));
                }
                found
            })
            .collect();
        if !warnings.is_empty() {
            fields.push(("warnings".into(), Json::Arr(warnings)));
        }
        let pictures = self.new_pictures();
        if !pictures.is_empty() {
            fields.push(("new_pictures".into(), pictures.into()));
        }
        answer
    }

    fn exit(&self) -> Exit {
        match self.failed {
            0 => Exit::Fine,
            _ => Exit::Problem,
        }
    }
}

fn places(all: &[PathBuf]) -> Vec<String> {
    all.iter().map(|place| crate::files::shown(place)).collect()
}

/// A screen without its layers that are closed, such as the hint of each button. Nobody sees them, and there are many.
fn without_closed(screen: &str) -> String {
    let is_closed = |line: &str| line.ends_with(" closed") || line.ends_with(" closed hidden");
    let mut out = String::with_capacity(screen.len());
    for line in screen.lines().filter(|line| !is_closed(line)) {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Lines of something below a heading, as many as somebody reads.
fn lines(out: &mut String, text: &str) {
    let all = text.lines().count();
    for line in text.lines().take(LINES) {
        let _ = writeln!(out, "    {}", printable(line));
    }
    if all > LINES {
        let _ = writeln!(out, "    … {}", count(all - LINES, "more line"));
    }
}

/// The beginning of a long value.
fn shortened(text: &str) -> String {
    match text.char_indices().nth(VALUE) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// What the call was given that gave the wrong answer, and how that is written there. What stands there as it is says nothing new.
pub(crate) fn given(trap: &Trap, sources: &SourceMap) -> Vec<(String, String)> {
    let (Some(asked), Some(place)) = (trap.asked(), trap.span()) else {
        return Vec::new();
    };
    let given = asked.given.iter().filter(|given| {
        !given.is_constant && given.span.file == place.file && given.span.start < given.span.end
    });
    let given = given.map(|given| {
        let words = sources.slice(with_owner(given.span, sources));
        let words = words.split_whitespace();
        let mut what = words.collect::<Vec<_>>().join(" ");
        if let Some((end, _)) = what.char_indices().nth(NAME) {
            what.truncate(end);
            what.push('…');
        }
        (what, around(asked, &given.value))
    });
    given.filter(|(what, value)| what != value).collect()
}

/// What a service has is known by the place of its own name: this adds the `cli.` of `cli.complaints`.
fn with_owner(span: Span, sources: &SourceMap) -> Span {
    let before = &sources.file(span.file).text[..span.start as usize];
    let Some(before) = before.strip_suffix('.') else {
        return span;
    };
    let owner = before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
    Span {
        start: owner.len() as u32,
        ..span
    }
}

/// A value that a call was given. Of a long one only the part that the call is about.
fn around(asked: &Asked, value: &str) -> String {
    let all: Vec<char> = value.chars().collect();
    if all.len() <= VALUE {
        return value.to_owned();
    }
    let part = |from: usize| {
        let (from, to) = (from.min(all.len() - VALUE), all.len().min(from + VALUE));
        let mut out = String::new();
        if from > 0 {
            out.push('…');
        }
        out.extend(&all[from..to]);
        if to < all.len() {
            out.push('…');
        }
        out
    };
    let wanted = asked.given.iter().map(|given| given.value.as_str());
    let wanted = wanted.skip(1).find(|wanted| *wanted != value);
    match (asked.func.as_str(), wanted) {
        ("ends_with", _) => part(all.len()),
        ("contains" | "has", Some(wanted)) => {
            let wanted = wanted.trim_matches('"');
            let wanted: Vec<char> = wanted.chars().take(VALUE).collect();
            match nearly_at(&all[..all.len().min(SEARCHED)], &wanted) {
                Some(at) => part(at.saturating_sub(VALUE / 3)),
                None => part(0),
            }
        }
        _ => part(0),
    }
}

/// Where `text` has something that is `wanted`, or nearly so: at least half of the letters are the same, in the same order.
fn nearly_at(text: &[char], wanted: &[char]) -> Option<usize> {
    let mut best = (wanted.len() / 2 + 1, None);
    // How many letters have to change between the beginning of `wanted` and what ends here in the text.
    let mut changes: Vec<usize> = (0..=wanted.len()).collect();
    for (end, letter) in text.iter().enumerate() {
        let mut before = 0;
        for (i, wanted) in wanted.iter().enumerate() {
            let same = before + usize::from(wanted != letter);
            before = changes[i + 1];
            changes[i + 1] = same.min(before + 1).min(changes[i] + 1);
        }
        let count = changes[wanted.len()];
        if count < best.0 {
            best = (count, Some((end + 1).saturating_sub(wanted.len())));
        }
    }
    best.1
}

/// Both sides of a comparison. Of long ones only the part around the first difference.
pub(crate) fn apart(left: &str, right: &str) -> (String, String) {
    let is_long = |text: &str| text.chars().count() > VALUE;
    if !is_long(left) && !is_long(right) {
        return (left.to_owned(), right.to_owned());
    }
    let same = left
        .chars()
        .zip(right.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let from = same.saturating_sub(VALUE / 4);
    let part = |text: &str| {
        let mut out = String::new();
        if from > 0 {
            out.push('…');
        }
        out.extend(text.chars().skip(from).take(VALUE));
        if text.chars().count() > from + VALUE {
            out.push('…');
        }
        out
    };
    (part(left), part(right))
}
