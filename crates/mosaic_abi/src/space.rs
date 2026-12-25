//! Who keeps the things in space.
//!
//! The scene knows them only by this trait, and gets one when the program shows a [`NodeKind::SceneView`]. So a program
//! without one has no renderer in it.

use crate::{NodeKind, PropId};

/// Keeps the things in all scenes of a window, finds out how much room they take, and paints them.
///
/// Scenes and things have numbers, which [`Self::add`] gives out. A number that isn't there has no effect.
pub trait Space {
    /// A new scene or thing, with nothing in it and in nothing.
    fn add(&mut self, kind: NodeKind) -> u32;
    /// Takes away one, but not what is in it.
    fn remove(&mut self, number: u32);
    /// Says what is in a scene or a thing, in this order.
    fn arrange(&mut self, around: u32, inside: &[u32]);
    /// Says everything about one: all properties with their numbers. Those that aren't in the list have their defaults.
    fn describe(&mut self, number: u32, values: &[(PropId, &[f32])]);
    /// How much room the things in a scene take.
    fn around(&mut self, scene: u32) -> Around;
    /// Paints a scene into rows of `shot.width` pixels, each `0xAABBGGRR` with the colors multiplied by the opacity.
    fn paint(&mut self, scene: u32, shot: &Shot, to: &mut [u32]);
}

/// An upright cylinder that has all things of a scene in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Around {
    /// The middle of it: x, y and z.
    pub middle: [f32; 3],
    /// From its axis to its side.
    pub radius: f32,
    /// From its lower end to the upper one.
    pub height: f32,
}

/// What a picture of a scene is like, in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    /// Pixels per row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// The part that the camera looks at: where it begins from the left and from the top, its width and its height. The
    /// picture shows what is around it too.
    pub room: [u32; 4],
}
