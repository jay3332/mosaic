//! Gamepads, as `pad_port` in `std/core/gamepad.mos` asks for them. [`mosaic_gamepad`] has them.

use mosaic_scene::NamedKey;

use crate::abi::{Op, PadNews, PadState};
use crate::core::give_new;
use crate::ops::{Answer, Arrival, Give, arrive, done};
use crate::runtime::with;

#[cfg(not(target_family = "wasm"))]
mod pads {
    use std::sync::{Arc, OnceLock};

    use mosaic_gamepad::{News, Pads};

    use super::Op;
    use crate::ops::add_with_drop;
    use crate::runtime::with;

    static PADS: OnceLock<Pads> = OnceLock::new();

    pub fn next(op: *mut Op) {
        let (ticket, dropped) = add_with_drop(op);
        with(|rt| rt.ops.only_listens(ticket));
        PADS.get_or_init(|| Pads::new(Arc::new(super::tell)))
            .next(ticket, move || dropped.is());
    }

    pub fn known() -> Option<&'static Pads> {
        PADS.get()
    }

    /// The numbers of `PadNews`, and the name of one that came.
    pub fn numbers(news: News) -> (u8, i32, i32, String, bool) {
        let (what, pad, code) = match news {
            News::Came {
                pad,
                kind,
                name,
                can_rumble,
            } => return (0, pad, kind as i32, name, can_rumble),
            News::Gone(pad) => (1, pad, 0),
            News::Down(pad, button) => (2, pad, button),
            News::Up(pad, button) => (3, pad, button),
            News::Unsupported => (4, 0, 0),
            News::Refused => (5, 0, 0),
        };
        (what, pad, code, String::new(), false)
    }
}

/// On any thread.
#[cfg(not(target_family = "wasm"))]
fn tell(ticket: crate::ops::Ticket, news: mosaic_gamepad::News) {
    let give = Give(Box::new(move |op| give(op, pads::numbers(news))));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

fn give(op: *mut Op, (what, pad, code, name, can_rumble): (u8, i32, i32, String, bool)) {
    done(
        op,
        PadNews {
            what,
            pad,
            code,
            name: give_new(&name),
            can_rumble,
        },
    );
}

/// Whether nobody plays, as in a test or while a script does: then there are no gamepads, and none ever comes.
#[cfg(not(target_family = "wasm"))]
fn is_alone() -> bool {
    #[cfg(feature = "test")]
    if crate::testing::is_running() {
        return true;
    }
    with(|rt| rt.fake.is_some())
}

/// `pad_port.next`
#[unsafe(no_mangle)]
pub extern "C" fn mos_pad_next(op: *mut Op) {
    #[cfg(not(target_family = "wasm"))]
    {
        if is_alone() {
            // The operation isn't even noted, and never ends.
            return;
        }
        // A terminal gives a program letters, and doesn't say whether it is in front.
        if !crate::front::has_cells() {
            return pads::next(op);
        }
    }
    const UNSUPPORTED: u8 = 4;
    let ticket = with(|rt| rt.ops.add(op));
    let nothing = (UNSUPPORTED, 0, 0, String::new(), false);
    let give = Give(Box::new(move |op| give(op, nothing)));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

/// `pad_port.axes`
///
/// # Safety
/// There is room for a `mos_pad_state`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_pad_axes(pad: i32, state: *mut PadState) {
    #[cfg(not(target_family = "wasm"))]
    let axes = pads::known().map(|pads| pads.axes(pad)).unwrap_or_default();
    #[cfg(not(target_family = "wasm"))]
    let now = PadState {
        sticks: axes.sticks,
        triggers: axes.triggers,
        held: axes.held as i32,
    };
    #[cfg(target_family = "wasm")]
    let now = {
        let _ = pad;
        PadState::default()
    };
    // SAFETY: the caller promises it.
    unsafe { state.write(now) };
}

/// `pad_port.rumble`
#[unsafe(no_mangle)]
pub extern "C" fn mos_pad_rumble(pad: i32, strong: f64, weak: f64, time: f64) {
    #[cfg(not(target_family = "wasm"))]
    if let Some(pads) = pads::known() {
        pads.rumble(pad, strong, weak, time);
    }
    #[cfg(target_family = "wasm")]
    let _ = (pad, strong, weak, time);
}

/// `pad_port.type`
#[unsafe(no_mangle)]
pub extern "C" fn mos_pad_type(op: *mut Op, key: i32, repeated: bool) {
    let ticket = with(|rt| rt.ops.add(op));
    // Something of the program runs now, so the key comes when it is over.
    let give = Give(Box::new(move |op| {
        // The key may end what waits for it.
        let ticket = with(|rt| rt.ops.add(op));
        let is_used = press(key, repeated);
        if let Some(op) = with(|rt| rt.ops.take(ticket)) {
            done(op, is_used);
        }
    }));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

/// Gives a key to the window that has the keyboard. True if something has used it.
fn press(key: i32, repeated: bool) -> bool {
    let named = match key {
        0 => NamedKey::Up,
        1 => NamedKey::Down,
        2 => NamedKey::Left,
        3 => NamedKey::Right,
        4 => NamedKey::Enter,
        _ => NamedKey::Escape,
    };
    let (window, time) = with(|rt| {
        let mut windows = rt.windows.iter();
        let window = windows.rposition(|window| window.is_open() && window.around.active);
        (window, rt.time)
    });
    window.is_some_and(|window| {
        crate::turns::act(window, |scene, program| {
            scene.press_for_pad(time, named, repeated, program)
        })
    })
}
