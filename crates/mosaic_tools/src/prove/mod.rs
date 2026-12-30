//! `mosaic prove`: what the `spec` blocks and kernels of a package say about it, and whether that is so.
//!
//! [`mosaic_prove`] decides. Here is which statements are asked, and what people and programs get to read. What isn't proved is
//! said as `mosaic check` says problems, with an example that was run, and with changes that were proved to help.

#[cfg(test)]
mod tests;

use std::fmt::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::progress::{self, What};
use mosaic_base::{Diagnostic, FileId, Span, obj};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_prove::check::{Checker, Options};
use mosaic_prove::prove::{Prover, SpecAnswer};

use crate::answer::{Answer, Exit, Failure};
use crate::report::{Report, View, count};
use crate::stage::Refusal;
use crate::style::{Style, printable};
use crate::workspace::Workspace;

/// What came of the statements of a package.
#[derive(Clone, Debug)]
pub struct Proven<'a> {
    /// Components and kernels that say something about themselves, in the order of the source.
    pub parts: Vec<Part>,
    /// What isn't proved.
    pub problems: Vec<Diagnostic>,
    /// How long all of it took.
    pub time: Duration,
    workspace: &'a Workspace,
    subject: String,
}

/// One component or kernel.
#[derive(Clone, Debug)]
pub struct Part {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub span: Span,
    /// Whether it is a kernel, whose versions are counted. Of a component, it is the statements.
    pub is_kernel: bool,
    /// What came of them.
    pub counts: Counts,
}

/// How many statements had which answer.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Counts {
    /// They always hold.
    pub proved: usize,
    /// They held for everything that was tried: a kernel with `verify sampled(n)`.
    pub tested: usize,
    /// There is a case in which they don't hold.
    pub refuted: usize,
    /// Nobody knows.
    pub unknown: usize,
    /// Nothing meets the conditions in front of them, so they say nothing.
    pub empty: usize,
    /// They belong to something generic that the program never uses.
    pub unused: usize,
}

impl Counts {
    fn add(&mut self, more: Self) {
        self.proved += more.proved;
        self.tested += more.tested;
        self.refuted += more.refuted;
        self.unknown += more.unknown;
        self.empty += more.empty;
        self.unused += more.unused;
    }

    /// Each with its word, without those that are 0.
    fn words(self) -> Vec<(usize, &'static str)> {
        let all = [
            (self.proved, "proved"),
            (self.tested, "tested"),
            (self.refuted, "refuted"),
            (self.unknown, "unknown"),
            (self.empty, "about nothing"),
            (self.unused, "not looked at, because nothing uses it"),
        ];
        all.into_iter().filter(|(number, _)| *number > 0).collect()
    }

    fn text(self) -> String {
        let words = self.words().into_iter();
        let words: Vec<String> = words
            .map(|(number, word)| format!("{number} {word}"))
            .collect();
        words.join(", ")
    }

    fn is_right(self) -> bool {
        self.refuted + self.unknown + self.empty == 0
    }
}

