//! What is kept from one check for the next ones never shows: after each change of a project, everything that a look gives is what one from
//! the beginning gives. And what is said early about a file is still there in the end.
//!
//! `ROUNDS=100000 SEED=7 cargo test --release -p mosaic_check --test kept -- --nocapture` makes more changes and says at once what it finds,
//! `ONLY=sqlime` stays in one package, `ALSO=/a:/b` adds packages, and `RUN=12` repeats one run.

mod common;

use std::fmt::{self, Debug, Write};
use std::hash::{DefaultHasher, Hasher};
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use common::changes::{changed, difference, packages, pieces, words};
use common::dice::{Dice, number};
use mosaic_base::{Diagnostic, FileId, Span};
use mosaic_check::{Checked, Look, Looked, Project, first_look, get_ready, load, look};
use mosaic_ir::shape::{Source, Sources};
use mosaic_ir::{Program, TyId, TypeTable};

/// How many changes are made to a package, one after the other.
const STEPS: u64 = 50;

/// What panicked last, and where. That can be on another thread than the one that hears of it.
static PANIC: Mutex<String> = Mutex::new(String::new());

/// A package that somebody works on.
struct Work {
    project: Project,
    /// Its files, with their first texts.
    files: Vec<(FileId, Arc<str>)>,
    /// What was there before each change.
    past: Vec<Vec<(FileId, Text)>>,
}

/// The text of a file, or that it isn't there.
#[derive(Clone, PartialEq)]
enum Text {
    Is(Arc<str>),
    Missing,
}

impl Work {
    fn text(&self, file: FileId) -> Text {
        match self.project.files().any(|there| there == file) {
            true => Text::Is(self.project.sources().file(file).text.clone()),
            false => Text::Missing,
        }
    }

    fn set(&mut self, file: FileId, text: Text) -> (FileId, Text) {
        let before = self.text(file);
        match text {
            Text::Is(text) => self.project.set_file(file, text),
            Text::Missing => self.project.remove_file(file),
        }
        (file, before)
    }

    /// One of the files that are there.
    fn pick(&self, dice: &mut Dice) -> Option<(FileId, Arc<str>)> {
        let there = |(file, _): &(FileId, _)| match self.text(*file) {
            Text::Is(text) => Some((*file, text)),
            Text::Missing => None,
        };
        let there: Vec<_> = self.files.iter().filter_map(there).collect();
        dice.pick(&there).cloned()
    }

    /// One of the library's files.
    fn library(&self, dice: &mut Dice) -> Option<(FileId, Arc<str>)> {
        let files: Vec<FileId> = self.project.files().collect();
        let files = files.into_iter().filter(|f| self.project.is_std(*f));
        let files: Vec<FileId> = files.collect();
        let file = *dice.pick(&files)?;
        Some((file, self.project.sources().file(file).text.clone()))
    }

    /// Changes something, and says what.
    fn change(&mut self, dice: &mut Dice) -> String {
        let Some((file, text)) = self.pick(dice) else {
            return self.back(dice);
        };
        let mut new = Vec::new();
        let what = match dice.below(20) {
            0..=6 => {
                new.push((file, changed(&text, dice)));
                "as people do"
            }
            7..=9 => {
                new.push((file, typed(&text, dice)));
                "letters"
            }
            10 => {
                // An item goes to another file, or is there twice.
                let mut items = pieces(&text);
                items.retain(|item| !text[item.clone()].starts_with([' ', '\t']));
                let (Some(item), Some((to, other))) = (dice.pick(&items), self.pick(dice)) else {
                    return self.back(dice);
                };
                new.push((to, format!("{other}\n{}", &text[item.clone()])));
                if to != file && !dice.one_in(3) {
                    let mut rest = text.to_string();
                    rest.replace_range(item.clone(), "");
                    new.push((file, rest));
                }
                "an item moves"
            }
            11 | 12 => {
                let all = words(&text);
                let (Some(old), Some(other)) = (dice.pick(&all), dice.pick(&all)) else {
                    return self.back(dice);
                };
                let old = &text[old.clone()];
                let name = match dice.one_in(4) {
                    true => text[other.clone()].to_owned(),
                    false => format!("{old}_new"),
                };
                for (file, _) in &self.files {
                    if let Text::Is(text) = self.text(*file) {
                        new.push((*file, renamed(&text, old, &name)));
                    }
                }
                "a name everywhere"
            }
            13 => {
                let before = self.set(file, Text::Missing);
                self.past.push(vec![before]);
                return format!("a file goes: {}", self.path(file));
            }
            14 => {
                let root = self.project.root().expect("the package");
                let path = format!("added_{}.mos", self.files.len());
                let added = self.project.add_file(root, &path, text.clone());
                self.files.push((added, text));
                self.past.push(vec![(added, Text::Missing)]);
                return format!("a file comes: {path}");
            }
            15 => {
                let (file, text) = self.library(dice).expect("the library");
                new.push((file, changed(&text, dice)));
                "the library"
            }
            16 => return self.first(),
            _ => return self.back(dice),
        };
        let mut shown = format!("{what}:");
        let mut before = Vec::new();
        for (file, text) in new {
            let old = self.set(file, Text::Is(text.as_str().into()));
            if let Text::Is(old) = &old.1
                && **old != *text
            {
                let _ = write!(
                    shown,
                    "\n== {}\n{}",
                    self.path(file),
                    difference(old, &text)
                );
            }
            before.push(old);
        }
        self.past.push(before);
        shown
    }

