//! Kernels made of functions of the language, for the tests of `mosaic_compute`.
#![allow(dead_code)]

#[cfg(unix)]
pub mod angle;
#[path = "../../../mosaic_shader/tests/common/mod.rs"]
pub mod shader;

use std::ops::Range;
use std::rc::Rc;

use mosaic_compute::{Arg, Column, Compute, Error, Kernel, Place, Shader};
use mosaic_ir::Program;
use shader::{Case, End, Judge, compile, find};

/// What the runtime needs of a kernel.
pub fn shader_of(kernel: &mosaic_shader::Kernel) -> Shader {
    let lists = kernel.params.iter().filter(|p| p.each);
    Shader {
        metal: kernel.metal.clone().into(),
        compute: kernel.compute.clone().into(),
        wgsl: kernel.wgsl.clone().into(),
        pixels: kernel.pixels.clone().into(),
        result: kernel.words(),
        lists: lists.map(|p| p.words()).collect::<Vec<_>>().into(),
        exact: kernel.exact,
    }
}

type Words = fn(Range<usize>, &[Column], &mut [u32]) -> Result<(), (usize, u32)>;

/// A kernel of a source, together with the same in Rust for the processor.
pub fn kernel(source: &str, name: &str, each: &[bool], reference: Words) -> Rc<Kernel> {
    let program = compile(source);
    let made = mosaic_shader::Kernel::new(&program, find(&program, name), each)
        .unwrap_or_else(|problems| panic!("{problems:#?}"));
    Kernel::nearly(shader_of(&made), reference)
}

/// Runs every function of `mosaic_shader`'s tests as a kernel on a card, and compares results and stops with those of the interpreter.
pub fn compare(compute: &mut Compute, judge: &mut Judge, program: &Program, cases: &[Case]) {
    compute.only(Some(Place::Card));
    for case in cases {
        let count = program.funcs[case.func].params as usize;
        if count == 0 {
            continue;
        }
        // Parameters are lists as far as there is room, and the others are the same for all.
        let made = (0..count).find_map(|same| {
            let each: Vec<_> = (0..count).map(|i| i < count - same).collect();
            let made = mosaic_shader::Kernel::new(program, case.func, &each).ok()?;
            Some((made, same))
        });
        let (made, same) = made.unwrap_or_else(|| panic!("{} is no kernel", case.name));
        let widths: Vec<_> = made.params.iter().map(|p| p.words()).collect();
        let first = case.inputs[0].clone();
        let split: usize = widths[..count - same].iter().sum();
        let is_run = |i: &usize| case.inputs[*i][split..] == first[split..];
        let runs: Vec<usize> = (0..case.inputs.len()).filter(is_run).collect();
        let (goes, stops): (Vec<_>, Vec<_>) = runs
            .iter()
            .partition(|i| matches!(case.expected[**i], End::Words(_)));
        let mut over = |rows: &[usize]| {
            let expected: Vec<_> = rows.iter().map(|i| case.expected[*i].clone()).collect();
            // The processor "computes" what the interpreter gave.
            let reference = move |items: Range<usize>, _: &[Column], _: &mut [u32]| {
                for i in items {
                    if let End::Stop(..) = expected[i] {
                        return Err((i, 1000 + i as u32));
                    }
                }
                Ok(())
            };
            let kernel = Kernel::nearly(shader_of(&made), reference);
            let (mut args, mut from) = (Vec::new(), 0);
            for (k, width) in widths.iter().enumerate() {
                if k < count - same {
                    let words = rows
                        .iter()
                        .flat_map(|i| &case.inputs[*i][from..from + width]);
                    let words: Vec<u32> = words.copied().collect();
                    args.push(Arg::Each(compute.list(*width, words)));
                } else {
                    args.push(Arg::Same(first[from..from + width].into()));
                }
                from += width;
            }
            let job = compute.over(&kernel, args).expect("equal counts");
            let result = compute.wait(job).and_then(|data| {
                assert!(data.is_on_card(), "{}: {:?}", case.name, compute.reports());
                compute.read(&data)
            });
            let reports = compute.reports();
            assert!(reports.is_empty(), "{}: {reports:#?}", case.name);
            result
        };
        // The runs that go to their end, all at once.
        if !goes.is_empty() {
            match over(&goes) {
                Ok(words) => judge.compare_words(case, &goes, &made.result, &words),
                Err(Error::Stopped { at, code, place }) => {
                    let stop = made.stop(code);
                    let is_too_long =
                        stop.is_some_and(|s| s.reason == mosaic_shader::Stop::TooLong);
                    if !(place == Place::Card && is_too_long) {
                        judge
                            .problems
                            .push(format!("{}: item {at} stops: {stop:?}", case.name));
                    }
                }
                Err(error) => panic!("{error}"),
            }
        }
        // Those that stop: each one of a few alone, and the first among all.
        let first_stop = runs.iter().position(|i| stops.contains(i));
        for (rows, at) in stops
            .iter()
            .take(4)
            .map(|i| (vec![*i], 0))
            .chain(first_stop.map(|at| (runs.clone(), at)))
        {
            judge.stops += 1;
            let expected = Err(Error::Stopped {
                at,
                code: 1000 + at as u32,
                place: Place::Processor,
            });
            let found = over(&rows);
            if found != expected {
                judge
                    .problems
                    .push(format!("{}: {found:?} and not {expected:?}", case.name));
            }
        }
    }
}

/// Every way to a graphics card that there is here, with its name, and whether its arithmetic follows the standard exactly.
pub fn cards() -> Vec<(&'static str, bool, Compute)> {
    let mut all = vec![("this system's", true, Compute::new())];
    #[cfg(unix)]
    if let Some(angle) = angle::Angle::new() {
        // SAFETY: the context stays, and is made current whenever that is asked for.
        let compute =
            unsafe { Compute::with_opengl(move || angle.enter(), move |name| angle.find(name)) };
        all.push(("OpenGL ES", false, compute));
    }
    all.retain_mut(|(name, _, compute)| {
        let card = compute.card_name();
        println!("{name}: {card:?} {:?}", compute.reports());
        card.is_some()
    });
    all
}
