//! The thread of a player: it decodes ahead, so that the device never waits.
//!
//! What is decoded goes through three steps: the [`Past`], from which another speed or a short jump can begin at once; the
//! [`Line`], which changes speed and rate; and the [`Ring`], from which the mixer takes it, less than a second later.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use super::Frame;
use super::engine::Message;
use super::mix::{Command, Same};
use super::resample::Resampler;
use super::ring::Ring;
use super::stretch::Stretcher;
use super::track::{Heard, Mark, Problem, Shared, Track, What};
use crate::decode::Decoder;
use crate::threads::{Nothing, Receiver, Sender};

/// How many frames go through the line at once.
const PIECE: usize = 1024;
/// How many seconds of what was heard are kept.
const KEPT: f64 = 0.5;
/// How many frames at the end fade out, because some files stop in the middle of a wave.
const LAST: usize = 64;

/// What the feeder is asked to do. It ends when nobody can ask any more.
pub(super) enum Order {
    /// The device takes this many frames in a second.
    Rate(u32),
    Follow(Vec<Track>),
    Seek(Duration),
    Speed(f64),
    Run(bool),
    /// Wakes it, and is dropped when everything before is done and the mixer has been told.
    Look(Sender<()>),
}

/// A track that has begun.
#[derive(Clone)]
struct Begun {
    serial: u64,
    track: Track,
}

/// A track and its decoder.
struct Current {
    begun: Begun,
    decoder: Decoder,
}

impl Current {
    fn length(&self) -> Option<f64> {
        let info = self.decoder.info();
        info.frames
            .map(|frames| frames as f64 / f64::from(info.rate))
    }
}

/// A part of the past that comes from one track without a jump.
struct Part {
    /// The first frame in the past, counted from the beginning of time.
    at: u64,
    begun: Begun,
    /// The same frame in the track.
    frame: u64,
    rate: u32,
    length: Option<f64>,
}

/// What was decoded: a bit of what was heard, and what is still to come.
#[derive(Default)]
struct Past {
    /// How many frames are gone before the first.
    gone: u64,
    frames: VecDeque<Frame>,
    parts: VecDeque<Part>,
}

impl Past {
    fn end(&self) -> u64 {
        self.gone + self.frames.len() as u64
    }

    /// Forgets everything.
    fn clear(&mut self) {
        self.gone = self.end();
        self.frames.clear();
        self.parts.clear();
    }

    /// The part that has this frame.
    fn part(&self, frame: u64) -> Option<&Part> {
        self.parts.iter().rev().find(|part| part.at <= frame)
    }

    /// Where the second `at` of a track is, if it is here.
    fn find(&self, serial: u64, at: f64) -> Option<u64> {
        let found = self
            .parts
            .iter()
            .enumerate()
            .find(|(_, part)| part.begun.serial == serial);
        let (index, part) = found?;
        let end = self.parts.get(index + 1).map_or(self.end(), |next| next.at);
        let frame = (at * f64::from(part.rate)).round() as i64 - part.frame as i64;
        let place = part.at.checked_add_signed(frame)?;
        (part.at.max(self.gone)..end)
            .contains(&place)
            .then_some(place)
    }

    /// Forgets what comes before a frame.
    fn forget(&mut self, before: u64) {
        let count = before
            .saturating_sub(self.gone)
            .min(self.frames.len() as u64);
        self.frames.drain(..count as usize);
        self.gone += count;
        while self.parts.get(1).is_some_and(|next| next.at <= self.gone) {
            self.parts.pop_front();
        }
    }

    /// Forgets what comes from this frame on.
    fn cut(&mut self, from: u64) {
        self.frames
            .truncate(from.saturating_sub(self.gone) as usize);
        while self.parts.back().is_some_and(|part| part.at >= from) {
            self.parts.pop_back();
        }
    }
}

