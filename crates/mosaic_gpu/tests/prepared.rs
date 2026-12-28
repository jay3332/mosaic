//! A graphics processor that another thread got ready paints the same as one that was made where it is used.

#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use mosaic_gpu::{Gpu, Prepared};
use mosaic_paint::{Blend, Color, Layer, Painter, Pixmap, RRect, Rect};

/// Needs every shader there is.
fn everything(p: &mut dyn Painter) {
    p.fill_rect(Rect::new(0.0, 0.0, 200.0, 200.0), Color::hex(0x3b82f6ff));
    let shape = |i: usize| RRect::new(Rect::new(10.0, 24.0 * i as f32, 90.0, 40.0), [8.0; 4]);
    for (i, blend) in Blend::ALL.into_iter().enumerate() {
        p.push_layer(&Layer {
            blend,
            ..Layer::new(Rect::new(0.0, 0.0, 200.0, 200.0))
        });
        p.fill_rrect(&shape(i), &Color::hex(0xf59e0bc0).into());
        p.pop_layer();
    }
    p.backdrop_blur(
        &RRect::new(Rect::new(60.0, 60.0, 120.0, 120.0), [20.0; 4]),
        9.0,
    );
}

fn picture(gpu: &Gpu) -> Pixmap {
    let start = Instant::now();
    let out = gpu.picture(200, 200, |c| everything(c)).unwrap();
    eprintln!("first picture: {:?}", start.elapsed());
    assert_eq!(gpu.with_renderer(|r| r.device().check()).unwrap(), None);
    out
}

#[test]
fn another_thread_can_prepare_it() {
    let start = Instant::now();
    let made = std::thread::spawn(|| Prepared::new(None, true, &AtomicBool::new(false)))
        .join()
        .unwrap();
    eprintln!("prepared: {:?}", start.elapsed());
    let prepared = match made {
        Ok(prepared) => prepared,
        Err(reason) => return left_out(reason),
    };
    let info = prepared.info().clone();
    let gpu = Gpu::offscreen_prepared(prepared).unwrap();
    assert_eq!(gpu.info().name, info.name);
    let first = picture(&gpu);
    // It isn't bound to the thread that made it, nor to one that is gone, and goes on after its memory was freed.
    gpu.trim();
    assert!(picture(&gpu).pixels() == first.pixels());
    assert!(Prepared::new(None, true, &AtomicBool::new(true)).is_err());
    let usual = Gpu::offscreen().unwrap();
    assert!(picture(&usual).pixels() == first.pixels());
}
