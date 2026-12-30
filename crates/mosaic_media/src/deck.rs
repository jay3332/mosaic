//! Players and short sounds by number, for programs that keep nothing else of them: the service `tape` in `std/core/media.mos`, for the interpreter and
//! for native programs.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use crate::control::Wish;
use crate::output::Output;
#[cfg(feature = "picture")]
use crate::picture::{
    Picture,
    reel::{Place, Reel, Said},
};
use crate::play::{How, Player, Playing, Problem, Sound, State, Track};
use crate::source::Source;

/// What has happened to a recording.
#[derive(Clone, PartialEq, Debug)]
pub struct News {
    /// The number that the program has given to the recording.
    pub number: i32,
    /// What.
    pub what: Told,
}

/// What can happen.
#[derive(Clone, PartialEq, Debug)]
pub enum Told {
    /// It can be heard, and is this long. A video has a size, in pixels.
    Ready(Option<Duration>, Option<(u32, u32)>),
    /// There is no data at the moment.
    Waits,
    /// It is over.
    Ended,
    /// It has begun by itself, after the one before.
    Followed,
    /// It can't be played.
    Failed(Problem),
    /// Somebody wants this who isn't at the window: see [`Deck::asked`].
    Wished(Wish),
}

/// Something that waits for news, as whoever has the deck calls it.
pub type Ticket = u64;

/// How many short sounds are remembered, so that they can be ended. Fewer can sound or wait.
const MOST_SOUNDS: usize = 256;

type Open = dyn Fn(&str) -> Source + Send;
type Tell = dyn Fn(Ticket, News) + Send + Sync;
/// Hears that a player has a new picture for [`Deck::frame`].
#[cfg(feature = "picture")]
type See = dyn Fn(i32) + Send + Sync;
/// Begins to show the pictures of a recording.
#[cfg(feature = "picture")]
type Begin = fn(Source, Place, Box<dyn Fn(Said) + Send>) -> Reel;
/// The same for a player.
#[cfg(feature = "picture")]
type Show = dyn Fn(&Player, i32, &Source) -> Reel + Send;

/// Everything of a program that sounds. Nothing is opened before something plays.
pub struct Deck {
    sound: Sound,
    open: Box<Open>,
    tell: Arc<Tell>,
    lines: HashMap<i32, Arc<Mutex<Line>>>,
    sounds: VecDeque<(i32, Playing)>,
    /// Data that the next call with its address means.
    held: Option<(String, Arc<[u8]>)>,
    #[cfg(feature = "picture")]
    see: Option<Watch>,
}

/// Who sees the pictures, and what makes them. Nothing else may name that, so that a program that is only heard doesn't contain it.
#[cfg(feature = "picture")]
#[derive(Clone)]
struct Watch {
    see: Arc<See>,
    begin: Begin,
}

impl fmt::Debug for Deck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Deck")
            .field("lines", &self.lines.len())
            .finish_non_exhaustive()
    }
}

/// One player.
struct Line {
    player: Player,
    /// The recording that it is at, if it has one.
    number: Option<i32>,
    /// The one that comes after it.
    next: Option<i32>,
    /// What was told last about the one that it is at.
    told: Option<Told>,
    news: VecDeque<News>,
    waits: Option<Ticket>,
    #[cfg(feature = "picture")]
    pictures: Pictures,
}

/// What a player shows.
#[cfg(feature = "picture")]
#[derive(Default)]
struct Pictures {
    reel: Option<Reel>,
    /// Makes a reel for a recording.
    open: Option<Box<Show>>,
    /// What comes next, and its number.
    next: Option<(i32, Source)>,
    is_seen: bool,
    runs: bool,
}

#[cfg(feature = "picture")]
impl Pictures {
    fn begin(&mut self, player: &Player, number: i32, source: &Source) {
        // The endings of what is only heard. Nothing has to be opened for them.
        let ending = source.name().rsplit('.').next().unwrap_or_default();
        let is_sound = ["mp3", "wav", "flac", "ogg", "opus", "m4a"]
            .iter()
            .any(|known| ending.eq_ignore_ascii_case(known));
        self.reel = None;
        if let Some(open) = self.open.as_ref().filter(|_| !is_sound) {
            let reel = open(player, number, source);
            reel.run(self.runs);
            reel.set_seen(self.is_seen);
            self.reel = Some(reel);
        }
    }
}

