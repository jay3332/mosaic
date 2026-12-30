//! The type checker: it accepts right programs without a word, and finds the mistake in the others.

use std::rc::Rc;

use mosaic_base::{Diagnostic, FileId, Severity, SourceMap};
use mosaic_check::{Checked, Project, check, imports_for};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::validate::{Stage, validate};
use mosaic_syntax::lex;
use mosaic_syntax::token::TokenKind;

use super::Finding;
use super::levels::{Level, Levels};
use crate::change::is_added;

/// The path of the only file.
pub const PATH: &str = "app/main.mos";

/// Checks a program of one file.
pub fn checked(source: &str) -> (Project, Checked) {
    let mut project = Project::single(PATH, source);
    if project.has_small_prelude() {
        project = Project::single(PATH, with_imports(&project, source));
    }
    let checked = check(&project);
    (project, checked)
}

/// A made program as the text of a file. With the small prelude it needs imports, which stand at its end: there they move nothing.
pub fn with_imports(project: &Project, program: &str) -> String {
    match project.has_small_prelude() {
        true => format!("{program}\n{}", imports_for(program)),
        false => program.to_owned(),
    }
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
    /// All files, for places in them.
    pub sources: Rc<SourceMap>,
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
        let mut results = self.accepts_together(sources);
        if sources.len() > 1 {
            // What an `extend int: Trait` adds is known in all files, and comes before the names of
            // the module in another `extend int`. So such a program is asked about alone.
            for (source, result) in sources.iter().zip(&mut results) {
                if result.is_err() && source.lines().any(|line| line.starts_with("extend ")) {
                    *result = Self::default().accepts_together(&[source]).remove(0);
                }
            }
        }
        results
    }

    fn accepts_together(&mut self, sources: &[&str]) -> Vec<Result<Accepted, Finding>> {
        for (i, source) in sources.iter().enumerate() {
            let source = with_imports(&self.project, source);
            match self.files.get(i) {
                Some(file) => self.project.set_file(*file, source),
                None => {
                    let package = self.project.root().expect("there is a package");
                    self.files
                        .push(self.project.add_file(package, &format!("p{i}.mos"), source));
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
            let sources = Rc::new(self.project.sources().clone());
            return (self.files.iter().zip(results))
                .map(|(file, result)| match (result, &ready) {
                    (Some(finding), _) => Err(finding),
                    (None, Ok((levels, fast))) => Ok(Accepted {
                        program: Rc::clone(levels.plain()),
                        fast: Rc::clone(fast),
                        levels: Rc::clone(levels),
                        file: *file,
                        sources: Rc::clone(&sources),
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
    pub(crate) fn prepared(program: Program) -> Result<(Rc<Levels>, Rc<Program>), Finding> {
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
        let all = || {
            checked
                .diagnostics
                .iter()
                .filter(move |d| d.span.file == file && !is_foreseen(source, d))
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

/// Whether the checker is right to say this about any random program, or may be.
pub(super) fn is_foreseen(source: &str, d: &Diagnostic) -> bool {
    let named = &source[d.span.start as usize..d.span.end as usize];
    match d.code {
        // Whether children fit is a question for the prover, and the generator doesn't know the
        // answer. Nor does it know whether something reads a variable after its last change, whether
        // the condition of a `watch` can become true, or whether a `watch` still waits after it has
        // changed what it watches, it drops results, it sends events where the component is gone,
        // it gives `x.b` and `x.a` to a struct with the fields `a` and `b`, and it reads at
        // positions below 0 to see that the program stops. And it reads a context where its own
        // component provides another value, which is right as long as it gets the outer one.
        "call.swapped"
        | "event.unheard"
        | "layout.overflow"
        | "list.negative"
        | "provide.outer"
        | "statement.lost_change"
        | "statement.lost_error"
        | "watch.never_starts"
        | "watch.stops_itself" => true,
        "statement.unreachable" => is_added(named),
        // Many programs have names that nothing uses, and names are different everywhere in a
        // program. So this is right about a name that isn't mentioned again.
        "name.unused" => mentions(source, named) == 1,
        "needs.unused" => !is_needed(source, d.span.start as usize, named),
        _ => false,
    }
}

/// How often a name is mentioned in code. Words in texts don't count.
fn mentions(code: &str, name: &str) -> usize {
    mentions_after(code, name, |_| true)
}

/// The same with only those that stand after some kinds of tokens.
fn mentions_after(code: &str, name: &str, fits: impl Fn(TokenKind) -> bool) -> usize {
    let lexed = lex(FileId::default(), code);
    let mut before = TokenKind::Eof;
    let mut count = 0;
    for token in &lexed.tokens {
        let text = &code[token.span.start as usize..token.span.end as usize];
        // In a text it is written `$name`.
        let is_it = token.kind != TokenKind::StrText && text.trim_start_matches('$') == name;
        count += usize::from(is_it && fits(before));
        before = token.kind;
    }
    count
}

/// Whether the declaration around `at`, which consumes or needs a service there, mentions its name again, or calls a function of the
/// module that needs it.
fn is_needed(source: &str, at: usize, name: &str) -> bool {
    // Every declaration starts at the beginning of a line, and nothing inside of it does.
    let mut declarations = Vec::new();
    let mut start = 0;
    for (end, _) in source.match_indices('\n') {
        let next = source[end + 1..].chars().next();
        if next.is_some_and(char::is_alphabetic) {
            declarations.push(&source[start..=end]);
            start = end + 1;
        }
    }
    declarations.push(&source[start..]);
    let mut from = 0;
    let own = declarations.iter().find(|text| {
        from += text.len();
        at < from
    });
    let Some(own) = own else {
        return true;
    };
    // `provide name = …` doesn't use the one that is consumed.
    mentions_after(own, name, |before| before != TokenKind::Provide) > 1
        || declarations.iter().any(|other| {
            let head = other.lines().next().unwrap_or_default();
            let called = head
                .strip_prefix("func ")
                .and_then(|h| h.split(['(', '<']).next());
            let needs = head.split_once(" needs {").map_or("", |(_, needs)| needs);
            called.is_some_and(|called| mentions(own, called) > 0) && mentions(needs, name) > 0
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = "func load() needs { store } {
  store.load()
}

service queue {
  consume store, clock
  func wait() { await clock.sleep(1s) }
}

component App {
  consume store, clock
  mount { load() }
  \"the store, ß and $size\"
  \"ß\"
}
";

    #[test]
    fn words_in_texts_are_no_names() {
        assert_eq!(mentions(PROGRAM, "ß"), 0);
        assert_eq!(mentions(PROGRAM, "size"), 1);
        assert_eq!(mentions(PROGRAM, "store"), 4);
    }

    #[test]
    fn a_service_is_needed_by_what_mentions_it_or_calls_what_needs_it() {
        let needed = |from: &str, name: &str| {
            let start = PROGRAM.find(from).expect("it is there");
            let at = start + PROGRAM[start..].find(name).expect("it is there");
            is_needed(PROGRAM, at, name)
        };
        assert!(needed("func load", "store"));
        assert!(!needed("service", "store"));
        assert!(needed("service", "clock"));
        assert!(needed("component", "store"));
        assert!(!needed("component", "clock"));
        let provides = "component App {\n  consume size\n  provide size = 1 { \"\" }\n}\n";
        assert!(!is_needed(
            provides,
            provides.find("size").expect("it is there"),
            "size"
        ));
    }
}
