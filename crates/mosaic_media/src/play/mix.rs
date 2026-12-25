//! What the device gets: short sounds and players, added up. It runs in the thread that sounds, so it never waits, asks for
//! memory or gives any back.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use super::Frame;
use super::clock::Clock;
use super::ring::Ring;
use super::within;
use crate::threads::{Entrance, Exit};

/// The most short sounds at once.
const VOICES: usize = 32;
/// The most that are heard, with those that are fading out because a new one needed their place.
const PLACES: usize = VOICES + 16;
/// The most that wait for their moment. They come a second before it, so this is a lot of music.
const WAITING: usize = 128;
/// A sound that would begin so many seconds after its moment is left out.
const TOO_LATE: f32 = 0.2;
/// The most players that sound at once. Usually it is one.
const LANES: usize = 16;
/// How long a change of volume takes, a pause, or a jump to another place, in parts of a second.
const FADES: f32 = 100.0;
/// How many frames are mixed at once.
const BLOCK: usize = 64;

/// A short sound in memory.
pub(super) struct Clip {
    /// 16 bits are enough here, and take half of the room.
    pub samples: Vec<i16>,
    /// 1 or 2.
    pub channels: usize,
    pub rate: u32,
}

impl Clip {
    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    /// One frame, or silence before the beginning and after the end.
    fn frame(&self, at: isize) -> Frame {
        let side = |side: usize| {
            let at = usize::try_from(at).ok().map(|at| at * self.channels + side);
            let sample = at.and_then(|at| self.samples.get(at));
            f32::from(sample.copied().unwrap_or(0)) / 32768.0
        };
        [side(0), side(self.channels - 1)]
    }
}

/// What the mixer has to do. Everything that it gets, it gives back when it no longer needs it.
pub(super) enum Command {
    /// Begins a short sound.
    Clip {
        /// Its number, for [`Command::Stop`].
        id: u64,
        /// When it begins, if not at once.
        at: Option<Instant>,
        clip: Arc<Clip>,
        /// How loud it is on both sides.
        sides: Frame,
        speed: f32,
    },
    /// Ends a short sound, or one that waits for its moment, within this many seconds.
    Stop { id: u64, fade: f32 },
    /// How loud all short sounds are.
    ClipVolume(f32),
    /// A player goes on with this.
    Ring {
        lane: u64,
        ring: Arc<Ring>,
        /// Whether it has the same sound as the one before, so that nobody hears the change.
        same: Option<Same>,
    },
    /// A player sounds, or pauses.
    Run { lane: u64, is_running: bool },
    /// How loud a player is.
    Volume { lane: u64, volume: f32 },
    /// A player ends.
    End { lane: u64 },
}

/// Where the sound of a new ring begins in the old one.
pub(super) struct Same {
    /// As many frames of the old one went to the device before it.
    pub sent: u64,
    /// How many frames of the new one are as long as one of the old one: not 1 if the speed changes.
    pub pace: f64,
}

/// What the mixer no longer needs. Dropping it could free memory, so another thread does that.
pub(super) enum Used {
    Clip { _clip: Arc<Clip> },
    Ring { _ring: Arc<Ring> },
}

/// A short sound that is being heard.
struct Voice {
    id: u64,
    clip: Arc<Clip>,
    /// The next frame, and how far it is to the one after it.
    at: f64,
    speed: f32,
    sides: Frame,
    /// 1, and less while it fades out before its end.
    level: f32,
    is_ending: bool,
    /// How many seconds it fades out.
    fade: f32,
    /// How many frames of the next block come before its first.
    skip: usize,
}

/// A player.
struct Lane {
    id: u64,
    ring: Option<Arc<Ring>>,
    /// What sounded before the last jump, and is fading out.
    old: Option<(Arc<Ring>, f32)>,
    is_running: bool,
    /// Whether it goes away when nothing of it sounds any more.
    is_ending: bool,
    /// Between 0 for silence and 1.
    level: f32,
    volume: f32,
    /// Where `volume` goes.
    wanted_volume: f32,
}

