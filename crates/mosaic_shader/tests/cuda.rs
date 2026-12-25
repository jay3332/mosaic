//! Compiles functions and kernels for CUDA, runs them on a card of NVIDIA, and compares them with the interpreter.
//!
//! It needs a card, and NVRTC or `nvcc`, and says so if one of them isn't there. Every piece of work is short, because others use the card, too.
//! `MOSAIC_CUDA_OPTIONS` has more options for the compilers.
#![cfg(target_os = "linux")]

mod common;

use std::fmt::Write as _;
use std::rc::Rc;

use common::cuda::{Card, Compiler, Given, Program as Loaded};
use common::random::{random_cases, seeds};
use common::{Case, End, Judge, Rng};
use mosaic_interp::Value;
use mosaic_ir::Program;
use mosaic_shader::{CUDA_OPTIONS, Kernel, Language, translate};

/// A program may have things that it doesn't use, and compare a number without a sign with 0. Compilers say so, and nothing else.
const QUIET: &[&str] = &["-diag-suppress=177,186,550"];

/// Compiles a text, and has the driver make programs for the card of it. `nvcc` makes PTX for this card, and NVRTC what it makes if nobody says
/// for which one, which is for much older ones.
fn load<'a>(card: &'a Card, compiler: &Compiler, text: &str) -> Loaded<'a> {
    let more = std::env::var("MOSAIC_CUDA_OPTIONS").unwrap_or_default();
    let mut more: Vec<_> = more.split_whitespace().collect();
    let own = format!("-arch={}", card.architecture);
    if compiler.name.starts_with("nvcc") {
        more.push(&own);
    }
    let written = |name: &str, text: &str| {
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/{name}"), text).expect("a folder");
        }
    };
    written("cuda.cu", text);
    let begin = std::time::Instant::now();
    let (ptx, log) = compiler.compile(text, &[CUDA_OPTIONS, QUIET, &more].concat());
    let compiled = begin.elapsed();
    written("cuda.ptx", &ptx);
    assert_eq!(log.trim(), "", "{}", compiler.name);
    let loaded = card
        .load(&ptx)
        .unwrap_or_else(|problem| panic!("{problem}"));
    println!(
        "{}: {} bytes of PTX in {compiled:.1?}, loaded in {:.1?}",
        compiler.name,
        ptx.len(),
        begin.elapsed() - compiled
    );
    loaded
}

/// Runs all cases, and compares them.
fn compare(card: &Card, compiler: &Compiler, program: &Program, cases: &[Case]) {
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    let module = translate(program, &funcs, Language::Cuda).expect("every one could be");
    let mut text = module.text.clone();
    let results = |i: usize| 1 + common::size(&module.functions[i].result);
    for (i, case) in cases.iter().enumerate() {
        let (columns, results) = (case.inputs[0].len(), results(i));
        let body = common::call(
            &module,
            i,
            &|k| format!("input[row * {columns}u + {k}u]"),
            &|k, word| format!("output[row * {results}u + {k}u] = {word};\n"),
        );
        writeln!(
            text,
            "extern \"C\" __global__ void main{i}(const uint* input, uint* output) {{\nuint row = blockIdx.x * blockDim.x + threadIdx.x;\nif (row >= {}u) {{ return; }}\nmo_Run run;\n{}}}",
            case.inputs.len(),
            Language::Cuda.spell(&body)
        )
        .unwrap();
    }
    let loaded = load(card, compiler, &text);
    let mut judge = Judge::new("CUDA", true);
    for (i, case) in cases.iter().enumerate() {
        let (rows, input) = (case.inputs.len(), case.inputs.concat());
        let given = [
            Given::Words(&input),
            Given::Room(rows * results(i), 0xdead_beef),
        ];
        let words = loaded.run(&format!("main{i}"), rows, 32, &given);
        let words = words.unwrap_or_else(|problem| panic!("{}: {problem}", case.name));
        judge.compare(case, &module, i, &words[0]);
    }
    judge.finish();
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases();
    for compiler in compilers {
        compare(&card, &compiler, &program, &cases);
    }
}

#[test]
fn random_functions_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, true);
        for compiler in &compilers {
            compare(&card, compiler, &program, &cases);
        }
    }
}

/// Many kernels in one text, each with a number after its name.
fn together(kernels: &[Kernel]) -> String {
    let each = kernels.iter().enumerate();
    each.map(|(i, kernel)| {
        let text = kernel.cuda.replace("mo_main", &format!("mo_main{i}"));
        format!("namespace k{i} {{\n{text}}}\n")
    })
    .collect()
}

