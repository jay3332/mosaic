//! The tests of the other files, with the device for Vulkan.
//!
//! `VK_ICD_FILENAMES` chooses the driver, and `VK_LAYER_PATH` says where the validation layer is. If it is there, everything that it says is a
//! failure.
#![cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
#![allow(clippy::duplicate_mod, clippy::module_inception)]

#[path = "device.rs"]
mod device;
#[path = "frames.rs"]
mod frames;
#[path = "limits.rs"]
mod limits;
#[path = "pictures.rs"]
mod pictures;
#[path = "programs.rs"]
mod programs;
#[path = "sessions.rs"]
mod sessions;
#[path = "torture.rs"]
mod torture;

use std::io::{Write as _, stderr};

use mosaic_gpu::Gpu;

/// Says with what all of this was tested. This way it is seen for tests that pass, too.
#[test]
fn which_card() {
    let text = match Gpu::vulkan_through(|device| device) {
        Ok(gpu) => format!("{:?}", gpu.info()),
        Err(reason) => format!("nothing, because {reason}"),
    };
    let layer = if mosaic_vulkan::check::is_on() {
        "with the validation layer"
    } else {
        "without the validation layer"
    };
    let _ = writeln!(stderr(), "Vulkan is tested with {text} {layer}");
}
