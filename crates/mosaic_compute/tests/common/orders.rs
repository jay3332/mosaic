//! Makes kernels of functions of the language, and compares what they give with the interpreter.

use mosaic_compute::{Compute, Shader};
use mosaic_ir::Program;

use super::shader::{Case, End, Judge, compile, find, limited};
use super::{Order, Outcome, STOP, lists};

/// What the runtime needs of a kernel.
pub fn shader_of(kernel: &mosaic_shader::Kernel) -> Shader {
    let lists = kernel.params.iter().filter(|p| p.is_list());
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

/// The kernels for [`lists`].
pub fn shaders() -> Vec<Shader> {
    let program = compile(lists::SOURCE);
    let kernels = lists::KERNELS.iter().map(|(name, each)| {
        let made = mosaic_shader::Kernel::new(&program, find(&program, name), each);
        shader_of(&made.unwrap_or_else(|problems| panic!("{problems:#?}")))
    });
    kernels.collect()
}

/// The item and the reason, if a report says that only the card stopped.
fn only_there(report: &str) -> Option<(usize, u32)> {
    let rest = report.strip_prefix("only the card stopped: item ")?;
    let (at, reason) = rest.split_once(", reason ")?;
    Some((at.parse().ok()?, reason.parse().ok()?))
}

/// An order, and what it is about.
struct Task<'a> {
    case: &'a Case,
    made: mosaic_shader::Kernel,
    /// The runs of the function that are its items.
    rows: Vec<usize>,
}

/// Every function as kernels.
pub struct Tasks<'a> {
    tasks: Vec<Task<'a>>,
    pub orders: Vec<Order>,
}

impl<'a> Tasks<'a> {
    pub fn new(program: &Program, cases: &'a [Case]) -> Self {
        let mut all = Self {
            tasks: Vec::new(),
            orders: Vec::new(),
        };
        for case in cases {
            if program.funcs[case.func].params > 0 {
                all.add(program, case);
            }
        }
        all
    }

    fn add(&mut self, program: &Program, case: &'a Case) {
        let count = program.funcs[case.func].params as usize;
        // Parameters are lists as far as there is room, and the others are the same for all.
        let made = (0..count).find_map(|same| {
            let each: Vec<_> = (0..count).map(|i| i < count - same).collect();
            let made = mosaic_shader::Kernel::new(program, case.func, &each).ok()?;
            Some((made, same))
        });
        let (made, same) = made.unwrap_or_else(|| panic!("{} is no kernel", case.name));
        let mut shader = shader_of(&made);
        for text in [
            &mut shader.metal,
            &mut shader.compute,
            &mut shader.wgsl,
            &mut shader.pixels,
        ] {
            *text = limited(text, case.most).into();
        }
        let mut shaders = vec![shader];
        if shaders[0].compute.contains("mo_more") {
            // What only some versions of Mesa get has to be right with every driver.
            let mut shader = shaders[0].clone();
            shader.compute = format!("#define mo_more 1\n{}", shader.compute).into();
            shaders.push(shader);
        }
        let widths: Vec<_> = made.params.iter().map(|p| p.words()).collect();
        let first = &case.inputs[0];
        let split: usize = widths[..count - same].iter().sum();
        let is_run = |i: &usize| case.inputs[*i][split..] == first[split..];
        let runs: Vec<usize> = (0..case.inputs.len()).filter(is_run).collect();
        let is_stop = |i: &usize| matches!(case.expected[*i], End::Stop(..));
        let (stops, goes): (Vec<_>, Vec<_>) = runs.iter().partition(|i| is_stop(i));
        let mut over = |rows: Vec<usize>| {
            let mut from = 0;
            let args = widths.iter().enumerate().map(|(k, width)| {
                let part = from..from + width;
                from += width;
                if k < count - same {
                    let words = rows.iter().flat_map(|i| &case.inputs[*i][part.clone()]);
                    (Some(*width), words.copied().collect())
                } else {
                    (None, first[part].to_vec())
                }
            });
            let args: Vec<_> = args.collect();
            for shader in &shaders {
                self.orders.push(Order {
                    shader: shader.clone(),
                    args: args.clone(),
                    stops: rows.iter().position(is_stop),
                });
                self.tasks.push(Task {
                    case,
                    made: made.clone(),
                    rows: rows.clone(),
                });
            }
        };
        // The runs that go to their end, all at once.
        if !goes.is_empty() {
            over(goes);
        }
        // Those that stop: each one of a few alone, and the first among all.
        for i in stops.iter().take(4) {
            over(vec![*i]);
        }
        if !stops.is_empty() {
            over(runs);
        }
    }

