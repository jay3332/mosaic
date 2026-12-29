//! Works in the background in workers: they do the same as in the page, in every detail. In Node, where threads stand in for workers, and in a browser.

mod common;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use common::interp::{Random, is_data};
use common::values::Writer;
use mosaic_base::json::Json;
use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_check::Project;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptLevel, OptOptions, opt};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Program, Ty, TyId};
use mosaic_js::code::{Facts, Gen, cut};
use mosaic_js::js::tree::{Expr as E, Func as F, Item};
use mosaic_js::{Entry, Options, Workers, files_of_script, generate};

const CASES: &str = include_str!("programs/workers.mos");
const PIECES: &str = include_str!("programs/pieces.mos");
const CARDS: &str = include_str!("programs/cards.mos");
/// The cases of native programs, whose threads do the same.
const THREADS: &str = include_str!("../../mosaic_c/tests/threads.mos");

fn options(is_dev: bool, workers: Workers) -> Options {
    let options = match is_dev {
        true => Options::dev(Default::default()),
        false => Options::release(Default::default()),
    };
    Options { workers, ..options }
}

fn workers_if(wanted: bool) -> Workers {
    if wanted {
        Workers::Long
    } else {
        Workers::Never
    }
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
fn build(name: &str, source: &str, is_dev: bool, workers: Workers) -> (PathBuf, usize) {
    let options = options(is_dev, workers);
    let program = cut(Cow::Owned(compile(source, is_dev)), &options);
    let cases = cases(&program);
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
    let place = match workers {
        Workers::Never => "here",
        Workers::Cut => "cut",
        _ => "apart",
    };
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
    lines.map(|line| ran(&line)).collect()
}

/// What a line of the script says.
fn ran(line: &Json) -> Ran {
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
}

/// What each case does with these workers, after it was compared with the same in the page.
fn compared(name: &str, source: &str, is_dev: bool, workers: Workers, last: usize) -> Vec<Ran> {
    let (here, count) = build(name, source, is_dev, Workers::Never);
    let (apart, _) = build(name, source, is_dev, workers);
    let all: Vec<usize> = (0..count - last).collect();
    assert!(count > 5 && !here.join("work.js").exists() && apart.join("work.js").exists());
    let right = run(&here, "right", &all);
    let ran = run(&apart, "right", &all);
    assert_eq!(ran.len(), all.len(), "{name}");
    for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
        let what = |ran: &Ran| (ran.printed.clone(), ran.end.clone());
        assert_eq!(
            what(ran),
            what(right),
            "{name}, case{i}, dev: {is_dev}, {workers:?}"
        );
        assert!(ran.count("works") > 0, "case{i} runs in the page: {ran:?}");
        assert_eq!(right.count("made"), 0);
        // It would run in the page, so nobody would see it otherwise.
        let has_failed = ran.count("failed") > 0;
        assert_eq!(has_failed, ran.end != "ends", "{name}, case{i}: {ran:?}");
    }
    ran
}

#[test]
fn works_do_the_same_in_workers() {
    for is_dev in [true, false] {
        let ran = compared("cases", CASES, is_dev, Workers::Long, 0);
        // Long lists come in pieces, and go to each worker once.
        assert!(ran[2].count("pieces") > 1 && ran[2].count("back") > 1);
        // In a finished page, a slow computer may find a loop worth cutting. `works_in_the_smallest_pieces` looks at lists there.
        if is_dev {
            assert_eq!((ran[3].count("made"), ran[3].count("works")), (1, 12));
            assert_eq!(ran[3].count("lists"), 1, "{:?}", ran[3]);
        }
        assert!(ran[6].count("made") > 1 && ran[6].count("most") <= 8);
    }
}

/// Works whose loops several workers do together where it is worth it. That depends on the computer, so nothing here asks how often: the decision is in
/// `runtime/tests/pieces.node.mjs`, with a clock of its own.
#[test]
fn works_in_pieces() {
    compared("pieces", PIECES, false, Workers::Long, 1);
    // Before a page is finished, functions are values, which can't go to a worker.
    compared("pieces", PIECES, true, Workers::Long, 1);
}

