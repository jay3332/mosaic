//! Functions of the services that reach the world outside, which is [`crate::platform::Platform`].

use mosaic_abi::Tap;

use super::Intrinsic::{Later, Now};
use super::{Finish, Table, Wait};
use crate::platform::{Alteration, Answer, FileEntry, FileFailure, HttpFailure, Request};
use crate::runtime::FocusWish;
use crate::{Code, Cx, Map, Str, Trap, Value};

type Result<T = Value> = std::result::Result<T, Trap>;

/// A function without a result that never stops.
macro_rules! act {
    (|$cx:ident, $args:ident| $step:expr) => {
        Now(|$cx, $args| {
            $step;
            Ok(Value::Void)
        })
    };
}

pub(super) const TABLE: &Table = &[
    ("cli.chunk", Later(|_, _| wait(Request::ReadInput, text))),
    (
        "cli.fact",
        Now(|cx, a| Ok(cx.platform().is_so(a[0].as_case()).into())),
    ),
    (
        "cli.finish",
        act!(|cx, a| cx.platform().finish(a[0].as_int() as u8)),
    ),
    (
        "cli.given",
        Now(|cx, _| {
            let all = cx.platform().arguments().into_iter();
            Ok(Value::list(all.map(Value::Str).collect()))
        }),
    ),
    ("cli.leave", act!(|cx, _a| cx.platform().leave_prompt())),
    (
        "cli.put",
        act!(|cx, a| cx.platform().write(a[0].as_str(), a[1].as_bool())),
    ),
    (
        "cli.screen",
        Later(|_, _| wait(Request::ShowAtPrompt, agreed)),
    ),
    (
        "clipboard.read_picture",
        Later(|_, _| wait(Request::ReadPicture, picture)),
    ),
    (
        "clipboard.read_text",
        Later(|_, _| wait(Request::ReadClipboard, text)),
    ),
    ("clipboard.write_picture", Later(copy_picture)),
    (
        "clipboard.write_text",
        Later(|cx, a| Ok(Wait::Done(cx.platform().copy_text(a[0].as_str()).into()))),
    ),
    (
        "doorway.close",
        act!(|cx, a| cx.platform().close_door(a[0].as_int() as i32)),
    ),
    (
        "doorway.hear",
        Later(|_, a| wait(Request::Hear(a[0].as_int() as i32), text)),
    ),
    (
        "doorway.open",
        Now(|cx, a| {
            let (path, language, text) = (a[0].as_str(), a[1].as_str(), a[2].as_str());
            let port = cx.platform().open_door(path, language, text);
            Ok(i64::from(port.unwrap_or(0)).into())
        }),
    ),
    ("files.alter", Later(alter)),
    ("files.append", Later(append)),
    ("files.choose", Later(choose)),
    ("files.differs", Later(differs)),
    (
        "files.entries",
        Later(|_, a| wait(Request::Entries(path(a)), entries)),
    ),
    (
        "files.entry",
        Later(|_, a| wait(Request::Entry(path(a)), entry)),
    ),
    ("files.pick", Later(pick)),
    (
        "files.read",
        Later(|_, a| wait(Request::ReadFile(path(a)), text_of_file)),
    ),
    (
        "files.read_bytes",
        Later(|_, a| wait(Request::ReadFile(path(a)), bytes_of_file)),
    ),
    ("files.read_part", Later(read_part)),
    (
        "files.remove",
        Later(|_, a| wait(Request::RemoveFile(path(a)), nothing)),
    ),
    (
        "files.save_as",
        Later(|_, a| wait(Request::SaveAs(path(a), bytes(&a[1])), agreed)),
    ),
    (
        "files.write",
        Later(|cx, a| write(cx, a, a[1].as_str().as_bytes().to_vec())),
    ),
    (
        "files.write_bytes",
        Later(|cx, a| write(cx, a, bytes(&a[1]))),
    ),
    ("focus.back", act!(|cx, _a| cx.focus(FocusWish::Back))),
    ("focus.clear", act!(|cx, _a| cx.focus(FocusWish::Clear))),
    (
        "focus.to",
        act!(|cx, a| cx.focus(FocusWish::To(a[0].as_str().clone()))),
    ),
    (
        "haptics.tap",
        act!(|cx, a| {
            if let Some(tap) = Tap::from_u8(a[0].as_case() as u8) {
                cx.platform().tap(tap);
            }
        }),
    ),
    ("http.exchange", Later(|_, a| send(&a[0], 0))),
    (
        "http.hang_up",
        Now(|cx, a| {
            let line = a[0].as_int() as i32;
            let open = &mut cx.runtime.http_lines.open;
            if let Some(at) = open.iter().position(|other| *other == line) {
                open.swap_remove(at);
                cx.platform().close_http(line);
            }
            Ok(Value::Void)
        }),
    ),
    (
        "http.hear",
        Later(|_, a| {
            let line = a[0].as_int() as i32;
            let timeout = a[1].as_float();
            wait(Request::HttpPart { line, timeout }, http_part)
        }),
    ),
    (
        "http.is_there",
        Now(|cx, a| {
            let line = a[0].as_int() as i32;
            Ok(cx.runtime.http_lines.open.contains(&line).into())
        }),
    ),
    (
        "http.left",
        Now(|cx, a| {
            let left = cx.platform().http_left(a[0].as_int() as i32);
            Ok(Value::Int(left.into()))
        }),
    ),
    (
        "http.new_line",
        Now(|cx, _| {
            let lines = &mut cx.runtime.http_lines;
            lines.last += 1;
            Ok(Value::Int(lines.last.into()))
        }),
    ),
    (
        "http.open",
        Later(|cx, a| {
            let line = a[0].as_int() as i32;
            let open = &mut cx.runtime.http_lines.open;
            if !open.contains(&line) {
                open.push(line);
            }
            send(&a[1], line)
        }),
    ),
    ("notifications.question", Later(question)),
    (
        "notifications.request",
        Later(|_, _| wait(Request::AskToNotify, agreed)),
    ),
    ("notifications.schedule", Later(schedule)),
    ("notifications.show", Later(notify)),
    (
        "notifications.withdraw",
        act!(|cx, a| cx.platform().withdraw(a[0].as_str())),
    ),
    ("next_turn", Later(|_, _| Ok(Wait::Done(Value::Void)))),
    (
        "open_window",
        Now(|cx, a| {
            let asked = u32::try_from(a[0].as_int()).ok();
            let window = asked.or_else(|| cx.left_window());
            Ok(window
                .is_some_and(|window| cx.platform().open_window(window))
                .into())
        }),
    ),
    ("page_is_on_apple", Now(|_, _| Ok(false.into()))),
    (
        "random.float",
        Now(|cx, _| Ok(cx.platform().random().into())),
    ),
    ("random.fresh", Now(fresh)),
    ("share.send", Later(share)),
    (
        "speech.utter",
        Later(|_, a| {
            let request = Request::Speak {
                text: a[0].as_str().clone(),
                language: a[1].as_str().clone(),
            };
            wait(request, |_, answer| match answer {
                Answer::Spoken(how) => Ok(Value::case(how as u32, [])),
                other => wrong(&other),
            })
        }),
    ),
    (
        "storage.changed",
        Later(|_, a| wait(Request::StoredChanged(path(a)), changed)),
    ),
    (
        "storage.get",
        Now(|cx, a| Ok(cx.platform().stored(a[0].as_str()).map(Value::Str).into())),
    ),
    (
        "storage.remove",
        act!(|cx, a| cx.runtime.store(a[0].as_str(), None)),
    ),
    (
        "storage.set",
        act!(|cx, a| cx.runtime.store(a[0].as_str(), Some(a[1].as_str()))),
    ),
    (
        "system.language",
        Now(|cx, _| Ok(cx.platform().language().into())),
    ),
    (
        "system.platform",
        Now(|cx, _| Ok(cx.platform().name().into())),
    ),
    (
        "window.announce",
        Now(|cx, a| {
            let window = cx.window();
            let can_be_heard = cx.platform().name() != "terminal";
            cx.runtime
                .say(window, a[0].as_str().clone(), a[1].as_bool());
            Ok(can_be_heard.into())
        }),
    ),
    (
        "window.close",
        act!(|cx, _a| {
            let window = cx.window();
            cx.platform().close_window(window);
        }),
    ),
    ("window.closing", Later(|_, _| Ok(Wait::Closing))),
    (
        "window.keep_awake",
        Later(|cx, _| {
            let window = cx.window();
            wait(Request::KeepAwake { window }, |_, answer| match answer {
                Answer::NotAwake(why) => Ok(Value::case(why as u32, [])),
                other => wrong(&other),
            })
        }),
    ),
    (
        "window.menu_choice",
        Later(|cx, a| {
            let request = Request::MenuChoice {
                window: cx.window(),
                view: cx.view(),
                menus: a[0].as_str().clone(),
            };
            wait(request, text)
        }),
    ),
    ("window.open_url", Now(open_url)),
    (
        "window.set_full_screen",
        Later(|cx, a| {
            let (window, on) = (cx.window(), a[0].as_bool());
            wait(Request::FullScreen { window, on }, agreed)
        }),
    ),
];

