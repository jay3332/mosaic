//! Colors, themes and pictures.

use std::rc::Rc;

use mosaic_ir::const_intrinsics as c;

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::platform::{Answer, Converted, PictureCall, PictureFailure, Request};
use crate::value::{Image, Theme};
use crate::{Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    ("color.alpha", Now(|_, a| Ok(channel(&a[0], 0)))),
    ("color.blue", Now(|_, a| Ok(channel(&a[0], 8)))),
    (
        "color.chroma",
        Now(|_, a| Ok(c::chroma(a[0].as_color()).into())),
    ),
    (
        "color.contrast",
        Now(|_, a| Ok(c::contrast(a[0].as_color(), a[1].as_color()).into())),
    ),
    (
        "color.covered",
        Now(|_, a| Ok(Value::Color(c::covered(a[0].as_color(), a[1].as_color())))),
    ),
    ("color.from_channels", Now(|_, a| Ok(from_channels(a)))),
    ("color.green", Now(|_, a| Ok(channel(&a[0], 16)))),
    (
        "color.hex",
        Now(|_, a| Ok(c::color_hex(a[0].as_color()).into())),
    ),
    ("color.hue", Now(|_, a| Ok(c::hue(a[0].as_color()).into()))),
    (
        "color.lightness",
        Now(|_, a| Ok(c::lightness(a[0].as_color()).into())),
    ),
    (
        "color.mix",
        Now(|_, a| {
            Ok(Value::Color(c::mix(
                a[0].as_color(),
                a[1].as_color(),
                a[2].as_float(),
            )))
        }),
    ),
    (
        "color.parse",
        Now(|_, a| Ok(c::parse_color(a[0].as_str()).map(Value::Color).into())),
    ),
    ("color.red", Now(|_, a| Ok(channel(&a[0], 24)))),
    (
        "about_model",
        Now(|_, a| Ok(mosaic_space::about(&a[0].as_list().to_bytes()).into())),
    ),
    (
        "asset",
        Now(|_, a| Ok(Value::Image(Rc::new(Image::Asset(a[0].as_str().clone()))))),
    ),
    // Whoever shows pictures finds this one among those of the program.
    ("asset_address", Now(|_, a| Ok(a[0].clone()))),
    (
        "decode_picture",
        Later(|_, a| {
            let side = a[1].as_int() as u32;
            let call = PictureCall::Decode {
                data: a[0].as_list().to_bytes().into_owned(),
                max_side: (side > 0).then_some(side),
                max_pixels: a[2].as_int() as u32,
            };
            Ok(Wait::Operation(Request::Picture(call), converted))
        }),
    ),
    (
        "encode_picture",
        Later(|_, a| {
            let call = PictureCall::Encode {
                data: a[0].as_list().to_bytes().into_owned(),
                width: a[1].as_int() as i32,
            };
            Ok(Wait::Operation(Request::Picture(call), converted))
        }),
    ),
    (
        "image.bytes",
        Now(|_, a| Ok(Value::Image(Rc::new(Image::Bytes(a[0].as_list().clone()))))),
    ),
    (
        "image.pixels",
        Now(|_, a| {
            let (colors, width) = (a[0].as_list().clone(), a[1].as_int() as i32);
            Ok(Value::Image(Rc::new(Image::Pixels(width, colors))))
        }),
    ),
    (
        "image.values",
        Now(|_, a| {
            let (values, width) = (a[0].as_list().clone(), a[1].as_int() as i32);
            Ok(Value::Image(Rc::new(Image::Values(width, values))))
        }),
    ),
    (
        "image.at",
        Now(|cx, a| {
            let (x, y, smooth) = place(a);
            let color = cx.picture(&a[0])?.at(x, y, smooth);
            let parts = [color.r, color.g, color.b, color.a];
            Ok(Value::Color(u32::from_be_bytes(parts)))
        }),
    ),
    (
        "image.value",
        Now(|cx, a| {
            let (x, y, smooth) = place(a);
            Ok(Value::Float(cx.picture(&a[0])?.value(x, y, smooth).into()))
        }),
    ),
    (
        "image.url",
        Now(|_, a| Ok(Value::Image(Rc::new(Image::Url(a[0].as_str().clone()))))),
    ),
    ("oklch", Now(|_, a| Ok(oklch(a)))),
    ("theme.dark", Now(|_, a| Ok(seen_as(a[0].as_theme(), true)))),
    (
        "theme.light",
        Now(|_, a| Ok(seen_as(a[0].as_theme(), false))),
    ),
];

/// `Converted` is `what`, `width`, `why` and `data`.
fn converted(_: &mut Cx<'_>, answer: Answer) -> Result<Value, Trap> {
    let Answer::Converted(made) = answer else {
        panic!("the platform gave {answer:?} for a picture");
    };
    let nothing = |what, why: String| (what, 0, why, Vec::new());
    let (what, width, why, data) = match made {
        Ok(Converted { width, data }) => (0, width, String::new(), data),
        Err(PictureFailure::Unknown) => nothing(1, String::new()),
        Err(PictureFailure::Broken(why)) => nothing(2, why),
        Err(PictureFailure::TooLarge) => nothing(3, String::new()),
    };
    Ok(Value::structure([
        Value::case(what, []),
        Value::Int(width.into()),
        why.into(),
        Value::bytes(data),
    ]))
}

/// Where in a picture something is read, and whether it is mixed.
fn place(a: &[Value]) -> (f32, f32, bool) {
    (
        a[1].as_float() as f32,
        a[2].as_float() as f32,
        a[3].as_bool(),
    )
}

fn channel(color: &Value, shift: u32) -> Value {
    Value::Int((color.as_color() >> shift & 0xff).into())
}

fn from_channels(args: &[Value]) -> Value {
    let channel = |i: usize| args[i].as_int() as i32;
    Value::Color(c::color_from_channels(
        channel(0),
        channel(1),
        channel(2),
        channel(3),
    ))
}

fn oklch(args: &[Value]) -> Value {
    let part = |i: usize| args[i].as_float();
    Value::Color(c::oklch(part(0), part(1), part(2), part(3)))
}

fn seen_as(theme: Theme, dark: bool) -> Value {
    Value::Theme(Theme {
        id: theme.id,
        dark: Some(dark),
    })
}
