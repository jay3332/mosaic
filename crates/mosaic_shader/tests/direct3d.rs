//! Compiles functions and kernels in HLSL with the compiler that Windows has, runs them with Direct3D 11, and compares them with the interpreter.
//!
//! Without a graphics card, software of Windows does its work, which is called WARP. `dxc` and Vulkan are in `mosaic_compute`.
#![cfg(windows)]

mod common;

use std::collections::BTreeMap;
use std::time::Instant;

use common::entries;
use common::kernels::{self, Given, Kernels};
use common::random::{random_cases, seeds};
use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{
    D3DCOMPILE_IEEE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILE_WARNINGS_ARE_ERRORS,
    D3DCompile,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_UNORDERED_ACCESS,
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_FLAG, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_BUFFER_STRUCTURED, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
};
use windows::core::{PCSTR, s};

/// `/Gis`, without which the compiler assumes that no number is NaN and may change the order of arithmetic.
const ALWAYS: u32 = D3DCOMPILE_IEEE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3;

/// The bytes of a program for shader model 5.0, or what the compiler says about the text.
fn compile(text: &str, flags: u32) -> Result<Vec<u8>, String> {
    let bytes = |blob: ID3DBlob| {
        // SAFETY: that is how long it is.
        let bytes = unsafe {
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
        };
        bytes.to_vec()
    };
    let (mut code, mut says) = (None, None);
    // SAFETY: the text is as long as it says, and both results are there until the end.
    let done = unsafe {
        D3DCompile(
            text.as_ptr().cast(),
            text.len(),
            PCSTR::null(),
            None,
            None,
            s!("mo_main"),
            s!("cs_5_0"),
            flags,
            0,
            &raw mut code,
            Some(&raw mut says),
        )
    };
    match (done, code) {
        (Ok(()), Some(code)) => Ok(bytes(code)),
        (done, _) => {
            let says = says.map(bytes).unwrap_or_default();
            Err(format!("{done:?} {}", String::from_utf8_lossy(&says)))
        }
    }
}

/// A graphics card, or what does its work.
struct Card {
    name: &'static str,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

impl Card {
    fn all() -> Vec<Self> {
        let ways = [
            ("a graphics card", D3D_DRIVER_TYPE_HARDWARE),
            ("WARP", D3D_DRIVER_TYPE_WARP),
        ];
        let made = ways.map(|(name, kind)| {
            let (mut device, mut context) = (None, None);
            // SAFETY: everything that is written to is there until the end.
            let made = unsafe {
                D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    Some(&[D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                    Some(&raw mut device),
                    None,
                    Some(&raw mut context),
                )
            };
            println!("Direct3D with {name}: {made:?}");
            made.ok()?;
            Some(Self {
                name,
                device: device?,
                context: context?,
            })
        });
        let made: Vec<_> = made.into_iter().flatten().collect();
        assert!(!made.is_empty(), "every Windows has WARP");
        made
    }

    /// A buffer with these words. If it isn't the one with the numbers for all items, shaders see a structure in each word.
    fn buffer(&self, words: &[u32], is_numbers: bool) -> ID3D11Buffer {
        let bind = if is_numbers {
            D3D11_BIND_CONSTANT_BUFFER.0
        } else {
            D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0
        };
        let misc = if is_numbers {
            0
        } else {
            D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0
        };
        let about = D3D11_BUFFER_DESC {
            ByteWidth: size_of_val(words) as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind as u32,
            CPUAccessFlags: 0,
            MiscFlags: misc as u32,
            StructureByteStride: 4,
        };
        let data = D3D11_SUBRESOURCE_DATA {
            pSysMem: words.as_ptr().cast(),
            ..Default::default()
        };
        let mut made = None;
        // SAFETY: it copies the words, whose size it knows.
        unsafe {
            self.device
                .CreateBuffer(&about, Some(&raw const data), Some(&raw mut made))
        }
        .expect("a buffer");
        made.expect("it was made")
    }

    /// The words in a buffer.
    fn read(&self, from: &ID3D11Buffer) -> Vec<u32> {
        let mut about = D3D11_BUFFER_DESC::default();
        let mut here = None;
        // SAFETY: the new buffer is as large as the other one, and the memory is there until `Unmap`.
        unsafe {
            from.GetDesc(&raw mut about);
            let size = about.ByteWidth as usize;
            about = D3D11_BUFFER_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..about
            };
            self.device
                .CreateBuffer(&about, None, Some(&raw mut here))
                .expect("a buffer");
            let here = here.expect("it was made");
            self.context.CopyResource(&here, from);
            let mut memory = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&here, 0, D3D11_MAP_READ, 0, Some(&raw mut memory))
                .expect("the device is still there");
            let words = std::slice::from_raw_parts(memory.pData.cast::<u32>(), size / 4).to_vec();
            self.context.Unmap(&here, 0);
            words
        }
    }

