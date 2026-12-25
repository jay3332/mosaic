//! An editor without a screen: talks to a server like a real one, and remembers what it is told.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufReader, PipeReader, PipeWriter, Read, Write, pipe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;

/// Longer than anything takes on a machine that has a lot to do.
const LIMIT: Duration = Duration::from_secs(120);

/// Stands for the cursor in texts.
pub const CURSOR: char = '‸';

/// The start of a manifest that is right.
pub const MANIFEST: &str = "name = \"small\"\nversion = \"1.0.0\"\n";

/// A folder that is there as long as this value. Its path has a space and a letter that isn't ASCII, as many real ones do.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic lsp ü {} {number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder for temporary files");
        let folder = Self(fs::canonicalize(folder).expect("it was just made"));
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    /// A package with these modules.
    pub fn package(modules: &[(&str, &str)]) -> Self {
        let folder = Self::new(&[("mosaic.toml", MANIFEST)]);
        for (path, text) in modules {
            folder.write(&format!("src/{path}"), text);
        }
        folder
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, path: &str, text: &str) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().expect("it is in the folder")).expect("a folder");
        fs::write(place, text).expect("a file");
    }

    /// The address of a file, encoded in the way that VS Code does it.
    pub fn uri(&self, path: &str) -> String {
        let place = self.0.join(path);
        let mut out = String::from("file://");
        for byte in place.to_str().expect("text").bytes() {
            match byte {
                b'/' | b'.' | b'-' | b'_' => out.push(byte as char),
                byte if byte.is_ascii_alphanumeric() => out.push(byte as char),
                byte => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What a request gave: a result or an error.
pub type Answer = Result<Json, Json>;

pub struct Client {
    to: Option<PipeWriter>,
    from: Receiver<Json>,
    server: Option<JoinHandle<std::io::Result<bool>>>,
    next: i64,
    answers: HashMap<i64, Answer>,
    dropped: HashSet<i64>,
    /// The last diagnostics of every file, and how often there were some.
    pub diagnostics: HashMap<String, Json>,
    pub published: usize,
    /// Everything else that the server has said or asked.
    pub said: Vec<Json>,
    versions: HashMap<String, i64>,
    /// What the server has said about itself.
    pub server_info: Json,
}

/// What VS Code can do, as far as the server asks.
pub fn abilities() -> Json {
    let yes = || Json::Bool(true);
    obj! {
        "textDocument" => obj! {
            "completion" => obj! {
                "completionItem" => obj! {
                    "snippetSupport" => yes(),
                    "insertReplaceSupport" => yes(),
                    "labelDetailsSupport" => yes(),
                },
            },
            "documentSymbol" => obj! { "hierarchicalDocumentSymbolSupport" => yes() },
            "definition" => obj! { "linkSupport" => yes() },
            "rename" => obj! { "prepareSupport" => yes() },
            "publishDiagnostics" => obj! { "relatedInformation" => yes() },
        },
        "workspace" => obj! {
            "textDocumentContent" => obj! { "dynamicRegistration" => yes() },
            "didChangeWatchedFiles" => obj! { "dynamicRegistration" => yes() },
        },
        "general" => obj! {
            "staleRequestSupport" => obj! {
                "cancel" => yes(),
                "retryOnContentModified" => vec!["textDocument/semanticTokens/full"],
            },
        },
    }
}

impl Client {
    /// Starts a server for an editor that has these folders open and can do what VS Code can.
    pub fn new(folders: &[&Folder]) -> Self {
        Self::with(folders, abilities())
    }

    pub fn with(folders: &[&Folder], abilities: Json) -> Self {
        let mut client = Self::silent();
        let folders = folders.iter().map(|folder| {
            obj! { "uri" => folder.uri("").trim_end_matches('/'), "name" => "a folder" }
        });
        let params = obj! {
            "processId" => Json::Null,
            "capabilities" => abilities,
            "workspaceFolders" => Json::Arr(folders.collect()),
        };
        let answer = client.request("initialize", params).expect("it starts");
        client.server_info = answer;
        client.notify("initialized", obj! {});
        client
    }

    /// A server that nobody has said anything to.
    pub fn silent() -> Self {
        let (server_in, to) = pipe().expect("a pipe");
        let (from, server_out) = pipe().expect("a pipe");
        let server = thread::Builder::new()
            .stack_size(64 << 20)
            .spawn(move || mosaic_lsp::serve(BufReader::new(server_in), server_out))
            .expect("a thread");
        let (send, receive) = channel();
        thread::spawn(move || {
            let mut from = BufReader::new(from);
            while let Some(message) = read(&mut from) {
                if send.send(message).is_err() {
                    break;
                }
            }
        });
        Self {
            to: Some(to),
            from: receive,
            server: Some(server),
            next: 0,
            answers: HashMap::new(),
            dropped: HashSet::new(),
            diagnostics: HashMap::new(),
            published: 0,
            said: Vec::new(),
            versions: HashMap::new(),
            server_info: Json::Null,
        }
    }

    // Messages

    pub fn send_raw(&mut self, bytes: &[u8]) {
        let to = self.to.as_mut().expect("the server is running");
        to.write_all(bytes).expect("the server listens");
        to.flush().expect("the server listens");
    }

    pub fn send(&mut self, message: &Json) {
        let text = message.to_string();
        let bytes = format!("Content-Length: {}\r\n\r\n{text}", text.len());
        self.send_raw(bytes.as_bytes());
    }

    pub fn notify(&mut self, method: &str, params: Json) {
        self.send(&obj! { "jsonrpc" => "2.0", "method" => method, "params" => params });
    }

    /// Asks something without waiting.
    pub fn ask(&mut self, method: &str, params: Json) -> i64 {
        self.next += 1;
        let id = self.next;
        self.send(&obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => params });
        id
    }

    /// Waits for the answer to a request.
    pub fn answer(&mut self, id: i64) -> Answer {
        let end = Instant::now() + LIMIT;
        loop {
            if let Some(answer) = self.answers.remove(&id) {
                return answer;
            }
            assert!(self.hear(end), "no answer to {id}");
        }
    }

    pub fn request(&mut self, method: &str, params: Json) -> Answer {
        let id = self.ask(method, params);
        self.answer(id)
    }

    pub fn cancel(&mut self, id: i64) {
        self.notify("$/cancelRequest", obj! { "id" => id });
        self.dropped.insert(id);
    }

    /// Takes in one message. False when the time is over.
    fn hear(&mut self, end: Instant) -> bool {
        let left = end.saturating_duration_since(Instant::now());
        let message = match self.from.recv_timeout(left) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => panic!("the server has ended"),
        };
        let method = message.get("method").and_then(Json::as_str);
        let id = message.get("id").and_then(Json::as_i64);
        match (method, id) {
            (None, Some(id)) => {
                let answer = match (message.get("result"), message.get("error")) {
                    (Some(result), None) => Ok(result.clone()),
                    (None, Some(error)) => Err(error.clone()),
                    _ => panic!("neither an answer nor an error: {message}"),
                };
                assert!(self.answers.insert(id, answer).is_none(), "two answers");
            }
            (Some("textDocument/publishDiagnostics"), _) => {
                let params = message.get("params").expect("params");
                let uri = params.get("uri").and_then(Json::as_str).expect("a uri");
                self.published += 1;
                self.diagnostics.insert(uri.to_owned(), params.clone());
            }
            _ => {
                // A client answers what it is asked.
                if let (Some(_), Some(id)) = (method, message.get("id")) {
                    let reply =
                        obj! { "jsonrpc" => "2.0", "id" => id.clone(), "result" => Json::Null };
                    self.send(&reply);
                }
                self.said.push(message);
            }
        }
        true
    }

    /// Listens until something is so.
    pub fn until(&mut self, what: &str, is_so: impl Fn(&Self) -> bool) {
        let end = Instant::now() + LIMIT;
        while !is_so(self) {
            assert!(
                self.hear(end),
                "waited too long: {what}\n{:?}",
                self.diagnostics
            );
        }
    }

    // Documents

    pub fn open(&mut self, uri: &str, text: &str) {
        self.versions.insert(uri.to_owned(), 1);
        let document = obj! {
            "uri" => uri,
            "languageId" => "mosaic",
            "version" => 1,
            "text" => text,
        };
        self.notify("textDocument/didOpen", obj! { "textDocument" => document });
    }

    /// Opens a text with a cursor in it. Gives the text without it, and where it is.
    pub fn open_at(&mut self, uri: &str, text: &str) -> (String, Json) {
        let (text, at) = cursor(text);
        self.open(uri, &text);
        (text, at)
    }

    /// Tells about changes: `None` for everything, or a range.
    pub fn change(&mut self, uri: &str, changes: Vec<Json>) {
        let version = self.versions.get_mut(uri).expect("it is open");
        *version += 1;
        let document = obj! { "uri" => uri, "version" => *version };
        let params = obj! { "textDocument" => document, "contentChanges" => changes };
        self.notify("textDocument/didChange", params);
    }

    pub fn replace(&mut self, uri: &str, text: &str) {
        self.change(uri, vec![obj! { "text" => text }]);
    }

    pub fn close(&mut self, uri: &str) {
        self.versions.remove(uri);
        let document = obj! { "uri" => uri };
        self.notify("textDocument/didClose", obj! { "textDocument" => document });
    }

    /// Asks about a position in a document.
    pub fn at(&mut self, method: &str, uri: &str, at: &Json) -> Answer {
        let params = obj! { "textDocument" => obj! { "uri" => uri }, "position" => at.clone() };
        self.request(&format!("textDocument/{method}"), params)
    }

    /// Asks about a whole document.
    pub fn about(&mut self, method: &str, uri: &str) -> Answer {
        let params = obj! { "textDocument" => obj! { "uri" => uri } };
        self.request(&format!("textDocument/{method}"), params)
    }

    /// The codes of what is wrong in the current version of a document, once that is checked.
    pub fn codes(&mut self, uri: &str) -> Vec<String> {
        let version = self.versions[uri];
        let is_checked = |client: &Self| {
            let known = client.diagnostics.get(uri);
            known.is_some_and(|known| known.get("version").and_then(Json::as_i64) == Some(version))
        };
        self.until("diagnostics", is_checked);
        let found = self.diagnostics[uri].get("diagnostics");
        let found = found.and_then(Json::as_arr).unwrap_or_default().iter();
        found
            .map(|d| {
                d.get("code")
                    .and_then(Json::as_str)
                    .expect("a code")
                    .to_owned()
            })
            .collect()
    }

    /// Ends the server like an editor does. Gives whether it found that right.
    pub fn end(mut self) -> bool {
        self.request("shutdown", Json::Null).expect("it can end");
        self.notify("exit", Json::Null);
        self.wait()
    }

    /// Closes the connection.
    pub fn hang_up(mut self) -> bool {
        self.to = None;
        self.wait()
    }

    pub fn wait(&mut self) -> bool {
        let server = self.server.take().expect("it runs");
        server.join().expect("no panic").expect("no broken pipe")
    }
}

/// A text without the cursor, and the position of that.
pub fn cursor(text: &str) -> (String, Json) {
    let at = text.find(CURSOR).expect("a cursor");
    let clean = text.replace(CURSOR, "");
    (clean, position(text, at))
}

/// A position as the protocol counts it.
pub fn position(text: &str, offset: usize) -> Json {
    let before = &text[..offset];
    let line = before.matches('\n').count();
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let character = before[start..].encode_utf16().count();
    obj! { "line" => line, "character" => character }
}

/// The place of a position of the protocol in a text.
pub fn offset(text: &str, position: &Json) -> usize {
    let number = |key: &str| position.get(key).and_then(Json::as_i64).expect("a number") as usize;
    let starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1));
    let start = starts.clone().nth(number("line")).unwrap_or(text.len());
    let mut units = 0;
    for (at, c) in text[start..].char_indices() {
        if units >= number("character") {
            return start + at;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// The part of a text that a range covers.
pub fn slice<'a>(text: &'a str, range: &Json) -> &'a str {
    let at = |key: &str| offset(text, range.get(key).expect("an end"));
    &text[at("start")..at("end")]
}

