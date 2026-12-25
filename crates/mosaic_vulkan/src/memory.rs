//! Memory of the card, and of the computer where the card reaches it.
//!
//! A card gives few pieces of memory, and slowly, so they are large, and buffers share them. So do images, but never one piece with buffers, because
//! some cards want a distance between the two. Things that need more than half of the largest usual piece get one of their own, which is given back with
//! them.

use std::ptr::null;

use crate::{Error, vk};

/// What the first piece of a kind has, and what the later ones grow to. Memory of the computer is slow to get: 1 MB takes 0.35 ms at first, 4 MB take
/// 4 to 5, and 8 MB up to 20 (measured with NVIDIA).
const SMALLEST: u64 = 1 << 20;
const LARGEST: u64 = 64 << 20;

/// What buffers can be used for: everything, because that costs nothing.
const USAGE: u32 = vk::BUFFER_USAGE_TRANSFER_SRC_BIT
    | vk::BUFFER_USAGE_TRANSFER_DST_BIT
    | vk::BUFFER_USAGE_UNIFORM_BUFFER_BIT
    | vk::BUFFER_USAGE_STORAGE_BUFFER_BIT
    | vk::BUFFER_USAGE_INDEX_BUFFER_BIT
    | vk::BUFFER_USAGE_VERTEX_BUFFER_BIT;

/// Where memory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Where the card is fastest. The processor only reaches it if it reaches all memory of the card: then lists get there without a copy, for which
    /// 40 MB need 2.3 ms instead of 3.5, and memory for them is there after 1 ms instead of 14 to 25.
    Card,
    /// Where the card is as fast, and the processor writes and reads a few numbers. Cards may have little of it, and some have none: then it is like
    /// [`ToCard`](Self::ToCard).
    Both,
    /// Where the processor writes what the card reads.
    ToCard,
    /// Where the card writes what the processor reads.
    FromCard,
}

/// Memory for numbers.
///
/// Give it back with [`Device::free`](crate::Device::free) before the device goes away. The validation layer finds those that were forgotten.
pub struct Buffer {
    /// What Vulkan calls it.
    pub handle: vk::Buffer,
    /// In bytes.
    pub size: usize,
    /// Where the processor reaches it, or null.
    mapped: *mut u8,
    pub(crate) part: Part,
}

impl Buffer {
    /// Whether the processor reaches it, which is always so outside of [`Place::Card`].
    pub fn is_mapped(&self) -> bool {
        !self.mapped.is_null()
    }

    /// What is in it. Nothing if the processor can't reach it.
    ///
    /// # Safety
    /// Nothing that was submitted and isn't done may write to it as long as this is used.
    pub unsafe fn bytes(&self) -> &[u8] {
        if self.mapped.is_null() {
            return &[];
        }
        // SAFETY: the buffer has these bytes, which stay mapped as long as it exists.
        unsafe { std::slice::from_raw_parts(self.mapped, self.size) }
    }

    /// The same for changing it. What is submitted afterwards sees it.
    ///
    /// # Safety
    /// Nothing that was submitted and isn't done may use it as long as this is used.
    pub unsafe fn bytes_mut(&mut self) -> &mut [u8] {
        if self.mapped.is_null() {
            return &mut [];
        }
        // SAFETY: as above, and nobody else has it.
        unsafe { std::slice::from_raw_parts_mut(self.mapped, self.size) }
    }
}

// SAFETY: memory belongs to no thread, and whoever has the buffer has its address alone.
unsafe impl Send for Buffer {}

/// A part of a piece of memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// The piece.
    pub memory: vk::DeviceMemory,
    /// Where the part begins in it.
    pub start: u64,
    size: u64,
}

/// What shares a piece of memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tenants {
    Buffers,
    Images,
}

/// A piece of memory, which is mapped for as long as it exists if the processor can reach it.
struct Block {
    memory: vk::DeviceMemory,
    kind: u32,
    tenants: Tenants,
    size: u64,
    mapped: *mut u8,
    free: Free,
}

/// All memory of a device.
pub(crate) struct Memory {
    kinds: vk::PhysicalDeviceMemoryProperties,
    most: u64,
    blocks: Vec<Block>,
}

impl Memory {
    pub fn new(kinds: vk::PhysicalDeviceMemoryProperties, most: u64) -> Self {
        Self {
            kinds,
            most,
            blocks: Vec::new(),
        }
    }

