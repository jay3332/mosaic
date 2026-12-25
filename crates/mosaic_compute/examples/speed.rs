//! From how many items on kernels are faster on a graphics card, and whether [`Compute`] finds that out: `cargo run --release -p mosaic_compute --example speed`.
//!
//! Four kernels run for lists of one item to ten millions, in turns on the processor, on the card, and where [`Compute`] wants. The lists are new each time,
//! so that a card has to get them, and the result is read. Then the same for a list that is only on the card, and a result that stays where it is made.
//! Times are in milliseconds, with the middle and the spread of ten runs.
//!
//! `MOSAIC_RENDERER=vulkan` measures Vulkan instead of OpenGL.
//!
//! - `speed 17` rests so many milliseconds before each run, as a program does that computes once for each picture of a screen. A card, the way to it and
//!   threads take longer when they had nothing to do.
//! - `speed start` is about the first time that a card runs a kernel: when the driver has to compile it, and when it has kept what it compiled.
//! - `speed poll` shows how much work a card gets at once, and how long all of it takes, when a program asks as often as it can, and when it asks once for
//!   each picture of a screen. The same again with a driver that seems to have no clock.

use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mosaic_compute::{Arg, Column, Compute, Data, Kernel, Place};
use mosaic_gpu::Gpu;

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../../mosaic_gpu/examples/measure/mod.rs"]
mod measure;

use common::{orders::shader_of, shader};
use measure::{Samples, Timer, Watch, since};

const SOURCE: &str = "
export func same(x: int) -> int = x

export func add(x: int) -> int = x + 1

export func hash(x: int) -> int {
  var h = x
  for i in 0..<8 {
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b3c6d)
    h = (h ^ (h >> 12)).wrapping_mul(0x297a2d39)
  }
  return h ^ (h >> 15)
}

export kernel blur(at: int, field: List<int>) -> int {
  reference {
    let last = field.count - 1
    var sum = 0
    for k in -4..4 { sum = sum + field[max(0, min(at + k, last))] }
    return sum / 9
  }
}

export func rounds(x: int) -> int {
  var y = x
  for i in 0..<1000 { y = y.wrapping_mul(1664525).wrapping_add(i) }
  return y
}

export func many_rounds(x: int) -> int {
  var y = x
  for i in 0..<10000 { y = y.wrapping_mul(1664525).wrapping_add(i) }
  return y
}
";

/// The same as in the language, where `+` stops if there is no room for the result.
const TOO_BIG: u32 = 1;

fn add(x: i32) -> Option<i32> {
    x.checked_add(1)
}

fn hash(x: i32) -> Option<i32> {
    let h = (0..8).fold(x, |h, _| {
        let h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
        (h ^ h >> 12).wrapping_mul(0x297a_2d39)
    });
    Some(h ^ h >> 15)
}

fn blur(at: i32, field: &[u32]) -> Option<i32> {
    let last = field.len() as i32 - 1;
    let mut sum = 0i32;
    for k in -4..=4 {
        let place = at.checked_add(k)?.min(last).max(0);
        sum = sum.checked_add(field[place as usize] as i32)?;
    }
    Some(sum / 9)
}

fn rounds(count: i32) -> impl Fn(i32) -> Option<i32> {
    move |x| Some((0..count).fold(x, |y, i| y.wrapping_mul(1_664_525).wrapping_add(i)))
}

struct Work {
    name: &'static str,
    kernel: Rc<Kernel>,
    /// Whether every item reads the list where it likes. Then the items are the places.
    is_whole: bool,
}

/// A kernel for which every item is one number.
fn single(
    work: impl Fn(i32) -> Option<i32> + Send + Sync + 'static,
) -> Box<mosaic_compute::Reference> {
    Box::new(move |items, columns, out| {
        let &[Column::Each(x)] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            *out = work(x[i] as i32).ok_or((i, TOO_BIG))? as u32;
        }
        Ok(())
    })
}

