//! What the microphone hears, as a recording in memory.
//!
//! Every system can give one channel with 24 000 samples a second, all that a voice has, so nothing is converted here. The device is only open while a
//! [`Recording`] goes on.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod linux;
#[cfg(windows)]
mod windows;

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::deck::Ticket;
use crate::threads;

/// Samples in a second.
const RATE: u32 = 24_000;
/// How many samples a level is about: 100 ms.
const PIECE: usize = RATE as usize / 10;
/// What is softer than so many dB counts as silence.
const FLOOR: f32 = 60.0;
/// How often somebody looks what has come.
const LOOK: Duration = Duration::from_millis(20);

/// Where the sound comes from.
#[derive(Clone, Debug, Default)]
pub enum Microphone {
    /// The one that the person has chosen.
    #[default]
    System,
    /// None at all, for tests: what these samples say, as fast as possible. It ends with them.
    Memory(Arc<[f32]>),
    /// None at all, for tests: this is why.
    Nothing(Refusal),
}

/// Why nothing can be recorded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refusal {
    /// The person or the system has said no.
    Refused,
    /// This system can't.
    Unsupported,
    /// There is no microphone.
    NotFound,
    /// Something else, in words of the system.
    Failed(String),
}

/// What happens to a recording.
#[derive(Clone, PartialEq, Debug)]
pub enum Captured {
    /// The device is open.
    Begun,
    /// How loud it was in the last 100 ms, from 0 for -60 dB to 1 for as loud as possible, and how long the recording is.
    Level(f32, Duration),
    /// It is over: a WAV file with one channel of 16 bits, and how long it is.
    Done(Vec<u8>, Duration),
    /// There will be none.
    Failed(Refusal),
    /// Nobody wants it any more: only [`Recordings`] say that.
    Cancelled,
}

/// How the program asks the person on Android, which needs its activity: this waits for the answer, on a thread that may.
#[cfg(target_os = "android")]
pub fn ask_with(ask: fn() -> bool) {
    android::ask_with(ask);
}

/// Takes samples from the thread of a device.
type Take = Box<dyn FnMut(&[f32]) + Send>;

/// An open device. It gives samples until it is dropped.
trait Device {
    /// Whether it is gone.
    fn is_lost(&self) -> bool;
}

const GOES_ON: u8 = 0;
const STOPS: u8 = 1;
const IS_CANCELLED: u8 = 2;

/// Whether somebody still wants the recording: for whoever waits for an answer of the person.
#[derive(Clone)]
struct Wanted(Arc<AtomicU8>);

impl Wanted {
    fn is_over(&self) -> bool {
        self.0.load(Ordering::Relaxed) != GOES_ON
    }

    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed) == IS_CANCELLED
    }
}

/// A recording that goes on. If it is dropped, the device closes and nothing is kept.
pub struct Recording(Wanted);

impl fmt::Debug for Recording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Recording")
    }
}

impl Recording {
    /// Begins one, which may have to ask the person first, and never waits. `tell` is called on another thread, and last with [`Captured::Done`] or
    /// [`Captured::Failed`].
    pub fn begin(
        name: &str,
        from: Microphone,
        at_most: Duration,
        tell: impl Fn(Captured) + Send + 'static,
    ) -> Self {
        let wanted = Wanted(Arc::new(AtomicU8::new(GOES_ON)));
        let (name, theirs) = (name.to_owned(), wanted.clone());
        let tell: Arc<Mutex<dyn Fn(Captured) + Send>> = Arc::new(Mutex::new(tell));
        let all = Arc::clone(&tell);
        let run = move || {
            let tell = all.lock().unwrap_or_else(PoisonError::into_inner);
            record(&name, &from, at_most, &theirs, &*tell);
        };
        if threads::begin("microphone", Box::new(run)).is_none() {
            let tell = tell.lock().unwrap_or_else(PoisonError::into_inner);
            tell(Captured::Failed(Refusal::Failed("no thread".to_owned())));
        }
        Self(wanted)
    }