/// Decides everything that a package says about itself, or only what is in the file or folder `place`.
///
/// ```
/// use mosaic_tools::Workspace;
///
/// let mut workspace = Workspace::in_memory("app");
/// workspace.set_modules(&[("dot.mos", "\
/// export component Dot {
///   Box(size: 10px)
///   spec { assert forall v in self.children { v.width == 10px } }
/// }
/// ")]);
/// let proven = mosaic_tools::prove::prove(&workspace, None)?;
/// assert_eq!(proven.parts[0].counts.proved, 1);
/// # Ok::<_, mosaic_tools::stage::Refusal>(())
/// ```
pub fn prove<'a>(workspace: &'a Workspace, place: Option<&Path>) -> Result<Proven<'a>, Refusal> {
    let start = Instant::now();
    let files = workspace.files_in(place);
    let first = match files[..] {
        [file] => Some(file),
        _ => None,
    };
    if workspace
        .checked()
        .diagnostics
        .iter()
        .any(Diagnostic::is_error)
        || workspace.diagnostics().any(Diagnostic::is_error)
    {
        return Err(Refusal::Errors(View {
            first,
            ..View::default()
        }));
    }
    let source = &workspace.checked().program;
    let is_own = |span: Span| files.contains(&span.file);
    // Also what isn't exported and nothing uses yet.
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(source.clone(), &options)
        .map_err(|wrong| Failure::tool(wrong.message.clone()))?;
    let prover = Prover::new(&program);
    let checker = Checker::new(
        &prover,
        workspace.sources(),
        Options {
            overflow: false,
            ..Options::default()
        },
    );
    let step = progress::begin(What::Proving);
    let comps = program.comps.iter();
    let comps = comps.filter(|comp| !comp.specs.is_empty() && is_own(comp.span));
    let kernels = program
        .kernels
        .iter()
        .filter(|kernel| !kernel.impls.is_empty() && is_own(program.funcs[kernel.reference].span));
    step.expect(comps.count() + kernels.count());
    let mut parts: Vec<Part> = Vec::new();
    let mut problems: Vec<Diagnostic> = Vec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        if comp.specs.is_empty() || !is_own(comp.span) {
            continue;
        }
        let mut counts = Counts::default();
        let answers = prover.component(id);
        for (spec, answer) in comp.specs.iter().zip(&answers) {
            match answer {
                SpecAnswer::Answers(answers) => {
                    for answer in answers {
                        match answer.verdict.name() {
                            "proved" => counts.proved += 1,
                            "refuted" => counts.refuted += 1,
                            _ => counts.unknown += 1,
                        }
                    }
                }
                SpecAnswer::Contradiction => counts.empty += spec.asserts.len(),
                SpecAnswer::Unknown(_) => counts.unknown += spec.asserts.len(),
            }
        }
        if !counts.is_right() {
            // The rest of what it finds is what `mosaic check` says.
            let found = checker.component_with(id, &answers).into_iter();
            problems.extend(found.filter(|found| found.code.starts_with("spec.")));
        }
        parts.push(Part {
            name: comp.name.to_string(),
            span: comp.span,
            is_kernel: false,
            counts,
        });
        step.done();
    }
    for (id, kernel) in program.kernels.iter_enumerated() {
        let reference = &program.funcs[kernel.reference];
        if kernel.impls.is_empty() || !is_own(reference.span) {
            continue;
        }
        let mut counts = Counts::default();
        for answer in prover.kernel(id) {
            use mosaic_prove::kernel::Outcome;
            match answer.outcome {
                Outcome::Proved { .. } => counts.proved += 1,
                Outcome::Tested { .. } => counts.tested += 1,
                Outcome::Refuted(_) => counts.refuted += 1,
                Outcome::TooMany { .. } | Outcome::Unknown(_) => counts.unknown += 1,
            }
            problems.extend(answer.diagnostic());
        }
        parts.push(Part {
            name: program.funcs[kernel.func].name.to_string(),
            span: reference.span,
            is_kernel: true,
            counts,
        });
        step.done();
    }
    // Something generic is only there as what the program makes of it.
    for comp in &source.comps {
        let is_there = parts.iter().any(|part| part.span == comp.span);
        if !comp.specs.is_empty() && is_own(comp.span) && !is_there {
            parts.push(Part {
                name: comp.name.to_string(),
                span: comp.span,
                is_kernel: false,
                counts: Counts {
                    unused: comp.specs.iter().map(|spec| spec.asserts.len()).sum(),
                    ..Counts::default()
                },
            });
        }
    }
    let path = |file: FileId| workspace.sources().file(file).path.as_str();
    parts.sort_by_key(|part| (path(part.span.file), part.span.start));
    Ok(Proven {
        parts,
        problems,
        time: start.elapsed(),
        workspace,
        subject: format!("{}, {}", workspace.name(), count(files.len(), "file")),
    })
}

impl Proven<'_> {
    fn sum(&self) -> Counts {
        let mut sum = Counts::default();
        self.parts.iter().for_each(|part| sum.add(part.counts));
        sum
    }

    fn report(&self) -> Report<'_> {
        let can_edit = |file| self.workspace.can_edit(file);
        let view = View {
            limit: usize::MAX,
            ..View::default()
        };
        let sources = self.workspace.sources();
        Report::new(sources, "", &self.problems, &can_edit, view)
    }
}

impl Answer for Proven<'_> {
    fn text(&self, style: Style) -> String {
        let sources = self.workspace.sources();
        let mut out = String::new();
        for problem in self.report().problems {
            out += &crate::report::text(sources, problem, style);
            out.push('\n');
        }
        for part in &self.parts {
            let _ = writeln!(
                out,
                "{}: {}",
                style.name(&printable(&part.name)),
                part.counts.text()
            );
        }
        let sum = self.sum();
        let summary = match (sum.words().is_empty(), sum.is_right()) {
            (true, _) => style.warning("no statements"),
            (_, true) => style.good(&sum.text()),
            _ => style.error(&sum.text()),
        };
        let _ = writeln!(
            out,
            "{summary} in {}, {:.2} s",
            self.subject,
            self.time.as_secs_f64()
        );
        out
    }

    fn json(&self) -> Json {
        let sources = self.workspace.sources();
        let numbers = |counts: Counts| {
            obj! {
                "proved" => counts.proved,
                "tested" => counts.tested,
                "refuted" => counts.refuted,
                "unknown" => counts.unknown,
                "about_nothing" => counts.empty,
                "unused" => counts.unused,
            }
        };
        let parts = self.parts.iter().map(|part| {
            let mut fields = vec![
                ("name".to_owned(), part.name.as_str().into()),
                (
                    "kind".to_owned(),
                    if part.is_kernel {
                        "kernel"
                    } else {
                        "component"
                    }
                    .into(),
                ),
                ("at".to_owned(), sources.locate(part.span).into()),
            ];
            if let Json::Obj(more) = numbers(part.counts) {
                fields.extend(more.into_iter().filter(|(_, n)| n.as_i64() != Some(0)));
            }
            Json::Obj(fields)
        });
        let parts = Json::Arr(parts.collect());
        let report = self.report();
        let problems = report.problems.iter();
        let problems = problems.map(|problem| crate::report::json(sources, problem));
        let mut fields = vec![("ok".to_owned(), self.sum().is_right().into())];
        if let Json::Obj(more) = numbers(self.sum()) {
            fields.extend(more);
        }
        fields.push(("ms".into(), (self.time.as_millis() as u64).into()));
        fields.push(("parts".into(), parts));
        fields.push(("diagnostics".into(), Json::Arr(problems.collect())));
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        match self.sum().is_right() {
            true => Exit::Fine,
            false => Exit::Problem,
        }
    }
}
