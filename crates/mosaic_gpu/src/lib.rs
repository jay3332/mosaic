//! Paints with a graphics processor what `mosaic_paint` paints without one.
//!
//! [`Renderer::paint`] gives a [`Canvas`], which is a [`Painter`](mosaic_paint::Painter) like that of the software
//! renderer. It only writes down what to paint. [`Renderer::finish`] then sends that to a [`Device`] in as few pieces as
//! possible: nearly everything is an instance of one rectangle, with a shader that computes shapes, gradients, clips and
//! shadows, so a usual window takes one or two draw calls.
//!
//! The software renderer defines what is right. The pictures of this one differ from it only in the last bits and along
//! edges.

mod atlas;
mod blur;
mod canvas;
mod damage;
pub mod device;
#[cfg(test)]
mod fake;
#[cfg(not(target_vendor = "apple"))]
mod gl;
#[cfg(test)]
#[path = "../../../ci/left_out.rs"]
mod left_out;
mod map;
#[cfg(target_vendor = "apple")]
mod metal;
#[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
mod names;
mod programs;
mod record;
mod renderer;
mod sheet;
mod slots;
mod tiles;
#[cfg(all(
    feature = "vulkan",
    not(any(target_arch = "wasm32", target_vendor = "apple"))
))]
mod vulkan;
pub mod window;

pub use canvas::Canvas;
pub use device::{Device, Info, Load, Target};
#[cfg(not(target_vendor = "apple"))]
pub use gl::Gl;
pub use mosaic_paint;
pub use programs::{SHADERS, Shaders};
pub use renderer::{Renderer, Stats};
pub use window::{Gpu, Lost, Window};
#[cfg(not(target_arch = "wasm32"))]
pub use window::{Prepared, Server};
