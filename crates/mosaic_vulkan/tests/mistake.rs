//! Whether mistakes are found. This is a program of its own, because the messages belong to all devices of a program.

use mosaic_vulkan::{Card, Device, Place, check, vk};

#[test]
fn the_validation_layer_sees_mistakes() {
    let cards = Card::all().unwrap_or_default();
    let Some(card) = cards.first().filter(|_| check::is_on()) else {
        eprintln!("not tested: there is no card, or no validation layer");
        return;
    };
    let queue = card.queue(vk::QUEUE_COMPUTE_BIT).unwrap();
    let mut device = Device::open(card, queue).unwrap();
    let mut buffer = || device.buffer(100, Place::Card).unwrap();
    let (from, to) = (buffer(), buffer());
    let commands = device.commands().unwrap();
    assert_eq!(check::messages(), [""; 0]);
    let too_much = vk::BufferCopy {
        size: 200,
        ..Default::default()
    };
    let half = vk::BufferCopy {
        size: 50,
        ..Default::default()
    };
    // SAFETY: the first one is a mistake, but these commands never start.
    unsafe {
        (device.vk.vkCmdCopyBuffer)(commands, from.handle, to.handle, 1, &raw const too_much);
    }
    let messages = check::messages().join("\n");
    assert!(messages.contains("vkCmdCopyBuffer"), "{messages}");
    // SAFETY: as above. The second one of these doesn't wait for the first.
    unsafe {
        (device.vk.vkCmdCopyBuffer)(commands, from.handle, to.handle, 1, &raw const half);
        (device.vk.vkCmdCopyBuffer)(commands, from.handle, to.handle, 1, &raw const half);
    }
    let messages = check::messages().join("\n");
    assert!(messages.contains("WRITE_AFTER_WRITE"), "{messages}");
    device.free(from);
    device.free(to);
}
