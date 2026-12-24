//! Scenes in space.
#![forbid(unsafe_code)]

mod environment;
mod error;
mod hit;
mod material;
pub mod math;
mod mesh;
mod shade;
mod shapes;
mod texture;

pub use environment::{Environment, Panorama};
pub use error::Error;
pub use hit::Ray;
pub use material::{Cover, Material};
pub use math::{Bounds, Matrix, Place, Turn, Vec3, vec3};
pub use mesh::{Bones, Form, Mesh, Parts, Vertex};
pub use texture::{Laid, Look, Picture, Pictures, Texture, Textures};