/// What others may know about the mixer without waiting for it.
#[derive(Default)]
pub(super) struct Facts {
    /// How many frames nothing has sounded.
    pub silent: AtomicU32,
    /// The number of samples that the device wants for each second. 0 before anybody knows.
    pub rate: AtomicU32,
    /// How many frames are between here and the ear.
    pub latency: AtomicU32,
}

pub(super) struct Mixer {
    commands: Exit<Command>,
    used: Entrance<Used>,
    facts: Arc<Facts>,
    rate: u32,
    voices: Vec<Voice>,
    /// Short sounds that begin at their moment.
    waiting: Vec<(Instant, Voice)>,
    lanes: Vec<Lane>,
    clip_volume: f32,
    wanted_clip_volume: f32,
    /// Below 1 while everything together would be too loud.
    gain: f32,
    /// How many frames `gain` still stays as low as it is.
    hold: usize,
}

/// Goes one step to a goal.
fn approach(value: &mut f32, goal: f32, step: f32) {
    *value += within(goal - *value, -step, step);
}

impl Mixer {
    pub fn new(commands: Exit<Command>, used: Entrance<Used>, facts: Arc<Facts>) -> Self {
        Self {
            commands,
            used,
            facts,
            rate: 48000,
            voices: Vec::with_capacity(PLACES),
            waiting: Vec::with_capacity(WAITING),
            lanes: Vec::with_capacity(LANES),
            clip_volume: 1.0,
            wanted_clip_volume: 1.0,
            gain: 1.0,
            hold: 0,
        }
    }

    /// Does what the others have asked for.
    pub fn obey(&mut self) {
        while let Some(command) = self.commands.take() {
            match command {
                Command::Clip {
                    id,
                    at,
                    clip,
                    sides,
                    speed,
                } => {
                    let voice = Voice {
                        id,
                        clip,
                        at: 0.0,
                        speed,
                        sides,
                        level: 1.0,
                        is_ending: false,
                        fade: 1.0 / FADES,
                        skip: 0,
                    };
                    match at {
                        None => self.begin(voice),
                        Some(at) if self.waiting.len() < WAITING => self.waiting.push((at, voice)),
                        Some(_) => self.give_back(Used::Clip { _clip: voice.clip }),
                    }
                }
                Command::Stop { id, fade } => self.stop(id, fade),
                Command::ClipVolume(volume) => self.wanted_clip_volume = volume,
                Command::Ring { lane, ring, same } => {
                    let Some(at) = self.lane(lane) else {
                        self.give_back(Used::Ring { _ring: ring });
                        continue;
                    };
                    let lane = &mut self.lanes[at];
                    let old = lane.ring.take();
                    if let (Some(old), Some(same)) = (&old, same) {
                        // It went on while the new one was made.
                        let passed = old.sent().saturating_sub(same.sent) as f64 * same.pace;
                        ring.take(passed.round() as usize, |_, _| {});
                    }
                    lane.ring = Some(ring);
                    let level = std::mem::replace(&mut lane.level, 0.0);
                    let older = lane.old.take();
                    match old {
                        // With silence between them, there is nothing to fade.
                        Some(old) if level > 0.0 => lane.old = Some((old, level)),
                        Some(old) => self.give_back(Used::Ring { _ring: old }),
                        None => {}
                    }
                    if let Some((older, _)) = older {
                        self.give_back(Used::Ring { _ring: older });
                    }
                }
                Command::Run { lane, is_running } => {
                    if let Some(at) = self.lane(lane) {
                        self.lanes[at].is_running = is_running;
                    }
                }
                Command::Volume { lane, volume } => {
                    if let Some(at) = self.lane(lane) {
                        let lane = &mut self.lanes[at];
                        lane.wanted_volume = volume;
                        if lane.level == 0.0 {
                            lane.volume = volume;
                        }
                    }
                }
                Command::End { lane } => {
                    let Some(at) = self.lanes.iter().position(|l| l.id == lane) else {
                        continue;
                    };
                    self.lanes[at].is_running = false;
                    self.lanes[at].is_ending = true;
                    self.remove_ended(at);
                }
            }
        }
    }

