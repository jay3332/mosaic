//! Runs what no workflow runs yet. Only on a branch that nobody joins.

#[test]
fn play() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/play.sh");
    let done = std::process::Command::new("bash")
        .arg(script)
        .output()
        .expect("bash");
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    panic!("{}\n{}", text(&done.stdout), text(&done.stderr));
}
