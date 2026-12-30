//! Players and short sounds, as `tape` in `std/core/media.mos` asks for them. [`mosaic_media`] has them, in programs that play something.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use crate::abi::{Op, TapeNews, TextRef};
use crate::core::{borrow, give_new};
use crate::ops::{Answer, Arrival, Give, Ticket, arrive, done};
use crate::runtime::with;

/// The numbers of cases of `What` in the library.
mod what {
    #[cfg(feature = "sound")]
    pub const READY: u8 = 0;
    #[cfg(feature = "sound")]
    pub const WAITS: u8 = 1;
    #[cfg(feature = "sound")]
    pub const ENDED: u8 = 2;
    #[cfg(feature = "sound")]
    pub const FOLLOWED: u8 = 3;
    #[cfg(feature = "sound")]
    pub const OFFLINE: u8 = 5;
    #[cfg(feature = "sound")]
    pub const NOT_FOUND: u8 = 6;
    pub const UNSUPPORTED: u8 = 7;
    #[cfg(feature = "sound")]
    pub const FAILED: u8 = 8;
    pub const SILENT: u8 = 9;
}

/// Whatever makes the sound of this program.
enum Deck {
    Silent(Silence),
    #[cfg(feature = "sound")]
    Heard(mosaic_media::Deck),
}

static DECK: Mutex<Option<Deck>> = Mutex::new(None);

/// Does something with the players. Nothing of the program runs meanwhile.
fn deck<R>(f: impl FnOnce(&mut Deck) -> R) -> R {
    let mut deck = DECK.lock().unwrap_or_else(PoisonError::into_inner);
    f(deck.get_or_insert_with(open))
}

/// Ends all sound, when the program does.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
fn close() {
    let deck = DECK.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(deck);
}

fn open() -> Deck {
    #[cfg(not(target_family = "wasm"))]
    crate::ops::at_end(close);
    // Tests and programs that nobody sees are quiet, and their players go by the clock.
    let is_seen = with(|rt| rt.fake.is_none());
    #[cfg(feature = "sound")]
    if let Some(output) = heard::output(is_seen) {
        return Deck::Heard(heard::open(output));
    }
    if is_seen {
        eprintln!("mosaic: this program is built without sound");
    }
    Deck::Silent(Silence {
        what: if is_seen {
            what::UNSUPPORTED
        } else {
            what::SILENT
        },
        said: HashMap::new(),
        waiting: HashMap::new(),
    })
}

/// Nothing is heard, and each player is told so.
struct Silence {
    what: u8,
    said: HashMap<i32, VecDeque<i32>>,
    waiting: HashMap<i32, Ticket>,
}

impl Silence {
    fn tell(&mut self, line: i32) {
        let Some(said) = self.said.get_mut(&line) else {
            return;
        };
        if said.is_empty() {
            return;
        }
        if let Some(ticket) = self.waiting.remove(&line)
            && let Some(number) = said.pop_front()
        {
            answer(ticket, self.what, number, 0.0, String::new());
        }
    }
}

/// On any thread.
fn answer(ticket: Ticket, what: u8, number: i32, place: f64, text: String) {
    let give = move |op| {
        let news = TapeNews {
            what,
            number,
            place,
            // Pictures of videos aren't shown yet.
            width: 0.0,
            height: 0.0,
            text: give_new(&text),
        };
        done(op, news);
    };
    arrive(Arrival::Answer(
        ticket,
        Answer::Other(Give(Box::new(give))),
    ));
}

#[cfg(feature = "sound")]
mod heard {
    use std::io;
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use mosaic_media::{Deck, How, Input, News, Output, Problem, Source, Told};

    use super::{answer, what};
    use crate::abi::c_text;
    use crate::ops::Ticket;
    use crate::runtime::with;

    /// Where the sound goes, if it goes anywhere.
    pub fn output(is_seen: bool) -> Option<Output> {
        #[cfg(feature = "headless")]
        if let Some(path) = std::env::var_os("MOSAIC_SOUND") {
            return Some(Output::Memory(super::kept::keep(path.into())));
        }
        is_seen.then_some(Output::System)
    }

