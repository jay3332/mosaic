//! Everything around a card, with one that is only made up: it computes at once, and can be told to be lost or to refuse at any call.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use crate::card::{Answer, Buffer, Card, Program, Run, Slots, Ticket, Trouble};
use crate::costs::Cost;
use crate::{Arg, Column, Compute, Data, Error, Job, Kernel, Place, Shader, System};

thread_local! {
    /// What the clock says in this thread, if the time is made up, too. It only goes on when somebody says so.
    pub(crate) static NOW: Cell<Option<f64>> = const { Cell::new(None) };
    /// How long an item takes the processor in the made-up time on one thread, in nanoseconds, and how many times as fast all threads are.
    static SPEED: Cell<(f64, f64)> = const { Cell::new((0.0, 1.0)) };
    /// After so many moments something else keeps the computer busy for a while.
    static PAUSE: Cell<Option<u32>> = const { Cell::new(None) };
}

/// How long something else keeps the computer busy at this moment, in nanoseconds.
fn pause() -> f64 {
    let left = PAUSE.get();
    PAUSE.set(left.and_then(|left| left.checked_sub(1)));
    if left == Some(0) { 5e6 } else { 0.0 }
}

/// Lets some nanoseconds of the made-up time pass.
fn pass(time: f64) {
    if let Some(now) = NOW.get() {
        NOW.set(Some(now + time + pause()));
    }
}

/// Lets the time pass that the processor takes for some items, and gives how many threads really compute them: one if the time is made up, because
/// starting others takes longer than these few items.
pub(crate) fn work(items: usize, threads: usize) -> usize {
    let (each, times) = SPEED.get();
    let time = items as f64 * each;
    if time == 0.0 {
        return threads;
    }
    // Threads need a moment to start.
    pass(if threads > 1 {
        60_000.0 + time / times
    } else {
        time
    });
    1
}

/// What happens to the card, from outside.
#[derive(Default)]
struct Fate {
    /// Calls that can fail, so far.
    calls: Cell<u32>,
    /// The call at which everything is lost, and the one that is refused.
    lost_at: Cell<Option<u32>>,
    refused_at: Cell<Option<u32>>,
    /// How often an answer isn't ready.
    slow: Cell<u32>,
    connected: Cell<u32>,
    /// Memory and work that nobody has given back.
    buffers: Cell<i32>,
    work: Cell<i32>,
    runs: Cell<u32>,
    /// The value for which only the card stops, and the reason that it gives.
    unfit: Cell<Option<(u32, u32)>>,
    written: Cell<usize>,
    read: Cell<usize>,
    /// How long an item takes in the made-up time, in nanoseconds, and in which part of a list it takes how many times as long. So many items are done
    /// at the same time, and fewer take as long as these.
    each: Cell<f64>,
    dear: RefCell<(Range<usize>, f64)>,
    width: Cell<usize>,
    /// Whether the card doesn't say how long it worked.
    is_silent: Cell<bool>,
    /// When the card is done with everything that it has.
    busy: Cell<f64>,
    /// How many items each piece had, and how long it took.
    pieces: RefCell<Vec<(usize, f64)>>,
    /// How long it takes to find the card, and to prepare a kernel, in nanoseconds. `opening` is how long another thread needs until it is ready.
    connecting: Cell<f64>,
    opening: Cell<f64>,
    preparing: Cell<f64>,
    /// What the card calls itself, if that matters.
    name: Cell<&'static str>,
}

impl Fate {
    /// The card gets some items: how long it works on them, and when they are done.
    fn piece(&self, items: Range<usize>) -> (f64, f64) {
        let Some(now) = NOW.get() else {
            return (items.len() as f64, 0.0);
        };
        let (dear, times) = &*self.dear.borrow();
        let more = items
            .end
            .min(dear.end)
            .saturating_sub(items.start.max(dear.start));
        let all = items.len() as f64 + more as f64 * (times - 1.0);
        // Also what every piece needs to start.
        let time = 3000.0 + self.each.get() * all.max(self.width.get() as f64) + pause();
        self.busy.set(self.busy.get().max(now) + time);
        self.pieces.borrow_mut().push((items.len(), time));
        (time, self.busy.get())
    }

    /// The longest piece of the last list, in milliseconds.
    fn longest(&self) -> f64 {
        let pieces = self.pieces.borrow();
        pieces
            .iter()
            .map(|(_, time)| time / 1e6)
            .fold(0.0, f64::max)
    }
}

struct Fake {
    fate: Rc<Fate>,
    lost: bool,
    buffers: Slots<Vec<u32>>,
    /// How often it isn't ready, and until when.
    work: Slots<(u32, f64, Work)>,
}

enum Work {
    Done(Answer),
    Read(Buffer),
}

impl Fake {
    fn call(&mut self) -> Result<(), Trouble> {
        let calls = self.fate.calls.get() + 1;
        self.fate.calls.set(calls);
        self.lost |= self.fate.lost_at.get() == Some(calls);
        if self.lost {
            return Err(Trouble::Lost("lost".into()));
        }
        if self.fate.refused_at.get() == Some(calls) {
            return Err(Trouble::Refused("refused".into()));
        }
        Ok(())
    }

    fn start(&mut self, work: Work, end: f64) -> Ticket {
        self.fate.work.set(self.fate.work.get() + 1);
        pass(5000.0);
        Ticket(self.work.add((self.fate.slow.get(), end, work)))
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        // All of it is gone with the card.
        self.fate.buffers.set(0);
        self.fate.work.set(0);
    }
}

