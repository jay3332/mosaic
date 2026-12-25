//! The pictures of a surface: as many as the server needs, and what is out of date in each.

use std::rc::Rc;

use super::ffi::{Arg, Connection, Proxy};
use super::protocol::{WL_BUFFER, WL_SHM_POOL, wl_buffer, wl_shm, wl_shm_pool};
use crate::geometry::Damage;
use crate::platform::memory::Memory;

/// How many frames back a buffer's content is still useful.
const HISTORY: usize = 4;
/// Two are usual when the server reads while the next frame is drawn. More would only show later what is drawn now.
const MAX_BUFFERS: usize = 3;

struct Slot {
    memory: Rc<Memory>,
    pool: Proxy,
    buffer: Option<Proxy>,
    width: u32,
    height: u32,
    stride: u32,
    /// The frame it holds, 0 when its content is undefined.
    frame: u64,
    /// The server is reading it.
    busy: bool,
}

/// A buffer to draw into.
pub(super) struct Drawing {
    pub(super) slot: usize,
    pub(super) memory: Rc<Memory>,
    pub(super) previous: Option<Rc<Memory>>,
    pub(super) stride: u32,
    pub(super) age: u32,
    pub(super) stale: Damage,
}

/// The buffers of one surface.
pub(super) struct Buffers {
    slots: Vec<Slot>,
    frame: u64,
    /// What changed in frame `n`, at `n % HISTORY`.
    history: [Damage; HISTORY],
    transparent: bool,
}

impl Buffers {
    pub(super) fn new(transparent: bool) -> Self {
        Self {
            slots: Vec::new(),
            frame: 0,
            history: [Damage::ALL; HISTORY],
            transparent,
        }
    }

    /// Whether anything was shown yet.
    pub(super) fn has_picture(&self) -> bool {
        self.frame > 0
    }

    /// Whether there is a buffer the server isn't using.
    pub(super) fn has_free(&self) -> bool {
        self.slots.len() < MAX_BUFFERS || self.slots.iter().any(|s| !s.busy)
    }

    /// Finds or makes a buffer of this size.
    pub(super) fn acquire(
        &mut self,
        c: &Connection,
        shm: Proxy,
        width: u32,
        height: u32,
    ) -> Option<Drawing> {
        // The one that is the least out of date.
        let best = (0..self.slots.len())
            .filter(|&i| !self.slots[i].busy)
            .max_by_key(|&i| (self.slots[i].has_size(width, height), self.slots[i].frame));
        let slot = match best {
            Some(i) => i,
            None if self.slots.len() < MAX_BUFFERS => {
                self.slots.push(Slot::new(c, shm, width, height)?);
                self.slots.len() - 1
            }
            None => return None,
        };
        if !self.slots[slot].has_size(width, height)
            && !self.slots[slot].resize(c, width, height, self.transparent)
        {
            let old = self.slots.remove(slot);
            old.destroy(c);
            let mut new = Slot::new(c, shm, width, height)?;
            new.resize(c, width, height, self.transparent);
            self.slots.insert(slot, new);
        }
        let s = &self.slots[slot];
        let (age, stale) = self.age(s.frame);
        let previous = self
            .slots
            .iter()
            .enumerate()
            .find(|(i, p)| {
                *i != slot
                    && p.frame > 0
                    && p.frame == self.frame
                    && p.has_size(width, height)
                    && p.stride == s.stride
            })
            .map(|(_, p)| p.memory.clone());
        Some(Drawing {
            slot,
            memory: s.memory.clone(),
            previous,
            stride: s.stride,
            age,
            stale,
        })
    }

    /// How many frames ago this one was shown, and what has changed since then.
    fn age(&self, frame: u64) -> (u32, Damage) {
        let passed = self.frame - frame;
        if frame == 0 || passed >= HISTORY as u64 {
            return (0, Damage::ALL);
        }
        let mut stale = Damage::NONE;
        for f in frame + 1..=self.frame {
            stale.add_all(&self.history[f as usize % HISTORY]);
        }
        (passed as u32 + 1, stale)
    }