    /// Compares what became of the orders. Cards that have room for less may refuse some.
    pub fn compare(&self, judge: &mut Judge, outcomes: &[Outcome]) {
        assert_eq!(outcomes.len(), self.orders.len());
        let mut refused = 0;
        for ((task, order), outcome) in self.tasks.iter().zip(&self.orders).zip(outcomes) {
            let name = &task.case.name;
            let (at, stop) = match outcome {
                Outcome::Trouble(why) if why.contains("too many numbers for WebGL") => {
                    refused += 1;
                    continue;
                }
                Outcome::Trouble(why) => {
                    let (at, code) = only_there(why).unwrap_or_else(|| panic!("{name}: {why}"));
                    (Some(at), task.made.stop(code))
                }
                Outcome::Words(words) if order.stops.is_none() => {
                    judge.compare_words(task.case, &task.rows, &task.made.result, words);
                    continue;
                }
                Outcome::Words(_) => (order.stops, None),
                Outcome::Stopped(at, _) => (Some(*at), None),
            };
            judge.stops += 1;
            let is_right = order
                .stops
                .is_some_and(|at| *outcome == Outcome::Stopped(at, STOP));
            if !is_right {
                let expected = order.stops;
                let input = at.and_then(|at| task.rows.get(at));
                let input = input.map(|row| {
                    let words = task.case.inputs[*row].iter();
                    words
                        .map(|w| format!("{w:#x}/{:?}", f32::from_bits(*w)))
                        .collect::<Vec<_>>()
                });
                judge.problems.push(format!(
                    "{name}: {outcome:?} {stop:?} and not a stop at {expected:?}, for {input:?}"
                ));
            }
        }
        if refused > 0 {
            println!("{refused} of {} kernels are too big", self.orders.len());
        }
    }
}

/// Runs every function as a kernel on a card, and compares results and stops with those of the interpreter.
pub fn compare(compute: &mut Compute, judge: &mut Judge, program: &Program, cases: &[Case]) {
    let tasks = Tasks::new(program, cases);
    let mut outcomes = Vec::new();
    super::block_on(async {
        for order in &tasks.orders {
            outcomes.push(super::run(compute, order).await);
        }
    });
    tasks.compare(judge, &outcomes);
}

/// Whether it isn't software that does the work of a card.
pub fn is_real(compute: &mut Compute) -> bool {
    let name = compute.card_name().unwrap_or_default();
    // The Macs of GitHub are virtual, and so is what they have as a card.
    let software = ["llvmpipe", "softpipe", "SwiftShader", "Paravirtual"];
    !software.iter().any(|one| name.contains(one))
}

/// Every way to a graphics card that there is here, with its name, and whether it is one whose arithmetic follows the standard exactly.
pub fn cards() -> Vec<(&'static str, bool, Compute)> {
    let mut all = vec![("this system's", true, Compute::new())];
    // The context that paints.
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    match mosaic_gpu::Gpu::offscreen() {
        Ok(gpu) => {
            let same = gpu.clone();
            // SAFETY: both come from the same context, which stays as long as somebody has it.
            let compute = unsafe {
                Compute::with_opengl(move || gpu.make_current(), move |name| same.find(name))
            };
            all.push(("OpenGL", false, compute));
        }
        Err(problem) => println!("OpenGL: {problem}"),
    }
    #[cfg(unix)]
    if let Some(angle) = super::angle::Angle::new() {
        // SAFETY: the context stays, and is made current whenever that is asked for.
        let compute =
            unsafe { Compute::with_opengl(move || angle.enter(), move |name| angle.find(name)) };
        all.push(("OpenGL ES", false, compute));
    }
    all.retain_mut(|(name, strict, compute)| {
        let card = compute.card_name();
        *strict &= is_real(compute);
        println!("{name}: {card:?} {:?}", compute.reports());
        card.is_some()
    });
    all
}
