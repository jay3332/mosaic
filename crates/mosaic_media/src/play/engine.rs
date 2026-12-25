//! The thread behind everything that plays: it opens and closes devices, loads short sounds, and speaks to the mixer.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use super::How;
use super::clip::{Clips, load};
use super::feed::Order;
use super::mix::{Clip, Command, Facts, Mixer, Used};
use super::track::Shared;
use super::within;
use crate::output::{Device, Fill, IsReal, Output};
use crate::source::Source;
use crate::threads::{self, Entrance, Exit, Nothing, Receiver, Sender, queue};

/// A short sound that would come later than this is left out.
const TOO_LATE: Duration = Duration::from_millis(200);
/// So long a short sound may wait for the device besides: those of displays take a quarter of a second to open.
const DEVICE_TOO_LATE: Duration = Duration::from_millis(500);
/// How long a device stays open when nothing sounds any more. Some headphones take a second to wake up.
const LINGER: u32 = 5;
/// How often the engine looks after an open device.
const LOOK: Duration = Duration::from_millis(500);
/// How long to wait before looking for a device again when there is none.
const RETRY: Duration = Duration::from_secs(3);

pub(super) enum Message {
    /// Plays a short sound, or only loads it.
    Play {
        source: Source,
        how: Option<How>,
        asked: Instant,
        /// Where to say that it is loaded, if that takes a while.
        back: Sender<Message>,
    },
    /// A sound that took a while is there.
    Loaded {
        source: Source,
        clip: Arc<Clip>,
        how: Option<How>,
        asked: Instant,
    },
    ClipVolume(f32),
    /// A player has begun something: from now on its commands count.
    Begin {
        lane: u64,
        orders: Sender<Order>,
        shared: Arc<Shared>,
    },
    /// Something for the mixer from a player.
    Mix {
        lane: u64,
        command: Command,
    },
    /// A player begins to sound, or pauses.
    Run {
        lane: u64,
        is_running: bool,
    },
    /// A player is over. If it was told to run or to pause since then, `runs` times in all, this no longer counts.
    Rest {
        lane: u64,
        runs: u64,
    },
    /// A player ends.
    End {
        lane: u64,
    },
    /// Everybody shall look whether there is something to do, and drop this when it has done what was asked for before.
    Settle(Sender<()>),
}

/// What the engine knows about a player.
struct Lane {
    id: u64,
    orders: Sender<Order>,
    shared: Arc<Shared>,
    is_running: bool,
    /// How many times it was told to run or to pause.
    runs: u64,
}

struct Open {
    device: Box<dyn Device>,
    is_real: IsReal,
    since: Instant,
    /// How long it took to open.
    opening: Duration,
}

impl Open {
    /// Whether a sound that was asked for at this moment comes too late now.
    fn is_too_late(&self, asked: Instant, now: Instant) -> bool {
        let waited = self.since.saturating_duration_since(asked);
        let device = waited.min(self.opening);
        device > DEVICE_TOO_LATE || now.saturating_duration_since(asked) - device >= TOO_LATE
    }
}

pub(super) struct Engine {
    name: String,
    output: Output,
    facts: Arc<Facts>,
    mixer: Arc<Mutex<Mixer>>,
    commands: Entrance<Command>,
    used: Exit<Used>,
    open: Option<Open>,
    clips: Clips,
    lanes: Vec<Lane>,
}

impl Engine {
    pub fn new(name: String, output: Output, facts: Arc<Facts>) -> Self {
        let (commands, receiver) = queue(512);
        let (sender, used) = queue(512);
        let mixer = Mixer::new(receiver, sender, Arc::clone(&facts));
        Self {
            name,
            output,
            facts,
            mixer: Arc::new(Mutex::new(mixer)),
            commands,
            used,
            open: None,
            clips: Clips::default(),
            lanes: Vec::new(),
        }
    }