/// From the past into a ring, with another speed and another rate.
struct Line {
    ring: Arc<Ring>,
    /// The next frame of the past.
    next: u64,
    /// How many frames of the device a second has.
    to: u32,
    speed: f64,
    /// What is changed at the moment, from which rate, and where in the past and in the ring that began.
    from: u32,
    begin: u64,
    begin_out: u64,
    stretcher: Option<Stretcher>,
    resampler: Option<Resampler>,
    /// Between the two.
    middle: Vec<Frame>,
    /// Frames that the ring has no room for yet, and how many are before them.
    out: Vec<Frame>,
    written: u64,
    is_finished: bool,
}

impl Line {
    fn new(from: u32, to: u32, speed: f64, next: u64, is_beginning: bool) -> Self {
        Self {
            // Between 0.6 and 1.4 seconds.
            ring: Arc::new(Ring::new(to as usize * 3 / 5, is_beginning)),
            next,
            to,
            speed,
            from,
            begin: next,
            begin_out: 0,
            stretcher: Stretcher::new(from, speed),
            resampler: Resampler::new(from, to),
            middle: Vec::new(),
            out: Vec::new(),
            written: 0,
            is_finished: false,
        }
    }

    /// Where in the ring a frame of the past comes out.
    fn place(&self, frame: u64) -> u64 {
        let seconds = (frame - self.begin) as f64 / f64::from(self.from) / self.speed;
        self.begin_out + (seconds * f64::from(self.to)).round() as u64
    }

    fn push(&mut self, frames: &[Frame]) {
        self.next += frames.len() as u64;
        let frames = match &mut self.stretcher {
            Some(stretcher) => {
                self.middle.clear();
                stretcher.push(frames, &mut self.middle);
                &self.middle
            }
            None => frames,
        };
        match &mut self.resampler {
            Some(resampler) => resampler.push(frames, &mut self.out),
            None => self.out.extend(frames),
        }
    }

    /// Brings out everything that is still on the way.
    fn flush(&mut self) {
        self.middle.clear();
        if let Some(stretcher) = &mut self.stretcher {
            stretcher.finish(&mut self.middle);
        }
        match &mut self.resampler {
            Some(resampler) => {
                resampler.push(&self.middle, &mut self.out);
                resampler.finish(&mut self.out);
            }
            None => self.out.extend(&self.middle),
        }
    }

    /// Goes on with frames of another rate.
    fn change(&mut self, from: u32) {
        if from != self.from {
            self.flush();
            self.begin = self.next;
            self.begin_out = self.written + self.out.len() as u64;
            self.from = from;
            self.stretcher = Stretcher::new(from, self.speed);
            self.resampler = Resampler::new(from, self.to);
        }
    }

    /// Nothing comes after this.
    fn finish(&mut self) {
        self.flush();
        let count = self.out.len().min(LAST);
        let start = self.out.len() - count;
        for (i, frame) in self.out[start..].iter_mut().enumerate() {
            let level = (count - i) as f32 / LAST as f32;
            *frame = frame.map(|sample| sample * level.min(1.0));
        }
        self.is_finished = true;
        self.write();
    }

    /// Moves what there is room for into the ring.
    fn write(&mut self) {
        let last = if self.is_finished { 0 } else { LAST };
        let count = self
            .ring
            .write(&self.out[..self.out.len().saturating_sub(last)]);
        self.out.drain(..count);
        self.written += count as u64;
        if self.is_finished && self.out.is_empty() && !self.ring.is_complete() {
            self.ring.complete();
        }
    }

    /// Whether half of the ring is empty and something is left that belongs there.
    fn has_room(&self) -> bool {
        let is_done = self.is_finished && self.out.is_empty();
        !is_done && self.ring.filled() <= self.ring.size() / 2
    }
}

pub(super) struct Feeder {
    lane: u64,
    orders: Receiver<Order>,
    engine: Sender<Message>,
    shared: Arc<Shared>,
    /// What comes after the tracks that have begun.
    queue: VecDeque<Track>,
    current: Option<Current>,
    /// Where the next track begins, if not at its beginning.
    from: f64,
    /// The last one that has begun, whether it could be opened or not.
    last: Option<Begun>,
    /// Why nothing comes after it.
    problem: Option<Problem>,
    past: Past,
    line: Option<Line>,
    /// How many frames the device takes in a second, once that is known.
    rate: Option<u32>,
    speed: f64,
    is_running: bool,
    /// How many times it was told to run or to pause.
    runs: u64,
    /// Whether the ring is being filled without a stop, until there is no more room.
    is_filling: bool,
    serials: u64,
    /// How many places were asked for that aren't reached yet.
    jumps: usize,
    /// Those who wait until everything is done that they asked for.
    waiting: Vec<Sender<()>>,
}