    fn give_back(&mut self, used: Used) {
        // If nobody takes it, it is dropped here after all.
        let _ = self.used.put(used);
    }

    /// Takes a player away that has faded out for good.
    fn remove_ended(&mut self, at: usize) {
        let lane = &self.lanes[at];
        if !lane.is_ending || lane.level > 0.0 || lane.old.is_some() {
            return;
        }
        if let Some(ring) = self.lanes.swap_remove(at).ring {
            self.give_back(Used::Ring { _ring: ring });
        }
    }

    /// The place of a player, which gets one if it has none.
    fn lane(&mut self, id: u64) -> Option<usize> {
        if let Some(at) = self.lanes.iter().position(|lane| lane.id == id) {
            return Some(at);
        }
        if self.lanes.len() == LANES {
            return None;
        }
        self.lanes.push(Lane {
            id,
            ring: None,
            old: None,
            is_running: false,
            is_ending: false,
            level: 0.0,
            volume: 1.0,
            wanted_volume: 1.0,
        });
        Some(self.lanes.len() - 1)
    }

    fn stop(&mut self, id: u64, fade: f32) {
        if let Some(at) = self.waiting.iter().position(|(_, voice)| voice.id == id) {
            let (_, voice) = self.waiting.swap_remove(at);
            self.give_back(Used::Clip { _clip: voice.clip });
        }
        if let Some(voice) = self.voices.iter_mut().find(|voice| voice.id == id) {
            // Shorter than this it would crack.
            let fade = fade.max(1.0 / FADES);
            voice.fade = if voice.is_ending {
                voice.fade.min(fade)
            } else {
                fade
            };
            voice.is_ending = true;
        }
    }

    /// Begins those whose moment is in the next frames. `sent` of them went to the device since the clock was asked.
    fn begin_waiting(&mut self, clock: &Clock, sent: usize, count: usize) {
        let mut at = 0;
        while let Some((moment, _)) = self.waiting.get(at) {
            let wait = clock.wait(*moment, self.rate) - sent as i64;
            if wait >= count as i64 {
                at += 1;
                continue;
            }
            let (_, mut voice) = self.waiting.swap_remove(at);
            if (wait as f32) < -TOO_LATE * self.rate as f32 {
                self.give_back(Used::Clip { _clip: voice.clip });
            } else {
                voice.skip = wait.max(0) as usize;
                self.begin(voice);
            }
        }
    }

    fn begin(&mut self, voice: Voice) {
        // The oldest are first.
        if self.voices.iter().filter(|voice| !voice.is_ending).count() >= VOICES
            && let Some(oldest) = self.voices.iter_mut().find(|voice| !voice.is_ending)
        {
            oldest.is_ending = true;
        }
        if self.voices.len() == PLACES {
            let voice = self.voices.remove(0);
            self.give_back(Used::Clip { _clip: voice.clip });
        }
        self.voices.push(voice);
    }

    /// Whether a player that sounds hasn't enough for the next frames, although more is to come.
    pub fn is_short(&self, count: usize) -> bool {
        self.lanes.iter().any(|lane| {
            let is_enough = |ring: &Arc<Ring>| {
                let fade = (self.rate as f32 / FADES) as usize;
                ring.is_complete() || ring.is_ready() && ring.filled() > 2 * fade + count + BLOCK
            };
            lane.is_running && !lane.ring.as_ref().is_some_and(is_enough)
        })
    }

    /// Fills `out` with what is to be heard next, for a device with this rate and this clock.
    pub fn fill(&mut self, out: &mut [Frame], rate: u32, clock: &Clock) {
        self.rate = rate.max(1);
        self.obey();
        let mut sounds = false;
        for (i, block) in out.chunks_mut(BLOCK).enumerate() {
            block.fill([0.0; 2]);
            self.begin_waiting(clock, i * BLOCK, block.len());
            sounds |= self.add_voices(block);
            for at in (0..self.lanes.len()).rev() {
                sounds |= self.add_lane(at, block);
                self.remove_ended(at);
            }
            self.limit(block);
        }
        let silent = &self.facts.silent;
        let before = if sounds {
            0
        } else {
            silent.load(Ordering::Relaxed)
        };
        let count = if sounds { 0 } else { out.len() as u32 };
        silent.store(before.saturating_add(count), Ordering::Relaxed);
    }

