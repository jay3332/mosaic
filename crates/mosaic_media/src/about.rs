//! How long a recording is, and how large its picture, without decoding any of it. A program that is built finds this out about its files, also about
//! those that only the system can play.

use std::time::Duration;

use crate::decode::{Decoder, Error, Input};

/// What a file says about itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct About {
    /// How long it is, if the file or its size tells.
    pub length: Option<Duration>,
    /// How wide and high its picture is, as it is meant to be shown, if it is a video.
    pub picture: Option<(u32, u32)>,
}

impl About {
    /// Reads as little of a file as possible.
    ///
    /// # Errors
    /// If it can't be read, or isn't a recording.
    pub fn of(mut input: impl Input + 'static) -> Result<Self, Error> {
        let start: [u8; 8] = bytes(&mut input, 0)?.unwrap_or_default();
        if start[4..] == *b"ftyp" {
            return mp4(&mut input);
        }
        if start[..4] == [0x1a, 0x45, 0xdf, 0xa3] {
            return webm(&mut input);
        }
        if start[..4] == *b"OggS"
            && let Some(length) = opus(&mut input)?
        {
            return Ok(Self {
                length: Some(length),
                picture: None,
            });
        }
        let info = Decoder::open(input)?.info();
        let seconds = |frames: u64| frames as f64 / f64::from(info.rate);
        Ok(Self {
            length: info.frames.map(seconds).and_then(length),
            picture: None,
        })
    }
}

/// So many parts of a file are looked at. More are only in one that was made to take long.
const MOST_PARTS: usize = 100_000;

/// A length in seconds, if it can be one.
fn length(seconds: f64) -> Option<Duration> {
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|length| !length.is_zero())
}

/// The bytes at a place, or nothing if the file ends before.
fn bytes<const N: usize>(input: &mut dyn Input, at: u64) -> Result<Option<[u8; N]>, Error> {
    let mut found = [0; N];
    let mut count = 0;
    while count < N {
        match input.read_at(at.saturating_add(count as u64), &mut found[count..])? {
            0 => return Ok(None),
            more => count += more,
        }
    }
    Ok(Some(found))
}

fn number(input: &mut dyn Input, at: u64, is_long: bool) -> Result<u64, Error> {
    Ok(if is_long {
        bytes(input, at)?.map_or(0, u64::from_be_bytes)
    } else {
        u64::from(bytes(input, at)?.map_or(0, u32::from_be_bytes))
    })
}

/// A part of a file: where its content begins and ends.
#[derive(Clone, Copy)]
struct Part {
    from: u64,
    to: u64,
}

/// MP4 and what is like it, after ISO 14496-12.
fn mp4(input: &mut dyn Input) -> Result<About, Error> {
    let end = input.length().unwrap_or(u64::MAX);
    let mut about = About::default();
    let mut scale = 0;
    let mut open = vec![Part { from: 0, to: end }];
    let mut left = MOST_PARTS;
    let mut has_moov = false;
    while let Some(Part { from, to }) = open.pop() {
        let Some(head) = bytes::<8>(input, from)?.filter(|_| from < to && left > 0) else {
            continue;
        };
        left -= 1;
        let (mut size, mut start) = (number(input, from, false)?, from + 8);
        match size {
            0 => size = to - from,
            1 => (size, start) = (number(input, start, true)?, from + 16),
            _ => {}
        }
        let part = Part {
            from: start,
            to: from.saturating_add(size).min(to),
        };
        if part.to < start {
            continue;
        }
        open.push(Part { from: part.to, to });
        let is_long = |input: &mut dyn Input| Ok::<_, Error>(bytes(input, start)? == Some([1u8]));
        match &head[4..] {
            b"moov" | b"trak" | b"mvex" => {
                has_moov = true;
                open.push(part);
            }
            b"mvhd" => {
                let is_long = is_long(input)?;
                let at = start + if is_long { 20 } else { 12 };
                scale = number(input, at, false)?;
                about.length = scaled(number(input, at + 4, is_long)?, scale);
            }
            // In a file that was written bit by bit, only this knows it.
            b"mehd" if about.length.is_none() => {
                let is_long = is_long(input)?;
                about.length = scaled(number(input, start + 4, is_long)?, scale);
            }
            b"tkhd" if about.picture.is_none() => {
                let at = start + if is_long(input)? { 52 } else { 40 };
                // The upper halves are whole points.
                let width = number(input, at + 36, false)? >> 16;
                let height = number(input, at + 40, false)? >> 16;
                // A phone writes that it was held upright, and turns nothing.
                let is_turned =
                    number(input, at, false)? == 0 && number(input, at + 4, false)? != 0;
                let size = (width as u32, height as u32);
                if width > 0 && height > 0 {
                    about.picture = Some(if is_turned { (size.1, size.0) } else { size });
                }
            }
            _ => {}
        }
    }
    if has_moov {
        Ok(about)
    } else {
        Err(Error::Damaged("it has no contents"))
    }
}

