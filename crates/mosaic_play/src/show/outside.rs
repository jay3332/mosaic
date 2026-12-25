//! What is around a program that is shown: nothing but the person in front of it.

use std::collections::{HashMap, VecDeque};

use mosaic_base::json::Json;
use mosaic_interp::platform::{
    Answer, FileFailure, HttpFailure, OperationId, Platform, Request, Sharing,
};
use mosaic_interp::{Str, Trap};

use super::Wanted;

/// Stands in for a system. What the program stores is there until another program starts, and the network is never there.
pub(super) struct Outside {
    /// Lines that the page hasn't heard of yet.
    pub printed: Vec<String>,
    /// What the program wants from the page.
    pub asked: Vec<(String, Json)>,
    answers: VecDeque<(OperationId, Answer)>,
    stored: HashMap<String, Str>,
    language: String,
    random: u64,
    epoch: f64,
    offset: f64,
}

impl Outside {
    pub fn new(wanted: &Wanted<'_>) -> Self {
        Self {
            printed: Vec::new(),
            asked: Vec::new(),
            answers: VecDeque::new(),
            stored: HashMap::new(),
            language: wanted.language.to_owned(),
            random: wanted.seed,
            epoch: wanted.epoch,
            offset: wanted.offset,
        }
    }

    fn ask(&mut self, what: &str, text: &str) {
        self.asked.push((what.to_owned(), text.into()));
    }
}

impl Platform for Outside {
    fn epoch(&self) -> f64 {
        self.epoch
    }

    fn utc_offset(&self, _: f64) -> f64 {
        self.offset
    }

    fn random(&mut self) -> f64 {
        // SplitMix64, of which the upper 53 bits become a number below 1.
        self.random = self.random.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut bits = self.random;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((bits ^ (bits >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let denied = FileFailure::Denied;
        let answer = match request {
            Request::Http { .. } => Answer::Http(Err(HttpFailure::Offline)),
            Request::ReadFile(_) => Answer::Bytes(Err(FileFailure::NotFound)),
            Request::ListFolder(_) => Answer::Names(Err(FileFailure::NotFound)),
            Request::WriteFile { .. } | Request::RemoveFile(_) => Answer::Done(Err(denied)),
            // There is nobody else who could change something.
            Request::FileChanged(_) | Request::StoredChanged(_) => return Ok(()),
            Request::ChooseFiles { .. } => Answer::Files(Vec::new()),
            Request::AskToNotify | Request::Notify { .. } | Request::SaveAs(..) => {
                Answer::Agreed(false)
            }
            Request::Share { .. } => Answer::Shared(Sharing::Cancelled),
            Request::ReadClipboard => Answer::Text(None),
            Request::Foreign { function, .. } => {
                Answer::Foreign(Err(function.missing(mosaic_interp::Code::Unsupported)))
            }
        };
        self.answers.push_back((id, answer));
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.answers.pop_front()
    }

    fn cancel(&mut self, id: OperationId) {
        self.answers.retain(|(other, _)| *other != id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.stored.get(key).cloned()
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        match value {
            Some(value) => drop(self.stored.insert(key.to_owned(), value.clone())),
            None => drop(self.stored.remove(key)),
        }
    }

    fn copy_text(&mut self, text: &str) -> bool {
        self.ask("copy", text);
        true
    }

    fn set_title(&mut self, _: u32, title: &str) {
        self.ask("title", title);
    }

    fn open_url(&mut self, url: &str) {
        self.ask("open", url);
    }

    fn name(&self) -> &str {
        "web"
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        self.printed.push(line.to_owned());
    }
}
