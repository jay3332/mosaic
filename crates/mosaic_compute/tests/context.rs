//! Contexts of OpenGL that are lost or have no more memory, and several of them at once.
#![cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::cell::Cell;
use std::ffi::{CStr, c_void};
use std::rc::Rc;

use common::lists;
use common::orders::shaders;
use mosaic_compute::{Arg, Compute, Data, Kernel, Place};
use mosaic_gpu::Gpu;
use mosaic_paint::{Color, Painter, Pixmap, RRect, Rect};

/// Two contexts, if there is a driver.
fn contexts() -> Option<[Gpu; 2]> {
    let both = Gpu::offscreen().and_then(|one| Ok([one, Gpu::offscreen()?]));
    both.map_err(left_out).ok()
}

/// Kernels in a context, if it can have some.
fn compute(gpu: &Gpu) -> Option<Compute> {
    let (entered, found) = (gpu.clone(), gpu.clone());
    // SAFETY: both come from the same context, which stays as long as somebody has it.
    let mut compute = unsafe {
        Compute::with_opengl(move || entered.make_current(), move |name| found.find(name))
    };
    compute.only(Some(Place::Card));
    if compute.card_name().is_none() {
        left_out(format_args!("{:?}", compute.reports()));
        return None;
    }
    Some(compute)
}

fn over(compute: &mut Compute, kernel: &Rc<Kernel>, list: &Data, by: u32) -> Data {
    let args = vec![Arg::Each(list.clone()), Arg::Same(Rc::new([by]))];
    let job = compute.over(kernel, args).unwrap();
    compute.wait(job).unwrap()
}

/// With several programs, buffers and textures.
fn picture(gpu: &Gpu) -> Pixmap {
    let all = gpu.picture(200, 200, |p| {
        p.fill_rect(Rect::new(10.0, 10.0, 90.0, 90.0), Color::rgb(200, 30, 60));
        let round = RRect::uniform(Rect::new(50.0, 50.0, 120.0, 100.0), 20.0);
        p.fill_rrect(&round, &Color::rgba(30, 200, 60, 180).into());
        p.backdrop_blur(&round, 6.0);
    });
    all.unwrap()
}

/// After a loss there may be another context, where others have things with the same names. Nothing of theirs is read or deleted.
#[test]
fn another_context_belongs_to_others() {
    let kernel = lists::step_kernel(&shaders());
    // Whether the first call after the loss is one that can't say so, because it only frees something.
    for frees in [false, true] {
        let Some([old, new]) = contexts() else { return };
        // 0 is the old context, 1 says that it is gone, and 2 is the new one.
        let state = Rc::new(Cell::new(0));
        let (enters, finds) = (state.clone(), state.clone());
        let (gpus, same) = ([old.clone(), new.clone()], [old, new.clone()]);
        let enter = move || match enters.get() {
            0 => gpus[0].make_current(),
            1 => {
                enters.set(2);
                false
            }
            _ => gpus[1].make_current(),
        };
        let [_, before] = same.each_ref().map(picture);
        // SAFETY: both contexts stay, and the functions are those of the one that is current.
        let mut compute =
            unsafe { Compute::with_opengl(enter, move |name| same[finds.get() / 2].find(name)) };
        compute.only(Some(Place::Card));
        let Some(mut others) = self::compute(&new) else {
            return;
        };
        let results = |compute: &mut Compute, first: u32| {
            let list = compute.list(1, (first..first + 50_000).collect::<Vec<_>>());
            [3, 5].map(|by| over(compute, &kernel, &list, by))
        };
        let [mine, unused] = results(&mut compute, 7);
        let [theirs, _other] = results(&mut others, 1_000_000);
        assert!(mine.is_on_card() && theirs.is_on_card());

        state.set(1);
        if frees {
            drop(unused);
        }
        let expected = |first: u32| (first..first + 50_000).map(|x| lists::step(x, 3));
        let found = compute.read(&mine).unwrap();
        assert!(expected(7).eq(found.iter().copied()), "{frees}");
        assert_eq!(compute.reports().len(), 1);
        assert!(compute.card_name().is_some(), "it goes on in the new one");
        let found = others.read(&theirs).unwrap();
        assert!(expected(1_000_000).eq(found.iter().copied()), "{frees}");
        assert_eq!(others.reports(), Vec::<String>::new(), "{frees}");
        assert!(picture(&new) == before, "{frees}");
    }
}

thread_local! {
    /// The function of the driver, and whether it finds no memory from now on.
    static FILL: Cell<Option<Fill>> = const { Cell::new(None) };
    static IS_FULL: Cell<bool> = const { Cell::new(false) };
    static GET_ERROR: Cell<Option<GetError>> = const { Cell::new(None) };
    static HAS_FAILED: Cell<bool> = const { Cell::new(false) };
}

type Fill = unsafe extern "system" fn(u32, isize, isize, *const c_void);
type GetError = unsafe extern "system" fn() -> u32;