/// Runs a kernel for `count` items as `mosaic_compute` does, in two pieces. Gives the words of the results, and the first item that stopped.
fn over(
    loaded: &Loaded,
    (kernel, i): (&Kernel, usize),
    count: usize,
    same: &[u32],
    lists: &[Vec<u32>],
) -> (Vec<u32>, Option<usize>) {
    let (mut all, mut least) = (Vec::new(), u32::MAX);
    let cut = count / 3;
    for (first, count) in [(0, cut), (cut, count - cut)] {
        if count == 0 {
            continue;
        }
        let mut numbers = vec![first as u32, count as u32, 0, 0];
        numbers.extend(same);
        numbers.resize(numbers.len().next_multiple_of(4), 0);
        let mut given = vec![
            Given::Value(&numbers),
            Given::Room(1, u32::MAX),
            Given::Room((first + count) * kernel.words(), 0xdead_beef),
        ];
        given.extend(lists.iter().map(|list| Given::Words(list)));
        let mut results = loaded
            .run(&format!("mo_main{i}"), count, 64, &given)
            .unwrap_or_else(|problem| panic!("{problem}"));
        let mut words = results.pop().expect("the results");
        let least_here = results.pop().expect("the first that stopped")[0];
        let own = words.split_off(first * kernel.words());
        assert!(
            words.iter().all(|word| *word == 0xdead_beef),
            "items before the first"
        );
        all.extend(own);
        least = least.min(least_here);
    }
    (all, (least != u32::MAX).then_some(least as usize))
}

/// Every function as a kernel, with a value of the first parameter for every item, and with as many lists as there is room for.
#[test]
fn kernels_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let (program, cases) = common::cases();
    let mut kernels = Vec::new();
    let mut of = Vec::new();
    for case in cases.iter().filter(|case| !case.kinds.is_empty()) {
        let count = program.funcs[case.func].params as usize;
        let made = |lists: usize| {
            let each: Vec<_> = (0..count).map(|i| i < lists).collect();
            Kernel::new(&program, case.func, &each)
                .ok()
                .map(|kernel| (kernel, lists))
        };
        let most = (1..=count).rev().find_map(made);
        let least = made(1).filter(|_| most.as_ref().is_some_and(|(_, lists)| *lists > 1));
        for (kernel, lists) in most.into_iter().chain(least) {
            kernels.push(kernel);
            of.push((case, lists));
        }
    }
    assert!(kernels.len() > cases.len(), "{}", kernels.len());
    for compiler in compilers {
        let loaded = load(&card, &compiler, &together(&kernels));
        let mut judge = Judge::new("CUDA", true);
        for (i, (kernel, (case, lists))) in kernels.iter().zip(&of).enumerate() {
            let widths: Vec<_> = kernel.params.iter().map(|p| p.words()).collect();
            let split: usize = widths[..*lists].iter().sum();
            let same = &case.inputs[0][split..];
            // The runs with these values for all, first those that go to their end, and then with the others.
            let runs = (0..case.inputs.len()).filter(|run| &case.inputs[*run][split..] == same);
            let is_stop = |run: &usize| matches!(case.expected[*run], End::Stop(..));
            let (stops, mut rows): (Vec<_>, Vec<_>) = runs.partition(is_stop);
            for with_stops in [false, true] {
                if with_stops {
                    if stops.is_empty() {
                        continue;
                    }
                    let at = rows.len() / 2;
                    rows.splice(at..at, stops.iter().copied());
                }
                let mut from = 0;
                let columns: Vec<Vec<u32>> = widths[..*lists]
                    .iter()
                    .map(|width| {
                        let part = from..from + width;
                        from += width;
                        let words = rows.iter().flat_map(|run| &case.inputs[*run][part.clone()]);
                        words.copied().collect()
                    })
                    .collect();
                let (words, least) = over(&loaded, (kernel, i), rows.len(), same, &columns);
                let first = rows.iter().position(is_stop);
                assert_eq!(least, first, "{}", case.name);
                match first.map(|first| (first, &case.expected[rows[first]])) {
                    None => judge.compare_words(case, &rows, &kernel.result, &words),
                    Some((first, End::Stop(code, span))) => {
                        let stop = kernel.stop(words[first * kernel.words()]);
                        let stop = stop.expect("it says why");
                        assert_eq!(
                            (stop.reason.name(), stop.span),
                            (*code, *span),
                            "{}",
                            case.name
                        );
                        judge.stops += 1;
                    }
                    Some(_) => unreachable!("only stops are looked for"),
                }
            }
        }
        judge.finish();
    }
}

