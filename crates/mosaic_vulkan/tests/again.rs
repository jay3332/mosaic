//! Vulkan goes away with the last card, and comes back. This is a program of its own, because the others have cards at the same time.

use mosaic_vulkan::{Card, Device, vk};

/// Opens every card for all that it can do, and lets go of all of them.
fn open_and_close() {
    for card in Card::all().unwrap_or_default() {
        for (work, version) in [
            (vk::QUEUE_COMPUTE_BIT, (1, 1)),
            (vk::QUEUE_GRAPHICS_BIT, (1, 3)),
        ] {
            if card.queue(work).is_some() && card.version >= version {
                let mut device = Device::open(&card, work).unwrap();
                let number = device.submit().unwrap();
                device.wait(number).unwrap();
            }
        }
    }
}

/// The memory of this program that is there and not only announced, in bytes. Zero where it isn't easy to know.
fn memory() -> usize {
    let text = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages = text.split(' ').nth(1).and_then(|pages| pages.parse().ok());
    pages.unwrap_or(0) * 4096
}

#[test]
fn nothing_is_left_of_what_was_closed() {
    // What the libraries of the system keep is there after a few times.
    (0..5).for_each(|_| open_and_close());
    let before = memory();
    (0..10).for_each(|_| open_and_close());
    let more = memory().saturating_sub(before);
    println!("{before} bytes, and then {more} more");
    assert!(more < 10 << 20, "{more} bytes more");
}
