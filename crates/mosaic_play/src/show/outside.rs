//! What is around a program that is shown: nothing but the person in front of it.

use std::collections::{HashMap, VecDeque};

use mosaic_base::json::Json;
use mosaic_interp::platform::{
    Answer, Chosen, FileFailure, Heard, HttpFailure, Located, NoLocation, NotAwake, OperationId,
    PadNews, Platform, Request, Scheduled, SecretTold, Seen, Sense, Sharing, Shot, Sight, Silence,
    SocketCall, SocketNews, Spoken, TapeCall, made_up_secret,
};
use mosaic_interp::{Str, Trap};

use mosaic_interp::value::Image;
use mosaic_scene::{ImageRef, Picture};
use mosaic_tools::stage::Offstage;

use super::Wanted;

/// Stands in for a system. What the program stores is there until another program starts, and the network is never there: the program hears
/// that at once, or on a stage nothing at all.
pub(super) struct Outside {
    stage: Option<Offstage>,
    /// How many of its open questions the page has heard of.
    told: usize,
    /// Lines that the page hasn't heard of yet.
    pub printed: Vec<String>,
    /// What the program wants from the page.
    pub asked: Vec<(String, Json)>,
    answers: VecDeque<(OperationId, Answer)>,
    silence: Silence,
    stored: HashMap<String, Str>,
    language: String,
    random: u64,
    epoch: f64,
    offset: f64,
}

impl Outside {
    pub fn new(wanted: &Wanted<'_>) -> Self {
        Self {
            stage: wanted
                .is_on_stage
                .then(|| Offstage::new(&wanted.around, false)),
            told: 0,
            printed: Vec::new(),
            asked: Vec::new(),
            answers: VecDeque::new(),
            silence: Silence::default(),
            stored: HashMap::new(),
            language: wanted.around.language.clone(),
            random: wanted.seed,
            epoch: wanted.around.time.at,
            offset: wanted.around.time.offset,
        }
    }

    /// The person speaks another language now.
    pub fn set_language(&mut self, language: &str) {
        language.clone_into(&mut self.language);
    }

    /// Everything that the program has asked for and has no answer to, if there is more than the last time.
    pub fn unanswered(&mut self) -> Option<Vec<String>> {
        let all = &self.stage.as_ref()?.unanswered;
        if all.len() == self.told {
            return None;
        }
        self.told = all.len();
        Some(all.clone())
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

    /// Nothing leaves the playground, so nobody needs a good one here.
    fn secret(&mut self, bytes: usize) -> Option<String> {
        Some(made_up_secret(bytes, || self.random()))
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if let Some(stage) = &mut self.stage {
            return stage.start(id, request);
        }
        let denied = FileFailure::Denied;
        let answer = match request {
            Request::Http { .. } => Answer::Http(Err(HttpFailure::Offline)),
            Request::HttpPart { .. } => Answer::HttpPart(Err(HttpFailure::Offline)),
            Request::ReadFile(_) | Request::ReadPart { .. } | Request::WholePath(_) => {
                Answer::Bytes(Err(FileFailure::NotFound))
            }
            Request::Entry(_) => Answer::Entry(Err(FileFailure::NotFound)),
            Request::Entries(_) => Answer::Entries(Err(FileFailure::NotFound)),
            Request::WriteFile { .. }
            | Request::AppendFile { .. }
            | Request::AlterFiles { .. }
            | Request::RemoveFile(_) => Answer::Done(Err(denied)),
            // There is nobody else who could change something.
            Request::FileChanged(_) | Request::FileDiffers(..) | Request::StoredChanged(_) => {
                return Ok(());
            }
            Request::ChooseFiles { .. } | Request::ChooseFolder | Request::ChoosePlace(_) => {
                Answer::Files(Vec::new())
            }
            Request::AskToNotify
            | Request::Notify { .. }
            | Request::FullScreen { .. }
            | Request::SaveAs(..)
            | Request::CopyPicture(_)
            | Request::ShowAtPrompt => Answer::Agreed(false),
            Request::Question { .. } => Answer::Chosen(Chosen::Refused),
            Request::Schedule { .. } => Answer::Scheduled(Scheduled::Refused),
            Request::KeepAwake { .. } => Answer::NotAwake(NotAwake::Unsupported),
            Request::Speak { .. } => Answer::Spoken(Spoken::Unsupported),
            Request::Share { .. } => Answer::Shared(Sharing::Cancelled),
            Request::Location(_) => Answer::Location(Located::Not(NoLocation::Unsupported)),
            Request::Socket(SocketCall::Open { .. }) => Answer::Socket(SocketNews::Offline),
            Request::Socket(_) => return Ok(()),
            Request::NewsOfTape(line) => {
                self.silence.wait(id, line);
                return Ok(());
            }
            Request::PlaceOfTape(_) => Answer::Place(0.0),
            // A page that shows an example asks nobody for a microphone.
            Request::NewsOfCamera(_) => Answer::Camera(Sight::new(Seen::Unsupported)),
            Request::Photo(_) => Answer::Photo(Shot::default()),
            Request::NewsOfMicrophone(_) => Answer::Microphone(Heard::new(Sense::Unsupported)),
            Request::Pad => Answer::Pad(PadNews::Unsupported),
            Request::Secret(..) => Answer::Secret(SecretTold::Unsupported),
            Request::Picture(call) => Answer::Converted(call.work()),
            Request::ReadPicture => Answer::Bytes(Err(FileFailure::NotFound)),
            Request::ReadClipboard
            | Request::ReadInput
            | Request::MenuChoice { .. }
            | Request::Hear(_) => Answer::Text(None),
            Request::Foreign { function, .. } => {
                Answer::Foreign(Err(function.missing(mosaic_interp::Code::Unsupported)))
            }
        };
        self.answers.push_back((id, answer));
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        match &mut self.stage {
            Some(stage) => stage.finished(),
            None => self.answers.pop_front().or_else(|| {
                let (id, news) = self.silence.next_news()?;
                Some((id, Answer::Tape(news)))
            }),
        }
    }

    fn tape(&mut self, call: TapeCall) {
        match &mut self.stage {
            Some(stage) => stage.tape(call),
            None => self.silence.call(&call),
        }
    }

    fn cancel(&mut self, id: OperationId) {
        self.answers.retain(|(other, _)| *other != id);
        self.silence.cancel(id);
        if let Some(stage) = &mut self.stage {
            stage.cancel(id);
        }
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
        if let Some(stage) = &mut self.stage {
            stage.copy_text(text);
        }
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

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        // Without a stage, there are only those that the program makes itself.
        self.stage.as_mut()?.picture(image, source)
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        self.printed.push(line.to_owned());
    }
}