/// Every loop that can be cut is, however short it is.
#[test]
fn works_in_the_smallest_pieces() {
    for (name, source, last) in [
        ("cases", CASES, 1),
        ("threads", THREADS, 0),
        ("pieces", PIECES, 1),
    ] {
        let ran = compared(name, source, false, Workers::Cut, last);
        assert!(ran.iter().any(|ran| ran.count("cuts") > 0), "{name}");
        if name == "pieces" {
            assert!(ran.iter().all(|ran| ran.count("cuts") > 0), "{ran:?}");
            // Three works of 16 pieces read one list, which each of the four workers gets once at most.
            let lists = ran[9].count("lists");
            assert!((1..=4).contains(&lists), "{:?}", ran[9]);
        }
    }
}

#[test]
fn works_of_native_programs() {
    for is_dev in [true, false] {
        compared("threads", THREADS, is_dev, Workers::Long, 0);
    }
}

/// The kernels of works do the same on a card, for which the browser has one that computes with the processor. And they do it where the card is lost, or full.
#[test]
fn kernels_on_a_card() {
    if !common::has_browser() || common::is_other_engine() {
        return;
    }
    for (is_dev, workers) in [
        (false, Workers::Cut),
        (true, Workers::Cut),
        (false, Workers::Long),
    ] {
        let (here, count) = build("cards", CARDS, is_dev, Workers::Never);
        let (apart, _) = build("cards", CARDS, is_dev, workers);
        let page = |folder: &Path| std::fs::read_to_string(folder.join("app.js")).expect("a file");
        assert!(
            !page(&apart).contains("mo_main"),
            "the page never computes with a card"
        );
        let all: Vec<usize> = (0..count).collect();
        let right = run(&here, "right", &all);
        // Without a browser it is the same as before.
        let without = run(&apart, "right", &all);
        let what = |ran: &Ran| (ran.printed.clone(), ran.end.clone());
        for (i, (ran, right)) in without.iter().zip(&right).enumerate() {
            assert_eq!(what(ran), what(right), "case{i} without a card");
        }
        for how in ["right", "none", "lost", "full"] {
            let folder = apart.to_str().expect("a path that is text");
            let mut args = vec![folder, how];
            let numbers: Vec<String> = all.iter().map(ToString::to_string).collect();
            args.extend(numbers.iter().map(String::as_str));
            let mut found = common::app::browser("cards.mjs", &args).into_iter();
            let has_card = found.next().and_then(|has| has.as_bool()) == Some(true);
            for (i, (line, right)) in found.zip(&right).enumerate() {
                let ran = ran(&line);
                assert_eq!(
                    what(&ran),
                    what(right),
                    "case{i}, card: {how}, dev: {is_dev}, {workers:?}"
                );
                if workers == Workers::Long {
                    assert_eq!(
                        ran.count("submits"),
                        0,
                        "a page doesn't use one that is only software"
                    );
                } else if how == "right" && has_card {
                    assert!(ran.count("submits") > 0, "case{i} never used the card");
                }
            }
            println!("{how}: a card is there: {has_card}");
        }
    }
}

/// The type of a value that works can get and give, as source. `key` if it is to be one of a map or a set.
fn some_type(random: &mut impl FnMut(usize) -> usize, depth: u32, key: bool) -> String {
    const KEYS: &[&str] = &[
        "int", "string", "bool", "char", "int64", "uint8", "Color", "Side", "Key", "ByteSize",
    ];
    const OTHERS: &[&str] = &[
        "float", "float32", "Duration", "Instant", "Date", "Kind", "All", "Item", "uint64", "int?",
    ];
    if key {
        return KEYS[random(KEYS.len())].to_owned();
    }
    let kind = if depth == 0 { random(2) } else { 2 + random(7) };
    match kind {
        0 => KEYS[random(KEYS.len())].to_owned(),
        1 | 2 => OTHERS[random(OTHERS.len())].to_owned(),
        3 | 4 => format!("List<{}>", some_type(random, depth - 1, false)),
        5 => format!("Set<{}>", some_type(random, depth - 1, true)),
        6 => {
            let key = some_type(random, 0, true);
            format!("Map<{key}, {}>", some_type(random, depth - 1, false))
        }
        7 => format!("({})?", some_type(random, depth - 1, false)),
        _ => {
            let first = some_type(random, depth - 1, false);
            format!("({first}, {})", some_type(random, depth - 1, false))
        }
    }
}