impl Card for Fake {
    fn name(&self) -> &str {
        let name = self.fate.name.get();
        if name.is_empty() { "made up" } else { name }
    }
    fn latency(&self) -> f64 {
        1000.0
    }
    fn step(&self) -> usize {
        64
    }
    fn program(&mut self, _: &Shader) -> Result<Program, Trouble> {
        self.call()?;
        pass(self.fate.preparing.get());
        Ok(Program(std::num::NonZeroU32::MIN))
    }
    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble> {
        self.call()?;
        self.fate.buffers.set(self.fate.buffers.get() + 1);
        Ok(Buffer(self.buffers.add(vec![0xdead_beef; words * items])))
    }
    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble> {
        self.call()?;
        self.fate.written.set(self.fate.written.get() + words.len());
        self.buffers.get(buffer.0).unwrap().copy_from_slice(words);
        Ok(())
    }
    fn free(&mut self, buffer: Buffer) {
        self.fate.buffers.set(self.fate.buffers.get() - 1);
        self.buffers.take(buffer.0).unwrap();
    }
    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        self.call()?;
        self.fate.runs.set(self.fate.runs.get() + 1);
        assert_eq!(run.numbers.len() % 4, 0);
        let first = run.numbers[0] as usize;
        assert_eq!(first % 64, 0);
        let items = first..first + run.count();
        let x = self.buffers.get(run.lists[0].0).unwrap()[items.clone()].to_vec();
        let out = self.buffers.get(run.out.0).unwrap();
        let (time, end) = self.fate.piece(items.clone());
        let mut answer = Answer {
            time: (!self.fate.is_silent.get()).then_some(time),
            ..Answer::default()
        };
        for (i, x) in items.zip(x) {
            if let Some((_, why)) = self.fate.unfit.get().filter(|(value, _)| *value == x) {
                answer.stopped = Some(i);
                answer.words = Rc::new([why]);
                break;
            }
            match step(x, run.numbers[4]) {
                Some(y) => out[i] = y,
                None => {
                    answer.stopped = Some(i);
                    answer.words = Rc::new([99]);
                    break;
                }
            }
        }
        Ok(self.start(Work::Done(answer), end))
    }
    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble> {
        self.call()?;
        let end = self.fate.busy.get();
        Ok(self.start(Work::Read(buffer), end))
    }
    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble> {
        self.call()?;
        let (slow, end, _) = self.work.get(ticket.0).unwrap();
        if *slow > 0 && !wait {
            *slow -= 1;
            return Ok(None);
        }
        // Asking takes a moment, and waiting a millisecond at most.
        pass(2000.0);
        if let Some(now) = NOW.get().filter(|now| *now < *end) {
            pass(if wait { (*end - now).min(1e6) } else { 0.0 });
            if !wait || now + 1e6 < *end {
                return Ok(None);
            }
        }
        self.fate.work.set(self.fate.work.get() - 1);
        Ok(Some(match self.work.take(ticket.0).unwrap().2 {
            Work::Done(answer) => answer,
            Work::Read(buffer) => {
                let words = self.buffers.get(buffer.0).unwrap().clone();
                self.fate.read.set(self.fate.read.get() + words.len());
                Answer {
                    words: words.into(),
                    ..Answer::default()
                }
            }
        }))
    }
    fn forget(&mut self, ticket: Ticket) {
        self.fate.work.set(self.fate.work.get() - 1);
        self.work.take(ticket.0).unwrap();
    }
}

/// What the kernel does. It stops when it is given its second argument.
fn step(x: u32, stop: u32) -> Option<u32> {
    (x != stop).then(|| x.wrapping_mul(3).rotate_left(5) ^ 0x55)
}

fn kernel() -> Rc<Kernel> {
    kernel_of("metal")
}

/// The same for the crate as another one only with the same text.
fn kernel_of(text: &'static str) -> Rc<Kernel> {
    let shader = Shader {
        metal: text.into(),
        compute: "compute".into(),
        spirv: vec![1].into(),
        wgsl: "wgsl".into(),
        pixels: "pixels".into(),
        result: 1,
        lists: vec![1].into(),
        exact: true,
    };
    Kernel::new(shader, |items, columns, out| {
        let &[Column::Each(x), Column::Same(&[stop])] = columns else {
            panic!("other arguments");
        };
        for (i, out) in items.zip(out) {
            *out = step(x[i], stop).ok_or((i, 7))?;
        }
        Ok(())
    })
}

fn compute(fate: &Rc<Fate>) -> Compute {
    let fate = fate.clone();
    let mut ready = None;
    Compute::with(
        System::HERE,
        Box::new(move || {
            fate.connected.set(fate.connected.get() + 1);
            pass(fate.connecting.get());
            if fate.opening.get() > 0.0 {
                let ready = *ready.get_or_insert(crate::clock() + fate.opening.get());
                if crate::clock() < ready {
                    return Ok(None);
                }
            }
            Ok(Some(Box::new(Fake {
                fate: fate.clone(),
                lost: false,
                buffers: Slots::default(),
                work: Slots::default(),
            })))
        }),
    )
}

const NEVER: u32 = 0xffff_0000;

fn inputs() -> Vec<u32> {
    (0..1000).collect()
}

/// Runs the kernel several times after each other, by waiting or by asking again and again.
fn chain(
    compute: &mut Compute,
    kernel: &Rc<Kernel>,
    stops: &[u32],
    wait: bool,
) -> Result<Vec<u32>, Error> {
    let mut data = compute.list(1, inputs());
    for stop in stops {
        let args = vec![Arg::Each(data), Arg::Same(Rc::new([*stop]))];
        let mut job = compute.over(kernel, args)?;
        data = if wait {
            compute.wait(job)?
        } else {
            (0..100_000)
                .find_map(|_| compute.poll(&mut job).transpose())
                .expect("it ends")?
        };
    }
    let words = if wait {
        compute.read(&data)?
    } else {
        (0..100_000)
            .find_map(|_| compute.poll_read(&data).transpose())
            .expect("it arrives")?
    };
    Ok(words.to_vec())
}

fn expected(times: usize) -> Vec<u32> {
    let mut all = inputs();
    for _ in 0..times {
        all.iter_mut().for_each(|x| *x = step(*x, NEVER).unwrap());
    }
    all
}

#[test]
fn data_stays_on_the_card() {
    let fate = Rc::new(Fate::default());
    let mut compute = compute(&fate);
    compute.only(Some(Place::Card));
    let result = chain(&mut compute, &kernel(), &[NEVER; 5], true);
    assert_eq!(result, Ok(expected(5)));
    // There once, and back once.
    assert_eq!((fate.written.get(), fate.read.get()), (1000, 1000));
    compute.clean();
    assert_eq!((fate.buffers.get(), fate.work.get()), (0, 0));
    assert_eq!(fate.connected.get(), 1);
}

/// Whatever happens and whenever, the result is the same.
#[test]
fn a_card_can_be_lost_or_refuse_at_any_call() {
    let kernel = kernel();
    for wait in [true, false] {
        for slow in [0, 2] {
            // How many calls there are.
            let fate = Rc::new(Fate::default());
            fate.slow.set(slow);
            let mut whole = compute(&fate);
            whole.only(Some(Place::Card));
            assert_eq!(
                chain(&mut whole, &kernel, &[NEVER; 4], wait),
                Ok(expected(4))
            );
            let calls = fate.calls.get();
            assert!(calls > 12);
            for at in 1..=calls {
                for lost in [true, false] {
                    let fate = Rc::new(Fate::default());
                    fate.slow.set(slow);
                    let place = if lost {
                        &fate.lost_at
                    } else {
                        &fate.refused_at
                    };
                    place.set(Some(at));
                    let mut compute = compute(&fate);
                    compute.only(Some(Place::Card));
                    let result = chain(&mut compute, &kernel, &[NEVER; 4], wait);
                    assert_eq!(result, Ok(expected(4)), "{lost} at {at}");
                    assert_eq!(compute.reports().len(), 1, "{lost} at {at}");
                    compute.clean();
                    assert_eq!((fate.buffers.get(), fate.work.get()), (0, 0));
                }
            }
        }
    }
}

