//! The tests of the other files, with the device for Vulkan.
//!
//! `VK_ICD_FILENAMES` chooses the driver, and `VK_LAYER_PATH` says where the validation layer is. If it is there, everything that it says is a
//! failure.
#![cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
#![allow(clippy::duplicate_mod)]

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
use std::process::Command;

use mosaic_gpu::Gpu;
use mosaic_paint::{Color, Painter as _, Rect};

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

/// The driver of NVIDIA ruins the memory of a program that ends when it has used OpenGL and Vulkan is still open. Only another program can see that,
/// so this one starts itself again.
#[test]
fn programs_with_opengl_and_vulkan_end_well() {
    const NAME: &str = "programs_with_opengl_and_vulkan_end_well";
    const INSIDE: &str = "MOSAIC_TEST_INSIDE";
    if std::env::var_os(INSIDE).is_none() {
        let mut again = Command::new(std::env::current_exe().unwrap());
        let again = again.args([NAME, "--exact"]).env(INSIDE, "1");
        let ended = again.output().unwrap();
        let said = String::from_utf8_lossy(&ended.stderr);
        assert!(ended.status.success(), "{}: {said}", ended.status);
        return;
    }
    let both = [Gpu::offscreen(), Gpu::vulkan_through(|device| device)];
    for gpu in both.iter().flatten() {
        let all = Rect::new(0.0, 0.0, 9.0, 9.0);
        let color = Color::from_premultiplied(0xff30_60a0);
        let picture = gpu.picture(9, 9, |painter| painter.fill_rect(all, color));
        assert_eq!(picture.unwrap().pixels()[40], 0xff30_60a0);
    }
}
