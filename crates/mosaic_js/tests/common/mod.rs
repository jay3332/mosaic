//! What several tests need: running Node.

#![allow(dead_code)]

pub mod app;
pub mod interp;
#[path = "../../../../ci/left_out.rs"]
mod left_out;
pub mod module;
pub mod run;
pub mod values;

pub use left_out::left_out;

use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder for the files of one test, empty at first. `RUN=2` gives other ones, for the same test at the same time.
pub fn folder(name: &str) -> PathBuf {
    let run = std::env::var("RUN").unwrap_or_default();
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name.to_owned() + &run);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder for a test");
    folder
}

/// Runs a script and gives what it prints. Stops the test if it fails.
pub fn node(folder: &Path, script: &str, args: &[&str]) -> String {
    let output = Command::new("node")
        .current_dir(folder)
        // The world of the interpreter's tests has no other time zone.
        .env("TZ", "UTC")
        // And no other fonts. What there is on the computer is something else everywhere.
        .env("FONTCONFIG_FILE", browser_fonts())
        .arg(script)
        .args(args)
        .output()
        .expect("Node runs");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "node {script} in {} failed:\n{text}\n{}",
        folder.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

/// What tells browsers on Linux which fonts there are.
fn browser_fonts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/fonts.conf")
}

/// The folder of the runtime.
pub fn runtime() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime")
}

/// Whether there is a browser for tests. `MOSAIC_BROWSER=1` says that there has to be one. `MOSAIC_ENGINE=firefox`, `webkit` or `safari` takes that one, with its
/// driver: see `tests/browser/driver.mjs`.
pub fn has_browser() -> bool {
    if is_other_engine() {
        return true;
    }
    let check = std::process::Command::new("node")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["-e", "require('playwright')"])
        .output();
    let found = check.is_ok_and(|output| output.status.success());
    let wanted = std::env::var_os("MOSAIC_BROWSER").is_some_and(|value| value == "1");
    assert!(found || !wanted, "Playwright isn't installed");
    if !found {
        left_out("Playwright isn't installed");
    }
    found
}

/// The browser that `MOSAIC_ENGINE` asks for.
pub fn engine() -> String {
    let engine = std::env::var("MOSAIC_ENGINE").unwrap_or_default();
    if engine.is_empty() {
        "chromium".into()
    } else {
        engine
    }
}

/// Whether another browser than Chromium was asked for.
pub fn is_other_engine() -> bool {
    engine() != "chromium"
}

const BASE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The bytes that a script printed.
pub fn from_base64(text: &str) -> Vec<u8> {
    let digit = |b: u8| BASE.iter().position(|x| *x == b);
    let mut out = Vec::new();
    for four in text.as_bytes().chunks(4) {
        let digits: Vec<u32> = (four.iter().map_while(|b| digit(*b)))
            .map(|d| d as u32)
            .collect();
        let all = digits.iter().fold(0, |all, d| all << 6 | d) << (6 * (4 - digits.len()));
        out.extend(&all.to_be_bytes()[1..digits.len()]);
    }
    out
}
