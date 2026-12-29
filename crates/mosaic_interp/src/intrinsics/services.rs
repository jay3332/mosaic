//! Functions of the services that reach the world outside, which is [`crate::platform::Platform`].

use super::Intrinsic::{Later, Now};
use super::{Finish, Table, Wait};
use crate::platform::{
    Alteration, Answer, FileEntry, FileFailure, HttpFailure, HttpResponse, Request,
};
use crate::runtime::FocusWish;
use crate::{Cx, Map, Str, Trap, Value};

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
        "clipboard.read_text",
        Later(|_, _| wait(Request::ReadClipboard, text)),
    ),
    (
        "clipboard.write_text",
        Later(|cx, a| Ok(Wait::Done(cx.platform().copy_text(a[0].as_str()).into()))),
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
    ("http.send", Later(send)),
    (
        "notifications.ask",
        Later(|_, _| wait(Request::AskToNotify, agreed)),
    ),
    ("notifications.show", Later(notify)),
    ("next_turn", Later(|_, _| Ok(Wait::Done(Value::Void)))),
    (
        "random.float",
        Now(|cx, _| Ok(cx.platform().random().into())),
    ),
    ("share.send", Later(share)),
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
        "window.close",
        act!(|cx, _a| {
            let window = cx.window();
            cx.platform().close_window(window);
        }),
    ),
    ("window.closing", Later(|_, _| Ok(Wait::Closing))),
    ("window.open_url", Now(open_url)),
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

/// `Request` is `url`, `method`, `headers`, `body`, `timeout` and `redirects`.
fn send(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
    let request = args[0].as_struct();
    let headers = request[2].as_map().iter();
    let mut headers: Vec<(Str, Str)> = headers
        .map(|(name, value)| (name.as_str().clone(), value.as_str().clone()))
        .collect();
    let body = request[3].as_str().clone();
    let has_type = |h: &(Str, Str)| h.0.eq_ignore_ascii_case("content-type");
    if !body.is_empty() && !headers.iter().any(has_type) {
        let text = "text/plain;charset=UTF-8";
        headers.push((Str::new("content-type"), Str::new(text)));
    }
    let redirects = request[5].as_bool();
    let request = Request::Http {
        method: METHODS[request[1].as_case() as usize],
        url: request[0].as_str().clone(),
        headers,
        body,
        timeout: request[4].as_float(),
        redirects,
    };
    // Somebody who doesn't follow redirects wants to see them.
    let finish: Finish = if redirects {
        |_, answer| Ok(response(answer, |_| false))
    } else {
        |_, answer| Ok(response(answer, leads_on))
    };
    wait(request, finish)
}

/// Whether an answer names another address, where the program should ask.
fn leads_on(answer: &HttpResponse) -> bool {
    let has_place = |(name, _): &(Str, Str)| name.eq_ignore_ascii_case("location");
    matches!(answer.status, 301 | 302 | 303 | 307 | 308) && answer.headers.iter().any(has_place)
}

/// The result of `http.send`: an error for all statuses outside 200 to 299, but for answers that are `wanted` too.
fn response(answer: Answer, wanted: fn(&HttpResponse) -> bool) -> Value {
    let answer = match answer {
        Answer::Http(answer) => answer,
        other => wrong(&other),
    };
    // The cases of `HttpError`.
    match answer {
        Ok(answer) if (200..300).contains(&answer.status) || wanted(&answer) => {
            let HttpResponse {
                status,
                headers,
                body,
                url,
            } = answer;
            let mut map = Map::default();
            for (name, value) in headers {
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
                Value::Int(status.into()),
                map.into(),
                body.into(),
                url.into(),
            ]))
        }
        Ok(HttpResponse { status, body, .. }) => {
            Value::error(Value::case(2, [Value::Int(status.into()), body.into()]))
        }
        Err(HttpFailure::Offline) => Value::error(Value::case(0, [])),
        Err(HttpFailure::Timeout) => Value::error(Value::case(1, [])),
        Err(HttpFailure::Other(message)) => Value::error(Value::case(3, [message.into()])),
    }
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

/// `files.make_folder`, `move` and `copy`
fn alter(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait> {
    let request = Request::AlterFiles {
        how: match args[0].as_int() {
            0 => Alteration::MakeFolder,
            1 => Alteration::Move,
            _ => Alteration::Copy,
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
    let [title, text] = [0, 1].map(|i| args[i].as_str().clone());
    wait(Request::Notify { title, text }, agreed)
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
