//! Ogg Vorbis, after the specification of Vorbis I.

mod block;
mod book;
mod setup;

use super::input::Reader;
use super::ogg::{self, Packets};
use super::{Decode, Error, Format, Info, Stream};
use block::Blocks;
use setup::Setup;

/// How far from the end the last page is looked for.
const END: u64 = 2 * ogg::LONGEST_PAGE as u64;

pub(super) struct Vorbis {
    packets: Packets,
    blocks: Blocks,
    /// Where the first page with sound is.
    start: u64,
    /// What the pages count for the first sample.
    first: i64,
    /// What the last page counts, and where it is.
    end: Option<(i64, u64)>,
    is_near: bool,
}

/// Whether a file begins like one of these.
pub(super) fn is(start: &[u8]) -> bool {
    start.starts_with(b"OggS")
}

/// Reads everything up to the first sound.
pub(super) fn open(reader: &mut Reader) -> Result<Stream, Error> {
    let cut = || Error::Damaged("the file ends before its sound begins");
    // Several streams can begin here. The first with sound counts.
    let (stream, head) = loop {
        let page = ogg::find(reader, 1 << 16)?.ok_or(Error::Unknown)?;
        if !page.is_first {
            return Err(Error::Unsupported);
        }
        let bytes = reader.exactly(page.length)?.unwrap_or_default();
        if let Some(head) = bytes
            .get(28..58)
            .filter(|head| head.starts_with(b"\x01vorbis"))
        {
            break (page.stream, head.to_vec());
        }
        reader.skip(page.length as u64);
    };
    let mut packets = Packets::new(stream);
    let mut packet = |reader: &mut Reader, kind: u8| loop {
        if packets.count() == 0 {
            if !packets.read_page(reader)? {
                return Err(cut());
            }
            continue;
        }
        let packet = packets.next().unwrap_or_default();
        return if packet.first() == Some(&kind) && packet.get(1..7) == Some(b"vorbis") {
            Ok(packet.to_vec())
        } else {
            Err(Error::Damaged("its beginning isn't complete"))
        };
    };
    packet(reader, 1)?;
    // Title and such.
    packet(reader, 3)?;
    let setup = packet(reader, 5)?;

    let number =
        |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (version, channels, rate) = (number(7), head[11], number(12));
    let (short, long) = (head[28] & 15, head[28] >> 4);
    if version != 0 || channels == 0 || !(6..=13).contains(&short) || !(short..=13).contains(&long)
    {
        return Err(Error::Damaged(
            "it says impossible things about its samples",
        ));
    }
    if channels > 8 {
        return Err(Error::Unsupported);
    }
    let setup = Setup::read(&setup, channels)?;
    let mut vorbis = Vorbis {
        packets,
        blocks: Blocks::new(setup, channels, [1 << short, 1 << long]),
        start: reader.position(),
        first: 0,
        end: None,
        is_near: reader.is_near(),
    };

    let mut delay = 0;
    if let Some((first, is_last)) = vorbis.count(reader)? {
        vorbis.first = first;
        // The first page can say that not everything at the beginning is to be heard. If it is also the last, that is about the
        // end.
        if first < 0 {
            delay = if is_last { 0 } else { first.unsigned_abs() };
            vorbis.first = 0;
        }
    }
    let mut frames = None;
    if vorbis.is_near
        && let Some(length) = reader.length()
    {
        reader.jump(length.saturating_sub(END).max(vorbis.start));
        while let Some(page) = ogg::find(reader, u64::MAX)? {
            if page.stream == stream
                && let Some(time) = page.time
            {
                vorbis.end = Some((time, page.place));
            }
            reader.skip(page.length as u64);
        }
        frames = vorbis
            .end
            .and_then(|(time, _)| u64::try_from(time.checked_sub(vorbis.first)?).ok());
    }
    vorbis.restart(reader, vorbis.start);
    Ok(Stream {
        info: Info {
            format: Format::Vorbis,
            rate,
            channels,
            frames,
        },
        delay,
        is_exact: frames.is_some(),
        decode: Box::new(vorbis),
    })
}

impl Vorbis {
    /// Goes to a page and forgets everything before.
    fn restart(&mut self, reader: &mut Reader, place: u64) {
        reader.jump(place);
        self.packets.reset();
        self.blocks.reset();
    }

    /// What the pages from here on count for the first sample that comes out, and whether the page that says it is the last.
    fn count(&mut self, reader: &mut Reader) -> Result<Option<(i64, bool)>, Error> {
        self.packets.reset();
        let mut samples = 0;
        let mut last = None;
        while self.packets.read_page(reader)? {
            for packet in self.packets.ready() {
                let Some(size) = self.blocks.size(packet) else {
                    continue;
                };
                samples += last.map_or(0, |last| last + size) as i64 / 4;
                last = Some(size);
            }
            while self.packets.next().is_some() {}
            if let Some(page) = self.packets.page
                && let Some(time) = page.time
                && last.is_some()
            {
                return Ok(Some((time - samples, page.is_last)));
            }
        }
        Ok(None)
    }

    /// The last page that ends before a time, or the first.
    fn page_before(&mut self, reader: &mut Reader, time: i64) -> Result<u64, Error> {
        let Some((_, mut high)) = self.end else {
            return Ok(self.start);
        };
        let mut low = self.start;
        while high.saturating_sub(low) > ogg::LONGEST_PAGE as u64 {
            let middle = low + (high - low) / 2;
            reader.jump(middle);
            // The next page of this stream that has a time.
            let page = loop {
                match ogg::find(reader, high.saturating_sub(reader.position()))? {
                    Some(page) if page.place >= high => break None,
                    Some(page) if page.stream == self.packets.stream && page.time.is_some() => {
                        break Some(page);
                    }
                    Some(page) => reader.skip(page.length as u64),
                    None => break None,
                }
            };
            match page {
                Some(page) if page.time.is_some_and(|at| at < time) => low = page.place,
                _ => high = middle,
            }
        }
        // The rest one by one.
        reader.jump(low);
        let mut best = low;
        while let Some(page) = ogg::find(reader, u64::MAX)? {
            if page.stream == self.packets.stream
                && let Some(at) = page.time
            {
                if at >= time || page.is_last {
                    break;
                }
                best = page.place;
            }
            reader.skip(page.length as u64);
        }
        Ok(best)
    }
}

impl Decode for Vorbis {
    fn next(&mut self, reader: &mut Reader, out: &mut Vec<f32>) -> Result<bool, Error> {
        loop {
            if let Some(packet) = self.packets.next() {
                let old = out.len();
                self.blocks.decode(packet, out);
                if out.len() > old {
                    return Ok(true);
                }
            } else if !self.packets.read_page(reader)? {
                return Ok(false);
            }
        }
    }

    fn seek(&mut self, reader: &mut Reader, frame: u64) -> Result<u64, Error> {
        let time = self.first.saturating_add_unsigned(frame);
        let mut wanted = time;
        // Only a page further back can tell where one is on which no packet begins and ends.
        for _ in 0..8 {
            let place = self.page_before(reader, wanted)?;
            if place <= self.start {
                break;
            }
            self.restart(reader, place);
            if let Some((at, false)) = self.count(reader)?
                && at <= time
            {
                self.restart(reader, place);
                return Ok((at - self.first).max(0).unsigned_abs());
            }
            wanted -= 1 << 16;
        }
        self.restart(reader, self.start);
        Ok(0)
    }
}
