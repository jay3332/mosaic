//! `arrivals.listen` with a real port on this computer: a program in the interpreter, and the same one after `mosaic build`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use crate::common::Folder;

const DOOR: &str = r#"
import std.cli.{cli}
import std.tasks.{first}

app Door {
  run = main
}

async func main(args: List<string>) -> int needs { arrivals, cli } {
  let heard = await arrivals.listen("/signed-in", async address => {
    cli.print(address)
    while true {
      let place = await arrivals.place("/signed-in")
      if place.ends_with("state=right") { return place }
      cli.print("passed over")
    }
  })
  cli.print(heard ?? "none")
  let next = await first<string?>(
    () => arrivals.listen("/", async address => {
      cli.print(address)
      return await arrivals.place("/")
    }),
    () => cli.line(),
  )
  cli.print("given up: ${next ?? "none"}")
  let _ = await cli.line()
  return 0
}
import std.app.{arrivals}
"#;

fn line(from: &mut BufReader<ChildStdout>) -> String {
    let mut line = String::new();
    from.read_line(&mut line).expect("it is piped");
    line.trim_end().to_owned()
}

/// What a browser shows at this address, with the headers.
fn get(place: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(place).expect("somebody listens");
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {place}\r\n\r\n").expect("it listens");
    let mut text = String::new();
    stream.read_to_string(&mut text).expect("it answers");
    text
}

fn is_closed(place: &str) -> bool {
    let since = Instant::now();
    while TcpStream::connect(place).is_ok() {
        if since.elapsed() > Duration::from_secs(10) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    true
}

fn try_it(mut command: Command) {
    let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn().expect("it starts");
    let mut keys = child.stdin.take().expect("it is piped");
    let mut out = BufReader::new(child.stdout.take().expect("it is piped"));
    let place_in = |address: &str, path: &str| {
        let place = address.strip_prefix("http://");
        let place = place.and_then(|rest| rest.strip_suffix(path));
        place.expect("an address of this computer").to_owned()
    };

    let place = place_in(&line(&mut out), "/signed-in");
    assert!(place.starts_with("127.0.0.1:"), "{place}");
    // It says nothing all the time.
    let _silent = TcpStream::connect(&place).expect("somebody listens");
    assert!(get(&place, "/favicon.ico").starts_with("HTTP/1.1 404 "));
    let page = get(&place, "/signed-in?code=1&state=wrong");
    assert!(page.starts_with("HTTP/1.1 200 "), "{page}");
    assert!(page.contains("go back to the program"), "{page}");
    assert_eq!(line(&mut out), "passed over");
    get(&place, "/signed-in?code=2&state=right");
    assert_eq!(line(&mut out), "/signed-in?code=2&state=right");
    assert!(is_closed(&place));

    let place = place_in(&line(&mut out), "/");
    get(&place, "/other");
    writeln!(keys, "enough").expect("it reads");
    assert_eq!(line(&mut out), "given up: enough");
    assert!(is_closed(&place));
    writeln!(keys).expect("it reads");
    assert!(child.wait().expect("it ends").success());
}

#[test]
fn runs() {
    let folder = Folder::new(&[("door.mos", DOOR)]);
    try_it(folder.command(&["run", "door.mos"]));
}

/// Compiles the library the first time, unless the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn builds() {
    let folder = Folder::new(&[("door.mos", DOOR)]);
    let ran = folder.run(&["build", "door.mos", "--out", "made"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let name = format!("door{}", std::env::consts::EXE_SUFFIX);
    let made = folder.path().join("made").join(std::env::consts::OS);
    try_it(Command::new(made.join(name)));
}
