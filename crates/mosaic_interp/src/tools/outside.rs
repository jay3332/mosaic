//! The world around a program while it is recorded, and in its place when it is replayed.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use mosaic_base::FileId;
use mosaic_paint::{Image as Pixels, Pixmap};
use mosaic_scene::{ImageRef, Picture, Size, Str};

use crate::data::Data;
use crate::foreign::Name;
use crate::platform::{Answer, OperationId, Platform, Request};
use crate::value::Image;
use crate::{Code, Trap, Value};

/// Something that a program learned from outside.
#[derive(Clone, Debug)]
pub(super) enum Outside {
    Epoch(f64),
    UtcOffset(f64),
    Random(f64),
    Started(Result<(), Trap>),
    /// The answer to an operation, at a call of `finished` with this number.
    Finished(u64, u64, Answer),
    Stored(Option<Str>),
    Name(String),
    Language(String),
    Matches(Result<bool, Trap>),
    Picture(Option<Picture>),
    Foreign(Result<Value, Trap>),
    /// Something that can't be written down.
    Lost(String),
}

/// Passes everything on to another platform, and notes what that says.
pub(super) struct Recorder {
    inner: Box<dyn Platform>,
    log: RefCell<Vec<Outside>>,
    asked: Cell<u64>,
    name: String,
    language: String,
}

impl Recorder {
    pub fn new(inner: Box<dyn Platform>) -> Self {
        let (name, language) = (inner.name().to_owned(), inner.language().to_owned());
        let log = vec![
            Outside::Name(name.clone()),
            Outside::Language(language.clone()),
        ];
        Self {
            inner,
            log: RefCell::new(log),
            asked: Cell::new(0),
            name,
            language,
        }
    }

    pub fn inner(&mut self) -> &mut dyn Platform {
        &mut *self.inner
    }

    pub fn answers(&self) -> Vec<Outside> {
        self.log.borrow().clone()
    }

    fn note(&self, answer: Outside) {
        self.log.borrow_mut().push(answer);
    }
}

/// A foreign value, or that it can't be written down.
fn foreign(
    result: &Result<Value, Trap>,
    note: impl FnOnce(Result<Value, Trap>) -> Outside,
) -> Outside {
    match result {
        Ok(value) if Data::untyped(value).is_none() => {
            Outside::Lost("a foreign function gave something that can't be recorded".to_owned())
        }
        result => note(result.clone()),
    }
}

impl Platform for Recorder {
    fn epoch(&self) -> f64 {
        let epoch = self.inner.epoch();
        self.note(Outside::Epoch(epoch));
        epoch
    }

    fn utc_offset(&self, at: f64) -> f64 {
        let offset = self.inner.utc_offset(at);
        self.note(Outside::UtcOffset(offset));
        offset
    }

    fn random(&mut self) -> f64 {
        let random = self.inner.random();
        self.note(Outside::Random(random));
        random
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let started = self.inner.start(id, request);
        self.note(Outside::Started(started.clone()));
        started
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        let call = self.asked.replace(self.asked.get() + 1);
        let (id, answer) = self.inner.finished()?;
        self.note(match &answer {
            Answer::Foreign(result) => foreign(result, |result| {
                Outside::Finished(call, id.0, Answer::Foreign(result))
            }),
            _ => Outside::Finished(call, id.0, answer.clone()),
        });
        Some((id, answer))
    }

    fn cancel(&mut self, id: OperationId) {
        self.inner.cancel(id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        let stored = self.inner.stored(key);
        self.note(Outside::Stored(stored.clone()));
        stored
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.inner.store(key, value);
    }

    fn copy_text(&mut self, text: &str) {
        self.inner.copy_text(text);
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.inner.set_title(window, title);
    }

    fn close_window(&mut self, window: u32) {
        self.inner.close_window(window);
    }

    fn open_url(&mut self, url: &str) {
        self.inner.open_url(url);
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        self.inner.print(line);
    }

    fn matches_picture(
        &mut self,
        file: FileId,
        name: &str,
        picture: &Pixmap,
    ) -> Result<bool, Trap> {
        let matches = self.inner.matches_picture(file, name, picture);
        self.note(Outside::Matches(matches.clone()));
        matches
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        let picture = self.inner.picture(image, source);
        self.note(Outside::Picture(picture.clone()));
        picture
    }

    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        let result = self.inner.foreign(function, arguments);
        self.note(foreign(&result, Outside::Foreign));
        result
    }
}

