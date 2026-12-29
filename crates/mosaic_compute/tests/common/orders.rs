//! Makes kernels of functions of the language, and compares what they give with the interpreter.

use mosaic_compute::{Compute, Shader};
use mosaic_ir::Program;

use super::shader::{Case, End, Judge, compile, find, limit};
use super::{Order, Outcome, STOP, lists};

/// What the runtime needs of a kernel.
pub fn shader_of(kernel: &mosaic_shader::Kernel) -> Shader {
    let lists = kernel.params.iter().filter(|p| p.is_list());
    let spirv = mosaic_spirv::kernel(&kernel.wgsl);
    Shader {
        metal: kernel.metal.clone().into(),
        compute: kernel.compute.clone().into(),
        spirv: spirv.unwrap_or_else(|why| panic!("{why}")).into(),
        wgsl: kernel.wgsl.clone().into(),
        pixels: kernel.pixels.clone().into(),
        result: kernel.words(),
        lists: lists.map(|p| p.words()).collect::<Vec<_>>().into(),
        exact: kernel.exact,
    }
}

/// The kernels for [`lists`].
pub fn kernels() -> Vec<mosaic_shader::Kernel> {
    let program = compile(lists::SOURCE);
    let kernels = lists::KERNELS.iter().map(|(name, each)| {
        let made = mosaic_shader::Kernel::new(&program, find(&program, name), each);
        made.unwrap_or_else(|problems| panic!("{problems:#?}"))
    });
    kernels.collect()
}

/// What the runtime needs of them.
pub fn shaders() -> Vec<Shader> {
    kernels().iter().map(shader_of).collect()
}

