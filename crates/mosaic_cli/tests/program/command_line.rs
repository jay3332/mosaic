//! Programs for the command line: `mosaic run lines.mos -- --most 20`, and what `mosaic build` makes of them. Both have to do the same.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::common::{Folder, Ran};

const TOOL: &str = r#"
import std.cli.{cli}

app Tool { run = main }

enum Task {
  /// Writes a word
  case say(word: string, loud: bool = false)
  /// Counts the lines of the input
  case count
  /// Copies the input into a file
  case keep(file: string)
  /// Two at a time
  case both
  /// How it was called
  case about
  /// Waits until somebody ends it
  case wait
  /// Reads a pipe, and writes a file meanwhile
  case pipe(file: string, leaves: bool = false)
  /// Asks for a line, and rests after it
  case rest
  /// Writes until nobody reads it
  case flood(politely: bool = false)
  /// Stops with a mistake of its own
  case fail
  /// Counts days
  case days(first: Date, until: Date? = none, every: Duration = 24h, color: Color? = none)
}

/// Tries things.
struct Options {
  task: Task
  /// The code at the end
  code: int = 0
}

async func main(args: List<string>) -> int needs { cli, clock, files } {
  let options = match cli.parse<Options>(args) {
    case ok(options) => options
    case error(code) => return code
  }
  defer { cli.print("done") }
  match options.task {
    case say(word, loud) => cli.print(if loud { word.upper() } else { word })
    case count => {
      var count = 0
      while await cli.line() != none { count += 1 }
      cli.print("$count")
    }
    case keep(file) => {
      let done = await files.write(file, await cli.input())
      if let .error(problem) = done { cli.complain(problem.message) }
    }
    case both => {
      let a = spawn cli.line()
      let b = spawn cli.line()
      cli.print("${await a ?? "-"} ${await b ?? "-"}")
    }
    case about => cli.print("${cli.name} ${cli.arguments.count} ${cli.is_terminal} ${cli.styled("a", .red)}")
    case wait => {
      cli.print("here")
      await clock.sleep(100s)
    }
    case pipe(file, leaves) => {
      let text = spawn files.read(file)
      let done = spawn files.write("beside.txt", "written")
      cli.print((await done).map(_ => "beside").or("?"))
      if !leaves { cli.print((await text).or("?")) }
    }
    case rest => {
      let asked = clock.now()
      cli.print("here")
      let line = await cli.line()
      let heard = clock.now()
      await clock.sleep(400ms)
      cli.print("${line ?? "-"} ${heard - asked >= 400ms} ${clock.now() - heard >= 400ms}")
    }
    case flood(politely) => while true {
      cli.print("more")
      if politely { await clock.sleep(1ms) }
    }
    case fail => panic("no")
    case days(first, until, _, _) => cli.print("${(until ?? first).days_since(first)}")
  }
  return options.code
}
import std.time.{Date}
"#;

/// Words, the input, and what comes of it: the code, the output and the complaints.
type Case = (
    &'static [&'static str],
    &'static str,
    i32,
    &'static str,
    &'static str,
);