/// The third kernel stops for an item, and the card is lost at any call. Still the first item that stops is found.
#[test]
fn stops_are_the_same_after_a_loss() {
    let kernel = kernel();
    let there = expected(2);
    let stops = [NEVER, NEVER, there[777]];
    let at = there.iter().position(|x| *x == there[777]).unwrap();
    let expected = Err(Error::Stopped { at, code: 7 });
    for lost_at in 0..40 {
        let fate = Rc::new(Fate::default());
        fate.lost_at.set(Some(lost_at));
        let mut compute = compute(&fate);
        compute.only(Some(Place::Card));
        assert_eq!(chain(&mut compute, &kernel, &stops, true), expected);
        compute.clean();
        assert_eq!((fate.buffers.get(), fate.work.get()), (0, 0), "{lost_at}");
    }
}

#[test]
fn a_card_that_is_always_lost_is_given_up() {
    let fate = Rc::new(Fate::default());
    let mut compute = compute(&fate);
    compute.only(Some(Place::Card));
    let kernel = kernel();
    for _ in 0..10 {
        fate.lost_at.set(Some(fate.calls.get() + 3));
        assert_eq!(
            chain(&mut compute, &kernel, &[NEVER], true),
            Ok(expected(1))
        );
    }
    assert_eq!(fate.connected.get(), 3);
}

/// The processor computes what takes the card too long or stops only there, and the card isn't asked again.
#[test]
fn what_the_card_cannot_do_is_for_the_processor() {
    let there = inputs();
    let (too_long, other) = (5 << 3 | 7, 5 << 3 | 4);
    // Before that item, one stops, or after it, or none does.
    for (stop, error, why) in [
        (NEVER, None, too_long),
        (there[900], Some(900), too_long),
        (there[300], Some(300), too_long),
        (NEVER, None, other),
        (there[900], Some(900), other),
        (there[300], Some(300), other),
    ] {
        for wait in [true, false] {
            let fate = Rc::new(Fate::default());
            fate.unfit.set(Some((there[777], why)));
            let mut compute = compute(&fate);
            compute.only(Some(Place::Card));
            let kernel = kernel();
            let expected = match error {
                None => Ok(expected(1)),
                Some(at) => Err(Error::Stopped { at, code: 7 }),
            };
            assert_eq!(chain(&mut compute, &kernel, &[stop], wait), expected);
            let runs = fate.runs.get();
            assert!(runs > 0);
            assert_eq!(chain(&mut compute, &kernel, &[stop], wait), expected);
            assert_eq!(fate.runs.get() == runs, error != Some(300));
            // It is only worth a line that the card is wrong.
            let is_wrong = why == other && error != Some(300);
            assert_eq!(compute.reports().len(), usize::from(is_wrong));
            drop(compute);
            assert_eq!((fate.buffers.get(), fate.work.get()), (0, 0));
        }
    }
}

/// A long row of kernels doesn't keep everything since its beginning, nor does it run all of it again after a loss.
#[test]
fn long_rows_are_brought_here_sometimes() {
    let fate = Rc::new(Fate::default());
    let mut compute = compute(&fate);
    compute.only(Some(Place::Card));
    let kernel = kernel();
    let run = |compute: &mut Compute, data: Data| {
        let args = vec![Arg::Each(data), Arg::Same(Rc::new([NEVER]))];
        let job = compute.over(&kernel, args).unwrap();
        compute.wait(job).unwrap()
    };
    let mut data = compute.list(1, inputs());
    for _ in 0..1000 {
        data = run(&mut compute, data);
        assert!(data.node().state.borrow().depth < 32);
        assert!(fate.buffers.get() < 6, "{}", fate.buffers.get());
    }
    assert_eq!(fate.read.get(), 1000 / 32 * 1000);
    let runs = fate.runs.get();
    compute.lose();
    assert_eq!(compute.read(&data).unwrap()[..], expected(1000));
    // There are at least two pieces for each kernel.
    assert!(
        fate.runs.get() - runs < 32 * 8,
        "{}",
        fate.runs.get() - runs
    );
}

#[test]
fn a_job_can_be_dropped_at_any_time() {
    let kernel = kernel();
    for polls in 0..12 {
        let fate = Rc::new(Fate::default());
        fate.slow.set(3);
        let mut compute = compute(&fate);
        compute.only(Some(Place::Card));
        let list = compute.list(1, inputs());
        let args = vec![Arg::Each(list), Arg::Same(Rc::new([NEVER]))];
        let mut job = compute.over(&kernel, args).unwrap();
        for _ in 0..polls {
            compute.poll(&mut job).unwrap();
        }
        drop(job);
        compute.clean();
        assert_eq!((fate.buffers.get(), fate.work.get()), (0, 0), "{polls}");
    }
}

/// What is on a card has a number there, and the card of another `Compute` has something else with that number.
#[test]
fn lists_and_jobs_stay_with_their_compute() {
    type Misuse = fn(&mut Compute, &Rc<Kernel>, &Data, Job);
    let misuses: [Misuse; 5] = [
        |compute, _, data, _| drop(compute.read(data)),
        |compute, _, data, _| drop(compute.poll_read(data)),
        |compute, kernel, data, _| drop(compute.over(kernel, args(data.clone()))),
        |compute, _, _, mut job| drop(compute.poll(&mut job)),
        |compute, _, _, job| drop(compute.wait(job)),
    ];
    fn args(data: Data) -> Vec<Arg> {
        vec![Arg::Each(data), Arg::Same(Rc::new([NEVER]))]
    }
    let kernel = kernel();
    for (i, misuse) in misuses.into_iter().enumerate() {
        let [(mut other, ..), (_own, data, job)] = [(); 2].map(|()| {
            let fate = Rc::new(Fate::default());
            fate.slow.set(3);
            let mut compute = compute(&fate);
            compute.only(Some(Place::Card));
            let list = compute.list(1, inputs());
            let job = compute.over(&kernel, args(list)).unwrap();
            let data = compute.wait(job).unwrap();
            // Another one that has only begun.
            let mut job = compute.over(&kernel, args(data.clone())).unwrap();
            assert!(compute.poll(&mut job).unwrap().is_none());
            (compute, data, job)
        });
        let work = AssertUnwindSafe(|| misuse(&mut other, &kernel, &data, job));
        let why = catch_unwind(work).expect_err("somebody else's list was taken");
        let why = why.downcast_ref::<&str>().copied().unwrap_or_default();
        assert!(why.contains("another `Compute`"), "{i}: {why}");
    }
}