/// Why a card may refuse a kernel.
const REFUSALS: [&str; 2] = ["too many numbers for WebGL", "may round in another way"];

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
    pub fn new(program: &Program, cases: impl IntoIterator<Item = &'a Case>) -> Self {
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
        let (mut made, same) = made.unwrap_or_else(|| panic!("{} is no kernel", case.name));
        limit(&mut made, case.most);
        let mut shaders = vec![shader_of(&made)];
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

    /// Gives cards something else of each kernel. `make` also gets the name of its function.
    pub fn change(&mut self, make: impl Fn(&str, &mosaic_shader::Kernel) -> Shader) {
        for (order, task) in self.orders.iter_mut().zip(&self.tasks) {
            order.shader = make(&task.case.name, &task.made);
        }
    }

    /// Runs all orders on a card, and compares.
    pub fn run(&self, compute: &mut Compute, judge: &mut Judge) -> usize {
        let mut outcomes = Vec::new();
        super::block_on(async {
            for order in &self.orders {
                outcomes.push(super::run(compute, order).await);
            }
        });
        self.compare(judge, &outcomes)
    }

    /// Compares what became of the orders. Cards that have room for less, or promise less about rounding, may refuse some: how many that were.
    pub fn compare(&self, judge: &mut Judge, outcomes: &[Outcome]) -> usize {
        assert_eq!(outcomes.len(), self.orders.len());
        let mut refused = 0;
        for ((task, order), outcome) in self.tasks.iter().zip(&self.orders).zip(outcomes) {
            let name = &task.case.name;
            let (at, stop) = match outcome {
                Outcome::Trouble(why) if REFUSALS.iter().any(|one| why.contains(one)) => {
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
            println!("{refused} of {} kernels can't run there", self.orders.len());
        }
        refused
    }
}

/// Runs every function as a kernel on a card, and compares results and stops with those of the interpreter. Returns how many kernels the card refused.
pub fn compare<'a>(
    compute: &mut Compute,
    judge: &mut Judge,
    program: &Program,
    cases: impl IntoIterator<Item = &'a Case>,
) -> usize {
    Tasks::new(program, cases).run(compute, judge)
}

/// A way to a graphics card.
pub struct Way {
    pub name: &'static str,
    /// Whether it is a real one, and not software that does its work.
    pub is_card: bool,
    /// Whether its arithmetic follows the standard, and whether its other functions are nearly exact: see [`Judge`].
    pub strict: bool,
    pub near: bool,
    /// Whether it ends the loops of several items after 65,535 rounds together, and says nothing. Mesa's software did that before version 25.
    pub ends_loops: bool,
    /// Whether `x + 0.0` is `x` for it, also if that is -0.0. Mesa's software up to version 25 does that, although it promises to keep signs of zero.
    pub loses_signs: bool,
    /// Whether it promises how sums and products are rounded. If not, exact kernels with them stay on the processor.
    pub rounds: bool,
    /// Whether a shader for Vulkan can ask it to keep numbers below 2^-126. Otherwise it may take them for 0, as NVIDIA's cards and Mesa 26 do.
    pub keeps_the_smallest: bool,
    pub compute: Compute,
}

impl Way {
    fn new(name: &'static str, strict: bool, near: bool, compute: Compute) -> Self {
        Self {
            name,
            is_card: false,
            strict,
            near,
            ends_loops: false,
            loses_signs: false,
            rounds: true,
            keeps_the_smallest: false,
            compute,
        }
    }

    /// Whether it can run a function: not one with so many rounds if it [ends loops](Self::ends_loops).
    pub fn can_run(&self, case: &Case) -> bool {
        !(self.ends_loops && case.name.starts_with("too_many"))
    }

    pub fn judge(&self) -> Judge {
        Judge {
            near: self.near,
            signs: !self.loses_signs,
            ..Judge::new(self.name, self.strict)
        }
    }

    /// Finds out what is known about its card. No if there is none.
    fn is_there(&mut self) -> bool {
        super::block_on(super::look(&mut self.compute));
        let card = self.compute.card_name();
        println!("{}: {card:?} {:?}", self.name, self.compute.reports());
        let Some(card) = card else {
            return false;
        };
        // The Macs of GitHub are virtual, and so is what they have as a card.
        let is_virtual = card.contains("Paravirtual");
        self.strict &= !is_virtual;
        self.near &= !is_virtual;
        let software = ["llvmpipe", "softpipe", "SwiftShader"];
        self.is_card = !is_virtual && !software.iter().any(|one| card.contains(one));
        let mesa = card
            .split_once("Mesa ")
            .and_then(|(_, it)| it.split_once('.')?.0.parse().ok());
        let is_before = |version: u32| {
            card.contains("llvmpipe") && mesa.is_some_and(|mesa: u32| mesa < version)
        };
        self.ends_loops = is_before(25);
        self.loses_signs = is_before(26);
        if self.name.starts_with("Vulkan") {
            let all = mosaic_compute::mosaic_vulkan::Card::all().expect("it has one");
            let found = all.iter().find(|one| card.starts_with(&one.name));
            let floats = found.expect("the same").floats;
            self.rounds = floats.shader_rounding_mode_rte_float32 != 0;
            self.keeps_the_smallest = floats.shader_denorm_preserve_float32 != 0;
        }
        true
    }
}

/// Every way that there is here.
pub fn cards() -> Vec<Way> {
    let is_apple = cfg!(target_vendor = "apple");
    let name = if is_apple { "Metal" } else { "Vulkan" };
    let mut all = vec![Way::new(name, true, is_apple, Compute::new())];
    if !is_apple {
        let software = Compute::with_vulkan(|card| card.is_software);
        all.push(Way::new("Vulkan without a card", true, false, software));
    }
    // The context that paints.
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    match mosaic_gpu::Gpu::offscreen() {
        Ok(gpu) => {
            let same = gpu.clone();
            // SAFETY: both come from the same context, which stays as long as somebody has it.
            let compute = unsafe {
                Compute::with_opengl(move || gpu.make_current(), move |name| same.find(name))
            };
            all.push(Way::new("OpenGL", false, false, compute));
        }
        Err(problem) => println!("OpenGL: {problem}"),
    }
    #[cfg(unix)]
    if let Some(angle) = super::angle::Angle::new() {
        // SAFETY: the context stays, and is made current whenever that is asked for.
        let compute =
            unsafe { Compute::with_opengl(move || angle.enter(), move |name| angle.find(name)) };
        all.push(Way::new("OpenGL ES", false, false, compute));
    }
    all.retain_mut(Way::is_there);
    all
}
