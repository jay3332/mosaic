//! `mosaic run --target web`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use crate::common::Folder;

const APP: &str = "component App {\n  \"One\"\n}\n";

/// The tool, which is ended with this value.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

fn get(address: &str, path: &str) -> String {
    let mut stream =
        TcpStream::connect(address.replace("localhost", "127.0.0.1")).expect("a server");
    let request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\n\r\n");
    stream.write_all(request.as_bytes()).expect("sent");
    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("text");
    answer
}

#[test]
fn a_page_follows_its_source() {
    let folder = Folder::package(APP);
    let mut command =
        folder.command(&["run", "--target", "web", "--port", "0", "--color", "never"]);
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let mut running = Running(child.spawn().expect("the program"));
    let mut said = BufReader::new(running.0.stderr.take().expect("it was asked for")).lines();
    let mut next = || said.next().expect("a line").expect("text");
    let first = next();
    let address = first
        .strip_prefix("Open http://")
        .expect(&first)
        .trim_end_matches('/')
        .to_owned();
    next();
    assert!(get(&address, "/").contains("client.js"));
    assert!(get(&address, "/app.js").contains("One"));

    folder.write("src/main.mos", APP.replace("One", "Two"));
    let line = next();
    assert!(line.starts_with("Changed in "), "{line}");
    assert!(get(&address, "/app.js").contains("Two"));

    let scene = APP.replace("\"One\"", "Scene3D(\"A ball\") { Mesh(.sphere(1)) }");
    for (source, message) in [
        (
            APP.replace("\"One\"", "Text(1 + true)"),
            "error[type.operator]",
        ),
        (
            format!("import std.scene3d.{{Mesh, Scene3D}}\n\n{scene}"),
            "error[program.unsupported]: programs for the web can't show things in space yet",
        ),
    ] {
        folder.write("src/main.mos", source);
        let line = loop {
            let line = next();
            if line.starts_with("error[") {
                break line;
            }
        };
        assert!(line.starts_with(message), "{line}");
        // The last one that worked is still there.
        assert!(get(&address, "/app.js").contains("Two"));
    }
    folder.write("src/main.mos", APP);
    let begun = Instant::now();
    while !get(&address, "/app.js").contains("One") {
        assert!(
            begun.elapsed() < Duration::from_secs(60),
            "it doesn't come back"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ports() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["run", "--target", "web", "--port", "many"]);
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("a number from 0 to 65535"), "{}", ran.err);
    let ran = folder.run(&["run", "--target", "web", "--size", "390"]);
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("the browser decides"), "{}", ran.err);
    let ran = folder.run(&["run", "--target", "terminal", "--port", "4400"]);
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("`--port` is for pages"), "{}", ran.err);
}

/// A window would open for the rest, so that is tried in `mosaic_preview`.
#[test]
fn what_a_device_has_not() {
    let folder = Folder::package(APP);
    let fails = |words: &[&str], says: &str| {
        let words = [&["run", "--target", "device"], words].concat();
        let mut command = folder.command(&words);
        for name in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            command.env_remove(name);
        }
        let ran = command.output().expect("the program");
        let told = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(ran.status.code(), Some(2), "{told}");
        assert!(told.contains(says), "{told}");
    };
    fails(&["--port", "4400"], "`--port` is for pages");
    fails(&["--dark"], "a device has one look");
    fails(&["--size", "320"], "Give both sides");
    fails(
        &["--hidden"],
        "`--hidden` runs a program as it is in a window",
    );
    if cfg!(target_os = "linux") {
        fails(&["--size", "128x64"], "`mosaic render --target device`");
    }
}
