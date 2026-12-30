//! Gamepads, for native programs and for the interpreter, as the service `pad_port` in `std/core/gamepad.mos` asks for them. What a program sees, such
//! as the dead zone of sticks and the keys that a gamepad stands for, is written in Mosaic.
//!
//! Nothing runs before the first call of [`Pads::next`], and what looks at the gamepads ends soon after nobody waits any more.

#[allow(dead_code, reason = "not every system needs all of it")]
mod kinds;
#[allow(dead_code, reason = "not every system needs all of it")]
mod shared;
mod tables;
#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
#[path = "system/linux.rs"]
mod system;
#[cfg(windows)]
#[path = "system/windows.rs"]
mod system;
#[cfg(any(target_os = "macos", target_os = "ios"))]
#[path = "system/apple.rs"]
mod system;
#[cfg(target_os = "android")]
#[path = "system/android.rs"]
mod system;
#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
)))]
#[path = "system/none.rs"]
mod system;

use std::sync::Arc;

use shared::Desk;

/// What has happened to a gamepad. Gamepads and buttons are numbers.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum News {
    /// It is there now.
    Came {
        /// Its number, from 1 on.
        pad: i32,
        /// Whose signs are on it.
        kind: Kind,
        /// What the system calls it.
        name: String,
        /// Whether [`Pads::rumble`] does something.
        can_rumble: bool,
    },
    /// It isn't there any more.
    Gone(i32),
    /// A button of a gamepad went down: see [`Axes::held`]. 17 to 20 are the left stick, when it points up, down, left or right.
    Down(i32, i32),
    /// It went up.
    Up(i32, i32),
    /// There are no gamepads here, and there never will be.
    Unsupported,
    /// One is there that the program may not read.
    Refused,
}

/// Whose signs are on a gamepad: the cases of the library's `PadKind`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Kind {
    Xbox,
    PlayStation,
    Nintendo,
    Other,
}

/// How a gamepad is held.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Axes {
    /// Left x and y, right x and y, from -1 to 1. Down is positive.
    pub sticks: [f64; 4],
    /// Left and right, from 0 to 1.
    pub triggers: [f64; 2],
    /// One bit for each button, in the order of the library's `PadButton`: the lowest of the four on the right, the right one, the left one, the
    /// upper one, both shoulders, both triggers, view, menu, both sticks, the cross up, down, left and right, and home.
    pub held: u32,
}

/// Gets every answer, with the key of the question, on any thread.
pub type Tell = Arc<dyn Fn(u64, News) + Send + Sync>;

/// The gamepads of a program.
pub struct Pads {
    desk: Arc<Desk>,
}

impl std::fmt::Debug for Pads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pads").finish_non_exhaustive()
    }
}

impl Pads {
    /// Nothing looks at them yet. `tell` gets all answers.
    pub fn new(tell: Tell) -> Self {
        Self {
            desk: Arc::new(Desk::new(tell)),
        }
    }

    /// Asks for what happens next. The answer has this key. A question takes the place of the one before it, and nobody waits for an answer any more
    /// once `is_over` says so.
    pub fn next(&self, key: u64, is_over: impl Fn() -> bool + Send + 'static) {
        if self.desk.ask(key, Box::new(is_over)) {
            system::begin(&self.desk);
        }
    }

    /// Nobody waits for the answer with this key any more.
    pub fn give_up(&self, key: u64) {
        self.desk.give_up(key);
    }

    /// How a gamepad is held now.
    pub fn axes(&self, pad: i32) -> Axes {
        self.desk.axes(pad)
    }

    /// Shakes a gamepad for some time in ms, with its heavy and its light motor, each from 0 to 1. A new one takes the place of the last.
    pub fn rumble(&self, pad: i32, strong: f64, weak: f64, time: f64) {
        self.desk.shake(pad, strong, weak, time);
    }
}
