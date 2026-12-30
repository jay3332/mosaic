//! Players and short sounds, as `tape` in `std/core/media.mos` asks for them. [`mosaic_media`] has them, in programs that play something.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use crate::abi::{Image, List, Op, TapeNews, TextRef};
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
    #[cfg(feature = "sound")]
    pub const PAUSE: u8 = 10;
    #[cfg(feature = "sound")]
    pub const RESUME: u8 = 11;
    #[cfg(feature = "sound")]
    pub const TOGGLE: u8 = 12;
    #[cfg(feature = "sound")]
    pub const NEXT: u8 = 13;
    #[cfg(feature = "sound")]
    pub const PREVIOUS: u8 = 14;
    #[cfg(feature = "sound")]
    pub const SEEK: u8 = 15;
    #[cfg(feature = "sound")]
    pub const STOP: u8 = 16;
}

/// Whatever makes the sound of this program.
enum Deck {
    Silent(Silence),
    #[cfg(feature = "sound")]
    Heard(Box<heard::Heard>),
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
    #[cfg(feature = "sound")]
    heard::hide(None);
    let deck = DECK.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(deck);
}

/// The same for a program that has stopped, perhaps in the middle of a call. It can be a part of another one, which goes on.
#[cfg(not(target_family = "wasm"))]
fn hush() {
    #[cfg(feature = "sound")]
    heard::hide(None);
    let deck = DECK.try_lock().ok().and_then(|mut deck| deck.take());
    drop(deck);
}

fn open() -> Deck {
    #[cfg(not(target_family = "wasm"))]
    {
        crate::ops::at_end(close);
        crate::stop::at_stop(hush);
    }
    // Tests and programs that nobody sees are quiet, and their players go by the clock.
    let is_seen = with(|rt| rt.fake.is_none());
    #[cfg(feature = "sound")]
    if let Some(output) = heard::open(is_seen) {
        return Deck::Heard(Box::new(output));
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
            answer(ticket, self.what, number, 0.0, (0, 0), String::new());
        }
    }
}

/// On any thread.
fn answer(
    ticket: Ticket,
    what: u8,
    number: i32,
    place: f64,
    (width, height): (u32, u32),
    text: String,
) {
    let give = move |op| {
        let news = TapeNews {
            what,
            number,
            place,
            width: width.into(),
            height: height.into(),
            text: give_new(&text),
        };
        done(op, news);
    };
    arrive(Arrival::Answer(ticket, Answer::Other(Give(Box::new(give)))));
}

#[cfg(feature = "sound")]
mod heard {
    use std::io;
    use std::sync::Arc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use std::cell::RefCell;

    use mosaic_media::{
        Controls, Deck, How, News, Output, Problem, Program, Shown, Source, Told, Wish,
    };

    use super::{answer, what};
    use crate::abi::c_text;
    use crate::ops::Ticket;
    use crate::runtime::with;

    /// The sound of a program that has some.
    pub struct Heard {
        pub deck: Deck,
        #[cfg(feature = "headless")]
        pub kept: Option<super::kept::Kept>,
    }

    impl Heard {
        pub fn now(&self) -> Instant {
            #[cfg(feature = "headless")]
            if let Some(kept) = &self.kept {
                return kept.memory.now();
            }
            Instant::now()
        }
    }

    /// `None` when nobody hears it.
    pub fn open(is_seen: bool) -> Option<Heard> {
        #[cfg(feature = "headless")]
        let kept = super::kept::Kept::wanted();
        #[cfg(feature = "headless")]
        let output = kept
            .as_ref()
            .map(|kept| Output::Memory(kept.memory.clone()));
        #[cfg(not(feature = "headless"))]
        let output = None;
        let output = output.or(is_seen.then_some(Output::System))?;
        let app = with(|rt| rt.app);
        // SAFETY: the program has it as long as it runs.
        let name = unsafe { c_text(app.title) };
        let deck = Deck::new(name, output, source, Arc::new(tell));
        #[cfg(feature = "picture")]
        let deck = match with(|rt| rt.app.films) {
            Some(films) => {
                // SAFETY: it is the function below.
                unsafe { films() };
                match WITH_FILMS.get() {
                    Some(more) => more(deck),
                    None => deck,
                }
            }
            None => deck,
        };
        Some(Heard {
            deck,
            #[cfg(feature = "headless")]
            kept,
        })
    }

