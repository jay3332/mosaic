//! `Canvas` in a `draw`, and the children in a `layout`.

use std::ptr;
use std::rc::Rc;

use mosaic_scene as scene;

use crate::abi::{self, List, OptF64, PathCommand, TextRef};
use crate::convert::{align, fill_rule, font, image, paint, path, point, rect, sprites, stroke};
use crate::core::{borrow, keep};
use crate::host::{ARRANGING, Arranging};
use crate::runtime::with as state;

/// `mos_canvas`: what the program draws on while its `draw` runs.
pub struct Canvas(*mut scene::Canvas<'static>);

/// Lends a canvas to the program.
pub(crate) fn with<R>(canvas: &mut scene::Canvas<'_>, f: impl FnOnce(*mut Canvas) -> R) -> R {
    // Only the lifetime is lost: `f` uses it while the canvas is borrowed here.
    let mut lent = Canvas(ptr::from_mut(canvas).cast());
    f(&raw mut lent)
}

/// # Safety
/// `c` was given to the `draw` that runs.
pub(crate) unsafe fn on<'a>(c: *mut Canvas) -> &'a mut scene::Canvas<'static> {
    // SAFETY: the caller promises it.
    unsafe { &mut *(*c).0 }
}

/// Functions of `mos_canvas_…`. What the program passes is borrowed.
macro_rules! draws {
    ($($(#[$doc:meta])* $name:ident($c:ident $(, $arg:ident: $ty:ty)*) $step:expr;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Safety
            /// The canvas is that of the `draw` that runs, and everything else is lent by the program.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $name(canvas: *mut Canvas $(, $arg: $ty)*) {
                // SAFETY: the program keeps the promises of the header.
                #[allow(unused_unsafe)]
                unsafe {
                    let $c = on(canvas);
                    $step
                }
            }
        )*
    };
}

draws! {
    /// `canvas.fill_rect`
    mos_canvas_fill_rect(c, area: *const abi::Rect, with: *const abi::Paint, radius: f64)
        c.fill_rect(rect(&*area), &paint(&*with), radius as f32);
    /// `canvas.stroke_rect`
    mos_canvas_stroke_rect(c, area: *const abi::Rect, with: *const abi::Stroke, radius: f64)
        c.stroke_rect(rect(&*area), stroke(&*with), radius as f32);
    /// `canvas.fill_circle`
    mos_canvas_fill_circle(c, center: abi::Point, radius: f64, with: *const abi::Paint)
        c.fill_circle(point(center), radius as f32, &paint(&*with));
    /// `canvas.stroke_circle`
    mos_canvas_stroke_circle(c, center: abi::Point, radius: f64, with: *const abi::Stroke)
        c.stroke_circle(point(center), radius as f32, stroke(&*with));
    /// `canvas.line`
    mos_canvas_line(c, from: abi::Point, to: abi::Point, with: *const abi::Stroke)
        c.line(point(from), point(to), stroke(&*with));
    /// `canvas.arc`
    mos_canvas_arc(c, center: abi::Point, radius: f64, start: f64, sweep: f64, with: *const abi::Stroke)
        c.arc(point(center), radius as f32, start as f32, sweep as f32, stroke(&*with));
    /// `canvas.fill_path`
    mos_canvas_fill_path(c, commands: *const List<PathCommand>, with: *const abi::Paint, rule: u32)
        c.fill_path(path(commands), &paint(&*with), fill_rule(rule));
    /// `canvas.stroke_path`
    mos_canvas_stroke_path(c, commands: *const List<PathCommand>, with: *const abi::Stroke)
        c.stroke_path(path(commands), stroke(&*with));
    /// `canvas.text`
    mos_canvas_text(c, text: TextRef, at: abi::Point, of: *const abi::Font, color: u32, side: u32)
        c.text(&keep(text), point(at), &Rc::new(font(&*of)), color, align(side));
    /// `canvas.image`
    mos_canvas_image(c, picture: *const abi::Image, area: *const abi::Rect)
        c.image(image(picture), rect(&*area));
    /// `canvas.sprites`
    mos_canvas_sprites(c, sheet: *const abi::Image, list: *const List<abi::Sprite>, smooth: bool)
        c.sprites(image(sheet), sprites(list), smooth);
    /// `canvas.save`
    mos_canvas_save(c) c.save();
    /// `canvas.restore`
    mos_canvas_restore(c) c.restore();
    /// `canvas.translate`
    mos_canvas_translate(c, by: abi::Point) c.translate(point(by));
    /// `canvas.rotate`
    mos_canvas_rotate(c, degrees: f64) c.rotate(degrees as f32);
    /// `canvas.scale`
    mos_canvas_scale(c, by: f64) c.scale(by as f32);
    /// `canvas.clip_rect`
    mos_canvas_clip_rect(c, area: *const abi::Rect, radius: f64) c.clip(rect(&*area), radius as f32);
    /// `canvas.clip_path`
    mos_canvas_clip_path(c, commands: *const List<PathCommand>, rule: u32)
        c.clip_path(path(commands), fill_rule(rule));
}

