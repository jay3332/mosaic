//! `pixel` of a drawing: its shader for a graphics card, and the compiled function where there is none.

use std::collections::HashSet;
use std::ffi::{c_char, c_void};
use std::fmt::Write;
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use mosaic_paint::{Backdrop, Color, Point};
use mosaic_scene::{ImageRef, PixelFunction, Pixels, ShaderTexts};

use crate::abi::{self, Image, Shader, ShaderStop, Sight, c_text};
use crate::canvas::{Canvas, on};
use crate::convert::image;
#[cfg(feature = "gpu")]
use crate::runtime::with;

/// What the last three bits of a stop say, as in `mosaic_shader`.
const REASONS: [&str; 7] = [
    "int.overflow",
    "int.divide_by_zero",
    "int.shift",
    "float.to_int",
    "list.index",
    "program.panic",
    "gpu.too_long",
];

/// Paints all of a drawing with the function of a shader.
///
/// # Safety
/// The canvas is that of the `draw` that runs. `shader` is a constant of the program, and there are as many numbers and pictures as it says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_canvas_pixels(
    canvas: *mut Canvas,
    shader: *const Shader,
    size: abi::Size,
    numbers: *const f32,
    pictures: *const *const Image,
) {
    // SAFETY: the caller promises it. Constants live as long as the program.
    let (shader, numbers, pictures) = unsafe {
        let shader: &'static Shader = &*shader;
        let numbers = items(numbers, shader.numbers);
        let pictures = items(pictures, shader.pictures);
        let pictures: Rc<[ImageRef]> = pictures.iter().map(|p| image(*p)).collect();
        (shader, numbers, pictures)
    };
    #[cfg(feature = "gpu")]
    if !shader.stops.is_null() {
        with(|rt| rt.shaders.insert(shader.key, shader));
    }
    let given: Box<[f32]> = numbers.into();
    let told = AtomicU32::new(0);
    let color = move |at: Point, behind: &Backdrop| {
        let at = abi::Point {
            x: at.x.into(),
            y: at.y.into(),
        };
        let mut stop = 0;
        // SAFETY: the function only looks at these numbers and at what is behind it, which are there until it is done.
        let color =
            unsafe { (shader.color)(given.as_ptr(), Sight::of(behind), at, size, &raw mut stop) };
        // The same place stops for many pixels.
        if stop != 0 && told.swap(stop, Ordering::Relaxed) != stop {
            tell(shader, stop);
        }
        Color::hex(color)
    };
    let pixels = Pixels {
        key: shader.key,
        values: numbers.into(),
        pictures,
        shader: texts(shader),
        reference: PixelFunction::Shared(Rc::new(color)),
        is_effect: shader.is_effect,
    };
    // SAFETY: the caller promises it.
    unsafe { on(canvas) }.pixels(pixels);
}

/// # Safety
/// There are as many items, which may be none at null.
unsafe fn items<'a, T>(at: *const T, count: u32) -> &'a [T] {
    if count == 0 {
        return &[];
    }
    // SAFETY: the caller promises it.
    unsafe { std::slice::from_raw_parts(at, count as usize) }
}

#[cfg(feature = "gpu")]
fn texts(shader: &'static Shader) -> Option<Rc<ShaderTexts>> {
    // SAFETY: texts of a shader are null or constants of the program.
    let text = |text: abi::TextRef| {
        if text.is_null() {
            ""
        } else {
            unsafe { crate::core::borrow(text) }
        }
    };
    Some(Rc::new(ShaderTexts {
        glsl: [text(shader.vertex).into(), text(shader.fragment).into()],
        metal: text(shader.metal).into(),
        spirv: Default::default(),
        runner: &mosaic_gpu::SHADERS,
    }))
}

#[cfg(not(feature = "gpu"))]
fn texts(_: &'static Shader) -> Option<Rc<ShaderTexts>> {
    None
}

/// Whether the program has painted with a function that can stop, and says where.
#[cfg(all(feature = "gpu", any(feature = "desktop", feature = "headless")))]
pub(crate) fn can_stop() -> bool {
    with(|rt| !rt.shaders.is_empty())
}

/// A graphics card has found these stops: the keys of shaders, and what their functions give to `stop`.
#[cfg(all(feature = "gpu", any(feature = "desktop", feature = "headless")))]
pub(crate) fn stopped(stops: &[(u64, u32)]) {
    for (key, stop) in stops {
        if let Some(shader) = with(|rt| rt.shaders.get(key).copied()) {
            tell(shader, *stop);
        }
    }
}

/// Says once for each place where a function stops. Finished programs have no such places.
#[cold]
fn tell(shader: &'static Shader, stop: u32) {
    static TOLD: Mutex<Option<HashSet<(u64, u32)>>> = Mutex::new(None);
    if shader.stops.is_null() || stop >> 3 >= shader.stop_count {
        return;
    }
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if !told.get_or_insert_default().insert((shader.key, stop)) {
        return;
    }
    // SAFETY: there are as many places as `stop_count` says, and their texts are null or constants.
    let (place, text) = unsafe {
        let place: &ShaderStop = &*shader.stops.add((stop >> 3) as usize);
        let text = |text: *const c_char| (!text.is_null()).then(|| c_text(text));
        (place, text)
    };
    let reason = REASONS[((stop & 7).max(1) - 1) as usize];
    let mut line = String::from("`pixel` stops here for some pixels, which are magenta");
    if let Some(message) = text(place.message) {
        let _ = write!(line, ": \"{message}\"");
    }
    if let Some(file) = text(place.file) {
        let _ = write!(line, ", at {file}:{}", place.line);
    }
    crate::stop::warn(reason, &line);
}

impl Sight {
    /// Lends what is behind a pixel to the program.
    fn of(behind: &Backdrop) -> *const Self {
        ptr::from_ref(behind).cast::<c_void>().cast()
    }
}

/// # Safety
/// `sight` is what the function that runs was given.
unsafe fn behind<'a>(sight: *const Sight) -> &'a Backdrop<'a> {
    // SAFETY: it was made by `Sight::of`, and is there until the function is done.
    unsafe { &*sight.cast() }
}

/// `layer.at`
///
/// # Safety
/// `sight` is what the function that runs was given.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_sight_behind(sight: *const Sight, x: f32, y: f32) -> u32 {
    // SAFETY: the caller promises it.
    bits(unsafe { behind(sight) }.at(Point::new(x, y)))
}

/// `image.at`
///
/// # Safety
/// `sight` is what the function that runs was given.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_sight_picture(
    sight: *const Sight,
    picture: u32,
    x: f32,
    y: f32,
    is_smooth: bool,
) -> u32 {
    // SAFETY: the caller promises it.
    let picture = unsafe { behind(sight) }.picture(picture as usize);
    bits(picture.at(x, y, is_smooth))
}

/// `image.value`
///
/// # Safety
/// `sight` is what the function that runs was given.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_sight_value(
    sight: *const Sight,
    picture: u32,
    x: f32,
    y: f32,
    is_smooth: bool,
) -> f32 {
    // SAFETY: the caller promises it.
    let picture = unsafe { behind(sight) }.picture(picture as usize);
    picture.value(x, y, is_smooth)
}

/// `0xRRGGBBAA`
fn bits(color: Color) -> u32 {
    u32::from_be_bytes([color.r, color.g, color.b, color.a])
}
