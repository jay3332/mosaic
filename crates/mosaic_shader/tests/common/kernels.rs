//! Whole kernels with arguments, and what the interpreter gives for them, for everything that can run the text for CUDA.

use std::rc::Rc;

use mosaic_base::Span;
use mosaic_interp::Value;
use mosaic_shader::{Kernel, MOST_CARD_ROUNDS, Stop};

use super::{Case, End, Judge, Rng, find, interpreter, limit, run, words};

/// What a kernel is given.
pub enum Given<'a> {
    /// The address of these words.
    Words(&'a [u32]),
    /// The address of room for so many words, all of which have the same value at first. They are the result.
    Room(usize, u32),
    /// These words themselves.
    Value(&'a [u32]),
}

/// Runs the kernel with this number for so many items, and gives the words that are in each [`Given::Room`] afterwards.
pub type Run<'a> = &'a dyn Fn(usize, usize, &[Given]) -> Vec<Vec<u32>>;

pub struct Kernels {
    /// All of them. Each is in a namespace of its own, and has a number after its name.
    pub text: String,
    pub kernels: Vec<Kernel>,
    jobs: Vec<Job>,
}

/// A kernel with arguments. There is an item for each run of the case.
struct Job {
    kernel: usize,
    case: Case,
    /// The words of the values that are the same for all.
    same: Vec<u32>,
    lists: Vec<Vec<u32>>,
}

/// What no kernel gives in these tests.
const NOTHING: u32 = 0xdead_beef;

fn is_stop(end: &End) -> bool {
    matches!(end, End::Stop(..))
}

impl Kernels {
    fn new(kernels: Vec<Kernel>, jobs: Vec<Job>) -> Self {
        let text = kernels.iter().enumerate().map(|(i, kernel)| {
            let text = kernel.cuda.replace("mo_main", &format!("mo_main{i}"));
            format!("namespace k{i} {{\n{text}}}\n")
        });
        Self {
            text: text.collect(),
            kernels,
            jobs,
        }
    }

    /// Runs all of them, and compares.
    pub fn check(&self, mut judge: Judge, run: Run) {
        for job in &self.jobs {
            let (kernel, case) = (&self.kernels[job.kernel], &job.case);
            let (found, least) = over(run, job, kernel.words());
            assert_eq!(
                least,
                case.expected.iter().position(is_stop),
                "{}",
                case.name
            );
            let before = judge.problems.len();
            for (item, found) in found.chunks(kernel.words()).enumerate() {
                let expected = &case.expected[item];
                if is_stop(expected) {
                    let stop = kernel.stop(found[0]);
<<<<<<< HEAD
                    let found = stop.as_ref().map(|stop| (stop.reason.name(), stop.span));
                    let expected = if *code == Stop::TooLong.name() && *span == Span::default() {
                        // The interpreter goes on, so only the kernel knows the loop.
                        found.filter(|(name, span)| name == code && *span != Span::default())
                    } else {
                        Some((*code, *span))
                    };
                    assert!(
                        found.is_some() && found == expected,
                        "{}, item {item}: {found:?} and not {code} at {span:?}",
                        case.name
                    );
=======
                    let is_right = expected.stops_like(stop.as_ref());
                    let name = &case.name;
                    assert!(is_right, "{name}, item {item}: {stop:?}, not {expected:?}");
>>>>>>> origin/local/nvidia-rounds
                    judge.stops += 1;
                } else {
                    judge.compare_words(case, &[item], &kernel.result, found);
                }
                if judge.problems.len() > before {
                    break;
                }
            }
        }
        judge.finish();
    }
}

/// Runs a kernel for all items as `mosaic_compute` does, in two pieces. Gives the words of the results, and the first item that stopped.
fn over(run: Run, job: &Job, words: usize) -> (Vec<u32>, Option<usize>) {
    let count = job.case.expected.len();
    let (mut all, mut least) = (Vec::new(), u32::MAX);
    for (first, end) in [(0, count / 3), (count / 3, count)] {
        if first == end {
            continue;
        }
        let mut numbers = vec![first as u32, (end - first) as u32, 0, 0];
        numbers.extend(&job.same);
        numbers.resize(numbers.len().next_multiple_of(4), 0);
        let mut given = vec![
            Given::Value(&numbers),
            Given::Room(1, u32::MAX),
            Given::Room(end * words, NOTHING),
        ];
        given.extend(job.lists.iter().map(|list| Given::Words(list)));
        let results = run(job.kernel, end - first, &given);
        let (before, own) = results[1].split_at(first * words);
        assert!(
            before.iter().all(|word| *word == NOTHING),
            "{}",
            job.case.name
        );
        all.extend(own);
        least = least.min(results[0][0]);
    }
    (all, (least != u32::MAX).then_some(least as usize))
}

/// Every function of `cases.mos`: with a value of the first parameter for each item, and with as many lists as there is room for.
pub fn every() -> Kernels {
    let (program, cases) = super::cases();
    let (mut kernels, mut jobs) = (Vec::new(), Vec::new());
    for case in cases.iter().filter(|case| !case.kinds.is_empty()) {
        let count = program.funcs[case.func].params as usize;
        let made = |lists: usize| {
            let each: Vec<_> = (0..count).map(|i| i < lists).collect();
            let kernel = Kernel::new(&program, case.func, &each).ok()?;
            Some((kernel, lists))
        };
        let most = (1..=count).rev().find_map(made);
        let least = made(1).filter(|_| most.as_ref().is_some_and(|(_, lists)| *lists > 1));
        for (mut kernel, lists) in most.into_iter().chain(least) {
            limit(&mut kernel, case.most);
            let widths: Vec<_> = kernel.params[..lists].iter().map(|p| p.words()).collect();
            let split = widths.iter().sum();
            let same = &case.inputs[0][split..];
            // The runs with these values for all, first those that go to their end, and then with the others in the middle.
            let runs = (0..case.inputs.len()).filter(|run| &case.inputs[*run][split..] == same);
            let (stops, ends): (Vec<_>, Vec<_>) =
                runs.partition(|run| is_stop(&case.expected[*run]));
            let (before, after) = ends.split_at(ends.len() / 2);
            let mixed = [before, &stops, after].concat();
            for rows in [ends.clone(), mixed]
                .into_iter()
                .take(1 + usize::from(!stops.is_empty()))
            {
                let inputs: Vec<_> = rows.iter().map(|run| case.inputs[*run].clone()).collect();
                let mut from = 0;
                let columns = widths.iter().map(|width| {
                    let part = from..from + width;
                    from += width;
                    inputs
                        .iter()
                        .flat_map(|input| &input[part.clone()])
                        .copied()
                        .collect()
                });
                jobs.push(Job {
                    kernel: kernels.len(),
                    lists: columns.collect(),
                    same: same.to_vec(),
                    case: Case {
                        name: case.name.clone(),
                        kinds: case.kinds.clone(),
                        expected: rows.iter().map(|run| case.expected[*run].clone()).collect(),
                        inputs,
                        ..*case
                    },
                });
            }
            kernels.push(kernel);
        }
    }
    assert!(kernels.len() > cases.len(), "{}", kernels.len());
    Kernels::new(kernels, jobs)
}

/// An argument of a kernel: a value for each item, one for all of them, or a list for all.
enum Arg {
    Each(Vec<Value>),
    Same(Value),
    Whole(Vec<Value>),
}

/// The kernels of `whole.mos`, with lists that every item can read anywhere.
pub fn whole() -> Kernels {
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
        let kinds = some(count, 256, 0).into_iter().enumerate();
        let cells = kinds.map(|(i, kind)| {
            let height = Value::Float(f64::from(i as f32 / 7.0));
            Value::structure([height, kind, Value::Bool(i % 3 == 0)])
        });
        let (cells, last) = (cells.collect(), count as i64 - 1);
        let mut with_field = |name, at: Vec<Value>| {
            tests.push((name, vec![Arg::Each(at), Arg::Whole(field.clone())]));
        };
        with_field("blurred", ints((0..=last).rev().collect()));
        with_field("strict", ints((1..last.max(1)).collect()));
        // With one of the edges, where it stops.
        with_field("strict", ints((1..=last).chain([0, 5000]).collect()));
        with_field("nearest", numbers);
        let three = Arg::Same(Value::Int(3));
        tests.push((
            "chosen",
            vec![Arg::Whole(cells), Arg::Each(at), three, Arg::Whole(order)],
        ));
    }
    tests.push((
        "nearest",
        vec![Arg::Each(ints(vec![4, 5])), Arg::Whole(Vec::new())],
    ));
    let kernels = made(include_str!("../whole.mos"), tests);
    let mut ends = kernels.jobs.iter().flat_map(|job| &job.case.expected);
    assert!(ends.any(is_stop));
    kernels
}

