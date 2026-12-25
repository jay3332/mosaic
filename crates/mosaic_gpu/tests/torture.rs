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
#[path = "../../mosaic_shader/tests/common/mod.rs"]
mod shader;

use std::rc::Rc;

use calls::{Call, Manner, Other, Random, play, shrink};
use checked::checked;
use common::compare;
use judge::{differs, is_wrong, random_picture, software};
use mosaic_gpu::device::{Format, TextureInfo};
use mosaic_gpu::{Gpu, Load, Target};
use mosaic_paint::{IRect, Pixmap, Renderer, png};
use programs::Function;

/// Its size, its calls, and whether they have senseless numbers.
type Picture = ((u32, u32), Vec<Call>, bool);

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

/// Looks at the pictures with the number `MOSAIC_FIRST`: that of `random_calls` and that of `random_functions`, which are different ones. First a
/// new renderer paints each alone, and then after the `MOSAIC_RANDOM` ones before it. If only the second is wrong, this finds the fewest of them
/// that it needs for that.
#[test]
#[ignore = "for looking into problems"]
fn one_picture() {
    let seed = number("MOSAIC_FIRST", 0);
    let count = number("MOSAIC_RANDOM", 0).min(seed);
    let functions = functions();
    let mut renderer = Renderer::new();
    let kinds: [(&str, &dyn Fn(u64) -> Picture); 2] = [
        ("calls", &random_picture),
        ("functions", &|seed| random_functions_of(&functions, seed)),
    ];
    for (name, picture) in kinds {
        let (size, calls, _) = picture(seed);
        // A renderer that has painted these pictures and nothing else.
        let after = |before: &[u64]| {
            let (gpu, _) = checked(16384)?;
            for &seed in before {
                let (size, calls, _) = picture(seed);
                gpu.picture(size.0, size.1, |p| play(&calls, p)).unwrap();
            }
            Some(gpu)
        };
        let Some(gpu) = after(&[]) else {
            return;
        };
        let mut why = differs(&gpu, &mut renderer, &calls, size);
        let mut before = Vec::new();
        if why.is_none() {
            let mut fails = |list: &[u64], calls: &[Call]| {
                after(list).and_then(|gpu| differs(&gpu, &mut renderer, calls, size))
            };
            let all: Vec<u64> = (seed - count..seed).collect();
            why = fails(&all, &calls);
            if why.is_some() {
                // The first of a list always stays, so that is the picture itself.
                let list: Vec<u64> = [seed].into_iter().chain(all).collect();
                before = shrink(&list, &mut |list| fails(&list[1..], &calls).is_some());
                before.remove(0);
            }
        }
        println!("{name} {seed} {size:?} after {before:?}: {why:?}");
        if why.is_none() {
            continue;
        }
        let calls = shrink(&calls, &mut |calls| {
            let gpu = if before.is_empty() {
                Some(gpu.clone())
            } else {
                after(&before)
            };
            gpu.is_some_and(|gpu| differs(&gpu, &mut renderer, calls, size).is_some())
        });
        println!("{calls:?}");
        let gpu = after(&before).unwrap_or(gpu);
        save(&format!("{name}_{seed}"), &mut renderer, &gpu, &calls, size);
    }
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

fn functions() -> Vec<Rc<Function>> {
    made::functions().0.into_iter().map(Rc::new).collect()
}

/// A random picture with functions of programs for pixels, and effects, anywhere between the other calls.
fn random_functions_of(functions: &[Rc<Function>], seed: u64) -> Picture {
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
}

#[test]
fn random_functions() {
    let functions = functions();
    compare_pictures(500, &|seed| random_functions_of(&functions, seed));
}

/// Does something with a renderer that must not change later pictures: one that isn't finished, or of which nothing or only a part is wanted, or
/// memory that is freed at different times.
fn disturb(gpu: &Gpu, r: &mut Random, (size, calls, _): &Picture, place: Target) {
    let (width, height) = *size;
    let all = IRect::new(0, 0, width as i32, height as i32);
    let what = r.below(12);
    let part = IRect::new(
        r.below(width as usize) as i32,
        r.below(height as usize) as i32,
        1 + r.below(60) as i32,
        1 + r.below(40) as i32,
    );
    gpu.with_renderer(|renderer| {
        if what < 5 {
            play(calls, &mut renderer.paint(width, height, all));
        }
        match what {
            1 => _ = renderer.finish(place, &[], Load::Keep),
            2 => {
                renderer.trim();
                renderer.finish(place, &[all], Load::Clear([0.0; 4]));
            }
            3 => _ = renderer.finish(place, &[part], Load::Keep),
            5 | 6 => {
                let mut parts = vec![part];
                renderer.record(width, height, &mut parts, &mut |p| play(calls, p));
                renderer.finish(place, &parts, Load::Clear([0.0; 4]));
            }
            7 => renderer.trim(),
            _ => {}
        }
    })
    .unwrap();
}

/// What a renderer keeps from one picture to the next must not show: masks, pictures, shaders, and textures that are larger than needed and have
/// something old in them. So one paints them forwards, with other things between them, and another one backwards.
///
/// The sizes of textures and the places in them do depend on what was before, and with them the last bit of a position between two pixels. That
/// is one level in each direction.
#[test]
fn pictures_do_not_depend_on_those_before() {
    let functions = functions();
    let picture = |seed: u64| match seed % 3 {
        0 => random_functions_of(&functions, seed),
        _ => random_picture(seed),
    };
    let first = number("MOSAIC_FIRST", 0);
    let count = number("MOSAIC_RANDOM", 300);
    // With the smaller one, there isn't enough room for all masks.
    for limit in [1024, 16384] {
        let Some(((one, _), (other, _))) = checked(limit).zip(checked(limit)) else {
            return;
        };
        let info = TextureInfo::new(700, 400, Format::Rgba8);
        let place = Target::Texture(one.with_renderer(|r| r.device().texture(&info)).unwrap());
        let mut random = Random::seed(first);
        let mut worst = (0, 0);
        let mut problems = Vec::new();
        for from in (first..first + count).step_by(500) {
            let seeds = from..(from + 500).min(first + count);
            let paint = |gpu: &Gpu, seed: u64| {
                let _now = Now(seed);
                let (size, calls, _) = picture(seed);
                gpu.picture(size.0, size.1, |p| play(&calls, p)).unwrap()
            };
            let forwards: Vec<(u64, Pixmap)> = seeds
                .map(|seed| {
                    disturb(&one, &mut random, &picture(!seed), place);
                    (seed, paint(&one, seed))
                })
                .collect();
            for (seed, a) in forwards.iter().rev() {
                let b = paint(&other, *seed);
                let pairs = a.bytes().iter().zip(b.bytes());
                let far = pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
                worst = worst.max((far, *seed));
                if far > 2 {
                    problems.push((*seed, far));
                }
            }
        }
        println!("{limit}: at most {} in {}", worst.0, worst.1);
        assert!(problems.is_empty(), "{limit}: {problems:?}");
    }
}

/// Compares pictures that are made from numbers.
fn compare_pictures(usual: u64, picture: &dyn Fn(u64) -> Picture) {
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
