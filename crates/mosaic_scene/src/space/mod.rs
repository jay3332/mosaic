//! Scenes in space.
//!
//! What is in them are nodes like all others, so a program makes, changes and removes them in the same way. But layout
//! doesn't know them, and whoever asks for their box finds them hidden. They are kept as things with a place by a
//! [`Space`](mosaic_abi::Space), which also gives the pictures.
//!
//! The rest of the crate goes through `Scene::in_space`. In a library without the feature `space` that does nothing, and
//! there is no `Scene::use_space`, so that a program that shows no scene has neither the code nor the memory.

#[cfg(not(feature = "space"))]
mod nothing;
#[cfg(feature = "space")]
mod things;

#[cfg(not(feature = "space"))]
pub(crate) use nothing::{SpaceNode, Spaces, ThingNode, between, waits_for_picture};
#[cfg(feature = "space")]
pub(crate) use things::{SpaceNode, Spaces, ThingNode, between, waits_for_picture};

/// What there is to do for scenes. Most of it is about one node.
#[derive(Clone, Copy)]
#[cfg_attr(not(feature = "space"), allow(dead_code))]
pub(crate) enum Step {
    /// It is new.
    Made(u32),
    /// Something came into it, went, or is in another place among the others.
    Arranged(u32),
    /// Its values are new.
    Describe(u32),
    /// The picture on it may be another one now.
    Cover(u32),
    /// It comes or goes, and looks different for a while.
    Moved(u32),
    /// It may have another size.
    Resized(u32),
    /// It is about to be forgotten.
    Gone(u32),
    /// The program wants to know how much room there is, and how much the things take.
    Tell,
    /// Its picture isn't right anymore.
    Paint(u32),
    /// Pictures that were painted beside the program may be finished.
    Fetch,
}