    /// Works until nobody is left who could want something.
    pub fn run(mut self, messages: &Receiver<Message>) {
        loop {
            match messages.receive(self.open.is_some().then_some(LOOK)) {
                Ok(message) => self.handle(message),
                Err(Nothing::Yet) => {}
                Err(Nothing::Ever) => return,
            }
            self.look_after();
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Play {
                source,
                how,
                asked,
                back,
            } => self.play(source, how, asked, back),
            Message::Loaded {
                source,
                clip,
                how,
                asked,
            } => {
                self.clips.add(source, Arc::clone(&clip));
                self.sound(clip, how, asked);
            }
            Message::ClipVolume(volume) => self.mix(Command::ClipVolume(volume)),
            Message::Begin {
                lane,
                orders,
                shared,
            } => {
                if self.open.is_some() {
                    orders.send(Order::Rate(self.rate()));
                }
                self.lanes.push(Lane {
                    id: lane,
                    orders,
                    shared,
                    is_running: false,
                    runs: 0,
                });
            }
            // A feeder that waited for the network may still speak after its player went on to something else.
            Message::Mix { lane, command } if self.lanes.iter().any(|known| known.id == lane) => {
                self.mix(command)
            }
            Message::Mix { .. } => {}
            Message::Run { lane, is_running } => {
                let Some(at) = self.lanes.iter().position(|known| known.id == lane) else {
                    return;
                };
                self.lanes[at].runs += 1;
                self.set_running(at, is_running);
            }
            Message::Rest { lane, runs } => {
                let at = self
                    .lanes
                    .iter()
                    .position(|known| known.id == lane && known.runs == runs);
                if let Some(at) = at {
                    self.set_running(at, false);
                }
            }
            Message::End { lane } => {
                self.lanes.retain(|known| known.id != lane);
                self.mix(Command::End { lane });
            }
            Message::Settle(done) => {
                for lane in &self.lanes {
                    lane.orders.send(Order::Look(done.clone()));
                }
            }
        }
    }

    /// A player begins to sound, or pauses.
    fn set_running(&mut self, at: usize, is_running: bool) {
        let lane = &mut self.lanes[at];
        if lane.is_running != is_running {
            lane.is_running = is_running;
            let lane = lane.id;
            if is_running {
                self.open();
            }
            self.mix(Command::Run { lane, is_running });
        }
    }

    /// How many frames the device takes in a second, or probably will.
    fn rate(&self) -> u32 {
        match self.facts.rate.load(Ordering::Relaxed) {
            0 => 48000,
            rate => rate,
        }
    }

    fn play(&mut self, source: Source, how: Option<How>, asked: Instant, back: Sender<Message>) {
        // The rate is known only after this.
        if how.is_some() {
            self.open();
        }
        if let Some(clip) = self.clips.get(&source) {
            self.sound(clip, how, asked);
            return;
        }
        let rate = self.rate();
        if source.is_near() {
            if let Ok(clip) = load(&source, rate) {
                let clip = Arc::new(clip);
                self.clips.add(source, Arc::clone(&clip));
                self.sound(clip, how, asked);
            }
            return;
        }
        let load = move || {
            if let Ok(clip) = load(&source, rate) {
                let clip = Arc::new(clip);
                back.send(Message::Loaded {
                    source,
                    clip,
                    how,
                    asked,
                });
            }
        };
        let _ = threads::begin("sound loader", Box::new(load));
    }

    fn sound(&mut self, clip: Arc<Clip>, how: Option<How>, asked: Instant) {
        // It was opened for this sound. If it is closed again, that is long ago.
        let is_too_late = |open: &Open| open.is_too_late(asked, Instant::now());
        let Some(how) = how.filter(|_| !self.open.as_ref().is_none_or(is_too_late)) else {
            return;
        };
        let volume = within(how.volume, 0.0, 1.0);
        let side = within(how.side, -1.0, 1.0);
        self.mix(Command::Clip {
            clip,
            sides: [1.0 - side.max(0.0), 1.0 + side.min(0.0)].map(|side| side * volume),
            speed: within(how.speed, 0.1, 10.0),
        });
    }

    /// Tells the mixer something. While no device asks it, it does so at once.
    fn mix(&mut self, command: Command) {
        let command = self.commands.put(command).err();
        if self.open.is_none() || command.is_some() {
            // Only if the device has hung up does nobody listen although it is open.
            if let Ok(mut mixer) = self.mixer.try_lock() {
                mixer.obey();
            }
            if let Some(command) = command {
                let _ = self.commands.put(command);
            }
        }
    }

