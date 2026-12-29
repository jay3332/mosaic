//! Checking programs with facts, and running them with a look at everything that the checker has proved.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_check::{Project, check};
use mosaic_interp::platform::Memory;
use mosaic_interp::{Code, Options, Runtime, Trap};
use mosaic_ir::Program;
use mosaic_ir::mono::mono;

use super::{Ask, Written};
use crate::compare::Finding;
use crate::compare::check::with_imports;
use crate::compare::parts::panicked;
use crate::shrink::{Limits, text};

/// How many programs are checked at once.
pub const TOGETHER: usize = 64;

/// What became of a program.
#[derive(Clone, Debug, Default)]
pub struct Judged {
    /// Whether the checker accepts it.
    pub is_accepted: bool,
    /// The values in its text that the checker doesn't take for ones of their types.
    pub refused: Vec<Range<usize>>,
    /// What is wrong with the checker, or with the program.
    pub findings: Vec<Finding>,
}

/// What programs have asked for.
#[derive(Clone, Debug, Default)]
pub struct Count {
    /// How many programs there were, and how many of them the checker has accepted.
    pub programs: u64,
    /// See [`Self::programs`].
    pub accepted: u64,
    /// How many values there were for each of the ways in which they may have changed, and how many of these were refused.
    values: BTreeMap<String, [u64; 2]>,
}

impl Count {
    /// Counts a program.
    pub fn add(&mut self, written: &Written, judged: &Judged) {
        self.programs += 1;
        self.accepted += u64::from(judged.is_accepted);
        for Ask { at, doubt, .. } in &written.asks {
            let ways = doubt.map_or("known".to_string(), |ways| ways.to_string());
            let [all, refused] = self.values.entry(ways).or_default();
            // Of `store.left`, the checker only marks `left`.
            let is_in = |span: &Range<usize>| {
                span.start <= at.start && at.end <= span.end
                    || at.contains(&span.start) && at.end == span.end
            };
            *all += 1;
            *refused += u64::from(judged.refused.iter().any(is_in));
        }
    }
}

impl fmt::Display for Count {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            programs, accepted, ..
        } = self;
        writeln!(f, "{accepted} of {programs} programs are accepted")?;
        writeln!(f, "  values  refused  in which ways they may have changed")?;
        for (ways, [all, refused]) in &self.values {
            writeln!(f, "{all:8} {refused:8}  {ways}")?;
        }
        Ok(())
    }
}

/// Checks and runs programs: they are modules of one package that don't import each other, so that the standard library is checked only
/// once for all.
#[derive(Debug)]
pub struct Judge {
    project: Project,
    files: Vec<FileId>,
}

impl Default for Judge {
    fn default() -> Self {
        let mut project = Project::new();
        project.add_package("app", "app/");
        Self {
            project,
            files: Vec::new(),
        }
    }
}

impl Judge {
    /// Judges programs. One that is refused only for its proofs runs too: a value that is wrong where the checker has said so is right.
    pub fn judge(&mut self, programs: &[Written]) -> Vec<Judged> {
        let together = catch_unwind(AssertUnwindSafe(|| self.together(programs)));
        together.unwrap_or_else(|panic| {
            *self = Self::default();
            if programs.len() == 1 {
                let findings = vec![panicked(&*panic)];
                return vec![Judged {
                    findings,
                    ..Judged::default()
                }];
            }
            let (some, others) = programs.split_at(programs.len() / 2);
            let mut judged = self.judge(some);
            judged.extend(self.judge(others));
            judged
        })
    }

