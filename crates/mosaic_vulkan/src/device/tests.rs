//! Everything with every card that there is, also with those that the processor imitates.

use std::ptr::null;
use std::time::{Duration, Instant};

use crate::{Buffer, Card, Device, Error, Place, vk};

/// A device of each card. Without Vulkan there is nothing to test.
fn devices() -> Vec<Device> {
    let cards = Card::all().unwrap_or_else(|why| {
        eprintln!("not tested, because of this: {why}");
        Vec::new()
    });
    let open = |card: &Card| {
        eprintln!("with {}", card.name);
        let queue = card.queue(vk::QUEUE_COMPUTE_BIT).expect("it computes");
        Device::open(card, queue).expect("a card that is listed can be opened")
    };
    cards.iter().map(open).collect()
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

/// Cards that hang can't be asked for, so a fence stands for one: it belongs to nothing that was started.
#[test]
fn a_card_that_does_not_answer_is_lost() {
    for asks in [false, true] {
        for mut device in devices() {
            let buffer = device.buffer(100, Place::Card).unwrap();
            device.commands().unwrap();
            let batch = device.open.take();
            device.running.extend(batch);
            device.submitted += 1;
            device.free(buffer);
            assert!(!device.is_done(1).unwrap(), "it still has time");
            if asks {
                let long_ago = Instant::now().checked_sub(Duration::from_secs(11));
                let Some(long_ago) = long_ago else { continue };
                device.asked = Some(long_ago);
                assert!(matches!(device.is_done(1), Err(Error::Lost(_))));
            } else {
                assert!(matches!(
                    device.look(Duration::from_millis(20)),
                    Err(Error::Lost(_))
                ));
            }
            // From now on everything says so at once, and nothing is touched any more.
            assert!(matches!(device.wait(1), Err(Error::Lost(_))));
            assert!(matches!(device.commands(), Err(Error::Lost(_))));
            assert!(matches!(device.submit(), Err(Error::Lost(_))));
            assert!(matches!(device.buffer(1, Place::Card), Err(Error::Lost(_))));
            assert!(!device.finish());
        }
    }
}