    /// Set by `mos_tape_films`. Nothing else may name what shows pictures, so that a program that is only heard doesn't contain it.
    #[cfg(feature = "picture")]
    pub static WITH_FILMS: std::sync::OnceLock<fn(Deck) -> Deck> = std::sync::OnceLock::new();

    /// The pictures of players.
    #[cfg(feature = "picture")]
    pub static FILM: crate::images::Film = crate::images::Film {
        see: |line, is_seen| {
            super::deck(|deck| {
                if let super::Deck::Heard(heard) = deck {
                    heard.deck.show(line, is_seen);
                }
            });
        },
        next: |line, spare| {
            super::deck(|deck| match deck {
                super::Deck::Heard(heard) => heard.deck.frame(line, spare),
                super::Deck::Silent(_) => None,
            })
        },
        #[cfg(feature = "headless")]
        is_late: |line, _| {
            let deck = super::DECK
                .lock()
                .unwrap_or_else(super::PoisonError::into_inner);
            matches!(&*deck, Some(super::Deck::Heard(heard)) if heard.deck.is_late(line))
        },
    };

    /// What is at an address. Nothing is read yet.
    fn source(address: &str) -> Source {
        if let Some(place) = crate::services::files::place_of_asset(address) {
            return Source::file(place);
        }
        let url = address.to_owned();
        Source::whole(address, move || load(&url))
    }

    /// It runs on a thread that may wait.
    fn load(address: &str) -> io::Result<Arc<[u8]>> {
        if !address.contains("://") {
            // It is in the package of an app for Android, or it isn't there.
            return match crate::services::files::read_asset(address) {
                Ok(bytes) => Ok(bytes.into()),
                Err(_) => Err(io::ErrorKind::NotFound.into()),
            };
        }
        Ok(crate::services::http::load(address)?.into())
    }

    /// On any thread.
    fn tell(ticket: Ticket, News { number, what: told }: News) {
        let ms = |length: Duration| length.as_secs_f64() * 1000.0;
        let size = match told {
            Told::Ready(_, size) => size.unwrap_or_default(),
            _ => (0, 0),
        };
        let (what, place, text) = match told {
            Told::Ready(length, _) => (what::READY, length.map_or(0.0, ms), String::new()),
            Told::Waits => (what::WAITS, 0.0, String::new()),
            Told::Ended => (what::ENDED, 0.0, String::new()),
            Told::Followed => (what::FOLLOWED, 0.0, String::new()),
            Told::Failed(Problem::Offline) => (what::OFFLINE, 0.0, String::new()),
            Told::Failed(Problem::NotFound) => (what::NOT_FOUND, 0.0, String::new()),
            Told::Failed(Problem::Unsupported) => (what::UNSUPPORTED, 0.0, String::new()),
            Told::Failed(Problem::Failed(why)) => (what::FAILED, 0.0, why),
            Told::Wished(wish) => {
                let (what, place) = match wish {
                    Wish::Pause => (what::PAUSE, 0.0),
                    Wish::Resume => (what::RESUME, 0.0),
                    Wish::Toggle => (what::TOGGLE, 0.0),
                    Wish::Next => (what::NEXT, 0.0),
                    Wish::Previous => (what::PREVIOUS, 0.0),
                    Wish::Seek(place) => (what::SEEK, ms(place)),
                    Wish::Stop => (what::STOP, 0.0),
                    Wish::Skip(_) | Wish::Raise => unreachable!("the deck keeps these"),
                };
                (what, place, String::new())
            }
        };
        answer(ticket, what, number, place, size, text);
    }

    thread_local! {
        /// What the system shows of a player, with its number. It belongs to the thread that has the windows, as the program does.
        static CONTROLS: RefCell<Option<(i32, Controls)>> = const { RefCell::new(None) };
    }

