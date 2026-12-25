//! A kernel on its way through a list.

use std::collections::VecDeque;
use std::rc::Rc;

use crate::card::{Buffer, Run, Ticket, Trouble};
use crate::costs::{Choice, Cost, Load, Time};
use crate::data::{Data, Recipe, State, Trash, Waste};
use crate::pace::{GLANCE, Looks, PIECE, Pace};
use crate::processor::{Column, WORTH_THREADS, compute};
use crate::{Arg, Compute, Error, Kernel, Place, clock};

/// The most items that every card can start at once, in whole rows of textures and in whole groups.
const MOST_AT_ONCE: usize = 2047 * 2048;
/// How many pieces a card has at once, so that it doesn't wait for the next one.
const AT_ONCE: usize = 2;
/// After so many kernels in a row, a result is brought here, so that not everything since the beginning has to run again if the card is lost, and
/// nobody has to keep it for that.
const DEEP: u32 = 32;
/// The last three bits of the reason when an item is too long for a card: `mosaic_shader::Stop::TooLong`.
const TOO_LONG: u32 = 7;
/// How long the first items of a list should take that show whether they are like those of the last list, in nanoseconds.
const FIRST: f64 = 2000.0;
/// What the clock doesn't notice, in nanoseconds. Browsers round to a tenth of a millisecond.
const TICK: f64 = if cfg!(target_arch = "wasm32") {
    100_000.0
} else {
    0.0
};

/// A kernel that runs for the items of lists: see [`Compute::over`]. Nothing happens but in [`Compute::poll`] and [`Compute::wait`].
///
/// If it goes away before it is done, the rest isn't computed.
pub struct Job {
    kernel: Rc<Kernel>,
    args: Vec<Arg>,
    items: usize,
    phase: Phase,
    /// Whether this can be done on a card, as far as is known.
    card: bool,
    /// How many nanoseconds the card could have saved at most, if it doesn't get this list.
    saves: f64,
    trash: Trash,
}

enum Phase {
    Start,
    Here {
        next: usize,
        words: Vec<u32>,
        /// How many times as long the last items took as is known of this kernel.
        times: f64,
    },
    There(Flight),
    /// The card says that this item stopped.
    Stopped(usize, u32),
    /// The result has to come here.
    Bring(Data),
    Done,
}

/// The work on a card.
struct Flight {
    card: u64,
    /// Room for the result, until that becomes a list.
    out: Option<Buffer>,
    /// The first item that isn't on its way, and how many there are.
    next: usize,
    items: usize,
    /// What is on its way: how many items each has, and when it was started.
    pieces: VecDeque<(Ticket, usize, f64)>,
    looks: Looks,
    pace: Pace,
    /// How long the next piece should take, in nanoseconds.
    wish: f64,
    /// How long the processor would have taken for what was left when the card got the list.
    here: f64,
    trash: Trash,
}

impl Flight {
    /// The card took a time between these two for so many items. It can't do fewer than `step`.
    fn learn(&mut self, cost: &mut Cost, items: usize, step: usize, least: f64, most: f64) {
        if self.next == self.items && self.pieces.is_empty() {
            self.pace.learn_last(items, items <= step, least, most);
        } else {
            self.pace.learn(items, items <= step, least, most);
        }
        // The next items may be more expensive, so pieces get longer in steps.
        self.wish = (most * 8.0).clamp(GLANCE, PIECE);
        if items <= step {
            return;
        }
        // What each item costs beyond the smallest piece. If that is hardly anything, it is only clear that it isn't more.
        let [start, limit] = [self.pace.start, self.pace.limit].map(|time| time.guess());
        let beyond = (items - step) as f64;
        let least = if least < 1.25 * limit {
            0.0
        } else {
            least - limit
        };
        let most = (most - start).max(limit / 4.0);
        cost.there(least / beyond, most / beyond);
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        let mut trash = self.trash.borrow_mut();
        let tickets = self.pieces.drain(..);
        trash.extend(tickets.map(|(ticket, ..)| (self.card, Waste::Answer(ticket))));
        trash.extend(self.out.map(|out| (self.card, Waste::Memory(out))));
    }
}