impl Feeder {
    pub fn new(
        lane: u64,
        orders: Receiver<Order>,
        engine: Sender<Message>,
        shared: Arc<Shared>,
        track: Track,
        from: Duration,
        speed: f64,
    ) -> Self {
        Self {
            lane,
            orders,
            engine,
            shared,
            queue: [track].into(),
            current: None,
            from: from.as_secs_f64(),
            last: None,
            problem: None,
            past: Past::default(),
            line: None,
            rate: None,
            speed,
            is_running: true,
            runs: 0,
            is_filling: true,
            serials: 0,
            // The beginning.
            jumps: 1,
            waiting: Vec::new(),
        }
    }

    pub fn run(mut self) {
        loop {
            let mut wait = self.wait();
            loop {
                match self.orders.receive(wait) {
                    Ok(order) => self.obey(order),
                    Err(Nothing::Yet) => break,
                    Err(Nothing::Ever) => return,
                }
                wait = Some(Duration::ZERO);
            }
            // Half of the ring at once, and then a long sleep: to wake for each piece costs more than decoding it.
            if self.line.as_ref().is_some_and(Line::has_room) {
                self.is_filling = true;
            }
            if self.wait() == Some(Duration::ZERO) {
                self.work();
            }
            self.reach();
            self.shared.tell();
            self.rest();
            // Without a line, a jump or the first track is still on its way.
            if self.line.is_some() || self.wait() != Some(Duration::ZERO) {
                self.waiting.clear();
            }
        }
    }

    /// Says that all places are reached, once there is sound from the last one.
    fn reach(&mut self) {
        if self.line.is_some() {
            self.shared.jumped(std::mem::take(&mut self.jumps));
        }
    }

    /// After the end the device can be closed.
    fn rest(&mut self) {
        let is_over = self.line.as_ref().is_some_and(|line| line.ring.is_over());
        if self.is_running && is_over {
            let state = self.shared.state();
            if state.is_ended || state.problem.is_some() {
                self.is_running = false;
                self.engine.send(Message::Rest {
                    lane: self.lane,
                    runs: self.runs,
                });
            }
        }
    }

    /// How long there is nothing to do: nothing for ever.
    fn wait(&self) -> Option<Duration> {
        let line = match (&self.line, self.rate) {
            (Some(line), _) => line,
            // The first one is opened even before the device is.
            (None, None) if self.current.is_some() || self.problem.is_some() => return None,
            (None, _) => return Some(Duration::ZERO),
        };
        if line.has_room() || self.is_filling {
            return Some(Duration::ZERO);
        }
        if !self.is_running {
            return None;
        }
        // Until half of the ring is empty, or until another track is heard.
        let rate = f64::from(line.to);
        let change = self.shared.next_change();
        let empty = (!line.is_finished || !line.out.is_empty())
            .then(|| (line.ring.filled() as u64).saturating_sub(line.ring.size() as u64 / 2));
        let frames = [change, empty].into_iter().flatten().min()?;
        Some(Duration::from_secs_f64(frames as f64 / rate).max(Duration::from_millis(3)))
    }

    fn obey(&mut self, order: Order) {
        match order {
            Order::Rate(rate) => {
                if self.rate.replace(rate) != Some(rate) && self.line.is_some() {
                    self.restart();
                }
            }
            Order::Speed(speed) => {
                self.speed = speed;
                if self.line.is_some() {
                    self.restart();
                }
            }
            Order::Run(is_running) => {
                self.is_running = is_running;
                self.runs += 1;
                let state = self.shared.state();
                if is_running && self.line.is_some() {
                    if state.is_ended {
                        self.go(0.0);
                    } else if state.problem.is_some() {
                        self.go(state.position.as_secs_f64());
                    }
                }
            }
            Order::Seek(to) => {
                self.jumps += 1;
                self.go(to.as_secs_f64());
                self.reach();
            }
            Order::Follow(tracks) => self.follow(tracks),
            Order::Look(done) => self.waiting.push(done),
        }
    }

