//! Works in the background in workers: they do the same as in the page, in every detail. In Node, where threads stand in for workers, and in a browser.

mod common;

use std::path::{Path, PathBuf};

use mosaic_base::json::Json;
use mosaic_base::{Span, Symbol};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{FuncId, Program};
use mosaic_js::code::{Facts, Gen};
use mosaic_js::js::tree::{Expr as E, Func as F, Item};
use mosaic_js::{Entry, Options, Workers, files_of_script, generate};

const CASES: &str = include_str!("programs/workers.mos");
/// The cases of native programs, whose threads do the same.
const THREADS: &str = include_str!("../../mosaic_c/tests/threads.mos");

fn options(is_dev: bool, workers: bool) -> Options {
    let options = match is_dev {
        true => Options::dev(Default::default()),
        false => Options::release(Default::default()),
    };
    Options {
        workers: workers_if(workers),
        ..options
    }
}

fn workers_if(wanted: bool) -> Workers {
    if wanted { Workers::Long } else { Workers::Never }
}

fn compile(source: &str, is_dev: bool) -> Program {
    let project = Project::single("cases.mos", source.to_owned());
    let checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(shown.is_empty(), "{shown}");
    let keep = MonoOptions {
        keep_all: true,
        ..Default::default()
    };
    let program = mono_with(checked.program, &keep).expect("a program that ends");
    let passes = OptOptions {
        level: match is_dev {
            true => OptLevel::Dev,
            false => OptLevel::Release,
        },
        keep_unused: true,
        ..Default::default()
    };
    opt(program, &passes)
}

/// `case0` and so on.
fn cases(program: &Program) -> Vec<FuncId> {
    let find = |name: String| {
        let mut all = program.funcs.iter_enumerated();
        all.find(|(_, func)| func.name.as_str() == name)
            .map(|(id, _)| id)
    };
    (0..).map_while(|i| find(format!("case{i}"))).collect()
}

/// Writes a module that can start and cancel each of these functions.
fn build(name: &str, source: &str, is_dev: bool, workers: bool) -> (PathBuf, usize) {
    let program = compile(source, is_dev);
    let cases = cases(&program);
    let options = options(is_dev, workers);
    let facts = Facts::of(&program, &options);
    let mut g = Gen::new(&facts, &options);
    let runs = cases.iter().map(|id| {
        let case = g.func_var(*id);
        let (start, top) = (g.of_runtime("start"), g.of_runtime("top"));
        let steps = E::call(case.into(), vec![top.clone()], Span::default());
        let start = E::call(start, vec![top, steps], Span::default());
        F::giving(vec![], start).into()
    });
    let runs = E::Array(runs.collect());
    let task = g.script.vars.add(Symbol::new("task"));
    let is_over = F::giving(vec![task], E::from(task).member("_over")).into();
    let cancel = g.of_runtime("cancel");
    for (name, value) in [("runs", runs), ("isOver", is_over), ("cancel", cancel)] {
        let var = g.script.vars.add(Symbol::new(name));
        g.script.exports.push((var, Symbol::new(name)));
        g.script.items.push(Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        });
    }
    let script = g.script().unwrap_or_else(|missing| panic!("{missing:?}"));
    let place = if workers { "apart" } else { "here" };
    let kind = if is_dev { "dev" } else { "release" };
    let folder = common::folder(&format!("workers_{name}_{kind}_{place}"));
    for file in files_of_script(&script, &options) {
        std::fs::write(folder.join(file.path), file.text).expect("a file");
    }
    std::fs::write(folder.join("package.json"), r#"{ "type": "module" }"#).expect("a file");
    (folder, cases.len())
}

/// What a case has printed, how it ended, and what the workers did.
#[derive(Clone, PartialEq, Debug)]
struct Ran {
    printed: String,
    end: String,
    seen: Json,
}

impl Ran {
    fn count(&self, name: &str) -> i64 {
        self.seen.get(name).and_then(Json::as_i64).expect(name)
    }
}

fn run(folder: &Path, how: &str, cases: &[usize]) -> Vec<Ran> {
    run_with(folder, how, cases, [0, 0])
}

