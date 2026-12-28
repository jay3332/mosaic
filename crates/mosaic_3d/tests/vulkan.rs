//! The tests that need a graphics card, with the device for Vulkan.
#![cfg(all(
    feature = "gpu",
    not(any(target_arch = "wasm32", target_vendor = "apple"))
))]

#[path = "same.rs"]
mod same;

use std::io::{Write as _, stderr};

use mosaic_gpu::Gpu;

/// Says with what all of this was tested. This way it is seen for tests that pass, too.
#[test]
fn which_card() {
    let text = match Gpu::vulkan_through(|device| device) {
        Ok(gpu) => format!("{:?}", gpu.info()),
        Err(reason) => format!("nothing, because {reason}"),
    };
    let _ = writeln!(stderr(), "Vulkan is tested with {text}");
}

/// The file begins with a hash of all that `ci/spirv.py` made it of, which is itself and these texts.
#[test]
fn the_shaders_are_those_of_the_texts() {
    let texts = [
        include_str!("../../../ci/spirv.py"),
        include_str!("../src/gpu/scene.vert"),
        include_str!("../src/gpu/shade.glsl"),
        include_str!("../src/gpu/shadow.glsl"),
        include_str!("../src/gpu/scene.frag"),
        include_str!("../src/gpu/caster.vert"),
        include_str!("../src/gpu/caster.frag"),
        include_str!("../src/gpu/behind.vert"),
        include_str!("../src/gpu/behind.frag"),
    ];
    let bytes = texts.iter().flat_map(|text| text.bytes());
    let add = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325, add).to_le_bytes();
    assert!(
        include_bytes!("../src/gpu/packed.spv").starts_with(&hash),
        "ci/spirv.py has to run again, because a text or the program has changed"
    );
}
