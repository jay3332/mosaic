//! MP3: layer 3 of MPEG 1 and 2, and of 2.5 for low rates.
//!
//! The ideas that make it fast and small are those of [minimp3](https://github.com/lieff/minimp3), which is in the public domain.

mod filter;
mod frame;
mod tables;

use super::bits::High;
use super::input::Reader;
use super::{Decode, Error, Format, Info, Stream};
use filter::Filter;
use frame::{Lines, Part, SHORT_BLOCK, Written};

/// What every frame begins with.
#[derive(Clone, Copy, Debug)]
struct Header {
    /// MPEG 1, which has two halves in each frame.
    is_first: bool,
    rate: u32,
    /// Bits in a second.
    speed: u32,
    /// Which row of the tables of bands belongs to the rate.
    bands: usize,
    channels: u8,
    /// Whether the channels are written as sum and difference.
    has_sum: bool,
    /// Whether some tones are only in the left channel, with a place between left and right.
    has_places: bool,
    /// Whether two bytes to check it follow.
    has_check: bool,
    /// How long the whole frame is.
    length: usize,
}

impl Header {
    /// Reads the four bytes, if they are those of a frame.
    fn read(bytes: &[u8]) -> Option<Self> {
        let [a, b, c, d] = *bytes.first_chunk()?;
        if a != 0xff || b & 0xe6 != 0xe2 {
            return None;
        }
        // 2.5, nothing, 2, 1.
        let version = usize::from(b >> 3 & 3);
        let (speed, rate) = (usize::from(c >> 4), usize::from(c >> 2 & 3));
        if version == 1 || !(1..=14).contains(&speed) || rate == 3 {
            return None;
        }
        let is_first = version == 3;
        let kilobits = if is_first {
            [
                32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ][speed - 1]
        } else {
            [8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][speed - 1]
        };
        let divisor = [4, 0, 2, 1][version];
        let hertz = [44_100, 48_000, 32_000][rate] / divisor;
        let slots = if is_first { 144_000 } else { 72_000 };
        let is_joint = d >> 6 == 1;
        Some(Self {
            is_first,
            rate: hertz,
            speed: kilobits * 1000,
            bands: [[0, 0, 1], [0; 3], [2, 3, 4], [5, 6, 7]][version][rate],
            channels: if d >> 6 == 3 { 1 } else { 2 },
            has_sum: is_joint && d & 0x20 != 0,
            has_places: is_joint && d & 0x10 != 0,
            has_check: b & 1 == 0,
            length: (slots * kilobits / hertz) as usize + usize::from(c >> 1 & 1),
        })
    }

    /// Whether another frame can be of the same stream.
    fn is_like(&self, other: &Self) -> bool {
        self.is_first == other.is_first && self.rate == other.rate
    }

    fn halves(&self) -> usize {
        if self.is_first { 2 } else { 1 }
    }

    /// How many samples a frame has.
    fn samples(&self) -> u64 {
        576 * self.halves() as u64
    }

    /// How long the description of the parts is.
    fn side(&self) -> usize {
        match (self.is_first, self.channels) {
            (true, 1) | (false, 2) => 17,
            (true, _) => 32,
            (false, _) => 9,
        }
    }
}

/// How far to look for the first frame.
const SEARCH: u64 = 1 << 17;

/// One place in this many frames is remembered.
const EVERY: u64 = 64;

/// Parts of a frame can be in the ones before, at most this many bytes.
const BEFORE: usize = 511;

/// How many frames can be needed for those bytes.
const FRAMES_BEFORE: u64 = 32;

pub(super) struct Mp3 {
    /// The first frame, to which the others are compared.
    first: Header,
    /// Where it is, and where every [`EVERY`]th after it is, as far as they were seen.
    places: Vec<u64>,
    /// How many bytes and frames there are, if a tag says it.
    bytes: Option<u64>,
    count: Option<u64>,
    /// The number of the next frame.
    next: u64,
    /// What frames before had left, and then this one.
    main: Vec<u8>,
    parts: Vec<Part>,
    lines: Box<[Lines; 2]>,
    filters: [Box<Filter>; 2],
}

