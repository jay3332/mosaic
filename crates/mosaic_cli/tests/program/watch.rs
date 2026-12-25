//! `check --watch` and `test --watch`, as a person and as an editor see it.

use std::io::{BufRead, BufReader};
use std::process::{Child, ChildStdout, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use mosaic_base::json::Json;

use crate::common::Folder;

struct Watching {
    child: Child,
    lines: Receiver<String>,
}

impl Watching {
    fn start(folder: &Folder, words: &[&str]) -> Self {
        let mut child = folder
            .command(words)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out: ChildStdout = child.stdout.take().unwrap();
        let (sender, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        Self { child, lines }
    }

    /// The next line that contains a text.
    fn until(&self, text: &str) -> String {
        loop {
            let line = self.lines.recv_timeout(Duration::from_secs(60));
            let line = line.unwrap_or_else(|_| panic!("no line with `{text}` came"));
            if line.contains(text) {
                return line;
            }
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn every_change_gives_an_answer() {
    let folder = Folder::package("export const a = 1\n");
    let watching = Watching::start(&folder, &["check", "--watch", "--json"]);
    let is_ok = |line: &str| {
        Json::parse(line)
            .unwrap()
            .at("ok")
            .and_then(Json::as_bool)
            .unwrap()
    };
    assert!(is_ok(&watching.until("{")));
    folder.write("src/main.mos", "export const a = b\n");
    assert!(!is_ok(&watching.until("{")));
    // A new file, which makes it right again only together with a change.
    folder.write("src/other.mos", "export const b = 1\n");
    folder.write("src/main.mos", "import other.{b}\n\nexport const a = b\n");
    while !is_ok(&watching.until("{")) {}
    std::fs::remove_file(folder.path().join("src/other.mos")).unwrap();
    assert!(!is_ok(&watching.until("{")));
}

#[test]
fn says_that_it_waits() {
    let folder = Folder::package("export const a = 1\n");
    let watching = Watching::start(&folder, &["check", "-w"]);
    watching.until("no problems");
    watching.until("Ctrl+C");
    folder.write("mosaic.toml", "name = 1\n");
    watching.until("mosaic.toml:1:");
    watching.until("Ctrl+C");
}

#[test]
fn tests_run_again() {
    let code = |sum: i32| format!("test \"sums\" {{\n  expect 1 + 1 == {sum}\n}}\n");
    let folder = Folder::package(&code(2));
    let watching = Watching::start(&folder, &["test", "--watch"]);
    watching.until("1 test passed");
    watching.until("Tests again when a file changes");
    folder.write("src/main.mos", code(3));
    watching.until("failed: sums");
    watching.until("1 test failed");
    folder.write("src/main.mos", code(2));
    watching.until("1 test passed");
}