    fn together(&mut self, programs: &[Written]) -> Vec<Judged> {
        for (i, program) in programs.iter().enumerate() {
            let text = with_imports(&self.project, &program.text);
            match self.files.get(i) {
                Some(file) => self.project.set_file(*file, text),
                None => {
                    let package = self.project.root().expect("there is a package");
                    let path = format!("p{i}.mos");
                    self.files.push(self.project.add_file(package, &path, text));
                }
            }
        }
        for file in &self.files[programs.len()..] {
            self.project.remove_file(*file);
        }
        let mut judged = vec![Judged::default(); programs.len()];
        // Only a program without other errors is complete, so those with some are taken out.
        let checked = loop {
            let checked = check(&self.project);
            let others = |d: &&Diagnostic| d.is_error() && d.code != "refine.unproved";
            let wrong: Vec<&Diagnostic> = checked.diagnostics.iter().filter(others).collect();
            if wrong.is_empty() {
                break checked;
            }
            for (file, judged) in self.files.iter().zip(&mut judged) {
                let mut own = wrong.iter().filter(|d| d.span.file == *file);
                if let Some(first) = own.next() {
                    let kind = format!("not a right program: {}", first.code);
                    let text = mosaic_base::render::text(self.project.sources(), first, false);
                    judged.findings.push(Finding::new(kind, text));
                    self.project.remove_file(*file);
                }
            }
        };
        let refused: Vec<Span> = (checked.diagnostics.iter())
            .filter(|d| d.is_error())
            .map(|d| d.span)
            .collect();
        let program = match mono(checked.program) {
            Ok(program) => Rc::new(program),
            Err(d) => panic!("mono: {}: {}", d.code, d.message),
        };
        for ((file, written), judged) in self.files.iter().zip(programs).zip(&mut judged) {
            if !judged.findings.is_empty() {
                continue;
            }
            let refused = refused.iter().filter(|span| span.file == *file);
            let refused: Vec<Span> = refused.copied().collect();
            judged.is_accepted = refused.is_empty();
            let range = |span: &Span| span.start as usize..span.end as usize;
            judged.refused = refused.iter().map(range).collect();
            for span in &refused {
                if let Some(ask) = written.at(*span)
                    && ask.doubt.is_none()
                {
                    let mut kind = "refused though it is known".to_string();
                    if ask.is_early {
                        kind += ": arguments";
                    }
                    judged
                        .findings
                        .push(Finding::new(kind, written.shown(*span)));
                }
            }
            judged
                .findings
                .extend(Self::wrong(&program, *file, written, &refused));
        }
        judged
    }

    /// Runs the tests of a file until one stops for a value that the checker has let through.
    fn wrong(
        program: &Rc<Program>,
        file: FileId,
        written: &Written,
        refused: &[Span],
    ) -> Option<Finding> {
        let tests = (0..program.tests.len()).filter(|test| program.tests[*test].span.file == file);
        for test in tests {
            let options = Options {
                step_limit: Some(200_000),
                checks_proofs: true,
                ..Options::default()
            };
            let run = || {
                let platform = Box::new(Memory::default());
                Runtime::new(Rc::clone(program), platform, options).run_test(test)
            };
            let trap: Trap = match catch_unwind(AssertUnwindSafe(run)) {
                Ok(Ok(())) => continue,
                Ok(Err(trap)) => trap,
                Err(panic) => return Some(panicked(&*panic)),
            };
            // Other stops belong to the program: a position that isn't in a list, for example.
            if trap.code() != Code::Unsupported {
                continue;
            }
            let span = trap.span().unwrap_or_default();
            let is_refused =
                |refused: &Span| refused.start <= span.start && span.end <= refused.end;
            if refused.iter().any(is_refused) {
                continue;
            }
            let ways = written.at(span).map(|ask| ask.doubt);
            let kind = match ways {
                Some(Some(ways)) => format!("wrong value: {ways}"),
                Some(None) => "wrong value: though it is known".to_string(),
                None => "wrong value: elsewhere".to_string(),
            };
            let name = &program.tests[test].name;
            let detail = format!("test {name}: {}: {}", written.shown(span), trap.message());
            return Some(Finding::new(kind, detail));
        }
        None
    }
}

impl Written {
    /// A program that somebody else has written, or that was made smaller.
    pub fn of(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            asks: Vec::new(),
        }
    }

    /// The value that is asked for at a place in the text.
    fn at(&self, span: Span) -> Option<&Ask> {
        let (start, end) = (span.start as usize, span.end as usize);
        let mut asks = self.asks.iter();
        asks.rfind(|ask| ask.at.start <= start && end <= ask.at.end)
    }

    /// A part of the text, with the line in which it is.
    fn shown(&self, span: Span) -> String {
        let part = span.start as usize..span.end as usize;
        let part = self.text.get(part).unwrap_or_default();
        let before = self.text.get(..span.start as usize).unwrap_or_default();
        let number = before.matches('\n').count();
        let line = self.text.lines().nth(number).unwrap_or_default();
        format!("`{part}` in line {}, `{}`", number + 1, line.trim())
    }
}

/// The smallest program that still has a wrong value which the checker lets through, or nothing if this one has none.
pub fn shrunk(program: &str) -> Option<String> {
    let mut judge = Judge::default();
    let mut are_wrong = |texts: &[String]| {
        let programs: Vec<Written> = texts.iter().map(Written::of).collect();
        let is_wrong = |finding: &Finding| finding.kind.starts_with("wrong value");
        let judged = judge.judge(&programs).into_iter();
        judged
            .map(|j| j.findings.iter().any(is_wrong))
            .collect::<Vec<bool>>()
    };
    if !are_wrong(&[program.to_string()])[0] {
        return None;
    }
    let mut small = by_lines(program, &mut are_wrong);
    loop {
        let smaller = text::shrink(&small, Limits::default(), &mut are_wrong);
        if smaller == small {
            return Some(small);
        }
        small = smaller;
    }
}