/// Finds the first frame, and what its file says about itself.
pub(super) fn open(reader: &mut Reader) -> Result<Stream, Error> {
    let Some(first) = find(reader, None, SEARCH)? else {
        return Err(Error::Unknown);
    };
    let start = reader.position();
    let mut mp3 = Mp3 {
        first,
        places: vec![start],
        bytes: None,
        count: None,
        next: 0,
        main: Vec::new(),
        parts: Vec::new(),
        lines: Box::new([[0.0; 576]; 2]),
        filters: [Filter::new(), Filter::new()],
    };
    let tag = reader
        .exactly(first.length)?
        .and_then(|frame| Tag::read(frame, &first));
    let mut delay = 0;
    let mut frames = None;
    if let Some(tag) = &tag {
        mp3.places[0] += first.length as u64;
        mp3.count = tag.frames;
        mp3.bytes = tag.bytes;
        frames = tag.frames.map(|count| count * first.samples());
        if let Some((before, after)) = tag.silence {
            // What every decoder is late, in addition.
            delay = before + 529;
            let after = after.saturating_sub(529);
            frames = frames.map(|frames| frames.saturating_sub(delay + after));
        }
    }
    let is_exact = frames.is_some();
    if frames.is_none() {
        frames = mp3.estimate(reader)?.map(|count| count * first.samples());
    }
    reader.jump(mp3.places[0]);
    Ok(Stream {
        info: Info {
            format: Format::Mp3,
            rate: first.rate,
            channels: first.channels,
            frames,
        },
        delay,
        is_exact,
        decode: Box::new(mp3),
    })
}

/// What encoders write into a first frame that is otherwise silent.
struct Tag {
    frames: Option<u64>,
    bytes: Option<u64>,
    /// How many samples were added before and after the sound.
    silence: Option<(u64, u64)>,
}

impl Tag {
    fn read(frame: &[u8], header: &Header) -> Option<Self> {
        let number = |bytes: &[u8]| {
            let bytes = bytes.first_chunk().copied();
            bytes.map(|bytes| u64::from(u32::from_be_bytes(bytes)))
        };
        if frame.get(36..40) == Some(b"VBRI") {
            return Some(Self {
                frames: number(frame.get(50..)?),
                bytes: number(frame.get(46..)?),
                silence: None,
            });
        }
        let mut rest = frame.get(4 + header.side()..)?;
        if !rest.starts_with(b"Xing") && !rest.starts_with(b"Info") {
            return None;
        }
        let flags = number(rest.get(4..)?)?;
        rest = rest.get(8..)?;
        let mut field = |bit: u64, size: usize| {
            if flags & bit == 0 {
                return None;
            }
            let (field, after) = rest.split_at_checked(size)?;
            rest = after;
            number(field)
        };
        let (frames, bytes) = (field(1, 4), field(2, 4));
        field(4, 100);
        field(8, 4);
        let silence = rest.get(21..24).filter(|_| rest[0] != 0).map(|bytes| {
            let [a, b, c] = [0, 1, 2].map(|at| u64::from(bytes[at]));
            (a << 4 | b >> 4, (b & 15) << 8 | c)
        });
        Some(Self {
            frames: frames.filter(|frames| *frames > 0),
            bytes: bytes.filter(|bytes| *bytes > 0),
            silence,
        })
    }
}

