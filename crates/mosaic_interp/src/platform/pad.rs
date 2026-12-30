//! Gamepads, as `std/core/gamepad.mos` asks for them.

/// What has happened to a gamepad: the library's `PadNews`. Gamepads and buttons are numbers, as there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PadNews {
    /// It is there now.
    Came {
        /// Its number, from 1 on.
        pad: i32,
        /// The case of `PadKind`.
        kind: i32,
        /// What people call it.
        name: String,
        /// Whether [`Platform::rumble`](super::Platform::rumble) does something.
        can_rumble: bool,
    },
    /// It isn't there any more.
    Gone(i32),
    /// A button of a gamepad went down.
    Down(i32, i32),
    /// It went up.
    Up(i32, i32),
    /// There are no gamepads here, and there never will be.
    Unsupported,
    /// One is there that the program may not read.
    Refused,
}

/// How a gamepad is held: the library's `PadAxes`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PadAxes {
    /// Left x and y, right x and y, from -1 to 1. Down is positive.
    pub sticks: [f64; 4],
    /// Left and right, from 0 to 1.
    pub triggers: [f64; 2],
    /// One bit for each button.
    pub held: i32,
}