/// Values of all types go into a worker and come back as they were: the page can't tell the work from one that runs in it.
#[test]
fn values_go_both_ways() {
    let mut state = 7_u64;
    let mut random = |below: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below
    };
    let types = common::module::from_env("TYPES", 90);
    let mut source = CASES[..CASES.find("async func case0").expect("the first case")].to_owned();
    for i in 0..types {
        let ty = some_type(&mut random, 3, false);
        let body = ["x", "(x, x)", "[x, x]"][i as usize % 3];
        let ret = [ty.clone(), format!("({ty}, {ty})"), format!("List<{ty}>")];
        source += &format!(
            "func give{i}(x: {ty}) -> {} = {body}\n",
            ret[i as usize % 3]
        );
    }
    for is_dev in [true, false] {
        let mut program = compile(&source, is_dev);
        let works: Vec<FuncId> = (program.funcs.iter_enumerated())
            .filter(|(_, func)| func.name.as_str().starts_with("give"))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(works.len() as u64, types);
        let mut calls = Vec::new();
        for (i, id) in works.into_iter().enumerate() {
            let param = program.funcs[id].locals.raw[0].ty;
            assert!(is_data(&program, param));
            // A work has its values as captures.
            let work = Func {
                captures: 1,
                params: 0,
                defaults: Vec::new(),
                ..program.funcs[id].clone()
            };
            let work = program.funcs.push(work);
            for n in 0..6 {
                let mut random = Random {
                    program: &program,
                    state: i as u64 * 1000 + n,
                    has_big: n % 2 == 1,
                };
                let value = random.value(param, 0);
                calls.push(waits_for(&mut program, work, value));
            }
        }
        let folders = [false, true].map(|workers| values(&program, &calls, is_dev, workers));
        let all: Vec<usize> = (0..calls.len()).collect();
        let [right, ran] = folders.map(|folder| run(&folder, "values", &all));
        for ((ran, right), call) in ran.iter().zip(&right).zip(&calls) {
            let ty = program.funcs[*call].ret;
            let what = program.types.get(ty);
            assert_eq!(
                (&ran.end, &ran.printed),
                (&right.end, &right.printed),
                "{what:?}"
            );
            assert_eq!(
                (ran.count("works"), ran.count("failed")),
                (1, 0),
                "{what:?}, {ran:?}"
            );
            assert!(!right.end.starts_with("NOT "), "{}", right.end);
            assert_eq!(right.count("made"), 0);
        }
        println!("{} values, such as {}", ran.len(), ran[ran.len() / 2].end);
    }
}

/// Adds a function that awaits a work with this value.
fn waits_for(program: &mut Program, work: FuncId, value: Expr) -> FuncId {
    let of = program.funcs[work].clone();
    let task: TyId = program.types.intern(Ty::Task(of.ret));
    let begun = Expr::new(ExprKind::Background(work, vec![value]), task, of.span);
    let body = Expr::new(ExprKind::Await(Box::new(begun)), of.ret, of.span);
    program.funcs.push(Func {
        name: Symbol::new("waits"),
        locals: IndexVec::default(),
        captures: 0,
        is_async: true,
        is_pure: false,
        body: FuncBody::Expr(body),
        ..of
    })
}

