//! From the bytes of a file to samples.
//!
//! Files come from strangers. So these decoders are safe Rust, a damaged part of a file is skipped or silent, and how much
//! memory they ask for doesn't depend on what a file claims.

#[cfg(any(feature = "flac", feature = "mp3", feature = "vorbis"))]
mod bits;
#[cfg(feature = "flac")]
mod flac;
mod input;
#[cfg(feature = "vorbis")]
mod mdct;
#[cfg(feature = "mp3")]
mod mp3;
#[cfg(feature = "vorbis")]
mod ogg;
#[cfg(feature = "system")]
pub(crate) mod system;
#[cfg(feature = "vorbis")]
mod vorbis;
#[cfg(feature = "wav")]
mod wav;

use std::{fmt, io};

pub use input::Input;
use input::Reader;

/// The kinds of files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// Samples as they are.
    Wav,
    /// Smaller, and the same samples.
    Flac,
    /// Layer 3 of MPEG 1, 2 or 2.5.
    Mp3,
    /// Vorbis in Ogg.
    Vorbis,
    /// Another that the system knows, such as AAC.
    Other,
}

/// What is in a file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Info {
    /// What kind of file it is.
    pub format: Format,
    /// How many samples a second has.
    pub rate: u32,
    /// 1 or 2 for a [`Decoder`], which mixes more of them into two.
    pub channels: u8,
    /// How many samples each channel has, if the file or its length tells.
    pub frames: Option<u64>,
}