/// An argument of a kernel: a value for each item, one for all of them, or a list for all.
enum Arg {
    Each(Vec<Value>),
    Same(Value),
    Whole(Vec<Value>),
}

/// Lists that every item can read anywhere.
#[test]
fn kernels_with_whole_lists_do_the_same() {
    let (Some(card), compilers) = (Card::new(), Compiler::all()) else {
        return;
    };
    let program = Rc::new(common::compile(include_str!("whole.mos")));
    let mut runtime = common::interpreter(&program);
    let mut rng = Rng::new(7);
    let ints = |values: Vec<i64>| values.into_iter().map(Value::Int).collect::<Vec<_>>();
    let mut tests = Vec::new();
    for count in [1, 2, 63, 1000] {
        let mut some = |many: usize, most: usize, less: i64| {
            ints((0..many).map(|_| rng.below(most) as i64 - less).collect())
        };
        let field = some(count, 1000, 500);
        let order = some(300, count, 0);
        let at = some(700, 300, 0);
        let numbers = some(200, 1000, 500);
        let heights = some(count, 2000, 0).into_iter().zip(some(count, 256, 0));
        let cells = heights.enumerate().map(|(i, (height, kind))| {
            let Value::Int(height) = height else {
                unreachable!("it was made as one");
            };
            let height = Value::Float(f64::from(height as f32 / 7.0));
            Value::structure([height, kind, Value::Bool(i % 3 == 0)])
        });
        let last = count as i64 - 1;
        let whole = || Arg::Whole(field.clone());
        tests.push((
            "blurred",
            vec![Arg::Each(ints((0..=last).rev().collect())), whole()],
        ));
        tests.push((
            "strict",
            vec![Arg::Each(ints((1..last.max(1)).collect())), whole()],
        ));
        // With one of the edges, where it stops.
        tests.push((
            "strict",
            vec![
                Arg::Each(ints((1..=last).chain([0, 5000]).collect())),
                whole(),
            ],
        ));
        tests.push(("nearest", vec![Arg::Each(numbers), whole()]));
        tests.push((
            "chosen",
            vec![
                Arg::Whole(cells.collect()),
                Arg::Each(at),
                Arg::Same(Value::Int(3)),
                Arg::Whole(order),
            ],
        ));
    }
    tests.push((
        "nearest",
        vec![Arg::Each(ints(vec![4, 5])), Arg::Whole(Vec::new())],
    ));
    let words = |values: &[Value]| {
        let mut all = Vec::new();
        values
            .iter()
            .for_each(|value| common::words(value, &mut all));
        all
    };
    let kernels: Vec<_> = tests
        .iter()
        .map(|(name, args)| {
            let each: Vec<_> = args.iter().map(|arg| matches!(arg, Arg::Each(_))).collect();
            Kernel::new(&program, common::find(&program, name), &each)
                .unwrap_or_else(|problems| panic!("{name}: {problems:#?}"))
        })
        .collect();
    let mut stops = 0;
    for compiler in compilers {
        let loaded = load(&card, &compiler, &together(&kernels));
        for (i, ((name, args), kernel)) in tests.iter().zip(&kernels).enumerate() {
            let (mut same, mut lists, mut count) = (Vec::new(), Vec::new(), 0);
            for arg in args {
                match arg {
                    Arg::Each(values) => {
                        count = values.len();
                        lists.push(words(values));
                    }
                    Arg::Same(value) => common::words(value, &mut same),
                    Arg::Whole(values) => {
                        same.push(values.len() as u32);
                        lists.push(words(values));
                    }
                }
            }
            let (found, least) = over(&loaded, (kernel, i), count, &same, &lists);
            for item in 0..count {
                let mut args: Vec<_> = args
                    .iter()
                    .map(|arg| match arg {
                        Arg::Each(values) => values[item].clone(),
                        Arg::Same(value) => value.clone(),
                        Arg::Whole(values) => Value::list(values.clone()),
                    })
                    .collect();
                let expected = common::run(&mut runtime, common::find(&program, name), &mut args);
                let found = &found[item * kernel.words()..][..kernel.words()];
                match expected {
                    End::Words(expected) => assert_eq!(found, expected, "{name}, item {item}"),
                    End::Stop(code, span) => {
                        let stop = kernel.stop(found[0]).expect("it says why");
                        assert_eq!(
                            (stop.reason.name(), stop.span),
                            (code, span),
                            "{name}, item {item}"
                        );
                        assert!(
                            least.is_some_and(|least| least <= item),
                            "{name}, item {item}"
                        );
                        stops += 1;
                    }
                }
            }
        }
        assert!(stops > 0);
    }
}
