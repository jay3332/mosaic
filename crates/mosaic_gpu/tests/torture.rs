//! Random calls, compared with what the software renderer does.
//!
//! `MOSAIC_RANDOM` is the number of pictures, and `MOSAIC_FIRST` that of the first. Mesa has other drivers, which are chosen
//! with `GALLIUM_DRIVER=softpipe`, and `MESA_GLES_VERSION_OVERRIDE=2.0` leaves only the larger OpenGL.

#[allow(dead_code)]
#[path = "common/calls.rs"]
mod calls;
#[allow(dead_code)]
#[path = "common/checked.rs"]
mod checked;
#[allow(dead_code)]
mod common;
#[allow(dead_code)]
#[path = "common/judge.rs"]
mod judge;
#[allow(dead_code)]
#[path = "common/made.rs"]
mod made;
#[allow(dead_code)]
#[path = "common/programs.rs"]
mod programs;
#[allow(dead_code)]
#[path = "../../mosaic_shader/tests/common/mod.rs"]
mod shader;

use std::rc::Rc;

use calls::{Call, Manner, Other, Random, play, shrink};
use checked::checked;
use common::compare;
use judge::{differs, is_wrong, random_picture, software};
use mosaic_gpu::Gpu;
use mosaic_paint::{Pixmap, Renderer, png};

fn number(name: &str, usual: u64) -> u64 {
    std::env::var(name).map_or(usual, |n| n.parse().expect("a number"))
}

fn save(name: &str, renderer: &mut Renderer, gpu: &Gpu, calls: &[Call], size: (u32, u32)) {
    let Some(dir) = std::env::var_os("MOSAIC_PICTURES") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let right = software(renderer, calls, size);
    let other = gpu.picture(size.0, size.1, |p| play(calls, p)).unwrap();
    let write = |name: String, p: &Pixmap| std::fs::write(dir.join(name), png::encode(p)).unwrap();
    let raw = |name: String, p: &Pixmap| std::fs::write(dir.join(name), p.bytes()).unwrap();
    raw(format!("{name}_{}_right.raw", size.0), &right);
    let sharp = calls.iter().filter(|c| !matches!(c, Call::Backdrop(..)));
    let sharp = software(renderer, &sharp.cloned().collect::<Vec<_>>(), size);
    raw(format!("{name}_{}_sharp.raw", size.0), &sharp);
    raw(format!("{name}_{}.raw", size.0), &other);
    write(format!("{name}_right.png"), &right);
    write(format!("{name}.png"), &other);
    std::fs::write(dir.join(format!("{name}.txt")), format!("{calls:#?}")).unwrap();
}

/// Looks at one picture: `MOSAIC_FIRST=<seed>`.
#[test]
#[ignore = "for looking into problems"]
fn one_picture() {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    let mut renderer = Renderer::new();
    let seed = number("MOSAIC_FIRST", 0);
    let (size, calls, _) = random_picture(seed);
    let why = differs(&gpu, &mut renderer, &calls, size);
    println!("{seed} {size:?} {why:?}");
    if why.is_none() {
        return;
    }
    let calls = shrink(&calls, &mut |calls| {
        !calls.is_empty() && differs(&gpu, &mut renderer, calls, size).is_some()
    });
    println!("{calls:?}");
    save(&format!("calls_{seed}"), &mut renderer, &gpu, &calls, size);
}

/// Says which picture it was when something goes wrong.
struct Now(u64);

impl Drop for Now {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("this was picture {}", self.0);
        }
    }
}

#[test]
fn random_calls() {
    compare_pictures(800, &random_picture);
}

/// Functions of programs for pixels, and effects, anywhere between other calls.
#[test]
fn random_functions() {
    let functions: Vec<_> = made::functions().0.into_iter().map(Rc::new).collect();
    compare_pictures(500, &|seed| {
        let (size, mut calls, wild) = random_picture(seed);
        let r = &mut Random::seed(!seed);
        let manner = Manner {
            size: size.0.max(size.1) as f32,
            wild,
            whole: r.below(2) == 0,
            calls: 0,
        };
        for _ in 0..1 + r.below(4) {
            let function = functions[r.below(functions.len())].clone();
            let rect = r.rect(&manner);
            let opacity = [1.0, r.range(-0.1, 1.1)][r.below(2)];
            let at = 1 + r.below(calls.len());
            calls.insert(
                at,
                Call::Other(Other {
                    name: format!("Function({}, {rect:?}, {opacity})", function.key),
                    paint: Rc::new(move |p| function.paint_faint(p, rect, opacity)),
                }),
            );
        }
        (size, calls, wild)
    });
}

/// Compares pictures that are made from numbers.
fn compare_pictures(usual: u64, picture: &dyn Fn(u64) -> ((u32, u32), Vec<Call>, bool)) {
    let Some((gpu, _)) = checked(16384) else {
        return;
    };
    println!("{:?}", gpu.info());
    let mut renderer = Renderer::new();
    let first = number("MOSAIC_FIRST", 0);
    let count = number("MOSAIC_RANDOM", usual);
    let mut problems = Vec::new();
    let mut unclear = 0;
    for seed in first..first + count {
        let _now = Now(seed);
        let (size, calls, wild) = picture(seed);
        let other = gpu.picture(size.0, size.1, |p| play(&calls, p)).unwrap();
        for p in other.pixels() {
            let [r, g, b, a] = p.to_le_bytes();
            assert!(r <= a && g <= a && b <= a, "{seed}: {p:08x}");
        }
        if wild {
            continue;
        }
        let right = software(&mut renderer, &calls, size);
        if !is_wrong(&compare(&right, &other)) {
            continue;
        }
        unclear += 1;
        if differs(&gpu, &mut renderer, &calls, size).is_some() {
            let calls = shrink(&calls, &mut |calls| {
                !calls.is_empty() && differs(&gpu, &mut renderer, calls, size).is_some()
            });
            let why = differs(&gpu, &mut renderer, &calls, size);
            save(&format!("calls_{seed}"), &mut renderer, &gpu, &calls, size);
            println!("{seed} {size:?}: {why:?}\n{calls:?}\n");
            problems.push(seed);
        }
    }
    println!(
        "{} of {unclear} problems of {count}: {problems:?}",
        problems.len()
    );
    assert!(problems.is_empty());
}
