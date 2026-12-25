//! Folders with files, and messages.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_mcp::Project;

pub const MANIFEST: &str = "name = \"small\"\nversion = \"1.0.0\"\n";
/// A module with a mistake that has a certain fix.
pub const MAIN: &str = "// A name\nfunc name() -> string = 1\n";

/// A folder that is there as long as this value.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic mcp ö {} {number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder for temporary files");
        let folder = Self(folder);
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    pub fn package() -> Self {
        Self::new(&[("mosaic.toml", MANIFEST), ("src/main.mos", MAIN)])
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn write(&self, path: &str, text: &str) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().expect("it is in the folder")).expect("a folder");
        fs::write(place, text).expect("a file");
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).expect("a file")
    }

    pub fn project(&self) -> Project {
        self.project_in("")
    }

    pub fn project_in(&self, path: &str) -> Project {
        Project::new(&self.0.join(path)).expect("a folder")
    }

    /// What the server writes for these lines.
    pub fn talk(&self, input: impl AsRef<[u8]>) -> Vec<Json> {
        talk(self.project(), input)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn talk(project: Project, input: impl AsRef<[u8]>) -> Vec<Json> {
    let mut output = Vec::new();
    mosaic_mcp::serve(io::BufReader::new(input.as_ref()), &mut output, project).expect("it ends");
    let text = String::from_utf8(output).expect("UTF-8");
    let lines = text.lines().map(|line| Json::parse(line).expect("JSON"));
    lines.collect()
}

/// A request of the newer kind.
pub fn request(id: impl Into<Json>, method: &str, mut params: Json) -> Json {
    if let Json::Obj(fields) = &mut params {
        fields.push(("_meta".into(), meta("2026-07-28")));
    }
    obj! { "jsonrpc" => "2.0", "id" => id.into(), "method" => method, "params" => params }
}

pub fn meta(version: &str) -> Json {
    obj! {
        "io.modelcontextprotocol/protocolVersion" => version,
        "io.modelcontextprotocol/clientCapabilities" => obj! {},
    }
}

pub fn call(id: impl Into<Json>, tool: &str, arguments: Json) -> Json {
    request(
        id,
        "tools/call",
        obj! { "name" => tool, "arguments" => arguments },
    )
}

/// A request of the older kind.
pub fn old(id: impl Into<Json>, method: &str, params: Json) -> Json {
    obj! { "jsonrpc" => "2.0", "id" => id.into(), "method" => method, "params" => params }
}

pub fn lines(messages: &[Json]) -> String {
    messages
        .iter()
        .map(|message| format!("{message}\n"))
        .collect()
}

/// The answer to a request.
#[track_caller]
pub fn answer<'a>(answers: &'a [Json], id: impl Into<Json>) -> &'a Json {
    let id = id.into();
    let mut found = answers
        .iter()
        .filter(|answer| answer.get("id") == Some(&id));
    let answer = found
        .next()
        .unwrap_or_else(|| panic!("no answer to {id}: {answers:?}"));
    assert!(found.next().is_none(), "two answers to {id}");
    answer
}

/// The number of the error in an answer.
pub fn code(answer: &Json) -> Option<i64> {
    answer.at("error.code").and_then(Json::as_i64)
}

/// What a tool has said, and whether it has failed.
#[track_caller]
pub fn said(answer: &Json) -> (bool, &str) {
    let text = answer.at("result.content.0.text").and_then(Json::as_str);
    let failed = answer.at("result.isError").and_then(Json::as_bool);
    (
        failed == Some(true),
        text.unwrap_or_else(|| panic!("no text: {answer}")),
    )
}
