//! What tests see of a window, and how they use it: chapter 19 of the specification. The functions of `TestView` and `Found` in
//! `std/core/test.mos` are made of this.

mod hands;
mod says;
mod text;
mod tree;

pub(crate) use hands::{Act, Hands, Window, name, text_field};
pub(crate) use says::says;
pub(crate) use text::{spoken, text};
pub use tree::{Item, items};
pub(crate) use tree::{by_id, can_focus, describe, find, find_all, is_there, name_of, only, place};

#[cfg(test)]
mod tests;
