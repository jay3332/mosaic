//! The server for editors, in a thread of its own, and somebody who types into a file and asks about it.

use std::io::{self, BufRead, BufReader, PipeReader, PipeWriter, Read, Write};
use std::thread::JoinHandle;

use mosaic_base::json::Json;
use mosaic_base::obj;

use super::look::Clock;
use crate::caught::{Moment, panicked};
use crate::compare::Finding;

const FILE: &str = "untitled:main.mos";

/// Asked once for each text.
const OF_FILE: [&str; 8] = [
    "documentSymbol",
    "foldingRange",
    "documentColor",
    "semanticTokens/full",
    "inlayHint",
    "rangeFormatting",
    "formatting",
    "codeAction",
];

/// Asked at each place.
const OF_PLACE: [&str; 11] = [
    "hover",
    "completion",
    "signatureHelp",
    "definition",
    "typeDefinition",
    "references",
    "documentHighlight",
    "selectionRange",
    "onTypeFormatting",
    "prepareRename",
    "rename",
];

/// A server that is running.
#[derive(Debug)]
pub struct Editor {
    to: PipeWriter,
    from: BufReader<PipeReader>,
    /// Gone after its end.
    server: Option<JoinHandle<io::Result<bool>>>,
    asked: i64,
    version: i64,
}

impl Editor {
    /// Starts a server, and opens an empty file.
    pub fn start() -> Self {
        let (input, to) = io::pipe().expect("a pipe");
        let (from, output) = io::pipe().expect("a pipe");
        let server = std::thread::spawn(move || mosaic_lsp::serve(BufReader::new(input), output));
        let mut editor = Self {
            to,
            from: BufReader::new(from),
            server: Some(server),
            asked: 0,
            version: 0,
        };
        let snippets = obj! { "completionItem" => obj! { "snippetSupport" => true } };
        let rename = obj! { "prepareSupport" => true };
        let can = obj! { "completion" => snippets, "rename" => rename };
        // Whatever goes wrong here goes wrong again with the first text.
        _ = editor.ask(
            "initialize",
            obj! { "capabilities" => obj! { "textDocument" => can } },
        );
        _ = editor.tell("initialized", obj! {});
        let document = obj! {
            "uri" => FILE, "languageId" => "mosaic", "version" => 0, "text" => "",
        };
        _ = editor.tell("textDocument/didOpen", obj! { "textDocument" => document });
        editor
    }

    fn send(&mut self, message: &Json) -> io::Result<()> {
        let text = message.to_string();
        write!(self.to, "Content-Length: {}\r\n\r\n{text}", text.len())?;
        self.to.flush()
    }

    fn tell(&mut self, method: &str, params: Json) -> io::Result<()> {
        self.send(&obj! { "jsonrpc" => "2.0", "method" => method, "params" => params })
    }

    /// Asks, and gives the answer. It passes by all that the server says besides.
    fn ask(&mut self, method: &str, params: Json) -> io::Result<Json> {
        self.asked += 1;
        let id = self.asked;
        self.send(
            &obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => params },
        )?;
        loop {
            let message = self.read()?;
            let is_answer = message.get("method").is_none();
            if is_answer && message.get("id").and_then(Json::as_i64) == Some(id) {
                return Ok(message);
            }
        }
    }

    fn read(&mut self) -> io::Result<Json> {
        let mut length = 0;
        loop {
            let mut line = String::new();
            if self.from.read_line(&mut line)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(number) = line.strip_prefix("Content-Length: ") {
                length = number.parse().map_err(io::Error::other)?;
            }
        }
        let mut text = vec![0; length];
        self.from.read_exact(&mut text)?;
        Json::parse(&String::from_utf8_lossy(&text)).map_err(io::Error::other)
    }

    /// Types a text and asks everything about it. Gives the first thing that is wrong; then the server may not go on.
    pub fn look(&mut self, text: &str, at: &[usize], clock: &Clock) -> Option<Finding> {
        let moment = Moment::now();
        self.version += 1;
        let document = obj! { "uri" => FILE, "version" => self.version };
        let changes = Json::Arr(vec![obj! { "text" => text }]);
        _ = self.tell(
            "textDocument/didChange",
            obj! { "textDocument" => document, "contentChanges" => changes },
        );
        let whole = range(place(text, 0), place(text, text.len()));
        let of_file = OF_FILE.iter().map(|method| (*method, None));
        let of_place = at.iter().flat_map(|at| {
            let place = place(text, *at);
            OF_PLACE
                .iter()
                .chain(&["codeAction"])
                .map(move |method| (*method, Some(place.clone())))
        });
        for (method, place) in of_file.chain(of_place) {
            let params = params(method, place, &whole);
            let what = format!("`{method}` in the editor");
            let ask = || self.ask(&format!("textDocument/{method}"), params);
            let (answer, slow) = clock.time(&what, text, ask);
            if let Err(error) = answer {
                return Some(self.why(&error));
            }
            if let Some(slow) = slow {
                return Some(slow);
            }
        }
        // It checks in other threads too, whose end it doesn't always notice.
        moment.panic_since()
    }

    /// Why the server has ended.
    fn why(&mut self, error: &io::Error) -> Finding {
        let server = self.server.take().map(JoinHandle::join);
        match server {
            Some(Err(panic)) => panicked(&*panic),
            _ => Finding::new("the server for editors ends", error.to_string()),
        }
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // One that has panicked hears nothing any more.
        _ = self.tell("exit", Json::Null);
    }
}

/// A place as the protocol has it: letters are counted as in UTF-16.
fn place(text: &str, at: usize) -> Json {
    let before = &text[..at];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let letters = before[start..].encode_utf16().count();
    obj! { "line" => line as i64, "character" => letters as i64 }
}

fn range(start: Json, end: Json) -> Json {
    obj! { "start" => start, "end" => end }
}

fn params(method: &str, place: Option<Json>, whole: &Json) -> Json {
    let mut fields = vec![("textDocument".to_owned(), obj! { "uri" => FILE })];
    let mut add = |name: &str, value: Json| fields.push((name.into(), value));
    let around = place.clone().map(|place| range(place.clone(), place));
    match method {
        "codeAction" => add("context", obj! { "diagnostics" => Json::Arr(Vec::new()) }),
        "references" => add("context", obj! { "includeDeclaration" => true }),
        "rename" => add("newName", "zulu".into()),
        "onTypeFormatting" => add("ch", "}".into()),
        _ => {}
    }
    if method.contains("ormatting") {
        add("options", obj! { "tabSize" => 2, "insertSpaces" => true });
    }
    add("range", around.unwrap_or_else(|| whole.clone()));
    if let Some(place) = place {
        add("positions", Json::Arr(vec![place.clone()]));
        add("position", place);
    }
    Json::Obj(fields)
}