fn lock(line: &Mutex<Line>) -> MutexGuard<'_, Line> {
    line.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Line {
    /// Notes what is new.
    fn look(&mut self) {
        let State {
            track,
            length,
            is_waiting,
            is_ended,
            problem,
            ..
        } = self.player.state();
        let Some(number) = track.map(|track| track as i32) else {
            return;
        };
        if self.number != Some(number) {
            // Anything else is about a recording that was taken away.
            if self.next != Some(number) {
                return;
            }
            self.number = self.next.take();
            #[cfg(feature = "picture")]
            if let Some((_, source)) = self.pictures.next.take_if(|(own, _)| *own == number) {
                self.pictures.begin(&self.player, number, &source);
            }
            self.told = None;
            self.news.push_back(News {
                number,
                what: Told::Followed,
            });
        }
        let what = match problem {
            Some(problem) => Told::Failed(problem),
            None if is_ended => Told::Ended,
            None if is_waiting => Told::Waits,
            None => Told::Ready(length, self.size()),
        };
        if self.told.as_ref() != Some(&what) {
            self.told = Some(what.clone());
            self.news.push_back(News { number, what });
        }
    }

    #[cfg(feature = "picture")]
    fn size(&self) -> Option<(u32, u32)> {
        self.pictures.reel.as_ref().and_then(Reel::size)
    }

    #[cfg(not(feature = "picture"))]
    fn size(&self) -> Option<(u32, u32)> {
        None
    }

    /// Gives the next news to whoever waits for them.
    fn hand_out(&mut self) -> Option<(Ticket, News)> {
        self.waits?;
        let news = self.news.pop_front()?;
        Some((self.waits.take()?, news))
    }
}

impl Deck {
    /// `open` finds what is at an address, and must not wait: a [`Source`] reads nothing before it is played. `tell` answers to [`Self::news`], on
    /// any thread.
    pub fn new(
        name: &str,
        output: Output,
        open: impl Fn(&str) -> Source + Send + 'static,
        tell: Arc<Tell>,
    ) -> Self {
        Self {
            sound: Sound::new(name, output),
            open: Box::new(open),
            tell,
            lines: HashMap::new(),
            sounds: VecDeque::new(),
            held: None,
            #[cfg(feature = "picture")]
            see: None,
        }
    }

    /// Shows the pictures of videos too. `see` hears that a player has a new one, on any thread, and not again before [`Self::frame`] has taken it.
    #[cfg(feature = "picture")]
    #[must_use]
    pub fn with_pictures(mut self, see: impl Fn(i32) + Send + Sync + 'static) -> Self {
        self.see = Some(Watch {
            see: Arc::new(see),
            begin: Reel::new,
        });
        self
    }

    /// Whether somebody sees the pictures of a player. While nobody does, none are made.
    #[cfg(feature = "picture")]
    pub fn show(&mut self, line: i32, is_seen: bool) {
        if !self.lines.contains_key(&line) {
            self.lines.insert(line, self.new_line(line));
        }
        if let Some(mut line) = self.line(line) {
            line.pictures.is_seen = is_seen;
            if let Some(reel) = &line.pictures.reel {
                reel.set_seen(is_seen);
            }
        }
    }

    /// The newest picture of a player, if there is one since the last call. `spare` is the memory of one that nobody needs any more, or nothing.
    #[cfg(feature = "picture")]
    pub fn frame(&self, line: i32, spare: Option<Vec<u32>>) -> Option<Picture> {
        let line = self.line(line)?;
        let reel = line.pictures.reel.as_ref()?;
        if let Some(spare) = spare {
            reel.give_back(spare);
        }
        reel.take()
    }

    /// Whether a player is about to show another picture for the place where it is. A test waits for that.
    #[cfg(feature = "picture")]
    pub fn is_late(&self, line: i32) -> bool {
        let place = self.place(line);
        let Some(line) = self.line(line) else {
            return false;
        };
        (line.pictures.reel.as_ref()).is_some_and(|reel| reel.is_late(place))
    }