    /// Takes the last change back.
    fn back(&mut self, _: &mut Dice) -> String {
        for (file, text) in self.past.pop().into_iter().flatten().rev() {
            self.set(file, text);
        }
        "back".into()
    }

    /// Takes everything back.
    fn first(&mut self) -> String {
        while !self.past.is_empty() {
            for (file, text) in self.past.pop().into_iter().flatten().rev() {
                self.set(file, text);
            }
        }
        "back to the beginning".into()
    }

    fn path(&self, file: FileId) -> &str {
        &self.project.sources().file(file).path
    }
}

/// A text after a few keys.
fn typed(text: &str, dice: &mut Dice) -> String {
    let near = |at: usize| (0..=at).rev().find(|at| text.is_char_boundary(*at));
    let start = near(dice.below(text.len() + 1)).unwrap_or(0);
    let end = near((start + dice.below(5)).min(text.len())).unwrap_or(start);
    let keys = [
        "", "", "x", "1", " ", "\n", ".", ",", "(", ")", "{", "}", "\"", "=", "?", "// ", "a: 1",
        "import ",
    ];
    let key = dice.pick(&keys).expect("a key");
    format!("{}{key}{}", &text[..start], &text[end.max(start)..])
}

/// A text with another name in all places of a word.
fn renamed(text: &str, old: &str, new: &str) -> String {
    let mut out = text.to_owned();
    for place in words(text).into_iter().rev() {
        if &text[place.clone()] == old {
            out.replace_range(place, new);
        }
    }
    out
}

/// All types of a program. The table also has the way back, in no order.
struct Types<'a>(&'a TypeTable);

impl Debug for Types<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let all = (0..self.0.len()).map(|i| self.0.get(TyId(i as u32)));
        f.debug_list().entries(all).finish()
    }
}

/// What is kept of the source, in an order that is the same each time.
fn in_order(shown: &Sources) -> impl Debug + '_ {
    let structs = shown.structs.iter().map(|(id, source)| (id.0, source));
    let enums = shown.enums.iter().map(|(id, source)| (id.0, source));
    let mut all: [Vec<(u32, &Source)>; 2] = [structs.collect(), enums.collect()];
    all.iter_mut()
        .for_each(|all| all.sort_by_key(|(id, _)| *id));
    all
}

/// Everything that a look gives. This names each field, so that nobody can add one that isn't compared.
fn parts(looked: &Looked) -> Vec<(&'static str, Box<dyn Debug + '_>)> {
    let Looked { checked, here } = looked;
    let Checked {
        program,
        diagnostics,
        index,
        assets,
        texts,
        translations,
        seen,
    } = checked;
    let Program {
        types,
        structs,
        enums,
        refined,
        opaques,
        traits,
        impls,
        globals,
        funcs,
        comps,
        services,
        contexts,
        tokens,
        themes,
        usual,
        plain_theme,
        externs,
        kernels,
        tests,
        explores,
        app,
        lang,
        languages,
        shown,
    } = program;
    vec![
        ("diagnostics", Box::new(diagnostics)),
        ("definitions", Box::new(&index.definitions)),
        ("references", Box::new(&index.references)),
        ("types of expressions", Box::new(&index.types)),
        ("arguments", Box::new(&index.arguments)),
        ("what is here", Box::new(here)),
        ("types", Box::new(Types(types))),
        ("structs", Box::new(structs)),
        ("enums", Box::new(enums)),
        ("refined", Box::new(refined)),
        ("opaques", Box::new(opaques)),
        ("traits", Box::new(traits)),
        ("impls", Box::new(impls)),
        ("globals", Box::new(globals)),
        ("funcs", Box::new(funcs)),
        ("comps", Box::new(comps)),
        ("services", Box::new(services)),
        ("contexts", Box::new(contexts)),
        ("tokens", Box::new(tokens)),
        ("themes", Box::new(themes)),
        ("usual themes", Box::new((usual, plain_theme))),
        ("externs", Box::new(externs)),
        ("kernels", Box::new(kernels)),
        ("tests", Box::new(tests)),
        ("explores", Box::new(explores)),
        ("app", Box::new(app)),
        ("lang", Box::new(lang)),
        ("languages", Box::new(languages)),
        ("assets", Box::new(assets)),
        ("texts", Box::new(texts.list())),
        ("translations", Box::new(translations)),
        ("seen", Box::new(seen)),
        ("sources", Box::new(in_order(shown))),
    ]
}