    /// Adds the short sounds, and says whether there are any, or will be soon.
    fn add_voices(&mut self, block: &mut [Frame]) -> bool {
        let step = FADES / self.rate as f32;
        let mut volumes = [0.0; BLOCK];
        for volume in &mut volumes[..block.len()] {
            approach(&mut self.clip_volume, self.wanted_clip_volume, step);
            *volume = self.clip_volume;
        }
        if self.voices.is_empty() {
            return !self.waiting.is_empty();
        }
        let mut at = 0;
        while let Some(voice) = self.voices.get_mut(at) {
            let skip = std::mem::take(&mut voice.skip).min(block.len());
            if voice.add(&mut block[skip..], &volumes[skip..], self.rate) {
                at += 1;
            } else {
                // In order, because the first is the oldest. There are at most a few dozen.
                let voice = self.voices.remove(at);
                self.give_back(Used::Clip { _clip: voice.clip });
            }
        }
        true
    }

    /// Adds a player, and says whether it sounds.
    fn add_lane(&mut self, at: usize, block: &mut [Frame]) -> bool {
        let step = FADES / self.rate as f32;
        let fade = (1.0 / step) as usize + 1;
        let lane = &mut self.lanes[at];
        let volume = lane.volume;
        let mut sounds = false;

        if let Some((ring, level)) = &mut lane.old {
            let mut now = *level;
            let read = ring.take(block.len(), |i, frame| {
                approach(&mut now, 0.0, step);
                for side in 0..2 {
                    block[i][side] += frame[side] * now * volume;
                }
            });
            *level = now;
            sounds = true;
            if (now == 0.0 || read < block.len())
                && let Some((ring, _)) = lane.old.take()
            {
                let _ = self.used.put(Used::Ring { _ring: ring });
            }
        }

        let Some(ring) = &lane.ring else {
            return sounds;
        };
        // When it runs dry, the last that is there fades out, and it goes on when there is enough again.
        if ring.is_ready() && !ring.is_complete() && ring.filled() < fade + block.len() {
            ring.set_ready(false);
            // Something may have come since the look, but then it's ready soon.
            if ring.is_complete() {
                ring.set_ready(true);
            }
        }
        if ring.is_over() && lane.is_running {
            ring.add_silence(block.len());
        }
        let goal = if lane.is_running && ring.is_ready() {
            1.0
        } else {
            0.0
        };
        if goal == 0.0 && lane.level == 0.0 {
            ring.add_quiet(block.len());
            lane.volume = lane.wanted_volume;
            return sounds;
        }
        if lane.level == 0.0 && lane.old.is_none() && ring.is_at_beginning() {
            // The beginning of a track isn't faded in, or its first beat would be dull.
            lane.level = 1.0;
        }
        let (mut level, mut volume) = (lane.level, lane.volume);
        let most = if goal == 0.0 {
            block.len().min((level / step).ceil() as usize)
        } else {
            block.len()
        };
        ring.take(most, |i, frame| {
            approach(&mut level, goal, step);
            approach(&mut volume, lane.wanted_volume, step);
            for side in 0..2 {
                block[i][side] += frame[side] * level * volume;
            }
        });
        if goal == 0.0 && ring.filled() == 0 {
            level = 0.0;
        }
        (lane.level, lane.volume) = (level, volume);
        sounds || !ring.is_over()
    }