    /// Ends it. What there is comes with [`Captured::Done`].
    pub fn stop(&self) {
        let Wanted(state) = &self.0;
        let _ = state.compare_exchange(GOES_ON, STOPS, Ordering::Relaxed, Ordering::Relaxed);
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // One that was stopped still gives what it has: nobody drops it before that but to cancel it.
        self.0.0.store(IS_CANCELLED, Ordering::Relaxed);
    }
}

type Tell = dyn Fn(Ticket, Captured) + Send + Sync;

/// What has happened to one of them, and who waits for that.
#[derive(Default)]
struct Told {
    news: VecDeque<Captured>,
    waits: Option<Ticket>,
}

impl Told {
    fn hand_out(&mut self) -> Option<(Ticket, Captured)> {
        self.waits?;
        let news = self.news.pop_front()?;
        Some((self.waits.take()?, news))
    }
}

/// Recordings by number, for programs that keep nothing else of them: the service `microphone` in `std/core/media.mos`, as [`Deck`](crate::Deck) is for `tape`.
pub struct Recordings {
    name: String,
    tell: Arc<Tell>,
    all: HashMap<i32, (Recording, Arc<Mutex<Told>>)>,
}

impl fmt::Debug for Recordings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Recordings").field(&self.all.len()).finish()
    }
}

impl Recordings {
    /// `tell` answers to [`Self::news`], on any thread.
    pub fn new(name: &str, tell: impl Fn(Ticket, Captured) + Send + Sync + 'static) -> Self {
        Self {
            name: name.to_owned(),
            tell: Arc::new(tell),
            all: HashMap::new(),
        }
    }

    /// Begins one.
    pub fn open(&mut self, number: i32, from: Microphone, at_most: Duration) {
        let told: Arc<Mutex<Told>> = Arc::default();
        let (theirs, tell) = (Arc::clone(&told), Arc::clone(&self.tell));
        let recording = Recording::begin(&self.name, from, at_most, move |news| {
            let next = {
                let mut told = theirs.lock().unwrap_or_else(PoisonError::into_inner);
                told.news.push_back(news);
                told.hand_out()
            };
            if let Some((ticket, news)) = next {
                tell(ticket, news);
            }
        });
        self.all.insert(number, (recording, told));
    }

    /// Ends one. With `keep`, what there is comes with [`Captured::Done`], and otherwise [`Captured::Cancelled`] comes.
    pub fn close(&mut self, number: i32, keep: bool) {
        if keep {
            if let Some((recording, _)) = self.all.get(&number) {
                recording.stop();
            }
            return;
        }
        let Some((_, told)) = self.all.remove(&number) else {
            return;
        };
        let waits = told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .waits
            .take();
        if let Some(ticket) = waits {
            (self.tell)(ticket, Captured::Cancelled);
        }
    }

    /// Answers with what happens next to one. One that was closed is cancelled.
    pub fn news(&mut self, number: i32, ticket: Ticket) {
        let next = match self.all.get(&number) {
            Some((_, told)) => {
                let mut told = told.lock().unwrap_or_else(PoisonError::into_inner);
                told.waits = Some(ticket);
                told.hand_out()
            }
            None => Some((ticket, Captured::Cancelled)),
        };
        if let Some((ticket, news)) = next {
            (self.tell)(ticket, news);
        }
    }
}

/// The samples so far.
struct Tape {
    samples: Vec<i16>,
    most: usize,
    /// How loud the loudest sample was since the last level.
    peak: f32,
}

fn lasts(samples: usize) -> Duration {
    Duration::from_millis(samples as u64 * 1000 / u64::from(RATE))
}

impl Tape {
    fn new(at_most: Duration) -> Self {
        Self {
            samples: Vec::new(),
            most: (at_most.as_secs_f64() * f64::from(RATE)) as usize,
            peak: 0.0,
        }
    }