fn scaled(count: u64, scale: u64) -> Option<Duration> {
    // All ones stand for a length that nobody knows.
    let is_known = count != u64::MAX && count != u64::from(u32::MAX);
    (is_known && scale > 0)
        .then(|| length(count as f64 / scale as f64))
        .flatten()
}

/// A number in Matroska: how many bytes it has is said by the zeros in front. With `keeps`, the mark after them stays, as in the names of parts.
fn varying(input: &mut dyn Input, at: u64, keeps: bool) -> Result<Option<(u64, u64)>, Error> {
    let Some([first]) = bytes(input, at)? else {
        return Ok(None);
    };
    let count = u64::from(first.leading_zeros()) + 1;
    if count > 8 {
        return Ok(None);
    }
    let mut value = u64::from(first);
    if !keeps {
        value &= (1 << (8 - count)) - 1;
    }
    for i in 1..count {
        let Some([next]) = bytes(input, at + i)? else {
            return Ok(None);
        };
        value = value << 8 | u64::from(next);
    }
    Ok(Some((value, count)))
}

/// WebM, after RFC 9559.
fn webm(input: &mut dyn Input) -> Result<About, Error> {
    let end = input.length().unwrap_or(u64::MAX);
    let (mut scale, mut count) = (1_000_000, None);
    let (mut pixels, mut shown) = ([0; 2], [0; 2]);
    let mut open = vec![Part { from: 0, to: end }];
    let mut left = MOST_PARTS;
    while let Some(Part { from, to }) = open.pop() {
        if from >= to || left == 0 {
            continue;
        }
        left -= 1;
        let Some((name, long)) = varying(input, from, true)? else {
            continue;
        };
        let Some((size, more)) = varying(input, from + long, false)? else {
            continue;
        };
        let start = from + long + more;
        // All ones stand for a size that nobody knew when it was written.
        let is_open = size == (1 << (7 * more)) - 1;
        let part = Part {
            from: start,
            to: if is_open {
                to
            } else {
                start.saturating_add(size).min(to)
            },
        };
        match name {
            // Sound and pictures come after everything that is wanted here.
            0x1f43_b675 => break,
            0x1853_8067 | 0x1549_a966 | 0x1654_ae6b | 0xae | 0xe0 => {
                if !is_open {
                    open.push(Part { from: part.to, to });
                }
                open.push(part);
                continue;
            }
            0x2a_d7b1 => scale = whole(input, start, size)?,
            0x4489 if size == 4 => {
                count = bytes(input, start)?.map(|b| f64::from(f32::from_be_bytes(b)));
            }
            0x4489 => count = bytes(input, start)?.map(f64::from_be_bytes),
            0xb0 => pixels[0] = whole(input, start, size)?,
            0xba => pixels[1] = whole(input, start, size)?,
            0x54b0 => shown[0] = whole(input, start, size)?,
            0x54ba => shown[1] = whole(input, start, size)?,
            _ => {}
        }
        if !is_open {
            open.push(Part { from: part.to, to });
        }
    }
    let [width, height] = if shown.contains(&0) { pixels } else { shown };
    let has_picture = width > 0 && height > 0;
    Ok(About {
        length: count.and_then(|count| length(count * scale as f64 / 1e9)),
        picture: has_picture.then_some((width as u32, height as u32)),
    })
}

