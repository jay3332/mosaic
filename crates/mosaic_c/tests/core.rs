//! The core alone, without a program: `runtime/tests/run.py`.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

/// Several threads that own the same values, with the sanitizers for addresses and for races. The rest of `run.py` has a job of its own in CI.
#[test]
fn threads_share_values() {
    let run = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/tests/run.py");
    let done = Command::new("python3")
        .arg(run)
        .args(["--only", "threads"])
        .output()
        .expect("Python is there");
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(
        done.status.success(),
        "{said}\n{}",
        String::from_utf8_lossy(&done.stderr)
    );
    println!("{said}");
}
