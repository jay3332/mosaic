//! Frames on their way from the thread that decodes to the one that sounds, which must never wait.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use super::Frame;

/// One thread writes and one reads, and neither waits for the other.
pub(super) struct Ring {
    /// Bits of `f32`, because there are no atomics for them.
    frames: Box<[[AtomicU32; 2]]>,
    /// How many frames were ever written, and how many read.
    written: AtomicU64,
    read: AtomicU64,
    /// How many frames of silence came after the last one.
    after: AtomicU64,
    /// How many frames of silence went to the device since a frame was read.
    quiet: AtomicU64,
    /// Whether there is enough to begin, or to go on after there was nothing. The writer sets it, and the reader takes it
    /// back when it runs out.
    is_ready: AtomicBool,
    /// Whether nothing comes after what was written.
    is_complete: AtomicBool,
    /// Whether the first frame is the beginning of a track, and not a place in the middle.
    is_beginning: bool,
}

impl Ring {
    pub fn new(room: usize, is_beginning: bool) -> Self {
        Self {
            frames: (0..room.next_power_of_two())
                .map(|_| Default::default())
                .collect(),
            written: AtomicU64::new(0),
            read: AtomicU64::new(0),
            after: AtomicU64::new(0),
            quiet: AtomicU64::new(0),
            is_ready: AtomicBool::new(false),
            is_complete: AtomicBool::new(false),
            is_beginning,
        }
    }

    pub fn size(&self) -> usize {
        self.frames.len()
    }

    /// How many frames can be read.
    pub fn filled(&self) -> usize {
        // For a third thread, both may have gone on between the two looks.
        let written = self.written.load(Ordering::Acquire);
        written.saturating_sub(self.read.load(Ordering::Acquire)) as usize
    }

    /// How many frames were read since the beginning.
    pub fn read(&self) -> u64 {
        self.read.load(Ordering::Acquire)
    }

    /// How many frames went to the device since the beginning, with the silence after the last one.
    pub fn sent(&self) -> u64 {
        self.read() + self.after.load(Ordering::Acquire)
    }

    /// Counts silence after the last frame. Only for the thread that reads.
    pub fn add_silence(&self, count: usize) {
        self.after.fetch_add(count as u64, Ordering::Release);
    }

    /// How many frames of silence went to the device since the last one that was read.
    pub fn quiet(&self) -> u64 {
        self.quiet.load(Ordering::Acquire)
    }

    /// Counts silence during a pause. Only for the thread that reads.
    pub fn add_quiet(&self, count: usize) {
        self.quiet.fetch_add(count as u64, Ordering::Release);
    }

    /// Whether the next frame that is read is the beginning of a track.
    pub fn is_at_beginning(&self) -> bool {
        self.is_beginning && self.read() == 0
    }

    pub fn is_ready(&self) -> bool {
        self.is_ready.load(Ordering::Acquire)
    }

    pub fn set_ready(&self, is_ready: bool) {
        self.is_ready.store(is_ready, Ordering::Release);
    }

    pub fn is_complete(&self) -> bool {
        self.is_complete.load(Ordering::Acquire)
    }

    /// Nothing more is written after this.
    pub fn complete(&self) {
        self.is_complete.store(true, Ordering::Release);
        self.set_ready(true);
    }

    /// Whether everything was read.
    pub fn is_over(&self) -> bool {
        self.is_complete() && self.filled() == 0
    }

    /// Writes as many frames as there is room for. Only for the thread that writes.
    pub fn write(&self, frames: &[Frame]) -> usize {
        let written = self.written.load(Ordering::Relaxed);
        let count = frames.len().min(self.size() - self.filled());
        for (at, frame) in (written as usize..).zip(&frames[..count]) {
            let place = &self.frames[at & (self.size() - 1)];
            place[0].store(frame[0].to_bits(), Ordering::Relaxed);
            place[1].store(frame[1].to_bits(), Ordering::Relaxed);
        }
        self.written
            .store(written + count as u64, Ordering::Release);
        count
    }

    /// Gives the next frames to `each`, as many as there are up to `most`. Only for the thread that reads.
    pub fn take(&self, most: usize, mut each: impl FnMut(usize, Frame)) -> usize {
        let read = self.read.load(Ordering::Relaxed);
        let count = most.min(self.filled());
        for i in 0..count {
            let place = &self.frames[(read as usize + i) & (self.size() - 1)];
            let side = |side: &AtomicU32| f32::from_bits(side.load(Ordering::Relaxed));
            each(i, [side(&place[0]), side(&place[1])]);
        }
        if count > 0 {
            self.quiet.store(0, Ordering::Release);
        }
        self.read.store(read + count as u64, Ordering::Release);
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_arrives_in_order() {
        let ring = Ring::new(100, true);
        assert_eq!(ring.size(), 128);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut next = 0;
                while next < 100_000 {
                    let part: Vec<Frame> =
                        (next..next + 37).map(|i| [i as f32, -(i as f32)]).collect();
                    let written = ring.write(&part);
                    next += written;
                    if written == 0 {
                        std::thread::yield_now();
                    }
                }
                ring.complete();
            });
            let mut next = 0;
            while !ring.is_over() {
                let read = ring.take(50, |i, frame| {
                    assert_eq!(frame, [(next + i) as f32, -((next + i) as f32)]);
                });
                next += read;
                if read == 0 {
                    std::thread::yield_now();
                }
            }
            assert!(next >= 100_000);
        });
    }
}