    /// The next call that names this address means this data.
    pub fn hold(&mut self, address: &str, data: Arc<[u8]>) {
        self.held = Some((address.to_owned(), data));
    }

    fn source(&mut self, address: &str) -> Option<Source> {
        if address.is_empty() {
            return None;
        }
        Some(match self.held.take_if(|(held, _)| held == address) {
            Some((_, data)) => Source::memory(address, data),
            None => (self.open)(address),
        })
    }

    /// Gives what somebody wants from outside the window to a player, among its news: for [`Controls`](crate::Controls).
    pub fn asked(&mut self, line: i32) -> impl Fn(Wish) + Send + Sync + 'static {
        if !self.lines.contains_key(&line) {
            self.lines.insert(line, self.new_line(line));
        }
        let (line, tell) = (Arc::downgrade(&self.lines[&line]), Arc::clone(&self.tell));
        move |wish| {
            let Some(line) = line.upgrade() else { return };
            let news = {
                let mut line = lock(&line);
                let place = line.player.state().position;
                let wish = match wish {
                    Wish::Skip(seconds) => {
                        let to = place.as_secs_f64() + seconds;
                        Wish::Seek(Duration::try_from_secs_f64(to).unwrap_or_default())
                    }
                    // A window isn't for a player.
                    Wish::Raise => return,
                    wish => wish,
                };
                let number = line.number.unwrap_or_default();
                let what = Told::Wished(wish);
                line.news.push_back(News { number, what });
                line.hand_out()
            };
            if let Some((ticket, news)) = news {
                tell(ticket, news);
            }
        }
    }

    fn new_line(&self, own: i32) -> Arc<Mutex<Line>> {
        #[cfg(not(feature = "picture"))]
        let _ = own;
        let tell = Arc::clone(&self.tell);
        Arc::new_cyclic(|line: &Weak<Mutex<Line>>| {
            let line = line.clone();
            #[cfg(feature = "picture")]
            let theirs = line.clone();
            // Threads of the player call this, and never while they are asked for something.
            let player = self.sound.player(move || {
                let Some(line) = line.upgrade() else { return };
                let news = {
                    let mut line = lock(&line);
                    line.look();
                    line.hand_out()
                };
                if let Some((ticket, news)) = news {
                    tell(ticket, news);
                }
            });
            Mutex::new(Line {
                player,
                number: None,
                next: None,
                told: None,
                news: VecDeque::new(),
                waits: None,
                #[cfg(feature = "picture")]
                pictures: self.pictures(own, &theirs),
            })
        })
    }

    #[cfg(feature = "picture")]
    fn pictures(&self, own: i32, line: &Weak<Mutex<Line>>) -> Pictures {
        let Some(Watch { see, begin }) = self.see.clone() else {
            return Pictures::default();
        };
        let (line, tell) = (line.clone(), Arc::clone(&self.tell));
        let open = move |player: &Player, number: i32, source: &Source| {
            let (line, tell, see) = (line.clone(), Arc::clone(&tell), Arc::clone(&see));
            let place = Box::new(player.place_of(number as u64));
            let told = move |said| match said {
                Said::Picture => see(own),
                Said::Size => {
                    let Some(line) = line.upgrade() else { return };
                    let news = {
                        let mut line = lock(&line);
                        line.look();
                        line.hand_out()
                    };
                    if let Some((ticket, news)) = news {
                        tell(ticket, news);
                    }
                }
            };
            begin(source.clone(), place, Box::new(told))
        };
        Pictures {
            open: Some(Box::new(open)),
            ..Pictures::default()
        }
    }

    fn line(&self, line: i32) -> Option<MutexGuard<'_, Line>> {
        self.lines.get(&line).map(|line| lock(line))
    }

    /// Plays another recording in place of the one before, or nothing if the address is empty.
    pub fn load(&mut self, line: i32, number: i32, address: &str, place: Duration, runs: bool) {
        if !self.lines.contains_key(&line) {
            self.lines.insert(line, self.new_line(line));
        }
        let source = self.source(address);
        let Some(mut line) = self.line(line) else {
            return;
        };
        line.next = None;
        line.told = None;
        line.news.clear();
        let Some(source) = source else {
            line.number = None;
            line.player.stop();
            #[cfg(feature = "picture")]
            {
                line.pictures.reel = None;
            }
            return;
        };
        line.number = Some(number);
        let track = Track {
            id: number as u64,
            source,
        };
        #[cfg(feature = "picture")]
        let source = track.source.clone();
        line.player.play(track, place);
        #[cfg(feature = "picture")]
        {
            let line = &mut *line;
            line.pictures.next = None;
            line.pictures.runs = runs;
            line.pictures.begin(&line.player, number, &source);
        }
        if !runs {
            line.player.pause();
        }
    }

    /// What comes after it without a gap, or nothing if the address is empty.
    pub fn follow(&mut self, line: i32, number: i32, address: &str) {
        let source = self.source(address);
        if let Some(mut line) = self.line(line) {
            line.next = source.is_some().then_some(number);
            #[cfg(feature = "picture")]
            {
                line.pictures.next = source.clone().map(|source| (number, source));
            }
            let track = source.map(|source| Track {
                id: number as u64,
                source,
            });
            line.player.follow(track.into_iter().collect());
        }
    }

    /// Goes on, or holds it.
    pub fn run(&mut self, line: i32, runs: bool) {
        if let Some(mut line) = self.line(line) {
            if runs {
                line.player.resume();
            } else {
                line.player.pause();
            }
            #[cfg(feature = "picture")]
            {
                line.pictures.runs = runs;
                if let Some(reel) = &line.pictures.reel {
                    reel.run(runs);
                }
            }
        }
    }

    /// Goes to a place.
    pub fn move_to(&mut self, line: i32, place: Duration) {
        if let Some(mut line) = self.line(line) {
            line.player.seek(place);
            #[cfg(feature = "picture")]
            if let Some(reel) = &line.pictures.reel {
                reel.jump();
            }
        }
    }

    /// How loud and how fast it is, also for all that it plays later.
    pub fn adjust(&mut self, line: i32, volume: f32, speed: f64) {
        if !self.lines.contains_key(&line) {
            self.lines.insert(line, self.new_line(line));
        }
        if let Some(mut line) = self.line(line) {
            line.player.set_volume(volume);
            line.player.set_speed(speed);
        }
    }

    /// Ends a player. Who waits for its news gets none any more.
    pub fn close(&mut self, line: i32) {
        self.lines.remove(&line);
    }

    /// Answers with the next news about a player, at once if there are some.
    pub fn news(&mut self, line: i32, ticket: Ticket) {
        if !self.lines.contains_key(&line) {
            self.lines.insert(line, self.new_line(line));
        }
        let news = self.line(line).and_then(|mut line| {
            line.waits = Some(ticket);
            line.look();
            line.hand_out()
        });
        if let Some((ticket, news)) = news {
            (self.tell)(ticket, news);
        }
    }

    /// Where a player is.
    pub fn place(&self, line: i32) -> Duration {
        let state = self.line(line).map(|line| line.player.state());
        state.map_or(Duration::ZERO, |state| state.position)
    }

    /// Begins a short sound with a number of its own.
    pub fn begin(&mut self, sound: i32, address: &str, how: How) {
        let Some(source) = self.source(address) else {
            return;
        };
        let playing = self.sound.play(&source, how);
        if self.sounds.len() == MOST_SOUNDS {
            self.sounds.pop_front();
        }
        self.sounds.push_back((sound, playing));
    }

    /// Ends the short sound with this number, or all of them for 0.
    pub fn end(&mut self, sound: i32, fade: Duration) {
        let engine = &self.sound;
        self.sounds.retain(|(number, playing)| {
            let is_meant = sound == 0 || *number == sound;
            if is_meant {
                engine.stop(*playing, fade);
            }
            !is_meant
        });
    }

    /// How loud all short sounds are.
    pub fn loudness(&mut self, volume: f32) {
        self.sound.set_volume(volume);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;
    use crate::output::Memory;

    /// A mono file with 1000 samples in a second, all of them as loud.
    fn file(ms: usize) -> Arc<[u8]> {
        let data = 0.5f32.to_le_bytes().repeat(ms);
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x03\0\x01\0".to_vec();
        bytes.extend([1000u32, 4000].map(u32::to_le_bytes).concat());
        bytes.extend(b"\x04\0\x20\0data");
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
        bytes.into()
    }

    fn deck() -> (Deck, Memory, Receiver<(Ticket, News)>) {
        let memory = Memory::new(48_000);
        let (tell, told) = channel();
        let tell = Mutex::new(tell);
        let tell = move |ticket, news| {
            let _ = tell.lock().unwrap().send((ticket, news));
        };
        // The address is the length.
        let open = |address: &str| match address.parse() {
            Ok(ms) => Source::memory(address, file(ms)),
            Err(_) => Source::file(address),
        };
        let deck = Deck::new("Test", Output::Memory(memory.clone()), open, Arc::new(tell));
        (deck, memory, told)
    }

    /// Asks until this comes.
    fn hear_until(
        deck: &mut Deck,
        memory: &Memory,
        told: &Receiver<(Ticket, News)>,
        wanted: &News,
    ) {
        for ticket in 0..200 {
            deck.news(1, ticket);
            loop {
                memory.hear(4800);
                if let Ok((of, news)) = told.recv_timeout(Duration::from_millis(20)) {
                    assert_eq!(of, ticket);
                    if news == *wanted {
                        return;
                    }
                    break;
                }
            }
        }
        panic!("{wanted:?} doesn't come");
    }

    #[test]
    fn one_after_the_other() {
        let (mut deck, memory, told) = deck();
        let news = |number, what| News { number, what };
        deck.load(1, 1, "300", Duration::ZERO, true);
        deck.follow(1, 2, "500");
        let ready = |ms| Told::Ready(Some(Duration::from_millis(ms)), None);
        hear_until(&mut deck, &memory, &told, &news(1, ready(300)));
        hear_until(&mut deck, &memory, &told, &news(2, Told::Followed));
        hear_until(&mut deck, &memory, &told, &news(2, ready(500)));
        hear_until(&mut deck, &memory, &told, &news(2, Told::Ended));
        assert_eq!(deck.place(1), Duration::from_millis(500));
        // The same place again, with another number.
        deck.load(1, 3, "500", Duration::from_millis(200), false);
        hear_until(&mut deck, &memory, &told, &news(3, ready(500)));
        assert_eq!(deck.place(1), Duration::from_millis(200));
        deck.load(1, 4, "/no/such/file.wav", Duration::ZERO, true);
        hear_until(
            &mut deck,
            &memory,
            &told,
            &news(4, Told::Failed(Problem::NotFound)),
        );
        deck.close(1);
        assert_eq!(deck.place(1), Duration::ZERO);
    }

    #[test]
    fn short_sounds_end_by_their_number() {
        let (mut deck, memory, _told) = deck();
        let how = How {
            volume: 0.5,
            ..How::default()
        };
        deck.begin(7, "5000", how);
        deck.begin(8, "5000", how);
        let loud = |memory: &Memory| memory.hear(9600).last().unwrap()[0];
        assert!((loud(&memory) - 0.5).abs() < 0.01);
        deck.end(7, Duration::ZERO);
        assert!((loud(&memory) - 0.25).abs() < 0.01);
        deck.end(0, Duration::ZERO);
        assert_eq!(loud(&memory), 0.0);
    }

    #[test]
    fn data_in_memory_and_keys() {
        let (mut deck, memory, told) = deck();
        deck.hold("mine", file(400));
        // Another address doesn't take it.
        deck.load(1, 1, "300", Duration::ZERO, false);
        deck.load(1, 2, "mine", Duration::from_millis(100), false);
        let news = |number, what| News { number, what };
        let ready = Told::Ready(Some(Duration::from_millis(400)), None);
        hear_until(&mut deck, &memory, &told, &news(2, ready));
        let ask = deck.asked(1);
        ask(Wish::Next);
        ask(Wish::Skip(0.2));
        hear_until(
            &mut deck,
            &memory,
            &told,
            &news(2, Told::Wished(Wish::Next)),
        );
        let to = Told::Wished(Wish::Seek(Duration::from_millis(300)));
        hear_until(&mut deck, &memory, &told, &news(2, to));
        deck.close(1);
        ask(Wish::Pause);
        assert!(told.try_recv().is_err());
    }
}
