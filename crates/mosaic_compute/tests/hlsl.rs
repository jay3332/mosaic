//! Runs what `mosaic_shader` writes for HLSL on graphics cards, and compares with the interpreter.
//!
//! `dxc`, the compiler of Direct3D, also makes SPIR-V, so Vulkan runs what it has read. It is part of the SDK of Vulkan, and `DXC` says where it is if
//! the system doesn't find it. It has to make DXIL of the same text, too, which only Direct3D can run. Nothing in Mosaic uses HLSL yet.

mod common;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;

use common::branches::branches;
use common::orders::{Tasks, Way, cards, kernels, shader_of};
use common::shader::entries::{hlsl, results};
use common::shader::random::{random_cases, seeds};
use common::shader::{Case, Judge, cases, cases_at_the_edges, optimized};
use common::{Order, Outcome, block_on, lists, run, whole};
use mosaic_compute::Shader;
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

/// For numbers with a point that follow their standard. Without `-Gis`, products and sums are joined, and comparisons with NaN turned around. The
/// compiler warns where a type isn't clear, and then often takes another one than C does.
const ALWAYS: [&str; 6] = ["-Gis", "-WX", "-T", "cs_6_2", "-E", "mo_main"];
/// Otherwise numbers near zero count as 0. Direct3D promises it, and a driver of Vulkan says whether it can.
const KEEP_THE_SMALLEST: [&str; 2] = ["-denorm", "preserve"];
/// The bindings of `mosaic_compute`: `b0`, then `u0` and `u1`, and then `t0` and so on. Vulkan 1.1 can't be asked for NaN without an extension, which
/// this compiler forgets.
const FOR_VULKAN: [&str; 8] = [
    "-spirv",
    "-fspv-target-env=vulkan1.2",
    "-fvk-u-shift",
    "1",
    "0",
    "-fvk-t-shift",
    "3",
    "0",
];

/// By whether it is for Vulkan with [`KEEP_THE_SMALLEST`], and the text.
type Made = HashMap<(bool, String), Rc<[u32]>>;

/// The compiler, and a folder for what it reads and writes, which goes away with this.
struct Compiler {
    name: OsString,
    folder: PathBuf,
    /// What it has made of each text, also with [`KEEP_THE_SMALLEST`] for Vulkan.
    made: RefCell<Made>,
}