    /// The track that is heard now, or the one that will be first.
    fn heard(&self) -> Option<(Begun, Heard)> {
        let heard = self.shared.heard()?;
        let begun = |serial| {
            let parts = self.past.parts.iter().map(|part| &part.begun);
            parts
                .chain(&self.last)
                .find(|begun| begun.serial == serial)
                .cloned()
        };
        Some((begun(heard.serial)?, heard))
    }

    /// Changes what comes after the track that is heard now.
    fn follow(&mut self, tracks: Vec<Track>) {
        let mut tracks: VecDeque<Track> = tracks.into();
        let heard = self
            .heard()
            .map(|(begun, _)| begun.serial)
            .or(self.last.as_ref().map(|last| last.serial));
        let Some(heard) = heard else {
            // Not even the first one has begun.
            self.queue.truncate(1);
            self.queue.extend(tracks);
            return;
        };
        // Tracks that have begun already but aren't heard yet can stay if they are the same.
        let later: Vec<Begun> = {
            let mut later: Vec<Begun> = Vec::new();
            let parts = self.past.parts.iter().map(|part| &part.begun);
            for begun in parts.chain(&self.last).filter(|begun| begun.serial > heard) {
                if later.last().is_none_or(|last| last.serial != begun.serial) {
                    later.push(begun.clone());
                }
            }
            later
        };
        for begun in later {
            if tracks.front() == Some(&begun.track) {
                tracks.pop_front();
                continue;
            }
            // From here on, everything is another.
            let cut = self
                .past
                .parts
                .iter()
                .find(|part| part.begun.serial >= begun.serial)
                .map(|part| part.at);
            self.past.cut(cut.unwrap_or(self.past.end()));
            self.current = None;
            self.problem = None;
            self.queue = tracks;
            self.last = self.past.parts.back().map(|part| part.begun.clone());
            if self.line.is_some() {
                self.restart();
            }
            return;
        }
        self.queue = tracks;
        // Everything may be on its way to the mixer already, up to the end. Then it goes on if there is more now.
        if self.problem.is_none() && !self.queue.is_empty() {
            let is_over = self.shared.state().is_ended;
            if !is_over && self.line.as_ref().is_some_and(|line| line.is_finished) {
                self.restart();
            }
        }
    }

    /// Goes to a second of the track that is heard now.
    fn go(&mut self, to: f64) {
        let heard = self.heard().map(|(begun, _)| begun);
        let Some(begun) = heard.or(self.last.clone()) else {
            // The first one isn't open yet.
            self.from = to;
            return;
        };
        self.problem = None;
        if let Some(place) = self.past.find(begun.serial, to) {
            self.begin(place, None);
            return;
        }
        self.past.clear();
        let is_open = self
            .current
            .as_ref()
            .is_some_and(|current| current.begun.serial == begun.serial);
        if !is_open {
            // What has begun after it comes again later.
            if let Some(last) = self.last.take().filter(|last| last.serial != begun.serial) {
                self.queue.push_front(last.track);
            }
            self.queue.push_front(begun.track);
            self.current = None;
            self.from = to;
            self.line = None;
            self.is_filling = true;
            self.silence();
            return;
        }
        self.silence();
        self.jump(to);
        self.line = None;
        self.is_filling = true;
    }

    /// The old sound ends now, because the next may take a while.
    fn silence(&mut self) {
        if self.line.is_none() || self.current.is_some() && self.is_near() {
            return;
        }
        let command = Command::Ring {
            lane: self.lane,
            ring: Arc::new(Ring::new(1, false)),
            same: None,
        };
        self.engine.send(Message::Mix {
            lane: self.lane,
            command,
        });
        self.shared.leave();
    }

    /// Moves the decoder, and remembers where it is.
    fn jump(&mut self, to: f64) {
        let Some(current) = &mut self.current else {
            return;
        };
        let info = current.decoder.info();
        let frame = (to * f64::from(info.rate)).round() as u64;
        // If it fails, reading fails too, and says why.
        if frame != current.decoder.position() {
            let _ = current.decoder.seek(frame);
        }
        self.add_part();
    }

