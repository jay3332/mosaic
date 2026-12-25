//! Style sheets in a real browser. The tests need Node and Playwright with Chromium; without them they say so and do nothing.

mod boxes;
mod browser;
mod expected;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
mod played;
mod program;
mod sheet;
mod shown;
mod source;
mod states;
mod style;
mod texts;
#[path = "../../../mosaic_layout/tests/common/mod.rs"]
mod trees;
