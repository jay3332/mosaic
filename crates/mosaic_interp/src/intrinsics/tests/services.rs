use std::slice::from_ref;
use std::time::Duration;

use mosaic_abi::Tap;
use mosaic_scene::Str;

use super::*;
use crate::platform::{Chosen, FileFailure, HttpFailure, HttpResponse, OperationId};

/// Calls a function that waits, and lets the platform finish it.
fn wait_for(library: &mut Library, name: &str, args: &mut [Value]) -> Result<Value, Trap> {
    let Some(Intrinsic::Later(run)) = find(name) else {
        panic!("no function {name} that waits")
    };
    let runtime = &mut library.runtime;
    let mut cx = Cx {
        runtime,
        outside: Outside::Nothing,
        scope: None,
        func: FuncId(0),
        span: Span::default(),
    };
    let (request, finish) = match run(&mut cx, args)? {
        Wait::Operation(request, finish) => (request, finish),
        Wait::Done(value) => return Ok(value),
        _ => panic!("{name} doesn't ask the platform"),
    };
    cx.platform().start(OperationId(1), request)?;
    let (id, answer) = cx.platform().finished().expect("an answer");
    assert_eq!(id, OperationId(1));
    finish(&mut cx, answer)
}

/// The world of a program with one function, which no library function here looks at.
fn library(change: impl FnOnce(&mut Memory)) -> Library {
    let mut builder = Builder::new();
    declare(&mut builder, "print", "s>v");
    let mut memory = Memory::default();
    change(&mut memory);
    Library {
        runtime: Runtime::bare(builder.finish(), memory),
    }
}

fn case(n: u32, payload: Vec<Value>) -> Value {
    Value::Enum(n, payload.into())
}

/// A file as programs see it, from the time 0.
fn file(path: &str, size: i64) -> Value {
    let name = path.rsplit('/').next().unwrap_or_default();
    Value::structure([
        path.into(),
        name.into(),
        Value::Int(size),
        Value::structure([Value::Float(0.0)]),
        false.into(),
    ])
}

#[test]
fn files() {
    let mut world = library(|_| {});
    let mut call = |name: &str, args: &[Value]| wait_for(&mut world, name, &mut args.to_vec());
    let path = Value::str("notes/a.txt");
    assert_eq!(
        call("files.read", from_ref(&path)),
        Ok(Value::error(case(0, vec![])))
    );
    assert_eq!(
        call("files.write", &[path.clone(), "hé".into(), true.into()]),
        Ok(Value::ok(Value::Void))
    );
    assert_eq!(
        call("files.read", from_ref(&path)),
        Ok(Value::ok("hé".into()))
    );
    assert_eq!(
        call("files.read_bytes", from_ref(&path)),
        Ok(Value::ok(Value::bytes(vec![b'h', 0xc3, 0xa9])))
    );
    assert_eq!(
        call("files.entries", &["notes/".into()]),
        Ok(Value::ok(vec![file("notes/a.txt", 3)].into()))
    );
    assert_eq!(
        call("files.entry", from_ref(&path)),
        Ok(Value::ok(file("notes/a.txt", 3)))
    );
    let part = [path.clone(), Value::Int(1), Value::Int(9), false.into()];
    assert_eq!(
        call("files.read_part", &part),
        Ok(Value::ok(Value::bytes(vec![0xc3, 0xa9])))
    );
    assert_eq!(
        call("files.whole_path", &["./new/../notes/b.db".into()]),
        Ok(Value::ok("/notes/b.db".into()))
    );
    assert_eq!(
        call("files.append", &["b".into(), Value::bytes(vec![7])]),
        Ok(Value::ok(Value::Void))
    );
    for (how, from, to, result) in [
        (0, "x/y", "", Value::ok(Value::Void)),
        (1, "b", "x/y/c", Value::ok(Value::Void)),
        (2, "x/y/c", "b", Value::ok(Value::Void)),
        (2, "b", "x/y/c", Value::error(case(3, vec![]))),
    ] {
        let args = [Value::Int(how), from.into(), to.into()];
        assert_eq!(call("files.alter", &args), Ok(result));
    }
    let differs = ["b".into(), true.into(), Value::Int(3), Value::Float(0.0)];
    assert_eq!(call("files.differs", &differs), Ok(Value::Void));
    assert_eq!(call("files.pick", &["".into(), true.into()]), Ok(strs(&[])));
    assert_eq!(
        call(
            "files.write_bytes",
            &[path.clone(), Value::bytes(vec![0xff]), true.into()]
        ),
        Ok(Value::ok(Value::Void))
    );
    assert_eq!(
        call("files.write", &[path.clone(), "x".into(), false.into()]),
        Ok(Value::error(case(3, vec![])))
    );
    let wrong = call("files.read", from_ref(&path)).unwrap();
    assert_eq!(
        (wrong.as_case(), wrong.as_payload()[0].as_case()),
        (1, 2),
        "not UTF-8 is `failed`"
    );
    assert_eq!(
        call("files.remove", from_ref(&path)),
        Ok(Value::ok(Value::Void))
    );
    assert_eq!(
        call("files.remove", from_ref(&path)),
        Ok(Value::error(case(0, vec![])))
    );
    assert_eq!(
        call("files.choose", &[strs(&["png"]), true.into()]),
        Ok(strs(&[]))
    );
    assert_eq!(
        call("files.save_as", &[path, Value::bytes(vec![])]),
        Ok(false.into())
    );
}