fn all() -> Vec<Work> {
    let program = shader::compile(SOURCE);
    let work = |name, is_whole: bool, reference: Box<mosaic_compute::Reference>| {
        let each: &[bool] = if is_whole { &[true, false] } else { &[true] };
        let made = mosaic_shader::Kernel::new(&program, shader::find(&program, name), each);
        let made = made.unwrap_or_else(|problems| panic!("{problems:#?}"));
        Work {
            name,
            kernel: Kernel::new(shader_of(&made), reference),
            is_whole,
        }
    };
    let blurred: Box<mosaic_compute::Reference> = Box::new(|items, columns, out| {
        let &[Column::Each(places), Column::Same(field)] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            *out = blur(places[i] as i32, field).ok_or((i, TOO_BIG))? as u32;
        }
        Ok(())
    });
    vec![
        work("add", false, single(add)),
        work("blur", true, blurred),
        work("hash", false, single(hash)),
        work("rounds", false, single(rounds(1000))),
        work("many_rounds", false, single(rounds(10_000))),
        work("same", false, single(Some)),
    ]
}

/// The arguments, from something that makes lists of these numbers.
fn arguments(work: &Work, mut list: impl FnMut() -> Data) -> Vec<Arg> {
    let mut args = vec![Arg::Each(list())];
    if work.is_whole {
        args.push(Arg::Whole(list()));
    }
    args
}

/// Lists that no card knows yet.
fn lists(compute: &Compute, work: &Work, words: &Rc<[u32]>) -> Vec<Arg> {
    arguments(work, || compute.list(1, words.clone()))
}

fn run(compute: &mut Compute, work: &Work, args: Vec<Arg>) -> Data {
    let job = compute.over(&work.kernel, args).expect("equal counts");
    compute.wait(job).expect("no item stops")
}

/// What one run took, in milliseconds, with the way of the data to the card and back if it went there.
struct Run {
    all: f64,
    reading: f64,
    was_on_card: bool,
    result: Rc<[u32]>,
}

/// Runs a kernel for a list that nobody has seen.
fn run_new(compute: &mut Compute, work: &Work, words: &Rc<[u32]>) -> Run {
    let args = lists(compute, work, words);
    // Whatever the run before has left is thrown away now.
    if let Some(Arg::Each(list)) = args.first() {
        compute.read(list).expect("a list");
    }
    let start = Instant::now();
    let data = run(compute, work, args);
    let done = since(start);
    let was_on_card = data.is_on_card();
    let result = compute.read(&data).expect("a list");
    let all = since(start);
    Run {
        all,
        reading: all - done,
        was_on_card,
        result,
    }
}

/// Connects with the graphics card of this computer, with Vulkan instead of OpenGL if `MOSAIC_RENDERER` says so.
fn connect() -> Result<impl Fn() -> Compute, String> {
    let vulkan = std::env::var_os("MOSAIC_RENDERER").is_some_and(|name| name == "vulkan");
    let gpu = if cfg!(target_vendor = "apple") || vulkan {
        None
    } else {
        Some(Gpu::offscreen()?)
    };
    Ok(connect_with(gpu, true))
}

/// Whoever computes doesn't find out that a driver has a clock, if `has_clock` isn't set.
fn connect_with(gpu: Option<Gpu>, has_clock: bool) -> impl Fn() -> Compute {
    move || match &gpu {
        #[cfg(not(target_vendor = "apple"))]
        Some(gpu) => {
            let (gpu, same) = (gpu.clone(), gpu.clone());
            let find = move |name: &std::ffi::CStr| match name.to_bytes() {
                b"glQueryCounter" | b"glQueryCounterEXT" if !has_clock => std::ptr::null(),
                _ => same.find(name),
            };
            // SAFETY: both come from the same context, which stays as long as somebody has it.
            unsafe { Compute::with_opengl(move || gpu.make_current(), find) }
        }
        _ => {
            let _ = has_clock;
            Compute::new()
        }
    }
}

/// Sends everything to the card that OpenGL was told so far.
fn flush(gpu: &Gpu) {
    #[cfg(target_vendor = "apple")]
    let _ = gpu;
    #[cfg(not(target_vendor = "apple"))]
    {
        type Flush = unsafe extern "system" fn();
        let flush = gpu.find(c"glFlush");
        if gpu.make_current() && !flush.is_null() {
            // SAFETY: the function has this type by this name, and its context is current.
            unsafe { std::mem::transmute::<*const std::ffi::c_void, Flush>(flush)() }
        }
    }
}

