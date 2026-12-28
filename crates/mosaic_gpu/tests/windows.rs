//! Windows on macOS and iOS, painted without any on the screen: a view that isn't one says what a window would.
#![cfg(target_vendor = "apple")]

#[allow(dead_code)]
#[path = "common/checked.rs"]
mod checked;
#[allow(dead_code)]
mod common;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::LazyLock;

use checked::checked;
use mosaic_gpu::Window;
use mosaic_paint::{Color, IRect, Painter, Pixmap, RRect, Rect, Renderer};
use objc2::declare::ClassBuilder;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, Sel};
use objc2::{ClassType, msg_send_id, sel};
use objc2_quartz_core::CALayer;
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, UiKitWindowHandle};

thread_local! {
    /// The layers of the views, by address.
    static LAYERS: RefCell<HashMap<usize, Retained<CALayer>>> = RefCell::default();
    static SCALE: Cell<f64> = const { Cell::new(1.0) };
}

extern "C" fn layer(this: &AnyObject, _: Sel) -> *const CALayer {
    let this = std::ptr::from_ref(this) as usize;
    let find = |layers: &RefCell<HashMap<_, _>>| {
        let mut layers = layers.borrow_mut();
        Retained::as_ptr(layers.entry(this).or_insert_with(CALayer::new))
    };
    LAYERS.with(find)
}

extern "C" fn itself(this: &AnyObject, _: Sel) -> *const AnyObject {
    this
}

extern "C" fn scale(_: &AnyObject, _: Sel) -> f64 {
    SCALE.get()
}

extern "C" fn yes(_: &AnyObject, _: Sel) -> Bool {
    Bool::YES
}

extern "C" fn ignore(_: &AnyObject, _: Sel, _: Bool) {}

/// Both a view and its window.
static CLASS: LazyLock<&'static AnyClass> = LazyLock::new(|| {
    let mut class = ClassBuilder::new("MosaicTestView", NSObject::class()).unwrap();
    // SAFETY: these are the types of the methods with those names.
    unsafe {
        class.add_method(sel!(layer), layer as extern "C" fn(_, _) -> _);
        class.add_method(sel!(window), itself as extern "C" fn(_, _) -> _);
        class.add_method(sel!(backingScaleFactor), scale as extern "C" fn(_, _) -> _);
        class.add_method(sel!(contentScaleFactor), scale as extern "C" fn(_, _) -> _);
        class.add_method(sel!(isOpaque), yes as extern "C" fn(_, _) -> _);
        class.add_method(sel!(setWantsLayer:), ignore as extern "C" fn(_, _, _));
    }
    class.register()
});

fn view() -> (Retained<AnyObject>, RawWindowHandle) {
    let class: &AnyClass = &CLASS;
    // SAFETY: a plain constructor.
    let view: Retained<AnyObject> = unsafe { msg_send_id![class, new] };
    let pointer: NonNull<c_void> = NonNull::from(&*view).cast();
    let handle = if cfg!(target_os = "macos") {
        AppKitWindowHandle::new(pointer).into()
    } else {
        UiKitWindowHandle::new(pointer).into()
    };
    (view, handle)
}

fn draw(p: &mut dyn Painter, w: u32, h: u32, x: f32) {
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    p.fill_rect(all, Color::rgb(30, 60, 90));
    p.fill_rrect(
        &RRect::uniform(Rect::new(x, 5.0, 20.0, 20.0), 4.0),
        &Color::WHITE.into(),
    );
    p.backdrop_blur(&RRect::uniform(Rect::new(40.0, 0.0, 30.0, 30.0), 0.0), 3.0);
}

fn number(name: &str, usual: usize) -> usize {
    std::env::var(name).map_or(usual, |n| n.parse().unwrap())
}

/// Two windows of one device, which get other sizes, also none at all and more than a texture can have, and of which
/// some frames are never shown because the system has nothing to paint on. What is on the screen is always all of the
/// newest picture.
#[test]
fn windows_show_the_newest_picture() {
    let Some((gpu, seen)) = checked(1024) else {
        return;
    };
    let views = [view(), view()];
    // SAFETY: the views live until the end.
    let mut windows = [0, 1].map(|i| unsafe { Window::new(&gpu, views[i].1, 200, 100) }.unwrap());
    let sizes = [
        (200, 100),
        (201, 100),
        (64, 300),
        (0, 0),
        (120, 0),
        (1, 1),
        (1500, 40),
    ];
    let mut state = [((200, 100), 0.0); 2];
    let mut random = number("MOSAIC_FIRST", 33) as u64;
    let mut below = |n: usize| {
        random = random
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (random >> 33) as usize % n
    };
    let (mut shown, mut missed) = (0, 0);
    let mut software = Renderer::new();
    for step in 0..number("MOSAIC_RANDOM", 400) {
        let i = below(2);
        let window = &mut windows[i];
        let ((w, h), x) = &mut state[i];
        let mut parts = Vec::new();
        match below(9) {
            0 => (*w, *h) = sizes[below(sizes.len())],
            1 => gpu.trim(),
            2 => SCALE.set([1.0, 2.0][below(2)]),
            3 => {}
            _ => {
                let to = below(90) as f32;
                parts = [*x, to].map(|x| IRect::new(x as i32, 5, 20, 20)).to_vec();
                *x = to;
            }
        }
        let ((w, h), x) = state[i];
        let stats = window
            .paint(w, h, &parts, &mut |p| draw(p, w, h, x))
            .unwrap();
        let behind = window.is_behind();
        missed += usize::from(behind);
        let now = seen.borrow_mut().shown.take();
        if behind || w == 0 || h == 0 {
            continue;
        }
        let Some((width, height, pixels)) = now else {
            let all = IRect::new(0, 0, w as i32, h as i32);
            let changed = parts.iter().any(|p| !p.intersect(&all).is_empty());
            assert!(stats.is_empty() && !changed, "{step}: {parts:?}");
            continue;
        };
        shown += 1;
        assert_eq!((width, height), (w.min(1024), h), "{step}");
        let mut right = Pixmap::new(w, h);
        let all = right.bounds();
        draw(&mut software.paint(&mut right, all), w, h, x);
        for (at, is) in pixels.iter().enumerate() {
            let (left, top) = (at % width as usize, at / width as usize);
            let right = right.get(left as i32, top as i32).to_le_bytes();
            let pairs = is.to_le_bytes().into_iter().zip(right);
            let far = pairs.map(|(a, b)| a.abs_diff(b)).max().unwrap();
            assert!(far <= 6, "{step}: {far} at {left}, {top} of {w} by {h}");
        }
    }
    println!("{shown} frames were shown, and {missed} missed");
    assert!(shown > 0);
}
