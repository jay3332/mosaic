//! Turns Mosaic IR into JavaScript, HTML and CSS.
//!
//! [`generate`] is the whole generator. `README.md` in this crate says how it is divided.

pub mod code;
pub mod css;
mod explain;
mod first;
pub mod js;
mod output;
pub mod parts;
pub mod runtime;
mod site;
mod small;
mod stage;

pub use code::Missing;
pub use code::externs::class_of;
pub use code::needs::Need;
pub use explain::{Share, explain};
pub use output::{
    Entry, Fidelity, File, Options, Output, Workers, asset_address, files_of_script, generate,
};
pub use parts::Parts;
pub use site::launch::{OPENED, scheme_in_pages, schemes_in_pages};
pub use site::links::Broken;
pub use stage::with_version;