/// Goes to the next frame that others follow, at most `limit` bytes away.
fn find(reader: &mut Reader, like: Option<&Header>, limit: u64) -> Result<Option<Header>, Error> {
    /// How many in a row are needed at the start. It is unlikely that anything else looks like that.
    const ROW: usize = 4;
    let row = if like.is_some() { 2 } else { ROW };
    let start = reader.position();
    loop {
        let bytes = reader.peek(4)?;
        if bytes.len() < 4 {
            return Ok(None);
        }
        // Quickly to the next byte that can be the first one.
        let found = bytes.iter().position(|byte| *byte == 0xff);
        let skip = found.unwrap_or(bytes.len());
        reader.skip(skip as u64);
        if reader.position() - start > limit {
            return Ok(None);
        }
        if found.is_none() {
            continue;
        }
        let header = Header::read(reader.peek(4)?);
        if let Some(header) = header.filter(|header| like.is_none_or(|like| like.is_like(header))) {
            let mut at = 0;
            let mut last = header;
            let mut count = 0;
            let is_right = loop {
                at += last.length;
                count += 1;
                if count == row {
                    break true;
                }
                let bytes = reader.peek(at + 4)?;
                if bytes.len() < at + 4 {
                    // The end of the file. A single frame has to end there exactly, or before a title.
                    break bytes.len() >= at && (count > 1 || bytes.len() == at);
                }
                match Header::read(&bytes[at..]) {
                    Some(next) if next.is_like(&header) => last = next,
                    _ => break like.is_some() && bytes[at..].starts_with(b"TAG"),
                }
            };
            if is_right {
                return Ok(Some(header));
            }
        }
        reader.skip(1);
    }
}

impl Mp3 {
    /// How many frames there probably are, in a file that doesn't say it.
    fn estimate(&mut self, reader: &mut Reader) -> Result<Option<u64>, Error> {
        let Some(length) = reader.length() else {
            return Ok(None);
        };
        let start = self.places[0];
        reader.jump(start);
        let mut is_even = true;
        for _ in 0..16 {
            let Some(header) = self.header(reader)? else {
                break;
            };
            is_even &= header.speed == self.first.speed;
            reader.skip(header.length as u64);
        }
        if !is_even && reader.is_near() {
            // Frames of different lengths have to be counted.
            reader.jump(start);
            let mut count = 0;
            while let Some(header) = self.header(reader)? {
                self.remember(count, reader.position());
                reader.skip(header.length as u64);
                count += 1;
            }
            self.count = Some(count);
            return Ok(Some(count));
        }
        let bits = length.saturating_sub(start) * 8;
        let samples = bits * u64::from(self.first.rate) / u64::from(self.first.speed);
        Ok(Some(samples / self.first.samples()))
    }

    /// The header of the next frame, which is here or after some bytes that don't belong to any.
    fn header(&self, reader: &mut Reader) -> Result<Option<Header>, Error> {
        let bytes = reader.peek(4)?;
        match Header::read(bytes) {
            Some(header) if header.is_like(&self.first) => Ok(Some(header)),
            _ => find(reader, Some(&self.first), u64::MAX),
        }
    }

    /// Keeps the place of a frame, if it is the next one to keep.
    fn remember(&mut self, frame: u64, place: u64) {
        if frame.is_multiple_of(EVERY) && self.places.len() as u64 == frame / EVERY {
            self.places.push(place);
        }
    }

    /// Goes to a frame by looking at all before it, as far as they aren't known. Gives the number of the one that was reached.
    fn walk(&mut self, reader: &mut Reader, to: u64) -> Result<u64, Error> {
        let known = (to / EVERY).min(self.places.len() as u64 - 1);
        reader.jump(self.places[known as usize]);
        let mut frame = known * EVERY;
        while frame < to {
            let Some(header) = self.header(reader)? else {
                break;
            };
            self.remember(frame, reader.position());
            reader.skip(header.length as u64);
            frame += 1;
        }
        Ok(frame)
    }

    /// Goes to a place where the frame probably is.
    fn guess(&mut self, reader: &mut Reader, to: u64) -> Result<(), Error> {
        let bytes = match (self.bytes, self.count) {
            (Some(bytes), Some(count)) => bytes as f64 / count as f64,
            _ => match (reader.length(), self.count) {
                (Some(length), Some(count)) if count > 0 => {
                    length.saturating_sub(self.places[0]) as f64 / count as f64
                }
                _ => {
                    let seconds = self.first.samples() as f64 / f64::from(self.first.rate);
                    f64::from(self.first.speed) / 8.0 * seconds
                }
            },
        };
        reader.jump(self.places[0] + (to as f64 * bytes) as u64);
        find(reader, Some(&self.first), u64::MAX)?;
        Ok(())
    }