#[test]
fn chosen_files() {
    let given = |name: &str| (Str::new(name), Str::new("image/png"), vec![1, 2]);
    let mut world = library(|memory| {
        memory.choose_files(vec![given("a.png"), given("b.png")]);
        memory.choose_files(vec![given("a.png"), given("b.png")]);
        memory.choose_place("some/folder");
        memory.decide(true);
    });
    let mut args = [strs(&[]), Value::Bool(true)];
    assert_eq!(
        wait_for(&mut world, "files.choose", &mut args),
        Ok(vec![file("chosen/1/a.png", 2), file("chosen/2/b.png", 2)].into())
    );
    let mut args = [strs(&[]), Value::Bool(false)];
    assert_eq!(
        wait_for(&mut world, "files.choose", &mut args),
        Ok(vec![file("chosen/3/a.png", 2)].into())
    );
    let place = wait_for(&mut world, "files.pick", &mut ["a".into(), false.into()]);
    let place = place.unwrap().as_list().iter().next().unwrap();
    assert_eq!(place.as_struct()[0], Value::str("some/folder"));
    assert_eq!(place.as_struct()[1], Value::str("folder"));
    memory(&mut world)
        .change_file("a.txt", Some(b"by others".to_vec()))
        .unwrap();
    memory(&mut world).change_stored("key", Some("by others"));
    let unknown = Value::Float(f64::NEG_INFINITY);
    let mut args = ["a.txt".into(), false.into(), Value::Int(0), unknown];
    let changed = wait_for(&mut world, "files.differs", &mut args);
    assert_eq!(changed, Ok(Value::Void));
    let changed = wait_for(&mut world, "storage.changed", &mut ["key".into()]);
    assert_eq!(changed, Ok(Value::Void));
    let mut message = ["Done".into(), "".into(), "/done".into()];
    assert_eq!(
        wait_for(&mut world, "notifications.show", &mut message),
        Ok(true.into())
    );
    assert_eq!(
        wait_for(&mut world, "notifications.show", &mut message),
        Ok(false.into())
    );
    memory(&mut world).decide(true);
    let at = Value::structure([Value::Float(5000.0)]);
    let mut message = ["Tea".into(), "".into(), at, "tea".into(), "".into()];
    for who in [1, 2] {
        assert_eq!(
            wait_for(&mut world, "notifications.schedule", &mut message),
            Ok(case(who, vec![]))
        );
    }
    at_once(&mut world, "notifications.withdraw", &["tea".into()]);
    memory(&mut world).replies = [Chosen::Button(1), Chosen::Opened, Chosen::Closed].into();
    let buttons = Value::list(vec!["Yes".into(), "No".into()]);
    let mut message = ["Tea?".into(), "".into(), buttons, "".into(), "".into()];
    for number in [1, -1, -2, -3] {
        assert_eq!(
            wait_for(&mut world, "notifications.question", &mut message),
            Ok(Value::Int(number))
        );
    }
}

fn request(method: u32, url: &str, redirects: bool) -> [Value; 1] {
    let mut headers = Map::default();
    headers.insert("accept".into(), "text/plain".into());
    let timeout = 30_000.0;
    [Value::structure([
        url.into(),
        case(method, vec![]),
        headers.into(),
        Value::bytes(vec![0, 255]),
        timeout.into(),
        redirects.into(),
        Value::Int(1000),
    ])]
}