/// Whoever waits for a result that was given before would wait forever.
#[test]
fn a_job_gives_its_result_once() {
    let (tell, told) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let _tell = tell;
        let mut compute = compute(&Rc::new(Fate::default()));
        let list = compute.list(1, inputs());
        let args = vec![Arg::Each(list), Arg::Same(Rc::new([NEVER]))];
        let mut job = compute.over(&kernel(), args).unwrap();
        while compute.poll(&mut job).unwrap().is_none() {}
        assert!(compute.poll(&mut job).unwrap().is_none());
        compute.wait(job).unwrap();
    });
    // The other end is gone as soon as the thread ends.
    let end = told.recv_timeout(std::time::Duration::from_secs(20));
    assert_eq!(end, Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
    let why = thread.join().expect_err("there was a second result");
    assert_eq!(
        why.downcast_ref::<&str>(),
        Some(&"the job has given its result already")
    );
}

#[test]
fn empty_and_uneven_lists() {
    let fate = Rc::new(Fate::default());
    let mut compute = compute(&fate);
    let kernel = kernel();
    let none = compute.list(1, Vec::new());
    let args = vec![Arg::Each(none.clone()), Arg::Same(Rc::new([0]))];
    let job = compute.over(&kernel, args).unwrap();
    let result = compute.wait(job).unwrap();
    assert!(result.is_empty() && compute.read(&result).unwrap().is_empty());
    let other = compute.list(1, vec![1, 2]);
    let args = vec![Arg::Each(none), Arg::Each(other)];
    assert_eq!(compute.over(&kernel, args).err(), Some(Error::Counts(0, 2)));
    assert_eq!(fate.connected.get(), 0);
}

/// Some cards take long to open. Nobody does that for less work than it takes.
#[test]
fn a_card_has_its_price() {
    // Each list takes 10 ms on the processor, and a tenth of a millisecond on the card.
    let connected_after = |preparing: f64, count: usize| {
        SPEED.set((10_000.0, 1.0));
        NOW.set(Some(1e9));
        let fate = Rc::new(Fate::default());
        fate.each.set(100.0);
        let mut compute = Compute {
            preparing,
            ..compute(&fate)
        };
        compute.threads(1);
        lists(&fate, &mut compute, &kernel(), count);
        NOW.set(None);
        SPEED.set((0.0, 1.0));
        fate.connected.get()
    };
    // Before a card is known, a try is worth as much as preparing the kernel and a piece that fails.
    assert_eq!(connected_after(0.0, 2), 1);
    assert_eq!(connected_after(1e9, 20), 0);
    assert_eq!(connected_after(5e7, 3), 0);
    assert_eq!(connected_after(5e7, 10), 1);
}

/// Another thread opens the card. Lists are computed here meanwhile, without a pause, and the card gets the next one. Then nobody has to pay for opening it
/// again, also if it couldn't do what it was opened for.
#[test]
fn nobody_waits_for_a_card_that_is_opened() {
    // Each list takes 10 ms on the processor, and a tenth of a millisecond on the card.
    SPEED.set((10_000.0, 1.0));
    for is_refused in [false, true] {
        NOW.set(Some(1e9));
        let fate = Rc::new(Fate::default());
        fate.each.set(100.0);
        fate.opening.set(170e6);
        // The first call makes room for the result, and the second one prepares the kernel.
        fate.refused_at.set(is_refused.then_some(2));
        let mut compute = Compute {
            preparing: 200e6,
            ..compute(&fate)
        };
        compute.threads(1);
        let all = lists(&fate, &mut compute, &kernel(), 50);
        let began = all.iter().position(|(_, there)| *there);
        if is_refused {
            assert_eq!(began, None);
            assert_eq!(compute.reports().len(), 1);
        } else {
            // It was worth it after 20 lists, and open after 17 more.
            assert!((36..41).contains(&began.unwrap()), "{began:?}");
        }
        let here = began.unwrap_or(all.len());
        let time = all[here - 1].0 / here as f64;
        assert!(time < 10.1e6, "{time} ns for each list");
        let all = lists(&fate, &mut compute, &kernel_of("another"), 10);
        assert!(all[6..].iter().all(|(_, there)| *there), "{all:?}");
    }
    NOW.set(None);
    SPEED.set((0.0, 1.0));
}

/// Kernels with floating-point numbers need permission.
#[test]
fn only_exact_kernels_go_to_the_card_by_themselves() {
    let runs_there = |exact: bool, nearly: bool| {
        let shader = Shader {
            exact,
            ..kernel().shader.clone()
        };
        let reference = |_: std::ops::Range<usize>, _: &[Column], _: &mut [u32]| Ok(());
        let kernel = if nearly {
            Kernel::nearly(shader, reference)
        } else {
            Kernel::new(shader, reference)
        };
        let fate = Rc::new(Fate::default());
        let mut compute = compute(&fate);
        compute.only(Some(Place::Card));
        chain(&mut compute, &kernel, &[NEVER], true).unwrap();
        fate.runs.get() > 0
    };
    assert!(runs_there(true, false) && runs_there(false, true) && !runs_there(false, false));
}

/// Runs the kernel for lists of 1000 items, one after the other, for a program that waits for each result. How much time had passed after each, and whether
/// the card got it. The results are the same wherever that is.
fn lists(
    fate: &Fate,
    compute: &mut Compute,
    kernel: &Rc<Kernel>,
    count: usize,
) -> Vec<(f64, bool)> {
    let expected = expected(1);
    let before = NOW.get().unwrap_or_default();
    let mut all = Vec::new();
    for _ in 0..count {
        let list = compute.list(1, inputs());
        let args = vec![Arg::Each(list), Arg::Same(Rc::new([NEVER]))];
        let runs = fate.runs.get();
        let job = compute.over(kernel, args).unwrap();
        let data = compute.wait(job).unwrap();
        assert_eq!(compute.read(&data).unwrap()[..], expected);
        all.push((
            NOW.get().unwrap_or_default() - before,
            fate.runs.get() > runs,
        ));
    }
    all
}

