//! What requests send and answers bring, against a server that sends bodies back. `mosaic_c` and `mosaic_js` do the same with a real one.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Duration;

use mosaic_check::Project;
use mosaic_interp::platform::{Answer, HttpResponse, Memory, OperationId, Platform, Request};
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::{Str, Trap};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::OptLevel;

/// A world with that server.
#[derive(Debug, Default)]
struct World {
    rest: Memory,
    answers: VecDeque<(OperationId, Answer)>,
    /// The server takes 1000 bytes more each time that somebody looks, and never answers.
    is_silent: bool,
    left: i32,
    closed: Rc<RefCell<Vec<i32>>>,
}

/// What the server sees of a request besides its content.
struct Asked<'a> {
    method: &'a str,
    url: &'a str,
    path: &'a str,
    type_: Option<&'a str>,
    /// Which headers came along that not everybody may have.
    secrets: Vec<&'a str>,
}

/// What the server says.
fn answer(asked: &Asked<'_>, body: Vec<u8>) -> HttpResponse {
    let (path, sent_type) = (asked.path, asked.type_);
    let lead = |to: &str| (302, vec![("Location", to.to_owned())]);
    let moved = match path {
        "nowhere" => Some((302, vec![])),
        "round" => Some(lead("/round")),
        "slowly-round" => Some(lead("/slowly-round")),
        "file" => Some(lead("file:///etc/passwd")),
        "far" => Some(lead("http://other.example/seen")),
        "far-and-back" => Some(lead("http://other.example/back")),
        "back" => Some(lead("http://server.example/seen")),
        "seen" => {
            let (method, type_) = (asked.method, sent_type.unwrap_or("nothing"));
            let seen = format!("{method}, {type_}, {} bytes", body.len());
            Some((
                200,
                vec![("X-Seen", seen), ("X-Secrets", asked.secrets.join(" "))],
            ))
        }
        _ => path.strip_prefix("lead/").map(|status| {
            let status = status.parse().expect("a status");
            (status, vec![("Location", "/seen".to_owned())])
        }),
    };
    if let Some((status, headers)) = moved {
        let seen = headers.iter().find(|header| header.0 == "X-Seen");
        let body = seen.filter(|_| asked.method != "HEAD");
        return HttpResponse {
            status,
            body: body.map_or_else(Vec::new, |header| header.1.clone().into_bytes()),
            headers: headers
                .iter()
                .map(|(name, value)| (Str::new(name), Str::new(value)))
                .collect(),
            url: Str::new(asked.url),
            took: Duration::from_millis(if path == "slowly-round" { 100 } else { 0 }),
        };
    }
    let of = |status, body: &[u8]| (status, "text/plain", body.to_vec());
    let (status, type_, body) = match path {
        "same" => (200, sent_type.unwrap_or(""), body),
        "trailer" => of(200, b"hello"),
        "packed" => of(200, &b"x".repeat(1_000_000)),
        "mark" => of(200, b"\xef\xbb\xbfhi"),
        "none" => of(204, b""),
        "missing" => of(404, b"\xffno"),
        // The 64000th byte is the first half of a letter.
        "broken" => of(500, format!("a{}", "ä".repeat(40_000)).as_bytes()),
        other => panic!("nobody asks for {other}"),
    };
    let header = |name: &str, value: &str| (Str::new(name), Str::new(value));
    let mut headers = vec![header("Content-Type", type_)];
    headers.extend(sent_type.map(|sent| header("X-Sent-Type", sent)));
    HttpResponse {
        status,
        headers,
        body,
        url: Str::new(asked.url),
        took: Duration::ZERO,
    }
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        self.rest.random()
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if self.is_silent && matches!(request, Request::Http { .. }) {
            return Ok(());
        }
        let Request::Http {
            method,
            url,
            headers,
            body,
            redirects,
            ..
        } = request
        else {
            return self.rest.start(id, request);
        };
        assert!(!redirects, "the library follows by itself");
        let host = |name: &str| url.strip_prefix(&format!("http://{name}.example/") as &str);
        let path = host("server").or_else(|| host("other"));
        let path = path.expect("the server");
        let is_type = |header: &&(Str, Str)| header.0.eq_ignore_ascii_case("content-type");
        let types: Vec<&str> = headers.iter().filter(is_type).map(|h| &*h.1).collect();
        assert!(types.len() < 2, "{types:?}");
        let secrets = ["authorization", "cookie", "x-key"];
        let came = |secret: &&str| headers.iter().any(|h| h.0.eq_ignore_ascii_case(secret));
        let asked = Asked {
            method,
            url: &url,
            path,
            type_: types.first().copied(),
            secrets: secrets.into_iter().filter(came).collect(),
        };
        let answer = answer(&asked, body);
        self.answers.push_back((id, Answer::Http(Ok(answer))));
        Ok(())
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.answers.pop_front().or_else(|| self.rest.finished())
    }
    fn close_http(&mut self, line: i32) {
        self.closed.borrow_mut().push(line);
    }
    fn http_left(&mut self, _: i32) -> i32 {
        self.left += 1000;
        self.left
    }
    fn stored(&mut self, key: &str) -> Option<Str> {
        self.rest.stored(key)
    }
    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.rest.store(key, value);
    }
    fn copy_text(&mut self, text: &str) -> bool {
        self.rest.copy_text(text)
    }
    fn name(&self) -> &str {
        "linux"
    }
    fn language(&self) -> &str {
        self.rest.language()
    }
    fn print(&mut self, line: &str) {
        self.rest.print(line);
    }
}