    impl Heard {
        pub fn show(&mut self, line: i32, shown: &Shown) {
            // Nobody presses a key for a program that isn't seen.
            #[cfg(feature = "headless")]
            if self.kept.is_some() {
                return;
            }
            CONTROLS.with_borrow_mut(|controls| {
                controls.take_if(|(own, _)| *own != line);
                let (_, controls) = controls.get_or_insert_with(|| {
                    let app = with(|rt| rt.app);
                    // SAFETY: the program has them as long as it runs.
                    let (name, id) = unsafe { (c_text(app.title), c_text(app.id)) };
                    let program = Program {
                        name,
                        id,
                        window: None,
                    };
                    (line, Controls::new(program, self.deck.asked(line)))
                });
                controls.show(Some(shown));
            });
        }
    }

    /// Shows nothing of this player any more, or of none.
    pub fn hide(line: Option<i32>) {
        CONTROLS.with(|controls| {
            // The program can have stopped while it was about to show something.
            if let Ok(mut controls) = controls.try_borrow_mut() {
                controls.take_if(|(own, _)| line.is_none_or(|line| *own == line));
            }
        });
    }

    pub fn time(ms: f64) -> Duration {
        // What isn't a number is 0.
        let all = Duration::from_secs(1 << 40);
        if ms >= all.as_secs_f64() * 1000.0 {
            return all;
        }
        Duration::try_from_secs_f64(ms / 1000.0).unwrap_or_default()
    }

