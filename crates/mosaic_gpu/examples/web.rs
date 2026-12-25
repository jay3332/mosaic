//! What `tests/web.cjs` runs in a browser: compares pictures by WebGL with those of the software renderer, in one program.
//!
//! On other systems this does nothing.
#![allow(dead_code)]

#[path = "../tests/common/calls.rs"]
mod calls;
#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/common/depths.rs"]
mod depths;
#[path = "../tests/common/judge.rs"]
mod judge;
#[path = "../tests/common/programs.rs"]
mod programs;
#[path = "../../mosaic_paint/tests/random/mod.rs"]
mod random;
#[path = "../../mosaic_paint/tests/scenes/mod.rs"]
mod scenes;
#[path = "../tests/common/textures.rs"]
mod textures;

use std::cell::RefCell;

use common::{Difference, compare};
use mosaic_gpu::{Gpu, Window};
use mosaic_paint::{Color, IRect, Painter, Pixmap, RRect, Rect, Renderer};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WebDisplayHandle, WebWindowHandle};

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

#[derive(Default)]
struct State {
    gpu: Option<Gpu>,
    window: Option<Window>,
    /// For the page.
    text: String,
    pixels: Vec<u32>,
}

/// Does something, and leaves a text for the page.
fn answer(work: impl FnOnce(&mut State) -> Result<String, String>) -> usize {
    STATE.with_borrow_mut(|state| {
        state.text = work(state).unwrap_or_else(|error| format!("error: {error}"));
        state.text.len()
    })
}

/// Where the last answer is.
#[unsafe(no_mangle)]
extern "C" fn text() -> *const u8 {
    STATE.with_borrow(|state| state.text.as_ptr())
}

/// Where the pixels that `frame` should have painted are.
#[unsafe(no_mangle)]
extern "C" fn pixels() -> *const u32 {
    STATE.with_borrow(|state| state.pixels.as_ptr())
}

/// Starts, also again after the context was lost.
#[unsafe(no_mangle)]
extern "C" fn start() -> usize {
    answer(|state| {
        (state.window, state.gpu) = (None, None);
        let display = RawDisplayHandle::Web(WebDisplayHandle::new());
        let window = RawWindowHandle::Web(WebWindowHandle::new(1));
        // SAFETY: the page has a canvas as long as it is there.
        let gpu = unsafe { Gpu::new(display, window) }?;
        // SAFETY: as above.
        state.window = Some(unsafe { Window::new(&gpu, window, 320, 240) }?);
        let info = gpu.info();
        state.gpu = Some(gpu);
        Ok(format!("{info:?}"))
    })
}

/// Tries to paint the canvas with another one at the same time.
#[unsafe(no_mangle)]
extern "C" fn second() -> usize {
    answer(|_| {
        let display = RawDisplayHandle::Web(WebDisplayHandle::new());
        let window = RawWindowHandle::Web(WebWindowHandle::new(1));
        // SAFETY: as in `start`.
        unsafe { Gpu::new(display, window) }.map(|_| "it works".into())
    })
}

fn result(name: &str, d: Difference, mean: f64, flat: u32) -> String {
    let good = d.mean <= mean && d.flat <= flat;
    format!("{} {name} {d:?}", if good { "ok" } else { "wrong" })
}

/// Paints distances without colors.
#[unsafe(no_mangle)]
extern "C" fn distances() -> usize {
    answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        gpu.with_renderer(|r| depths::compare(r.device()))
            .map_err(|e| e.to_string())?;
        Ok("ok distances without colors".into())
    })
}

/// Compares a scene with textures of the program, or returns 0 after the last one.
#[unsafe(no_mangle)]
extern "C" fn texture(i: usize) -> usize {
    let mut is_there = true;
    let length = answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        let Some((name, differences)) = textures::scene(gpu, i) else {
            is_there = false;
            return Ok(String::new());
        };
        let good = differences.iter().all(textures::is_good);
        let word = if good { "ok" } else { "wrong" };
        Ok(format!("{word} {name} {differences:?}"))
    });
    if is_there { length } else { 0 }
}

/// Compares a scene, or returns 0 after the last one.
#[unsafe(no_mangle)]
extern "C" fn scene(i: usize) -> usize {
    let Some(scene) = scenes::all().into_iter().nth(i) else {
        return 0;
    };
    answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        let (width, height) = (scenes::WIDTH, scenes::HEIGHT);
        let mut right = Pixmap::new(width, height);
        let all = right.bounds();
        scenes::paint(&scene, &mut Renderer::new().paint(&mut right, all));
        let other = gpu
            .picture(width, height, |p| scenes::paint(&scene, p))
            .map_err(|e| e.to_string())?;
        let error = gpu.with_renderer(|r| r.device().check());
        if let Some(error) = error.map_err(|e| e.to_string())? {
            return Err(error);
        }
        Ok(result(scene.name, compare(&right, &other), 0.5, 4))
    })
}