    /// The buffer was drawn and is about to be given to the server. Returns the server's name for it.
    pub(super) fn present(&mut self, c: &Connection, slot: usize, damage: Damage) -> Option<Proxy> {
        self.frame += 1;
        self.history[self.frame as usize % HISTORY] = damage;
        // An animation needed more buffers than are needed now.
        while let Some(i) = self
            .slots
            .iter()
            .enumerate()
            .rposition(|(i, s)| i > slot && !s.busy && s.frame + 60 < self.frame)
        {
            self.slots.remove(i).destroy(c);
        }
        let s = &mut self.slots[slot];
        s.frame = self.frame;
        s.busy = true;
        s.buffer
    }

    /// The server has finished with a buffer. False when it isn't one of these.
    pub(super) fn released(&mut self, buffer: Proxy) -> bool {
        match self.slots.iter_mut().find(|s| s.buffer == Some(buffer)) {
            Some(slot) => {
                slot.busy = false;
                true
            }
            None => false,
        }
    }

    pub(super) fn destroy(self, c: &Connection) {
        for slot in self.slots {
            slot.destroy(c);
        }
    }
}

impl Slot {
    fn new(c: &Connection, shm: Proxy, width: u32, height: u32) -> Option<Self> {
        // Some more, so that not every step of a resize needs new memory.
        let pixels = width.next_multiple_of(64) as usize * height.next_multiple_of(64) as usize;
        let memory = Memory::file(pixels * 4)?;
        let args = [
            Arg::New,
            Arg::Int(memory.descriptor()),
            Arg::Int(memory.len() as i32),
        ];
        let pool = c.create(shm, wl_shm::CREATE_POOL, &WL_SHM_POOL, &args);
        Some(Self {
            memory: Rc::new(memory),
            pool,
            buffer: None,
            width: 0,
            height: 0,
            stride: 0,
            frame: 0,
            busy: false,
        })
    }

    fn has_size(&self, width: u32, height: u32) -> bool {
        self.buffer.is_some() && (self.width, self.height) == (width, height)
    }

    /// Uses the same memory for another size. False when it is too small, or much too large.
    fn resize(&mut self, c: &Connection, width: u32, height: u32, transparent: bool) -> bool {
        // No space at the end of a row: KWin before Plasma 6.2 doesn't look at the length of rows when it reads the first picture of a window.
        let stride = width;
        let (needed, available) = (stride as usize * height as usize * 4, self.memory.len());
        if needed > available || available > needed * 3 + (1 << 20) {
            return false;
        }
        if let Some(old) = self.buffer.take() {
            c.end(old, wl_buffer::DESTROY);
        }
        // ARGB8888 or XRGB8888.
        let format = u32::from(!transparent);
        let args = [
            Arg::New,
            Arg::Int(0),
            Arg::Int(width as i32),
            Arg::Int(height as i32),
            Arg::Int(stride as i32 * 4),
            Arg::Uint(format),
        ];
        self.buffer = Some(c.create(self.pool, wl_shm_pool::CREATE_BUFFER, &WL_BUFFER, &args));
        (self.width, self.height, self.stride, self.frame) = (width, height, stride, 0);
        true
    }

    fn destroy(self, c: &Connection) {
        if let Some(buffer) = self.buffer {
            c.end(buffer, wl_buffer::DESTROY);
        }
        c.end(self.pool, wl_shm_pool::DESTROY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::PxRect;

    #[test]
    fn stale_areas_are_those_of_the_frames_in_between() {
        let mut b = Buffers::new(false);
        assert_eq!(b.age(0), (0, Damage::ALL));
        let rect = |i: i32| Damage::rect(PxRect::new(i * 10, 0, 5, 5));
        for i in 1..=9 {
            b.frame = i;
            b.history[i as usize % HISTORY] = rect(i as i32);
        }
        assert_eq!(b.age(9), (1, Damage::NONE));
        assert_eq!(b.age(8), (2, rect(9)));
        let mut two = rect(8);
        two.add_all(&rect(9));
        assert_eq!(b.age(7), (3, two));
        // Too long ago to be remembered.
        assert_eq!(b.age(5), (0, Damage::ALL));
    }
}
