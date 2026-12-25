//! The mouse.

use mosaic_scene::{Button, Modifiers, PointerAction};

use super::Sequence;

/// What a mouse did. Positions start at 0, and are cells or pixels, whatever the terminal was told to send. They can be
/// outside of the window while a button is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    /// It moved, or a button went down or up.
    Pointer {
        /// What it did.
        action: PointerAction,
        /// The button that went down or up. The first one for a movement.
        button: Button,
        /// A button is held.
        held: bool,
        /// From the left.
        x: i32,
        /// From the top.
        y: i32,
        /// Keys held.
        modifiers: Modifiers,
    },
    /// The wheel turned by one step: to the right and down.
    Wheel {
        /// -1, 0 or 1.
        right: i32,
        /// -1, 0 or 1.
        down: i32,
        /// From the left.
        x: i32,
        /// From the top.
        y: i32,
        /// Keys held.
        modifiers: Modifiers,
    },
}

fn event(code: u32, is_up: bool, x: i32, y: i32) -> Option<Mouse> {
    let modifiers = Modifiers {
        shift: code & 4 != 0,
        alt: code & 8 != 0,
        control: code & 16 != 0,
        meta: false,
    };
    let button = code & 3;
    if code & 0xffff_ff80 != 0 {
        // Buttons at the side.
        return None;
    }
    if code & 64 != 0 {
        let (right, down) = [(0, -1), (0, 1), (-1, 0), (1, 0)][button as usize];
        return Some(Mouse::Wheel {
            right,
            down,
            x,
            y,
            modifiers,
        });
    }
    let action = match (code & 32 != 0, is_up) {
        (true, _) => PointerAction::Move,
        (_, true) => PointerAction::Up,
        _ => PointerAction::Down,
    };
    Some(Mouse::Pointer {
        action,
        button: match button {
            1 => Button::Middle,
            2 => Button::Secondary,
            _ => Button::Primary,
        },
        held: button != 3 && action != PointerAction::Up,
        x,
        y,
        modifiers,
    })
}

/// `ESC [ < button ; x ; y M`, or `m` for a button that went up.
pub(super) fn modern(found: &Sequence<'_>) -> Option<Mouse> {
    if found.count() != 3 {
        return None;
    }
    let (x, y) = (found.signed(1)? - 1, found.signed(2)? - 1);
    event(found.number(0), found.last == b'm', x, y)
}

/// `ESC [ M` and three bytes, where nobody knows which button went up.
pub(super) fn old(raw: &[u8]) -> Option<Mouse> {
    let code = u32::from(raw[0].checked_sub(32)?);
    let at = |b: u8| i32::from(b.saturating_sub(33));
    let is_up = code & 3 == 3 && code & (32 | 64) == 0;
    event(code, is_up, at(raw[1]), at(raw[2]))
}