    /// From here on, the past comes from the decoder at its place.
    fn add_part(&mut self) {
        if let Some(current) = &self.current {
            self.past.parts.push_back(Part {
                at: self.past.end(),
                begun: current.begun.clone(),
                frame: current.decoder.position(),
                rate: current.decoder.info().rate,
                length: current.length(),
            });
        }
    }

    /// Goes on at the same place, with another speed, for another device, or with something else after it.
    fn restart(&mut self) {
        match self.heard() {
            Some((begun, heard)) => {
                let at = heard.at;
                match self.past.find(begun.serial, at) {
                    Some(place) => self.begin(place, Some(heard)),
                    None if self.shared.state().is_ended
                        || self.shared.state().problem.is_some() => {}
                    None => self.go(at),
                }
            }
            None => self.line = None,
        }
    }

    /// Begins a new ring with this frame of the past, which may be the one that was heard when somebody looked.
    fn begin(&mut self, place: u64, heard: Option<Heard>) {
        let (Some(rate), Some(part)) = (self.rate, self.past.part(place)) else {
            return;
        };
        let frame = part.frame + (place - part.at);
        let line = Line::new(part.rate, rate, self.speed, place, frame == 0);
        let first = Mark {
            frame: 0,
            what: What::Track {
                serial: part.begun.serial,
                id: part.begun.track.id,
                from: frame as f64 / f64::from(part.rate),
                length: part.length,
            },
        };
        let second = self.speed / f64::from(rate);
        self.shared.begin(Arc::clone(&line.ring), second, first);
        let ring = Arc::clone(&line.ring);
        self.line = Some(line);
        self.is_filling = true;
        // The old one goes on while the new one gets what is there at once.
        let is_near = self.is_near();
        for count in 0..64 {
            let is_here = |line: &Line| is_near || line.next < self.past.end();
            if count >= 8 && ring.is_ready() || !self.line.as_ref().is_some_and(is_here) {
                break;
            }
            self.step();
        }
        let same = heard.map(|heard| Same {
            sent: heard.sent,
            pace: heard.second / second,
        });
        let command = Command::Ring {
            lane: self.lane,
            ring,
            same,
        };
        self.engine.send(Message::Mix {
            lane: self.lane,
            command,
        });
    }

    fn is_near(&self) -> bool {
        self.current
            .as_ref()
            .is_none_or(|current| current.begun.track.source.is_near())
    }

    /// Does the next bit of work.
    fn work(&mut self) {
        if self.line.is_none() {
            if self.past.frames.is_empty() && !self.decode() {
                self.fail();
                return;
            }
            if self.rate.is_some() {
                self.begin(self.past.gone, None);
            }
            return;
        }
        self.step();
    }

    /// Moves one piece from the past to the ring, or gets more of it.
    fn step(&mut self) {
        let Some(line) = &mut self.line else {
            return;
        };
        line.write();
        if line.is_finished || line.out.len() > LAST {
            // The ring is full, or everything is in it.
            line.ring.set_ready(true);
            self.is_filling = !line.out.is_empty() && line.ring.filled() < line.ring.size() / 2;
            return;
        }
        if line.next < self.past.end() {
            let next = line.next;
            let parts = &self.past.parts;
            let index = parts.iter().rposition(|part| part.at <= next).unwrap_or(0);
            let end = parts.get(index + 1).map_or(self.past.end(), |part| part.at);
            if let Some(part) = parts
                .get(index)
                .filter(|part| part.at == next && next > line.begin)
            {
                line.change(part.rate);
                self.shared.mark(Mark {
                    frame: line.place(next),
                    what: What::Track {
                        serial: part.begun.serial,
                        id: part.begun.track.id,
                        from: part.frame as f64 / f64::from(part.rate),
                        length: part.length,
                    },
                });
            }
            let start = (next - self.past.gone) as usize;
            let count = PIECE.min((end - next) as usize);
            let frames = &self.past.frames.make_contiguous()[start..start + count];
            line.push(frames);
            line.write();
            // With what is far away, some more is needed before it goes on, or it would soon run dry again.
            let is_near = self
                .current
                .as_ref()
                .is_none_or(|current| current.begun.track.source.is_near());
            let enough = if is_near { line.to / 20 } else { line.to / 2 };
            if !line.ring.is_ready() && line.ring.filled() >= enough as usize {
                line.ring.set_ready(true);
            }
            let kept = (KEPT * f64::from(line.from)) as u64;
            let ahead = (line.ring.filled() as f64 / f64::from(line.to)
                * self.speed
                * f64::from(line.from)) as u64;
            let heard = line.next.saturating_sub(ahead + line.out.len() as u64);
            self.past.forget(heard.saturating_sub(kept));
            return;
        }
        if !self.decode() {
            self.finish();
        }
    }

