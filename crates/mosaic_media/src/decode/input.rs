//! Where the bytes of a file come from, and reading them from front to back with jumps.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;

/// The bytes of a sound file: in memory, on the disk, or arriving from the network.
///
/// It is read from a thread that may wait, never from the one that paints and never from the one that sounds.
pub trait Input: Send {
    /// Reads bytes from this place on into a part of `into`, and gives how many. 0 is the end of the file.
    ///
    /// # Errors
    /// If there will be no more bytes, because the disk or the network failed.
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize>;

    /// How long the file is, if that is known.
    fn length(&mut self) -> Option<u64>;

    /// Whether any place can be read at once. If not, jumps go to a place that was estimated instead of looking for it.
    fn is_near(&self) -> bool {
        true
    }

    /// Where it is on the disk, if it is there: Apple's systems read the pictures of videos themselves.
    #[cfg(target_vendor = "apple")]
    fn path(&self) -> Option<std::path::PathBuf> {
        None
    }
}

impl Input for Box<dyn Input> {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        (**self).read_at(at, into)
    }

    fn length(&mut self) -> Option<u64> {
        (**self).length()
    }

    fn is_near(&self) -> bool {
        (**self).is_near()
    }

    #[cfg(target_vendor = "apple")]
    fn path(&self) -> Option<std::path::PathBuf> {
        (**self).path()
    }
}

impl Input for &'static [u8] {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        Ok(copy(self, at, into))
    }

    fn length(&mut self) -> Option<u64> {
        Some(self.len() as u64)
    }
}

/// Copies what `bytes` has from this place on, and gives how much that is.
fn copy(bytes: &[u8], at: u64, into: &mut [u8]) -> usize {
    let rest = usize::try_from(at).ok().and_then(|at| bytes.get(at..));
    let rest = rest.unwrap_or_default();
    let count = rest.len().min(into.len());
    into[..count].copy_from_slice(&rest[..count]);
    count
}

impl Input for Arc<[u8]> {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        Ok(copy(self, at, into))
    }

    fn length(&mut self) -> Option<u64> {
        Some(self.len() as u64)
    }
}

impl Input for File {
    fn read_at(&mut self, at: u64, into: &mut [u8]) -> io::Result<usize> {
        self.seek(SeekFrom::Start(at))?;
        loop {
            match self.read(into) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }

    fn length(&mut self) -> Option<u64> {
        self.metadata().ok().map(|metadata| metadata.len())
    }

    #[cfg(all(target_vendor = "apple", feature = "picture"))]
    fn path(&self) -> Option<std::path::PathBuf> {
        crate::picture::apple::path_of(self)
    }
}

/// How much is read at once.
const PIECE: usize = 16 * 1024;

/// Bytes in the order of the file, with a look at those that come next.
pub(super) struct Reader {
    input: Box<dyn Input>,
    /// What was read and may be needed.
    buffer: Vec<u8>,
    /// How much of the buffer is used up.
    used: usize,
    /// The place in the file where the buffer begins.
    start: u64,
    is_at_end: bool,
}

impl Reader {
    pub fn new(input: Box<dyn Input>) -> Self {
        Self {
            input,
            buffer: Vec::new(),
            used: 0,
            start: 0,
            is_at_end: false,
        }
    }

    /// Where the bytes come from.
    #[cfg(feature = "system")]
    pub fn into_input(self) -> Box<dyn Input> {
        self.input
    }

    /// How long the file is, if that is known.
    #[cfg(any(feature = "wav", feature = "flac", feature = "mp3", feature = "vorbis"))]
    pub fn length(&mut self) -> Option<u64> {
        self.input.length()
    }

    /// Whether any place can be read at once.
    pub fn is_near(&self) -> bool {
        self.input.is_near()
    }

    /// The place of the next byte.
    pub fn position(&self) -> u64 {
        self.start + self.used as u64
    }

    /// The next bytes: at least `count`, and fewer only at the end of the file. Nothing is used up.
    pub fn peek(&mut self, count: usize) -> io::Result<&[u8]> {
        while self.buffer.len() - self.used < count && !self.is_at_end {
            if self.used > 0 {
                self.buffer.drain(..self.used);
                self.start += self.used as u64;
                self.used = 0;
            }
            let old = self.buffer.len();
            self.buffer.resize(old + PIECE, 0);
            let read = self
                .input
                .read_at(self.start + old as u64, &mut self.buffer[old..]);
            self.buffer
                .truncate(old + read.as_ref().map_or(0, |count| (*count).min(PIECE)));
            self.is_at_end = read? == 0;
        }
        Ok(&self.buffer[self.used..])
    }

    /// Exactly the next `count` bytes, or nothing if the file ends before.
    pub fn exactly(&mut self, count: usize) -> io::Result<Option<&[u8]>> {
        Ok(self.peek(count)?.get(..count))
    }

    /// Goes on by some bytes, also past the ones that were looked at.
    pub fn skip(&mut self, count: u64) {
        let here = self.position();
        self.jump(here.saturating_add(count));
    }

    /// Goes to a place of the file.
    pub fn jump(&mut self, to: u64) {
        let inside = to
            .checked_sub(self.start)
            .and_then(|at| usize::try_from(at).ok());
        if let Some(at) = inside.filter(|at| *at <= self.buffer.len()) {
            self.used = at;
        } else {
            self.buffer.clear();
            self.used = 0;
            self.start = to;
            self.is_at_end = false;
        }
    }
}
