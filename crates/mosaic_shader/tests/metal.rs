//! Runs functions on the graphics card with Metal, and compares them with the interpreter.
//!
//! Every dispatch is small, and loops of shaders end, because the graphics card also draws the screen.
#![cfg(target_os = "macos")]

mod common;

use std::ffi::c_void;
use std::fmt::Write;
use std::ptr::NonNull;

use common::{Case, Judge};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBuffer, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder, MTLCommandQueue,
    MTLCompileOptions, MTLComputeCommandEncoder, MTLCreateSystemDefaultDevice, MTLDevice,
    MTLLibrary, MTLResourceOptions, MTLSize,
};

// `MTLCreateSystemDefaultDevice` needs it.
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {}

type Device = Retained<ProtocolObject<dyn MTLDevice>>;

fn device() -> Option<Device> {
    // SAFETY: gives a new reference or nothing.
    unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }
}

fn buffer(device: &Device, words: &[u32]) -> Retained<ProtocolObject<dyn MTLBuffer>> {
    let bytes = NonNull::from(words).cast::<c_void>();
    // SAFETY: the bytes are copied, and there are so many.
    unsafe {
        device.newBufferWithBytes_length_options(
            bytes,
            size_of_val(words),
            MTLResourceOptions::MTLResourceStorageModeShared,
        )
    }
    .expect("there is memory")
}

/// Runs all cases and compares them. With `fast`, the compiler may change arithmetic, but not that of integers.
fn compare(program: &Program, cases: &[Case], fast: bool) -> Option<Judge> {
    let Some(device) = device() else {
        println!("there is no graphics card");
        return None;
    };
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    let module = translate(program, &funcs, Language::Metal).expect("every one could be");
    let mut text = String::from("#include <metal_stdlib>\nusing namespace metal;\n") + &module.text;
    for (i, case) in cases.iter().enumerate() {
        let (columns, results) = (
            case.inputs[0].len(),
            1 + common::size(&module.functions[i].result),
        );
        let body = common::call(
            &module,
            i,
            &|k| format!("input[row * {columns}u + {k}u]"),
            &|k, word| format!("output[row * {results}u + {k}u] = {word};\n"),
        );
        writeln!(
            text,
            "kernel void main{i}(device const uint* input [[buffer(0)]], device uint* output [[buffer(1)]], uint row [[thread_position_in_grid]]) {{\nmo_Run run;\n{}}}",
            Language::Metal.spell(&body)
        )
        .unwrap();
    }
    let options = MTLCompileOptions::new();
    #[allow(deprecated)]
    options.setFastMathEnabled(fast);
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(&text), Some(&options))
        .unwrap_or_else(|error| panic!("{}", error.localizedDescription()));
    let queue = device.newCommandQueue().expect("a queue");
    let mut judge = Judge::new(if fast { "Metal, fast" } else { "Metal" }, 6.0, !fast);
    for (i, case) in cases.iter().enumerate() {
        let function = library
            .newFunctionWithName(&NSString::from_str(&format!("main{i}")))
            .expect("it is there");
        let pipeline = device
            .newComputePipelineStateWithFunction_error(&function)
            .unwrap_or_else(|error| panic!("{}: {}", case.name, error.localizedDescription()));
        let mut words = case.inputs.concat();
        words.push(0);
        let count = case.inputs.len() * (1 + common::size(&module.functions[i].result));
        let (input, output) = (
            buffer(&device, &words),
            buffer(&device, &vec![0xdead_beef; count]),
        );
        let commands = queue.commandBuffer().expect("a command buffer");
        let encoder = commands.computeCommandEncoder().expect("an encoder");
        encoder.setComputePipelineState(&pipeline);
        // SAFETY: the kernel has these buffers and stays inside of them.
        unsafe {
            encoder.setBuffer_offset_atIndex(Some(&input), 0, 0);
            encoder.setBuffer_offset_atIndex(Some(&output), 0, 1);
        }
        let one = |width| MTLSize {
            width,
            height: 1,
            depth: 1,
        };
        encoder.dispatchThreads_threadsPerThreadgroup(one(case.inputs.len()), one(32));
        encoder.endEncoding();
        commands.commit();
        // SAFETY: it was committed.
        unsafe { commands.waitUntilCompleted() };
        assert_eq!(
            commands.status(),
            MTLCommandBufferStatus::Completed,
            "{}",
            case.name
        );
        // SAFETY: the buffer has so many words, and nothing writes to it any more.
        let words =
            unsafe { std::slice::from_raw_parts(output.contents().cast::<u32>().as_ptr(), count) };
        judge.compare(case, &module, i, words);
    }
    Some(judge)
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = common::cases();
    if let Some(judge) = compare(&program, &cases, false) {
        judge.finish();
    }
}

/// Integers may not depend on the compiler's settings, and neither may anything that can stop.
#[test]
fn fast_math_changes_no_integers() {
    let (program, mut cases) = common::cases();
    cases.retain(|case| {
        let module = translate(&program, &[case.func], Language::Metal).expect("it could be");
        let function = &module.functions[0];
        let mut types = function
            .params
            .iter()
            .chain([&function.result])
            .flat_map(common::kinds);
        !types.any(|ty| matches!(ty, mosaic_shader::Type::Float))
    });
    if let Some(judge) = compare(&program, &cases, true) {
        judge.finish();
    }
}
