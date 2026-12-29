//! What requests send and answers bring, against a server that sends bodies back. `mosaic_c` and `mosaic_js` do the same with a real one.

mod common;

use std::collections::VecDeque;
use std::rc::Rc;

use mosaic_check::Project;
use mosaic_interp::platform::{Answer, HttpResponse, Memory, OperationId, Platform, Request};
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::{Str, Trap};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::OptLevel;

/// A world with that server.
#[derive(Debug, Default)]
struct World {
    rest: Memory,
    answers: VecDeque<(OperationId, Answer)>,
}

/// What the server says to a path, with the type and the content of a request.
fn answer(path: &str, sent_type: Option<&str>, body: Vec<u8>) -> HttpResponse {
    let of = |status, body: &[u8]| (status, "text/plain", body.to_vec());
    let (status, type_, body) = match path {
        "same" => (200, sent_type.unwrap_or(""), body),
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
        url: Str::default(),
    }
}

impl Platform for World {
    fn random(&mut self) -> f64 {
        self.rest.random()
    }
    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let Request::Http {
            url, headers, body, ..
        } = request
        else {
            return self.rest.start(id, request);
        };
        let path = url.strip_prefix("http://server.example/");
        let is_type = |header: &&(Str, Str)| header.0.eq_ignore_ascii_case("content-type");
        let types: Vec<&str> = headers.iter().filter(is_type).map(|h| &*h.1).collect();
        assert!(types.len() < 2, "{types:?}");
        let answer = answer(path.expect("the server"), types.first().copied(), body);
        self.answers.push_back((id, Answer::Http(Ok(answer))));
        Ok(())
    }
    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.answers.pop_front().or_else(|| self.rest.finished())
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

#[test]
fn bodies_there_and_back() {
    let project = Project::single("bodies.mos", include_str!("http/bodies.mos"));
    let checked = mosaic_check::check(&project);
    let errors = checked.diagnostics.iter().filter(|d| d.is_error());
    let errors: String = errors
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(errors.is_empty(), "{errors}");
    let program = mono_with(checked.program, &MonoOptions::app()).expect("a program that ends");
    for level in [OptLevel::None, OptLevel::Release] {
        let program = Rc::new(common::optimized(&program, level));
        let world = Box::new(World::default());
        let mut session = Session::start(program, world, Setup::default(), common::options())
            .unwrap_or_else(|trap| panic!("{trap:?}"));
        for _ in 0..40 {
            session.advance(16.0).expect("it goes on");
        }
        let world = session.platform::<World>().expect("the world");
        let printed = world.rest.printed.join("\n") + "\n";
        assert_eq!(printed, include_str!("http/bodies.txt"), "{level:?}");
    }
}
