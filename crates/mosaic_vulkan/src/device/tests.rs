//! Everything with every card that there is, also with those that the processor imitates.

use std::ptr::null;
use std::sync::Arc;
use std::time::Duration;

use crate::shared::{Open, Shared};
use crate::{Buffer, Card, Device, Error, Place, vk};

/// Every card, for painting and for kernels. Without Vulkan there is nothing to test.
fn cards() -> Vec<(Card, u32)> {
    let cards = Card::all().unwrap_or_else(|why| {
        eprintln!("not tested, because of this: {why}");
        Vec::new()
    });
    let both = |card: Card| {
        let work = [vk::QUEUE_GRAPHICS_BIT, vk::QUEUE_COMPUTE_BIT];
        let kinds = work.map(|work| card.queue(work));
        eprintln!("with {}, queues {kinds:?}", card.name);
        assert_ne!(kinds, [None; 2], "it paints or computes");
        let able = work
            .into_iter()
            .zip(kinds)
            .filter(|(_, kind)| kind.is_some());
        able.map(move |(work, _)| (card.clone(), work))
    };
    cards.into_iter().flat_map(both).collect()
}

/// A device for each of them.
fn devices() -> Vec<Device> {
    let open = |(card, work): (Card, u32)| Device::open(&card, work);
    let open = |it| open(it).expect("a card that is listed can be opened");
    cards().into_iter().map(open).collect()
}

/// Everything after it sees what everything before it has written, also the processor.
fn barrier(device: &mut Device) {
    let all = vk::PIPELINE_STAGE_TRANSFER_BIT;
    let barrier = vk::MemoryBarrier {
        src_access_mask: vk::ACCESS_TRANSFER_WRITE_BIT,
        dst_access_mask: vk::ACCESS_TRANSFER_READ_BIT
            | vk::ACCESS_TRANSFER_WRITE_BIT
            | vk::ACCESS_HOST_READ_BIT,
        ..Default::default()
    };
    let commands = device.commands().unwrap();
    // SAFETY: the commands are being collected.
    unsafe {
        (device.vk.vkCmdPipelineBarrier)(
            commands,
            all,
            all | vk::PIPELINE_STAGE_HOST_BIT,
            0,
            1,
            &raw const barrier,
            0,
            null(),
            0,
            null(),
        );
    }
}

fn copy(device: &mut Device, from: &Buffer, to: &Buffer) {
    let all = vk::BufferCopy {
        size: from.size as u64,
        ..Default::default()
    };
    let commands = device.commands().unwrap();
    // SAFETY: the commands are being collected, and both buffers are as long as this.
    unsafe { (device.vk.vkCmdCopyBuffer)(commands, from.handle, to.handle, 1, &raw const all) };
}

/// Random numbers, which are the same in every run.
struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as usize % limit
    }
}

#[test]
fn bytes_go_there_and_back() {
    for mut device in devices() {
        let mut random = Random(1);
        let mut started = Vec::new();
        for round in 0..200 {
            let size = 1 + random.below(if round % 20 == 0 { 9 << 20 } else { 5000 });
            let bytes: Vec<u8> = (0..size).map(|i| (i * 7 + round) as u8).collect();
            let mut there = device.buffer(size, Place::ToCard).unwrap();
            // SAFETY: the card doesn't know it yet.
            unsafe { there.bytes_mut() }.copy_from_slice(&bytes);
            let middle = device.buffer(size, Place::Card).unwrap();
            let back = device.buffer(size, Place::FromCard).unwrap();
            copy(&mut device, &there, &middle);
            barrier(&mut device);
            copy(&mut device, &middle, &back);
            barrier(&mut device);
            // They stay until the card is done with them, although they are given back here.
            device.free(there);
            device.free(middle);
            // Some of them start together.
            if random.below(3) > 0 {
                device.submit().unwrap();
            }
            started.push((
                device.submitted + u64::from(device.open.is_some()),
                back,
                bytes,
            ));
            if started.len() > random.below(20) {
                let (number, back, bytes) = started.remove(random.below(started.len()));
                if number > device.submitted {
                    device.submit().unwrap();
                }
                device.wait(number).unwrap();
                assert!(device.is_done(number).unwrap());
                // SAFETY: the card is done with it.
                assert!(unsafe { back.bytes() } == bytes, "round {round}");
                device.free(back);
            }
        }
        // The rest is never looked at, and part of it perhaps never started.
        for (_, back, _) in started {
            device.free(back);
        }
        assert!(device.finish());
    }
}

