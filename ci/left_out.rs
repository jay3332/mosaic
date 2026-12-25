//! For tests that need something that not every computer has. They include this file by its path.
#![allow(dead_code)] // On some systems nothing is missing.

/// Says why the test that runs leaves something out, such as "there is no Node". Rust shows nothing of what tests print that pass, so this
/// goes around it. `ci/whole.py` compares these lines with `ci/left_out.txt`, where everything stands that may be missing.
///
/// With `MOSAIC_ALL_TESTS=1` the test fails instead, for computers that should have everything.
#[track_caller]
pub fn left_out(why: impl std::fmt::Display) {
    use std::io::Write as _;
    let why = why.to_string().replace('\n', " / ");
    let all = std::env::var_os("MOSAIC_ALL_TESTS").is_some_and(|value| value == "1");
    assert!(!all, "left out: {why}");
    let thread = std::thread::current();
    let test = thread.name().unwrap_or("a test");
    let line = format!("left out: {test}: {why}\n");
    // Nobody can be told if this doesn't work.
    let _ = std::io::stderr().write_all(line.as_bytes());
}