fn program(source: &'static str) -> Program {
    let project = Project::single("bodies.mos", source);
    let checked = mosaic_check::check(&project);
    let errors = checked.diagnostics.iter().filter(|d| d.is_error());
    let errors: String = errors
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(errors.is_empty(), "{errors}");
    mono_with(checked.program, &MonoOptions::app()).expect("a program that ends")
}

/// Runs a program that asks the server, and looks at what it prints.
fn same_as(source: &'static str, expected: &str) {
    let program = program(source);
    for level in [OptLevel::None, OptLevel::Release] {
        let program = Rc::new(common::optimized(&program, level));
        let world = Box::new(World::default());
        let mut session = Session::start(program, world, Setup::default(), common::options())
            .unwrap_or_else(|trap| panic!("{trap:?}"));
        for _ in 0..400 {
            session.advance(16.0).expect("it goes on");
        }
        let world = session.platform::<World>().expect("the world");
        let printed = world.rest.printed.join("\n") + "\n";
        assert_eq!(printed, expected, "{level:?}");
    }
}

#[test]
fn bodies_there_and_back() {
    same_as(
        include_str!("http/bodies.mos"),
        include_str!("http/bodies.txt"),
    );
}

#[test]
fn answers_that_lead_elsewhere() {
    same_as(
        include_str!("http/elsewhere.mos"),
        include_str!("http/elsewhere.txt"),
    );
}

const SENDS: &str = r#"
import std.http.{Request}

component Main {
  consume http, clock
  state sent = 0b
  mount {
    let film = Request("http://server.example/film", method: .post, body: .text("x".repeated(9000)))
    let _ = await http.upload(film, sent: next => sent = next.done)
  }
  Text("Sent: $sent")
}

app Sends {
  window First { Main() }
}
"#;

#[test]
fn a_recording_knows_what_has_left() {
    let program = Rc::new(program(SENDS));
    let world = Box::new(World {
        is_silent: true,
        ..World::default()
    });
    let session = Session::record(program.clone(), world, Setup::default(), common::options());
    let mut session = session.unwrap();
    session.advance(500.0).unwrap();
    assert!(!session.tree().contains("Sent: 0"), "{}", session.tree());
    let recording = session.recording().unwrap();
    let mut again = Session::replay(program, &recording, common::options()).unwrap();
    assert_eq!(again.tree(), session.tree());
    assert_eq!(again.snapshot(), session.snapshot());
}

#[test]
fn no_connection_from_before_stays_open() {
    let closed = Rc::<RefCell<Vec<i32>>>::default();
    let world = Box::new(World {
        is_silent: true,
        closed: closed.clone(),
        ..World::default()
    });
    let before = Rc::new(program(SENDS));
    let session = Session::start(before.clone(), world, Setup::default(), common::options());
    let mut session = session.unwrap();
    session.advance(500.0).unwrap();
    assert!(closed.borrow().is_empty());
    let snapshot = session.snapshot();
    // The library has a `defer` for it, which runs before the program changes.
    session.reload(before).unwrap();
    assert_eq!(*closed.borrow(), [1]);
    // Going back runs no code of what was there.
    session.advance(500.0).unwrap();
    session.restore(&snapshot).unwrap();
    assert_eq!(*closed.borrow(), [1, 1]);
}
