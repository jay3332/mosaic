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
    /// Puts a picture on a mesh, whose colors are multiplied with those of its material, or takes it away.
    fn cover(&mut self, number: u32, picture: Option<Pixels<'_>>) {
        let _ = (number, picture);
    }
    /// Gives a figure the file of its model, or takes it away. The model can come later than this.
    fn load(&mut self, number: u32, file: Option<File<'_>>) {
        let _ = (number, file);
    }
    /// Says what time it is, in seconds, for the clip that a figure plays. Until the first time, it stands at its beginning.
    fn play(&mut self, number: u32, now: f64) {
        let _ = (number, now);
    }
    /// Calls `add` for the numbers that move on the way between two values of a property. Each one that this doesn't mention is at once what it
    /// is in the end.
    fn between(
        &self,
        kind: NodeKind,
        prop: PropId,
        from: &[f32],
        to: &[f32],
        add: &mut dyn FnMut(Between),
    );
    /// How much room the things in a scene take.
    fn around(&mut self, scene: u32) -> Around;
    /// Paints a scene into rows of `shot.width` pixels, each `0xAABBGGRR` with the colors multiplied by the opacity.
    fn paint(&mut self, scene: u32, shot: &Shot, to: &mut [u32]);
    /// Begins to paint a scene as it is now, beside the program. `is_calm` if nothing in it moves but what does so without end. False if it
    /// can't do that, and [`Self::paint`] is the only way.
    fn ask(&mut self, scene: u32, shot: &Shot, is_calm: bool) -> bool {
        let _ = (scene, shot, is_calm);
        false
    }
    /// Gives `take` the newest finished picture of each scene that [`Self::ask`] was called for, with its width and its height. It can be smaller than
    /// what was asked for, and a better one follows then. False if nothing more follows.
    fn finished(&mut self, take: &mut Take<'_>) -> bool {
        let _ = take;
        false
    }

    // These are about the picture that [`Self::paint`] or [`Self::finished`] gave last, whatever the things have become since. Points of it
    // count from its top left corner, in the pixels that were asked for. Who can't say that has nothing
    // that could be pressed.

    /// The first thing in a scene that a point of the picture shows and that counts.
    fn meet(&mut self, scene: u32, point: [f32; 2], counts: &dyn Fn(u32) -> bool) -> Option<Met> {
        let _ = (scene, point, counts);
        None
    }
    /// From where a point of the picture is seen and in which direction, as the place and the direction count in a scene or a thing.
    fn ray(&mut self, scene: u32, point: [f32; 2], within: u32) -> Option<([f32; 3], [f32; 3])> {
        let _ = (scene, point, within);
        None
    }
    /// A place in the scene and the direction in which a surface looks there, as they count in a thing.
    fn within(
        &mut self,
        thing: u32,
        at: [f32; 3],
        normal: [f32; 3],
    ) -> Option<([f32; 3], [f32; 3])> {
        let _ = (thing, at, normal);
        None
    }
    /// The box in the picture around a thing with everything in it: left, top, right and bottom. Nothing if it can't be seen.
    fn area(&mut self, thing: u32) -> Option<[f32; 4]> {
        let _ = thing;
        None
    }
    /// Where the `at` of a thing is.
    fn spot(&mut self, thing: u32) -> Option<Spot> {
        let _ = thing;
        None
    }
}

/// A surface at a point of a picture.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Met {
    /// The thing that has it.
    pub number: u32,
    /// Where that is in the scene.
    pub at: [f32; 3],
    /// Where the surface looks to there. It has the length 1.
    pub normal: [f32; 3],
}

/// Where the `at` of a thing is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    /// In the scene.
    pub place: [f32; 3],
    /// The direction to the camera, with the length 1.
    pub toward: [f32; 3],
    /// In the picture: from the left, from the top, and how far ahead of the camera. Nothing if it is behind the camera.
    pub seen: Option<[f32; 3]>,
    /// Nothing is before it that one can't see through.
    pub is_free: bool,
}

/// A picture that lies on a mesh.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pixels<'a> {
    /// No other picture has this number.
    pub id: u64,
    /// Pixels per row: at most 4096.
    pub width: u32,
    /// Number of rows: at most 4096.
    pub height: u32,
    /// Each `0xAABBGGRR` with the colors multiplied by the opacity.
    pub pixels: &'a [u32],
}

/// A file with a model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct File<'a> {
    /// No other file has this number.
    pub id: u64,
    /// What is in it.
    pub bytes: &'a [u8],
}

/// Takes a finished picture of the scene with a number: its width, its height, and its pixels.
pub type Take<'a> = dyn FnMut(u32, [u32; 2], &[u32]) + 'a;

/// A number that moves.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Between {
    /// Its place in the list.
    pub at: u32,
    /// How it is kept while it moves.
    pub kept: Kept,
    /// Where it is, as it is kept.
    pub from: f32,
    /// Where it goes, as it is kept.
    pub to: f32,
}

/// How a number that moves is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kept {
    /// As it is.
    Plain,
    /// As its logarithm, so that it grows by the same factor in the same time.
    Logarithm,
    /// A part of a color, multiplied by the opacity, which is so many places after it.
    Tint(u8),
    /// The opacity of a color.
    Opacity,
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
    /// How many pixels a px has.
    pub scale: f32,
}
