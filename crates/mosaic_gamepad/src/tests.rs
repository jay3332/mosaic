//! No machine of the tests has a gamepad, so these play one.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use crate::kinds::kind_of;
use crate::shared::{Desk, Pad, points_to, with_triggers};
use crate::tables::{Hand, held_of, place_of_key, table_of};
use crate::{Axes, Kind, News};

fn desk() -> (Desk, Receiver<(u64, News)>) {
    let (say, heard) = channel();
    let say = Mutex::new(say);
    let tell = move |key, news| say.lock().unwrap().send((key, news)).unwrap();
    (Desk::new(Arc::new(tell)), heard)
}

fn pad(name: &str, held: u32) -> Pad {
    Pad {
        name: name.into(),
        kind: Kind::Xbox,
        can_rumble: name == "strong",
        axes: Axes {
            held,
            ..Axes::default()
        },
    }
}

fn came(pad: i32, name: &str) -> News {
    News::Came {
        pad,
        kind: Kind::Xbox,
        name: name.into(),
        can_rumble: name == "strong",
    }
}

/// Everything that is there to hear.
fn all(desk: &Desk, heard: &Receiver<(u64, News)>) -> Vec<News> {
    let mut news = Vec::new();
    loop {
        desk.ask(7, Box::new(|| false));
        match heard.try_recv() {
            Ok((key, one)) => {
                assert_eq!(key, 7);
                news.push(one);
            }
            Err(_) => return news,
        }
    }
}

#[test]
fn gamepads_keep_their_numbers() {
    let (desk, heard) = desk();
    assert_eq!(all(&desk, &heard), []);
    desk.found(BTreeMap::from([(50, pad("a", 0)), (60, pad("b", 1))]));
    assert_eq!(
        all(&desk, &heard),
        [came(1, "a"), came(2, "b"), News::Down(2, 0)]
    );
    desk.found(BTreeMap::from([(60, pad("b", 1))]));
    desk.found(BTreeMap::from([(40, pad("c", 0)), (60, pad("b", 0))]));
    assert_eq!(
        all(&desk, &heard),
        [News::Gone(1), came(1, "c"), News::Up(2, 0)]
    );
    assert_eq!(desk.axes(3), Axes::default());
}

#[test]
fn one_answer_for_each_question() {
    let (desk, heard) = desk();
    // The first question begins to look, and the others don't.
    assert!(desk.ask(1, Box::new(|| false)));
    assert!(!desk.ask(2, Box::new(|| false)));
    desk.found(BTreeMap::from([(5, pad("a", 0b11))]));
    assert_eq!(heard.try_recv().unwrap(), (2, came(1, "a")));
    assert!(heard.try_recv().is_err());
    // A short press is heard, also if it is over before the next question.
    desk.moved(5, pad("a", 0b111).axes);
    desk.moved(5, pad("a", 0b011).axes);
    let news = [
        News::Down(1, 0),
        News::Down(1, 1),
        News::Down(1, 2),
        News::Up(1, 2),
    ];
    assert_eq!(all(&desk, &heard), news);
}

#[test]
fn nobody_looks_for_nobody() {
    let (desk, heard) = desk();
    assert!(!desk.goes_on());
    assert!(desk.ask(1, Box::new(|| false)));
    assert!(desk.goes_on());
    desk.give_up(1);
    // The program may ask again in a moment.
    assert!(desk.goes_on());
    std::thread::sleep(std::time::Duration::from_millis(600));
    // What happens now isn't told later, only what is different then.
    desk.found(BTreeMap::from([(5, pad("a", 0))]));
    desk.moved(5, pad("a", 1).axes);
    desk.moved(5, pad("a", 2).axes);
    assert!(!desk.goes_on());
    assert!(desk.ask(2, Box::new(|| false)));
    assert_eq!(heard.try_recv().unwrap(), (2, came(1, "a")));
    assert_eq!(all(&desk, &heard), [News::Down(1, 1)]);
}