    /// Opens a device, if none is open.
    fn open(&mut self) {
        if self.open.is_some() {
            return;
        }
        let fill = || -> Fill {
            let (mixer, facts) = (Arc::clone(&self.mixer), Arc::clone(&self.facts));
            Box::new(move |out, moment| {
                facts.latency.store(moment.latency, Ordering::Relaxed);
                match mixer.try_lock() {
                    Ok(mut mixer) => {
                        mixer.obey();
                        if moment.can_wait && mixer.is_short(out.len()) {
                            return false;
                        }
                        mixer.fill(out, moment.rate);
                    }
                    // Only while one device goes and the next one comes.
                    Err(TryLockError::WouldBlock | TryLockError::Poisoned(_)) => out.fill([0.0; 2]),
                }
                true
            })
        };
        self.facts.silent.store(0, Ordering::Relaxed);
        let begun = Instant::now();
        let (device, is_real) = self.output.open(&self.name, fill);
        let rate = device.rate();
        self.facts.rate.store(rate, Ordering::Relaxed);
        // Also if it is the rate of the last device: who began while none was open hasn't heard of it.
        for lane in &self.lanes {
            lane.orders.send(Order::Rate(rate));
        }
        let since = Instant::now();
        self.open = Some(Open {
            device,
            is_real,
            since,
            opening: since - begun,
        });
    }

    fn close(&mut self) {
        self.open = None;
        self.facts.latency.store(0, Ordering::Relaxed);
    }

    /// Everything that has to be done now and then.
    fn look_after(&mut self) {
        while self.used.take().is_some() {}
        for lane in &self.lanes {
            lane.shared.tell();
        }
        let Some(open) = &self.open else {
            return;
        };
        let is_running = self.lanes.iter().any(|lane| lane.is_running);
        if !is_running && self.facts.silent.load(Ordering::Relaxed) > LINGER * self.rate() {
            self.close();
        } else if open.device.is_lost()
            || open.is_real == IsReal::No && open.since.elapsed() > RETRY
        {
            self.close();
            self.open();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Memory;
    use crate::play::Sound;

    /// A sound of 1000 frames that are all a half.
    fn click() -> Source {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        bytes.extend([48000_u32, 96000].map(u32::to_le_bytes).concat());
        bytes.extend(b"\x02\0\x10\0data");
        bytes.extend(2000_u32.to_le_bytes());
        bytes.extend([0, 0x40].repeat(1000));
        Source::memory("click", bytes.into())
    }

    /// Whether a click is heard if the device takes this long to open, and another that was asked for shortly after it.
    fn heard(opening: u64) -> f32 {
        let memory = Memory::slow(48000, Duration::from_millis(opening));
        let sound = Sound::new("Test", Output::Memory(memory.clone()));
        sound.play(&click(), How::default());
        sound.play(&click(), How::default());
        // The engine is busy with the device, and does everything else afterwards.
        std::thread::sleep(Duration::from_millis(opening));
        memory.hear(500)[250][0]
    }

    #[test]
    fn a_click_waits_for_a_slow_device_but_not_for_ever() {
        assert_eq!(heard(300), 1.0);
        assert_eq!(heard(600), 0.0);
    }

    #[test]
    fn only_the_device_may_take_longer() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        // The device was opened from 100 to 400.
        let open = Open {
            device: Memory::new(48000).open(Box::new(|_, _| true)),
            is_real: IsReal::Yes,
            since: at(400),
            opening: Duration::from_millis(300),
        };
        for (asked, now, is_too_late) in [
            (100, 599, false),
            (100, 600, true),
            // It waited for something else before.
            (0, 499, false),
            (0, 500, true),
            // Asked for in the middle, and long after.
            (300, 599, false),
            (300, 600, true),
            (1000, 1199, false),
            (1000, 1200, true),
        ] {
            assert_eq!(
                open.is_too_late(at(asked), at(now)),
                is_too_late,
                "{asked}, {now}"
            );
        }
    }
}
