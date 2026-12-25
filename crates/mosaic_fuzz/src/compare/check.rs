//! The type checker: it accepts right programs without a word, and finds the mistake in the others.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FileId, Severity};
use mosaic_check::{Checked, Project, check};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::validate::{Stage, validate};

use super::Finding;
use super::levels::{Level, Levels};

/// The path of the only file.
pub const PATH: &str = "app/main.mos";

/// Checks a program of one file.
pub fn checked(source: &str) -> (Project, Checked) {
    let project = Project::single(PATH, source);
    let checked = check(&project);
    (project, checked)
}

/// A program that the checker accepted.
#[derive(Clone, Debug)]
pub struct Accepted {
    /// The program, together with others that were checked at the same time, without type
    /// parameters.
    pub program: Rc<Program>,
    /// The same after all passes that make it faster.
    pub fast: Rc<Program>,
    /// The same in all levels of the optimizer.
    pub levels: Rc<Levels>,
    /// The file that this one was in.
    pub file: FileId,
}

/// Checks right programs, many at once: they are modules of one package that don't import each
/// other. Most of the time of a check goes into the standard library, and here it is spent once for
/// all.
#[derive(Debug)]
pub struct Checker {
    project: Project,
    files: Vec<FileId>,
}

impl Default for Checker {
    fn default() -> Self {
        let mut project = Project::new();
        project.add_package("app", "app/");
        Self {
            project,
            files: Vec::new(),
        }
    }
}

impl Checker {
    /// Checks programs. A right one has no errors and no warnings, and what comes out of the
    /// checker is well made.
    pub fn accepts(&mut self, sources: &[&str]) -> Vec<Result<Accepted, Finding>> {
        for (i, source) in sources.iter().enumerate() {
            match self.files.get(i) {
                Some(file) => self.project.set_file(*file, *source),
                None => {
                    let package = self.project.root().expect("there is a package");
                    self.files.push(
                        self.project
                            .add_file(package, &format!("p{i}.mos"), *source),
                    );
                }
            }
        }
        for file in &self.files[sources.len()..] {
            self.project.remove_file(*file);
        }
        let mut results: Vec<Option<Finding>> = vec![None; sources.len()];
        // A program is only complete without errors, so those with some are taken out.
        for _ in 0..3 {
            let checked = check(&self.project);
            let mut has_errors = false;
            for (file, result) in self.files.iter().zip(&mut results) {
                if result.is_none() {
                    *result = self.finding(&checked, *file);
                    if result.is_some() {
                        has_errors |= checked
                            .diagnostics
                            .iter()
                            .any(|d| d.span.file == *file && d.is_error());
                        self.project.remove_file(*file);
                    }
                }
            }
            if has_errors {
                continue;
            }
            let ready = Self::prepared(checked.program);
            let open: Vec<&str> = (sources.iter().zip(&results))
                .filter_map(|(source, result)| result.is_none().then_some(*source))
                .collect();
            if ready.is_err() && open.len() > 1 {
                // One of them is the reason.
                let (some, others) = open.split_at(open.len() / 2);
                let mut found = self.accepts(some);
                found.extend(self.accepts(others));
                let mut found = found.into_iter();
                let mut next = || found.next().expect("one for each that is open");
                return results
                    .into_iter()
                    .map(|result| result.map_or_else(&mut next, Err))
                    .collect();
            }
            return (self.files.iter().zip(results))
                .map(|(file, result)| match (result, &ready) {
                    (Some(finding), _) => Err(finding),
                    (None, Ok((levels, fast))) => Ok(Accepted {
                        program: Rc::clone(levels.plain()),
                        fast: Rc::clone(fast),
                        levels: Rc::clone(levels),
                        file: *file,
                    }),
                    (None, Err(finding)) => Err(finding.clone()),
                })
                .collect();
        }
        let finding = Finding::new(
            "check: changes its mind",
            "errors in other files go away one after the other",
        );
        results
            .into_iter()
            .map(|r| Err(r.unwrap_or_else(|| finding.clone())))
            .collect()
    }

    /// The program as backends get it, without and with the passes that make it faster.
    fn prepared(program: Program) -> Result<(Rc<Levels>, Rc<Program>), Finding> {
        let valid = |program: &Program, stage, name: &str| match validate(program, stage).first() {
            Some(first) => Err(Finding::new(
                format!("{name}: invalid IR"),
                first.to_string(),
            )),
            None => Ok(()),
        };
        valid(&program, Stage::Checked, "check")?;
        // Without a test, nothing leads to the function that does everything.
        let options = MonoOptions {
            keep_all: program.tests.is_empty(),
            ..MonoOptions::default()
        };
        let program = mono_with(program, &options)
            .map_err(|d| Finding::new(format!("mono: {}", d.code), d.message.clone()))?;
        valid(&program, Stage::Mono, "mono")?;
        let levels = Levels::new(Rc::new(program), options.keep_all);
        let fast = levels.get(Level::Balanced)?;
        Ok((Rc::new(levels), fast))
    }

    /// What the checker says about a file, errors first, because a warning can follow from one.
    fn finding(&self, checked: &Checked, file: FileId) -> Option<Finding> {
        let source = &*self.project.sources().file(file).text;
        // Many programs have names that nothing uses, and names are different everywhere in a
        // program. So this one is right if it is about a name that isn't mentioned again.
        let is_unused = move |d: &Diagnostic| {
            let name = self.project.sources().slice(d.span);
            let is_word = |c: char| c.is_alphanumeric() || c == '_';
            let mentions = source.match_indices(name).filter(|(at, _)| {
                let before = source[..*at].chars().next_back();
                let after = source[at + name.len()..].chars().next();
                // A literal, such as `'x'`, is no mention.
                !before.is_some_and(|c| is_word(c) || c == '\'' || c == '"')
                    && !after.is_some_and(is_word)
            });
            // Names like `é_x` are in the texts of programs too.
            !name.is_ascii() || mentions.count() == 1
        };
        // The rule is about functions, and the checker also reports what a component consumes.
        let is_consumed = move |d: &Diagnostic| {
            let line = source[..d.span.start as usize].rsplit('\n').next();
            line.is_some_and(|line| line.trim_start().starts_with("consume "))
        };
        let all = || {
            // Whether children fit is a question for the prover, and the generator doesn't know the
            // answer. Nor does it know whether something reads a variable after its last change, or
            // whether a condition has a constant value, and it drops results.
            let is_known = |d: &Diagnostic| match d.code {
                "layout.overflow"
                | "statement.lost_change"
                | "statement.lost_error"
                | "watch.never_starts"
                | "watch.stops_itself" => true,
                "name.unused" => is_unused(d),
                "needs.unused" => is_consumed(d),
                _ => false,
            };
            checked
                .diagnostics
                .iter()
                .filter(move |d| d.span.file == file && !is_known(d))
        };
        let of = |severity| all().filter(move |d| d.severity == severity);
        let mut sorted = of(Severity::Error).chain(of(Severity::Warning)).peekable();
        let first = sorted.peek()?;
        let kind = format!("check: {}: {}", first.code, without_names(&first.message));
        let text = sorted
            .map(|d| mosaic_base::render::text(self.project.sources(), d, false))
            .collect::<String>();
        Some(Finding::new(kind, text))
    }
}

/// A message without the parts of the program in it, so that messages about other programs are the
/// same.
fn without_names(message: &str) -> String {
    message
        .split('`')
        .step_by(2)
        .collect::<Vec<_>>()
        .join("`…`")
}
