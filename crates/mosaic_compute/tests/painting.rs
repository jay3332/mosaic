//! Kernels in the context of OpenGL that also paints.
#![cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]

mod common;

use common::orders::compare;
use common::shader::{Judge, cases};
use mosaic_compute::Compute;
use mosaic_gpu::Gpu;
use mosaic_paint::{Color, Painter, RRect, Rect};

/// Neither may notice what the other one has bound.
#[test]
fn painting_goes_on() {
    let Ok(gpu) = Gpu::offscreen() else {
        return;
    };
    let (entered, found) = (gpu.clone(), gpu.clone());
    // SAFETY: both come from the same context, which stays as long as somebody has it.
    let mut compute = unsafe {
        Compute::with_opengl(move || entered.make_current(), move |name| found.find(name))
    };
    if compute.card_name().is_none() {
        println!("{:?}", compute.reports());
        return;
    }
    let picture = || {
        let all = gpu.picture(200, 200, |p| {
            p.fill_rect(Rect::new(10.0, 10.0, 90.0, 90.0), Color::rgb(200, 30, 60));
            let round = RRect::uniform(Rect::new(50.0, 50.0, 120.0, 100.0), 20.0);
            p.fill_rrect(&round, &Color::rgba(30, 200, 60, 180).into());
            p.backdrop_blur(&round, 6.0);
        });
        all.unwrap().pixels().to_vec()
    };
    let before = picture();
    assert!(before.iter().any(|&p| p != 0));
    let (program, cases) = cases();
    for some in cases.chunks(cases.len() / 6 + 1) {
        let mut judge = Judge::new("OpenGL", false);
        compare(&mut compute, &mut judge, &program, some);
        assert!(judge.runs > 0);
        judge.finish();
        assert!(picture() == before, "the picture has changed");
        let error = gpu.with_renderer(|r| r.device().check());
        assert_eq!(error.unwrap(), None);
    }
}