/// Without being told where, a kernel begins on the processor. The card gets it when it could have saved what finding it, preparing the kernel and a try
/// cost, and keeps it if it is faster. What was learned can be remembered.
#[test]
fn the_faster_place_is_found_and_remembered() {
    // Two milliseconds for each list here, and a tenth of one there.
    let start = |fate: &Rc<Fate>| {
        fate.each.set(100.0);
        fate.connecting.set(5e6);
        fate.preparing.set(20e6);
        let mut compute = compute(fate);
        compute.threads(1);
        compute
    };
    SPEED.set((2000.0, 1.0));
    NOW.set(Some(1e9));
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    let mut first = start(&fate);
    let all = lists(&fate, &mut first, &kernel, 60);
    let began = all.iter().position(|(_, there)| *there).unwrap();
    assert!((20..24).contains(&began), "{began}");
    assert!(all[began..].iter().all(|(_, there)| *there), "{all:?}");
    // A list takes a tenth of a millisecond then, also with sending it and reading the result.
    let time = (all[59].0 - all[58].0) / 1e6;
    assert!(time < 0.2, "{time} ms");
    let cost = first.costs.get(kernel.key);
    assert!(
        (1900.0..2100.0).contains(&cost.one.known) && cost.card.known > 50.0,
        "{cost:?}"
    );
    // Now it goes there earlier: only finding the card and preparing the kernel have to be worth it.
    let memory = first.memory();
    let again = Rc::new(Fate::default());
    let mut second = start(&again);
    second.remember(&memory);
    assert_eq!(second.memory(), memory);
    let all = lists(&again, &mut second, &kernel, 30);
    let earlier = all.iter().position(|(_, there)| *there).unwrap();
    assert!((14..18).contains(&earlier), "{earlier}");
    // Not with another card.
    let mut third = compute(&again);
    third.remember(&memory.replace("made up", "another"));
    assert_eq!(third.card_name().as_deref(), Some("made up"));
    assert_eq!(third.costs, crate::costs::Costs::default());
    NOW.set(None);
    SPEED.set((0.0, 1.0));
}

/// Lists that take half a millisecond on one thread, and a small part of that on all. They are too short for a measurement, but all of them together
/// aren't.
#[test]
fn short_lists_get_measured() {
    SPEED.set((500.0, 8.0));
    NOW.set(Some(1e9));
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    let mut compute = compute(&fate);
    compute.only(Some(Place::Processor));
    compute.threads(12);
    let all = lists(&fate, &mut compute, &kernel, 10);
    let time = (all[9].0 - all[8].0) / 1e6;
    assert!(
        time < 0.13,
        "{time} ms: {:?}",
        compute.costs.get(kernel.key)
    );
    NOW.set(None);
    SPEED.set((0.0, 1.0));
}

/// A program that paints looks once for each picture. It gets the first list of a kernel without waiting for each of the short pieces that only show how
/// long it takes, on one thread and on all.
#[test]
fn the_first_pieces_need_one_call() {
    SPEED.set((10_000.0, 8.0));
    NOW.set(Some(1e9));
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    let mut compute = compute(&fate);
    compute.only(Some(Place::Processor));
    compute.threads(12);
    let args = vec![
        Arg::Each(compute.list(1, inputs())),
        Arg::Same(Rc::new([NEVER])),
    ];
    let mut job = compute.over(&kernel, args).unwrap();
    let before = NOW.get().unwrap();
    let mut calls = 1;
    while compute.poll(&mut job).unwrap().is_none() {
        calls += 1;
    }
    let time = (NOW.get().unwrap() - before) / 1e6;
    assert!(calls <= 2 && time < 4.0, "{calls} calls, {time} ms");
    NOW.set(None);
    SPEED.set((0.0, 1.0));
}

/// A driver that computes on the processor is no card, unless a test wants it.
#[test]
fn a_card_made_of_software_is_only_for_tests() {
    SPEED.set((2000.0, 1.0));
    for (name, place) in [
        ("", None),
        ("llvmpipe (LLVM 15.0.7, 256 bits)", None),
        ("llvmpipe (LLVM 15.0.7, 256 bits)", Some(Place::Card)),
    ] {
        NOW.set(Some(1e9));
        let (fate, kernel) = (Rc::new(Fate::default()), kernel());
        fate.each.set(100.0);
        fate.name.set(name);
        let mut compute = compute(&fate);
        compute.threads(1);
        compute.only(place);
        let all = lists(&fate, &mut compute, &kernel, 40);
        let is_there = all.iter().any(|(_, there)| *there);
        assert_eq!(is_there, name.is_empty() || place.is_some(), "{name}");
    }
    NOW.set(None);
    SPEED.set((0.0, 1.0));
}

/// A program and all of its times.
#[derive(Clone, Copy, Debug)]
struct Case {
    /// Milliseconds for a list of 1000 items on one thread, and how many times as fast 12 threads are, or nothing for one thread.
    one: f64,
    many: Option<f64>,
    /// How many items the card does at the same time, and how many times as long one takes there as on one thread.
    lanes: usize,
    slow: f64,
    is_silent: bool,
    /// Milliseconds.
    preparing: f64,
}

impl Case {
    fn start(self, place: Option<Place>) -> (Rc<Fate>, Compute, Rc<Kernel>) {
        let fate = Rc::new(Fate::default());
        fate.width.set(self.lanes);
        fate.each
            .set(self.one * 1e3 * self.slow / self.lanes as f64);
        fate.is_silent.set(self.is_silent);
        fate.connecting.set(5e6);
        fate.preparing.set(self.preparing * 1e6);
        SPEED.set((self.one * 1e3, self.many.unwrap_or(1.0)));
        NOW.set(Some(1e9));
        let mut compute = compute(&fate);
        compute.threads(if self.many.is_some() { 12 } else { 1 });
        compute.only(place);
        (fate, compute, kernel())
    }

    /// How long a list takes in one place after a while, in nanoseconds.
    fn steady(self, place: Place) -> f64 {
        let (fate, mut compute, kernel) = self.start(Some(place));
        let all = lists(&fate, &mut compute, &kernel, 8);
        all[7].0 - all[6].0
    }
}

fn end() {
    NOW.set(None);
    SPEED.set((0.0, 1.0));
    PAUSE.set(None);
}

/// Whatever a card can do, and whatever it costs to prepare a kernel for it: at every moment a program has lost at most as much with the card as the card
/// could have saved until then, and at the end each list is where it is faster.
#[test]
fn a_try_never_costs_more_than_it_could_have_won() {
    let mut worst = [(0.0_f64, String::new()), (0.0, String::new())];
    let mut wrong = 0;
    for one in [0.3, 1.0, 4.0, 20.0] {
        for many in [None, Some(8.0)] {
            for (lanes, slow) in [
                (64, 5.0),
                (64, 20.0),
                (64, 50.0),
                (512, 20.0),
                (512, 50.0),
                (4096, 50.0),
                // This one is done before anybody can ask.
                (4096, 1.0),
                // No card is that slow, except one that is only software.
                (64, 500.0),
            ] {
                for (is_silent, preparing) in [(false, 25.0), (true, 2.0), (true, 25.0)] {
                    let case = Case {
                        one,
                        many,
                        lanes,
                        slow,
                        is_silent,
                        preparing,
                    };
                    let here = case.steady(Place::Processor);
                    let there = case.steady(Place::Card);
                    let (fate, mut compute, kernel) = case.start(None);
                    let all = lists(&fate, &mut compute, &kernel, 300);
                    // What the card could have saved if it needed no time beyond the way there and back.
                    let could = (here - 2_000.0 - 2000.0 * 0.4).max(0.0);
                    let group = usize::from(slow > 50.0);
                    for (i, (time, _)) in all.iter().enumerate() {
                        let lists = (i + 1) as f64;
                        // The first lists also show how long they take, on one thread.
                        let lost = time - lists * here - 1e6;
                        let times = lost / (lists * could + 1e6);
                        if times > worst[group].0 {
                            worst[group] = (
                                times,
                                format!(
                                    "{lost} after {lists}: {case:?}, here {here}, there {there}"
                                ),
                            );
                        }
                    }
                    let last = all[270..].iter().filter(|(_, there)| *there).count();
                    let is_right = if there < here * 0.8 && could * 60.0 > 42e6 {
                        last >= 28
                    } else {
                        there < here * 1.25 || last <= 2
                    };
                    if !is_right {
                        wrong += 1;
                        eprintln!("{last} of 30 there: {case:?}, here {here}, there {there}");
                    }
                }
            }
        }
    }
    for (times, how) in &worst {
        eprintln!("lost at most {times:.2} of what the card could have saved: {how}");
    }
    assert!(wrong == 0 && worst[0].0 < 1.0 && worst[1].0 < 2.0);
    end();
}