/// A number for what something looks like, without keeping its text.
fn sum(of: &dyn Debug) -> u64 {
    struct Sum(DefaultHasher);
    impl Write for Sum {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.0.write(text.as_bytes());
            Ok(())
        }
    }
    let mut sum = Sum(DefaultHasher::new());
    write!(sum, "{of:?}").expect("nothing fails");
    sum.0.finish()
}

/// Says what is different if a look says something else than one that starts from the beginning.
fn compare(project: &Project, what: Look) -> Result<(), String> {
    let kept = Look {
        is_kept: true,
        ..what
    };
    let kept = look(project, &kept).expect("nothing stops it");
    get_ready(project);
    let anew = look(project, &what).expect("nothing stops it");
    for ((name, kept), (_, anew)) in parts(&kept).into_iter().zip(parts(&anew)) {
        if sum(&*kept) != sum(&*anew) {
            let (kept, anew) = (format!("{kept:#?}"), format!("{anew:#?}"));
            let shown = difference(&anew, &kept);
            return Err(format!(
                "{name} differ from a check from the beginning: {what:?}\n{shown}"
            ));
        }
    }
    Ok(())
}

/// Says what somebody hears early about a file that a look at everything doesn't say.
fn compare_early(project: &Project, file: FileId) -> Result<(), String> {
    let early = first_look(project, file, &AtomicBool::new(false)).expect("nothing stops it");
    let early = early.diagnostics;
    let all = Look {
        only_used: true,
        is_kept: true,
        ..Look::default()
    };
    let all = look(project, &all).expect("nothing stops it").checked;
    let is_there = |d: &Diagnostic| {
        let mut all = all.diagnostics.iter();
        all.any(|other| (other.code, other.span, &other.message) == (d.code, d.span, &d.message))
    };
    let gone = early.iter().filter(|d| !is_there(d));
    let shown: Vec<String> = gone
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    if shown.is_empty() {
        return Ok(());
    }
    let about = all.diagnostics.iter().filter(|d| d.span.file == file);
    let about: Vec<String> = about
        .map(|d| format!("{} at {:?}: {}", d.code, d.span, d.message))
        .collect();
    Err(format!(
        "said early, but not in the end:\n{}\nwhat is said in the end:\n{}",
        shown.join("\n"),
        about.join("\n")
    ))
}

/// Compares everything that can be asked now.
fn compare_all(work: &Work, dice: &mut Dice) -> Result<(), String> {
    let everything = Look {
        only_used: !dice.one_in(12),
        ..Look::default()
    };
    compare(&work.project, everything)?;
    let picked = match dice.one_in(8) {
        // Somebody reads the library.
        true => work.library(dice),
        false => work.pick(dice),
    };
    let Some((file, text)) = picked else {
        return Ok(());
    };
    // What an editor asks, about a word or not.
    let words = words(&text);
    let at = dice.pick(&words).filter(|_| dice.one_in(2));
    let one = Look {
        files: Some(&[file]),
        at: at.map(|at| Span::new(file, at.start as u32, at.end as u32)),
        ..Look::default()
    };
    compare(&work.project, one)?;
    match work.project.is_std(file) {
        true => Ok(()),
        false => compare_early(&work.project, file),
    }
}