    /// Makes everything softer while it is too loud together. A sound alone stays as it is, to the last bit.
    fn limit(&mut self, block: &mut [Frame]) {
        let peak = block
            .as_flattened()
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        let allowed = if peak > 1.0 { 1.0 / peak } else { 1.0 };
        if allowed == 1.0 && self.gain == 1.0 {
            return;
        }
        let from = self.gain;
        // Down at once. Up again only after a while and slowly, so that it doesn't follow single waves.
        let to = if allowed <= from {
            self.hold = self.rate as usize / 20;
            allowed
        } else if self.hold > 0 {
            self.hold = self.hold.saturating_sub(block.len());
            from
        } else {
            allowed.min(from * (1.0 + 6.0 * block.len() as f32 / self.rate as f32))
        };
        let step = (to - from) / block.len() as f32;
        for (i, frame) in block.iter_mut().enumerate() {
            let gain = from + step * (i + 1) as f32;
            // On the way down it can still be too loud for a moment.
            *frame = frame.map(|sample| within(sample * gain, -1.0, 1.0));
        }
        self.gain = to;
    }
}

impl Voice {
    /// Adds the next frames, and says whether there are more.
    fn add(&mut self, block: &mut [Frame], volumes: &[f32], rate: u32) -> bool {
        let fade = 1.0 / (self.fade * rate as f32);
        let step = f64::from(self.clip.rate) * f64::from(self.speed) / f64::from(rate);
        let end = self.clip.frames() as f64;
        // Files that are cut in the middle of a wave would crack at the end.
        let last = 48.0 * step;
        let is_exact = step == 1.0 && self.at.fract() == 0.0;
        for (frame, volume) in block.iter_mut().zip(volumes) {
            if self.at >= end || self.level == 0.0 {
                return false;
            }
            if self.is_ending {
                approach(&mut self.level, 0.0, fade);
            }
            let sample = if is_exact {
                self.clip.frame(self.at as isize)
            } else {
                self.between()
            };
            let rest = ((end - self.at) / last).min(1.0) as f32;
            for side in 0..2 {
                frame[side] += sample[side] * self.sides[side] * self.level * rest * volume;
            }
            self.at += step;
        }
        true
    }