/// The functions that `mosaic_compute` makes long lists of in its tests: `tests/common/lists.rs` there.
const LISTS: &str = "
export func step(x: int, by: int) -> int {
  var y = x
  for i in 0..<20 { y = y.wrapping_mul(by).wrapping_add(i) }
  return y
}

export func checked(x: int, most: int) -> int {
  if x == most { panic(\"too much\") }
  return x + 1
}

export func rounds(count: int, end: int) -> int {
  var sum = 0
  for i in 0..<count { sum = sum.wrapping_add(i % 7) }
  return sum
}

export func pair(a: int, b: Color) -> (int, Color, bool, int, int) = (a, b, a > 5, a.wrapping_mul(a), b.red)
";

/// These, also with as many rounds as a card does for one item, and with one more.
pub fn lists() -> Kernels {
    let mut rng = Rng::new(8);
    let mut numbers =
        |count: usize| -> Vec<i64> { (0..count).map(|_| i64::from(rng.next() as i32)).collect() };
    let each = |values: Vec<i64>| Arg::Each(values.into_iter().map(Value::Int).collect());
    let same = |value| Arg::Same(Value::Int(value));
    let mut tests = Vec::new();
    for count in [1, 63, 64, 65, 2049] {
        tests.push(("step", vec![each(numbers(count)), same(3)]));
    }
    // Several items stop, and the first one of them counts.
    for first in [0, 1, 63, 64, 299] {
        let is_most = |i| i >= first && (i - first) % 3 == 0;
        let values = (0..300).map(|i| if is_most(i) { 9 } else { 1 });
        tests.push(("checked", vec![each(values.collect()), same(9)]));
    }
    let colors = numbers(500).into_iter();
    let colors = colors.map(|word| Value::Color(word as u32)).collect();
    tests.push(("pair", vec![each(numbers(500)), Arg::Each(colors)]));
    let most = i64::from(MOST_CARD_ROUNDS);
    tests.push(("rounds", vec![each(vec![0, 65_537, most]), same(0)]));
    tests.push(("rounds", vec![each(vec![1, most + 1, 5]), same(0)]));
    let mut kernels = made(LISTS, tests);
    // The interpreter goes on. A card stops at the loop.
    let last = kernels.jobs.last_mut().expect("the one that is too long");
    let is_loop = |place: &Span| {
        let from = LISTS.get(place.start as usize..);
        from.is_some_and(|text| text.starts_with("for i in 0..<count"))
    };
    let places: Vec<_> = kernels.kernels[last.kernel].sites().collect();
    let place = places.iter().map(|(place, _)| place).find(|p| is_loop(p));
    last.case.expected[1] = End::Stop(Stop::TooLong.name(), *place.expect("one of a loop"));
    kernels
}

/// Kernels of functions in this source with these arguments, and what the interpreter gives.
fn made(source: &str, tests: Vec<(&str, Vec<Arg>)>) -> Kernels {
    let program = Rc::new(super::compile(source));
    let mut runtime = interpreter(&program);
    let all_words = |values: &[Value]| {
        let mut all = Vec::new();
        values.iter().for_each(|value| words(value, &mut all));
        all
    };
    let (mut kernels, mut jobs) = (Vec::new(), Vec::new());
    for (name, args) in tests {
        let func = find(&program, name);
        let each: Vec<_> = args.iter().map(|arg| matches!(arg, Arg::Each(_))).collect();
        let kernel = Kernel::new(&program, func, &each);
        let (mut same, mut lists, mut count) = (Vec::new(), Vec::new(), 0);
        for arg in &args {
            match arg {
                Arg::Each(values) => {
                    count = values.len();
                    lists.push(all_words(values));
                }
                Arg::Same(value) => words(value, &mut same),
                Arg::Whole(values) => {
                    same.push(values.len() as u32);
                    lists.push(all_words(values));
                }
            }
        }
        let expected = (0..count).map(|item| {
            let args = args.iter().map(|arg| match arg {
                Arg::Each(values) => values[item].clone(),
                Arg::Same(value) => value.clone(),
                Arg::Whole(values) => Value::list(values.clone()),
            });
            run(&mut runtime, func, &mut args.collect::<Vec<_>>())
        });
        jobs.push(Job {
            kernel: kernels.len(),
            case: Case {
                name: name.into(),
                func,
                alike: super::Alike::Exactly,
                exact_with_cuda: true,
                kinds: Vec::new(),
                expected: expected.collect(),
                inputs: (0..count).map(|item| vec![item as u32]).collect(),
                most: MOST_CARD_ROUNDS,
            },
            same,
            lists,
        });
        kernels.push(kernel.unwrap_or_else(|problems| panic!("{name}: {problems:#?}")));
    }
    Kernels::new(kernels, jobs)
}
