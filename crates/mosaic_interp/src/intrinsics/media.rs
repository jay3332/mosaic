//! What is below the players and sounds of `std/core/media.mos`.

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::platform::{Answer, Request, TapeCall};
use crate::{Cx, Trap, Value};

fn line(a: &[Value]) -> i32 {
    a[0].as_int() as i32
}

fn call(cx: &mut Cx<'_>, call: TapeCall) -> Result<Value, Trap> {
    cx.platform().tape(call);
    Ok(Value::Void)
}

pub(super) const TABLE: &Table = &[
    (
        "tape.adjust",
        Now(|cx, a| {
            call(
                cx,
                TapeCall::Adjust(line(a), a[1].as_float(), a[2].as_float()),
            )
        }),
    ),
    (
        "tape.begin",
        Now(|cx, a| {
            let moment = a[5].as_float();
            let begin = TapeCall::Begin {
                sound: line(a),
                address: a[1].as_str().clone(),
                volume: a[2].as_float(),
                speed: a[3].as_float(),
                side: a[4].as_float(),
                after: if moment > 0.0 {
                    moment - super::core::time(cx)
                } else {
                    0.0
                },
            };
            call(cx, begin)
        }),
    ),
    (
        "tape.close",
        Now(|cx, a| call(cx, TapeCall::Close(line(a)))),
    ),
    (
        "tape.end",
        Now(|cx, a| call(cx, TapeCall::End(line(a), a[1].as_float()))),
    ),
    (
        "tape.follow",
        Now(|cx, a| {
            let number = a[1].as_int() as i32;
            call(cx, TapeCall::Follow(line(a), number, a[2].as_str().clone()))
        }),
    ),
    ("tape.has_volume", Now(|_, _| Ok(Value::Bool(true)))),
    (
        "tape.load",
        Now(|cx, a| {
            let load = TapeCall::Load {
                line: line(a),
                number: a[1].as_int() as i32,
                address: a[2].as_str().clone(),
                place: a[3].as_float(),
                runs: a[4].as_bool(),
            };
            call(cx, load)
        }),
    ),
    (
        "tape.loudness",
        Now(|cx, a| call(cx, TapeCall::Loudness(a[0].as_float()))),
    ),
    (
        "tape.move",
        Now(|cx, a| call(cx, TapeCall::Move(line(a), a[1].as_float()))),
    ),
    (
        "tape.news",
        Later(|_, a| Ok(Wait::Operation(Request::NewsOfTape(line(a)), news))),
    ),
    (
        "tape.place",
        Later(|_, a| Ok(Wait::Operation(Request::PlaceOfTape(line(a)), place))),
    ),
    (
        "tape.run",
        Now(|cx, a| call(cx, TapeCall::Run(line(a), a[1].as_bool()))),
    ),
];

/// `News` is `what`, `number`, `place`, `width`, `height` and `text`.
fn news(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Tape(news) = answer else {
        panic!("the platform gave {answer:?} for a player");
    };
    Ok(Value::structure([
        Value::case(news.what as u32, []),
        Value::Int(news.number.into()),
        Value::Float(news.place),
        // Pictures of videos aren't shown here.
        Value::Float(0.0),
        Value::Float(0.0),
        Value::str(&news.text),
    ]))
}

fn place(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Place(place) = answer else {
        panic!("the platform gave {answer:?} for a place");
    };
    Ok(Value::Float(place))
}