/// Something else keeps the computer busy for 5 ms, at any moment. At worst a try is for nothing because of that. The next one comes when the other place
/// could have saved twice what a try costs, which is 12 ms. So that is all that a pause costs besides itself, and only as many lists more are in the slower
/// place as that takes. Then a program goes on as if nothing had happened.
#[test]
fn a_pause_never_decides_for_long() {
    const MOST: f64 = 25e6;
    let mut worst = [(0.0_f64, String::new()), (0.0, String::new())];
    let mut wrong_at_the_end = 0;
    for (one, many, lanes, slow) in [
        (1.5, None, 512, 20.0),
        (1.5, Some(8.0), 64, 50.0),
        (6.0, None, 64, 20.0),
        (6.0, Some(8.0), 64, 50.0),
        (6.0, Some(8.0), 512, 20.0),
        // Here it matters how a list is cut into pieces.
        (20.0, Some(8.0), 512, 20.0),
    ] {
        for is_silent in [false, true] {
            let case = Case {
                one,
                many,
                lanes,
                slow,
                is_silent,
                preparing: 10.0,
            };
            let more = case.steady(Place::Card) - case.steady(Place::Processor);
            let is_better = more < 0.0;
            let run = |at: Option<u32>| {
                let (fate, mut compute, kernel) = case.start(None);
                PAUSE.set(at.or(Some(u32::MAX)));
                let all = lists(&fate, &mut compute, &kernel, 100);
                let moments = u32::MAX - PAUSE.get().unwrap_or(0);
                PAUSE.set(None);
                let wrong = |all: &[(f64, bool)]| {
                    let wrong = all.iter().filter(|(_, there)| *there != is_better);
                    wrong.count()
                };
                (all[99].0, wrong(&all), wrong(&all[90..]), moments)
            };
            let (calm, calm_wrong, _, moments) = run(None);
            for at in (0..moments).step_by((moments as usize / 80).max(1)) {
                let (busy, wrong, last, _) = run(Some(at));
                let lists = wrong.saturating_sub(calm_wrong);
                let how = format!(
                    "{lists} lists more in the slower place after a pause at {at} of {moments}, {calm_wrong} without: {case:?}"
                );
                for (worst, time) in worst
                    .iter_mut()
                    .zip([lists as f64 * more.abs(), busy - calm - 5e6])
                {
                    if time > worst.0 {
                        *worst = (time, how.clone());
                    }
                }
                // Now and then the slower place gets a try.
                wrong_at_the_end = wrong_at_the_end.max(last);
            }
        }
    }
    for ((time, how), what) in worst.iter().zip(["for these lists", "in all"]) {
        eprintln!("{:.1} ms more {what}: {how}", time / 1e6);
    }
    assert!(worst.iter().all(|(time, _)| *time < MOST));
    assert!(wrong_at_the_end <= 1, "{wrong_at_the_end} of the last 10");
    end();
}

/// A list is longer than the longest piece that a card may get. That such a piece can't get longer doesn't mean that a card without a clock is slow.
#[test]
fn the_longest_piece_is_no_sign_of_a_slow_card() {
    const ITEMS: usize = 5_000_000;
    SPEED.set((6.0, 6.0));
    NOW.set(Some(1e9));
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    fate.is_silent.set(true);
    let mut compute = compute(&fate);
    compute.threads(12);
    // The card could already have saved enough to be tried.
    let mut cost = Cost::remembered(6.0, 1.0, 0.0);
    cost.saved[0] = 1e9;
    compute.costs.set(kernel.key, cost);
    let list = compute.list(1, vec![5; ITEMS]);
    let args = vec![Arg::Each(list), Arg::Same(Rc::new([NEVER]))];
    let job = compute.over(&kernel, args).unwrap();
    compute.wait(job).unwrap();
    let pieces: Vec<usize> = fate.pieces.borrow().iter().map(|piece| piece.0).collect();
    assert_eq!(pieces.iter().sum::<usize>(), ITEMS, "{pieces:?}");
    end();
}

/// After a loss, what was measured is still that of the card that is gone.
#[test]
fn costs_belong_to_the_card_that_showed_them() {
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    let mut compute = compute(&fate);
    let cost = Cost::remembered(10.0, 1.0, 0.5);
    compute.costs.set(kernel.key, cost);
    assert_eq!(compute.card_name().as_deref(), Some("made up"));
    let memory = compute.memory();
    compute.lose();
    assert_eq!(compute.memory(), memory);
    // It comes back.
    assert_eq!(compute.card_name().as_deref(), Some("made up"));
    assert_eq!(compute.costs.get(kernel.key), cost);
    compute.lose();
    fate.name.set("another");
    assert_eq!(compute.card_name().as_deref(), Some("another"));
    assert_eq!(compute.costs, crate::costs::Costs::default());
}

/// A card that doesn't take a kernel is asked for that once, and for nothing else.
#[test]
fn a_kernel_that_was_refused_needs_no_room() {
    let (fate, kernel) = (Rc::new(Fate::default()), kernel());
    fate.refused_at.set(Some(1));
    let mut compute = compute(&fate);
    compute.only(Some(Place::Card));
    for _ in 0..3 {
        let result = chain(&mut compute, &kernel, &[NEVER], true);
        assert_eq!(result, Ok(expected(1)));
        assert_eq!(fate.calls.get(), 1);
    }
}

/// A kernel only for the processor. Its items take as many nanoseconds of the made-up time as they say.
fn taking() -> Rc<Kernel> {
    Kernel::new(Shader::none(1), |items, columns, _| {
        let &[Column::Each(times)] = columns else {
            panic!("other arguments");
        };
        items.for_each(|i| pass(f64::from(times[i])));
        Ok(())
    })
}

