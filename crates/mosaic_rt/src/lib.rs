//! The library that every native Mosaic program is linked with.
//!
//! A program is one C file that the compiler wrote, the small core in `mosaic_c/runtime`, and this library. The headers there are the
//! contract between the three: the program calls the functions of `mosaic.h` that are here, and this library calls the program through the
//! tables and functions that it gives.
//!
//! README.md says what is where, which features there are, and what they cost.

pub mod notices;

#[cfg(any(feature = "runtime", feature = "locale"))]
pub mod abi;
#[cfg(feature = "runtime")]
mod canvas;
/// The interface names it, and without the runtime nobody draws.
#[cfg(all(feature = "locale", not(feature = "runtime")))]
mod canvas {
    pub enum Canvas {}
}
#[cfg(feature = "runtime")]
mod carry;
#[cfg(feature = "runtime")]
mod convert;
#[cfg(feature = "runtime")]
mod core;
#[cfg(feature = "embed")]
mod embed;
#[cfg(feature = "runtime")]
mod events;
#[cfg(all(
    any(feature = "desktop", feature = "headless", feature = "embed"),
    any(unix, windows)
))]
mod fonts;
#[cfg(feature = "runtime")]
mod foreign;
#[cfg(feature = "runtime")]
mod front;
#[cfg(feature = "runtime")]
mod host;
#[cfg(feature = "runtime")]
mod images;
#[cfg(feature = "kernels")]
mod kernels;
#[cfg(feature = "locale")]
mod locale;
#[cfg(feature = "runtime")]
mod look;
#[cfg(feature = "runtime")]
mod nodes;
#[cfg(feature = "runtime")]
mod ops;
#[cfg(feature = "runtime")]
mod pixels;
#[cfg(feature = "runtime")]
#[cfg_attr(
    not(any(
        feature = "desktop",
        feature = "headless",
        feature = "terminal",
        feature = "embed",
        target_family = "wasm"
    )),
    allow(dead_code)
)]
mod runtime;
#[cfg(feature = "runtime")]
mod scene_api;
#[cfg(feature = "runtime")]
mod services;
#[cfg(feature = "space")]
mod space;
#[cfg(feature = "runtime")]
mod stop;
#[cfg(feature = "command-line")]
mod streams;
#[cfg(feature = "runtime")]
#[cfg_attr(
    not(any(
        feature = "desktop",
        feature = "headless",
        feature = "terminal",
        feature = "embed",
        target_family = "wasm"
    )),
    allow(dead_code)
)]
mod styles;
#[cfg(feature = "test-host")]
mod test_host;
#[cfg(feature = "test")]
mod testing;
/// Files of the interpreter that `testing` has too look for them here.
#[cfg(feature = "test")]
use testing::{Code, Trap, intrinsics};
#[cfg(feature = "runtime")]
#[cfg_attr(
    not(any(
        feature = "desktop",
        feature = "headless",
        feature = "terminal",
        feature = "embed",
        target_family = "wasm"
    )),
    allow(dead_code)
)]
mod turns;