    /// Everything is in the line.
    fn finish(&mut self) {
        let Some(line) = &mut self.line else {
            return;
        };
        line.finish();
        let what = match (&self.problem, &self.last) {
            (Some(problem), Some(last)) => {
                let is_heard = self
                    .past
                    .parts
                    .back()
                    .is_some_and(|part| part.begun.serial == last.serial);
                let part = self.past.parts.back().filter(|_| is_heard);
                let at = part.map(|part| {
                    (part.frame + (self.past.end() - part.at)) as f64 / f64::from(part.rate)
                });
                What::Problem {
                    id: last.track.id,
                    at: at.unwrap_or(0.0),
                    problem: problem.clone(),
                }
            }
            _ => What::End,
        };
        let frame = line.written + line.out.len() as u64;
        self.shared.mark(Mark { frame, what });
    }

    /// Nothing can be played, not even the first.
    fn fail(&mut self) {
        let Some(last) = &self.last else {
            return;
        };
        let what = match &self.problem {
            Some(problem) => What::Problem {
                id: last.track.id,
                at: self.from,
                problem: problem.clone(),
            },
            None => What::End,
        };
        let line = Line::new(48000, 48000, 1.0, self.past.end(), false);
        self.shared
            .begin(Arc::clone(&line.ring), 0.0, Mark { frame: 0, what });
        line.ring.complete();
        self.line = Some(Line {
            is_finished: true,
            ..line
        });
        self.is_filling = false;
    }

    /// Adds more to the past: from this track, or from the next. `false` if there is nothing more.
    fn decode(&mut self) -> bool {
        loop {
            if let Some(current) = &mut self.current {
                let channels = usize::from(current.decoder.info().channels);
                let mut part = [0.0; PIECE * 2];
                match current.decoder.read(&mut part[..PIECE * channels]) {
                    Ok(0) => {
                        // The length may be known only now.
                        let length = current.length();
                        if let Some(part) = self.past.parts.back_mut() {
                            part.length = length;
                        }
                    }
                    Ok(count) => {
                        let frames = part[..count].chunks_exact(channels);
                        self.past
                            .frames
                            .extend(frames.map(|frame| [frame[0], frame[channels - 1]]));
                        return true;
                    }
                    Err(error) => {
                        self.problem = Some(error.into());
                        return false;
                    }
                }
            }
            let Some(track) = self.queue.pop_front() else {
                return false;
            };
            self.current = None;
            self.serials += 1;
            let begun = Begun {
                serial: self.serials,
                track,
            };
            self.last = Some(begun.clone());
            let opened = begun
                .track
                .source
                .open()
                .map_err(crate::Error::from)
                .and_then(Decoder::open);
            #[cfg(feature = "picture")]
            let opened = opened.or_else(|error| match error {
                crate::Error::Input(_) => Err(error),
                // Perhaps it is a video without sound.
                _ => (begun.track.source.open().map_err(crate::Error::from))
                    .and_then(Decoder::silent)
                    .map_err(|_| error),
            });
            match opened {
                Ok(decoder) => {
                    self.current = Some(Current { begun, decoder });
                    let from = std::mem::take(&mut self.from);
                    self.jump(from);
                }
                Err(error) => {
                    self.problem = Some(error.into());
                    return false;
                }
            }
        }
    }
}