impl Job {
    pub(crate) fn new(
        kernel: Rc<Kernel>,
        args: Vec<Arg>,
        items: usize,
        card: bool,
        trash: &Trash,
    ) -> Self {
        // No card has a buffer of nothing.
        let is_empty = |arg: &Arg| matches!(arg, Arg::Whole(data) if data.is_empty());
        Self {
            card: card && !args.iter().any(is_empty),
            kernel,
            args,
            items,
            phase: Phase::Start,
            saves: 0.0,
            trash: trash.clone(),
        }
    }

    /// Whether it belongs to the `Compute` with this trash.
    pub(crate) fn is_of(&self, trash: &Trash) -> bool {
        Rc::ptr_eq(&self.trash, trash)
    }

    /// Whether it has given its result, or said why there is none.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Done)
    }

    /// Where it is being computed.
    pub fn place(&self) -> Place {
        match self.phase {
            Phase::There(_) | Phase::Bring(_) => Place::Card,
            _ => Place::Processor,
        }
    }

    fn lists(&self) -> impl Iterator<Item = &Data> {
        self.args.iter().filter_map(|arg| match arg {
            Arg::Each(data) | Arg::Whole(data) => Some(data),
            Arg::Same(_) => None,
        })
    }

    /// Does the next piece of the work. The result, or nothing if there is more to do.
    pub(crate) fn step(&mut self, all: &mut Compute, wait: bool) -> Result<Option<Data>, Error> {
        let began = clock();
        loop {
            match &mut self.phase {
                Phase::Start => {
                    if self.items == 0 {
                        self.phase = Phase::Done;
                        let none = State {
                            here: Some(Rc::new([])),
                            ..State::default()
                        };
                        return Ok(Some(Data::new(
                            self.kernel.shader.result,
                            0,
                            none,
                            &self.trash,
                        )));
                    }
                    if !self.try_card(all, self.items, wait)? {
                        self.go_here();
                    }
                }
                Phase::Here { .. } => {
                    for data in self.lists() {
                        if !all.bring(data.node(), wait)? {
                            return Ok(None);
                        }
                    }
                    let left = self.compute_here(all)?;
                    if let Some(data) = left.0 {
                        self.phase = Phase::Done;
                        return Ok(Some(data));
                    }
                    if self.try_card(all, left.1, wait)? {
                        continue;
                    }
                    // The first pieces of a kernel are short, because they only show how long it takes, so they don't wait for the next call. But one item
                    // may already take longer than a piece should.
                    let is_known = all
                        .costs
                        .get(self.kernel.key)
                        .is_measured(left.1, all.threads);
                    if !wait && (is_known || clock() - began > PIECE) {
                        return Ok(None);
                    }
                }
                Phase::There(flight) => {
                    if flight.card != all.generation {
                        self.fall_back();
                        continue;
                    }
                    match self.compute_there(all, wait) {
                        Ok(true) => {}
                        Ok(false) => return Ok(None),
                        Err(trouble) => {
                            all.trouble(trouble);
                            self.fall_back();
                        }
                    }
                    if let Phase::Done = self.phase {
                        return Ok(self.args.pop().and_then(|arg| match arg {
                            Arg::Each(data) => Some(data),
                            Arg::Same(_) | Arg::Whole(_) => None,
                        }));
                    }
                }
                Phase::Stopped(at, why) => {
                    let (at, why) = (*at, *why);
                    for data in self.lists() {
                        if !all.bring(data.node(), wait)? {
                            return Ok(None);
                        }
                    }
                    // The processor says it in its own way, so nobody has to know that a card was asked.
                    let stop = with_columns(&self.args, |columns| {
                        let mut out = vec![0; self.kernel.shader.result];
                        (self.kernel.reference)(at..at + 1, columns, &mut out)
                    });
                    let Err((at, code)) = stop else {
                        // The card has 32 bits for numbers with a point, and rounds in another way. What the processor gives is right.
                        all.report(format!("only the card stopped: item {at}, reason {why}"));
                        self.kernel.is_unfit.set(true);
                        self.fall_back();
                        continue;
                    };
                    self.phase = Phase::Done;
                    return Err(Error::Stopped { at, code });
                }
                Phase::Bring(data) => {
                    let data = data.clone();
                    if !all.bring(data.node(), wait)? {
                        return Ok(None);
                    }
                    self.phase = Phase::Done;
                    return Ok(Some(data));
                }
                Phase::Done => return Ok(None),
            }
        }
    }

    fn go_here(&mut self) {
        self.phase = Phase::Here {
            next: 0,
            words: vec![0; self.items * self.kernel.shader.result],
            times: 1.0,
        };
    }

    /// The card can't do it, or not any more.
    fn fall_back(&mut self) {
        self.card = false;
        self.go_here();
    }

    /// Goes to the card if that is possible and better for the items that are left.
    fn try_card(&mut self, all: &mut Compute, left: usize, wait: bool) -> Result<bool, Error> {
        let forced = all.only == Some(Place::Card);
        let is_software = all.card.as_ref().is_some_and(|card| card.is_software());
        if !self.card || all.only == Some(Place::Processor) || is_software && !forced {
            return Ok(false);
        }
        let key = self.kernel.key;
        let mut cost = all.costs.get(key);
        let mut load = Load {
            items: self.items,
            from_card: self.items * self.kernel.shader.result,
            ..Load::default()
        };
        let mut lists = 0;
        for data in self.lists() {
            lists += 1;
            let words = data.words() * data.len();
            let state = data.node().state.borrow();
            let there = state.there.is_some_and(|(card, _)| card == all.generation);
            load.to_card += if there { 0 } else { words };
            load.to_processor += if state.here.is_some() { 0 } else { words };
        }
        if lists > 0 && load.to_card == 0 {
            // Probably more follows there.
            load.from_card = 0;
        }
        let mut here = f64::INFINITY;
        if !forced {
            // Whatever the card does, it isn't worth asking for so little, unless something has to come from there first.
            let time = cost.processor(left, all.threads);
            if time < WORTH_THREADS / 2.0 && load.to_processor == 0 {
                return Ok(false);
            }
            let latency = all.card.as_ref().map_or(0.0, |card| card.latency());
            let (start, preparing) = match all.pace(key) {
                Some(pace) => (pace.start, 0.0),
                None => (Time::default(), all.preparing),
            };
            match cost.choose(&load, time, latency, start, preparing) {
                Choice::Card(time) => here = time,
                Choice::Here(saves) => {
                    self.saves = self.saves.max(saves);
                    all.costs.set(key, cost);
                    return Ok(false);
                }
            }
        }
        if all.card.is_none() {
            if all.latency().is_none() {
                // It may still be found.
                self.card = all.tries > 0;
                return Ok(false);
            }
            // Now it is clear which card there is, and what is known about it.
            return self.try_card(all, left, wait);
        }
        // A card that can't have the kernel needs no room for its result.
        if let Err(trouble) = all.program(&self.kernel) {
            all.trouble(trouble);
            self.card = false;
            return Ok(false);
        }
        // Lists that a lost card had come first. This can't be in the middle of something, because then they would be here.
        for data in self.lists() {
            if !all.settle(data.node(), wait)? {
                return Ok(false);
            }
        }
        match all.room(self.items, self.kernel.shader.result) {
            Ok((card, out)) => {
                let mut pace = all.pace(key).cloned().unwrap_or_default();
                pace.next(same(&self.args));
                all.costs.set(key, cost);
                self.saves = 0.0;
                self.phase = Phase::There(Flight {
                    card,
                    out: Some(out),
                    next: 0,
                    items: self.items,
                    pieces: VecDeque::new(),
                    looks: Looks::default(),
                    pace,
                    // The items may take longer than those of the last lists.
                    wish: PIECE / 4.0,
                    here,
                    trash: self.trash.clone(),
                });
                Ok(true)
            }
            Err(trouble) => {
                all.trouble(trouble);
                self.card = false;
                Ok(false)
            }
        }
    }

    /// Computes items on the processor for a few milliseconds: the result if these were the last ones, and otherwise how many are left.
    fn compute_here(&mut self, all: &mut Compute) -> Result<(Option<Data>, usize), Error> {
        let Phase::Here { next, words, times } = &mut self.phase else {
            return Ok((None, 0));
        };
        let result = self.kernel.shader.result;
        let mut cost = all.costs.get(self.kernel.key);
        // When the last piece ended.
        let start = clock();
        let mut before = start;
        let done: Result<(), (usize, u32)> = with_columns(&self.args, |columns| {
            // Pieces that only show how long the items take are so short that a long one follows at once.
            while *next < self.items && before - start < GLANCE {
                let left = self.items - *next;
                let (count, threads) = share(&cost, *times, *next, left, all.threads);
                let count = count.clamp(1, left);
                let out = &mut words[*next * result..][..count * result];
                let items = *next..*next + count;
                compute(&*self.kernel.reference, items, columns, out, threads)?;
                let now = clock();
                let time = now - before;
                before = now;
                cost.here(count, threads, time);
                *times = if cost.one.known == 0.0 {
                    1.0
                } else {
                    time.max(TICK) / cost.piece(count, threads)
                };
                *next += count;
            }
            Ok(())
        });
        if let Err((at, code)) = done {
            self.phase = Phase::Done;
            return Err(Error::Stopped { at, code });
        }
        let left = self.items - *next;
        if left == 0 {
            cost.saved[0] += self.saves;
        }
        all.costs.set(self.kernel.key, cost);
        if left > 0 {
            return Ok((None, left));
        }
        let state = State {
            here: Some(std::mem::take(words).into()),
            ..State::default()
        };
        Ok((Some(Data::new(result, self.items, state, &self.trash)), 0))
    }

    /// Goes on with the work on the card. `false` if it isn't ready for more. Afterwards the job is in another phase if all is done.
    fn compute_there(&mut self, all: &mut Compute, wait: bool) -> Result<bool, Trouble> {
        let Phase::There(flight) = &mut self.phase else {
            return Ok(true);
        };
        let kernel = &self.kernel;
        let key = kernel.key;
        let mut cost = all.costs.get(key);
        let step = all.card()?.step();
        // What is done: how many items the last piece had, and how many pieces and items there were without a word about their time.
        let on_its_way = flight.pieces.len();
        let mut is_full = false;
        let (mut last, mut silent) = (0, (0, 0));
        // When the last of them was seen to be done, and when the next one wasn't.
        let (mut done, mut not_done) = (0.0, None);
        while let Some((ticket, count, _)) = flight.pieces.front().copied() {
            is_full = flight.pieces.len() == AT_ONCE || flight.next == self.items;
            let mut look = clock();
            let mut answer = all.card()?.answer(ticket, false)?;
            if answer.is_none() && wait && is_full {
                answer = all.card()?.answer(ticket, true)?;
                look = clock();
                if answer.is_some() {
                    flight.looks.not_done(look);
                }
            }
            let Some(answer) = answer else {
                not_done = Some(look);
                break;
            };
            done = clock();
            flight.pieces.pop_front();
            is_full = false;
            last = count;
            if let Some(at) = answer.stopped {
                // Those before it are done, and so are all pieces before.
                let why = answer.words.first().copied().unwrap_or(0);
                if why & 7 == TOO_LONG {
                    // Of the items on the processor, the first one that stops is the right one, too.
                    self.kernel.is_unfit.set(true);
                    self.fall_back();
                } else {
                    self.phase = Phase::Stopped(at, why);
                }
                return Ok(true);
            }
            match answer.time {
                Some(time) => flight.learn(&mut cost, count, step, time, time),
                None => silent = (silent.0 + 1, silent.1 + count),
            }
        }
        let pieces = on_its_way - flight.pieces.len();
        let mut longest = 0.0;
        if pieces > 0 {
            let next = flight.pieces.front().map_or(0.0, |(.., start)| *start);
            let (least, most) = flight.looks.done(done, next);
            // If there were several, nobody knows more than how long they took on average.
            let [least, most] = [least, most].map(|time| time / pieces as f64);
            longest = most;
            if silent.0 == pieces {
                flight.learn(&mut cost, silent.1 / pieces, step, least, most);
            }
            all.costs.set(key, cost);
            if let Some(known) = all.pace(key) {
                *known = flight.pace.clone();
            }
        }
        if let Some(look) = not_done {
            flight.looks.not_done(look);
        }
        if is_full {
            return Ok(false);
        }
        if flight.next == self.items {
            if !flight.pieces.is_empty() {
                return Ok(true);
            }
            let recipe = Recipe::new(kernel, &self.args);
            let state = State {
                there: flight.out.take().map(|out| (flight.card, out)),
                depth: recipe.depth(),
                recipe: Some(Rc::new(recipe)),
                ..State::default()
            };
            let depth = state.depth;
            let data = Data::new(kernel.shader.result, self.items, state, &self.trash);
            if depth >= DEEP {
                self.phase = Phase::Bring(data);
            } else {
                self.phase = Phase::Done;
                self.args.clear();
                self.args.push(Arg::Each(data));
            }
            return Ok(true);
        }
        // The next piece. The first two of a kernel are the least that a card can do, whatever was remembered of an earlier run of the program. Something
        // else may make one of them take longer, but hardly both.
        let is_first = flight.pace.limit.known == 0.0 && flight.next < 2 * step;
        let steps = if is_first {
            1
        } else {
            flight.pace.items(flight.wish).div_ceil(step)
        };
        let most = steps.saturating_mul(step).clamp(step, MOST_AT_ONCE);
        let left = self.items - flight.next;
        let count = most.min(left);
        if all.only.is_none() && cost.one.known > 0.0 {
            // Small pieces say nothing about the rest, because a few items may take as long as many. After the first larger one, that is a guess, but going on
            // costs more than another try later.
            let rest = flight.pace.start.guess() + left as f64 * cost.card.guess();
            let is_slow = last > step && rest > flight.here;
            // Somebody looks so rarely at a card without a clock that pieces can't get longer, and the processor does more in the same time. That needs two
            // measurements: something else may have made the first piece long, or it takes as long as many more items do.
            let is_stuck = flight.pace.limit.known > 0.0
                && silent.0 > 0
                && most <= last
                && cost.processor(most, all.threads) < longest.min(PIECE);
            if is_slow || is_stuck {
                // Nothing is wrong with the card, so nobody has to be told.
                self.fall_back();
                return Ok(true);
            }
        }
        let Some(out) = flight.out else {
            return Err(Trouble::Refused("there is no room for the result".into()));
        };
        let program = all.program(kernel)?;
        let mut numbers = vec![flight.next as u32, count as u32, 0, 0];
        numbers.extend(same(&self.args));
        numbers.resize(numbers.len().next_multiple_of(4), 0);
        let mut lists = Vec::new();
        for arg in &self.args {
            if let Arg::Each(data) | Arg::Whole(data) = arg {
                lists.push(all.send(data.node())?);
            }
        }
        let start = clock();
        if flight.pieces.is_empty() {
            flight.looks.start(start);
        }
        let ticket = all.card()?.run(&Run {
            program,
            shader: &kernel.shader,
            numbers: &numbers,
            lists: &lists,
            out,
        })?;
        flight.pieces.push_back((ticket, count, start));
        flight.next += count;
        Ok(true)
    }
}

