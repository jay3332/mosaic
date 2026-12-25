use std::time::Instant;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
fn main() {
    for path in std::env::args().skip(1) {
        let mut best = [f64::MAX; 5];
        let mut size = 0;
        for _ in 0..3 {
            let at = Instant::now();
            let project = mosaic_check::load(&path).project;
            let load = at.elapsed();
            let at = Instant::now();
            let mut checked = mosaic_check::check(&project);
            let check = at.elapsed();
            assert!(checked.is_ok(), "{:?}", checked.diagnostics);
            let at = Instant::now();
            mosaic_check::start(&project, &mut checked).unwrap();
            let program = mono_with(checked.program, &MonoOptions::app()).unwrap();
            let mono = at.elapsed();
            let at = Instant::now();
            let program = opt(program, &OptOptions::default());
            let optimize = at.elapsed();
            let at = Instant::now();
            let out = mosaic_js::generate(&program, Some(project.sources()), &mosaic_js::Options::release(mosaic_js::Entry::App)).unwrap();
            let js = at.elapsed();
            size = out.files.iter().map(|f| f.text.len()).sum::<usize>();
            for (best, time) in best.iter_mut().zip([load, check, mono, optimize, js]) {
                *best = best.min(time.as_secs_f64() * 1e3);
            }
        }
        println!("{path}: load {:.0}, check {:.0}, mono {:.0}, opt {:.0}, js {:.0} ms, {size} bytes", best[0], best[1], best[2], best[3], best[4]);
    }
}