const CASES: &[Case] = &[
    (&["say", "hello"], "", 0, "hello\ndone\n", ""),
    (
        &["--code", "7", "say", "--loud", "ö ä"],
        "",
        7,
        "Ö Ä\ndone\n",
        "",
    ),
    (
        &["--code=300", "say", "--", "--x"],
        "",
        1,
        "--x\ndone\n",
        "",
    ),
    (&["count"], "a\n\nb\r\nc", 0, "4\ndone\n", ""),
    (&["count"], "", 0, "0\ndone\n", ""),
    (&["both"], "1\n2\n3\n", 0, "1 2\ndone\n", ""),
    (&["both"], "1\n", 0, "1 -\ndone\n", ""),
    (&["about"], "", 0, "tool 1 false a\ndone\n", ""),
    (&["keep", "new/a.txt"], "kept", 0, "done\n", ""),
    (
        &["sya"],
        "",
        2,
        "",
        "error: `tool` has no command `sya`\nIs it `say`?\n`tool --help` shows how it is used.\n",
    ),
    (
        &["say"],
        "",
        2,
        "",
        "error: `tool say` needs <word>\nIt is used as `tool say [options] <word>`.\n`tool say --help` shows how it is used.\n",
    ),
    (
        &["say", "--help"],
        "",
        0,
        "Writes a word\n\nUsage: tool say [options] <word>\n\nArguments:\n  <word>\n\nOptions:\n  --loud\n  --help  Shows this help\n",
        "",
    ),
    (
        &["days", "--until", "2026-12-25", "2026-12-20"],
        "",
        0,
        "5\ndone\n",
        "",
    ),
    (
        &["days", "2026-12-20", "--until=friday"],
        "",
        2,
        "",
        "error: `--until`: expected a day such as 2026-12-25, and not `friday`\n`tool --help` shows how it is used.\n",
    ),
    (
        &["days", "now"],
        "",
        2,
        "",
        "error: `<first>`: expected a day such as 2026-12-25, and not `now`\n`tool --help` shows how it is used.\n",
    ),
    (
        &["days", "2026-12-20", "--until"],
        "",
        2,
        "",
        "error: `--until` needs a value\nWrite `--until <date>`.\n`tool days --help` shows how it is used.\n",
    ),
    (
        &["days", "--help"],
        "",
        0,
        "Counts days\n\nUsage: tool days [options] <first>\n\nArguments:\n  <first>\n\nOptions:\n  --until <date>\n  --every <duration>  (usually 24h)\n  --color <color>\n  --help              Shows this help\n",
        "",
    ),
];

/// How a program is started: with `mosaic run`, or itself.
type Start<'a> = &'a dyn Fn(&[&str]) -> Command;

fn run(start: Start, words: &[&str], input: &str) -> Ran {
    let mut command = start(words);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("it starts");
    // It may not read it.
    let _ = child
        .stdin
        .take()
        .expect("it is piped")
        .write_all(input.as_bytes());
    Ran::of(child.wait_with_output().expect("it ends"))
}