/// Waits for the card, which another thread may open, and says how it is called.
fn open(compute: &mut Compute) -> Result<String, String> {
    common::block_on(common::look(compute));
    let name = compute.card_name();
    name.ok_or_else(|| compute.reports().join(", "))
}

/// What one kernel took for so many items.
#[derive(Default)]
struct Row {
    items: usize,
    processor: Samples,
    /// With the way of the data in both directions, and how much of that was reading.
    card: Samples,
    reading: Samples,
    /// Where `Compute` wants, and how often that was the card.
    chosen: Samples,
    on_card: usize,
    /// The list is only on the card, and the result stays where it is made: on the processor, which has to get the list first, on the card, and where
    /// `Compute` wants.
    fetched: Samples,
    stays: Samples,
    stays_chosen: Samples,
    stays_on_card: usize,
}

/// What runs the kernels.
struct Bench {
    /// Where this example wants, and where it wants itself.
    forced: Compute,
    free: Compute,
    rest: Duration,
    /// A kernel that brings a list to the card.
    same: Work,
}

impl Bench {
    /// A list that is only on the card.
    fn there(&mut self, is_free: bool, words: &Rc<[u32]>) -> Data {
        let compute = if is_free {
            &mut self.free
        } else {
            &mut self.forced
        };
        compute.only(Some(Place::Card));
        let args = lists(compute, &self.same, words);
        let data = run(compute, &self.same, args);
        assert!(data.is_on_card(), "{:?}", compute.reports());
        // Reading anything throws away what isn't needed any more.
        let none = compute.list(1, [0]);
        compute.read(&none).expect("a list");
        data
    }

    /// Everything once. Nothing of a run is there any more when the next one begins, and another one begins each time: long lists that find memory
    /// which was just given back are several times faster than those that need new one from the system.
    fn measure(&mut self, work: &Work, row: &mut Row, words: &[u32], round: usize) {
        let words: Rc<[u32]> = words.into();
        // In the first rounds costs are found out and results compared.
        let counts = round > 1;
        let mut results = Vec::new();
        for turn in 0..6 {
            let kind = (round + turn) % 6;
            if kind > 2 {
                let is_free = kind == 4;
                let args = arguments(work, || self.there(is_free, &words));
                std::thread::sleep(self.rest);
                let compute = if is_free {
                    &mut self.free
                } else {
                    &mut self.forced
                };
                compute.only(match kind {
                    3 => Some(Place::Card),
                    4 => None,
                    _ => Some(Place::Processor),
                });
                let start = Instant::now();
                let data = run(compute, work, args);
                let time = since(start);
                if !counts {
                    results.push(compute.read(&data).expect("a list"));
                } else if is_free {
                    row.stays_chosen.add(time);
                    row.stays_on_card += usize::from(data.is_on_card());
                } else if kind == 3 {
                    row.stays.add(time);
                } else {
                    row.fetched.add(time);
                }
                continue;
            }
            std::thread::sleep(self.rest);
            let compute = if kind == 2 {
                &mut self.free
            } else {
                &mut self.forced
            };
            compute.only([Some(Place::Processor), Some(Place::Card), None][kind]);
            let run = run_new(compute, work, &words);
            assert!(
                run.was_on_card || kind != 1,
                "{}: {:?}",
                work.name,
                compute.reports()
            );
            if !counts {
                results.push(run.result);
                continue;
            }
            match kind {
                0 => row.processor.add(run.all),
                1 => {
                    row.card.add(run.all);
                    row.reading.add(run.reading);
                }
                _ => {
                    row.chosen.add(run.all);
                    row.on_card += usize::from(run.was_on_card);
                }
            }
        }
        assert!(
            results.windows(2).all(|two| two[0] == two[1]),
            "{} of {} items",
            work.name,
            row.items
        );
    }
}

/// 1, 2, 5, 10 and so on.
fn counts() -> impl Iterator<Item = usize> {
    let powers = (0..8).map(|n| 10usize.pow(n));
    let all = powers.flat_map(|n| [n, 2 * n, 5 * n]);
    all.take_while(|n| *n <= 10_000_000)
}