    pub fn open(output: Output) -> Deck {
        let app = with(|rt| rt.app);
        // SAFETY: the program has it as long as it runs.
        let name = unsafe { c_text(app.title) }.to_owned();
        Deck::new(&name, output, source, Arc::new(tell))
    }

    /// What is at an address. Nothing is read yet.
    fn source(address: &str) -> Source {
        if let Some(place) = crate::services::files::place_of_asset(address) {
            return Source::file(place);
        }
        let url = address.to_owned();
        Source::new(address, move || load(&url))
    }

    /// It runs on a thread that may wait.
    fn load(address: &str) -> io::Result<Box<dyn Input>> {
        if !address.contains("://") {
            // It is in the package of an app for Android, or it isn't there.
            return match crate::services::files::read_asset(address) {
                Ok(bytes) => Ok(Box::new(Arc::<[u8]>::from(bytes))),
                Err(_) => Err(io::ErrorKind::NotFound.into()),
            };
        }
        let bytes = crate::services::http::load(address)?;
        Ok(Box::new(Arc::<[u8]>::from(bytes)))
    }

    /// On any thread.
    fn tell(ticket: Ticket, News { number, what: told }: News) {
        let ms = |length: Duration| length.as_secs_f64() * 1000.0;
        let (what, place, text) = match told {
            Told::Ready(length) => (what::READY, length.map_or(0.0, ms), String::new()),
            Told::Waits => (what::WAITS, 0.0, String::new()),
            Told::Ended => (what::ENDED, 0.0, String::new()),
            Told::Followed => (what::FOLLOWED, 0.0, String::new()),
            Told::Failed(Problem::Offline) => (what::OFFLINE, 0.0, String::new()),
            Told::Failed(Problem::NotFound) => (what::NOT_FOUND, 0.0, String::new()),
            Told::Failed(Problem::Unsupported) => (what::UNSUPPORTED, 0.0, String::new()),
            Told::Failed(Problem::Failed(why)) => (what::FAILED, 0.0, why),
        };
        answer(ticket, what, number, place, text);
    }

    pub fn time(ms: f64) -> Duration {
        // What isn't a number is 0.
        let all = Duration::from_secs(1 << 40);
        if ms >= all.as_secs_f64() * 1000.0 {
            return all;
        }
        Duration::try_from_secs_f64(ms / 1000.0).unwrap_or_default()
    }

    pub fn how(volume: f64, speed: f64, side: f64, moment: f64) -> How {
        // `moment` is by the clock that shows the date, and 0 for now.
        let at = (moment != 0.0).then(|| {
            let now = Instant::now();
            let since = SystemTime::now().duration_since(UNIX_EPOCH);
            // The clock of a program that nobody sees shows another date.
            let clock = if with(|rt| rt.fake.is_some()) {
                crate::services::clock::mos_clock_now()
            } else {
                since.unwrap_or_default().as_secs_f64() * 1000.0
            };
            let after = moment - clock;
            let late = now.checked_sub(time(-after)).unwrap_or(now);
            if after > 0.0 { now.checked_add(time(after)).unwrap_or(now) } else { late }
        });
        How {
            volume: volume as f32,
            speed: speed as f32,
            side: side as f32,
            at,
        }
    }
}

/// `MOSAIC_SOUND`: what a program without a window plays, as a file.
#[cfg(all(feature = "sound", feature = "headless"))]
mod kept {
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use mosaic_media::Memory;

    const RATE: u32 = 48_000;

    /// Hears everything at the speed at which it would sound, and writes it as raw samples: 32 bits as a float for the left ear, and then for the right.
    pub fn keep(path: PathBuf) -> Memory {
        let memory = Memory::new(RATE);
        let heard = memory.clone();
        let hear = move || -> std::io::Result<()> {
            let mut file = std::fs::File::create(path)?;
            let start = Instant::now();
            for part in 1.. {
                let frames = heard.hear(RATE as usize / 50);
                let bytes: Vec<u8> = frames
                    .iter()
                    .flatten()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                file.write_all(&bytes)?;
                let next = Duration::from_millis(20) * part;
                std::thread::sleep(next.saturating_sub(start.elapsed()));
            }
            Ok(())
        };
        std::thread::spawn(move || {
            if let Err(error) = hear() {
                eprintln!("mosaic: MOSAIC_SOUND: {error}");
            }
        });
        memory
    }
}

