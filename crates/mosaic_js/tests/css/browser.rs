//! Runs the scripts of these tests.

use crate::left_out::left_out;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the scripts are.
fn scripts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/css")
}

/// Whether there is a browser for tests. `MOSAIC_BROWSER=1` says that there has to be one.
pub fn is_there() -> bool {
    let check = Command::new("node")
        .current_dir(scripts())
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

/// A folder for the files of one test, empty at first.
pub fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder for a test");
    folder
}

/// Runs a script on the files in `folder`, and gives what it prints. Stops the test if it fails.
pub fn run(folder: &Path, script: &str) -> String {
    let output = Command::new("node")
        .current_dir(folder)
        .arg(scripts().join(script))
        .output()
        .expect("Node runs");
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{script} in {} failed:\n{text}\n{errors}",
        folder.display()
    );
    text
}

/// The number in an environment variable, for longer runs by hand.
pub fn setting(name: &str, usual: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(usual)
}
