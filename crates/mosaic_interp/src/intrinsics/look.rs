//! Colors, themes and pictures.

use std::rc::Rc;

use mosaic_ir::const_intrinsics as c;

use super::Intrinsic::Now;
use super::Table;
use crate::Value;
use crate::value::{Image, Theme};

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
        "asset",
        Now(|_, a| Ok(Value::Image(Rc::new(Image::Asset(a[0].as_str().clone()))))),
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
