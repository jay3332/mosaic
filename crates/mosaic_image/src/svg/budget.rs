//! What a drawing may cost. A small file can ask for more time and memory than anyone would give it.

use super::path::Lines;
use crate::{Error, Options};

/// How many steps it takes to read a byte of text, if it is made of many short values.
pub(super) const TEXT: u64 = 16;

pub(super) struct Budget {
    /// Steps that are left, about a nanosecond each.
    work: u64,
    /// Pixels of canvases that can still be allocated. Masks count for a quarter.
    memory: u64,
    /// How long the lines of a shape can get.
    pub lines: usize,
}

impl Budget {
    /// Enough for a small drawing.
    #[cfg(test)]
    pub fn small() -> Budget {
        Budget::new(1, 0, &Options::default())
    }

    /// The budget for a picture with so many pixels from a file with so many bytes.
    pub fn new(pixels: u64, bytes: usize, options: &Options) -> Budget {
        // About two seconds are the most that anyone would wait, whatever the size.
        let work = (1 << 28) + 40 * pixels + 64 * bytes as u64;
        // The same bound as for the size of a picture.
        let max_pixels = options.max_pixels.min(isize::MAX as u64 / 32);
        Budget {
            work: work.min(1_600_000_000),
            memory: max_pixels * 4 - pixels,
            lines: (1 << 17) + (max_pixels.min(1 << 26) / 32) as usize + 4 * bytes.min(1 << 26),
        }
    }

    pub fn spend(&mut self, steps: u64) -> Result<(), Error> {
        const TOO_MUCH: Error = Error::Unsupported("a drawing with this much detail");
        self.work = self.work.checked_sub(steps).ok_or(TOO_MUCH)?;
        Ok(())
    }

    pub fn take_memory(&mut self, pixels: u64) -> Result<(), Error> {
        self.memory = self.memory.checked_sub(pixels).ok_or(Error::TooLarge)?;
        Ok(())
    }

    pub fn give_memory_back(&mut self, pixels: u64) {
        self.memory += pixels;
    }

    pub fn check_lines(&self, lines: &Lines) -> Result<(), Error> {
        if lines.size() > self.lines {
            return Err(Error::Unsupported("a shape with this many points"));
        }
        Ok(())
    }
}