    /// Makes a buffer.
    pub fn buffer(
        &mut self,
        vk: &vk::OfDevice,
        device: vk::Device,
        size: usize,
        place: Place,
    ) -> Result<Buffer, Error> {
        let info = vk::BufferCreateInfo {
            size: size.max(1) as u64,
            usage: USAGE,
            ..Default::default()
        };
        let mut handle = vk::Buffer::NULL;
        // SAFETY: the device exists, and there is room for the buffer.
        Error::check(unsafe {
            (vk.vkCreateBuffer)(device, &raw const info, null(), &raw mut handle)
        })?;
        let mut needs = vk::MemoryRequirements::default();
        // SAFETY: the buffer was made a moment ago.
        unsafe { (vk.vkGetBufferMemoryRequirements)(device, handle, &raw mut needs) };
        let part = self
            .take(vk, device, &needs, (place, Tenants::Buffers))
            .and_then(|(part, mapped)| {
                // SAFETY: nothing else has this part, which is as the buffer needs it.
                let bound =
                    unsafe { (vk.vkBindBufferMemory)(device, handle, part.memory, part.start) };
                match Error::check(bound) {
                    Ok(_) => Ok((part, mapped)),
                    Err(error) => {
                        self.give(vk, device, part);
                        Err(error)
                    }
                }
            });
        match part {
            Ok((part, mapped)) => Ok(Buffer {
                handle,
                size,
                mapped,
                part,
            }),
            Err(error) => {
                // SAFETY: nobody has seen this buffer.
                unsafe { (vk.vkDestroyBuffer)(device, handle, null()) };
                Err(error)
            }
        }
    }

    /// Destroys a buffer that nothing uses any more.
    pub fn free(&mut self, vk: &vk::OfDevice, device: vk::Device, buffer: Buffer) {
        // SAFETY: the caller says that nothing uses it, and nobody else has it.
        unsafe { (vk.vkDestroyBuffer)(device, buffer.handle, null()) };
        self.give(vk, device, buffer.part);
    }

    /// The kind of memory for a place, of those that are allowed. Drivers list the best ones first.
    fn kind(&self, (place, tenants): (Place, Tenants), allowed: u32) -> Option<u32> {
        let reachable =
            vk::MEMORY_PROPERTY_HOST_VISIBLE_BIT | vk::MEMORY_PROPERTY_HOST_COHERENT_BIT;
        let wishes = match place {
            Place::Card => [vk::MEMORY_PROPERTY_DEVICE_LOCAL_BIT, 0],
            Place::Both => [reachable | vk::MEMORY_PROPERTY_DEVICE_LOCAL_BIT, reachable],
            Place::ToCard => [reachable; 2],
            // Without a cache, reading takes 50 times as long.
            Place::FromCard => [reachable | vk::MEMORY_PROPERTY_HOST_CACHED_BIT, reachable],
        };
        let kinds = &self.kinds.memory_types[..self.kinds.memory_type_count as usize];
        let find = |wish: u32| {
            let mut all = kinds.iter().enumerate();
            all.position(|(i, kind)| allowed & 1 << i != 0 && kind.property_flags & wish == wish)
        };
        let best = wishes.into_iter().find_map(find)?;
        // The processor has nothing to do with images. Cards of which it reaches only a part have another heap for that.
        let same = |i: &usize| kinds[*i].heap_index == kinds[best].heap_index;
        let reached = find(reachable | vk::MEMORY_PROPERTY_DEVICE_LOCAL_BIT).filter(same);
        let is_list = (place, tenants) == (Place::Card, Tenants::Buffers);
        Some(reached.filter(|_| is_list).unwrap_or(best) as u32)
    }

    /// Finds a part that nobody has, and where it is mapped, or null.
    pub fn take(
        &mut self,
        vk: &vk::OfDevice,
        device: vk::Device,
        needs: &vk::MemoryRequirements,
        (place, tenants): (Place, Tenants),
    ) -> Result<(Part, *mut u8), Error> {
        let none = || Error::Refused("the graphics card has no memory for this".into());
        let kind = self.kind((place, tenants), needs.memory_type_bits);
        let kind = kind.ok_or_else(none)?;
        let mut count = 0;
        let same = |block: &&mut Block| block.kind == kind && block.tenants == tenants;
        for block in self.blocks.iter_mut().filter(same) {
            if let Some(found) = block.part(needs) {
                return Ok(found);
            }
            count += 1;
        }
        if needs.size > self.most {
            return Err(none());
        }
        let mut size = needs.size;
        if size <= LARGEST / 2 {
            let usual = (SMALLEST << count.min(8)).min(LARGEST);
            size = usual.max((size * 2).next_power_of_two()).min(self.most);
        }
        let block = Self::block(vk, device, kind, size, &self.kinds).or_else(|_| {
            // Whatever isn't needed now can go, and the rest has to be enough.
            self.trim(vk, device, |_| true);
            Self::block(vk, device, kind, needs.size, &self.kinds)
        })?;
        self.blocks.push(Block { tenants, ..block });
        let block = self.blocks.last_mut();
        block.and_then(|block| block.part(needs)).ok_or_else(none)
    }

    /// How many pieces there are now.
    #[cfg(test)]
    pub fn blocks(&self) -> usize {
        self.blocks.len()
    }