fn wait(request: Request, finish: Finish) -> Result<Wait> {
    Ok(Wait::Operation(request, finish))
}

fn write(cx: &mut Cx<'_>, args: &[Value], data: Vec<u8>) -> Result<Wait> {
    let request = Request::WriteFile {
        path: path(args),
        data,
        overwrite: args[2].as_bool(),
        time: super::core::system_time(cx),
    };
    wait(request, nothing)
}

fn path(args: &[Value]) -> Str {
    args[0].as_str().clone()
}

fn bytes(value: &Value) -> Vec<u8> {
    value.as_list().to_bytes().into_owned()
}

fn fresh(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let bytes = usize::try_from(args[0].as_int()).unwrap_or(0);
    let secret = cx.platform().secret(bytes);
    let secret =
        secret.ok_or_else(|| Trap::new(Code::Panic, "the system gives no random numbers"))?;
    cx.runtime.keep_secret(&secret);
    Ok(secret.as_str().into())
}

/// Something answered another question than the one that was asked.
#[cold]
fn wrong(answer: &Answer) -> ! {
    panic!("the platform gave {answer:?} for another kind of request")
}

fn open_url(cx: &mut Cx<'_>, args: &mut [Value]) -> Result {
    let url = args[0].as_str();
    let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
    if ["https", "http", "mailto", "tel"]
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
    {
        cx.platform().open_url(url);
    }
    Ok(Value::Void)
}

