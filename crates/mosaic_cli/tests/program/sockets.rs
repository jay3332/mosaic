//! Sockets with a real server on this computer: a program in the interpreter, and the same one after `mosaic build`.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mosaic_socket::server::Server;

use crate::common::{Folder, Ran};

const TALK: &str = r#"
import std.cli.{cli}
import std.sockets.{Socket, socket}

app Talk {
  run = main
  provide socket = Socket("URL", protocols: ["chat"], hello: "hello")
}

async func main(args: List<string>) -> int needs { cli, socket, clock } {
  // The server sends back what it gets, also the greeting.
  cli.print(await socket.next() ?? "over")
  socket.send("grüße 🌱")
  cli.print(await socket.next() ?? "over")
  socket.send_bytes([1, 2, 255])
  cli.print("${(await socket.next_bytes() ?? []).map(byte => "$byte").join(" ")}")
  for word in ["parts", "ping", "count"] {
    socket.send(word)
    cli.print(await socket.next() ?? "over")
  }
  let long = "long ".repeated(100000)
  socket.send(long)
  await socket.sent()
  cli.print("${socket.unsent} ${await socket.next() == long}")
  socket.send("many 100000")
  // Meanwhile many come, and wait.
  await clock.sleep(50ms)
  for i in 0..<100000 {
    if await socket.next() != "$i" { cli.print("not $i") }
  }
  let start = clock.now()
  socket.send("drop")
  // It connects again after 0.5 to 1 s, and says hello again. After so many messages, Windows sees only 5 s later that the server is gone.
  cli.print(await socket.next() ?? "over")
  let pause = clock.now() - start
  cli.print(if pause >= 500ms && pause < 20s { "true" } else { "after ${pause / 1ms} ms" })
  socket.send("count")
  cli.print(await socket.next() ?? "over")
  if (await cli.input()).starts_with("leave") { return 0 }
  socket.send("close 4000 enough")
  cli.print(await socket.next() ?? "over")
  cli.print(socket.problem?.message ?? "no problem")
  return if socket.connected { 1 } else { 0 }
}
"#;

const SAID: &str = "hello\ngrüße 🌱\n1 2 255\none ä three\npong\n1\n0b true\nhello\ntrue\n2\n";

/// Starts the program and gives it a line.
fn run(mut command: Command, line: &str) -> Ran {
    let command = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("it starts");
    let mut input = child.stdin.take().expect("it is piped");
    input.write_all(line.as_bytes()).expect("it reads");
    drop(input);
    Ran::of(child.wait_with_output().expect("it ends"))
}

fn try_both(server: &Server, start: impl Fn() -> Command) {
    let text = run(start(), "stay").ended(0);
    assert_eq!(text, format!("{SAID}over\nenough\n"));
    let text = run(start(), "leave").ended(0);
    // The server counts all connections.
    let wanted = SAID.replace("\n1\n0b", "\n3\n0b");
    assert_eq!(text, wanted.replace("\n2\n", "\n4\n"));
    // The end of the program closes the connection, and waits until that has left.
    let since = Instant::now();
    while server.log().last().is_none_or(|last| last != "closed 1000") {
        let last = server.log().last().cloned();
        assert!(since.elapsed() < Duration::from_secs(10), "{last:?}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn folder(server: &Server) -> Folder {
    let source = TALK.replace("URL", &server.url("/talk?a=b"));
    Folder::new(&[("talk.mos", &source)])
}

#[test]
fn runs() {
    let server = Server::start().expect("a port");
    let folder = folder(&server);
    try_both(&server, || folder.command(&["run", "talk.mos"]));
    assert_eq!(server.log()[0], "GET /talk?a=b");
}

/// Compiles the library the first time, unless the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn builds() {
    let server = Server::start().expect("a port");
    let folder = folder(&server);
    let ran = folder.run(&["build", "talk.mos", "--out", "made"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let name = format!("talk{}", std::env::consts::EXE_SUFFIX);
    let made = folder.path().join("made").join(std::env::consts::OS);
    try_both(&server, || Command::new(made.join(&name)));
    assert_eq!(server.log()[0], "GET /talk?a=b");
}