/// The same. With `how` as `cancelled`, each is cancelled after so many milliseconds, and looked at so many later.
fn run_with(folder: &Path, how: &str, cases: &[usize], times: [u32; 2]) -> Vec<Ran> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/workers");
    let numbers: Vec<String> = cases.iter().map(ToString::to_string).collect();
    let times = times.map(|ms| ms.to_string());
    let folder = folder.to_str().expect("a path that is text");
    let mut args = vec![folder, how, &times[0], &times[1]];
    args.extend(numbers.iter().map(String::as_str));
    let printed = common::node(&tests, "run.mjs", &args);
    let lines = printed.lines().map(|line| Json::parse(line).expect("JSON"));
    let ran = lines.map(|line| {
        let [printed, end, seen] = line.as_arr().expect("a list") else {
            panic!("three things: {line:?}")
        };
        let printed = printed.as_arr().expect("a list").iter();
        let printed: Vec<_> = printed.filter_map(Json::as_str).collect();
        Ran {
            printed: printed.join("\n"),
            end: end.as_str().expect("an end").to_owned(),
            seen: seen.clone(),
        }
    });
    ran.collect()
}

/// Runs all cases in the page and in workers, and says what is different.
fn compare(name: &str, source: &str) -> Vec<Vec<Ran>> {
    let both = [true, false].map(|is_dev| {
        let (here, count) = build(name, source, is_dev, false);
        let (apart, _) = build(name, source, is_dev, true);
        let all: Vec<usize> = (0..count).collect();
        assert!(count > 5 && !here.join("work.js").exists() && apart.join("work.js").exists());
        let right = run(&here, "right", &all);
        let ran = run(&apart, "right", &all);
        assert_eq!(ran.len(), count, "{name}");
        for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
            let what = |ran: &Ran| (ran.printed.clone(), ran.end.clone());
            assert_eq!(what(ran), what(right), "{name}, case{i}, dev: {is_dev}");
            assert!(ran.count("works") > 0, "case{i} runs in the page: {ran:?}");
            assert_eq!(right.count("made"), 0);
            // It would run in the page, so nobody would see it otherwise.
            let has_failed = ran.count("failed") > 0;
            assert_eq!(has_failed, ran.end != "ends", "{name}, case{i}: {ran:?}");
        }
        ran
    });
    both.to_vec()
}

#[test]
fn works_do_the_same_in_workers() {
    for ran in compare("cases", CASES) {
        // Long lists come in pieces, and go to each worker once.
        assert!(ran[2].count("pieces") > 1 && ran[2].count("back") > 1);
        assert_eq!((ran[3].count("made"), ran[3].count("works")), (1, 12));
        assert!(ran[3].count("pieces") < 12, "{:?}", ran[3]);
        assert!(ran[6].count("made") > 1 && ran[6].count("most") <= 8);
    }
}

#[test]
fn works_of_native_programs() {
    compare("threads", THREADS);
}

/// Without workers, everything runs in the page.
#[test]
fn works_where_no_worker_can_be() {
    for is_dev in [true, false] {
        let (folder, count) = build("without", CASES, is_dev, true);
        // The last one takes long.
        let all: Vec<usize> = (0..count - 1).collect();
        let right = run(&folder, "right", &all);
        // An old browser, a policy that forbids it, and a file that isn't there.
        for how in ["none", "refused", "missing"] {
            let ran = run(&folder, how, &all);
            for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
                let what = |ran: &Ran| (ran.printed.clone(), ran.end.clone());
                assert_eq!(what(ran), what(right), "{how}, case{i}, dev: {is_dev}");
            }
        }
        // The script of another version, which has other names for everything.
        let path = folder.join("work.js");
        let script = std::fs::read_to_string(&path).expect("the script");
        let at = script.find("work.js?").expect("its address") + "work.js?".len();
        let mut other = script;
        other.replace_range(at..at + 12, "000000000000");
        std::fs::write(&path, other).expect("a file");
        let ran = run(&folder, "right", &all);
        for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
            let what = |ran: &Ran| (ran.printed.clone(), ran.end.clone());
            assert_eq!(what(ran), what(right), "case{i}, dev: {is_dev}");
        }
    }
}