/// The least count from which on something is always true.
fn from_then_on(rows: &[Row], is_so: impl Fn(&Row) -> bool) -> String {
    let others = rows.iter().rposition(|row| !is_so(row));
    let first = others.map_or(0, |at| at + 1);
    rows.get(first)
        .map_or("never".into(), |row| row.items.to_string())
}

fn table(rest: u64) -> Result<(), String> {
    let connect = connect()?;
    let mut works = all();
    let mut bench = Bench {
        forced: connect(),
        free: connect(),
        rest: Duration::from_millis(rest),
        same: works.pop().ok_or("there is no kernel")?,
    };
    let name = open(&mut bench.forced)?;
    open(&mut bench.free)?;
    println!("{name}, {rest} ms of rest before each run");
    let watch = Watch::new();
    let begin = Instant::now();
    let numbers: Rc<[u32]> = (0..10_000_000).collect();
    let row = |items| Row {
        items,
        ..Row::default()
    };
    let with_rows = |work| (work, counts().map(row).collect());
    let mut tables: Vec<(Work, Vec<Row>)> = works.into_iter().take(4).map(with_rows).collect();
    for round in 0..12 {
        for (work, rows) in &mut tables {
            for row in rows {
                let items = row.items;
                bench.measure(work, row, &numbers[..items], round);
            }
        }
    }
    for (work, rows) in &tables {
        println!(
            "\n{:<8} {:>8}  {:<22} {:<22} {:<22} {:<22} on the card, times the best   data is there: {:<22} {:<22} {:<22} on the card, times the best",
            work.name,
            "items",
            "processor",
            "card",
            "of that, reading",
            "chosen",
            "processor",
            "card",
            "chosen"
        );
        for row in rows {
            let best = row.processor.middle().min(row.card.middle());
            let best_there = row.stays.middle().min(row.fetched.middle());
            println!(
                "{:<8} {:>8}  {:<22} {:<22} {:<22} {:<22} {:>2}/{} {:<24.2} {:<14} {:<22} {:<22} {:<22} {:>2}/{} {:.2}",
                "",
                row.items,
                row.processor,
                row.card,
                row.reading,
                row.chosen,
                row.on_card,
                row.chosen.len(),
                row.chosen.middle() / best,
                "",
                row.fetched,
                row.stays,
                row.stays_chosen,
                row.stays_on_card,
                row.stays_chosen.len(),
                row.stays_chosen.middle() / best_there,
            );
        }
        println!(
            "The card is faster from {} items on, and from {} on if the data stays there.",
            from_then_on(rows, |row| row.card.middle() < row.processor.middle()),
            from_then_on(rows, |row| row.stays.middle() < row.fetched.middle()),
        );
    }
    println!("\nWhat is remembered, in picoseconds per item: one thread, all threads, the card");
    for (how, compute) in [("forced", &bench.forced), ("free", &bench.free)] {
        println!("{how}");
        compute
            .memory()
            .lines()
            .skip(1)
            .for_each(|line| println!("  {line}"));
    }
    println!("nvidia-smi: {}", watch.since(begin));
    println!("{:?} {:?}", bench.forced.reports(), bench.free.reports());
    Ok(())
}

