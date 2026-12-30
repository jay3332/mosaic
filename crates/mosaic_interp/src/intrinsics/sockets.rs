//! The connections of `std/core/sockets.mos`.

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::platform::{Answer, Request, SocketCall, SocketNews};
use crate::{Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    (
        "wire.close",
        Now(|cx, a| {
            let line = a[0].as_int() as i32;
            cx.runtime.sockets.retain(|other| *other != line);
            cx.platform().close_socket(line);
            Ok(Value::Void)
        }),
    ),
    (
        "wire.online",
        Later(|_, _| Ok(wait(SocketCall::Online, done))),
    ),
    (
        "wire.open",
        Later(|cx, a| {
            let line = a[0].as_int() as i32;
            cx.runtime.sockets.push(line);
            let call = SocketCall::Open {
                line,
                url: a[1].as_str().clone(),
                protocols: a[2].as_list().iter().map(|p| p.as_str().clone()).collect(),
            };
            Ok(wait(call, news))
        }),
    ),
    (
        "wire.receive",
        Later(|_, a| Ok(wait(SocketCall::Receive(a[0].as_int() as i32), news))),
    ),
    (
        "wire.send",
        Later(|_, a| {
            let call = SocketCall::Send(a[0].as_int() as i32, a[1].as_str().clone());
            Ok(wait(call, done))
        }),
    ),
    (
        "wire.send_bytes",
        Later(|_, a| {
            let data = a[1].as_list().to_bytes().into_owned();
            Ok(wait(
                SocketCall::SendBytes(a[0].as_int() as i32, data),
                done,
            ))
        }),
    ),
];

fn wait(call: SocketCall, finish: super::Finish) -> Wait {
    Wait::Operation(Request::Socket(call), finish)
}

fn told(answer: Answer) -> SocketNews {
    match answer {
        Answer::Socket(news) => news,
        other => panic!("the platform gave {other:?} for a socket"),
    }
}

fn done(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    told(answer);
    Ok(Value::Void)
}

/// `News` is `what`, `code`, `text` and `data`.
fn news(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let nothing = || (0, Value::str(""), Vec::new());
    let (what, (code, text, data)) = match told(answer) {
        SocketNews::Open | SocketNews::Done => (0, nothing()),
        SocketNews::Offline => (1, nothing()),
        SocketNews::Refused(status) => (2, (status, Value::str(""), Vec::new())),
        SocketNews::Failed(why) => (3, (0, why.into(), Vec::new())),
        SocketNews::Impossible(why) => (4, (0, why.into(), Vec::new())),
        SocketNews::Text(text) => (5, (0, text.into(), Vec::new())),
        SocketNews::Bytes(data) => (6, (0, Value::str(""), data)),
        SocketNews::Closed(code, why) => (7, (code, why.into(), Vec::new())),
    };
    Ok(Value::structure([
        Value::case(what, []),
        Value::Int(code.into()),
        text,
        Value::bytes(data),
    ]))
}