/// How many items the processor computes next, and on how many threads, after `done` ones, the last of which took so many `times` as long as is known.
fn share(cost: &Cost, times: f64, done: usize, left: usize, threads: usize) -> (usize, usize) {
    let one = cost.one.known;
    if one == 0.0 {
        // As many again as there were, until it takes long enough to be measured.
        return (done, 1);
    }
    // The items of this list may take much longer than those of the last one. One shows whether each takes very long, and a few more how long they take.
    let few = FIRST / one;
    // If that was only a busy moment, the piece after the next one is as large as before.
    let times = times.max(1.0);
    let one = times * one;
    if done == 0 {
        (1, 1)
    } else if done == 1 && few > 1.0 {
        (few.min(PIECE / one) as usize, 1)
    } else if threads == 1 || one * (left as f64) < WORTH_THREADS {
        ((PIECE / one) as usize, 1)
    } else {
        // How much more all threads do is found out with short pieces.
        let time = if cost.many.known > 0.0 { PIECE } else { GLANCE };
        ((time / (times * cost.on_all(threads))) as usize, threads)
    }
}

/// The numbers that all items get: values, and how long the lists are that every item can read.
fn same(args: &[Arg]) -> Vec<u32> {
    let mut numbers = Vec::new();
    for arg in args {
        match arg {
            Arg::Each(_) => {}
            Arg::Same(words) => numbers.extend_from_slice(words),
            Arg::Whole(data) => numbers.push(data.len() as u32),
        }
    }
    numbers
}