#[test]
fn a_question_that_is_over_gets_no_answer() {
    let (desk, heard) = desk();
    desk.ask(1, Box::new(|| true));
    desk.found(BTreeMap::from([(5, pad("a", 0))]));
    assert!(heard.try_recv().is_err());
    assert_eq!(all(&desk, &heard), [came(1, "a")]);
}

#[test]
fn only_those_with_motors_shake() {
    let (desk, heard) = desk();
    desk.found(BTreeMap::from([(5, pad("strong", 0)), (6, pad("weak", 0))]));
    all(&desk, &heard);
    desk.shake(1, 1.0, 0.5, 200.0);
    desk.shake(2, 1.0, 0.5, 200.0);
    desk.shake(3, 1.0, 0.5, 200.0);
    let shakes = desk.shakes();
    assert_eq!(shakes.len(), 1);
    assert_eq!((shakes[0].device, shakes[0].weak), (5, 0.5));
}

#[test]
fn a_stick_points_to_one_side() {
    assert_eq!(points_to(0.45, 0.0, 0), 0);
    assert_eq!(points_to(0.45, 0.0, 20), 20);
    assert_eq!(points_to(0.6, 0.5, 0), 20);
    assert_eq!(points_to(-0.6, 0.5, 20), 19);
    assert_eq!(points_to(0.1, -0.9, 0), 17);
    assert_eq!(points_to(0.1, 0.9, 0), 18);
    let (desk, heard) = desk();
    let mut one = pad("a", 0);
    desk.found(BTreeMap::from([(5, one.clone())]));
    all(&desk, &heard);
    one.axes.sticks = [1.0, 0.0, 0.0, 0.0];
    desk.moved(5, one.axes);
    one.axes.sticks = [0.0, 1.0, 0.0, 0.0];
    desk.moved(5, one.axes);
    let news = [News::Down(1, 20), News::Up(1, 20), News::Down(1, 18)];
    assert_eq!(all(&desk, &heard), news);
}

#[test]
fn triggers_count_from_the_half_on() {
    assert_eq!(with_triggers(0b1100_0001, [0.4, 0.5]), 0b1000_0001);
    assert_eq!(with_triggers(0, [1.0, 0.0]), 0b0100_0000);
}

#[test]
fn makers() {
    assert_eq!(kind_of(0x045e, "Controller"), Kind::Xbox);
    assert_eq!(kind_of(0x054c, "Wireless Controller"), Kind::PlayStation);
    assert_eq!(kind_of(0x057e, "Pro Controller"), Kind::Nintendo);
    assert_eq!(
        kind_of(0x0f0d, "HORI Pad for Nintendo Switch"),
        Kind::Nintendo
    );
    assert_eq!(
        kind_of(0, "DualSense Wireless Controller"),
        Kind::PlayStation
    );
    assert_eq!(kind_of(0x046d, "Logitech Gamepad F310"), Kind::Other);
}

#[test]
fn tables_of_windows() {
    let sony = table_of(0x054c, 0x0ce6).unwrap();
    let mut buttons = [false; 14];
    // Cross, L1 and the one with the sign.
    (buttons[1], buttons[4], buttons[12]) = (true, true, true);
    let axes = [0.5, 0.0, 1.0, 0.25, 1.0, 0.5];
    let found = sony.read(&buttons, &[2], &axes);
    assert_eq!(found.sticks, [0.0, -1.0, 1.0, 0.0]);
    assert_eq!(found.triggers, [0.25, 1.0]);
    let held = 1 | 1 << 4 | 1 << 7 | 1 << 12 | 1 << 15 | 1 << 16;
    assert_eq!(found.held, held);

    let nintendo = table_of(0x057e, 0x2009).unwrap();
    let mut buttons = [false; 14];
    (buttons[1], buttons[6]) = (true, true);
    let found = nintendo.read(&buttons, &[0], &[0.5; 4]);
    assert_eq!((found.triggers, found.held), ([1.0, 0.0], 1 << 1 | 1 << 6));
    // Less than expected is no reason to stop.
    assert_eq!(nintendo.read(&[], &[], &[]).sticks, [0.0; 4]);
    assert_eq!(table_of(0x046d, 0xc21d), None);

    assert_eq!(held_of(1), 1 << 9);
    assert_eq!(held_of(4 | 64), 1 | 1 << 12);
    assert_eq!(held_of(8192 | 16384), 1 << 11);
}

