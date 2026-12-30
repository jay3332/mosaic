//! What is below the players and sounds of `std/core/media.mos`, and below `std/core/camera.mos`.

use std::rc::Rc;

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::platform::{Answer, Cover, Request, Shown, TapeCall};
use crate::value::Image;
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
        "camera.news",
        Later(|_, a| Ok(Wait::Operation(Request::NewsOfCamera(line(a)), sight))),
    ),
    (
        "camera.shoot",
        Later(|_, a| Ok(Wait::Operation(Request::Photo(line(a)), shot))),
    ),
    (
        "camera.sight",
        Now(|_, _| Ok(Value::Image(Rc::new(Image::Live(Image::CAMERA))))),
    ),
    (
        "camera.start",
        Now(|cx, a| call(cx, TapeCall::Watch(line(a), a[1].as_bool()))),
    ),
    (
        "camera.stop",
        Now(|cx, a| call(cx, TapeCall::EndWatching(line(a)))),
    ),
    (
        "microphone.close",
        Now(|cx, a| call(cx, TapeCall::EndRecording(line(a), a[1].as_bool()))),
    ),
    (
        "microphone.news",
        Later(|_, a| Ok(Wait::Operation(Request::NewsOfMicrophone(line(a)), heard))),
    ),
    (
        "microphone.open",
        Now(|cx, a| call(cx, TapeCall::Record(line(a), a[1].as_float()))),
    ),
    ("still_picture", Now(|_, a| Ok(still(a)))),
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
        "tape.hold",
        Now(|cx, a| {
            let data = a[1].as_list().to_bytes().into_owned();
            call(cx, TapeCall::Hold(a[0].as_str().clone(), data))
        }),
    ),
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
        "tape.picture",
        Now(|_, a| Ok(Value::Image(Rc::new(Image::Live(line(a)))))),
    ),
    (
        "tape.place",
        Later(|_, a| Ok(Wait::Operation(Request::PlaceOfTape(line(a)), place))),
    ),
    (
        "tape.run",
        Now(|cx, a| call(cx, TapeCall::Run(line(a), a[1].as_bool()))),
    ),
    (
        "tape.show",
        Now(|cx, a| {
            let shown = Shown {
                title: a[1].as_str().clone(),
                by: a[2].as_str().clone(),
                album: a[3].as_str().clone(),
                cover: cover(&a[4]),
                length: a[5].as_float(),
                place: a[6].as_float(),
                speed: a[7].as_float(),
                runs: a[8].as_bool(),
                has_next: a[9].as_bool(),
            };
            call(cx, TapeCall::Show(line(a), Box::new(shown)))
        }),
    ),
    (
        "tape.show_nothing",
        Now(|cx, a| call(cx, TapeCall::ShowNothing(line(a)))),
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
        Value::Float(news.size.0),
        Value::Float(news.size.1),
        Value::str(&news.text),
    ]))
}

fn place(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Place(place) = answer else {
        panic!("the platform gave {answer:?} for a place");
    };
    Ok(Value::Float(place))
}

/// A gray picture of a size, or one clear pixel.
fn still(a: &[Value]) -> Value {
    let [width, height] = [0, 1].map(|i| a[i].as_float().clamp(0.0, 4096.0) as usize);
    let (width, colors) = if width * height > 0 {
        (width, [128, 128, 128, 255].repeat(width * height))
    } else {
        (1, vec![0; 4])
    };
    let Value::List(colors) = Value::bytes(colors) else {
        unreachable!("bytes are a list");
    };
    Value::Image(Rc::new(Image::Pixels(width as i32, colors)))
}

/// `Sight` is `what`, `width`, `height`, `is_front`, `has_back`, `has_front` and `text`.
fn sight(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Camera(sight) = answer else {
        panic!("the platform gave {answer:?} for a camera");
    };
    Ok(Value::structure([
        Value::case(sight.what as u32, []),
        Value::Float(sight.width),
        Value::Float(sight.height),
        Value::Bool(sight.is_front),
        Value::Bool(sight.has[0]),
        Value::Bool(sight.has[1]),
        Value::str(&sight.text),
    ]))
}

/// `Shot` is `data`, `width`, `height` and `text`.
fn shot(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Photo(shot) = answer else {
        panic!("the platform gave {answer:?} for a photo");
    };
    Ok(Value::structure([
        Value::bytes(shot.data),
        Value::Float(shot.width),
        Value::Float(shot.height),
        Value::str(&shot.text),
    ]))
}

/// Only what the system can show without the network.
fn cover(image: &Value) -> Option<Cover> {
    let Value::Image(image) = image else {
        return None;
    };
    match &**image {
        Image::Asset(name) => Some(Cover::Asset(name.clone())),
        Image::Bytes(data) => Some(Cover::Bytes(data.to_bytes().into_owned())),
        _ => None,
    }
}

/// `Heard` is `what`, `level`, `place`, `data` and `text`.
fn heard(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Microphone(heard) = answer else {
        panic!("the platform gave {answer:?} for a microphone");
    };
    Ok(Value::structure([
        Value::case(heard.what as u32, []),
        Value::Float(heard.level),
        Value::Float(heard.place),
        Value::bytes(heard.data),
        Value::str(&heard.text),
    ]))
}
