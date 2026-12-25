//! What went out of a program: requests, files, printed lines and so on.

use std::collections::BTreeMap;

use mosaic_interp::platform::Request;

use super::super::Stage;

/// Something that a program did to the world outside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Happened {
    /// `asked for`, `printed`, `stored`, …
    pub kind: &'static str,
    /// What: `GET https://example.com/people`.
    pub what: String,
}

/// What is known already.
#[derive(Default)]
pub(super) struct Known {
    requests: usize,
    unanswered: usize,
    printed: usize,
    opened: usize,
    titles: usize,
    closed: usize,
    storage: BTreeMap<String, String>,
    clipboard: Option<String>,
}

impl Known {
    /// What is new since the last time.
    pub fn news(&mut self, stage: &mut Stage) -> Vec<Happened> {
        let outside = stage.outside();
        let mut all = Vec::new();
        let mut add = |kind, what: String| all.push(Happened { kind, what });
        let memory = &outside.memory;
        for request in &memory.requests[self.requests..] {
            let (kind, what) = request_of(request);
            add(kind, what);
        }
        self.requests = memory.requests.len();
        for what in &outside.unanswered[self.unanswered..] {
            // The others are among the requests.
            if what.starts_with("the file") {
                add("asked for", what.clone());
            }
        }
        self.unanswered = outside.unanswered.len();
        for (key, value) in &memory.storage {
            let value = value.as_str();
            if self.storage.get(key).map(String::as_str) != Some(value) {
                add("stored", format!("{key:?} = {value}"));
                self.storage.insert(key.clone(), value.to_owned());
            }
        }
        self.storage.retain(|key, _| {
            let stays = memory.storage.contains_key(key);
            if !stays {
                add("removed from storage", format!("{key:?}"));
            }
            stays
        });
        let clipboard = memory
            .clipboard
            .as_ref()
            .map(|text| text.as_str().to_owned());
        if clipboard != self.clipboard {
            add(
                "copied",
                format!("{:?}", clipboard.as_deref().unwrap_or("")),
            );
            self.clipboard = clipboard;
        }
        for address in &memory.opened[self.opened..] {
            add("opened", address.clone());
        }
        self.opened = memory.opened.len();
        for (_, title) in &memory.titles[self.titles..] {
            add("title", format!("{title:?}"));
        }
        self.titles = memory.titles.len();
        for _ in &memory.closed[self.closed..] {
            add("closed", "the window".to_owned());
        }
        self.closed = memory.closed.len();
        for line in memory.printed[self.printed..]
            .iter()
            .flat_map(|text| text.split('\n'))
        {
            add("printed", line.to_owned());
        }
        self.printed = memory.printed.len();
        all
    }
}

/// What a request is for people.
fn request_of(request: &Request) -> (&'static str, String) {
    let asked = "asked for";
    match request {
        Request::Http { method, url, .. } => (asked, format!("{method} {url}")),
        Request::ReadFile(path) => ("read", format!("the file {path:?}")),
        Request::WriteFile { path, data, .. } => {
            ("wrote", format!("the file {path:?}, {} bytes", data.len()))
        }
        Request::FileChanged(path) => ("waits for", format!("changes of the file {path:?}")),
        Request::StoredChanged(key) => ("waits for", format!("changes of {key:?}")),
        Request::RemoveFile(path) => ("removed", format!("the file {path:?}")),
        Request::ListFolder(path) => (asked, format!("the files in {path:?}")),
        Request::ChooseFiles { .. } => (asked, "files to open".to_owned()),
        Request::SaveAs(..) => (asked, "a place to save a file".to_owned()),
        Request::AskToNotify => (asked, "the permission to show messages".to_owned()),
        Request::Notify { title, .. } => ("showed", format!("the message {title:?} of the system")),
        Request::Share { text, .. } => ("shared", format!("{text:?}")),
        Request::ReadClipboard => ("read", "the clipboard".to_owned()),
        Request::Foreign { function, .. } => (
            "called",
            format!("`{}` of {}", function.name, function.source),
        ),
    }
}