    fn add(&mut self, new: &[f32], tell: &dyn Fn(Captured)) {
        let room = self.most - self.samples.len();
        for sample in &new[..new.len().min(room)] {
            self.peak = self.peak.max(sample.abs());
            self.samples.push((sample * 32_767.0).round() as i16);
            if self.samples.len().is_multiple_of(PIECE) {
                let level = 1.0 + 20.0 * self.peak.log10() / FLOOR;
                self.peak = 0.0;
                let level = if level > 0.0 { level.min(1.0) } else { 0.0 };
                tell(Captured::Level(level, lasts(self.samples.len())));
            }
        }
    }

    fn is_full(&self) -> bool {
        self.samples.len() == self.most
    }

    /// A WAV file.
    fn finish(self) -> Captured {
        let size = self.samples.len() as u32 * 2;
        let mut file = Vec::with_capacity(size as usize + 44);
        file.extend(b"RIFF");
        file.extend((size + 36).to_le_bytes());
        file.extend(b"WAVEfmt ");
        // Samples as they are and one channel, then 2 bytes for each frame and 16 bits for each sample.
        for number in [16, 1 | 1 << 16, RATE, RATE * 2, 2 | 16 << 16] {
            file.extend(number.to_le_bytes());
        }
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        file.extend(self.samples.iter().flat_map(|sample| sample.to_le_bytes()));
        Captured::Done(file, lasts(self.samples.len()))
    }
}

/// Everything from the question to the end.
fn record(
    name: &str,
    from: &Microphone,
    at_most: Duration,
    wanted: &Wanted,
    tell: &dyn Fn(Captured),
) {
    let mut tape = Tape::new(at_most);
    let samples = match from {
        Microphone::Memory(samples) => samples,
        Microphone::Nothing(why) => return tell(Captured::Failed(why.clone())),
        Microphone::System => return listen(name, tape, wanted, tell),
    };
    tell(Captured::Begun);
    for part in samples.chunks(PIECE) {
        if wanted.is_over() || tape.is_full() {
            break;
        }
        tape.add(part, tell);
    }
    if !wanted.is_cancelled() {
        tell(tape.finish());
    }
}

/// The same with a device.
fn listen(name: &str, mut tape: Tape, wanted: &Wanted, tell: &dyn Fn(Captured)) {
    let heard: Arc<Mutex<Vec<f32>>> = Arc::default();
    let new = Arc::clone(&heard);
    let take: Take = Box::new(move |samples| {
        let mut new = new.lock().unwrap_or_else(PoisonError::into_inner);
        new.extend_from_slice(samples);
    });
    let device = open(name, take, wanted);
    if wanted.is_cancelled() {
        return;
    }
    let device = match device {
        Ok(device) => device,
        Err(why) => return tell(Captured::Failed(why)),
    };
    tell(Captured::Begun);
    let take = || std::mem::take(&mut *heard.lock().unwrap_or_else(PoisonError::into_inner));
    while !wanted.is_over() && !tape.is_full() && !device.is_lost() {
        std::thread::sleep(LOOK);
        tape.add(&take(), tell);
    }
    drop(device);
    if !wanted.is_cancelled() {
        tape.add(&take(), tell);
        tell(tape.finish());
    }
}