/// Gives the arguments, which have to be here, as the processor takes them.
fn with_columns<T>(args: &[Arg], work: impl FnOnce(&[Column]) -> T) -> T {
    let here: Vec<(Rc<[u32]>, bool)> = args
        .iter()
        .map(|arg| match arg {
            Arg::Each(data) => (data.here().unwrap_or_default(), true),
            Arg::Same(words) => (words.clone(), false),
            Arg::Whole(data) => (data.here().unwrap_or_default(), false),
        })
        .collect();
    let columns: Vec<_> = here
        .iter()
        .map(|(words, each)| {
            if *each {
                Column::Each(words)
            } else {
                Column::Same(words)
            }
        })
        .collect();
    work(&columns)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If the items of a list take a thousand times as long as those of others, pieces have fewer by as much, and all threads work on them.
    #[test]
    fn expensive_lists_are_cut_into_smaller_pieces() {
        let cost = Cost::remembered(10.0, 1.0, 0.0);
        let long = 100_000_000;
        assert_eq!(share(&cost, 1.0, 0, long, 12), (1, 1));
        assert_eq!(share(&cost, 1.0, 1, long, 12), (200, 1));
        assert_eq!(share(&cost, 1e5, 1, long, 12), (6, 1));
        assert_eq!(share(&cost, 1.0, 1000, long, 12), (6_000_000, 12));
        assert_eq!(share(&cost, 0.5, 1000, long, 12), (6_000_000, 12));
        assert_eq!(share(&cost, 1.5, 1000, long, 12), (4_000_000, 12));
        assert_eq!(share(&cost, 1000.0, 1000, long, 12), (6000, 12));
        // Threads are worth it if the items that are left take long enough, and not because there are many.
        assert_eq!(share(&cost, 1.0, 1000, 30_000, 12), (600_000, 1));
        assert_eq!(share(&cost, 1000.0, 1000, 30_000, 12), (6000, 12));
        assert_eq!(share(&cost, 1000.0, 1000, 30, 12), (600, 1));
    }
}
