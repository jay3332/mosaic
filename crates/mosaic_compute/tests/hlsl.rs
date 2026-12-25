//! Runs the text that `mosaic_shader` writes for HLSL on graphics cards, and compares with the interpreter.
//!
//! `dxc`, the compiler of Direct3D, also makes SPIR-V, so Vulkan runs what it has read. It is part of the SDK of Vulkan, and `DXC` says where it is if
//! the system doesn't find it. Nothing in Mosaic uses HLSL yet, so every function gets a shader here that calls it for each item.

mod common;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use common::orders::{Way, cards};
use common::shader::random::{random_cases, seeds};
use common::shader::{Case, Judge, call, cases, size};
use common::{Order, Outcome, block_on, run};
use mosaic_compute::Shader;
use mosaic_ir::Program;
use mosaic_shader::{Language, Module, translate};

/// The compiler, and a folder for what it reads and writes, which goes away with this.
struct Compiler {
    name: OsString,
    folder: PathBuf,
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
        Some(Self { name, folder })
    }

    fn compile(&self, name: &str, text: &str) -> Vec<u32> {
        let [from, to] = ["kernel.hlsl", "kernel.spv"].map(|name| self.folder.join(name));
        std::fs::write(&from, text).expect("there is room");
        let done = Command::new(&self.name)
            // Numbers with a point follow their standard. Vulkan 1.1 can't be asked for that without an extension, which this compiler forgets.
            .args(["-spirv", "-fspv-target-env=vulkan1.2", "-Gis"])
            // It warns where a type isn't clear, and then often takes another one than C does.
            .arg("-WX")
            .args(["-T", "cs_6_0", "-E", "mo_main", "-Fo"])
            .args([&to, &from])
            .output()
            .expect("it was there");
        let problems = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{name}: {problems}\n{text}");
        let bytes = std::fs::read(&to).expect("it was written");
        let (words, _) = bytes.as_chunks();
        words.iter().map(|word| u32::from_le_bytes(*word)).collect()
    }
}

impl Drop for Compiler {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A shader that calls the only function of a module for every item. The first word of a result says whether it stopped.
fn text(module: &Module, columns: usize, results: usize) -> String {
    let read = |k: usize| format!("mo_l0[row * {columns}u + {k}u]");
    let write = |k: usize, word: &str| format!("mo_o[row * {results}u + {k}u] = {word};\n");
    let body = Language::Hlsl.spell(&call(module, 0, &read, &write));
    let functions = &module.text;
    format!(
        "{functions}
[[vk::binding(0)]] cbuffer mo_numbers {{ uint4 mo_c; }};
[[vk::binding(2)]] RWStructuredBuffer<uint> mo_o;
[[vk::binding(3)]] StructuredBuffer<uint> mo_l0;
[numthreads(64, 1, 1)] void mo_main(uint3 mo_g : SV_DispatchThreadID) {{
if (mo_g.x >= mo_c.y) {{ return; }}
uint row = mo_c.x + mo_g.x;
{body}}}"
    )
}

/// Runs all of these functions on every card with Vulkan.
fn compare(compiler: &Compiler, ways: &mut [Way], program: &Program, cases: &[Case]) {
    let made = cases.iter().map(|case| {
        let module = translate(program, &[case.func], Language::Hlsl).expect("it could be");
        // An item without any words is none.
        let columns = case.kinds.len().max(1);
        let results = 1 + size(&module.functions[0].result);
        let mut words = case.inputs.concat();
        words.resize(columns * case.inputs.len(), 0);
        let spirv = compiler.compile(&case.name, &text(&module, columns, results));
        let shader = Shader {
            spirv: spirv.into(),
            lists: vec![columns].into(),
            ..Shader::none(results)
        };
        let order = Order {
            shader,
            args: vec![(Some(columns), words)],
            stops: None,
        };
        (case, module, order)
    });
    let made: Vec<_> = made.collect();
    for way in ways {
        let mut judge = Judge {
            language: "HLSL",
            ..way.judge()
        };
        println!("with {:?}", way.compute.card_name());
        for (case, module, order) in &made {
            if !way.can_run(case) {
                continue;
            }
            block_on(async {
                match run(&mut way.compute, order).await {
                    Outcome::Words(words) => judge.compare(case, module, 0, &words),
                    other => judge.problems.push(format!("{}: {other:?}", case.name)),
                }
            });
        }
        judge.finish();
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
        let (program, cases) = cases();
        compare(&compiler, &mut with_vulkan(), &program, &cases);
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
        }
    }
}
