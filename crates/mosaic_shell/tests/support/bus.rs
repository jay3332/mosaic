//! A message bus of the session for the tests, without any of the services of the desktop they run on.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{Folder, Running, left_out};

/// A Python that has the bindings, which only belong to one of the installed versions.
pub fn python(script: &Path) -> Option<String> {
    python_for(script, &[])
}

/// The same for a script that needs other bindings for these arguments.
pub fn python_for(script: &Path, words: &[&str]) -> Option<String> {
    let names = [
        "python3",
        "/usr/bin/python3",
        "/usr/bin/python3.12",
        "/usr/bin/python3.13",
        "/usr/bin/python3.14",
    ];
    let has = |name: &&str| {
        let mut command = Command::new(name);
        command
            .arg(script)
            .args(words)
            .arg("check")
            .stderr(Stdio::null());
        command.status().is_ok_and(|s| s.success())
    };
    let found = names.iter().copied().find(has);
    if found.is_none() {
        left_out(format_args!(
            "no Python that can run {} is installed",
            script.display()
        ));
    }
    found.map(str::to_owned)
}

/// Starts a bus, and returns its address with it.
pub fn start(folder: &Folder) -> (Running, String) {
    start_as(folder, "bus")
}

/// The same with another name for its files.
pub fn start_as(folder: &Folder, name: &str) -> (Running, String) {
    // No folder with services: nothing but what a test starts.
    let config = folder.join(&format!("{name}.conf"));
    let text = format!(
        "<busconfig><type>session</type><listen>unix:path={}</listen><policy context=\"default\">\
         <allow send_destination=\"*\" eavesdrop=\"true\"/><allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
        folder.join(name).display()
    );
    std::fs::write(&config, text).unwrap();
    let mut bus = Running::start(
        Command::new("dbus-daemon")
            .arg("--print-address")
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    );
    let address = bus.first_line();
    (bus, address)
}