#[test]
fn keys_of_android() {
    let places = [96, 97, 99, 100, 104, 107, 108, 109, 110, 19, 22].map(place_of_key);
    let wanted = [0, 1, 2, 3, 6, 11, 9, 8, 16, 12, 15].map(Some);
    assert_eq!(places, wanted);
    // Back, and the C of old ones.
    assert_eq!([4, 98].map(place_of_key), [None, None]);

    let mut hand = Hand::new(true);
    // Some say that a trigger is pressed when it is only touched.
    hand.press(6, true);
    hand.press(0, true);
    hand.pulled = [0.1, 0.9];
    hand.cross = [-1.0, 1.0];
    let axes = hand.axes();
    assert_eq!(axes.triggers, [0.1, 0.9]);
    assert_eq!(axes.held, 1 | 1 << 7 | 1 << 13 | 1 << 14);
    let mut hand = Hand::new(false);
    hand.press(6, true);
    assert_eq!(
        (hand.axes().triggers, hand.axes().held),
        ([1.0, 0.0], 1 << 6)
    );
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::system::{Layout, Range, Raw, is_gamepad};

    /// One with these axes, all from -100 to 100.
    fn raw(axes: &[usize], is_by_letter: bool) -> Raw {
        let mut ranges = [None; 18];
        for at in axes {
            ranges[*at] = Some(Range {
                least: -100,
                most: 100,
            });
        }
        Raw {
            layout: Layout::of(|at| axes.contains(&at), is_by_letter),
            buttons: 0,
            values: [0; 18],
            ranges,
        }
    }

    #[test]
    fn events_of_the_kernel() {
        let mut pad = raw(&[0, 1, 2, 3, 4, 5, 16, 17], false);
        assert!(!pad.hear(1, 0x130, 1));
        assert!(!pad.hear(1, 0x133, 1));
        // The left stick up, the right one to the right, the left trigger pulled, the right one not, and the cross to the left.
        for (axis, value) in [(1, -100), (3, 100), (2, 100), (5, -100), (16, -1), (40, 9)] {
            assert!(!pad.hear(3, axis, value));
        }
        let axes = pad.axes();
        assert_eq!(axes.sticks, [0.0, -1.0, 1.0, 0.0]);
        assert_eq!(axes.triggers, [1.0, 0.0]);
        assert_eq!(axes.held, 1 | 1 << 3 | 1 << 6 | 1 << 14);
        pad.hear(1, 0x130, 0);
        assert_eq!(pad.axes().held & 1, 0);
        // It has thrown some away.
        assert!(pad.hear(0, 3, 0));
    }

    #[test]
    fn other_layouts() {
        // Without an axis for them, the triggers are buttons.
        let mut pad = raw(&[0, 1, 3, 4], false);
        pad.hear(1, 0x139, 1);
        assert_eq!((pad.axes().triggers, pad.axes().held), ([0.0, 1.0], 1 << 7));
        // The right stick where others have triggers.
        let mut pad = raw(&[0, 1, 2, 5, 9, 10], true);
        for (axis, value) in [(2, 100), (5, -100), (9, 100), (10, -100)] {
            pad.hear(3, axis, value);
        }
        assert_eq!(pad.axes().sticks, [0.0, 0.0, 1.0, -1.0]);
        assert_eq!(pad.axes().triggers, [0.0, 1.0]);
        // X is on the left there, though the kernel's number for it means the upper one.
        pad.hear(1, 0x133, 1);
        assert_eq!(pad.axes().held, 1 << 2 | 1 << 7);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn what_the_kernel_says_about_keys() {
        assert!(is_gamepad("7cdb000000000000 0 0 0 0\n"));
        // A keyboard and a mouse.
        assert!(!is_gamepad(
            "402000000 3803078f800d001 feffffdfffefffff fffffffffffffffe\n"
        ));
        assert!(!is_gamepad("ff0000 0 0 0 0\n") && !is_gamepad(""));
    }
}
