//! Comparing pictures with those of the software renderer.

#[path = "../../../../ci/left_out.rs"]
mod left_out;

pub use left_out::left_out;

use mosaic_gpu::{Device, Gpu};
use mosaic_paint::Pixmap;

/// How far a picture is from what it should be.
#[derive(Clone, Copy, Debug, Default)]
pub struct Difference {
    /// Mean of the differences of all channels, in steps of 1/255.
    pub mean: f64,
    /// The largest difference.
    pub worst: u32,
    /// The largest difference where the right picture has no edge.
    pub flat: u32,
    /// Where that is.
    pub at: (u32, u32),
}

/// Memory of this process, in kilobytes, where that is known.
#[allow(dead_code)]
pub fn resident() -> usize {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = text.lines().find_map(|l| l.strip_prefix("VmRSS:"));
    let number = line.and_then(|l| l.split_whitespace().next()?.parse().ok());
    number.unwrap_or_default()
}

fn far(a: u32, b: u32) -> u32 {
    let pairs = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
    pairs
        .map(|(a, b)| u32::from(a.abs_diff(b)))
        .max()
        .unwrap_or(0)
}

/// Compares two pictures of the same size. The first one is right.
pub fn compare(right: &Pixmap, other: &Pixmap) -> Difference {
    let (width, height) = (right.width(), right.height());
    assert_eq!((width, height), (other.width(), other.height()));
    let mut out = Difference::default();
    let mut sum = 0;
    for y in 0..height {
        for x in 0..width {
            let (a, b) = (right.get(x as i32, y as i32), other.get(x as i32, y as i32));
            let pairs = a.to_le_bytes().into_iter().zip(b.to_le_bytes());
            sum += pairs.map(|(a, b)| u64::from(a.abs_diff(b))).sum::<u64>();
            let d = far(a, b);
            out.worst = out.worst.max(d);
            if d > out.flat {
                // An edge is where neighbors differ a lot.
                let steep = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (x, y) = (x as i32 + dx, y as i32 + dy);
                        let inside = x >= 0 && y >= 0 && x < width as i32 && y < height as i32;
                        inside && far(a, right.get(x, y)) > 24
                    })
                });
                if !steep {
                    (out.flat, out.at) = (d, (x, y));
                }
            }
        }
    }
    out.mean = sum as f64 / f64::from(width * height * 4);
    out
}

/// Whether this program tests the device for Vulkan. `tests/vulkan.rs` has the others in it.
pub fn is_vulkan() -> bool {
    env!("CARGO_CRATE_NAME") == "vulkan"
}

/// The driver to test, which may be one that is only software.
pub fn gpu() -> Option<Gpu> {
    through(|device| device)
}

/// The same with something around the device.
pub fn through(wrap: impl FnOnce(Box<dyn Device>) -> Box<dyn Device>) -> Option<Gpu> {
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    let made = if is_vulkan() {
        Gpu::vulkan_through(wrap)
    } else {
        Gpu::offscreen_through(wrap)
    };
    #[cfg(any(target_arch = "wasm32", target_vendor = "apple"))]
    let made = Gpu::offscreen_through(wrap);
    made.inspect_err(|reason| left_out(reason)).ok()
}