/// Opens the microphone of the person, after asking for it where that is necessary.
fn open(name: &str, take: Take, wanted: &Wanted) -> Result<Box<dyn Device>, Refusal> {
    // Only some systems show the name, and only some ask.
    let _ = (name, wanted);
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    return linux::open(name, take);
    #[cfg(windows)]
    return windows::open(take);
    #[cfg(target_vendor = "apple")]
    return apple::open(take, wanted);
    #[cfg(target_os = "android")]
    return android::open(take, wanted);
    #[cfg(not(any(unix, windows)))]
    {
        drop(take);
        Err(Refusal::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    fn begin(from: Microphone, at_most: Duration) -> (Recording, Receiver<Captured>) {
        let (tell, told) = channel();
        let recording = Recording::begin("Test", from, at_most, move |news| {
            let _ = tell.send(news);
        });
        (recording, told)
    }

    /// One second at -20 dB, and then half a second of silence.
    fn speech() -> Microphone {
        let mut samples = vec![0.1; RATE as usize];
        samples.resize(RATE as usize * 3 / 2, 0.0);
        Microphone::Memory(samples.into())
    }

    #[test]
    fn what_is_heard_is_a_file() {
        let (_recording, told) = begin(speech(), Duration::from_secs(120));
        let all: Vec<Captured> = told.iter().collect();
        assert_eq!(all.first(), Some(&Captured::Begun));
        let levels: Vec<f32> = (all.iter())
            .filter_map(|news| match news {
                Captured::Level(level, _) => Some(*level),
                _ => None,
            })
            .collect();
        assert_eq!(levels.len(), 15);
        assert!((levels[0] - 2.0 / 3.0).abs() < 0.001, "{levels:?}");
        assert_eq!(levels[10..], [0.0; 5]);
        let Some(Captured::Done(file, length)) = all.last() else {
            panic!("{all:?}");
        };
        assert_eq!(*length, Duration::from_millis(1500));
        assert_eq!(file.len(), 44 + 72_000);
        let file: Arc<[u8]> = file.clone().into();
        #[cfg(feature = "wav")]
        {
            let mut decoder = crate::Decoder::open(file).expect("a sound file");
            assert_eq!((decoder.info().rate, decoder.info().channels), (RATE, 1));
            assert_eq!(decoder.info().frames, Some(36_000));
            let mut samples = [0.0f32; 100];
            decoder.read(&mut samples).expect("samples");
            assert!(samples.iter().all(|x| (x - 0.1).abs() < 0.001));
        }
        #[cfg(not(feature = "wav"))]
        drop(file);
    }

    #[test]
    fn it_ends_when_it_is_long_enough() {
        let (_recording, told) = begin(speech(), Duration::from_millis(250));
        let last = told.iter().last();
        assert!(
            matches!(&last, Some(Captured::Done(_, length)) if length.as_millis() == 250),
            "{last:?}"
        );
    }

    #[test]
    fn why_there_is_none() {
        let from = Microphone::Nothing(Refusal::Refused);
        let (_recording, told) = begin(from, Duration::from_secs(1));
        let all: Vec<Captured> = told.iter().collect();
        assert_eq!(all, [Captured::Failed(Refusal::Refused)]);
    }

    #[test]
    fn by_number() {
        let (tell, told) = channel();
        let tell = Mutex::new(tell);
        let mut all = Recordings::new("Test", move |ticket, news| {
            let _ = tell.lock().unwrap().send((ticket, news));
        });
        all.open(1, speech(), Duration::from_secs(1));
        let last = (0..).find(|ticket| {
            all.news(1, *ticket);
            let (of, news) = told.recv().expect("an answer");
            assert_eq!(of, *ticket);
            matches!(news, Captured::Done(..))
        });
        // It begins, has ten levels, and ends.
        assert_eq!(last, Some(11));
        all.news(1, 50);
        all.close(1, false);
        assert_eq!(told.recv(), Ok((50, Captured::Cancelled)));
        all.news(1, 51);
        assert_eq!(told.recv(), Ok((51, Captured::Cancelled)));
    }

    /// Never with the microphone of a computer: `tools/pretend.py` gives it a server of its own, or one of the kind of ALSA, in which a tone goes on.
    #[test]
    #[ignore = "needs a system that pretends to have a microphone"]
    fn a_tone_of_a_system() {
        assert!(std::env::var_os("MOSAIC_PRETENDS").is_some());
        let (_recording, told) = begin(Microphone::System, Duration::from_millis(600));
        let last = told.iter().last();
        let Some(Captured::Done(file, length)) = last else {
            panic!("{last:?}");
        };
        assert_eq!(length.as_millis(), 600);
        let samples = file[44..].as_chunks::<2>().0;
        let samples: Vec<i16> = samples.iter().map(|x| i16::from_le_bytes(*x)).collect();
        // A tone of 440 Hz goes up through the middle as often. The first tenth of a second can be the beginning.
        let half = &samples[samples.len() / 2..];
        let ups = half.windows(2).filter(|x| x[0] < 0 && x[1] >= 0).count();
        assert!((130..=134).contains(&ups), "{ups} waves in 300 ms");
    }
}