/// Writes a module that starts these functions, and says as text what they gave.
fn values(program: &Program, calls: &[FuncId], is_dev: bool, workers: bool) -> PathBuf {
    let options = Options {
        workers: if workers {
            Workers::Always
        } else {
            Workers::Never
        },
        ..options(is_dev, Workers::Never)
    };
    let facts = Facts::of(program, &options);
    let mut g = Gen::new(&facts, &options);
    let runs = calls.iter().map(|id| {
        let call = g.func_var(*id);
        let (start, top) = (g.of_runtime("start"), g.of_runtime("top"));
        let steps = E::call(call.into(), vec![top.clone()], Span::default());
        F::giving(vec![], E::call(start, vec![top, steps], Span::default())).into()
    });
    let runs = E::Array(runs.collect());
    let mut writer = Writer {
        program,
        vars: &mut g.script.vars,
        done: Vec::new(),
        items: Vec::new(),
    };
    let tells = calls.iter().map(|id| {
        let text = writer.of(program.funcs[*id].ret);
        let task = writer.vars.add(Symbol::new("task"));
        let value = E::from(task).member("_value");
        F::giving(vec![task], E::call(text, vec![value], Span::default())).into()
    });
    let tells = E::Array(tells.collect());
    let mut items = std::mem::take(&mut writer.items);
    let task = g.script.vars.add(Symbol::new("task"));
    let is_over = F::giving(vec![task], E::from(task).member("_over")).into();
    for (name, value) in [("runs", runs), ("tells", tells), ("isOver", is_over)] {
        let var = g.script.vars.add(Symbol::new(name));
        g.script.exports.push((var, Symbol::new(name)));
        items.push((var, value));
    }
    g.script
        .items
        .extend(items.into_iter().map(|(var, value)| Item {
            var,
            value,
            at: Span::default(),
            pure: true,
        }));
    let script = g.script().unwrap_or_else(|missing| panic!("{missing:?}"));
    let folder = common::folder(&format!("workers_values_{is_dev}_{workers}"));
    for file in files_of_script(&script, &options) {
        // The functions that write values are in the text of the module.
        let checks = if file.path == "app.js" {
            common::values::CHECKS
        } else {
            ""
        };
        std::fs::write(folder.join(file.path), format!("{checks}{}", file.text)).expect("a file");
    }
    std::fs::write(folder.join("package.json"), r#"{ "type": "module" }"#).expect("a file");
    folder
}

/// Without workers, everything runs in the page.
#[test]
fn works_where_no_worker_can_be() {
    for is_dev in [true, false] {
        let (folder, count) = build("without", CASES, is_dev, Workers::Long);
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
        let (folder, count) = build("cancelled", CASES, is_dev, Workers::Long);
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
    // Workers in the middle of a piece are ended too, and pieces that wait never begin.
    let (folder, count) = build("cancelled_pieces", PIECES, false, Workers::Long);
    let short: Vec<usize> = (0..count - 1).collect();
    let right = run(&folder, "right", &short);
    for after in [5, 40, 100, 250] {
        let ran = run_with(&folder, "cancelled", &short, [after, 30]);
        for (i, (ran, right)) in ran.iter().zip(&right).enumerate() {
            let is_same = right.printed.starts_with(&ran.printed);
            assert!(is_same, "case{i} after {after} ms: {ran:?}");
        }
    }
    // The work itself, and one piece for each worker.
    let ran = &run_with(&folder, "ended", &[count - 1], [5, 0])[0];
    assert_eq!(ran.printed, "begins");
    assert_eq!((ran.count("works"), ran.count("there")), (5, 0), "{ran:?}");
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
                assert_eq!(
                    seen.as_str(),
                    Some("right"),
                    "{way}, step {i}, dev: {is_dev}"
                );
            }
            assert_eq!(printed.to_string(), r#"["before the end"]"#, "{way}");
            let errors = errors.to_string();
            let is_right =
                errors.starts_with("[\"list.index: ") && errors.contains("20000 items\"]");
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
        level: if is_dev {
            OptLevel::Dev
        } else {
            OptLevel::Release
        },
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