/// Applies edits like an editor: all of them count in the text as it was.
pub fn apply(text: &str, edits: &[Json]) -> String {
    let mut places: Vec<(usize, usize, usize, &str)> = edits
        .iter()
        .enumerate()
        .map(|(i, edit)| {
            let range = edit.get("range").or(edit.get("replace")).expect("a range");
            let at = |key: &str| offset(text, range.get(key).expect("an end"));
            let new = edit.get("newText").and_then(Json::as_str).expect("a text");
            (at("start"), at("end"), i, new)
        })
        .collect();
    places.sort_unstable();
    let mut out = String::new();
    let mut done = 0;
    for (start, end, _, new) in places {
        assert!(done <= start && start <= end, "edits overlap: {edits:?}");
        out.push_str(&text[done..start]);
        out.push_str(new);
        done = end;
    }
    out + &text[done..]
}

fn read(input: &mut BufReader<PipeReader>) -> Option<Json> {
    use std::io::BufRead;
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line).ok()? == 0 {
            return None;
        }
        match line.trim_end().split_once(": ") {
            Some(("Content-Length", number)) => length = number.parse::<usize>().ok(),
            Some(_) => {}
            None => break,
        }
    }
    let mut body = vec![0; length.expect("a length")];
    input.read_exact(&mut body).ok()?;
    let text = String::from_utf8(body).expect("UTF-8");
    Some(Json::parse(&text).expect("JSON"))
}