/// Changes a package step by step. Says what went wrong, if something did.
fn run(number: u64, seed: u64, steps: u64) -> Option<String> {
    let mut dice = Dice::new(seed << 32 | number);
    let mut packages = packages();
    let also = std::env::var("ALSO").unwrap_or_default();
    packages.extend(
        also.split(':')
            .filter(|path| !path.is_empty())
            .map(Into::into),
    );
    let package = dice.pick(&packages).expect("a package");
    let mut project = load(package).project;
    if let Some(root) = project.root()
        && dice.one_in(3)
    {
        // Somebody translates it, which makes the notes at the texts of the library count.
        project.set_language(root, "en", Span::default());
        project.add_translations(root, "de", "languages/de.toml", "");
    }
    if dice.one_in(3) {
        project.use_small_prelude();
    }
    let own = project.files().filter(|f| !project.is_std(*f));
    let files = own.map(|f| (f, project.sources().file(f).text.clone()));
    let mut work = Work {
        files: files.collect(),
        project,
        past: Vec::new(),
    };
    for step in 0..steps {
        let changed = match step {
            0 => "nothing".into(),
            _ => work.change(&mut dice),
        };
        let compared = AssertUnwindSafe(|| compare_all(&work, &mut dice));
        let problem = match std::panic::catch_unwind(compared) {
            Ok(Ok(())) => continue,
            Ok(Err(problem)) => problem,
            Err(_) => PANIC.lock().unwrap().clone(),
        };
        let package = package.display();
        return Some(format!(
            "== run {number}, step {step}, {package}: {problem}\nafter this change: {changed}"
        ));
    }
    None
}

/// How long looks take, as parts of a check of everything from the beginning.
fn times() -> String {
    let mut out = String::new();
    for package in packages().iter().step_by(6) {
        let project = load(package).project;
        project.parse_all();
        let own = project.files().filter(|f| !project.is_std(*f));
        let file = own.max_by_key(|f| project.sources().file(*f).text.len());
        let best = |work: &dyn Fn()| {
            let times = (0..15).map(|_| {
                let start = std::time::Instant::now();
                work();
                start.elapsed().as_secs_f64()
            });
            times.fold(f64::MAX, f64::min)
        };
        let used = |is_kept| Look {
            only_used: true,
            is_kept,
            ..Look::default()
        };
        let all = best(&|| drop(look(&project, &Look::default())));
        let anew = best(&|| drop(look(&project, &used(false))));
        let kept = best(&|| drop(look(&project, &used(true))));
        let never = AtomicBool::new(false);
        let first = file.map(|file| best(&|| drop(first_look(&project, file, &never))));
        let none = project.files().next().map(|_| {
            let empty = Project::new();
            best(&|| drop(look(&empty, &used(true))))
        });
        let _ = writeln!(
            out,
            "TIMES all {:.1} ms, anew {:.3}, kept {:.3}, first {:.3}, kept and empty {:.3}: {}",
            all * 1e3,
            anew / all,
            kept / all,
            first.unwrap_or_default() / all,
            none.unwrap_or_default() / all,
            package.display()
        );
    }
    out
}

/// Makes each mistake on purpose, and says which change has shown it. It fails in any case, so that this can be read.
#[test]
fn nothing_shows_what_is_kept() {
    let mut all = vec![times()];
    std::panic::set_hook(Box::new(|panic| *PANIC.lock().unwrap() = panic.to_string()));
    for mistake in 0..=7 {
        mosaic_check::MISTAKE.store(mistake, Ordering::Relaxed);
        let began = std::time::Instant::now();
        let rounds = if mistake == 0 { 10_000_u64 } else { 6000 };
        let next = AtomicU64::new(0);
        let failed: Mutex<Vec<String>> = Mutex::default();
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        // Another seed than in the usual run.
        std::thread::scope(|scope| {
            for _ in 0..threads.min(8) {
                scope.spawn(|| {
                    while let number = next.fetch_add(1, Ordering::Relaxed)
                        && number < rounds.div_ceil(STEPS)
                        && failed.lock().unwrap().len() < if mistake == 0 { 6 } else { 1 }
                        && began.elapsed().as_secs() < if mistake == 0 { 900 } else { 120 }
                    {
                        failed.lock().unwrap().extend(run(number, 2, STEPS));
                    }
                });
            }
        });
        let runs = next.into_inner();
        let mut found = failed.into_inner().unwrap();
        if found.is_empty() {
            found.push("nothing found".to_owned());
        }
        let found: Vec<String> = found
            .iter()
            .map(|f| f.chars().take(1500).collect())
            .collect();
        all.push(format!(
            "MISTAKE {mistake}, {runs} runs, {:?}: {}",
            began.elapsed(),
            found.join("\n")
        ));
    }
    let _ = std::panic::take_hook();
    panic!("{}", all.join("\n"));
}
