//! `json.encode` and `json.decode`, as chapter 4 of the specification describes them.
//!
//! Where it leaves something open:
//! - A text that isn't JSON at all is reported before anything inside of it, with an empty path. Everything else is reported in the order of
//!   the text; an entry that is missing counts as a problem at the end of its object.
//! - The first entry of an object decides which case of an enum it is, and others are ignored. So are more items than a tuple has.
//! - Lists and objects can be nested 1000 deep, both ways.

mod read;
mod tape;
mod write;

use mosaic_ir::{Ty, TyId};

use crate::intrinsics::Intrinsic::Now;
use crate::intrinsics::Table;
use crate::{Code, Cx, Trap, Value};

/// How deep lists and objects can be nested.
const DEEPEST: usize = 1000;

pub(crate) const TABLE: &Table = &[
    ("decode", Now(decode_call)),
    (
        "encode",
        Now(|cx, a| encode(cx, cx.param(0), &a[0], a[1].as_bool())),
    ),
    ("json.decode", Now(decode_call)),
    (
        "json.encode",
        Now(|cx, a| encode(cx, cx.param(0), &a[0], a[1].as_bool())),
    ),
];

fn decode_call(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    // The result is a `Result<T, JsonError>`.
    let ty = match cx.ty(cx.func().ret) {
        Ty::Enum(id, _) => cx.program().enums[*id]
            .cases
            .first()
            .and_then(|ok| ok.payload.first()),
        _ => None,
    };
    let Some(&(_, ty)) = ty else {
        return Err(Trap::new(
            Code::Unsupported,
            "`decode` doesn't give a `Result`",
        ));
    };
    decode(cx, ty, args[0].as_str())
}

/// `json.encode(value)`, for a value of the type `ty`.
pub fn encode(cx: &Cx<'_>, ty: TyId, value: &Value, pretty: bool) -> Result<Value, Trap> {
    write::encode(cx.program(), ty, value, pretty).map(Value::from)
}

/// `json.decode<T>(text)`, where `ty` is `T`. The result is a `Result<T, JsonError>`.
pub fn decode(cx: &mut Cx<'_>, ty: TyId, text: &str) -> Result<Value, Trap> {
    read::decode(cx, ty, text)
}