/// Leaves out whole lines and blocks as long as something is still wrong. A program has few of them, so this is quick, and little is left for
/// those who go over each token.
fn by_lines(program: &str, are_wrong: &mut dyn FnMut(&[String]) -> Vec<bool>) -> String {
    let mut lines: Vec<&str> = program.lines().collect();
    loop {
        let without = |cut: &BTreeSet<usize>| -> String {
            let left = lines.iter().enumerate().filter(|(at, _)| !cut.contains(at));
            left.map(|(_, line)| format!("{line}\n")).collect()
        };
        let mut good = |cuts: Vec<BTreeSet<usize>>| -> Vec<BTreeSet<usize>> {
            let texts: Vec<String> = cuts.iter().map(without).collect();
            let wrong = texts.chunks(TOGETHER).flat_map(&mut *are_wrong);
            let judged = cuts.into_iter().zip(wrong);
            judged
                .filter_map(|(cut, is_wrong)| is_wrong.then_some(cut))
                .collect()
        };
        let mut all = BTreeSet::new();
        let mut together = Vec::new();
        for cut in good(cuts(&lines)) {
            all.extend(cut);
            together.push(all.clone());
        }
        // As many of them as can go at once.
        let Some(cut) = good(together).pop() else {
            return without(&BTreeSet::new());
        };
        let left = lines.iter().enumerate().filter(|(at, _)| !cut.contains(at));
        lines = left.map(|(_, line)| *line).collect();
    }
}

/// The lines that may be left out together: each one, each block, and what is around a part of a block. The largest come first.
fn cuts(lines: &[&str]) -> Vec<BTreeSet<usize>> {
    let indent = |line: &str| line.len() - line.trim_start().len();
    let mut cuts: Vec<BTreeSet<usize>> = Vec::new();
    for (start, first) in lines.iter().enumerate() {
        // Those of a block that aren't in it, such as `if a {`, `} else {` and `}`.
        let mut marks = vec![start];
        if first.ends_with('{') {
            let after = lines.iter().enumerate().skip(start + 1);
            for (at, line) in after.filter(|(_, line)| indent(line) == indent(first)) {
                marks.push(at);
                if !line.ends_with('{') {
                    break;
                }
            }
        }
        let whole = start..=marks[marks.len() - 1];
        cuts.push(whole.clone().collect());
        for (part, mark) in marks.windows(2).enumerate() {
            let is_around = |at: &usize| !(mark[0] + 1..mark[1]).contains(at);
            cuts.push(whole.clone().filter(is_around).collect());
            if part > 0 {
                cuts.push((mark[0]..mark[1]).collect());
            }
        }
    }
    cuts.sort_by_key(|cut| Reverse(cut.len()));
    cuts
}

#[cfg(test)]
mod tests {
    use super::super::Ways;
    use super::*;

    #[test]
    fn whole_blocks_are_left_out() {
        let program =
            "func f() {\n  if a {\n    one()\n  } else {\n    bad()\n  }\n}\nfunc g() {\n}\n";
        let mut are_wrong = |texts: &[String]| -> Vec<bool> {
            let is_right = |text: &String| text.matches('{').count() == text.matches('}').count();
            let is_wrong = |text: &String| text.contains("func f") && text.contains("bad");
            let texts = texts.iter();
            texts.map(|text| is_right(text) && is_wrong(text)).collect()
        };
        let small = by_lines(program, &mut are_wrong);
        assert_eq!(small, "func f() {\n    bad()\n}\n");
    }

    #[test]
    fn a_value_is_found_by_its_place() {
        let ask = |at, doubt| Ask {
            at,
            doubt,
            is_early: false,
        };
        let written = Written {
            text: "need(max(a, b))".to_string(),
            asks: vec![ask(5..14, None), ask(9..10, Some(Ways::NONE))],
        };
        let at = |start, end| {
            let file = FileId::default();
            written.at(Span { file, start, end }).map(|ask| ask.doubt)
        };
        assert_eq!(at(5, 14), Some(None));
        assert_eq!(at(9, 10), Some(Some(Ways::NONE)));
        assert_eq!(at(12, 13), Some(None));
        assert_eq!(at(0, 4), None);
    }
}
