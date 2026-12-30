//! Whole programs: the core in C, this library, and somebody who uses them.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;

use common::{command, example, expect, output, same};

/// Runs a program with a script, and again under valgrind if that is there, which must give the same.
fn played(name: &str, program: &Path, script: &Path) {
    let run = |mut command: Command| {
        let done = command
            .env("MOSAIC_SCRIPT", script)
            .output()
            .expect("it starts");
        output(name, &done)
    };
    let found = run(command(program));
    expect(name, &found);
    if common::has("valgrind") {
        same(name, &found, &run(common::checked(program)));
    }
}

fn play(name: &str) {
    if let Some(program) = example(name) {
        let script = Path::new(common::CRATE).join(format!("tests/scripts/{name}.txt"));
        played(name, &program, &script);
    }
}

#[test]
fn counter() {
    play("counter");
}

#[test]
fn todo() {
    play("todo");
}

#[test]
fn rows() {
    play("rows");
}

#[test]
fn compute() {
    play("compute");
}

/// Everything that `mosaic.h` promises is in the core or in this library.
#[test]
fn every_function_is_there() {
    let header = common::core().join("include/mosaic.h");
    let header = std::fs::read_to_string(header).expect("the core has headers");
    let names = header.lines().filter_map(|line| {
        let starts =
            line.starts_with(|c: char| c.is_ascii_lowercase()) && !line.starts_with("typedef");
        let before = line
            .split_once('(')
            .filter(|_| starts && line.contains(';'))?
            .0;
        before.rsplit([' ', '*']).next()
    });
    // Programs for the command line have a library of their own, and only those that show things in space have what paints them.
    const SPACE: &[&str] = &[
        "mos_about_model",
        "mos_number",
        "mos_number_color",
        "mos_set_numbers",
        "mos_space_use",
    ];
    let names: Vec<&str> = names
        .filter(|name| cfg!(feature = "command-line") || *name != "mos_main_line")
        .filter(|name| cfg!(feature = "space") || !SPACE.contains(name))
        .collect();
    assert!(names.len() > 100, "{names:?}");
    let list: Vec<String> = names
        .iter()
        .map(|name| format!("(void (*)(void)){name}"))
        .collect();
    let source = common::folder().join("everything.c");
    let text = format!(
        "#include \"mosaic/program.h\"\nstatic void (*const volatile all[])(void) = {{{}}};\nint main(void) {{ return !all[0]; }}\n",
        list.join(", ")
    );
    std::fs::write(&source, text).expect("the folder of the build can be written");
    if let Some(program) = common::program(&source) {
        output(
            "everything",
            &command(&program).output().expect("it starts"),
        );
    }
}

/// What claims a press is told that the press is over for all others, and that isn't for the one that has claimed it.
#[test]
fn a_gesture_that_is_alone_keeps_its_press() {
    let source = Path::new(common::CRATE).join("tests/c/gesture.c");
    let Some(program) = common::program(&source) else {
        return;
    };
    let script = common::folder().join("gesture.txt");
    let steps =
        "press 20,50\nhover 60,50\nhover 90,50\nrelease 90,50\npress 30,50\nrelease 30,50\n";
    std::fs::write(&script, steps).expect("the folder of the build can be written");
    let mut command = command(&program);
    let done = command.env("MOSAIC_SCRIPT", &script).output();
    let found = common::output("gesture", &done.expect("it starts"));
    let heard: Vec<&str> = found
        .lines()
        .filter(|line| !line.starts_with('>'))
        .collect();
    assert_eq!(
        heard,
        ["down 20", "move 60", "move 90", "up 90", "down 30", "up 30"]
    );
}

/// The first picture as a file: what `mosaic` tools and tests of programs use where there is no display.
#[test]
fn a_picture_without_a_display() {
    let Some(program) = example("hello") else {
        return;
    };
    let picture = |size: &str, dark: bool| {
        let file = common::folder().join(format!("hello-{size}-{dark}.png"));
        let mut command = command(&program);
        command
            .env("MOSAIC_PICTURE", &file)
            .env("MOSAIC_SIZE", size);
        if dark {
            command.env("MOSAIC_DARK", "1");
        }
        output("hello", &command.output().expect("it starts"));
        let bytes = std::fs::read(&file).expect("the picture is there");
        mosaic_paint::png::decode(&bytes).expect("it is a PNG file")
    };
    // Where something is that isn't background: left, top, right, bottom.
    let ink = |picture: &mosaic_paint::Pixmap| {
        let (width, height) = (picture.width(), picture.height());
        let background = picture.get(0, 0);
        let mut found = (width, height, 0, 0);
        for y in 0..height {
            for x in (0..width).filter(|x| picture.get(*x as i32, y as i32) != background) {
                found = (
                    found.0.min(x),
                    found.1.min(y),
                    found.2.max(x + 1),
                    found.3.max(y + 1),
                );
            }
        }
        found
    };
    let small = picture("300x100", false);
    assert_eq!((small.width(), small.height()), (300, 100));
    let (left, top, right, bottom) = ink(&small);
    // In the middle, up to what letters have around them.
    assert!(
        (left as i32 - (300 - right as i32)).abs() <= 4,
        "{left} {right}"
    );
    assert!(right - left > 120 && right - left < 200, "{left} {right}");
    assert!((15..30).contains(&(bottom - top)), "{top} {bottom}");
    // Twice the pixels for the same.
    let large = picture("300x100@2", false);
    assert_eq!((large.width(), large.height()), (600, 200));
    let (left2, _, right2, _) = ink(&large);
    assert!(left2.abs_diff(left * 2) <= 2 && right2.abs_diff(right * 2) <= 2);
    // Behind everything is `color.surface`, light or dark.
    assert_eq!(small.get(0, 0).to_le_bytes(), [0xfd, 0xfd, 0xff, 0xff]);
    let dark = picture("300x100", true);
    assert_eq!(dark.get(0, 0).to_le_bytes(), [0x0f, 0x12, 0x16, 0xff]);
}

