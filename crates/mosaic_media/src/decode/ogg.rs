//! Ogg: packets in pages, after RFC 3533.

use super::Error;
use super::input::Reader;

/// How long the beginning of a page is, before the sizes of its parts.
const HEAD: usize = 27;

/// A page can't be longer than this.
pub(super) const LONGEST_PAGE: usize = HEAD + 255 + 255 * 255;

/// The longest packet that is put together. Sound has much shorter ones.
const LONGEST_PACKET: usize = 1 << 24;

/// The beginning of a page.
#[derive(Clone, Copy, Debug)]
pub(super) struct Page {
    /// Which of several streams in the file it belongs to.
    pub stream: u32,
    /// Something that counts, at the end of the last packet that ends here. Nothing if none does.
    pub time: Option<i64>,
    /// Whether it begins with the rest of a packet from the page before.
    pub is_continued: bool,
    pub is_first: bool,
    pub is_last: bool,
    /// Where it is in the file.
    pub place: u64,
    /// How long it is.
    pub length: usize,
}

/// Goes to the next page at most `limit` bytes away, and reads its beginning. Pages that were damaged are left out.
pub(super) fn find(reader: &mut Reader, limit: u64) -> Result<Option<Page>, Error> {
    let end = reader.position().saturating_add(limit);
    loop {
        let bytes = reader.peek(HEAD)?;
        if bytes.len() < HEAD {
            return Ok(None);
        }
        let found = bytes.windows(4).position(|bytes| bytes == b"OggS");
        let skip = found.unwrap_or(bytes.len() - 3);
        reader.skip(skip as u64);
        if reader.position() > end {
            return Ok(None);
        }
        if found.is_some() {
            if let Some(page) = read(reader)? {
                return Ok(Some(page));
            }
            reader.skip(1);
        }
    }
}

/// Reads the page that begins here, if it is one.
fn read(reader: &mut Reader) -> Result<Option<Page>, Error> {
    let place = reader.position();
    let Some(head) = reader.exactly(HEAD)? else {
        return Ok(None);
    };
    let parts = usize::from(head[26]);
    let Some(head) = reader.exactly(HEAD + parts)? else {
        return Ok(None);
    };
    let size: usize = head[HEAD..].iter().map(|size| usize::from(*size)).sum();
    let length = HEAD + parts + size;
    let Some(bytes) = reader.exactly(length)? else {
        return Ok(None);
    };
    let number =
        |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    let time = i64::from(number(6)) | i64::from(number(10) as i32) << 32;
    let is_right = bytes[4] == 0 && number(22) == check(bytes);
    Ok(is_right.then_some(Page {
        stream: number(14),
        time: Some(time).filter(|time| *time != -1),
        is_continued: bytes[5] & 1 != 0,
        is_first: bytes[5] & 2 != 0,
        is_last: bytes[5] & 4 != 0,
        place,
        length,
    }))
}

/// The number that a page has at place 22, computed as if zeros were there.
fn check(page: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0; 256];
        let mut i = 0;
        while i < 256 {
            let mut crc = (i as u32) << 24;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc >> 31 != 0 {
                    crc << 1 ^ 0x04c1_1db7
                } else {
                    crc << 1
                };
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };
    let add = |crc: u32, byte: &u8| crc << 8 ^ TABLE[usize::from((crc >> 24) as u8 ^ byte)];
    let crc = page[..22].iter().fold(0, add);
    let crc = [0; 4].iter().fold(crc, add);
    page[26..].iter().fold(crc, add)
}

/// The packets of one stream.
#[derive(Default)]
pub(super) struct Packets {
    pub stream: u32,
    /// The bytes of all packets of a page, and of one that began before it.
    bytes: Vec<u8>,
    /// Where those end that are complete, the next one first.
    ends: std::collections::VecDeque<usize>,
    /// Where the next packet begins.
    at: usize,
    /// Whether the last packet goes on in the next page.
    is_open: bool,
    /// The page that was read last.
    pub page: Option<Page>,
}

impl Packets {
    /// Those of one stream.
    pub fn new(stream: u32) -> Self {
        Self {
            stream,
            ..Self::default()
        }
    }

    /// Forgets all packets, and goes on wherever the reader is.
    pub fn reset(&mut self) {
        *self = Self::new(self.stream);
    }

    /// How many packets are ready.
    pub fn count(&self) -> usize {
        self.ends.len()
    }

    /// Those that are ready.
    pub fn ready(&self) -> impl Iterator<Item = &[u8]> {
        let starts = std::iter::once(self.at).chain(self.ends.iter().copied());
        starts
            .zip(&self.ends)
            .map(|(start, end)| &self.bytes[start..*end])
    }

    /// Reads the next page of the stream. `false` at its end.
    pub fn read_page(&mut self, reader: &mut Reader) -> Result<bool, Error> {
        if self.page.is_some_and(|page| page.is_last) {
            return Ok(false);
        }
        loop {
            let Some(page) = find(reader, u64::MAX)? else {
                return Ok(false);
            };
            if page.stream != self.stream {
                reader.skip(page.length as u64);
                continue;
            }
            self.page = Some(page);
            self.bytes.drain(..self.at);
            for end in &mut self.ends {
                *end -= self.at;
            }
            self.at = 0;
            let Some(bytes) = reader.exactly(page.length)? else {
                return Ok(false);
            };
            let (head, mut rest) = bytes.split_at(HEAD + usize::from(bytes[26]));
            // The rest of a packet whose beginning is missing, or a beginning whose rest is.
            let mut is_lost = page.is_continued && !self.is_open;
            if self.is_open && !page.is_continued {
                self.bytes.truncate(self.ends.back().copied().unwrap_or(0));
            }
            self.is_open = false;
            for size in &head[HEAD..] {
                let (part, after) = rest.split_at(usize::from(*size));
                rest = after;
                if !is_lost {
                    self.bytes.extend_from_slice(part);
                    self.is_open = *size == 255;
                    if !self.is_open {
                        self.ends.push_back(self.bytes.len());
                    }
                }
                is_lost &= *size == 255;
            }
            if self.bytes.len() > LONGEST_PACKET {
                return Err(Error::Damaged("a part of it is far too long"));
            }
            reader.skip(page.length as u64);
            return Ok(true);
        }
    }

    /// The next packet, if one is ready.
    pub fn next(&mut self) -> Option<&[u8]> {
        let end = self.ends.pop_front()?;
        let start = std::mem::replace(&mut self.at, end);
        Some(&self.bytes[start..end])
    }
}