/// Why a file can't be played.
#[derive(Debug)]
pub enum Error {
    /// The disk or the network failed.
    Input(io::Error),
    /// It isn't a sound file, or one of a kind that nobody here knows.
    Unknown,
    /// A known kind of file, but in a form that nobody here can decode.
    Unsupported,
    /// Something at its beginning is wrong, so that nothing can be played.
    Damaged(&'static str),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Input(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(error) => write!(f, "{error}"),
            Self::Unknown => write!(f, "this isn't a sound file of a known kind"),
            Self::Unsupported => write!(f, "this form of sound isn't supported"),
            Self::Damaged(what) => write!(f, "the sound file is damaged: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// A decoder for one kind of file.
trait Decode: Send {
    /// Decodes the next part, and adds its samples in the range from -1 to 1: one of each channel, then the next of each.
    /// `false` at the end. Channels are in the order of WAV: left, right, center, low, back left, back right.
    fn next(&mut self, reader: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error>;

    /// Goes to a place that isn't after `frame` if possible, and gives it. The next part begins there.
    fn seek(&mut self, reader: &mut Reader, frame: u64) -> Result<u64, Error>;
}

/// What opening a file gives.
struct Stream {
    /// With all channels, and with what is really to be heard as `frames`.
    info: Info,
    /// How many samples of each channel come first that only the encoder needed.
    delay: u64,
    /// Whether `info.frames` is exact, so that what comes after isn't to be heard.
    is_exact: bool,
    decode: Box<dyn Decode>,
}

/// Turns a file into samples, from any place on.
pub struct Decoder {
    reader: Reader,
    stream: Stream,
    /// Samples of one or two channels that nobody has taken yet.
    ready: Vec<f32>,
    used: usize,
    /// All channels, before they are mixed.
    all: Vec<f32>,
    /// How many frames of `ready` and the parts after it have to be left out.
    skip: u64,
    /// The next frame that [`Self::read`] gives.
    position: u64,
    is_at_end: bool,
}

impl fmt::Debug for Decoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Decoder")
            .field("info", &self.info())
            .field("position", &self.position)
            .finish_non_exhaustive()
    }
}

/// As many bytes as are needed to know what a file is.
const START: usize = 64;

impl Decoder {
    /// Reads the beginning of a file.
    ///
    /// # Errors
    /// If it can't be read, or if there is no sound in it that can be decoded.
    pub fn open(input: impl Input + 'static) -> Result<Self, Error> {
        let mut reader = Reader::new(Box::new(input));
        skip_tags(&mut reader)?;
        let start = reader.peek(START)?;
        let stream = match open(start.to_vec(), &mut reader) {
            // What nobody here knows, the system may know.
            #[cfg(feature = "system")]
            Err(error @ (Error::Unknown | Error::Unsupported)) => {
                let all = std::mem::replace(&mut reader, Reader::new(Box::new(&[][..])));
                system::open(all.into_input()).map_err(|other| match other {
                    Error::Unknown | Error::Unsupported => error,
                    other => other,
                })
            }
            result => result,
        }?;
        let Info { rate, channels, .. } = stream.info;
        if !(1_000..=768_000).contains(&rate) || !(1..=8).contains(&channels) {
            return Err(Error::Unsupported);
        }
        Ok(Self {
            reader,
            skip: stream.delay,
            stream,
            ready: Vec::new(),
            used: 0,
            all: Vec::new(),
            position: 0,
            is_at_end: false,
        })
    }

    /// Nothing to be heard for as long as a video lasts that has no sound. So it goes by the same clock as all others.
    #[cfg(feature = "picture")]
    pub(crate) fn silent(input: Box<dyn Input>) -> Result<Self, Error> {
        const RATE: u32 = 8000;
        let mut frames = crate::picture::open(input)?;
        // The length may be known only when something was decoded.
        let has_pictures = frames.next(&mut |_, _| {})?;
        let length = frames.length().filter(|_| has_pictures);
        let length = length.ok_or(Error::Unsupported)?;
        let count = (length.as_secs_f64() * f64::from(RATE)).round() as u64;
        Ok(Self {
            reader: Reader::new(Box::new(&[][..])),
            stream: Stream {
                info: Info {
                    format: Format::Other,
                    rate: RATE,
                    channels: 1,
                    frames: Some(count),
                },
                delay: 0,
                is_exact: true,
                decode: Box::new(Silence),
            },
            ready: Vec::new(),
            used: 0,
            all: Vec::new(),
            skip: 0,
            position: 0,
            is_at_end: false,
        })
    }

    /// What is in the file.
    pub fn info(&self) -> Info {
        let mut info = self.stream.info;
        info.channels = info.channels.min(2);
        info
    }

    /// The next sample of each channel that [`Self::read`] gives.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// Fills `out` with samples in the range from -1 to 1, where those of two channels alternate. Gives how many samples it
    /// wrote, which is less than there is room only at the end.
    ///
    /// # Errors
    /// If the disk or the network failed. Then it can be tried again.
    pub fn read(&mut self, out: &mut [f32]) -> Result<usize, Error> {
        let channels = usize::from(self.info().channels);
        let mut written = 0;
        while written < out.len() {
            if self.used == self.ready.len() && !self.next()? {
                break;
            }
            let count = (out.len() - written).min(self.ready.len() - self.used);
            let part = &self.ready[self.used..self.used + count];
            out[written..written + count].copy_from_slice(part);
            self.used += count;
            written += count;
            self.position += (count / channels) as u64;
        }
        Ok(written)
    }

    /// Makes `ready` the next part that isn't empty.
    fn next(&mut self) -> Result<bool, Error> {
        let channels = usize::from(self.info().channels);
        self.ready.clear();
        self.used = 0;
        while self.ready.is_empty() {
            if self.is_at_end {
                return Ok(false);
            }
            self.all.clear();
            if !self.stream.decode.next(&mut self.reader, &mut self.all)? {
                self.is_at_end = true;
                if self.reader.is_near() {
                    self.stream.info.frames = Some(self.position);
                }
            }
            mix_down(&self.all, self.stream.info.channels, &mut self.ready);
            let skip = self.skip.min((self.ready.len() / channels) as u64);
            self.skip -= skip;
            if skip > 0 {
                self.ready.drain(..skip as usize * channels);
            }
            // What the encoder added to fill its last block isn't heard either.
            if self.stream.is_exact
                && let Some(frames) = self.stream.info.frames
            {
                let rest = frames.saturating_sub(self.position);
                let rest = usize::try_from(rest).unwrap_or(usize::MAX);
                self.ready.truncate(rest.saturating_mul(channels));
                self.is_at_end |= rest == 0;
            }
        }
        Ok(true)
    }

    /// Goes to a place: the next sample of each channel is this one. In a file that is still arriving, it is one near it.
    ///
    /// # Errors
    /// If the disk or the network failed.
    pub fn seek(&mut self, frame: u64) -> Result<(), Error> {
        let frame = frame.min(self.stream.info.frames.unwrap_or(u64::MAX));
        self.ready.clear();
        self.used = 0;
        self.is_at_end = false;
        let wanted = frame.saturating_add(self.stream.delay);
        let found = self.stream.decode.seek(&mut self.reader, wanted)?;
        self.skip = wanted.saturating_sub(found);
        self.position = found.max(wanted).saturating_sub(self.stream.delay);
        Ok(())
    }
}

/// Samples without an end, all of them 0. Its [`Info`] says when it is over.
#[cfg(feature = "picture")]
struct Silence;

#[cfg(feature = "picture")]
impl Decode for Silence {
    fn next(&mut self, _: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        out.resize(out.len() + 800, 0.0);
        Ok(true)
    }

    fn seek(&mut self, _: &mut Reader, frame: u64) -> Result<u64, Error> {
        Ok(frame)
    }
}

/// Goes past what some programs write before the sound: titles and pictures.
fn skip_tags(reader: &mut Reader) -> Result<(), Error> {
    while let Some(head) = reader.exactly(10)?
        && head.starts_with(b"ID3")
        && head[6..10].iter().all(|byte| byte & 0x80 == 0)
    {
        let size = head[6..10]
            .iter()
            .fold(0, |size, byte| size << 7 | u64::from(*byte));
        let has_end = head[5] & 0x10 != 0;
        reader.skip(10 + size + if has_end { 10 } else { 0 });
    }
    Ok(())
}

#[cfg_attr(
    not(any(feature = "wav", feature = "flac", feature = "mp3", feature = "vorbis")),
    allow(unused_variables)
)]
fn open(start: Vec<u8>, reader: &mut Reader) -> Result<Stream, Error> {
    #[cfg(feature = "wav")]
    if wav::is(&start) {
        return wav::open(reader);
    }
    #[cfg(feature = "flac")]
    if flac::is(&start) {
        return flac::open(reader);
    }
    #[cfg(feature = "vorbis")]
    if vorbis::is(&start) {
        return vorbis::open(reader);
    }
    // These begin with nothing in particular, so they come last.
    #[cfg(feature = "mp3")]
    if !start.starts_with(b"OggS") && !start.starts_with(b"RIFF") && !is_other(&start) {
        return mp3::open(reader);
    }
    Err(if is_other(&start) {
        Error::Unsupported
    } else {
        Error::Unknown
    })
}