/// What every program for the command line does, whoever starts it.
fn try_all(folder: &Folder, start: Start) {
    for (words, input, code, out, err) in CASES {
        let ran = run(start, words, input);
        assert_eq!(
            (ran.code, ran.out.as_str(), ran.err.as_str()),
            (Some(*code), *out, *err),
            "{words:?}"
        );
    }
    assert_eq!(folder.read("new/a.txt"), "kept");

    let ran = run(start, &["fail"], "");
    assert!(ran.err.contains("program.panic"), "{}", ran.err);
    assert_ne!(ran.code, Some(0));

    // The time of an answer is the one at which it came, and a pause after it begins then.
    let mut child = start(&["rest"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("it starts");
    let mut out = child.stdout.take().expect("it is piped");
    let mut first = [0; 5];
    out.read_exact(&mut first).expect("the first line");
    assert_eq!(&first, b"here\n");
    std::thread::sleep(Duration::from_millis(500));
    let answered = Instant::now();
    let mut input = child.stdin.take().expect("it is piped");
    input.write_all(b"yes\n").expect("it reads");
    let mut rest = String::new();
    out.read_to_string(&mut rest).expect("the rest");
    assert_eq!(rest, "yes true true\ndone\n");
    let took = answered.elapsed();
    assert!(took >= Duration::from_millis(400), "{took:?}");
    child.wait().expect("it ends");

    #[cfg(unix)]
    for (signal, code) in [("INT", 130), ("TERM", 143), ("HUP", 129)] {
        let mut child = start(&["wait"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("it starts");
        let mut out = child.stdout.take().expect("it is piped");
        let mut first = [0; 5];
        out.read_exact(&mut first).expect("the first line");
        assert_eq!(&first, b"here\n");
        let ended = Command::new("kill")
            .args(["-s", signal, &child.id().to_string()])
            .status();
        assert!(ended.expect("`kill`").success());
        let mut rest = String::new();
        out.read_to_string(&mut rest).expect("the rest");
        assert_eq!(rest, "done\n", "what `defer` does");
        assert_eq!(child.wait().expect("it ends").code(), Some(code));
    }

    // A pipe that somebody still writes into holds up neither another file nor the end.
    #[cfg(unix)]
    for leaves in [false, true] {
        let words = ["pipe", "/dev/stdin", "--leaves"];
        let mut child = start(&words[..if leaves { 3 } else { 2 }])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("it starts");
        let (input, mut out) = (child.stdin.take(), child.stdout.take().expect("a pipe"));
        let mut input = input.expect("it is piped");
        let mut first = [0; 7];
        out.read_exact(&mut first).expect("the first line");
        assert_eq!(&first, b"beside\n");
        if !leaves {
            input.write_all(b"from a pipe").expect("it is read");
            drop(input);
            let mut rest = String::new();
            out.read_to_string(&mut rest).expect("the rest");
            assert_eq!(rest, "from a pipe\ndone\n");
        }
        assert_eq!(child.wait().expect("it ends").code(), Some(0));
    }

    // Nobody reads on after the first line, as with `head`.
    #[cfg(unix)]
    for words in [&["flood"][..], &["flood", "--politely"]] {
        let mut child = start(words)
            .stdout(Stdio::piped())
            .spawn()
            .expect("it starts");
        let mut out = child.stdout.take().expect("it is piped");
        out.read_exact(&mut [0; 5]).expect("the first line");
        drop(out);
        assert_eq!(
            child.wait().expect("it ends").code(),
            Some(141),
            "{words:?}"
        );
    }
}

#[test]
fn runs() {
    let folder = Folder::new(&[("tool.mos", TOOL)]);
    try_all(&folder, &|words| {
        folder.command(&[&["run", "tool.mos", "--"], words].concat())
    });
}

/// Compiles the library the first time, unless the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn builds() {
    let folder = Folder::new(&[("tool.mos", TOOL)]);
    let ran = folder.run(&["build", "tool.mos", "--out", "made"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let name = format!("tool{}", std::env::consts::EXE_SUFFIX);
    let program = folder
        .path()
        .join("made")
        .join(std::env::consts::OS)
        .join(name);
    try_all(&folder, &|words| {
        let mut command = Command::new(&program);
        command.args(words).current_dir(folder.path());
        command.stdin(Stdio::null());
        command
    });
}

/// What it does, `mosaic run` has to do, too: with the interpreter, which is always right.
#[cfg(all(feature = "quick", target_os = "linux"))]
#[test]
#[ignore = "takes some minutes the first time, and needs a linker"]
fn builds_without_a_compiler() {
    const TOOL: &str = r#"
import std.cli.{cli}

app Tool { run = main }

/// Says hello.
struct Options {
  /// Who is there
  name: string
  /// How often
  times: int = 1
  /// Shouts
  loud: bool = false
}

func main(args: List<string>) -> int needs { cli } {
  let options = match cli.parse<Options>(args) {
    case ok(options) => options
    case error(code) => return code
  }
  for i in 1..options.times {
    let text = "$i: hello ${options.name}, ${options.name.count} letters"
    cli.print(if options.loud { text.upper() } else { text })
  }
  if options.times > 2 { cli.complain("that was a lot") }
  print("${cli.name} ${cli.arguments.count} ${cli.is_terminal}")
  if options.times == 7 { cli.print("${[1, 2, 3][options.times]}") }
  return options.times
}
"#;
    const JOURNAL: &str = r#"
service journal {
  OWN
  func note(text: string) { print(text) }
}

app Notes { run = main }

func main(args: List<string>) -> int needs { journal } {
  journal.note("a")
  return 0
}
"#;
    let folder = Folder::new(&[
        ("tool.mos", TOOL),
        ("waits.mos", self::TOOL),
        ("page.mos", "app Page { window Main { Text(\"a\") } }"),
        (
            "opens.mos",
            &JOURNAL.replace("OWN", "mount { print(\"opens\") }"),
        ),
        (
            "begins.mos",
            &JOURNAL.replace(
                "OWN",
                "state first = begin()\n  func begin() -> int { print(\"begins\"); return 3 }",
            ),
        ),
    ]);
    let system = std::env::consts::OS;
    // Nothing may ask for a C compiler, not even whether there is one.
    let build = |file: &str| {
        let words = ["build", file, "--quick", "-t", system, "--out", "made"];
        let mut command = folder.command(&words);
        command.env("MOSAIC_CC", "/there/is/none");
        Ran::of(command.output().expect("the program starts"))
    };
    let ran = build("tool.mos");
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let program = folder.path().join("made").join("tool");
    for words in [
        &["Ada"][..],
        &["Zoë 👩‍👧", "--times", "3", "--loud"],
        &["Ada", "--times", "7"],
        &["Ada", "--times", "x"],
        &["Ada", "--tims", "3"],
        &["--help"],
        &[],
    ] {
        let mut command = Command::new(&program);
        command.args(words).stdin(Stdio::null());
        let made = Ran::of(command.output().expect("it starts"));
        let mut command = folder.command(&[&["run", "tool.mos", "--"], words].concat());
        command.stdin(Stdio::null());
        let right = Ran::of(command.output().expect("it starts"));
        assert_eq!(made.out, right.out, "{words:?}");
        // A program that was built says less about a stop, and ends with another code.
        if words.contains(&"7") {
            assert_eq!(made.code, Some(70), "{made:#?}");
            assert_eq!(right.code, Some(1), "{right:#?}");
            assert!(made.err.contains("list.index"), "{made:#?}");
            assert!(made.err.contains("tool.mos:27"), "{made:#?}");
        } else {
            assert_eq!(made.code, right.code, "{words:?}: {made:#?} {right:#?}");
            assert_eq!(made.err, right.err, "{words:?}");
        }
    }
    for (file, what) in [
        ("waits.mos", "that waits"),
        ("page.mos", "which show views"),
        // Machine code only calls its function, and would never print the first line.
        ("opens.mos", "services with a state"),
        ("begins.mos", "services with a state"),
    ] {
        let ran = build(file);
        assert_eq!(ran.code, Some(1), "{ran:#?}");
        let text = format!("{}{}", ran.out, ran.err);
        assert!(text.contains("machine code can't have this yet"), "{text}");
        assert!(text.contains(what), "{text}");
    }
}

#[test]
fn a_package_runs_too() {
    let folder = Folder::package("app Small { run = args => args.count }\n");
    let ran = folder.run(&["run", "--", "a", "--b"]);
    assert_eq!(ran.code, Some(2), "{ran:#?}");
    let ran = folder.run(&["run"]);
    assert_eq!(ran.code, Some(0), "{ran:#?}");
}

#[test]
fn has_nothing_around_it() {
    let folder = Folder::new(&[
        ("tool.mos", TOOL),
        ("page.mos", "app Page { window Main { Text(\"a\") } }"),
    ]);
    for words in [&["--hidden"][..], &["--target", "web"], &["--json"]] {
        let ran = folder.run(&[&["run", "tool.mos"], words].concat());
        assert_eq!(ran.code, Some(2), "{words:?}: {ran:#?}");
    }
    let ran = folder.run(&["build", "tool.mos", "--target", "web"]);
    assert_eq!(ran.code, Some(2), "{ran:#?}");
    assert!(ran.err.contains("no command line on `web`"), "{}", ran.err);
    // Nobody would get them.
    let ran = folder.run(&["run", "page.mos", "--hidden", "--", "--most", "2"]);
    assert_eq!(ran.code, Some(2), "{ran:#?}");
}
