//! What went out of a program: requests, files, printed lines and so on.

use std::collections::BTreeMap;

use mosaic_live::Happened;

use super::Offstage;
use crate::live::{OTHER_WINDOW, request_of};

/// What is known already.
#[derive(Default)]
pub(super) struct Known {
    requests: usize,
    unanswered: usize,
    windows_missed: usize,
    printed: usize,
    opened: usize,
    tapped: usize,
    titles: usize,
    closed: usize,
    storage: BTreeMap<String, String>,
    clipboard: Option<String>,
}

impl Known {
    /// What is new since the last time.
    pub fn news(&mut self, outside: &Offstage) -> Vec<Happened> {
        let mut all = Vec::new();
        let mut add = |kind: &str, what: String| {
            all.push(Happened {
                kind: kind.to_owned(),
                what,
            });
        };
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
        for _ in self.windows_missed..outside.windows_missed {
            add("asked for", OTHER_WINDOW.to_owned());
        }
        self.windows_missed = outside.windows_missed;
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
        let picture = memory.copied_picture.as_ref();
        let clipboard = match memory.clipboard.as_ref() {
            Some(text) => Some(format!("{:?}", text.as_str())),
            None => picture.map(|data| format!("a picture of {} bytes", data.len())),
        };
        if clipboard != self.clipboard {
            add("copied", clipboard.as_deref().unwrap_or("\"\"").to_owned());
            self.clipboard = clipboard;
        }
        for address in &memory.opened[self.opened..] {
            add("opened", address.clone());
        }
        self.opened = memory.opened.len();
        for tap in &memory.tapped[self.tapped..] {
            add("tapped", tap.name().to_owned());
        }
        self.tapped = memory.tapped.len();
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
