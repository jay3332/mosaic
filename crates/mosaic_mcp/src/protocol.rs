//! Messages: JSON-RPC, and what the two kinds of clients say with it.
//!
//! Since the revision of July 2026, every request says itself which revision it speaks. Older clients say it once, with
//! `initialize`. Both are served, because agents change over one by one.

use mosaic_base::json::Json;
use mosaic_base::obj;

/// The revision without a beginning, in which every request stands for itself.
pub const MODERN: &str = "2026-07-28";

/// The revisions that begin with `initialize`, the newest first. The one of March 2025 isn't here because it wants servers to
/// take several messages at once, which the next one took back. Its clients speak the one before, too.
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2024-11-05"];

/// The fields in `_meta` that a request says its revision with.
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
/// The field in `_meta` that tells which program has answered.
const SERVER: &str = "io.modelcontextprotocol/serverInfo";

/// How a client speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Era {
    /// It says its revision with every request.
    Modern,
    /// It has begun with `initialize`.
    Legacy,
}

/// Something that a client has sent.
#[derive(Clone, PartialEq, Debug)]
pub enum Message {
    /// It waits for an answer.
    Request(Request),
    /// It doesn't.
    Notification {
        /// What it is about.
        method: String,
        /// More about it.
        params: Json,
    },
    /// An answer to something that this server has never asked.
    Answer,
}

/// A request.
#[derive(Clone, PartialEq, Debug)]
pub struct Request {
    /// What the answer has to name: a text or a whole number.
    pub id: Json,
    /// What to do.
    pub method: String,
    /// With what. An object, or null.
    pub params: Json,
}

/// Why a message has no result. This is for the program that has sent it: what a model can do something about is the result
/// of a tool instead.
#[derive(Clone, PartialEq, Debug)]
pub struct Problem {
    /// The number that says what kind of problem it is.
    pub code: i32,
    /// The same for people.
    pub message: String,
    /// More for programs, or null.
    pub data: Json,
}

impl Problem {
    pub const NOT_JSON: i32 = -32700;
    pub const NOT_A_REQUEST: i32 = -32600;
    pub const NO_METHOD: i32 = -32601;
    pub const PARAMS: i32 = -32602;
    pub const INTERNAL: i32 = -32603;
    pub const HEADERS: i32 = -32020;
    pub const VERSION: i32 = -32022;
    /// What clients of the older revisions expect for a resource that isn't there.
    pub const NO_RESOURCE_LEGACY: i32 = -32002;

    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: Json::Null,
        }
    }
}

/// Reads a message. When it is none, the problem comes with the number of the request if that much can be seen.
pub fn read(text: &[u8]) -> Result<Message, (Json, Problem)> {
    let broken = |message: String| (Json::Null, Problem::new(Problem::NOT_JSON, message));
    let text = std::str::from_utf8(text).map_err(|error| broken(error.to_string()))?;
    let json = Json::parse(text).map_err(broken)?;
    let wrong =
        |id: &Json, message: &str| (id.clone(), Problem::new(Problem::NOT_A_REQUEST, message));
    if let Json::Arr(_) = json {
        return Err(wrong(&Json::Null, "send one message at a time"));
    }
    let given = json.get("id");
    let id = given.filter(|id| is_id(id)).unwrap_or(&Json::Null);
    if json.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
        return Err(wrong(id, "a message needs `\"jsonrpc\": \"2.0\"`"));
    }
    let Some(method) = json.get("method") else {
        let is_answer = json.get("result").or(json.get("error")).is_some();
        return if is_answer {
            Ok(Message::Answer)
        } else {
            Err(wrong(id, "a message needs a `method`"))
        };
    };
    let Some(method) = method.as_str() else {
        return Err(wrong(id, "`method` has to be a text"));
    };
    let params = json.get("params").cloned().unwrap_or_default();
    if !matches!(params, Json::Obj(_) | Json::Null) {
        return Err(wrong(id, "`params` has to be an object"));
    }
    let method = method.to_owned();
    match given {
        None => Ok(Message::Notification { method, params }),
        Some(Json::Null) => Err(wrong(id, "`id` can't be null")),
        Some(_) if *id == Json::Null => Err(wrong(
            id,
            "`id` has to be a text or a whole number below 2^53",
        )),
        Some(id) => Ok(Message::Request(Request {
            id: id.clone(),
            method,
            params,
        })),
    }
}

/// Whether an answer can name this. Larger numbers would come back as others.
fn is_id(id: &Json) -> bool {
    match id {
        Json::Str(_) => true,
        _ => id
            .as_i64()
            .is_some_and(|number| number.unsigned_abs() < 1 << 53),
    }
}

impl Request {
    /// The revision that this request says it speaks.
    pub fn version(&self) -> Option<&str> {
        self.meta(VERSION)?.as_str()
    }

    /// A field of `_meta`. Their names have dots, so they are no paths.
    fn meta(&self, name: &str) -> Option<&Json> {
        self.params.get("_meta")?.get(name)
    }

    /// Checks what every request of the newer kind has to say about itself.
    pub fn check_meta(&self) -> Result<(), Problem> {
        let Some(version) = self.version() else {
            return Err(Problem::new(
                Problem::PARAMS,
                format!(
                    "a request needs `{VERSION}` in `_meta`, or a client begins with `initialize`"
                ),
            ));
        };
        if version != MODERN {
            return Err(Problem {
                data: obj! { "supported" => vec![MODERN], "requested" => version },
                ..Problem::new(Problem::VERSION, "Unsupported protocol version")
            });
        }
        match self.meta(CAPABILITIES) {
            Some(Json::Obj(_)) => Ok(()),
            _ => Err(Problem::new(
                Problem::PARAMS,
                format!("a request needs `{CAPABILITIES}` in `_meta`"),
            )),
        }
    }
}