/// `tape.has_volume`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_has_volume() -> bool {
    true
}

/// `tape.load`
///
/// # Safety
/// `address` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_tape_load(
    line: i32,
    number: i32,
    address: TextRef,
    place: f64,
    runs: bool,
) {
    // SAFETY: the caller promises it.
    let address = unsafe { borrow(address) };
    deck(|deck| match deck {
        Deck::Silent(silence) => {
            if !address.is_empty() {
                silence.said.entry(line).or_default().push_back(number);
                silence.tell(line);
            }
        }
        #[cfg(feature = "sound")]
        Deck::Heard(deck) => deck.load(line, number, address, heard::time(place), runs),
    });
    let _ = (place, runs);
}

/// Does something with the players if there are any that can be heard.
#[cfg(feature = "sound")]
macro_rules! change {
    ($given:expr, $deck:ident => $change:expr) => {{
        let _ = $given;
        deck(|deck| {
            if let Deck::Heard($deck) = deck {
                $change
            }
        })
    }};
}

/// The same for programs without sound, for which nothing has to be done.
#[cfg(not(feature = "sound"))]
macro_rules! change {
    ($given:expr, $deck:ident => $change:expr) => {
        let _ = $given;
    };
}

/// `tape.follow`
///
/// # Safety
/// `address` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_tape_follow(line: i32, number: i32, address: TextRef) {
    // SAFETY: the caller promises it.
    let address = unsafe { borrow(address) };
    change!((line, number, address), deck => deck.follow(line, number, address));
}

/// `tape.run`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_run(line: i32, runs: bool) {
    change!((line, runs), deck => deck.run(line, runs));
}

/// `tape.move`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_move(line: i32, place: f64) {
    change!((line, place), deck => deck.move_to(line, heard::time(place)));
}

/// `tape.adjust`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_adjust(line: i32, volume: f64, speed: f64) {
    change!((line, volume, speed), deck => deck.adjust(line, volume as f32, speed));
}

/// `tape.close`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_close(line: i32) {
    deck(|deck| match deck {
        Deck::Silent(silence) => {
            silence.said.remove(&line);
            silence.waiting.remove(&line);
        }
        #[cfg(feature = "sound")]
        Deck::Heard(deck) => deck.close(line),
    });
}

/// `tape.news`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_next(op: *mut Op, line: i32) {
    let ticket = with(|rt| rt.ops.add_listening(op));
    deck(|deck| match deck {
        Deck::Silent(silence) => {
            silence.waiting.insert(line, ticket);
            silence.tell(line);
        }
        #[cfg(feature = "sound")]
        Deck::Heard(deck) => deck.news(line, ticket),
    });
}

/// `tape.place`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_place(op: *mut Op, line: i32) {
    let place = deck(|deck| match deck {
        Deck::Silent(_) => {
            let _ = line;
            0.0
        }
        #[cfg(feature = "sound")]
        Deck::Heard(deck) => deck.place(line).as_secs_f64() * 1000.0,
    });
    let ticket = with(|rt| rt.ops.add(op));
    let give = Give(Box::new(move |op| done(op, place)));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

/// `tape.begin`
///
/// # Safety
/// `address` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_tape_begin(
    sound: i32,
    address: TextRef,
    volume: f64,
    speed: f64,
    side: f64,
    moment: f64,
) {
    // SAFETY: the caller promises it.
    let address = unsafe { borrow(address) };
    change!((sound, address, volume, speed, side, moment), deck => {
        deck.begin(sound, address, heard::how(volume, speed, side, moment));
    });
}

/// `tape.end`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_end(sound: i32, fade: f64) {
    change!((sound, fade), deck => deck.end(sound, heard::time(fade)));
}

/// `tape.loudness`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_loudness(volume: f64) {
    change!(volume, deck => deck.loudness(volume as f32));
}
