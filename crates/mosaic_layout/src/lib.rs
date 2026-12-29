//! The Mosaic layout model.
//!
//! This crate computes the boxes described in section 10 of `docs/design/language.md`, for a tree that someone else owns: see [`Tree`].
//! `docs/design/css-mapping.md` says how a browser gets the same boxes, and `tests/css` in the repository compares the two.
//!
//! # How it works
//!
//! 1. Up the tree: how wide content is, without wrapping and wrapped as much as possible.
//! 2. Down the tree: every width. A width never depends on a height, except on one given in px together with `aspect`.
//! 3. Up again: how high content is at those widths.
//! 4. Down again: every height, and every position.
//!
//! Each pass visits a node once, so time is linear in the size of the tree, however deep it is. No pass uses the call stack, so depth is
//! only limited by memory. (Layouts written in Mosaic are the exception: they run program code, and may be 64 deep.)
//!
//! Results of all passes are kept in the [`NodeCache`] of each node. After a change, [`Layout::update`] walks up from the changed nodes only until
//! results stay the same, and down only into nodes whose size changed.
//!
//! ```
//! use mosaic_layout::{Layout, Size, Tree};
//! fn frame<T: Tree>(layout: &mut Layout<T::Id>, tree: &T, root: T::Id, window: Size) {
//!     // `layout.changed_content(id)` and `layout.changed_style(id)` were called for what changed.
//!     for &id in layout.update(tree, &[root], window, false) {
//!         let _repaint = tree.cache(id).rect();
//!     }
//! }
//! ```
#![forbid(unsafe_code)]

mod arrange;
mod child;
mod custom;
mod flex;
mod grid;
mod heights;
mod layer;
mod limit;
mod scroll;
mod style;
mod tree;
mod update;
mod wants;
mod widths;

pub use custom::Children;
pub use layer::{Placement, place_layer};
pub use limit::Limit;
pub use scroll::{content_size, stick, sticky_shift};
pub use style::{Cell, Edges, LayoutStyle, Tracks};
pub use tree::{
    Lines, NodeCache, Point, Rect, SLACK, Size, TEXT_INPUT_WIDTH, Tree, UNLIMITED, Widths,
};
pub use update::Layout;
