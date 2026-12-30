//! Scenes in space for web pages.
//!
//! On a page, things are elements like all others, so whatever makes, changes and removes elements does so with them. This is
//! all that elements can't do: it keeps where things are, moves them, paints them, and says which one is at a point. A page
//! loads it when the first scene comes into sight. `runtime/src/scene.js` in `mosaic_js` is the other side.
//!
//! [`Stage`] is the same everywhere, and `page` is what a page calls.

mod moving;
mod numbers;
#[cfg(target_arch = "wasm32")]
mod page;
#[cfg(target_arch = "wasm32")]
mod paint;
mod stage;

pub use stage::Stage;