#[test]
fn memory_is_used_again() {
    for mut device in devices() {
        let mut most = 0;
        for round in 0..2000 {
            let buffer = device.buffer(100_000 + round, Place::Card).unwrap();
            let commands = device.commands().unwrap();
            // SAFETY: the commands are being collected, and the buffer is longer than this.
            unsafe { (device.vk.vkCmdFillBuffer)(commands, buffer.handle, 0, 100_000, 7) };
            device.free(buffer);
            let number = device.submit().unwrap();
            if round % 10 == 9 {
                device.wait(number).unwrap();
            }
            most = most.max(device.memory.blocks());
        }
        // Ten times 100 kB fit into the first.
        assert_eq!(most, 1);
        // Something large has its own, and goes at once.
        let large = device.buffer(100 << 20, Place::Card).unwrap();
        assert_eq!(device.memory.blocks(), 2);
        device.free(large);
        assert_eq!(device.memory.blocks(), 1);
    }
}

#[test]
fn what_is_too_large_is_refused() {
    for mut device in devices() {
        let refused = device.buffer(1 << 50, Place::Card);
        assert!(matches!(refused, Err(Error::Refused(_))));
        // And the device still works.
        let buffer = device.buffer(100, Place::Card).unwrap();
        device.free(buffer);
        let number = device.submit().unwrap();
        device.wait(number).unwrap();
    }
}

#[test]
fn devices_work_on_other_threads_and_at_the_same_time() {
    std::thread::scope(|scope| {
        for round in 0..2 {
            for mut device in devices() {
                scope.spawn(move || {
                    for _ in 0..50 {
                        let back = device.buffer(4000, Place::FromCard).unwrap();
                        let commands = device.commands().unwrap();
                        // SAFETY: the commands are being collected, and the buffer is as long as this.
                        unsafe {
                            (device.vk.vkCmdFillBuffer)(commands, back.handle, 0, 4000, round);
                        }
                        barrier(&mut device);
                        let number = device.submit().unwrap();
                        while !device.is_done(number).unwrap() {
                            std::thread::yield_now();
                        }
                        // SAFETY: the card is done with it.
                        assert_eq!(unsafe { back.bytes() }[..4], round.to_le_bytes());
                        device.free(back);
                    }
                });
            }
        }
    });
}

#[test]
fn a_card_is_shared_until_it_is_lost() {
    let open = Open::default();
    let mut others = Vec::new();
    for (card, work) in cards() {
        let new = || Device::new(Shared::open(&open, &card, work).unwrap());
        let mut all = [new(), new()];
        let first = Arc::downgrade(&all[0].shared);
        let is_first = |device: &Device| std::ptr::eq(&*device.shared, first.as_ptr());
        // The others, who do something else, have another one.
        assert_eq!(first.strong_count(), 2);
        // One of them loses it, and the other hears of that.
        let lost = Error::Lost("as a test".into());
        assert_eq!(all[0].note::<()>(Err(lost.clone())), Err(lost.clone()));
        for device in &mut all {
            assert_eq!(device.commands().err().as_ref(), Some(&lost));
        }
        // Whoever comes now gets a new one, although the old one is still used.
        let mut later = new();
        assert!(!is_first(&later));
        let number = later.submit().unwrap();
        later.wait(number).unwrap();
        // The last one closes it.
        let second = Arc::downgrade(&later.shared);
        drop(later);
        assert_eq!(second.strong_count(), 0);
        others.push(new());
    }
}

/// Cards that hang can't be asked for, so a fence stands for one: it belongs to nothing that was started.
#[test]
fn a_card_that_does_not_answer_is_lost() {
    for asks in [false, true] {
        for (card, work) in cards() {
            // The other tests go on with theirs.
            let mut device = Device::new(Arc::new(Shared::new(&card, card.queue(work)).unwrap()));
            let buffer = device.buffer(100, Place::Card).unwrap();
            device.commands().unwrap();
            let batch = device.open.take();
            device.running.extend(batch);
            device.submitted += 1;
            device.free(buffer);
            assert!(!device.is_done(1).unwrap(), "it still has time");
            device.patience = Duration::from_millis(20);
            let lost = if asks {
                loop {
                    if let Err(error) = device.is_done(1) {
                        break error;
                    }
                }
            } else {
                device.wait(1).unwrap_err()
            };
            assert!(matches!(lost, Error::Lost(_)), "{lost:?}");
            // From now on everything says so at once, and nothing is touched any more.
            assert!(matches!(device.wait(1), Err(Error::Lost(_))));
            assert!(matches!(device.commands(), Err(Error::Lost(_))));
            assert!(matches!(device.submit(), Err(Error::Lost(_))));
            assert!(matches!(device.buffer(1, Place::Card), Err(Error::Lost(_))));
            assert!(!device.finish());
        }
    }
}
