//! Gamepads of a program that runs in the interpreter, over the same crate as in native programs.

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use mosaic_gamepad::{News, Pads};
use mosaic_interp::platform::{OperationId, PadAxes, PadNews};

use super::{Arrival, Found, Wake};

/// Nothing looks at gamepads before the program asks.
pub(super) fn pads(to_here: Sender<Arrival>, wake: Wake) -> Pads {
    let to_here = Mutex::new(to_here);
    Pads::new(Arc::new(move |key, news| {
        let to_here = to_here.lock().unwrap_or_else(PoisonError::into_inner);
        let arrival = (Some(OperationId(key)), Found::Pad(news));
        if to_here.send(arrival).is_ok() {
            wake();
        }
    }))
}

pub(super) fn told(news: News) -> PadNews {
    match news {
        News::Came {
            pad,
            kind,
            name,
            can_rumble,
        } => PadNews::Came {
            pad,
            kind: kind as i32,
            name,
            can_rumble,
        },
        News::Gone(pad) => PadNews::Gone(pad),
        News::Down(pad, button) => PadNews::Down(pad, button),
        News::Up(pad, button) => PadNews::Up(pad, button),
        News::Unsupported => PadNews::Unsupported,
        News::Refused => PadNews::Refused,
    }
}

pub(super) fn axes(pads: &Pads, pad: i32) -> PadAxes {
    let mosaic_gamepad::Axes {
        sticks,
        triggers,
        held,
    } = pads.axes(pad);
    PadAxes {
        sticks,
        triggers,
        held: held as i32,
    }
}