/// Whether this is certainly none of those that can be decoded here: MP4, WebM, or AAC on its own.
fn is_other(start: &[u8]) -> bool {
    let is_aac = start.len() > 1 && start[0] == 0xff && start[1] & 0xf6 == 0xf0;
    start.get(4..8) == Some(b"ftyp") || start.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) || is_aac
}

/// Mixes more than two channels into two, as browsers do.
fn mix_down(all: &[f32], channels: u8, out: &mut Vec<f32>) {
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let of = |parts: &[(usize, f32)], frame: &[f32]| -> f32 {
        parts.iter().map(|(at, part)| frame[*at] * part).sum()
    };
    let (left, right): (&[_], &[_]) = match channels {
        // Left, right, center.
        3 => (&[(0, 1.0), (2, HALF)], &[(1, 1.0), (2, HALF)]),
        // Two in front, two behind.
        4 => (&[(0, 0.5), (2, 0.5)], &[(1, 0.5), (3, 0.5)]),
        5 => (
            &[(0, 1.0), (2, HALF), (3, HALF)],
            &[(1, 1.0), (2, HALF), (4, HALF)],
        ),
        // The low one is left out: it only makes explosions louder.
        6 => (
            &[(0, 1.0), (2, HALF), (4, HALF)],
            &[(1, 1.0), (2, HALF), (5, HALF)],
        ),
        7 => (
            &[(0, 1.0), (2, HALF), (4, 0.5), (5, HALF)],
            &[(1, 1.0), (2, HALF), (4, 0.5), (6, HALF)],
        ),
        8 => (
            &[(0, 1.0), (2, HALF), (4, HALF), (6, HALF)],
            &[(1, 1.0), (2, HALF), (5, HALF), (7, HALF)],
        ),
        _ => {
            out.extend_from_slice(all);
            return;
        }
    };
    for frame in all.chunks_exact(usize::from(channels)) {
        out.extend([of(left, frame), of(right, frame)]);
    }
}