impl Compiler {
    fn new(test: &str) -> Option<Self> {
        let name = std::env::var_os("DXC").unwrap_or("dxc".into());
        if Command::new(&name).arg("--version").output().is_err() {
            println!("not tested: there is no dxc");
            return None;
        }
        let folder = format!("mosaic-hlsl-{test}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).expect("a folder");
        Some(Self {
            name,
            folder,
            made: RefCell::default(),
        })
    }

    /// Makes DXIL, which is only looked at by the compiler itself, and SPIR-V.
    fn compile(&self, name: &str, text: &str, keeps_the_smallest: bool) -> Rc<[u32]> {
        let key = (keeps_the_smallest, text.to_owned());
        if let Some(words) = self.made.borrow().get(&key) {
            return words.clone();
        }
        let from = self.folder.join("kernel.hlsl");
        std::fs::write(&from, text).expect("there is room");
        let make = |to: &str, more: &[&str]| {
            let to = self.folder.join(to);
            let done = Command::new(&self.name)
                .args(ALWAYS)
                .args(more)
                .arg("-Fo")
                .args([&to, &from])
                .output()
                .expect("it was there");
            let problems = String::from_utf8_lossy(&done.stderr);
            assert!(done.status.success(), "{name}: {problems}\n{text}");
            std::fs::read(&to).expect("it was written")
        };
        make("kernel.dxil", &KEEP_THE_SMALLEST);
        let mut options = FOR_VULKAN.to_vec();
        if keeps_the_smallest {
            options.extend(KEEP_THE_SMALLEST);
        }
        let spirv = make("kernel.spv", &options);
        let words = spirv.as_chunks().0.iter();
        let words: Rc<[u32]> = words.map(|word| u32::from_le_bytes(*word)).collect();
        self.made.borrow_mut().insert(key, words.clone());
        words
    }

    /// The same kernel, but as the compiler makes it.
    fn shader(&self, name: &str, kernel: &mosaic_shader::Kernel, keeps: bool) -> Shader {
        Shader {
            spirv: self.compile(name, &kernel.hlsl, keeps).to_vec().into(),
            ..shader_of(kernel)
        }
    }
}

impl Drop for Compiler {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Runs all of these functions on every card with Vulkan, and compares every result and why a run stopped.
fn compare(compiler: &Compiler, ways: &mut [Way], program: &Program, cases: &[Case]) {
    let made = cases.iter().map(|case| {
        let module = translate(program, &[case.func], Language::Hlsl).expect("it could be");
        // An item without any words is none.
        let columns = case.kinds.len().max(1);
        let text = hlsl(&module, columns);
        (case, module, columns, text)
    });
    let made: Vec<_> = made.collect();
    for way in ways {
        let mut judge = judge(way);
        for (case, module, columns, text) in &made {
            if !way.can_run(case) {
                continue;
            }
            let mut words = case.inputs.concat();
            words.resize(columns * case.inputs.len(), 0);
            let spirv = compiler.compile(&case.name, text, way.keeps_the_smallest);
            let shader = Shader {
                spirv: spirv.to_vec().into(),
                lists: vec![*columns].into(),
                ..Shader::none(results(module, 0))
            };
            let order = Order {
                shader,
                args: vec![(Some(*columns), words)],
                stops: None,
            };
            block_on(async {
                match run(&mut way.compute, &order).await {
                    Outcome::Words(words) => judge.compare(case, module, 0, &words),
                    other => judge.problems.push(format!("{}: {other:?}", case.name)),
                }
            });
        }
        judge.finish();
    }
}

/// The same for whole kernels.
fn compare_kernels(compiler: &Compiler, ways: &mut [Way], program: &Program, cases: &[Case]) {
    for way in ways {
        let mut judge = judge(way);
        let mut tasks = Tasks::new(program, cases.iter().filter(|case| way.can_run(case)));
        tasks.change(|name, kernel| compiler.shader(name, kernel, way.keeps_the_smallest));
        tasks.run(&mut way.compute, &mut judge);
        judge.finish();
    }
}

fn judge(way: &mut Way) -> Judge {
    println!("with {:?}", way.compute.card_name());
    Judge {
        language: "HLSL",
        // What dxc makes for Vulkan doesn't ask to keep numbers near zero. The driver of NVIDIA takes them for 0, and so does the software on GitHub.
        flushes: true,
        ..way.judge()
    }
}

fn with_vulkan() -> Vec<Way> {
    let mut all = cards();
    all.retain(|way| way.name.starts_with("Vulkan"));
    all
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    if let Some(compiler) = Compiler::new("all") {
        let mut ways = with_vulkan();
        let (program, mut cases) = cases();
        compare(&compiler, &mut ways, &program, &cases);
        // Release builds make shaders of what the optimizer leaves.
        let program = optimized(program, &mut cases);
        compare(&compiler, &mut ways, &program, &cases);
    }
}

#[test]
fn edges_do_the_same() {
    if let Some(compiler) = Compiler::new("edges") {
        let (program, cases) = cases_at_the_edges();
        compare(&compiler, &mut with_vulkan(), &program, &cases);
    }
}

#[test]
fn kernels_do_the_same() {
    if let Some(compiler) = Compiler::new("kernels") {
        let (program, cases) = cases();
        compare_kernels(&compiler, &mut with_vulkan(), &program, &cases);
    }
}

#[test]
fn random_functions_do_the_same() {
    if let Some(compiler) = Compiler::new("random") {
        let mut ways = with_vulkan();
        for seed in seeds() {
            println!("seed {seed}");
            let (program, cases) = random_cases(seed, 60, true);
            compare(&compiler, &mut ways, &program, &cases);
            compare_kernels(&compiler, &mut ways, &program, &cases);
        }
    }
}

#[test]
fn short_branches_do_the_same() {
    if let Some(compiler) = Compiler::new("branches") {
        let mut ways = with_vulkan();
        // NVIDIA's compiler for Vulkan takes new values for old ones there. What Mosaic runs with Vulkan has barriers against that, but this text is
        // for Direct3D: see the README of `mosaic_shader`.
        ways.retain_mut(|way| {
            let name = way.compute.card_name().unwrap_or_default();
            !name.contains("NVIDIA")
        });
        for seed in seeds() {
            println!("seed {seed}");
            let (program, cases) = branches(seed, 120);
            compare_kernels(&compiler, &mut ways, &program, &cases);
        }
    }
}

#[test]
fn whole_lists_do_the_same() {
    if let Some(compiler) = Compiler::new("whole") {
        whole::every_item_reads_what_it_likes(with_vulkan(), &|name, kernel| {
            compiler.shader(name, kernel, false)
        });
    }
}

#[test]
fn long_lists_do_the_same() {
    if let Some(compiler) = Compiler::new("lists") {
        let names = lists::KERNELS.iter().map(|(name, _)| name);
        let shaders = names
            .zip(kernels())
            .map(|(name, k)| compiler.shader(name, &k, false));
        let shaders: Vec<_> = shaders.collect();
        for mut way in with_vulkan() {
            let (name, is_card, compute) = (way.name, way.is_card, &mut way.compute);
            block_on(async {
                lists::long_lists_in_many_pieces(name, is_card, compute, &shaders).await;
                lists::the_first_item_that_stops(name, is_card, compute, &shaders).await;
                lists::loops_may_be_long(name, is_card, compute, &shaders).await;
                lists::structures_go_there_and_back(name, is_card, compute, &shaders).await;
                lists::the_most_arguments(name, is_card, compute, &shaders).await;
            });
        }
    }
}