/// A package with its main module open in an editor.
pub struct Session {
    pub client: Client,
    pub folder: Folder,
    /// The address of the main module.
    pub uri: String,
    /// The text of the main module.
    pub text: String,
}

impl Session {
    /// A package with one module.
    pub fn new(text: &str) -> Self {
        Self::with(&[("main.mos", text)])
    }

    /// A package with several modules, the last of which is open.
    pub fn with(modules: &[(&str, &str)]) -> Self {
        let folder = Folder::package(modules);
        let mut client = Client::new(&[&folder]);
        let (name, text) = modules.last().expect("a module");
        let uri = folder.uri(&format!("src/{name}"));
        client.open(&uri, text);
        Self {
            client,
            folder,
            uri,
            text: (*text).to_owned(),
        }
    }

    /// Where a part of the text is that has a cursor in it: `co‸unt`.
    pub fn place(&self, part: &str) -> Json {
        let at = part.find(CURSOR).expect("a cursor");
        let part = part.replace(CURSOR, "");
        let start = self.text.find(&part);
        let start = start.unwrap_or_else(|| panic!("no `{part}` in {}", self.text));
        position(&self.text, start + at)
    }

    /// The range of a part of the text.
    pub fn range(&self, part: &str) -> Json {
        let start = self.text.find(part);
        let start = start.unwrap_or_else(|| panic!("no `{part}` in {}", self.text));
        obj! {
            "start" => position(&self.text, start),
            "end" => position(&self.text, start + part.len()),
        }
    }

