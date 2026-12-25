//! Runs functions on the graphics card with Metal, and compares them with the interpreter.
//!
//! Every dispatch is small, and loops of shaders end, because the graphics card also draws the screen.
#![cfg(target_os = "macos")]

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use std::ffi::c_void;
use std::fmt::Write;
use std::ptr::NonNull;

use common::pictures::{HEIGHT, Picture, WIDTH, pictures};
use common::random::{random_cases, seeds};
use common::rounds::random_loops;
use common::{Case, Judge, translated};
use left_out::left_out;
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::NSString;
use objc2_metal::{
    MTLBuffer, MTLClearColor, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLCommandQueue, MTLCompileOptions, MTLComputeCommandEncoder, MTLCreateSystemDefaultDevice,
    MTLDevice, MTLLibrary, MTLLoadAction, MTLOrigin, MTLPixelFormat, MTLPrimitiveType, MTLRegion,
    MTLRenderCommandEncoder, MTLRenderPassDescriptor, MTLRenderPipelineDescriptor,
    MTLResourceOptions, MTLSize, MTLStorageMode, MTLStoreAction, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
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
        left_out("there is no graphics card");
        return None;
    };
    let module = translated(program, cases, Language::Metal);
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
    let mut judge = Judge::new(if fast { "Metal, fast" } else { "Metal" }, !fast);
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

#[test]
fn random_functions_do_the_same() {
    for seed in seeds() {
        let (program, cases) = random_cases(seed, 60, true);
        if let Some(judge) = compare(&program, &cases, false) {
            println!("seed {seed}");
            judge.finish();
        }
    }
}

#[test]
fn loops_stop_after_so_many_rounds() {
    for seed in seeds() {
        let (program, cases) = random_loops(seed, 60);
        if let Some(judge) = compare(&program, &cases, false) {
            println!("seed {seed}");
            judge.finish();
        }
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

/// The text that `mosaic_gpu` puts before shaders.
const COMMON: &str = "#include <metal_stdlib>
using namespace metal;
struct Numbers{float4 target;float4 u[16];float4 place(float2 p)constant{return float4(p.x*target.x-1.,1.-p.y*target.y,0.,1.);}};
";

#[test]
fn functions_paint_rectangles() {
    let Some(device) = device() else {
        left_out("there is no graphics card");
        return;
    };
    for picture in pictures() {
        paint(&device, &picture);
    }
}

fn paint(device: &Device, picture: &Picture) {
    let text = COMMON.to_owned() + &picture.pixel.metal;
    let options = MTLCompileOptions::new();
    #[allow(deprecated)]
    options.setFastMathEnabled(false);
    let library = device
        .newLibraryWithSource_options_error(&NSString::from_str(&text), Some(&options))
        .unwrap_or_else(|error| panic!("{}\n{text}", error.localizedDescription()));
    let function = |name| library.newFunctionWithName(&NSString::from_str(name));
    let descriptor = MTLRenderPipelineDescriptor::new();
    descriptor.setVertexFunction(function("vertex_main").as_deref());
    descriptor.setFragmentFunction(function("fragment_main").as_deref());
    // SAFETY: every pipeline has the first attachment.
    let color = unsafe { descriptor.colorAttachments().objectAtIndexedSubscript(0) };
    color.setPixelFormat(MTLPixelFormat::RGBA8Unorm);
    let pipeline = device
        .newRenderPipelineStateWithDescriptor_error(&descriptor)
        .unwrap_or_else(|error| panic!("{}", error.localizedDescription()));
    let queue = device.newCommandQueue().expect("a queue");
    let behind = picture.behind.as_ref().map(|behind| {
        // SAFETY: a size of more than 0 for a format that can be read.
        let texture = unsafe {
            let info =
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::RGBA8Unorm,
                    behind.width,
                    behind.height,
                    false,
                );
            info.setStorageMode(MTLStorageMode::Shared);
            device
                .newTextureWithDescriptor(&info)
                .expect("there is memory")
        };
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: behind.width,
                height: behind.height,
                depth: 1,
            },
        };
        assert_eq!(behind.bytes.len(), behind.width * behind.height * 4);
        // SAFETY: there are as many bytes as the region has.
        unsafe {
            texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
                region,
                0,
                NonNull::from(behind.bytes.as_slice()).cast(),
                behind.width * 4,
            );
        }
        texture
    });
    for (i, draw) in picture.draws.iter().enumerate() {
        // SAFETY: a size of more than 0 for a format that can be painted on.
        let texture = unsafe {
            let info =
                MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                    MTLPixelFormat::RGBA8Unorm,
                    WIDTH,
                    HEIGHT,
                    false,
                );
            info.setUsage(MTLTextureUsage::RenderTarget);
            info.setStorageMode(MTLStorageMode::Shared);
            device
                .newTextureWithDescriptor(&info)
                .expect("there is memory")
        };
        // SAFETY: it has no requirements.
        let pass = unsafe { MTLRenderPassDescriptor::new() };
        // SAFETY: every pass has the first attachment.
        let target = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        target.setTexture(Some(&texture));
        target.setLoadAction(MTLLoadAction::Clear);
        target.setClearColor(MTLClearColor {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 0.0,
        });
        target.setStoreAction(MTLStoreAction::Store);
        let (width, height) = (WIDTH as f32, HEIGHT as f32);
        let mut numbers = vec![[2.0 / width, 2.0 / height, width, height]];
        numbers.extend(&draw.numbers);
        numbers.resize(17, [0.0; 4]);
        let words: Vec<_> = numbers.as_flattened().iter().map(|x| x.to_bits()).collect();
        let numbers = buffer(device, &words);
        let commands = queue.commandBuffer().expect("a command buffer");
        let encoder = commands
            .renderCommandEncoderWithDescriptor(&pass)
            .expect("an encoder");
        encoder.setRenderPipelineState(&pipeline);
        // SAFETY: the shaders read `Numbers` from this buffer, which is that large, and make four vertices themselves.
        unsafe {
            encoder.setVertexBuffer_offset_atIndex(Some(&numbers), 0, 0);
            encoder.setFragmentBuffer_offset_atIndex(Some(&numbers), 0, 0);
            encoder.setFragmentTexture_atIndex(behind.as_deref(), 0);
            encoder.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::TriangleStrip, 0, 4);
        }
        encoder.endEncoding();
        commands.commit();
        // SAFETY: it was committed.
        unsafe { commands.waitUntilCompleted() };
        assert_eq!(commands.status(), MTLCommandBufferStatus::Completed);
        let mut found = vec![0u8; WIDTH * HEIGHT * 4];
        let region = MTLRegion {
            origin: MTLOrigin { x: 0, y: 0, z: 0 },
            size: MTLSize {
                width: WIDTH,
                height: HEIGHT,
                depth: 1,
            },
        };
        // SAFETY: there is room for every row of the region.
        unsafe {
            texture.getBytes_bytesPerRow_fromRegion_mipmapLevel(
                NonNull::from(found.as_mut_slice()).cast(),
                WIDTH * 4,
                region,
                0,
            );
        }
        draw.compare(&format!("Metal, {} {i}", picture.name), &found);
    }
}