/// `canvas.measure`: how wide a text is.
///
/// # Safety
/// As for the other functions of a canvas.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_canvas_measure(
    canvas: *mut Canvas,
    text: TextRef,
    of: *const abi::Font,
) -> f64 {
    // SAFETY: the program keeps the promises of the header.
    unsafe { on(canvas).measure(borrow(text), &font(&*of)).into() }
}

/// `Font.measure`: how large a text is in the first window, whose fonts all others have too.
///
/// # Safety
/// `text` and `of` are lent by the program, and the answer goes to `size`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_text_measure(
    text: TextRef,
    of: *const abi::Font,
    width: OptF64,
    max_lines: i32,
    size: *mut abi::TextSize,
) {
    // SAFETY: the program keeps the promises of the header.
    let (text, font) = unsafe { (borrow(text), font(&*of)) };
    let room = scene::Room {
        width: width.get(),
        max_lines: max_lines.max(0) as u32,
    };
    let in_window = state(|rt| {
        let window = rt.windows.first_mut()?;
        Some(window.ruler.measure(text, &font, room))
    });
    let found = in_window.unwrap_or_else(|| {
        // Before there is a window, and after the last one.
        let mut ruler = state(|rt| rt.ruler.take()).unwrap_or_else(crate::front::ruler);
        let found = ruler.measure(text, &font, room);
        state(|rt| rt.ruler = Some(ruler));
        found
    });
    let found = abi::TextSize {
        width: found.width.into(),
        height: found.height.into(),
        lines: found.lines as i32,
    };
    // SAFETY: the program has room for it there.
    unsafe { size.write(found) };
}

/// The `layout` that runs.
///
/// # Safety
/// Only called by the program from a `layout`, and the result is used before the next call.
unsafe fn arranging<'a>() -> &'a mut Arranging<'static> {
    let now = ARRANGING.get().cast::<Arranging<'static>>();
    assert!(!now.is_null(), "a child is used outside of a `layout`");
    // SAFETY: `Program::arrange` keeps it in place until the `layout` returns.
    unsafe { &mut *now }
}

/// `child.place`
///
/// # Safety
/// Called from the `layout` that got this child.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_child_place(
    child: u32,
    x: f64,
    y: f64,
    width: OptF64,
    height: OptF64,
) {
    // SAFETY: the caller promises it. The layouts of the child put their own `ARRANGING` in the place of this one and back.
    let now = unsafe { arranging() };
    let at = child as usize;
    if at < now.sizes.len() {
        let mut host = now.host;
        now.sizes[at] =
            now.children
                .place(&mut host, at, x as f32, y as f32, width.get(), height.get());
    }
}

/// `child.measure`
///
/// # Safety
/// Called from the `layout` that got this child.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_child_measure(child: u32, width: OptF64) -> abi::Size {
    // SAFETY: as above.
    let now = unsafe { arranging() };
    if child as usize >= now.sizes.len() {
        return abi::Size::default();
    }
    let mut host = now.host;
    crate::events::size(now.children.measure(&mut host, child as usize, width.get()))
}

/// `child.width` and `child.height`: the size that it got when it was placed last.
///
/// # Safety
/// Called from the `layout` that got this child.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_child_size(child: u32) -> abi::Size {
    // SAFETY: as above.
    let size = unsafe { arranging() }.sizes.get(child as usize).copied();
    crate::events::size(size.unwrap_or_default())
}

/// `child.natural_width`
///
/// # Safety
/// Called from the `layout` that got this child.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_child_natural_width(child: u32) -> f64 {
    // SAFETY: as above.
    let now = unsafe { arranging() };
    if (child as usize) < now.sizes.len() {
        now.children.natural_width(child as usize).into()
    } else {
        0.0
    }
}