    /// The sound at a place between two frames: a curve through the four around it.
    fn between(&self) -> Frame {
        let at = self.at.floor();
        let t = (self.at - at) as f32;
        let [a, b, c, d] = [-1, 0, 1, 2].map(|i| self.clip.frame(at as isize + i));
        [0, 1].map(|side| {
            let (a, b, c, d) = (a[side], b[side], c[side], d[side]);
            let slope = (c - a) / 2.0;
            let square = a - 2.5 * b + 2.0 * c - d / 2.0;
            let cube = (d - a) / 2.0 + 1.5 * (b - c);
            ((cube * t + square) * t + slope) * t + b
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::threads::queue;

    struct Desk {
        commands: Entrance<Command>,
        used: Exit<Used>,
        facts: Arc<Facts>,
        mixer: Mixer,
        clock: Clock,
        /// The time by the frames that were heard.
        now: Instant,
    }

    impl Desk {
        fn new() -> Self {
            let (commands, receiver) = queue(256);
            let (sender, used) = queue(256);
            let facts = Arc::new(Facts::default());
            let mixer = Mixer::new(receiver, sender, Arc::clone(&facts));
            Self {
                commands,
                used,
                facts,
                mixer,
                clock: Clock::default(),
                now: Instant::now(),
            }
        }

        fn say(&mut self, command: Command) {
            assert!(self.commands.put(command).is_ok(), "there is no room");
        }

        fn hear(&mut self, count: usize) -> Vec<Frame> {
            let mut out = vec![[9.0; 2]; count];
            // Devices ask for any number.
            for part in out.chunks_mut(441) {
                self.clock.tick(self.now);
                self.mixer.fill(part, 48000, &self.clock);
                self.clock.send(part.len(), 48000);
                self.now += frames(part.len());
            }
            out
        }
    }

    /// How long so many frames last.
    fn frames(count: usize) -> Duration {
        Duration::from_nanos(count as u64 * 1_000_000_000 / 48000)
    }

    fn tone(count: usize, level: f32) -> Vec<Frame> {
        let at = |i: usize| (i as f32 * std::f32::consts::TAU * 300.0 / 48000.0).sin() * level;
        (0..count).map(|i| [at(i); 2]).collect()
    }

    fn clip(frames: &[Frame]) -> Arc<Clip> {
        let samples = frames
            .iter()
            .map(|frame| (frame[0] * 32767.0) as i16)
            .collect();
        Arc::new(Clip {
            samples,
            channels: 1,
            rate: 48000,
        })
    }

    fn ring(frames: &[Frame], is_complete: bool) -> Arc<Ring> {
        let ring = Ring::new(frames.len(), true);
        assert_eq!(ring.write(frames), frames.len());
        ring.set_ready(true);
        if is_complete {
            ring.complete();
        }
        Arc::new(ring)
    }

    /// The largest step between two frames. For the tones here it is below 0.04 times their level.
    fn jump(frames: &[Frame]) -> f32 {
        let steps = frames
            .windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).abs());
        steps.fold(0.0, f32::max)
    }

    #[test]
    fn a_clip_sounds_as_it_is_and_then_there_is_silence() {
        let mut desk = Desk::new();
        let sound = tone(5000, 0.5);
        desk.say(Command::Clip {
            id: 0,
            at: None,
            clip: clip(&sound),
            sides: [1.0, 0.5],
            speed: 1.0,
        });
        let heard = desk.hear(10_000);
        for (heard, sound) in heard.iter().zip(&sound[..4900]) {
            assert!((heard[0] - sound[0]).abs() < 1e-4 && (heard[1] - sound[1] / 2.0).abs() < 1e-4);
        }
        assert!(heard[5000..].iter().all(|frame| *frame == [0.0; 2]));
        assert!(jump(&heard) < 0.03);
        assert!(desk.used.take().is_some());
        assert!((4000..=5000).contains(&desk.facts.silent.load(Ordering::Relaxed)));
    }

    #[test]
    fn a_clip_can_be_faster() {
        let mut desk = Desk::new();
        desk.say(Command::Clip {
            id: 0,
            at: None,
            clip: clip(&tone(48000, 0.5)),
            sides: [1.0; 2],
            speed: 1.5,
        });
        let heard = desk.hear(48000);
        let crossings = heard
            .windows(2)
            .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
            .count();
        assert!((298..=300).contains(&crossings), "{crossings}");
        assert!(heard[31800][0] != 0.0 && heard[32001..].iter().all(|frame| *frame == [0.0; 2]));
    }

    #[test]
    fn at_most_32_at_once_and_none_is_cut() {
        let mut desk = Desk::new();
        let long = clip(&tone(48000, 0.02));
        for i in 0..40 {
            desk.say(Command::Clip {
                id: 0,
                at: None,
                clip: Arc::clone(&long),
                sides: [1.0; 2],
                speed: 1.0,
            });
            let heard = desk.hear(160);
            assert!(jump(&heard) < 0.04 * 0.02 * 45.0, "at {i}");
        }
        desk.hear(1000);
        assert_eq!(desk.mixer.voices.len(), 32);
        assert_eq!(std::iter::from_fn(|| desk.used.take()).count(), 8);
        // More than there are places, all in one moment.
        for _ in 0..100 {
            desk.say(Command::Clip {
                id: 0,
                at: None,
                clip: Arc::clone(&long),
                sides: [1.0; 2],
                speed: 1.0,
            });
        }
        desk.hear(1000);
        assert_eq!(desk.mixer.voices.len(), 32);
    }

    #[test]
    fn a_clip_begins_at_its_moment() {
        let mut desk = Desk::new();
        desk.hear(1000);
        let sound = clip(&tone(2000, 0.5));
        let begin = |id, at| Command::Clip {
            id,
            at: Some(at),
            clip: Arc::clone(&sound),
            sides: [1.0; 2],
            speed: 1.0,
        };
        // In any order, in the middle of a block, and over the edge of what the device asks for at once.
        for (id, at) in [(1, 30_007), (2, 5000), (3, 10_333)] {
            let at = desk.now + frames(at);
            desk.say(begin(id, at));
        }
        let heard = desk.hear(40_000);
        let expected = tone(1900, 0.5);
        for at in [30_007_usize, 5000, 10_333] {
            assert_eq!(heard[at - 100..at], [[0.0; 2]; 100], "{at}");
            let far = heard[at..].iter().zip(&expected);
            let far = far.map(|(heard, sound)| (heard[0] - sound[0]).abs());
            assert!(far.fold(0.0, f32::max) < 1e-4, "{at}");
        }
        // A bit late is still heard, and very late isn't.
        desk.say(begin(4, desk.now - frames(4000)));
        assert!(jump(&desk.hear(3000)) > 0.0);
        desk.say(begin(5, desk.now - frames(12_000)));
        assert_eq!(desk.hear(3000), [[0.0; 2]; 3000]);
        assert_eq!(std::iter::from_fn(|| desk.used.take()).count(), 5);
    }

    #[test]
    fn those_that_wait_end_nobody_and_keep_the_device() {
        let mut desk = Desk::new();
        let long = clip(&tone(48000, 0.02));
        for i in 0..200 {
            desk.say(Command::Clip {
                id: i,
                at: (i >= 32).then_some(desk.now + frames(20_000)),
                clip: Arc::clone(&long),
                sides: [1.0; 2],
                speed: 1.0,
            });
        }
        desk.hear(10_000);
        assert_eq!(desk.mixer.voices.len(), 32);
        assert!(desk.mixer.voices.iter().all(|voice| !voice.is_ending));
        assert_eq!(desk.mixer.waiting.len(), WAITING);
        for i in 0..32 {
            desk.say(Command::Stop { id: i, fade: 0.0 });
        }
        desk.hear(1000);
        assert!(desk.mixer.voices.is_empty());
        assert_eq!(desk.facts.silent.load(Ordering::Relaxed), 0);
        desk.hear(10_000);
        assert_eq!((desk.mixer.voices.len(), desk.mixer.waiting.len()), (32, 0));
    }

    #[test]
    fn a_clip_can_be_ended() {
        let mut desk = Desk::new();
        let sound = clip(&tone(48000, 0.5));
        for (id, at) in [(1, 0), (2, 20_000)] {
            desk.say(Command::Clip {
                id,
                at: Some(desk.now + frames(at)),
                clip: Arc::clone(&sound),
                sides: [1.0; 2],
                speed: 1.0,
            });
        }
        let mut heard = desk.hear(5000);
        // The second one never begins, and nobody minds a number that isn't there.
        desk.say(Command::Stop { id: 1, fade: 0.05 });
        desk.say(Command::Stop { id: 2, fade: 0.0 });
        desk.say(Command::Stop { id: 9, fade: 0.0 });
        heard.extend(desk.hear(40_000));
        assert!(jump(&heard) < 0.025, "{}", jump(&heard));
        let loudest = |part: &[Frame]| part.iter().fold(0.0_f32, |most, frame| most.max(frame[0]));
        assert!((0.2..0.3).contains(&loudest(&heard[6200..6400])));
        assert!(heard[7410..].iter().all(|frame| *frame == [0.0; 2]));
    }

    #[test]
    fn a_player_pauses_and_goes_on_without_a_crack() {
        let mut desk = Desk::new();
        let sound = tone(40_000, 0.5);
        desk.say(Command::Ring {
            lane: 7,
            ring: ring(&sound, true),
            same: None,
        });
        assert_eq!(desk.hear(1000), vec![[0.0; 2]; 1000]);
        desk.say(Command::Run {
            lane: 7,
            is_running: true,
        });
        let mut heard = desk.hear(5000);
        assert_eq!(heard[..4000], sound[..4000]);
        desk.say(Command::Run {
            lane: 7,
            is_running: false,
        });
        heard.extend(desk.hear(5000));
        assert_eq!(heard[9000..], [[0.0; 2]; 1000]);
        desk.say(Command::Volume {
            lane: 7,
            volume: 0.5,
        });
        desk.say(Command::Run {
            lane: 7,
            is_running: true,
        });
        heard.extend(desk.hear(5000));
        desk.say(Command::Volume {
            lane: 7,
            volume: 1.0,
        });
        heard.extend(desk.hear(5000));
        assert!(jump(&heard) < 0.025, "{}", jump(&heard));
        // Nothing was left out: all of it is heard before the end.
        assert!(
            desk.hear(40_000)[24_000 + 1000..]
                .iter()
                .all(|frame| *frame == [0.0; 2])
        );
        desk.say(Command::Ring {
            lane: 7,
            ring: ring(&sound, true),
            same: None,
        });
        desk.say(Command::Run {
            lane: 7,
            is_running: true,
        });
        let mut heard = desk.hear(3000);
        desk.say(Command::End { lane: 7 });
        heard.extend(desk.hear(1000));
        assert!(jump(&heard) < 0.025 && heard[3500..] == [[0.0; 2]; 500]);
        assert_eq!(std::iter::from_fn(|| desk.used.take()).count(), 2);
        assert!(desk.mixer.lanes.is_empty());
    }

    #[test]
    fn a_player_that_runs_dry_fades_and_waits() {
        let mut desk = Desk::new();
        let sound = tone(16_000, 0.5);
        let ring = Arc::new(Ring::new(16_000, true));
        ring.write(&sound[..8000]);
        ring.set_ready(true);
        desk.say(Command::Ring {
            lane: 1,
            ring: Arc::clone(&ring),
            same: None,
        });
        desk.say(Command::Run {
            lane: 1,
            is_running: true,
        });
        let mut heard = desk.hear(12_000);
        assert!(!ring.is_ready());
        assert_eq!(heard[8100..], [[0.0; 2]; 3900]);
        ring.write(&sound[8000..]);
        heard.extend(desk.hear(1000));
        assert_eq!(heard[12_000..], [[0.0; 2]; 1000]);
        ring.complete();
        heard.extend(desk.hear(9000));
        assert!(jump(&heard) < 0.025, "{}", jump(&heard));
        assert!(ring.is_over());
    }

    #[test]
    fn a_player_jumps() {
        let mut desk = Desk::new();
        let sound = tone(48_000, 0.5);
        desk.say(Command::Ring {
            lane: 1,
            ring: ring(&sound[..20_000], false),
            same: None,
        });
        desk.say(Command::Run {
            lane: 1,
            is_running: true,
        });
        let mut heard = desk.hear(5000);
        // One fades into the other.
        desk.say(Command::Ring {
            lane: 1,
            ring: ring(&sound[33..30_000], true),
            same: None,
        });
        heard.extend(desk.hear(5000));
        assert!(jump(&heard) < 0.1, "{}", jump(&heard));
        assert_eq!(std::iter::from_fn(|| desk.used.take()).count(), 1);
        assert_eq!(heard[5600..], sound[633..5033]);
    }

    #[test]
    fn many_loud_sounds_are_not_too_loud() {
        let mut desk = Desk::new();
        for _ in 0..8 {
            desk.say(Command::Clip {
                id: 0,
                at: None,
                clip: clip(&tone(20_000, 0.9)),
                sides: [1.0; 2],
                speed: 1.0,
            });
        }
        let heard = desk.hear(20_000);
        assert!(
            heard
                .as_flattened()
                .iter()
                .all(|sample| sample.abs() <= 1.0)
        );
        // Still tones and not squares: the top of a wave isn't flat.
        let flat = heard[1000..]
            .windows(2)
            .filter(|pair| pair[0][0].abs() == 1.0 && pair[0][0] == pair[1][0])
            .count();
        assert!(flat < 10, "{flat}");
        // And afterwards a single one is as loud as it is.
        let sound = tone(20_000, 0.9);
        desk.hear(48_000);
        desk.say(Command::Clip {
            id: 0,
            at: None,
            clip: clip(&sound),
            sides: [1.0; 2],
            speed: 1.0,
        });
        let heard = desk.hear(10_000);
        assert!(
            heard
                .iter()
                .zip(&sound)
                .all(|(heard, sound)| (heard[0] - sound[0]).abs() < 1e-4)
        );
    }
}
