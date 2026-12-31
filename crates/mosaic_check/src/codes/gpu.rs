//! `gpu`.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[error(
    "gpu.unsupported",
    "A graphics card can't do this",
    "The function `pixel` of a `draw` runs on the graphics card, for each pixel anew, and so does everything that it calls. There are numbers, `bool`, `Color`, enums whose cases hold nothing, structs and tuples of these, lists whose number of items is known, and `for`. There is no `while`, no function that calls itself, no text and nothing that grows. What is behind an effect can only be asked for a color, and a picture for a color or a number, up to four pictures in one `pixel`. Pictures can be read nowhere else.",
    r#"
import std.drawing.{Point, Size}

draw Rings(wide: float) {
  func pixel(at: Point, size: Size) -> Color {
    var left = at.distance(size.center) / 1px
    while left > wide { left -= wide }
    return if left < wide / 2 { #000000 } else { #ffffff }
  }
}
"#,
    r#"
import std.drawing.{Point, Size}

draw Rings(wide: float) {
  func pixel(at: Point, size: Size) -> Color {
    let left = at.distance(size.center) / 1px % wide
    return if left < wide / 2 { #000000 } else { #ffffff }
  }
}
"#,
)];