    fn block(
        vk: &vk::OfDevice,
        device: vk::Device,
        kind: u32,
        size: u64,
        kinds: &vk::PhysicalDeviceMemoryProperties,
    ) -> Result<Block, Error> {
        let info = vk::MemoryAllocateInfo {
            allocation_size: size,
            memory_type_index: kind,
            ..Default::default()
        };
        let mut memory = vk::DeviceMemory::NULL;
        // SAFETY: there is room for the memory.
        Error::check(unsafe {
            (vk.vkAllocateMemory)(device, &raw const info, null(), &raw mut memory)
        })?;
        let mut mapped = std::ptr::null_mut();
        let reachable =
            vk::MEMORY_PROPERTY_HOST_VISIBLE_BIT | vk::MEMORY_PROPERTY_HOST_COHERENT_BIT;
        if kinds.memory_types[kind as usize].property_flags & reachable == reachable {
            // SAFETY: the processor can reach this memory, and it is mapped only once.
            let result =
                unsafe { (vk.vkMapMemory)(device, memory, 0, vk::WHOLE_SIZE, 0, &raw mut mapped) };
            if let Err(error) = Error::check(result) {
                // SAFETY: nobody has seen this memory.
                unsafe { (vk.vkFreeMemory)(device, memory, null()) };
                return Err(error);
            }
        }
        Ok(Block {
            memory,
            kind,
            tenants: Tenants::Buffers,
            size,
            mapped: mapped.cast(),
            free: Free(vec![(0, size)]),
        })
    }

    /// Takes back a part that nothing uses any more. One usual piece of each kind stays for later when it is empty.
    pub fn give(&mut self, vk: &vk::OfDevice, device: vk::Device, part: Part) {
        let Some(at) = self.blocks.iter().position(|b| b.memory == part.memory) else {
            return;
        };
        self.blocks[at]
            .free
            .give(part.start, part.start + part.size);
        if !self.blocks[at].is_empty() {
            return;
        }
        let (kind, memory, is_usual) = {
            let block = &self.blocks[at];
            let kind = (block.kind, block.tenants);
            (kind, block.memory, block.size <= LARGEST)
        };
        // Something large only had this for itself. Otherwise this is the one that stays.
        self.trim(vk, device, |block| {
            (block.kind, block.tenants) == kind && (block.memory == memory) != is_usual
        });
    }

    /// Gives back those pieces that are empty, and of which this is true.
    fn trim(&mut self, vk: &vk::OfDevice, device: vk::Device, which: impl Fn(&Block) -> bool) {
        self.blocks.retain(|block| {
            let goes = block.is_empty() && which(block);
            if goes {
                // SAFETY: no part of it is used.
                unsafe { (vk.vkFreeMemory)(device, block.memory, null()) };
            }
            !goes
        });
    }

    /// Gives back all pieces that are empty.
    pub fn rest(&mut self, vk: &vk::OfDevice, device: vk::Device) {
        self.trim(vk, device, |_| true);
    }

    /// Gives everything back.
    ///
    /// # Safety
    /// Nothing may use any of it any more.
    pub unsafe fn clear(&mut self, vk: &vk::OfDevice, device: vk::Device) {
        for block in self.blocks.drain(..) {
            // SAFETY: the caller promises that nothing uses it.
            unsafe { (vk.vkFreeMemory)(device, block.memory, null()) };
        }
    }
}

impl Block {
    fn is_empty(&self) -> bool {
        self.free.0 == [(0, self.size)]
    }

    /// Finds room for something, and where that is mapped, or null.
    fn part(&mut self, needs: &vk::MemoryRequirements) -> Option<(Part, *mut u8)> {
        let start = self.free.take(needs.size, needs.alignment)?;
        let part = Part {
            memory: self.memory,
            start,
            size: needs.size,
        };
        let mapped = match self.mapped {
            address if address.is_null() => address,
            // SAFETY: the whole piece is mapped, and the part is in it.
            address => unsafe { address.add(start as usize) },
        };
        Some((part, mapped))
    }
}

/// What nobody has of a piece of memory: from where to where, in order. Two of these never touch each other, and none is empty.
struct Free(Vec<(u64, u64)>);

impl Free {
    /// Takes so much from the first place where it fits.
    fn take(&mut self, size: u64, alignment: u64) -> Option<u64> {
        let (i, start) = self.0.iter().enumerate().find_map(|(i, free)| {
            let start = free.0.next_multiple_of(alignment.max(1));
            (start + size <= free.1).then_some((i, start))
        })?;
        let (first, end) = self.0[i];
        let rest = [(first, start), (start + size, end)];
        let rest = rest.into_iter().filter(|rest| rest.0 < rest.1);
        self.0.splice(i..=i, rest);
        Some(start)
    }