/// What is cancelled does nothing any more, and a worker that goes on with it for a second is ended.
#[test]
fn works_that_nobody_waits_for() {
    for is_dev in [true, false] {
        let (folder, count) = build("cancelled", CASES, is_dev, true);
        let short: Vec<usize> = (0..count - 1).collect();
        let right = run(&folder, "right", &short);
        for after in [0, 1, 4, 15, 50, 120] {
            let ran = run_with(&folder, "cancelled", &short, [after, 30]);
            for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
                let is_same = right.printed.starts_with(&ran.printed);
                assert!(is_same, "case{i} after {after} ms, dev: {is_dev}: {ran:?}");
                assert!(ran.end == "cancelled" || ran.end == right.end, "{ran:?}");
            }
        }
        let long = [count - 1];
        let soon = &run_with(&folder, "cancelled", &long, [100, 500])[0];
        assert_eq!((&*soon.printed, soon.count("there")), ("begins", 1));
        let later = &run_with(&folder, "cancelled", &long, [100, 1300])[0];
        assert_eq!((&*later.printed, later.count("there")), ("begins", 0));
    }
}

/// A whole page: in a browser, under several addresses and policies, and where there can't be workers.
#[test]
fn a_page_with_workers() {
    if !common::has_browser() {
        return;
    }
    for (is_dev, base) in [(true, "/"), (false, "/shop/")] {
        let folder = page(is_dev, base, true);
        let folder = folder.to_str().expect("a path that is text");
        let found = common::app::browser("workers.mjs", &[folder, base]);
        assert_eq!(found.len(), 7);
        for line in found {
            let [way, seen, printed, errors, asked, workers, longest, time] =
                line.as_arr().expect("a list")
            else {
                panic!("eight things: {line:?}")
            };
            let way = way.as_str().expect("a name");
            println!("{way}: still for {longest:?} of {time:?} ms, {workers:?} workers");
            for (i, seen) in seen.as_arr().expect("a list").iter().enumerate() {
                assert_eq!(seen.as_str(), Some("right"), "{way}, step {i}, dev: {is_dev}");
            }
            assert_eq!(printed.to_string(), r#"["before the end"]"#, "{way}");
            let errors = errors.to_string();
            let is_right = errors.starts_with("[\"list.index: ") && errors.contains("20000 items\"]");
            assert!(is_right, "{way}: {errors}");
            let has_workers = matches!(way, "plain" | "deep" | "policy");
            assert_eq!(workers.as_i64() > Some(0), has_workers, "{way}");
            let is_asked = !matches!(way, "forbidden" | "old");
            assert_eq!(asked.as_i64() > Some(0), is_asked, "{way}");
        }
    }
}

/// Writes the page of `workers_page.mos`.
fn page(is_dev: bool, base: &str, workers: bool) -> PathBuf {
    let source = include_str!("programs/workers_page.mos").to_owned();
    let project = Project::single("page.mos", source);
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(shown.is_empty(), "{shown}");
    mosaic_check::start(&project, &mut checked).expect("an app");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    let passes = OptOptions {
        level: if is_dev { OptLevel::Dev } else { OptLevel::Release },
        ..Default::default()
    };
    let options = match is_dev {
        true => Options::dev(Entry::App),
        false => Options::release(Entry::App),
    };
    let options = Options {
        workers: workers_if(workers),
        base_path: base.to_owned(),
        ..options
    };
    let output = generate(&opt(program, &passes), None, &options);
    let output = output.unwrap_or_else(|missing| panic!("{missing:?}"));
    let folder = common::folder(&format!("workers_page_{is_dev}_{workers}"));
    for file in &output.files {
        let to = folder.join(&file.path);
        std::fs::create_dir_all(to.parent().expect("a folder")).expect("a folder");
        std::fs::write(to, &file.text).expect("a file");
    }
    folder
}