fn whole(input: &mut dyn Input, at: u64, size: u64) -> Result<u64, Error> {
    let mut value = 0;
    for i in 0..size.min(8) {
        let [next] = bytes(input, at + i)?.unwrap_or_default();
        value = value << 8 | u64::from(next);
    }
    Ok(value)
}

/// Opus in Ogg, after RFC 7845: the last page says how many samples there are. Nothing for another sound in Ogg.
fn opus(input: &mut dyn Input) -> Result<Option<Duration>, Error> {
    /// A page isn't longer.
    const PAGE: u64 = 65_307;
    let is_opus = bytes(input, 28)? == Some(*b"OpusHead");
    if !is_opus {
        return Ok(None);
    }
    let unheard = u64::from(bytes(input, 38)?.map_or(0, u16::from_le_bytes));
    let Some(end) = input.length() else {
        return Ok(None);
    };
    let from = end.saturating_sub(PAGE);
    let mut last = vec![0; (end - from) as usize];
    let mut count = 0;
    while count < last.len() {
        match input.read_at(from + count as u64, &mut last[count..])? {
            0 => break,
            more => count += more,
        }
    }
    let page = last[..count]
        .windows(14)
        .rev()
        .find(|w| w.starts_with(b"OggS"));
    let time = page.and_then(|page| page[6..].try_into().ok());
    let samples = time.map_or(0, u64::from_le_bytes).saturating_sub(unheard);
    Ok(length(samples as f64 / 48_000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(file: &'static [u8]) -> Option<f64> {
        let about = About::of(file).expect("it is a recording");
        assert_eq!(about.picture, None);
        about.length.map(|length| length.as_secs_f64())
    }

    #[test]
    fn sounds_say_how_long_they_are() {
        let near = |file, seconds: f64| {
            let found = of(file).expect("the length is known");
            assert!((found - seconds).abs() < 0.03, "{found} and not {seconds}");
        };
        // With the silence that the format puts around it, which the header counts too.
        near(include_bytes!("../tests/files/tone-6s.m4a"), 6.23);
        near(include_bytes!("../tests/files/even.mp3"), 0.4);
        near(include_bytes!("../tests/files/good.ogg"), 0.4);
        near(include_bytes!("../tests/files/16.flac"), 0.4);
    }

    /// A part of a WebM file. A size of one byte is enough for all but the outermost, whose size nobody knew.
    fn part(name: &[u8], content: &[u8]) -> Vec<u8> {
        let size = if name == [0x18, 0x53, 0x80, 0x67] {
            0xff
        } else {
            0x80 | content.len() as u8
        };
        [name, &[size], content].concat()
    }

    #[test]
    fn a_video_says_how_large_it_is() {
        let info = part(
            &[0x15, 0x49, 0xa9, 0x66],
            &part(&[0x44, 0x89], &3000f32.to_be_bytes()),
        );
        let size = [part(&[0xb0], &[2, 128]), part(&[0xba], &[1, 104])].concat();
        let track = part(&[0xae], &part(&[0xe0], &size));
        let tracks = part(&[0x16, 0x54, 0xae, 0x6b], &track);
        let all = part(&[0x18, 0x53, 0x80, 0x67], &[info, tracks].concat());
        let file = [part(&[0x1a, 0x45, 0xdf, 0xa3], &[]), all].concat();
        let about = About::of(&*file.leak()).unwrap();
        assert_eq!(about.length, Some(Duration::from_secs(3)));
        assert_eq!(about.picture, Some((640, 360)));
    }

    #[test]
    fn nonsense_is_no_recording() {
        for file in [
            &b""[..],
            b"Hello, this is a text and no sound",
            b"\0\0\0\x08ftyp\0\0\0\x08free",
        ] {
            assert!(About::of(file).is_err(), "{file:?}");
        }
    }
}