/// `Sent` is `url`, `method`, `headers`, `body`, `timeout`, `redirects` and `most`. With a `line`, the answer comes in parts.
fn send(request: &Value, line: i32) -> Result<Wait> {
    const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
    let request = request.as_struct();
    let headers = request[2].as_map().iter();
    let request = Request::Http {
        method: METHODS[request[1].as_case() as usize],
        url: request[0].as_str().clone(),
        headers: headers
            .map(|(name, value)| (name.as_str().clone(), value.as_str().clone()))
            .collect(),
        body: bytes(&request[3]),
        timeout: request[4].as_float(),
        redirects: request[5].as_bool(),
        most: request[6].as_int() as usize,
        line,
    };
    wait(request, received)
}

/// `Received` is `status`, `headers`, `body`, `url` and `took`.
fn received(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Http(answer) = answer else {
        wrong(&answer)
    };
    Ok(match answer {
        Ok(answer) => {
            let mut map = Map::default();
            for (name, value) in answer.headers {
                // Upper and lower case mean the same in HTTP, and browsers give lower case.
                let name = Value::str(&name.to_ascii_lowercase());
                let value = match map.get(&name) {
                    // Several headers with one name mean the same as one with a list.
                    Some(before) => Value::str(&format!("{}, {value}", before.as_str())),
                    None => Value::Str(value),
                };
                map.insert(name, value);
            }
            Value::ok(Value::structure([
                Value::Int(answer.status.into()),
                map.into(),
                Value::bytes(answer.body),
                answer.url.into(),
                (answer.took.as_secs_f64() * 1000.0).into(),
            ]))
        }
        Err(failure) => http_error(failure),
    })
}

