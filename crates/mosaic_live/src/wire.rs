//! How words get from one program to another: two lengths of four bytes each, then JSON, then pixels.

use std::io::{self, ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use mosaic_base::json::Json;

/// How long the rest of something may take once it has begun to come.
const REST: Duration = Duration::from_secs(10);

/// The most that somebody takes from the other side, in bytes. Memory for it is only taken as it comes.
#[derive(Clone, Copy)]
pub(crate) struct Most {
    pub json: usize,
    pub pixels: usize,
}

/// What a program takes from a tool.
pub(crate) const QUESTION: Most = Most {
    json: 1 << 20,
    pixels: 0,
};

/// What a tool takes from a program: some hundred thousand views, or a picture of 8192x8192 pixels.
pub(crate) const ANSWER: Most = Most {
    json: 1 << 28,
    pixels: 1 << 28,
};

/// Something that can be read for a limited time.
pub(crate) trait Timed: Read + Write {
    /// How long the next `read` waits at most before it fails with [`ErrorKind::TimedOut`] or [`ErrorKind::WouldBlock`].
    fn wait_at_most(&mut self, time: Option<Duration>) -> io::Result<()>;
}

pub(crate) fn write(to: &mut impl Write, json: &Json, pixels: &[u8]) -> io::Result<()> {
    let text = json.to_string();
    let length = |bytes: usize| {
        let length = u32::try_from(bytes).map_err(|_| io::Error::other("it is too long"))?;
        Ok::<_, io::Error>(length.to_le_bytes())
    };
    let mut start = Vec::with_capacity(8 + text.len());
    start.extend(length(text.len())?);
    start.extend(length(pixels.len())?);
    start.extend(text.as_bytes());
    to.write_all(&start)?;
    to.write_all(pixels)?;
    to.flush()
}

/// Waits for the start of something for so long, or for ever.
///
/// # Errors
/// [`ErrorKind::TimedOut`] if nothing came in time, [`ErrorKind::UnexpectedEof`] if the other side is gone, and
/// [`ErrorKind::InvalidData`] if it isn't what both have agreed on.
pub(crate) fn read(
    from: &mut impl Timed,
    most: Most,
    wait: Option<Duration>,
) -> io::Result<(Json, Vec<u8>)> {
    let mut first = [0; 1];
    from.wait_at_most(wait)?;
    from.read_exact(&mut first).map_err(late)?;
    let end = Instant::now() + REST;
    let mut lengths = vec![first[0]];
    fill(from, &mut lengths, 8, end)?;
    let length = |at: usize| {
        let bytes = [
            lengths[at],
            lengths[at + 1],
            lengths[at + 2],
            lengths[at + 3],
        ];
        u32::from_le_bytes(bytes) as usize
    };
    let (json, pixels) = (length(0), length(4));
    let wrong = |why: String| io::Error::new(ErrorKind::InvalidData, why);
    if json > most.json || pixels > most.pixels {
        return Err(wrong(format!(
            "{json} bytes and {pixels} of pixels are more than anybody asked for"
        )));
    }
    let (mut text, mut picture) = (Vec::new(), Vec::new());
    fill(from, &mut text, json, end)?;
    fill(from, &mut picture, pixels, end)?;
    let text = String::from_utf8(text).map_err(|why| wrong(why.to_string()))?;
    Ok((Json::parse(&text).map_err(wrong)?, picture))
}

/// Reads until there are so many bytes, or the time is over.
fn fill(from: &mut impl Timed, to: &mut Vec<u8>, length: usize, end: Instant) -> io::Result<()> {
    const PART: usize = 1 << 16;
    while to.len() < length {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        from.wait_at_most(Some(left))?;
        let at = to.len();
        to.resize(length.min(at + PART), 0);
        let count = match from.read(&mut to[at..]) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(count) => count,
            Err(why) if why.kind() == ErrorKind::Interrupted => 0,
            Err(why) => return Err(late(why)),
        };
        to.truncate(at + count);
    }
    Ok(())
}

/// Systems have different names for a time that is over.
fn late(why: io::Error) -> io::Error {
    match why.kind() {
        ErrorKind::WouldBlock => ErrorKind::TimedOut.into(),
        _ => why,
    }
}

#[cfg(test)]
mod tests {
    use mosaic_base::obj;

    use super::*;

    /// Gives a few bytes at a time.
    struct Slow<'a>(&'a [u8]);

    impl Read for Slow<'_> {
        fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
            let count = to.len().min(3);
            self.0.read(&mut to[..count])
        }
    }

    impl Write for Slow<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Timed for Slow<'_> {
        fn wait_at_most(&mut self, _: Option<Duration>) -> io::Result<()> {
            Ok(())
        }
    }

    fn read_from(bytes: &[u8], most: Most) -> io::Result<(Json, Vec<u8>)> {
        read(&mut Slow(bytes), most, None)
    }

    #[test]
    fn what_is_written_comes_back_in_small_parts() {
        let json = obj! { "a" => "\u{1f600}", "b" => vec![1, 2] };
        let mut bytes = Vec::new();
        write(&mut bytes, &json, &[1, 2, 3, 4]).expect("a `Vec` takes all");
        write(&mut bytes, &Json::Null, &[]).expect("a `Vec` takes all");
        let mut slow = Slow(&bytes);
        let first = read(&mut slow, ANSWER, None).expect("the first");
        assert_eq!(first, (json, vec![1, 2, 3, 4]));
        let second = read(&mut slow, ANSWER, None).expect("the second");
        assert_eq!(second, (Json::Null, Vec::new()));
        let end = read(&mut slow, ANSWER, None).expect_err("there is no more");
        assert_eq!(end.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn what_is_too_long_or_wrong_is_an_error() {
        let long = [0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];
        let why = read_from(&long, ANSWER).expect_err("too long");
        assert_eq!(why.kind(), ErrorKind::InvalidData);
        let picture = [2, 0, 0, 0, 1, 0, 0, 0, b'{', b'}', 7];
        let why = read_from(&picture, QUESTION).expect_err("no question has pixels");
        assert_eq!(why.kind(), ErrorKind::InvalidData);
        for text in [&b"{"[..], b"\xff\xff"] {
            let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
            bytes.extend([0; 4]);
            bytes.extend(text);
            let why = read_from(&bytes, QUESTION).expect_err("not JSON");
            assert_eq!(why.kind(), ErrorKind::InvalidData);
            // Something is missing.
            let why = read_from(&bytes[..bytes.len() - 1], QUESTION).expect_err("no end");
            assert_eq!(why.kind(), ErrorKind::UnexpectedEof);
        }
    }
}