    pub fn how(volume: f64, speed: f64, side: f64, moment: f64, now: Instant) -> How {
        // `moment` is by the clock that shows the date, and 0 for now.
        let at = (moment != 0.0).then(|| {
            let since = SystemTime::now().duration_since(UNIX_EPOCH);
            // The clock of a program that nobody sees shows another date.
            let clock = if with(|rt| rt.fake.is_some()) {
                crate::services::clock::mos_clock_now()
            } else {
                since.unwrap_or_default().as_secs_f64() * 1000.0
            };
            let after = moment - clock;
            let late = now.checked_sub(time(-after)).unwrap_or(now);
            if after > 0.0 {
                now.checked_add(time(after)).unwrap_or(now)
            } else {
                late
            }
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
    use std::path::PathBuf;

    use mosaic_media::{Frame, Memory};

    const RATE: u32 = 48_000;

    /// Everything that was to be heard.
    pub struct Kept {
        pub memory: Memory,
        path: PathBuf,
        frames: Vec<Frame>,
        /// ms that have passed for the program.
        passed: f64,
    }

    impl Kept {
        pub fn wanted() -> Option<Self> {
            let path = crate::front::var("MOSAIC_SOUND")?;
            Some(Self {
                memory: Memory::new(RATE),
                path: path.into(),
                frames: Vec::new(),
                passed: 0.0,
            })
        }

        pub fn pass(&mut self, ms: f64) {
            self.passed += ms;
            let all = (self.passed * f64::from(RATE) / 1000.0) as usize;
            let next = self.memory.hear(all.saturating_sub(self.frames.len()));
            self.frames.extend(next);
        }
    }

    impl Drop for Kept {
        /// Writes a WAV file with the samples as they are.
        fn drop(&mut self) {
            let size = self.frames.len() as u32 * 8;
            let mut file = Vec::with_capacity(size as usize + 44);
            let numbers = |file: &mut Vec<u8>, all: &[u32]| {
                all.iter().for_each(|n| file.extend(n.to_le_bytes()));
            };
            file.extend(b"RIFF");
            numbers(&mut file, &[size + 36]);
            file.extend(b"WAVEfmt ");
            // 3 stands for floats and 2 for the ears, then 8 bytes for each frame and 32 bits for each sample.
            numbers(&mut file, &[16, 3 | 2 << 16, RATE, RATE * 8, 8 | 32 << 16]);
            file.extend(b"data");
            numbers(&mut file, &[size]);
            for sample in self.frames.iter().flatten() {
                file.extend(sample.to_le_bytes());
            }
            if let Err(error) = std::fs::write(&self.path, file) {
                eprintln!("mosaic: {}: {error}", self.path.display());
            }
        }
    }
}

/// Lets time pass for the sound of a program without a window. `false` if nobody listens.
#[cfg(feature = "headless")]
pub(crate) fn pass(ms: f64) -> bool {
    #[cfg(feature = "sound")]
    {
        let mut deck = DECK.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(Deck::Heard(heard)) = &mut *deck
            && let Some(kept) = &mut heard.kept
        {
            kept.pass(ms);
            return true;
        }
    }
    let _ = ms;
    false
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
        Deck::Heard(heard) => heard
            .deck
            .load(line, number, address, heard::time(place), runs),
    });
    let _ = (place, runs);
}

/// Does something with the players if there are any that can be heard.
#[cfg(feature = "sound")]
macro_rules! change {
    ($given:expr, $deck:ident => $change:expr) => {{
        let _ = $given;
        deck(|deck| {
            if let Deck::Heard(heard) = deck {
                let $deck = &mut heard.deck;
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
        Deck::Heard(heard) => {
            heard.deck.close(line);
            heard::hide(Some(line));
        }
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
        Deck::Heard(heard) => heard.deck.news(line, ticket),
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
        Deck::Heard(heard) => heard.deck.place(line).as_secs_f64() * 1000.0,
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
    #[cfg(feature = "sound")]
    deck(|deck| {
        if let Deck::Heard(heard) = deck {
            let how = heard::how(volume, speed, side, moment, heard.now());
            heard.deck.begin(sound, address, how);
        }
    });
    #[cfg(not(feature = "sound"))]
    let _ = (sound, address, volume, speed, side, moment);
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

/// `tape.hold`
///
/// # Safety
/// `address` is a string of the program, and `data` a list of its bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_tape_hold(address: TextRef, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let (address, data) = unsafe { (borrow(address), List::items(data)) };
    change!((address, data), deck => deck.hold(address, data.into()));
}

/// `tape.show`
///
/// # Safety
/// The texts are strings of the program, and `cover` is one of its pictures or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_tape_show(
    line: i32,
    title: TextRef,
    by: TextRef,
    album: TextRef,
    cover: *const Image,
    length: f64,
    place: f64,
    speed: f64,
    runs: bool,
    has_next: bool,
) {
    #[cfg(feature = "sound")]
    {
        // SAFETY: the caller promises it.
        let (texts, cover) = unsafe {
            let texts = [title, by, album].map(|text| borrow(text).to_owned());
            (texts, crate::convert::image(cover))
        };
        let [title, by, album] = texts;
        let shown = mosaic_media::Shown {
            title,
            by,
            album,
            cover: with(|rt| rt.images.file_of(cover)).map(Into::into),
            length: (length > 0.0).then(|| heard::time(length)),
            position: heard::time(place),
            speed,
            is_running: runs,
            has_next,
            has_previous: true,
        };
        deck(|deck| {
            if let Deck::Heard(heard) = deck {
                heard.show(line, &shown);
            }
        });
    }
    #[cfg(not(feature = "sound"))]
    let _ = (
        line, title, by, album, cover, length, place, speed, runs, has_next,
    );
}

/// `tape.show_nothing`
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_show_nothing(line: i32) {
    #[cfg(feature = "sound")]
    heard::hide(Some(line));
    #[cfg(not(feature = "sound"))]
    let _ = line;
}

/// Players show pictures from now on. A program that has some calls this before the first player begins.
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_films() {
    #[cfg(feature = "picture")]
    heard::WITH_FILMS.get_or_init(|| {
        |deck| deck.with_pictures(|line| crate::images::frame_is_there(line, &heard::FILM))
    });
}

/// `tape.picture`: what a player shows now, and whatever it shows later.
#[unsafe(no_mangle)]
pub extern "C" fn mos_tape_picture(line: i32) -> *mut Image {
    #[cfg(feature = "picture")]
    {
        crate::images::live(line, &heard::FILM)
    }
    #[cfg(not(feature = "picture"))]
    {
        let _ = line;
        crate::images::mos_image_still(0.0, 0.0)
    }
}
