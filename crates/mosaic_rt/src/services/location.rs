//! `location` in `std/core/location.mos`: the calls that wait for the place of the device. The front asks the system where that is.
//!
//! Nothing here prints a place, because it is about a person.

use std::cell::RefCell;

#[cfg(any(feature = "desktop", target_family = "wasm"))]
use mosaic_abi::NoLocation;
use mosaic_abi::Place;
use mosaic_scene::Locator;

use crate::abi::{Located, Op, TextRef};
use crate::core::borrow;
use crate::ops::{Answer, Arrival, Give, Ticket, answer_later, arrive, done};
use crate::runtime::{Main, with};

static LOCATOR: Main<RefCell<Option<Locator<Ticket>>>> = Main::new(RefCell::new(None));

fn locator<R>(f: impl FnOnce(&mut Locator<Ticket>) -> R) -> R {
    f(LOCATOR.borrow_mut().get_or_insert_default())
}

/// What `location.allowed` gives: 0 is a yes, and the others are the numbers of `problem_of` in the library.
fn allowed(what: i32) -> Answer {
    Answer::Other(Give(Box::new(move |op| done(op, what))))
}

const UNSUPPORTED: i32 = 2;

#[cfg(any(feature = "desktop", target_family = "wasm"))]
fn number(why: NoLocation) -> i32 {
    match why {
        NoLocation::Refused => 1,
        NoLocation::Unsupported => UNSUPPORTED,
        NoLocation::Unavailable => 3,
    }
}

fn at(place: Place) -> Answer {
    give(Located {
        what: 0,
        latitude: place.latitude,
        longitude: place.longitude,
        accuracy: place.accuracy,
        at: place.at,
    })
}

fn give(found: Located) -> Answer {
    Answer::Other(Give(Box::new(move |op| done(op, found))))
}

/// `location.allowed`
///
/// # Safety
/// `reason` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_location_allowed(op: *mut Op, is_exact: bool, reason: TextRef) {
    #[cfg(feature = "test")]
    if crate::testing::is_running() {
        crate::testing::outside(
            "nobody knows where a test is. Give `location` a service that says it, for example with `with { location: TestLocation() }`"
                .to_owned(),
        );
    }
    if !crate::front::knows_place() {
        return answer_later(op, allowed(UNSUPPORTED));
    }
    #[cfg(feature = "desktop")]
    crate::front::desktop::may_locate();
    #[cfg(target_family = "wasm")]
    crate::front::web::may_locate();
    // SAFETY: the caller promises it.
    let reason = unsafe { borrow(reason) }.to_owned();
    let ticket = with(|rt| rt.ops.add(op));
    locator(|all| all.ask(ticket, is_exact, reason));
}

/// `location.measured`. The library only calls it after a yes.
#[unsafe(no_mangle)]
pub extern "C" fn mos_location_measured(op: *mut Op, is_exact: bool, since: f64) {
    let ticket = with(|rt| rt.ops.add_listening(op));
    if let Some(place) = locator(|all| all.wait(ticket, is_exact, since)) {
        arrive(Arrival::Answer(ticket, at(place)));
    }
}

/// Has the front ask and measure what the program wants now. The device doesn't measure for a program that nobody can see.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn follow(ask: impl FnOnce(bool, &str), locate: impl FnOnce(Option<bool>)) {
    if LOCATOR.borrow().is_none() {
        return;
    }
    let can_be_seen = with(|rt| {
        let mut all = rt.windows.iter();
        all.any(|window| window.is_open() && window.around.visible)
    });
    locator(|all| {
        all.forget(|ticket| !with(|rt| rt.ops.waits(*ticket)));
        if let Some((exact, reason)) = all.question() {
            ask(exact, reason);
        }
        if let Some(exact) = all.change(can_be_seen) {
            locate(exact);
        }
    });
}

/// The person has answered.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn answered(answer: Result<(), NoLocation>) {
    let what = answer.map_or_else(number, |()| 0);
    for ticket in locator(Locator::answered) {
        crate::ops::finish(ticket, allowed(what));
    }
}

/// The device has found a place, or stops because it can't.
#[cfg(any(feature = "desktop", target_family = "wasm"))]
pub(crate) fn found(found: Result<Place, NoLocation>) {
    for ticket in locator(|all| all.found(found)) {
        let answer = found.map_or_else(
            |why| {
                give(Located {
                    what: number(why),
                    latitude: 0.0,
                    longitude: 0.0,
                    accuracy: 0.0,
                    at: 0.0,
                })
            },
            at,
        );
        crate::ops::finish(ticket, answer);
    }
}