/// The next bytes of an answer.
fn http_part(_: &mut Cx<'_>, answer: Answer) -> Result {
    match answer {
        Answer::HttpPart(Ok(bytes)) => Ok(Value::ok(Value::bytes(bytes))),
        Answer::HttpPart(Err(failure)) => Ok(http_error(failure)),
        other => wrong(&other),
    }
}

/// The cases of `HttpError`.
fn http_error(failure: HttpFailure) -> Value {
    Value::error(match failure {
        HttpFailure::Offline => Value::case(0, []),
        HttpFailure::Timeout => Value::case(1, []),
        HttpFailure::Other(message) => Value::case(3, [message.into()]),
    })
}

/// The `Result` of something with a file. The cases of `FileError` are `not_found`, `denied`, `failed` and `already_exists`.
fn file<T>(answer: std::result::Result<T, FileFailure>, value: impl FnOnce(T) -> Result) -> Result {
    match answer {
        Ok(content) => value(content),
        Err(FileFailure::NotFound) => Ok(Value::error(Value::case(0, []))),
        Err(FileFailure::Denied) => Ok(Value::error(Value::case(1, []))),
        Err(FileFailure::Other(message)) => Ok(failed(&message)),
        Err(FileFailure::AlreadyExists) => Ok(Value::error(Value::case(3, []))),
    }
}

fn failed(message: &str) -> Value {
    Value::error(Value::case(2, [message.into()]))
}

fn text_of_file(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Bytes(answer) = answer else {
        wrong(&answer)
    };
    file(answer, |bytes| match String::from_utf8(bytes) {
        Ok(text) => Ok(Value::ok(text.into())),
        Err(_) => Ok(failed("The file isn't text in UTF-8")),
    })
}

fn bytes_of_file(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Bytes(answer) = answer else {
        wrong(&answer)
    };
    file(answer, |bytes| Ok(Value::ok(Value::bytes(bytes))))
}

fn nothing(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Done(answer) = answer else {
        wrong(&answer)
    };
    file(answer, |()| Ok(Value::ok(Value::Void)))
}

fn changed(_: &mut Cx<'_>, answer: Answer) -> Result {
    match answer {
        Answer::Changed => Ok(Value::Void),
        other => wrong(&other),
    }
}

/// A `File` of the library.
pub(crate) fn file_value(file: FileEntry) -> Value {
    let changed = file.changed.map(|ms| Value::structure([Value::Float(ms)]));
    Value::structure([
        file.path.into(),
        file.name.into(),
        Value::Int(file.size.try_into().unwrap_or(i64::MAX)),
        Value::option(changed),
        file.is_folder.into(),
    ])
}

fn file_list(files: Vec<FileEntry>) -> Value {
    Value::list(files.into_iter().map(file_value).collect())
}

fn entry(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Entry(answer) = answer else {
        wrong(&answer)
    };
    file(answer, |entry| Ok(Value::ok(file_value(entry))))
}

fn entries(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Entries(answer) = answer else {
        wrong(&answer)
    };
    file(answer, |entries| Ok(Value::ok(file_list(entries))))
}

fn chosen(_: &mut Cx<'_>, answer: Answer) -> Result {
    match answer {
        Answer::Files(files) => Ok(file_list(files)),
        other => wrong(&other),
    }
}