/// How many milliseconds of work the card gets from one call of [`Compute::poll`]. While it does that, it paints nothing.
fn pieces() -> Result<(), String> {
    let gpu = Gpu::offscreen()?;
    let works = all();
    let [.., work, same] = &works[..] else {
        return Err("there is no kernel".into());
    };
    let words: Rc<[u32]> = (0..12_000_000).collect();
    println!(
        "{:<36} {:>6} {:<22} {:>6} {:>8}  learned, in picoseconds per item: one thread, all threads, the card",
        "ms of work for one call", "calls", "", "most", "all, ms"
    );
    // A list that takes long, for a program that does nothing else, and for one that paints 60 pictures in a second.
    for (how, rest, has_clock) in [
        ("asks again at once", 200, true),
        ("asks every 16 ms", 16_000, true),
        ("asks again at once, without a clock", 200, false),
        ("asks every 16 ms, without a clock", 16_000, false),
    ] {
        let mut compute = connect_with(Some(gpu.clone()), has_clock)();
        compute.only(Some(Place::Card));
        for _ in 0..3 {
            // The clock of the card also goes on while the processor copies a list for it, so that is done before.
            let args = lists(&compute, same, &words);
            let there = run(&mut compute, same, args);
            let args = arguments(work, || there.clone());
            let job = compute.over(&work.kernel, args);
            let mut job = job.map_err(|e| e.to_string())?;
            // Asking a clock waits for the card, so that is for later.
            let mut timers = Vec::new();
            let start = Instant::now();
            loop {
                let timer = Timer::new(&gpu).ok_or("the driver doesn't say how long it works")?;
                timer.start();
                let done = compute.poll(&mut job);
                timer.stop();
                // Otherwise the time ends when the next call sends something.
                flush(&gpu);
                timers.push(timer);
                if done.map_err(|e| e.to_string())?.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_micros(rest));
            }
            let all = since(start);
            let mut times = Samples::default();
            for time in timers.iter().filter_map(Timer::wait) {
                // Most calls find that there is nothing to do.
                if time > 0.01 {
                    times.add(time);
                }
            }
            let memory = compute.memory();
            let learned = memory.lines().last().map_or("", |line| line[17..].trim());
            println!(
                "{how:<36} {:>6} {times:<22} {:>6.1} {all:>8.1}  {learned}",
                times.len(),
                times.most()
            );
        }
    }
    Ok(())
}

/// Milliseconds until a kernel has run on the card for the first time, and for the second, both for 64 items, and what the connection took.
fn once(name: &str) -> Result<(), String> {
    let works = all();
    let work = works.iter().find(|work| work.name == name);
    let work = work.ok_or("there is no such kernel")?;
    let words: Rc<[u32]> = (0..64).collect();
    let start = Instant::now();
    let mut compute = connect()?();
    open(&mut compute)?;
    print!("{}", since(start));
    compute.only(Some(Place::Card));
    for _ in 0..2 {
        let args = lists(&compute, work, &words);
        let start = Instant::now();
        let data = run(&mut compute, work, args);
        compute.read(&data).expect("a list");
        print!(" {}", since(start));
    }
    println!();
    Ok(())
}

/// Runs this program again and again, each time with a driver that knows nothing, and then once more.
fn starts() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let folder = std::env::temp_dir().join(format!("mosaic-speed-{}", std::process::id()));
    println!(
        "{:<8} {:<30} {:<24} {:<24} the second time",
        "", "", "connecting", "the first time"
    );
    for work in ["add", "blur", "hash", "rounds"] {
        let mut all = [vec![Samples::default(); 3], vec![Samples::default(); 3]];
        for i in 0..10 {
            let cache = folder.join(format!("{work}-{i}"));
            std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
            for samples in &mut all {
                let done = Command::new(&program)
                    .args(["once", work])
                    // Where the drivers of NVIDIA and Mesa keep shaders.
                    .env("__GL_SHADER_DISK_CACHE", "1")
                    .env("__GL_SHADER_DISK_CACHE_PATH", &cache)
                    .env("MESA_SHADER_CACHE_DIR", &cache)
                    .output()
                    .map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(&done.stdout);
                let numbers: Vec<f64> = text.split_whitespace().flat_map(str::parse).collect();
                if numbers.len() != samples.len() {
                    return Err(String::from_utf8_lossy(&done.stderr).into_owned());
                }
                for (samples, number) in samples.iter_mut().zip(numbers) {
                    samples.add(number);
                }
            }
        }
        for (how, samples) in ["nothing is kept", "the driver has kept shaders"]
            .iter()
            .zip(&all)
        {
            let [connecting, first, second] = &samples[..] else {
                continue;
            };
            println!("{work:<8} {how:<30} {connecting:<24} {first:<24} {second}");
        }
    }
    // Whatever is left is in the folder for such things.
    let _ = std::fs::remove_dir_all(&folder);
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] => table(0),
        ["start"] => starts(),
        ["poll"] => pieces(),
        ["once", name] => once(name),
        [rest] => table(
            rest.parse()
                .map_err(|_| "speed [<rest in ms> | start | poll]")?,
        ),
        _ => Err("speed [<rest in ms> | start | poll]".into()),
    }
}