#[test]
fn a_program_that_stops_says_why() {
    let source = Path::new(common::CRATE).join("tests/c/stops.c");
    let Some(program) = common::program(&source) else {
        return;
    };
    let script = common::folder().join("stops-script.txt");
    std::fs::write(&script, "click 10,10\n").expect("the folder of the build can be written");
    let run = |why: &str| {
        let mut command = command(&program);
        command.env("MOSAIC_SCRIPT", &script).env("WHY", why);
        let done = command.output().expect("it starts");
        assert_eq!(done.status.code(), Some(70), "{why}");
        String::from_utf8(done.stderr).expect("text")
    };
    assert_eq!(
        run("sum"),
        "stopped: int.overflow: the result is too large for its type, at stops.mos:7 in turn 1\n"
    );
    let watch = run("watch");
    assert!(
        watch.starts_with("stopped: turn.endless: ") && watch.contains("stops.mos:8"),
        "{watch}"
    );
    // The library says how much of the stack there is: the program stops before the system ends it.
    let depth = run("depth");
    assert!(
        depth.starts_with("stopped: program.too_deep: ") && depth.contains("stops.mos:9"),
        "{depth}"
    );
}

/// A server for one test. It answers each request on a thread, until the test is over.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port is free");
    let address = listener.local_addr().expect("it has a port");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || drop(answer(stream)));
        }
    });
    format!("http://{address}")
}

fn answer(stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut headers = Vec::new();
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        headers.push(line.trim().to_owned());
        line.clear();
    }
    let value = |name: &str| {
        let mut parts = headers.iter().filter_map(|line| line.split_once(": "));
        let found = parts.find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.map_or("", |(_, value)| value).to_owned()
    };
    let mut body = vec![0; value("content-length").parse().unwrap_or(0)];
    reader.read_exact(&mut body)?;
    let path = first.split(' ').nth(1).unwrap_or("");
    let path = path.split('?').next().unwrap_or("");
    let (status, more, text) = match path {
        "/hello" => (
            "200 OK",
            "X-Answer: yes\r\nX-Answer: no\r\n",
            "Grüße".to_owned(),
        ),
        // Bytes that aren't text, too.
        "/same" => {
            let type_ = value("content-type");
            let length = body.len();
            write!(
                &stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {type_}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )?;
            return (&stream).write_all(&body);
        }
        "/echo" => {
            let sent = format!(
                "{} {} by {} as {}: {}",
                first.trim(),
                value("x-sent"),
                value("user-agent"),
                value("content-type"),
                String::from_utf8_lossy(&body)
            );
            ("201 Created", "Content-Type: text/plain\r\n", sent)
        }
        "/trailer" => {
            let answer = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                          5\r\nhello\r\n0\r\nX-T: trailer\r\n\r\n";
            return (&stream).write_all(answer.as_bytes());
        }
        "/moved" => ("302 Found", "Location: /hello\r\n", String::new()),
        // It leads elsewhere and doesn't say where.
        "/nowhere" => ("302 Found", "", "nowhere".to_owned()),
        "/slow" => {
            // Until the other side has had enough.
            let _ = reader.read(&mut [0]);
            return Ok(());
        }
        _ => ("404 Not Found", "", "not here".to_owned()),
    };
    let mut stream = stream;
    let length = text.len();
    let text = if first.starts_with("HEAD ") {
        ""
    } else {
        &text
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{more}\r\n{text}"
    )
}

#[test]
fn services() {
    let source = Path::new(common::CRATE).join("tests/c/services.c");
    let Some(program) = common::program(&source) else {
        return;
    };
    let server = server();
    let script = common::folder().join("services-script.txt");
    // The clock stands still between commands, so a frame and a pause need one each. At the end the program closes its window.
    let commands = "finish\nwait 40\nfinish\ndone\nwait 40\n";
    std::fs::write(&script, commands).expect("the folder of the build can be written");
    let run = |mut command: Command, data: &Path| {
        let _ = std::fs::remove_dir_all(data.join("files"));
        let done = command
            .env("MOSAIC_SCRIPT", &script)
            .env("MOSAIC_DATA", data)
            .env("SERVER", &server)
            .env("NO_PROXY", "127.0.0.1")
            .output()
            .expect("it starts");
        let text = output("services", &done);
        assert_eq!(String::from_utf8_lossy(&done.stderr), "");
        // The first of what a command waits for can be there before the command is written.
        text.replace("> finish\n", "")
    };
    let data = common::folder().join("services-data");
    let first = run(command(&program), &data);
    expect("services", &first);
    // What it stored is there when it starts again, and nothing else is different.
    let second = run(command(&program), &data);
    let changed = |text: &str| text.replace("storage before: none", "storage before: first 🌱");
    same(
        "services again",
        &changed(&first).replace("storage: first 🌱", "storage: again"),
        &second,
    );
    if common::has("valgrind") {
        let data = common::folder().join("services-valgrind");
        same(
            "services under valgrind",
            &first,
            &run(common::checked(&program), &data),
        );
    }
}
