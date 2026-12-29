//! `mosaic run` in a terminal, from the keys to what is on the screen. The terminal and the emulator behind it are those of `mosaic_tui`.

#![cfg(unix)]
#![allow(dead_code)]

mod asking;
#[path = "../program/common.rs"]
mod common;
#[path = "../../../mosaic_tui/tests/terminal/emulator.rs"]
mod emulator;
mod everything;
mod gallery;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
#[path = "../../../mosaic_tui/tests/terminal/picture.rs"]
mod picture;
mod play;
mod progress;
#[path = "../../../mosaic_tui/tests/terminal/random.rs"]
mod random;
mod running;
mod runs;
#[path = "../../../mosaic_tui/tests/terminal/session.rs"]
mod session;
mod stage;
#[path = "../../../mosaic_tui/tests/terminal/widths.rs"]
mod widths;

/// Letters have outlines here, for pictures.
const HAS_LETTERS: bool = true;