fn agreed(_: &mut Cx<'_>, answer: Answer) -> Result {
    match answer {
        Answer::Agreed(agreed) => Ok(agreed.into()),
        other => wrong(&other),
    }
}

fn text(_: &mut Cx<'_>, answer: Answer) -> Result {
    match answer {
        Answer::Text(text) => Ok(text.map(Value::Str).into()),
        other => wrong(&other),
    }
}

/// Every reason why there is none is the same for a program.
fn picture(_: &mut Cx<'_>, answer: Answer) -> Result {
    let Answer::Bytes(answer) = answer else {
        wrong(&answer)
    };
    Ok(answer.ok().map(Value::bytes).into())
}

/// Other programs would only find out that it is no PNG when they paste it.
fn copy_picture(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let data = bytes(&args[0]);
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(Wait::Done(false.into()));
    }
    wait(Request::CopyPicture(data), agreed)
}

fn choose(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let types = args[0]
        .as_list()
        .iter()
        .map(|ending| ending.as_str().clone())
        .collect();
    let many = args[1].as_bool();
    wait(Request::ChooseFiles { types, many }, chosen)
}

/// `files.choose_folder` and `files.choose_place`
fn pick(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = if args[1].as_bool() {
        Request::ChooseFolder
    } else {
        Request::ChoosePlace(path(args))
    };
    wait(request, chosen)
}

fn read_part(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = Request::ReadPart {
        path: path(args),
        from: args[1].as_int(),
        to: args[2].as_int(),
        whole_lines: args[3].as_bool(),
    };
    wait(request, bytes_of_file)
}

fn append(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = Request::AppendFile {
        path: path(args),
        data: bytes(&args[1]),
        time: super::core::system_time(cx),
    };
    wait(request, nothing)
}

/// `files.make_folder`, `move` and `copy`, by the number that the library has for each
fn alter(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = Request::AlterFiles {
        how: match args[0].as_int() {
            0 => Alteration::MakeFolder,
            1 => Alteration::Move,
            2 => Alteration::Copy,
            _ => Alteration::Replace,
        },
        from: args[1].as_str().clone(),
        to: args[2].as_str().clone(),
        time: super::core::system_time(cx),
    };
    wait(request, nothing)
}

/// `files.changed`
fn differs(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = if args[1].as_bool() {
        let (size, time) = (args[2].as_int(), args[3].as_float());
        let time = time.is_finite().then_some(time);
        Request::FileDiffers(path(args), size.max(0).cast_unsigned(), time)
    } else {
        Request::FileChanged(path(args))
    };
    wait(request, changed)
}

fn notify(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let [title, text, to] = [0, 1, 2].map(|i| args[i].as_str().clone());
    wait(Request::Notify { title, text, to }, agreed)
}

/// `notifications.ask`
fn question(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let [title, text, to, id] = [0, 1, 3, 4].map(|i| args[i].as_str().clone());
    let buttons = args[2].as_list().iter();
    let request = Request::Question {
        title,
        text,
        buttons: buttons.map(|label| label.as_str().clone()).collect(),
        to,
        id,
    };
    wait(request, |_, answer| match answer {
        Answer::Chosen(what) => Ok(Value::Int(what.number().into())),
        other => wrong(&other),
    })
}

fn schedule(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let [title, text, id, to] = [0, 1, 3, 4].map(|i| args[i].as_str().clone());
    let at = args[2].as_struct()[0].as_float();
    let request = Request::Schedule {
        title,
        text,
        at,
        id,
        to,
    };
    wait(request, |_, answer| match answer {
        Answer::Scheduled(who) => Ok(Value::case(who as u32, [])),
        other => wrong(&other),
    })
}

fn share(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let [text, title, url] = [0, 1, 2].map(|i| args[i].as_str().clone());
    wait(
        Request::Share { text, title, url },
        |_, answer| match answer {
            Answer::Shared(how) => Ok(Value::case(how as u32, [])),
            other => wrong(&other),
        },
    )
}