/// The revision to speak with a client that begins with `initialize`: its own, or else the newest that isn't newer.
pub fn legacy_version(asked: Option<&str>) -> &'static str {
    let asked = asked.unwrap_or(LEGACY[0]);
    // They are dates, so the order of texts is the order of time.
    let known = LEGACY.iter().find(|version| **version <= asked);
    known.unwrap_or(&LEGACY[0])
}

/// Which program this is.
pub fn server_info() -> Json {
    obj! { "name" => "mosaic", "version" => env!("CARGO_PKG_VERSION") }
}

/// A result as a message.
pub fn answer(id: &Json, era: Era, mut result: Json) -> Json {
    if era == Era::Modern
        && let Json::Obj(fields) = &mut result
    {
        fields.insert(0, ("resultType".into(), "complete".into()));
        match fields.iter_mut().find(|(name, _)| name == "_meta") {
            Some((_, Json::Obj(meta))) => meta.push((SERVER.into(), server_info())),
            _ => fields.push(("_meta".into(), obj! { SERVER => server_info() })),
        }
    }
    obj! { "jsonrpc" => "2.0", "id" => id.clone(), "result" => result }
}

/// A problem as a message. Without a number if the request had none that could be read.
pub fn refusal(id: &Json, problem: &Problem) -> Json {
    let mut error = vec![
        ("code".to_owned(), problem.code.into()),
        ("message".to_owned(), problem.message.as_str().into()),
    ];
    if problem.data != Json::Null {
        error.push(("data".to_owned(), problem.data.clone()));
    }
    let mut fields = vec![("jsonrpc".to_owned(), Json::from("2.0"))];
    if *id != Json::Null {
        fields.push(("id".to_owned(), id.clone()));
    }
    fields.push(("error".to_owned(), Json::Obj(error)));
    Json::Obj(fields)
}

/// The first message to a client that waits for changes: of all that it wants to hear about, nothing can happen.
pub fn acknowledged(id: &Json) -> Json {
    obj! {
        "jsonrpc" => "2.0",
        "method" => "notifications/subscriptions/acknowledged",
        "params" => obj! { "_meta" => subscription(id), "notifications" => obj! {} },
    }
}

/// The last one.
pub fn ended(id: &Json) -> Json {
    obj! { "_meta" => subscription(id) }
}

fn subscription(id: &Json) -> Json {
    obj! { "io.modelcontextprotocol/subscriptionId" => id.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages() {
        let request = read(br#"{"jsonrpc":"2.0","id":"a","method":"x","params":{"b":1}}"#);
        let expected = Request {
            id: "a".into(),
            method: "x".into(),
            params: obj! { "b" => 1 },
        };
        assert_eq!(request, Ok(Message::Request(expected)));
        let notification = Message::Notification {
            method: "x".into(),
            params: Json::Null,
        };
        assert_eq!(read(br#"{"jsonrpc":"2.0","method":"x"}"#), Ok(notification));
        for answer in [
            r#"{"jsonrpc":"2.0","id":1,"result":{}}"#,
            r#"{"jsonrpc":"2.0","error":{"code":1,"message":""}}"#,
        ] {
            assert_eq!(read(answer.as_bytes()), Ok(Message::Answer));
        }
    }

    #[test]
    fn damaged_messages() {
        let of = |text: &[u8]| {
            let (id, problem) = read(text).expect_err("it is damaged");
            (id.to_string(), problem.code)
        };
        let null = "null".to_owned();
        assert_eq!(of(b""), (null.clone(), -32700));
        assert_eq!(of(b"{\"jsonrpc\":"), (null.clone(), -32700));
        assert_eq!(of(b"\"\xff\""), (null.clone(), -32700));
        assert_eq!(of("[".repeat(100_000).as_bytes()), (null.clone(), -32700));
        for wrong in [
            "1",
            "null",
            "[]",
            r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#,
            r#"{"method":"x"}"#,
            r#"{"jsonrpc":"2.0"}"#,
            r#"{"jsonrpc":"2.0","id":null,"method":"x"}"#,
            r#"{"jsonrpc":"2.0","id":1.5,"method":"x"}"#,
            r#"{"jsonrpc":"2.0","id":9007199254740993,"method":"x"}"#,
            r#"{"jsonrpc":"2.0","id":{},"method":"x"}"#,
        ] {
            assert_eq!(of(wrong.as_bytes()), (null.clone(), -32600), "{wrong}");
        }
        for wrong in [
            r#"{"id":7,"method":"x"}"#,
            r#"{"jsonrpc":"2.0","id":7}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":1}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"x","params":[]}"#,
        ] {
            assert_eq!(of(wrong.as_bytes()), ("7".into(), -32600), "{wrong}");
        }
    }

    #[test]
    fn revisions() {
        assert_eq!(legacy_version(Some("2025-06-18")), "2025-06-18");
        assert_eq!(legacy_version(Some("2025-03-26")), "2024-11-05");
        assert_eq!(legacy_version(Some("2027-01-01")), "2025-11-25");
        assert_eq!(legacy_version(Some("1900-01-01")), "2025-11-25");
        assert_eq!(legacy_version(None), "2025-11-25");
    }
}
