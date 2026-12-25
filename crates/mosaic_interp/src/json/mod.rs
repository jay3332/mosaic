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

use mosaic_ir::const_intrinsics::JsonNames;
use mosaic_ir::{Program, Ty, TyId};

use crate::intrinsics::Intrinsic::Now;
use crate::intrinsics::Table;
use crate::{Code, Cx, Trap, Value};

/// How deep lists and objects can be nested.
const DEEPEST: usize = 1000;

pub(crate) const TABLE: &Table = &[
    ("decode", Now(decode_call)),
    ("encode", Now(encode_call)),
    ("json.decode", Now(decode_call)),
    ("json.encode", Now(encode_call)),
];

/// The value of an argument `names`.
fn names(value: Option<&Value>) -> JsonNames {
    match value {
        Some(Value::Enum(case, _)) => JsonNames::ALL[*case as usize],
        _ => JsonNames::Same,
    }
}

fn encode_call(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    encode(
        cx,
        cx.param(0),
        &args[0],
        args[1].as_bool(),
        names(args.get(2)),
    )
}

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
    decode(cx, ty, args[0].as_str(), names(args.get(1)))
}

/// `json.encode(value)`, for a value of the type `ty`.
pub fn encode(
    cx: &Cx<'_>,
    ty: TyId,
    value: &Value,
    pretty: bool,
    names: JsonNames,
) -> Result<Value, Trap> {
    write::encode(cx.program(), ty, value, pretty, names).map(Value::from)
}

/// The same as text for tools, with the names that a program uses if it says nothing.
pub(crate) fn text_of(program: &Program, ty: TyId, value: &Value) -> Result<String, Trap> {
    write::encode(program, ty, value, false, JsonNames::Same)
}

/// `json.decode<T>(text)`, where `ty` is `T`. The result is a `Result<T, JsonError>`.
pub fn decode(cx: &mut Cx<'_>, ty: TyId, text: &str, names: JsonNames) -> Result<Value, Trap> {
    read::decode(cx, ty, text, names)
}