/// How long a program waits for one call of `poll` at most, in milliseconds, if so many items take so long each.
fn longest_poll(compute: &mut Compute, kernel: &Rc<Kernel>, items: usize, each: u32) -> f64 {
    let list = compute.list(1, vec![each; items]);
    let mut job = compute.over(kernel, vec![Arg::Each(list)]).unwrap();
    let mut longest = 0.0;
    loop {
        let before = crate::clock();
        let is_done = compute.poll(&mut job).unwrap().is_some();
        longest = f64::max(longest, crate::clock() - before);
        if is_done {
            return longest / 1e6;
        }
    }
}

/// The items of a list may take much longer than those of the one before, because of what is in it. Nobody waits for more than one of them if each
/// takes longer than a piece should.
#[test]
fn the_processor_is_never_busy_for_long() {
    NOW.set(Some(1e9));
    let mut compute = compute(&Rc::new(Fate::default()));
    compute.threads(1);
    let longest = longest_poll(&mut compute, &taking(), 100, 50_000_000);
    assert!(longest < 50.1, "{longest} ms, the first list of a kernel");
    for (cheap, dear) in [(20, 200_000), (1, 1_000_000), (1000, 3000)] {
        let kernel = taking();
        for list in 0..4 {
            for (items, each) in [(300_000, cheap), (3000, dear)] {
                let longest = longest_poll(&mut compute, &kernel, items, each);
                assert!(longest < 6.4, "{longest} ms, list {list}: {each} ns");
            }
        }
    }
    NOW.set(None);
}

/// Nothing tells kernels without a shader apart but themselves.
#[test]
fn kernels_without_a_shader_have_their_own_costs() {
    NOW.set(Some(1e9));
    let mut compute = compute(&Rc::new(Fate::default()));
    compute.threads(1);
    let [cheap, dear] = [taking(), taking()];
    longest_poll(&mut compute, &cheap, 1_000_000, 1);
    longest_poll(&mut compute, &dear, 10, 1_000_000);
    let costs = [&cheap, &dear].map(|kernel| compute.costs.get(kernel.key).one.known);
    assert_eq!(costs, [1.0, 1e6]);
    // They get other numbers when the program runs again.
    assert!(compute.card_name().is_some());
    assert_eq!(compute.memory(), "made up\n");
    NOW.set(None);
}

/// How many items the lists have that take half a second of a made-up time on the card.
const MANY: usize = 200_000;
const EACH: f64 = 2400.0;

/// Runs the kernel for a long list, for a program that asks again after so many nanoseconds, or that waits if that is nothing. How long the longest
/// piece took, and all of it, in milliseconds.
fn long_list(fate: &Fate, compute: &mut Compute, kernel: &Rc<Kernel>, rest: f64) -> (f64, f64) {
    long_list_with(fate, compute, kernel, rest, NEVER)
}

/// The same with another number for all items.
fn long_list_with(
    fate: &Fate,
    compute: &mut Compute,
    kernel: &Rc<Kernel>,
    rest: f64,
    same: u32,
) -> (f64, f64) {
    NOW.set(Some(1e9));
    fate.busy.set(0.0);
    fate.pieces.borrow_mut().clear();
    let list = compute.list(1, vec![5; MANY]);
    let args = vec![Arg::Each(list), Arg::Same(Rc::new([same]))];
    let mut job = compute.over(kernel, args).unwrap();
    if rest == 0.0 {
        compute.wait(job).unwrap();
    } else {
        while compute.poll(&mut job).unwrap().is_none() {
            pass(rest);
        }
    }
    let all = NOW.replace(None).unwrap() - 1e9;
    (fate.longest(), all / 1e6)
}

/// How often programs ask, in nanoseconds: they wait, do nothing else, paint 240, 144, 60 or 30 pictures in a second, or are slow.
const RESTS: [f64; 8] = [0.0, 2e4, 1e6, 4e6, 7e6, 16.7e6, 33.3e6, 100e6];

/// A card that says how long it works gets pieces of 6 ms, however often it is asked.
#[test]
fn a_card_is_never_busy_for_long() {
    for rest in RESTS {
        let fate = Rc::new(Fate::default());
        fate.each.set(EACH);
        let (mut compute, kernel) = (compute(&fate), kernel());
        compute.only(Some(Place::Card));
        for _ in 0..2 {
            let (longest, all) = long_list(&fate, &mut compute, &kernel, rest);
            assert!(longest < 6.2, "{longest} ms, asked every {rest} ns");
            // Two pieces for each look.
            let least = (480.0 * rest / 12e6).max(480.0);
            assert!(all < least * 1.2, "{all} ms, asked every {rest} ns");
        }
        // Another list, with items that take four times as long.
        fate.each.set(EACH * 4.0);
        let (longest, _) = long_list(&fate, &mut compute, &kernel, rest);
        assert!(longest < 6.2, "{longest} ms, asked every {rest} ns");
    }
}

/// If a card doesn't say how long it works, its pieces are longer, but never much, and a program that asks 30 times in a second gets the result
/// about as soon.
#[test]
fn a_card_without_a_clock_is_never_busy_for_long() {
    for rest in RESTS {
        let fate = Rc::new(Fate::default());
        fate.each.set(EACH);
        fate.is_silent.set(true);
        let (mut compute, kernel) = (compute(&fate), kernel());
        compute.only(Some(Place::Card));
        for _ in 0..2 {
            let (longest, all) = long_list(&fate, &mut compute, &kernel, rest);
            assert!(longest < 24.2, "{longest} ms, asked every {rest} ns");
            let least = (480.0 * rest / 12e6).max(480.0);
            assert!(
                all < least * 1.4 || rest > 50e6,
                "{all} ms, asked every {rest} ns"
            );
        }
        // Whoever asks more rarely never finds out, and is better off without such a card.
        if rest > 50e6 {
            compute.only(None);
            let one = EACH * 10.0;
            let cost = Cost::remembered(one, one / 8.0, 0.0);
            compute.costs.set(kernel.key, cost);
            fate.runs.set(0);
            let _ = long_list(&fate, &mut compute, &kernel, rest);
            assert!(fate.runs.get() < 5, "{}", fate.runs.get());
        }
    }
}

/// Whatever was remembered, a card gets a small piece first, and larger ones only after that shows how long it took.
#[test]
fn a_wrong_memory_makes_no_piece_longer() {
    let kernel = kernel();
    for is_silent in [false, true] {
        for rest in RESTS {
            for memory in ["1 1 1", "1000 200 1", "1 1 1000000000"] {
                let fate = Rc::new(Fate::default());
                fate.each.set(EACH);
                fate.is_silent.set(is_silent);
                let mut compute = compute(&fate);
                compute.only(Some(Place::Card));
                compute.remember(&format!("made up\n{:016x} {memory}\n", kernel.key));
                assert!(compute.costs.get(kernel.key).one.known > 0.0);
                let (longest, _) = long_list(&fate, &mut compute, &kernel, rest);
                let limit = if is_silent { 24.2 } else { 6.2 };
                assert!(
                    longest < limit,
                    "{longest} ms, {memory}, asked every {rest} ns"
                );
            }
        }
    }
}

