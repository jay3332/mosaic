//! WAV: samples as they are.

use super::input::Reader;
use super::{Decode, Error, Format, Info, Stream};

/// How samples are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sample {
    U8,
    I16,
    I24,
    I32,
    F32,
    F64,
    ALaw,
    MuLaw,
}

impl Sample {
    fn bytes(self) -> usize {
        match self {
            Self::U8 | Self::ALaw | Self::MuLaw => 1,
            Self::I16 => 2,
            Self::I24 => 3,
            Self::I32 | Self::F32 => 4,
            Self::F64 => 8,
        }
    }

    /// Writes samples in the range from -1 to 1.
    fn read(self, bytes: &[u8], out: &mut Vec<f32>) {
        let parts = bytes.chunks_exact(self.bytes());
        match self {
            Self::U8 => out.extend(bytes.iter().map(|b| (f32::from(*b) - 128.0) / 128.0)),
            Self::I16 => {
                out.extend(parts.map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0))
            }
            Self::I24 => out
                .extend(parts.map(|b| {
                    (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0
                })),
            Self::I32 => out
                .extend(parts.map(|b| {
                    i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0
                })),
            Self::F32 => {
                out.extend(parts.map(|b| finite(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))))
            }
            Self::F64 => out.extend(parts.map(|b| {
                let bytes = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
                finite(f64::from_le_bytes(bytes) as f32)
            })),
            Self::ALaw => out.extend(bytes.iter().map(|b| f32::from(a_law(*b)) / 32768.0)),
            Self::MuLaw => out.extend(bytes.iter().map(|b| f32::from(mu_law(*b)) / 32768.0)),
        }
    }
}

/// One sample that isn't a number would silence everything that is mixed with it.
fn finite(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

/// G.711, as telephones in Europe have it.
fn a_law(byte: u8) -> i16 {
    let byte = byte ^ 0x55;
    let part = (i16::from(byte & 0xf) << 4) + 8;
    let value = match byte >> 4 & 7 {
        0 => part,
        size => (part + 0x100) << (size - 1),
    };
    if byte & 0x80 == 0 { -value } else { value }
}

/// G.711, as telephones in America and Japan have it.
fn mu_law(byte: u8) -> i16 {
    let byte = !byte;
    let value = (((i16::from(byte & 0xf) << 3) + 0x84) << (byte >> 4 & 7)) - 0x84;
    if byte & 0x80 == 0 { value } else { -value }
}

pub(super) struct Wav {
    sample: Sample,
    /// How long one sample of every channel is.
    frame: usize,
    /// Where the samples are in the file.
    data: std::ops::Range<u64>,
}

/// Whether a file begins like one of these.
pub(super) fn is(start: &[u8]) -> bool {
    start.len() >= 12
        && (start.starts_with(b"RIFF") || start.starts_with(b"RF64"))
        && &start[8..12] == b"WAVE"
}

/// Reads everything up to the samples.
pub(super) fn open(reader: &mut Reader) -> Result<Stream, Error> {
    let end = Error::Damaged("the file ends before its sound begins");
    reader.skip(12);
    let mut format = None;
    let mut long_size = None;
    loop {
        let Some(head) = reader.exactly(8)? else {
            return Err(end);
        };
        let name = [head[0], head[1], head[2], head[3]];
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        reader.skip(8);
        match &name {
            b"fmt " => {
                let Some(fields) = reader.exactly(size.min(40) as usize)? else {
                    return Err(end);
                };
                format = Some(read_format(fields)?);
            }
            // The sizes of files over 4 GB.
            b"ds64" => {
                if let Some(fields) = reader.exactly(16)? {
                    let bytes = [8, 9, 10, 11, 12, 13, 14, 15].map(|i| fields[i]);
                    long_size = Some(u64::from_le_bytes(bytes));
                }
            }
            b"data" => {
                let Some((sample, rate, channels)) = format else {
                    return Err(Error::Damaged("the samples come before their format"));
                };
                let start = reader.position();
                let length = reader.length();
                let size = match (size, long_size) {
                    // Who writes into a pipe doesn't know the size yet.
                    (0 | u32::MAX, None) => None,
                    (u32::MAX, Some(size)) => Some(size),
                    (size, _) => Some(u64::from(size)),
                };
                // A file that was cut off plays as far as it goes.
                let rest = length.map(|length| length.saturating_sub(start));
                let size = match (size, rest) {
                    (Some(size), Some(rest)) => Some(size.min(rest)),
                    (size, rest) => size.or(rest),
                };
                let frame = sample.bytes() * usize::from(channels);
                let frames = size.map(|size| size / frame as u64);
                let end = frames.map_or(u64::MAX, |frames| start + frames * frame as u64);
                return Ok(Stream {
                    info: Info {
                        format: Format::Wav,
                        rate,
                        channels,
                        frames,
                    },
                    delay: 0,
                    is_exact: true,
                    decode: Box::new(Wav {
                        sample,
                        frame,
                        data: start..end,
                    }),
                });
            }
            _ => {}
        }
        // Parts begin at even places.
        reader.skip(u64::from(size) + u64::from(size & 1));
    }
}

fn read_format(fields: &[u8]) -> Result<(Sample, u32, u8), Error> {
    if fields.len() < 16 {
        return Err(Error::Damaged("the format of the samples is too short"));
    }
    let short = |at: usize| u16::from_le_bytes([fields[at], fields[at + 1]]);
    let mut kind = short(0);
    let channels = short(2);
    let rate = u32::from_le_bytes([fields[4], fields[5], fields[6], fields[7]]);
    let bits = short(14);
    // The long form has the number as the start of an identifier.
    if kind == 0xfffe && fields.len() >= 26 {
        kind = short(24);
    }
    let sample = match (kind, bits) {
        (1, 8) => Sample::U8,
        (1, 9..=16) => Sample::I16,
        (1, 17..=24) => Sample::I24,
        (1, 25..=32) => Sample::I32,
        (3, 32) => Sample::F32,
        (3, 64) => Sample::F64,
        (6, 8) => Sample::ALaw,
        (7, 8) => Sample::MuLaw,
        _ => return Err(Error::Unsupported),
    };
    let channels = u8::try_from(channels).map_err(|_| Error::Unsupported)?;
    // Some programs leave room between the samples of a block.
    if usize::from(short(12)) != sample.bytes() * usize::from(channels) {
        return Err(Error::Unsupported);
    }
    Ok((sample, rate, channels))
}

impl Decode for Wav {
    fn next(&mut self, reader: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        const FRAMES: usize = 1024;
        let rest = self.data.end.saturating_sub(reader.position());
        let wanted = rest.min((FRAMES * self.frame) as u64) as usize;
        let bytes = reader.peek(wanted)?;
        let count = bytes.len().min(wanted) / self.frame * self.frame;
        self.sample.read(&bytes[..count], out);
        reader.skip(count as u64);
        Ok(count > 0)
    }

    fn seek(&mut self, reader: &mut Reader, frame: u64) -> Result<u64, Error> {
        let at = frame.saturating_mul(self.frame as u64);
        let at = self.data.start.saturating_add(at).min(self.data.end);
        reader.jump(at);
        Ok((at - self.data.start) / self.frame as u64)
    }
}