#[test]
fn http() {
    let url = "https://a.example/";
    let answer = |status, body: &[u8]| {
        let headers = [("X-A", "1"), ("x-a", "2"), ("B", "3")]
            .map(|(name, value)| (Str::new(name), Str::new(value)));
        Ok(HttpResponse {
            status,
            headers: headers.to_vec(),
            body: body.to_vec(),
            url: Str::default(),
            took: Duration::from_millis(5),
        })
    };
    let mut world = library(|memory| {
        let answers = [
            answer(204, &[0, 255]),
            answer(404, b"no"),
            Err(HttpFailure::Offline),
            Err(HttpFailure::Timeout),
            Err(HttpFailure::Other("why".to_owned())),
        ];
        answers
            .into_iter()
            .for_each(|answer| memory.answer_http("PATCH", url, answer));
    });
    let mut send = || wait_for(&mut world, "http.exchange", &mut request(3, url, true));
    let mut headers = Map::default();
    headers.insert("x-a".into(), "1, 2".into());
    headers.insert("b".into(), "3".into());
    // The library decides what a status means.
    for (status, body) in [(204, vec![0, 255]), (404, b"no".to_vec())] {
        assert_eq!(
            send(),
            Ok(Value::ok(Value::structure([
                Value::Int(status),
                headers.clone().into(),
                Value::bytes(body),
                url.into(),
                5.0.into(),
            ])))
        );
    }
    assert_eq!(send(), Ok(Value::error(case(0, vec![]))));
    assert_eq!(send(), Ok(Value::error(case(1, vec![]))));
    assert_eq!(send(), Ok(Value::error(case(3, vec!["why".into()]))));
    let other = wait_for(&mut world, "http.exchange", &mut request(0, url, false));
    assert_eq!(stop(other), Code::TestOutside, "GET has no answer");
    let sent = |method, redirects| Request::Http {
        method,
        url: Str::new(url),
        headers: vec![(Str::new("accept"), Str::new("text/plain"))],
        body: vec![0, 255],
        timeout: 30_000.0,
        redirects,
        most: 1000,
        line: 0,
    };
    let requests = &memory(&mut world).requests;
    assert_eq!(requests.first(), Some(&sent("PATCH", true)));
    assert_eq!(requests.last(), Some(&sent("GET", false)));
}

/// Calls a function that gives its result at once.
fn at_once(library: &mut Library, name: &str, args: &[Value]) -> Value {
    let Some(Intrinsic::Now(run)) = find(name) else {
        panic!("no function {name} that gives its result at once")
    };
    let runtime = &mut library.runtime;
    let mut cx = Cx {
        runtime,
        outside: Outside::Nothing,
        scope: None,
        func: FuncId(0),
        span: Span::default(),
    };
    run(&mut cx, &mut args.to_vec()).unwrap()
}

fn memory(library: &mut Library) -> &mut Memory {
    let platform: &mut dyn std::any::Any = library.runtime.platform();
    platform.downcast_mut().expect("the platform of the test")
}

#[test]
fn storage_clipboard_and_window() {
    let mut world = library(|_| {});
    let key = Value::str("key");
    assert_eq!(
        at_once(&mut world, "storage.get", from_ref(&key)),
        Value::None
    );
    at_once(&mut world, "storage.set", &[key.clone(), "value".into()]);
    assert_eq!(
        at_once(&mut world, "storage.get", from_ref(&key)),
        "value".into()
    );
    at_once(&mut world, "storage.remove", from_ref(&key));
    assert_eq!(at_once(&mut world, "storage.get", &[key]), Value::None);

    assert_eq!(
        wait_for(&mut world, "clipboard.read_text", &mut []),
        Ok(Value::None)
    );
    let copy = |world: &mut Library, text: &str| {
        wait_for(world, "clipboard.write_text", &mut [text.into()])
    };
    assert_eq!(copy(&mut world, "copied"), Ok(true.into()));
    memory(&mut world).clipboard_is_closed = true;
    assert_eq!(copy(&mut world, "refused"), Ok(false.into()));
    assert_eq!(
        wait_for(&mut world, "clipboard.read_text", &mut []),
        Ok("copied".into())
    );

    let ask = |world: &mut Library| wait_for(world, "notifications.request", &mut []);
    assert_eq!(ask(&mut world), Ok(false.into()));
    memory(&mut world).decide(true);
    assert_eq!(ask(&mut world), Ok(true.into()));
    assert_eq!(
        memory(&mut world).requests,
        [
            Request::ReadClipboard,
            Request::ReadClipboard,
            Request::AskToNotify,
            Request::AskToNotify,
        ]
    );

    for url in [
        "https://a.example",
        "HTTP://b.example",
        "mailto:a@b.example",
        "tel:1",
        "javascript:alert(1)",
        "file:///etc",
        "nothing",
        "",
    ] {
        at_once(&mut world, "window.open_url", &[url.into()]);
    }
    for tap in [2, 0] {
        at_once(&mut world, "haptics.tap", &[Value::case(tap, [])]);
    }
    at_once(&mut world, "print", &["line".into()]);
    assert_eq!(at_once(&mut world, "system.platform", &[]), "web".into());
    assert_eq!(at_once(&mut world, "system.language", &[]), "en-US".into());
    let first = at_once(&mut world, "random.float", &[]);
    assert_eq!(first, Random::new(1).float().into());

    let memory = memory(&mut world);
    assert_eq!(
        memory.opened,
        [
            "https://a.example",
            "HTTP://b.example",
            "mailto:a@b.example",
            "tel:1"
        ]
    );
    assert_eq!(memory.tapped, [Tap::Success, Tap::Selection]);
    assert_eq!(memory.printed, ["line"]);
    assert_eq!(memory.files.read("nothing"), Err(FileFailure::NotFound));
}