/// A card that does many items at the same time needs as long for a few of them as for one. Its first pieces are small, and that they take long
/// doesn't mean that it is slow, or that its pieces have to stay small. The same for items that take longer than a piece should.
#[test]
fn a_card_that_does_many_items_at_once_gets_many() {
    const WIDTH: usize = 5000;
    for (item, is_silent) in [(0.7, false), (0.7, true), (10.0, false), (10.0, true)] {
        for rest in RESTS.into_iter().filter(|rest| *rest < 50e6) {
            let fate = Rc::new(Fate::default());
            fate.width.set(WIDTH);
            fate.each.set(item * 1e6 / WIDTH as f64);
            fate.is_silent.set(is_silent);
            let (mut compute, kernel) = (compute(&fate), kernel());
            // Whether it stays there is up to `Compute`.
            compute.threads(12);
            let each = fate.each.get();
            let cost = Cost::remembered(each * 100.0, each * 10.0, 0.0);
            compute.costs.set(kernel.key, cost);
            for _ in 0..2 {
                let (longest, all) = long_list(&fate, &mut compute, &kernel, rest);
                let how = format!("{item} ms, silent: {is_silent}, asked every {rest} ns");
                assert_eq!(compute.reports(), [""; 0], "{how}");
                let items: usize = fate.pieces.borrow().iter().map(|(items, _)| items).sum();
                assert_eq!(MANY, items, "{how}");
                let most = if is_silent {
                    24.2
                } else {
                    item.max(4.1) * 1.52
                };
                assert!(longest < most, "{longest} ms, {how}");
                let least = item * (MANY / WIDTH) as f64;
                let limit = least * 1.7 + 20.0 * rest / 1e6;
                assert!(all < limit, "{all} ms, {how}");
            }
        }
    }
}

/// A picture with a part that takes 25 times as long as the rest. Nobody can know that before, but only the two pieces that are on their way then take
/// too long, and the next one if the first of them had items of both kinds.
#[test]
fn expensive_items_make_few_long_pieces() {
    let fate = Rc::new(Fate::default());
    fate.each.set(200.0);
    fate.dear.replace((MANY / 4..MANY, 25.0));
    let (mut compute, kernel) = (compute(&fate), kernel());
    compute.only(Some(Place::Card));
    for _ in 0..3 {
        long_list(&fate, &mut compute, &kernel, 0.0);
        let pieces = fate.pieces.borrow();
        let long = pieces.iter().filter(|(_, time)| *time > 9e6).count();
        assert!(long <= 3, "{pieces:?}");
    }
}

/// A number for all items may say how often something is done for each. If it is a thousand times as large, a piece is not a thousand times as long.
#[test]
fn a_larger_number_makes_no_piece_longer() {
    for is_silent in [false, true] {
        for rest in RESTS {
            let fate = Rc::new(Fate::default());
            fate.is_silent.set(is_silent);
            let (mut compute, kernel) = (compute(&fate), kernel());
            compute.only(Some(Place::Card));
            for times in [1000, 1_000_000, 1000, 1_000_000] {
                fate.each.set(EACH * f64::from(times) / 1e6);
                let (longest, _) = long_list_with(&fate, &mut compute, &kernel, rest, times);
                let most = if is_silent { 24.2 } else { 6.2 };
                assert!(
                    longest < most,
                    "{longest} ms for {times}, asked every {rest} ns"
                );
            }
            // One that changes a little, like a time, is no reason to begin with small pieces again.
            long_list_with(&fate, &mut compute, &kernel, rest, 1_100_000);
            let first = fate.pieces.borrow()[0].0;
            assert!(
                first > 64 || is_silent,
                "{first} items, asked every {rest} ns"
            );
        }
    }
}

/// Short lists say nothing about long ones, because the card does many items at the same time. Each goes where it is faster, whatever was before it.
#[test]
fn short_and_long_lists_go_where_they_are_faster() {
    // Many items take 8 µs together, or 0.7 ms.
    for each in [1.0, 140.0] {
        let fate = Rc::new(Fate::default());
        fate.width.set(5000);
        fate.each.set(each);
        let (mut compute, kernel) = (compute(&fate), kernel());
        compute.threads(12);
        let cost = Cost::remembered(each * 100.0, each * 10.0, 0.0);
        compute.costs.set(kernel.key, cost);
        SPEED.set((each * 100.0, 10.0));
        let short = |compute: &mut Compute, place| {
            NOW.set(Some(1e9));
            fate.busy.set(0.0);
            compute.only(place);
            let list = compute.list(1, vec![5; 150]);
            let args = vec![Arg::Each(list), Arg::Same(Rc::new([NEVER]))];
            let job = compute.over(&kernel, args).unwrap();
            let runs = fate.runs.get();
            compute.wait(job).unwrap();
            compute.only(None);
            fate.runs.get() > runs
        };
        for _ in 0..3 {
            for _ in 0..200 {
                assert!(short(&mut compute, Some(Place::Card)));
            }
            long_list(&fate, &mut compute, &kernel, 0.0);
            let items: usize = fate.pieces.borrow().iter().map(|(items, _)| items).sum();
            assert_eq!(items, MANY, "{each}, {:?}", compute.costs.get(kernel.key));
            // The processor needs 0.27 ms at most.
            assert!(!short(&mut compute, None), "{each}");
        }
        NOW.set(None);
    }
}

/// A small list that is only on the card is computed there, because bringing it here takes as long. One that is here stays here.
#[test]
fn small_lists_stay_where_they_are() {
    let fate = Rc::new(Fate::default());
    let (mut compute, kernel) = (compute(&fate), kernel());
    let run = |compute: &mut Compute, data: Data, place| {
        compute.only(place);
        let args = vec![Arg::Each(data), Arg::Same(Rc::new([NEVER]))];
        let job = compute.over(&kernel, args).unwrap();
        let runs = fate.runs.get();
        (compute.wait(job).unwrap(), fate.runs.get() > runs)
    };
    let here = compute.list(1, inputs());
    let (there, _) = run(&mut compute, here.clone(), Some(Place::Card));
    let cost = Cost::remembered(5.0, 0.0, 1.0);
    compute.costs.set(kernel.key, cost);
    let (data, is_there) = run(&mut compute, there, None);
    assert!(is_there && fate.read.get() == 0);
    assert_eq!(compute.read(&data).unwrap()[..], expected(2));
    // Now it is in both places.
    for data in [here, data] {
        assert!(!run(&mut compute, data, None).1);
    }
}
