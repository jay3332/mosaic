//! The world around a program while it is recorded, and in its place when it is replayed.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use mosaic_abi::Tap;
use mosaic_base::FileId;
use mosaic_paint::{Image as Pixels, Pixmap};
use mosaic_scene::{ImageRef, Picture, Size, Str};

use crate::data::Data;
use crate::foreign::Name;
use crate::platform::{Answer, OperationId, PadAxes, Platform, Request, StorageProblem, TapeCall};
use crate::value::Image;
use crate::{Code, Trap, Value};

/// Something that a program learned from outside.
#[derive(Clone, Debug)]
pub(super) enum Outside {
    Epoch(f64),
    UtcOffset(f64),
    Random(f64),
    /// A new secret.
    Fresh(Option<String>),
    /// The port of a door.
    Door(Option<u16>),
    Started(Result<(), Trap>),
    /// The answer to an operation, at a call of `finished` with this number.
    Finished(u64, u64, Answer),
    Stored(Option<Str>),
    /// Another reason why values can't be stored than before, or none any more, after as many changes.
    StorageProblem(u64, Option<StorageProblem>),
    Copied(bool),
    /// How a gamepad is held.
    Axes(PadAxes),
    Arguments(Vec<Str>),
    IsSo(bool),
    /// How many bytes of a body have left.
    Left(i32),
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
    /// How many values were stored or removed.
    changes: u64,
    storage_problem: Option<StorageProblem>,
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
            changes: 0,
            storage_problem: None,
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

    fn secret(&mut self, bytes: usize) -> Option<String> {
        let secret = self.inner.secret(bytes);
        self.note(Outside::Fresh(secret.clone()));
        secret
    }

    fn open_door(&mut self, path: &str, language: &str, text: &str) -> Option<u16> {
        let port = self.inner.open_door(path, language, text);
        self.note(Outside::Door(port));
        port
    }

    fn close_door(&mut self, port: i32) {
        self.inner.close_door(port);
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

    fn tape(&mut self, call: TapeCall) {
        self.inner.tape(call);
    }

    fn close_socket(&mut self, line: i32) {
        self.inner.close_socket(line);
    }

    fn close_http(&mut self, line: i32) {
        self.inner.close_http(line);
    }

    fn pad_axes(&mut self, pad: i32) -> PadAxes {
        let axes = self.inner.pad_axes(pad);
        self.note(Outside::Axes(axes));
        axes
    }

    fn rumble(&mut self, pad: i32, strong: f64, weak: f64, time: f64) {
        self.inner.rumble(pad, strong, weak, time);
    }

    fn http_left(&mut self, line: i32) -> i32 {
        let left = self.inner.http_left(line);
        self.note(Outside::Left(left));
        left
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        let stored = self.inner.stored(key);
        self.note(Outside::Stored(stored.clone()));
        stored
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.inner.store(key, value);
        self.changes += 1;
        let problem = self.inner.storage_problem();
        if problem != self.storage_problem {
            self.storage_problem = problem;
            self.note(Outside::StorageProblem(self.changes, problem));
        }
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.storage_problem
    }

    fn copy_text(&mut self, text: &str) -> bool {
        let copied = self.inner.copy_text(text);
        self.note(Outside::Copied(copied));
        copied
    }

    fn arguments(&self) -> Vec<Str> {
        let given = self.inner.arguments();
        self.note(Outside::Arguments(given.clone()));
        given
    }

    fn is_so(&self, fact: u32) -> bool {
        let is_so = self.inner.is_so(fact);
        self.note(Outside::IsSo(is_so));
        is_so
    }

    fn write(&mut self, text: &str, is_complaint: bool) {
        self.inner.write(text, is_complaint);
    }

    fn finish(&mut self, code: u8) {
        self.inner.finish(code);
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.inner.set_title(window, title);
    }

    fn open_window(&mut self, window: u32) -> bool {
        self.inner.open_window(window)
    }

    fn close_window(&mut self, window: u32) {
        self.inner.close_window(window);
    }

    fn tap(&mut self, tap: Tap) {
        self.inner.tap(tap);
    }

    fn open_url(&mut self, url: &str) {
        self.inner.open_url(url);
    }

    fn withdraw(&mut self, id: &str) {
        self.inner.withdraw(id);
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
    changes: u64,
    storage_problem: Option<StorageProblem>,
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
            changes: 0,
            storage_problem: None,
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

    fn secret(&mut self, _: usize) -> Option<String> {
        answer!(self, "a new secret", Fresh).flatten()
    }

    fn open_door(&mut self, _: &str, _: &str, _: &str) -> Option<u16> {
        answer!(self, "a port", Door).flatten()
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

    fn store(&mut self, _: &str, _: Option<&Str>) {
        self.changes += 1;
        let mut left = self.left.borrow_mut();
        if let Some(Outside::StorageProblem(at, problem)) = left.front()
            && *at == self.changes
        {
            self.storage_problem = *problem;
            left.pop_front();
        }
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.storage_problem
    }

    fn copy_text(&mut self, _: &str) -> bool {
        answer!(self, "the clipboard", Copied).unwrap_or_default()
    }

    fn pad_axes(&mut self, _: i32) -> PadAxes {
        answer!(self, "a gamepad", Axes).unwrap_or_default()
    }

    fn arguments(&self) -> Vec<Str> {
        answer!(self, "the arguments", Arguments).unwrap_or_default()
    }

    fn is_so(&self, _: u32) -> bool {
        answer!(self, "the command line", IsSo).unwrap_or_default()
    }

    fn http_left(&mut self, _: i32) -> i32 {
        answer!(self, "how much has left", Left).unwrap_or_default()
    }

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
    let pixels = bytes.as_chunks::<4>().0.iter();
    let pixels = pixels.map(|p| u32::from_ne_bytes(*p));
    let mut picture = Picture::new(Pixels::new(Pixmap::from_pixels(
        width,
        height,
        pixels.collect(),
    )?));
    picture.size = size;
    Some(picture)
}