/// Compares a scene with functions of a program, or returns 0 after the last one.
#[unsafe(no_mangle)]
extern "C" fn program(i: usize) -> usize {
    let functions = programs::functions();
    let Some((name, draw)) = programs::scenes(&functions).into_iter().nth(i) else {
        return 0;
    };
    answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        let (width, height) = (programs::WIDTH, programs::HEIGHT);
        let mut right = Pixmap::new(width, height);
        let all = right.bounds();
        draw(&mut Renderer::new().paint(&mut right, all));
        gpu.with_renderer(|r| r.watch(true))
            .map_err(|e| e.to_string())?;
        let other = gpu
            .picture(width, height, |p| draw(p))
            .map_err(|e| e.to_string())?;
        let (stops, error) = gpu
            .with_renderer(|r| (r.stops(), r.refused().or_else(|| r.device().check())))
            .map_err(|e| e.to_string())?;
        if let Some(error) = error {
            return Err(error);
        }
        // Only one of the functions stops.
        let expected = matches!(name, "magenta" | "faded" | "faint");
        if stops.iter().any(|(key, _)| *key != 2) || stops.is_empty() == expected {
            return Ok(format!("wrong {name}: stops {stops:?}"));
        }
        Ok(result(name, compare(&right, &other), 0.4, 3))
    })
}

/// Compares some random pictures.
#[unsafe(no_mangle)]
extern "C" fn random_pictures(first: u64, count: u64) -> usize {
    answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        let things = random::things();
        let mut software = Renderer::new();
        let mut sum = 0.0;
        for seed in first..first + count {
            let draw = |p: &mut dyn Painter| {
                p.fill_rect(Rect::new(0.0, 0.0, 80.0, 64.0), Color::rgb(48, 96, 160));
                random::draw(p, seed, false, true, &things);
            };
            let mut right = Pixmap::new(80, 64);
            let all = right.bounds();
            draw(&mut software.paint(&mut right, all));
            let other = gpu
                .picture(80, 64, |p| draw(p))
                .map_err(|e| e.to_string())?;
            sum += compare(&right, &other).mean;
        }
        let mean = sum / count as f64;
        let good = if mean < 0.05 { "ok" } else { "wrong" };
        Ok(format!("{good} random {first}: mean {mean}"))
    })
}

/// Compares some pictures of random calls.
#[unsafe(no_mangle)]
extern "C" fn random_calls(first: u64, count: u64) -> usize {
    answer(|state| {
        let gpu = state.gpu.as_ref().ok_or("it isn't started")?;
        let mut software = Renderer::new();
        for seed in first..first + count {
            let (size, calls, wild) = judge::random_picture(seed);
            let why = if wild {
                gpu.picture(size.0, size.1, |p| calls::play(&calls, p))
                    .map_err(|e| e.to_string())?;
                None
            } else {
                judge::differs(gpu, &mut software, &calls, size)
            };
            let error = gpu.with_renderer(|r| r.device().check());
            if let Some(why) = why.or(error.map_err(|e| e.to_string())?) {
                return Ok(format!("wrong picture {seed} of {size:?}: {why}"));
            }
        }
        Ok(format!("ok {count} pictures of random calls from {first}"))
    })
}

fn draw(p: &mut dyn Painter, width: f32, height: f32, x: f32) {
    p.fill_rect(
        Rect::new(0.0, 0.0, width, height),
        Color::rgb(243, 244, 246),
    );
    let bar = RRect::uniform(Rect::new(20.0, 20.0, width - 40.0, 60.0), 12.0);
    p.fill_rrect(&bar, &Color::rgb(99, 102, 241).into());
    p.fill_rrect(
        &RRect::uniform(Rect::new(x, 60.0, 50.0, 50.0), 9.0),
        &Color::rgba(239, 68, 68, 200).into(),
    );
}

/// Paints the canvas, of which only the parts around the box that moves are new. Its pixels have to be like `pixels`.
#[unsafe(no_mangle)]
extern "C" fn frame(width: u32, height: u32, before: i32, now: i32) -> usize {
    answer(|state| {
        let window = state.window.as_mut().ok_or("it isn't started")?;
        let (w, h) = (width as f32, height as f32);
        let changed = [IRect::new(before, 60, 50, 50), IRect::new(now, 60, 50, 50)];
        let stats = window
            .paint(width, height, &changed, &mut |p| {
                draw(p, w, h, now as f32);
            })
            .map_err(|e| e.to_string())?;
        let mut right = Pixmap::new(width, height);
        let all = right.bounds();
        draw(
            &mut Renderer::new().paint(&mut right, all),
            w,
            h,
            now as f32,
        );
        state.pixels = right.pixels().to_vec();
        Ok(format!("ok {stats:?}"))
    })
}
