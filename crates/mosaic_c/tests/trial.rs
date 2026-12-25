//! Only on the branch for trials: runs `trial/trial.sh`, whose output goes straight into the log. It does nothing outside of GitHub's computers.

#[test]
fn trial() {
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        return;
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/trial/trial.sh");
    let status = std::process::Command::new("bash").arg(script).status();
    assert!(status.unwrap().success());
}
