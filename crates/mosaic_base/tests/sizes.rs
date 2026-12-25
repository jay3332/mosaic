//! Says how large native programs are before and after a change. Only on a branch that nobody joins.

#[test]
fn sizes() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/sizes.sh");
    let done = std::process::Command::new("bash")
        .arg(script)
        .output()
        .expect("bash");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    panic!("{}\n{}", text(&done.stdout), text(&done.stderr));
}