/// Answers what was recorded. What a program does to the world goes nowhere.
pub struct Player {
    left: RefCell<VecDeque<Outside>>,
    asked: u64,
    name: String,
    language: String,
    strayed: RefCell<Option<String>>,
    /// What was printed.
    pub printed: Vec<String>,
}

impl Player {
    pub(super) fn new(answers: Vec<Outside>) -> Self {
        let mut left = VecDeque::from(answers);
        let mut text = |is_it: fn(&Outside) -> Option<String>| {
            let text = left.front().and_then(is_it);
            if text.is_some() {
                left.pop_front();
            }
            text.unwrap_or_default()
        };
        let name = text(|answer| match answer {
            Outside::Name(name) => Some(name.clone()),
            _ => None,
        });
        let language = text(|answer| match answer {
            Outside::Language(language) => Some(language.clone()),
            _ => None,
        });
        Self {
            left: RefCell::new(left),
            asked: 0,
            name,
            language,
            strayed: RefCell::default(),
            printed: Vec::new(),
        }
    }

    /// Says where the program did something else than when it was recorded.
    pub(super) fn strayed(&mut self) -> Option<String> {
        self.strayed.take()
    }

    /// The next answer, if it is one to this question.
    fn next<T>(&self, question: &str, is_it: impl FnOnce(Outside) -> Option<T>) -> Option<T> {
        let answer = self.left.borrow_mut().pop_front();
        let lost = match &answer {
            Some(Outside::Lost(why)) => Some(why.clone()),
            _ => None,
        };
        let found = answer.and_then(is_it);
        if found.is_none() {
            self.strayed
                .borrow_mut()
                .get_or_insert(lost.unwrap_or_else(|| {
                    format!("the program asks for {question}, but it didn't when it was recorded")
                }));
        }
        found
    }

    fn trap() -> Trap {
        Trap::new(Code::TestOutside, "the recording has no answer to this")
    }
}

macro_rules! answer {
    ($self:ident, $question:literal, $kind:ident) => {
        $self.next($question, |answer| match answer {
            Outside::$kind(value) => Some(value),
            _ => None,
        })
    };
}

impl Platform for Player {
    fn epoch(&self) -> f64 {
        answer!(self, "the date", Epoch).unwrap_or_default()
    }

    fn utc_offset(&self, _: f64) -> f64 {
        answer!(self, "the time zone", UtcOffset).unwrap_or_default()
    }

    fn random(&mut self) -> f64 {
        answer!(self, "a random number", Random).unwrap_or_default()
    }

    fn start(&mut self, _: OperationId, _: Request) -> Result<(), Trap> {
        answer!(self, "an operation", Started).unwrap_or_else(|| Err(Self::trap()))
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        let call = self.asked;
        self.asked += 1;
        let mut left = self.left.borrow_mut();
        if !matches!(left.front(), Some(Outside::Finished(at, ..)) if *at == call) {
            return None;
        }
        match left.pop_front() {
            Some(Outside::Finished(_, id, answer)) => Some((OperationId(id), answer)),
            _ => None,
        }
    }

    fn stored(&mut self, _: &str) -> Option<Str> {
        answer!(self, "something stored", Stored).flatten()
    }

    fn store(&mut self, _: &str, _: Option<&Str>) {}

    fn copy_text(&mut self, _: &str) {}

    fn name(&self) -> &str {
        &self.name
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        self.printed.push(line.to_owned());
    }

    fn matches_picture(&mut self, _: FileId, _: &str, _: &Pixmap) -> Result<bool, Trap> {
        answer!(self, "a picture to compare with", Matches).unwrap_or_else(|| Err(Self::trap()))
    }

    fn picture(&mut self, _: ImageRef, _: &Image) -> Option<Picture> {
        answer!(self, "a picture", Picture).flatten()
    }

    fn foreign(&mut self, _: &Name, _: &[Value]) -> Result<Value, Trap> {
        answer!(self, "a foreign function", Foreign).unwrap_or_else(|| Err(Self::trap()))
    }
}

/// A picture from its pixels and its size in px.
pub(super) fn picture(width: u32, height: u32, size: Size, bytes: &[u8]) -> Option<Picture> {
    let pixels = bytes.chunks_exact(4);
    let pixels = pixels.map(|p| u32::from_ne_bytes([p[0], p[1], p[2], p[3]]));
    let mut picture = Picture::new(Pixels::new(Pixmap::from_pixels(
        width,
        height,
        pixels.collect(),
    )?));
    picture.size = size;
    Some(picture)
}