    /// Takes something back.
    fn give(&mut self, mut start: u64, mut end: u64) {
        let mut i = self.0.partition_point(|free| free.0 < start);
        if self.0.get(i).is_some_and(|after| after.0 == end) {
            end = self.0.remove(i).1;
        }
        if i > 0 && self.0[i - 1].1 == start {
            i -= 1;
            start = self.0.remove(i).0;
        }
        self.0.insert(i, (start, end));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cards of all sorts by what they say about their memory, most of which nobody has here.
    #[test]
    fn places_on_different_cards() {
        const LOCAL: u32 = vk::MEMORY_PROPERTY_DEVICE_LOCAL_BIT;
        const REACHED: u32 =
            vk::MEMORY_PROPERTY_HOST_VISIBLE_BIT | vk::MEMORY_PROPERTY_HOST_COHERENT_BIT;
        const CACHED: u32 = REACHED | vk::MEMORY_PROPERTY_HOST_CACHED_BIT;
        // Each kind with its heap, and which one is right for `Card`, `Both`, `ToCard` and `FromCard`.
        let cards: [(&[_], [u32; 4]); 4] = [
            // The processor reaches all memory of the card.
            (
                &[
                    (0, 1),
                    (LOCAL, 0),
                    (REACHED, 1),
                    (CACHED, 1),
                    (LOCAL | REACHED, 0),
                ],
                [4, 4, 2, 3],
            ),
            // It reaches a small part, which is a heap of its own.
            (
                &[
                    (0, 1),
                    (LOCAL, 0),
                    (REACHED, 1),
                    (CACHED, 1),
                    (LOCAL | REACHED, 2),
                ],
                [1, 4, 2, 3],
            ),
            // It reaches nothing, and there is no memory with a cache.
            (&[(LOCAL, 0), (REACHED, 1)], [0, 1, 1, 1]),
            // Both have the same memory.
            (&[(LOCAL | REACHED, 0), (LOCAL | CACHED, 0)], [0, 0, 0, 1]),
        ];
        for (kinds, right) in cards {
            let mut all = vk::PhysicalDeviceMemoryProperties {
                memory_type_count: kinds.len() as u32,
                ..Default::default()
            };
            for (kind, &(property_flags, heap_index)) in all.memory_types.iter_mut().zip(kinds) {
                *kind = vk::MemoryType {
                    property_flags,
                    heap_index,
                };
            }
            let memory = Memory::new(all, 1 << 30);
            let places = [Place::Card, Place::Both, Place::ToCard, Place::FromCard];
            let taken = places.map(|place| memory.kind((place, Tenants::Buffers), u32::MAX));
            assert_eq!(taken, right.map(Some), "{kinds:?}");
            // Images take the first kind that belongs to the card.
            let image = memory.kind((Place::Card, Tenants::Images), u32::MAX);
            let first = kinds.iter().position(|kind| kind.0 & LOCAL != 0);
            assert_eq!(image, first.map(|i| i as u32), "{kinds:?}");
            // Not everything can be everywhere.
            let card = (Place::Card, Tenants::Buffers);
            assert_eq!(memory.kind(card, 0), None);
            let others = !(1 << right[0]);
            assert_ne!(memory.kind(card, others), Some(right[0]));
        }
    }

    /// Takes and gives parts at random, and compares with a list that says for every byte who has it.
    #[test]
    fn parts_never_overlap_and_grow_together_again() {
        const SIZE: usize = 500;
        for seed in 1..=50u32 {
            let mut state = seed;
            let mut random = |below: u32| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 8) % below
            };
            let mut free = Free(vec![(0, SIZE as u64)]);
            let mut owners = [0; SIZE];
            let mut parts = Vec::new();
            for step in 1..300 {
                if random(5) < 3 {
                    let (size, alignment) = (random(60) as usize + 1, 1 << random(6));
                    let fits = |at: &usize| {
                        at + size <= SIZE && owners[*at..at + size].iter().all(|&o| o == 0)
                    };
                    let first = (0..SIZE).step_by(alignment).find(fits);
                    let start = free.take(size as u64, alignment as u64).map(|s| s as usize);
                    assert_eq!(start, first, "seed {seed}, step {step}");
                    if let Some(start) = start {
                        owners[start..start + size].fill(step);
                        parts.push(start..start + size);
                    }
                } else if !parts.is_empty() {
                    let part = parts.swap_remove(random(parts.len() as u32) as usize);
                    owners[part.clone()].fill(0);
                    free.give(part.start as u64, part.end as u64);
                }
                let mut before = None;
                for &(start, end) in &free.0 {
                    assert!(start < end && before.is_none_or(|before| before < start));
                    before = Some(end);
                }
            }
            for part in parts {
                free.give(part.start as u64, part.end as u64);
            }
            assert_eq!(free.0, [(0, SIZE as u64)], "seed {seed}");
        }
    }
}
