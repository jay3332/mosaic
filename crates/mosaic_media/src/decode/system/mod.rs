//! What the system decodes: AAC on all of them, and much more on most. Such a decoder isn't part of the program, so it costs
//! nothing, and whoever made the system has paid for its patents.

#[cfg(target_os = "android")]
pub(crate) mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
pub(crate) mod gstreamer;
#[cfg(windows)]
pub(crate) mod windows;

use super::input::Reader;
use super::{Decode, Error, Format, Info, Input, Stream};

/// Asks the system for a decoder.
pub(super) fn open(input: Box<dyn Input>) -> Result<Stream, Error> {
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    return gstreamer::open(input);
    #[cfg(windows)]
    return windows::open(input);
    #[cfg(target_vendor = "apple")]
    return apple::open(input);
    #[cfg(target_os = "android")]
    return android::open(input);
    #[allow(unreachable_code)]
    {
        drop(input);
        Err(Error::Unknown)
    }
}

/// The same bytes with a length, for systems that can't do without one. So everything has to arrive first.
#[cfg(any(windows, target_vendor = "apple"))]
fn with_length(mut input: Box<dyn Input>) -> Result<Box<dyn Input>, Error> {
    /// More than an hour of AAC. A radio station has no end.
    const MOST: usize = 64 << 20;
    if input.length().is_some() {
        return Ok(input);
    }
    let mut all = Vec::new();
    loop {
        let start = all.len();
        all.resize(start + (64 << 10), 0);
        let count = input
            .read_at(start as u64, &mut all[start..])
            .map_err(Error::Input)?;
        all.truncate(start + count);
        if count == 0 {
            return Ok(Box::new(std::sync::Arc::<[u8]>::from(all)));
        }
        if all.len() > MOST {
            return Err(Error::Unsupported);
        }
    }
}

/// Fills as much as the file has from a place on. An error is kept, because the system only wants to know that there is one.
#[cfg(any(windows, target_vendor = "apple", target_os = "android"))]
fn fill(
    input: &mut dyn Input,
    problem: &mut Option<std::io::Error>,
    at: u64,
    into: &mut [u8],
) -> Option<usize> {
    let mut done = 0;
    while done < into.len() && problem.is_none() {
        match input.read_at(at.saturating_add(done as u64), &mut into[done..]) {
            Ok(0) => break,
            Ok(count) => done += count.min(into.len() - done),
            Err(error) => *problem = Some(error),
        }
    }
    problem.is_none().then_some(done)
}

/// Some decoded frames.
struct Part {
    /// The first of them, by the clock of the file. What comes before 0 is only for the decoder.
    frame: i64,
    samples: Vec<f32>,
}

/// A decoder of the system.
trait Parts: Send {
    /// The next frames, or nothing at the end.
    fn pull(&mut self) -> Result<Option<Part>, Error>;

    /// Goes on near a frame, by the clock of the file. 0 is always the beginning.
    fn jump(&mut self, frame: i64) -> Result<(), Error>;
}

/// Makes sure that every place is found, whatever the system thinks of it.
struct Source<P> {
    parts: P,
    rate: u32,
    channels: u8,
    /// What was decoded to know where it is.
    next: Option<Part>,
    /// When the sound begins, by the clock of the file. In a film that may be later than the picture.
    start: i64,
}

fn stream<P: Parts + 'static>(
    mut parts: P,
    rate: u32,
    channels: u8,
    frames: Option<u64>,
) -> Result<Stream, Error> {
    let Some(first) = parts.pull()? else {
        return Err(Error::Damaged("there is no sound in it"));
    };
    let start = first.frame.max(0);
    Ok(Stream {
        info: Info {
            format: Format::Other,
            rate,
            channels,
            frames,
        },
        delay: 0,
        is_exact: false,
        decode: Box::new(Source {
            parts,
            rate,
            channels,
            next: Some(first),
            start,
        }),
    })
}

impl<P: Parts> Decode for Source<P> {
    fn next(&mut self, _: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        let part = match self.next.take() {
            Some(part) => Some(part),
            None => self.parts.pull()?,
        };
        let Some(part) = part else {
            return Ok(false);
        };
        let before = usize::try_from(part.frame.saturating_neg()).unwrap_or(0);
        let before = before.saturating_mul(usize::from(self.channels));
        out.extend_from_slice(part.samples.get(before..).unwrap_or_default());
        Ok(true)
    }

    fn seek(&mut self, _: &mut Reader, frame: u64) -> Result<u64, Error> {
        // What is decoded first after a jump misses what came before it, by up to 80 ms in Opus. So it begins earlier, and that
        // part isn't heard.
        let mut earlier = u64::from(self.rate / 10);
        loop {
            let to = frame.saturating_sub(earlier);
            let place = match i64::try_from(to) {
                Ok(0) => 0,
                Ok(to) => to.saturating_add(self.start),
                Err(_) => i64::MAX,
            };
            self.next = None;
            self.parts.jump(place)?;
            self.next = self.parts.pull()?;
            let found = self.next.as_ref().map_or(to, |part| {
                u64::try_from(part.frame - self.start).unwrap_or(0)
            });
            if found <= frame || to == 0 {
                return Ok(found);
            }
            // It went too far.
            earlier = earlier.saturating_mul(4).max(1);
        }
    }
}
