//! The place of the device for `std/core/location.mos`.

use mosaic_abi::{NoLocation, Place};

use super::Intrinsic::Later;
use super::{Table, Wait};
use crate::platform::{Answer, Located, LocationCall, Request};
use crate::{Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    (
        "location.allowed",
        Later(|_, a| {
            let call = LocationCall::Allowed {
                exact: a[0].as_bool(),
                reason: a[1].as_str().clone(),
            };
            Ok(Wait::Operation(Request::Location(call), allowed))
        }),
    ),
    (
        "location.measured",
        Later(|_, a| {
            let call = LocationCall::Measured {
                exact: a[0].as_bool(),
                since: a[1].as_float(),
            };
            Ok(Wait::Operation(Request::Location(call), measured))
        }),
    ),
];

fn told(answer: Answer) -> Located {
    match answer {
        Answer::Location(located) => located,
        other => panic!("the platform gave {other:?} for a place"),
    }
}

/// 0 is a yes, and the others are the numbers of `problem_of` in the library.
fn number(located: Located) -> i64 {
    match located {
        Located::Allowed | Located::At(_) => 0,
        Located::Not(NoLocation::Refused) => 1,
        Located::Not(NoLocation::Unsupported) => 2,
        Located::Not(NoLocation::Unavailable) => 3,
    }
}

fn allowed(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    Ok(Value::Int(number(told(answer))))
}

/// `Found` is `what`, `latitude`, `longitude`, `accuracy` and `at`.
fn measured(cx: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let located = told(answer);
    let place = match located {
        Located::At(place) => {
            cx.runtime.hide_place(place.latitude, place.longitude);
            place
        }
        _ => Place {
            latitude: 0.0,
            longitude: 0.0,
            accuracy: 0.0,
            at: 0.0,
        },
    };
    let numbers = [place.latitude, place.longitude, place.accuracy, place.at];
    let [latitude, longitude, accuracy, at] = numbers.map(Value::Float);
    Ok(Value::structure([
        Value::Int(number(located)),
        latitude,
        longitude,
        accuracy,
        at,
    ]))
}
