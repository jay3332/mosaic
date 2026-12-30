//! Scenes in space.
#![forbid(unsafe_code)]

// Tests share scenes that are made with what is public.
#[cfg(test)]
extern crate self as mosaic_3d;

mod environment;
mod error;
mod frame;
#[cfg(feature = "gltf")]
mod gltf;
#[cfg(feature = "gpu")]
mod gpu;
mod hit;
mod light;
mod line;
mod material;
pub mod math;
mod mesh;
mod model;
mod outline;
mod paint;
mod particles;
mod raster;
mod scene;
mod shade;
mod shadow;
mod shapes;
mod surface;
mod texture;
mod threads;
mod view;

pub use environment::{Environment, Panorama};
pub use error::Error;
#[cfg(feature = "gltf")]
pub use gltf::About;
#[cfg(feature = "gpu")]
pub use gpu::{GpuPainter, Stats};
pub use hit::Ray;
pub use light::{Light, Shape};
pub use line::Line;
pub use material::{Cover, Material};
pub use math::{Bounds, Matrix, Place, Turn, Vec3, vec3};
pub use mesh::{Bones, Form, Mesh, Parts, Vertex};
pub use model::{Between, Change, Channel, Clip, Model, Node, Part, Playing, Skin, Stand};
pub use paint::Painter;
pub use particles::{Bearing, Particles, Source};
pub use scene::{Hit, Id, Many, Scene, Thing};
pub use texture::{Edge, Laid, Look, Picture, Pictures, Texture, Textures};
pub use view::{Background, Camera, Lens, Quality, View};