    /// Adds a frame's bytes to those that were left, and reads what stands before its sound. Gives where that begins, if all of
    /// it is there.
    fn take(&mut self, frame: &[u8], header: &Header) -> Option<usize> {
        let start = if header.has_check { 6 } else { 4 };
        let side = start + header.side();
        let old = self.main.len();
        self.main.extend_from_slice(frame.get(side..)?);
        let mut bits = High::new(&frame[start..side]);
        let before = frame::read_parts(&mut bits, header, &mut self.parts)?;
        old.checked_sub(before)
    }

    /// Leaves only as many bytes as the next frames can need.
    fn forget(&mut self) {
        self.main.drain(..self.main.len().saturating_sub(BEFORE));
    }
}

impl Decode for Mp3 {
    fn next(&mut self, reader: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        let Some(header) = self.header(reader)? else {
            return Ok(false);
        };
        self.remember(self.next, reader.position());
        let Some(frame) = reader.exactly(header.length)? else {
            return Ok(false);
        };
        // A damaged frame, or one whose beginning is missing, is silent.
        let start = self.take(frame, &header);
        reader.skip(header.length as u64);
        self.next += 1;

        let channels = usize::from(header.channels);
        let wanted = usize::from(self.first.channels);
        let mut at = start.unwrap_or(0) * 8;
        let mut written: [Written; 2] = [[0; 40]; 2];
        for half in 0..header.halves() {
            let first = out.len();
            out.resize(first + 576 * wanted, 0.0);
            let out = &mut out[first..];
            let mut blocks = [(0, 0); 2];
            if start.is_some() {
                let parts = &self.parts[half * channels..][..channels];
                for (channel, part) in parts.iter().enumerate() {
                    at = frame::read_lines(
                        &self.main,
                        at,
                        &header,
                        part,
                        channel == 1,
                        &mut written[channel],
                        &mut self.lines[channel],
                    );
                }
                if channels == 2 {
                    frame::undo_stereo(&header, parts, &written[1], &mut self.lines);
                }
                for (channel, part) in parts.iter().enumerate() {
                    let mut long = 0;
                    if part.is_mixed {
                        // In the row of 8000 Hz, the long bands reach twice as far.
                        long = if header.bands == 1 { 4 } else { 2 };
                    }
                    if part.block == SHORT_BLOCK {
                        frame::reorder(part, &mut self.lines[channel]);
                    }
                    blocks[channel] = (part.block, long);
                }
            } else {
                *self.lines = [[0.0; 576]; 2];
            }
            // One channel among frames with two is in both, and two among frames with one are mixed.
            let [left, right] = &mut *self.lines;
            if channels == 1 {
                *right = *left;
                blocks[1] = blocks[0];
            }
            if channels == 2 && wanted == 1 && blocks[0] == blocks[1] {
                for (left, right) in left.iter_mut().zip(right.iter()) {
                    *left = (*left + *right) / 2.0;
                }
            }
            for channel in 0..wanted {
                let (block, long) = blocks[channel];
                let lines = &mut self.lines[channel];
                self.filters[channel].run(lines, block, long, &mut out[channel..], wanted);
            }
        }
        self.forget();
        Ok(true)
    }

    fn seek(&mut self, reader: &mut Reader, frame: u64) -> Result<u64, Error> {
        let samples = self.first.samples();
        // Two frames are needed until all that comes from earlier ones is right.
        let wanted = (frame / samples).saturating_sub(2);
        let from = wanted.saturating_sub(FRAMES_BEFORE);
        self.next = if reader.is_near() || from < self.places.len() as u64 * EVERY {
            self.walk(reader, from)?
        } else {
            self.guess(reader, from)?;
            from
        };
        self.main.clear();
        for filter in &mut self.filters {
            filter.reset();
        }
        while self.next < wanted {
            let Some(header) = self.header(reader)? else {
                break;
            };
            let Some(bytes) = reader.exactly(header.length)? else {
                break;
            };
            self.take(bytes, &header);
            self.forget();
            reader.skip(header.length as u64);
            self.next += 1;
        }
        Ok(self.next * samples)
    }
}
