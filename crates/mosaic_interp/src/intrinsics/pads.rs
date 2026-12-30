//! The gamepads of `std/core/gamepad.mos`.

use mosaic_scene::NamedKey;

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::Value;
use crate::platform::{Answer, PadNews, Request};

/// The keys that a gamepad stands for, by the numbers that the library has for them.
const KEYS: [NamedKey; 6] = [
    NamedKey::Up,
    NamedKey::Down,
    NamedKey::Left,
    NamedKey::Right,
    NamedKey::Enter,
    NamedKey::Escape,
];

pub(super) const TABLE: &Table = &[
    (
        "pad_port.axes",
        Now(|cx, a| {
            let axes = cx.platform().pad_axes(a[0].as_int() as i32);
            let [left_x, left_y, right_x, right_y] = axes.sticks.map(Value::Float);
            let [left, right] = axes.triggers.map(Value::Float);
            let held = Value::Int(axes.held.into());
            Ok(Value::structure([
                left_x, left_y, right_x, right_y, left, right, held,
            ]))
        }),
    ),
    (
        "pad_port.next",
        Later(|_, _| {
            Ok(Wait::Operation(Request::Pad, |_, answer| match answer {
                Answer::Pad(news) => Ok(told(news)),
                other => panic!("the platform gave {other:?} for a gamepad"),
            }))
        }),
    ),
    (
        "pad_port.rumble",
        Now(|cx, a| {
            let pad = a[0].as_int() as i32;
            let (strong, weak, time) = (a[1].as_float(), a[2].as_float(), a[3].as_float());
            cx.platform().rumble(pad, strong, weak, time);
            Ok(Value::Void)
        }),
    ),
    (
        "pad_port.type",
        Later(|_, a| Ok(Wait::Key(KEYS[a[0].as_int() as usize], a[1].as_bool()))),
    ),
];

/// `PadNews` is `what`, `pad`, `code`, `name` and `can_rumble`.
fn told(news: PadNews) -> Value {
    let (what, pad, code) = match news {
        PadNews::Came { pad, kind, .. } => (0, pad, kind),
        PadNews::Gone(pad) => (1, pad, 0),
        PadNews::Down(pad, button) => (2, pad, button),
        PadNews::Up(pad, button) => (3, pad, button),
        PadNews::Unsupported => (4, 0, 0),
        PadNews::Refused => (5, 0, 0),
    };
    let (name, can_rumble) = match news {
        PadNews::Came {
            name, can_rumble, ..
        } => (name, can_rumble),
        _ => (String::new(), false),
    };
    Value::structure([
        Value::case(what, []),
        Value::Int(pad.into()),
        Value::Int(code.into()),
        name.into(),
        can_rumble.into(),
    ])
}
