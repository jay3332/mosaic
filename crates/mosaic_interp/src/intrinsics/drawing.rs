//! `Canvas` in a `draw`, `Layer` in an effect, and `Child` in a `layout`.

use std::rc::Rc;

use mosaic_abi::TextAlign;
use mosaic_scene::{FillRule, Room};

use super::Intrinsic::Now;
use super::Table;
use crate::drawing::{font, paint, path, point, rect, sprites, stroke};
use crate::value::{ChildHandle, Handle};
use crate::{Cx, Trap, Value};

type Result<T = Value> = std::result::Result<T, Trap>;

/// A function of the canvas without a result.
macro_rules! draw {
    (|$canvas:ident, $args:ident| $step:expr) => {
        Now(|cx, $args| {
            cx.canvas(|$canvas| $step)?;
            Ok(Value::Void)
        })
    };
}

/// The same for one that fills with a paint, which is the argument at a position.
macro_rules! fill {
    ($at:literal, |$canvas:ident, $args:ident, $paint:ident| $step:expr) => {
        Now(|cx, $args| {
            let $paint = &paint(&$args[$at], cx.images());
            cx.canvas(|$canvas| $step)?;
            Ok(Value::Void)
        })
    };
}

pub(super) const TABLE: &Table = &[
    (
        "canvas.arc",
        draw!(|c, a| c.arc(point(&a[1]), px(&a[2]), px(&a[3]), px(&a[4]), stroke(&a[5]))),
    ),
    (
        "canvas.clip_path",
        draw!(|c, a| c.clip_path(path(&a[1]), rule(&a[2]))),
    ),
    (
        "canvas.clip_rect",
        draw!(|c, a| c.clip(rect(&a[1]), px(&a[2]))),
    ),
    (
        "canvas.fill_circle",
        fill!(3, |c, a, with| c.fill_circle(point(&a[1]), px(&a[2]), with)),
    ),
    (
        "canvas.fill_path",
        fill!(2, |c, a, with| c.fill_path(path(&a[1]), with, rule(&a[3]))),
    ),
    (
        "canvas.fill_rect",
        fill!(2, |c, a, with| c.fill_rect(rect(&a[1]), with, px(&a[3]))),
    ),
    ("canvas.image", Now(image)),
    (
        "canvas.line",
        draw!(|c, a| c.line(point(&a[1]), point(&a[2]), stroke(&a[3]))),
    ),
    ("canvas.measure", Now(measure_text)),
    ("canvas.restore", draw!(|c, _a| c.restore())),
    ("canvas.rotate", draw!(|c, a| c.rotate(px(&a[1])))),
    ("canvas.save", draw!(|c, _a| c.save())),
    ("canvas.scale", draw!(|c, a| c.scale(px(&a[1])))),
    ("canvas.sprites", Now(many)),
    (
        "canvas.stroke_circle",
        draw!(|c, a| c.stroke_circle(point(&a[1]), px(&a[2]), stroke(&a[3]))),
    ),
    (
        "canvas.stroke_path",
        draw!(|c, a| c.stroke_path(path(&a[1]), stroke(&a[2]))),
    ),
    (
        "canvas.stroke_rect",
        draw!(|c, a| c.stroke_rect(rect(&a[1]), stroke(&a[2]), px(&a[3]))),
    ),
    (
        "canvas.text",
        draw!(|c, a| c.text(
            a[1].as_str(),
            point(&a[2]),
            &Rc::new(font(&a[3])),
            a[4].as_color(),
            align(&a[5])
        )),
    ),
    ("canvas.translate", draw!(|c, a| c.translate(point(&a[1])))),
    (
        "child.height",
        Now(|_, a| Ok(child(&a[0]).size.get().1.into())),
    ),
    ("child.measure", Now(measure_child)),
    ("child.natural_width", Now(natural_width)),
    ("child.place", Now(place)),
    (
        "child.width",
        Now(|_, a| Ok(child(&a[0]).size.get().0.into())),
    ),
    (
        "layer.at",
        Now(|cx, a| {
            let at = point(&a[1]);
            let color = cx.behind()?.at(mosaic_paint::Point::new(at.x, at.y));
            let parts = [color.r, color.g, color.b, color.a];
            Ok(Value::Color(u32::from_be_bytes(parts)))
        }),
    ),
    ("text_size", Now(text_size)),
];

/// A number as the scene keeps it.
fn px(value: &Value) -> f32 {
    value.as_float() as f32
}

fn rule(value: &Value) -> FillRule {
    match value.as_case() {
        1 => FillRule::EvenOdd,
        _ => FillRule::NonZero,
    }
}

fn align(value: &Value) -> TextAlign {
    TextAlign::from_u8(value.as_case() as u8).unwrap_or(TextAlign::Start)
}

fn image(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let image = cx.images().of(args[1].as_image());
    cx.canvas(|canvas| canvas.image(image, rect(&args[2])))?;
    Ok(Value::Void)
}

fn many(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let sheet = cx.images().of(args[1].as_image());
    let smooth = args[3].as_bool();
    cx.canvas(|canvas| canvas.sprites(sheet, sprites(&args[2]), smooth))?;
    Ok(Value::Void)
}

fn measure_text(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let width = cx.canvas(|canvas| canvas.measure(args[1].as_str(), &font(&args[2])))?;
    Ok(f64::from(width).into())
}

/// `Font.measure`. The last argument only says what the answer depends on.
fn text_size(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let room = Room {
        width: limit(&args[2]),
        max_lines: args[3].as_int().clamp(0, i64::from(u32::MAX)) as u32,
    };
    let size = cx
        .runtime
        .measure(cx.scope, args[0].as_str(), &font(&args[1]), room);
    Ok(Value::structure([
        f64::from(size.width).into(),
        f64::from(size.height).into(),
        Value::Int(size.lines.into()),
    ]))
}

fn child(value: &Value) -> &ChildHandle {
    match value.as_handle() {
        Handle::Child(child) => child,
        _ => panic!("a handle of something else instead of a child"),
    }
}

/// An optional length.
fn limit(value: &Value) -> Option<f32> {
    match value {
        Value::None => None,
        value => Some(px(value)),
    }
}

fn place(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let child = child(&args[0]);
    let (x, y) = (px(&args[1]), px(&args[2]));
    let (width, height) = (limit(&args[3]), limit(&args[4]));
    let size = cx.children(|children, host| {
        children.place(host, child.index as usize, x, y, width, height)
    })?;
    child.size.set((size.width.into(), size.height.into()));
    Ok(Value::Void)
}

fn measure_child(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let (index, width) = (child(&args[0]).index as usize, limit(&args[1]));
    let size = cx.children(|children, host| children.measure(host, index, width))?;
    Ok(Value::structure([
        f64::from(size.width).into(),
        f64::from(size.height).into(),
    ]))
}

fn natural_width(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let index = child(&args[0]).index as usize;
    let width = cx.children(|children, _| children.natural_width(index))?;
    Ok(f64::from(width).into())
}