    /// Asks about a place.
    pub fn at(&mut self, method: &str, part: &str) -> Json {
        let at = self.place(part);
        let answer = self.client.at(method, &self.uri, &at);
        answer.unwrap_or_else(|error| panic!("{method} at {part}: {error}"))
    }

    /// Asks about the document.
    pub fn about(&mut self, method: &str) -> Json {
        let answer = self.client.about(method, &self.uri);
        answer.unwrap_or_else(|error| panic!("{method}: {error}"))
    }

    /// Asks with more parameters than the document.
    pub fn ask(&mut self, method: &str, more: Vec<(&str, Json)>) -> Answer {
        let mut fields = vec![(
            "textDocument".to_owned(),
            obj! { "uri" => self.uri.as_str() },
        )];
        fields.extend(more.into_iter().map(|(key, value)| (key.to_owned(), value)));
        self.client
            .request(&format!("textDocument/{method}"), Json::Obj(fields))
    }

    /// Gives the document a new text.
    pub fn replace(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.client.replace(&self.uri, text);
    }

    pub fn codes(&mut self) -> Vec<String> {
        let uri = self.uri.clone();
        self.client.codes(&uri)
    }
}

/// The text at a path in JSON.
pub fn text<'a>(json: &'a Json, path: &str) -> &'a str {
    json.at(path)
        .and_then(Json::as_str)
        .unwrap_or_else(|| panic!("no text at {path} in {json}"))
}

/// The list at a path in JSON, or the JSON itself for an empty path.
pub fn list<'a>(json: &'a Json, path: &str) -> &'a [Json] {
    let found = if path.is_empty() {
        Some(json)
    } else {
        json.at(path)
    };
    found
        .and_then(Json::as_arr)
        .unwrap_or_else(|| panic!("no list at {path} in {json}"))
}