    /// Runs a program for so many items: the numbers are in `b0`, what it writes in `u0` and `u1`, and lists in `t0` and so on.
    fn run(&self, code: &[u8], count: usize, given: &[Given]) -> Vec<Vec<u32>> {
        let (mut results, mut lists) = (Vec::new(), Vec::new());
        // SAFETY: everything belongs to this device, and stays until the program has run and its results are here.
        unsafe {
            let mut program = None;
            self.device
                .CreateComputeShader(code, None, Some(&raw mut program))
                .expect("a program");
            for given in given {
                match given {
                    Given::Value(words) => {
                        let numbers = Some(self.buffer(words, true));
                        self.context.CSSetConstantBuffers(0, Some(&[numbers]));
                    }
                    Given::Room(count, value) => {
                        let room = self.buffer(&vec![*value; *count], false);
                        let mut view = None;
                        self.device
                            .CreateUnorderedAccessView(&room, None, Some(&raw mut view))
                            .expect("a view");
                        results.push((room, view));
                    }
                    Given::Words(words) => {
                        // There are no buffers without a size.
                        let words = if words.is_empty() { &[0] } else { *words };
                        let mut view = None;
                        self.device
                            .CreateShaderResourceView(
                                &self.buffer(words, false),
                                None,
                                Some(&raw mut view),
                            )
                            .expect("a view");
                        lists.push(view);
                    }
                }
            }
            let views: Vec<_> = results.iter().map(|(_, view)| view.clone()).collect();
            self.context.CSSetShaderResources(0, Some(&lists));
            self.context.CSSetUnorderedAccessViews(
                0,
                views.len() as u32,
                Some(views.as_ptr()),
                None,
            );
            self.context.CSSetShader(program.as_ref(), None);
            self.context.Dispatch(count.div_ceil(64) as u32, 1, 1);
        }
        results.iter().map(|(room, _)| self.read(room)).collect()
    }
}

/// What the compiler said, by kind.
#[derive(Default)]
struct Says {
    all: BTreeMap<String, (usize, String)>,
    slowest: Vec<(f64, String)>,
}

impl Says {
    /// The program for a text, with what the compiler warned about noted.
    fn compile(&mut self, name: &str, text: &str) -> Option<Vec<u8>> {
        let start = Instant::now();
        let strict = compile(text, ALWAYS | D3DCOMPILE_WARNINGS_ARE_ERRORS);
        self.slowest
            .push((start.elapsed().as_secs_f64() * 1000.0, name.into()));
        let says = match strict {
            Ok(code) => return Some(code),
            Err(says) => says,
        };
        for line in says.lines().filter(|line| line.contains(" X")) {
            let kind = line.split(": ").nth(1).unwrap_or(line);
            let place = line
                .split(['(', ',', ')'])
                .nth(1)
                .and_then(|n| n.parse::<usize>().ok());
            let source = place.and_then(|n| text.lines().nth(n - 1)).unwrap_or("");
            let one = self
                .all
                .entry(kind.into())
                .or_insert_with(|| (0, format!("{name}: {line}\n    {source}")));
            one.0 += 1;
        }
        compile(text, ALWAYS)
            .inspect_err(|error| {
                self.all
                    .insert(format!("error in {name}"), (1, error.clone()));
            })
            .ok()
    }

    fn finish(mut self) {
        self.slowest.sort_by(|a, b| b.0.total_cmp(&a.0));
        let all: f64 = self.slowest.iter().map(|(ms, _)| ms).sum();
        println!(
            "{} texts in {all:.0} ms, the slowest: {:.0?}",
            self.slowest.len(),
            &self.slowest[..self.slowest.len().min(12)]
        );
        for (kind, (count, example)) in &self.all {
            println!("{kind}: {count} times, {example}");
        }
        assert!(self.all.is_empty(), "the compiler complains");
    }
}

fn functions(cards: &[Card], program: &Program, cases: &[Case]) {
    let mut says = Says::default();
    let mut judges: Vec<_> = cards
        .iter()
        .map(|_| Judge::new("HLSL with Direct3D", true))
        .collect();
    for case in cases {
        let module = translate(program, &[case.func], Language::Hlsl).expect("it could be");
        let columns = case.kinds.len().max(1);
        let rows = case.inputs.len();
        let results = entries::results(&module, 0);
        let mut input = case.inputs.concat();
        input.resize(columns * rows, 0);
        let Some(code) = says.compile(&case.name, &entries::hlsl(&module, columns)) else {
            continue;
        };
        let given = [
            Given::Value(&[0, rows as u32, 0, 0]),
            Given::Room(1, u32::MAX),
            Given::Room(rows * results, 0xdead_beef),
            Given::Words(&input),
        ];
        for (card, judge) in cards.iter().zip(&mut judges) {
            let words = card.run(&code, rows, &given);
            judge.compare(case, &module, 0, &words[1]);
        }
    }
    let problems = judges.iter().zip(cards).flat_map(|(judge, card)| {
        println!("{}: {:.1?}", card.name, judge.worst);
        judge.problems.clone()
    });
    let problems: Vec<_> = problems.collect();
    println!("{}", problems.join("\n"));
    says.finish();
    judges.into_iter().for_each(Judge::finish);
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = common::cases();
    functions(&Card::all(), &program, &cases);
}

#[test]
fn edges_do_the_same() {
    let (program, cases) = common::cases_at_the_edges();
    functions(&Card::all(), &program, &cases);
}

#[test]
fn random_functions_do_the_same() {
    let cards = Card::all();
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, true);
        functions(&cards, &program, &cases);
    }
}

fn whole(kernels: fn() -> Kernels) {
    let kernels = kernels();
    let mut says = Says::default();
    let codes: Vec<_> = kernels
        .kernels
        .iter()
        .enumerate()
        .map(|(i, kernel)| says.compile(&format!("kernel {i}"), &kernel.hlsl))
        .collect();
    if codes.iter().any(Option::is_none) {
        says.finish();
        return;
    }
    for card in Card::all() {
        println!("{}", card.name);
        kernels.check("HLSL with Direct3D", &|i, count, given| {
            card.run(codes[i].as_ref().expect("it is there"), count, given)
        });
    }
    says.finish();
}

#[test]
fn kernels_do_the_same() {
    whole(kernels::every);
}

#[test]
fn kernels_with_whole_lists_do_the_same() {
    whole(kernels::whole);
}

#[test]
fn kernels_of_long_lists_do_the_same() {
    whole(kernels::lists);
}