/// `glBufferSubData`, for which there may be no memory: drivers don't always look for it when a buffer is made.
unsafe extern "system" fn fill(kind: u32, at: isize, size: isize, from: *const c_void) {
    if IS_FULL.get() && size > 4 {
        HAS_FAILED.set(true);
    } else if let Some(fill) = FILL.get() {
        // SAFETY: the same arguments.
        unsafe { fill(kind, at, size, from) };
    }
}

/// `glGetError`
unsafe extern "system" fn get_error() -> u32 {
    if HAS_FAILED.take() {
        return 0x0505;
    }
    // SAFETY: it has no arguments.
    GET_ERROR.get().map_or(0, |get| unsafe { get() })
}

/// A list that isn't on the card completely isn't used there.
#[test]
fn no_memory_for_a_list() {
    let Some([gpu, _]) = contexts() else { return };
    let kernel = lists::step_kernel(&shaders());
    let entered = gpu.clone();
    let find = move |name: &CStr| {
        let found = gpu.find(name);
        // SAFETY: the functions have these names, and so these types in the C headers.
        unsafe {
            if name == c"glBufferSubData" {
                FILL.set(Some(std::mem::transmute::<*const c_void, Fill>(found)));
                fill as Fill as *const c_void
            } else if name == c"glGetError" {
                GET_ERROR.set(Some(std::mem::transmute::<*const c_void, GetError>(found)));
                get_error as GetError as *const c_void
            } else {
                found
            }
        }
    };
    // SAFETY: both come from the same context, which stays as long as somebody has it.
    let mut compute = unsafe { Compute::with_opengl(move || entered.make_current(), find) };
    compute.only(Some(Place::Card));
    if compute.card_name().is_none() {
        left_out(format_args!("{:?}", compute.reports()));
        return;
    }
    for is_full in [true, false] {
        IS_FULL.set(is_full);
        let list = compute.list(1, (0..10_000).collect::<Vec<_>>());
        let result = over(&mut compute, &kernel, &list, 3);
        assert_eq!(result.is_on_card(), !is_full);
        let found = compute.read(&result).unwrap();
        assert!(
            (0..10_000)
                .map(|x| lists::step(x, 3))
                .eq(found.iter().copied())
        );
        assert_eq!(compute.reports().len(), usize::from(is_full));
    }
}

/// What somebody else did wrong in the context isn't an error of a kernel.
#[test]
fn errors_of_others() {
    let Some([gpu, _]) = contexts() else { return };
    let (entered, found) = (gpu.clone(), gpu.clone());
    // SAFETY: the function has this type in the C headers.
    let enable = unsafe {
        type Enable = unsafe extern "system" fn(u32);
        std::mem::transmute::<*const c_void, Enable>(gpu.find(c"glEnable"))
    };
    let goes_wrong = Rc::new(Cell::new(false));
    let is_wrong = goes_wrong.clone();
    let enter = move || {
        let is_there = entered.make_current();
        if is_wrong.get() {
            // SAFETY: there is no such thing to enable, so this is only an error.
            unsafe { enable(0xffff) };
        }
        is_there
    };
    // SAFETY: both come from the same context, which stays as long as somebody has it.
    let mut compute = unsafe { Compute::with_opengl(enter, move |name| found.find(name)) };
    compute.only(Some(Place::Card));
    if compute.card_name().is_none() {
        println!("skipped: {:?}", compute.reports());
        return;
    }
    goes_wrong.set(true);
    let kernel = lists::step_kernel(&shaders());
    let list = compute.list(1, (0..1_000_000).collect::<Vec<_>>());
    let result = over(&mut compute, &kernel, &list, 3);
    assert_eq!(compute.reports(), Vec::<String>::new());
    assert!(result.is_on_card());
    let found = compute.read(&result).unwrap();
    let expected = (0..1_000_000).map(|x| lists::step(x, 3));
    assert!(expected.eq(found.iter().copied()));
}

/// Each thread has a context of its own, and one of them loses it again and again.
#[test]
fn several_threads() {
    let threads = (0..4).map(|thread: u32| {
        std::thread::spawn(move || {
            let shaders = shaders();
            let kernel = lists::step_kernel(&shaders);
            for round in 0..3 {
                let Ok(gpu) = Gpu::offscreen() else { return };
                let Some(mut compute) = compute(&gpu) else {
                    return;
                };
                let first = thread * 1_000_000 + round;
                let mut data = compute.list(1, (first..first + 100_000).collect::<Vec<_>>());
                for by in [3, 5, 7, 9] {
                    data = over(&mut compute, &kernel, &data, by);
                    if thread == 0 && by == 5 {
                        compute.lose();
                    }
                }
                let found = compute.read(&data).unwrap();
                let expected = (first..first + 100_000)
                    .map(|x| [3, 5, 7, 9].iter().fold(x, |x, by| lists::step(x, *by)));
                assert!(expected.eq(found.iter().copied()), "{thread}, {round}");
                let lost = usize::from(thread == 0);
                assert_eq!(compute.reports().len(), lost, "{thread}, {round}");
            }
        })
    });
    let threads: Vec<_> = threads.collect();
    for thread in threads {
        thread.join().expect("no thread has a problem");
    }
}
