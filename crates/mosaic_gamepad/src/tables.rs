//! Gamepads that Windows doesn't know as such: it gives their buttons and axes in the order of the maker. The numbers are those of SDL's database of
//! game controllers.
#![cfg_attr(not(windows), allow(dead_code))]

use crate::kinds::{NINTENDO, SONY};
use crate::shared::with_triggers;
use crate::{Axes, Kind};

/// Where things are in what Windows gives.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Table {
    pub kind: Kind,
    /// The place of each button.
    buttons: &'static [u32],
    /// Left x and y, right x and y.
    sticks: [usize; 4],
    /// Some have only buttons there.
    triggers: Option<[usize; 2]>,
}

/// `DualShock` 4 and `DualSense`.
static PLAYSTATION: Table = Table {
    kind: Kind::PlayStation,
    buttons: &[2, 0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 16],
    sticks: [0, 1, 2, 5],
    triggers: Some([3, 4]),
};
static SWITCH_PRO: Table = Table {
    kind: Kind::Nintendo,
    buttons: &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 16],
    sticks: [0, 1, 2, 3],
    triggers: None,
};

/// The table for a gamepad, by the numbers of its maker and of itself.
pub(crate) fn table_of(maker: u16, product: u16) -> Option<&'static Table> {
    match (maker, product) {
        (SONY, 0x05c4 | 0x09cc | 0x0ba0 | 0x0ce6 | 0x0df2) => Some(&PLAYSTATION),
        (NINTENDO, 0x2009) => Some(&SWITCH_PRO),
        _ => None,
    }
}

/// The cross, which is one switch with nine positions: none, and from up on around with the clock.
fn cross(position: i32) -> u32 {
    const UP: u32 = 1 << 12;
    const DOWN: u32 = 1 << 13;
    const LEFT: u32 = 1 << 14;
    const RIGHT: u32 = 1 << 15;
    match position {
        1 => UP,
        2 => UP | RIGHT,
        3 => RIGHT,
        4 => DOWN | RIGHT,
        5 => DOWN,
        6 => DOWN | LEFT,
        7 => LEFT,
        8 => UP | LEFT,
        _ => 0,
    }
}

impl Table {
    /// `axes` go from 0 to 1.
    pub fn read(&self, buttons: &[bool], switches: &[i32], axes: &[f64]) -> Axes {
        let mut held = switches.first().map_or(0, |at| cross(*at));
        for (place, is_down) in self.buttons.iter().zip(buttons) {
            held |= u32::from(*is_down) << place;
        }
        let at = |at: usize, missing| axes.get(at).copied().unwrap_or(missing);
        let triggers = match self.triggers {
            Some(places) => places.map(|place| at(place, 0.0)),
            None => [6, 7].map(|place| f64::from(held >> place & 1)),
        };
        Axes {
            sticks: self.sticks.map(|place| at(place, 0.5) * 2.0 - 1.0),
            triggers,
            held: with_triggers(held, triggers),
        }
    }
}

/// `held` from the bits of `GamepadButtons`.
pub(crate) fn held_of(bits: u32) -> u32 {
    // Menu, view, the four on the right, the cross, the shoulders and the sticks. Behind them are paddles, which others don't have.
    const PLACES: [u32; 14] = [9, 8, 0, 1, 2, 3, 12, 13, 14, 15, 4, 5, 10, 11];
    let places = PLACES.iter().enumerate();
    places.fold(0, |held, (bit, place)| held | (bits >> bit & 1) << place)
}

/// The place of a button by Android's number for its key. Android calls the lowest one A on all gamepads, whatever is written on it.
#[cfg(any(target_os = "android", test))]
pub(crate) fn place_of_key(code: i32) -> Option<u32> {
    Some(match code {
        96 => 0,
        97 => 1,
        99 => 2,
        100 => 3,
        102..=107 => [4, 5, 6, 7, 10, 11][code as usize - 102],
        108 => 9,
        109 => 8,
        110 => 16,
        // The cross, where it isn't an axis.
        19..=22 => code as u32 - 19 + 12,
        _ => return None,
    })
}

/// How Android says that a gamepad is held.
#[cfg(any(target_os = "android", test))]
#[derive(Clone, Default, Debug)]
pub(crate) struct Hand {
    /// By place.
    buttons: u32,
    /// Whether the triggers have axes, and not only buttons.
    has_triggers: bool,
    pub sticks: [f64; 4],
    pub pulled: [f64; 2],
    /// To the right and down.
    pub cross: [f32; 2],
}

#[cfg(any(target_os = "android", test))]
impl Hand {
    pub fn new(has_triggers: bool) -> Self {
        Self {
            has_triggers,
            ..Self::default()
        }
    }

    pub fn press(&mut self, place: u32, is_down: bool) {
        self.buttons &= !(1 << place);
        self.buttons |= u32::from(is_down) << place;
    }

    pub fn axes(&self) -> Axes {
        let triggers = if self.has_triggers {
            self.pulled
        } else {
            [6, 7].map(|place| f64::from(self.buttons >> place & 1))
        };
        let [across, along] = self.cross;
        let mut held = self.buttons;
        for (place, is_down) in [
            (12, along < -0.5),
            (13, along > 0.5),
            (14, across < -0.5),
            (15, across > 0.5),
        ] {
            held |= u32::from(is_down) << place;
        }
        Axes {
            sticks: self.sticks,
            triggers,
            held: with_triggers(held, triggers),
        }
    }
}
