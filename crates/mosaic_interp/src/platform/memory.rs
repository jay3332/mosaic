//! A world that only exists in memory, for tests of programs and for tools that show a program without running it for real.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;

use mosaic_abi::{Spoken, Tap};
use mosaic_base::FileId;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture, Str};

use super::{
    Alteration, Answer, Chosen, FileEntry, FileFailure, Heard, HttpFailure, HttpResponse,
    OperationId, Platform, Request, Scheduled, SecretAsk, SecretTold, Seen, Sense, Sharing, Shot,
    Sight, Silence, SocketCall, StorageProblem, TapeCall, decode_picture, made_picture,
    made_up_secret,
};
use crate::foreign::{Name, Table};
use crate::random::Random;
use crate::value::Image;
use crate::{Code, Trap, Value};

/// Has storage, files and a clipboard, all empty at first, and nothing else: messages of the system and sharing give `false`, and nobody
/// chooses a file. HTTP requests and foreign functions stop the program, unless there is an answer for them here.
///
/// Every operation ends as soon as the program waits, in the order in which they were started.
#[derive(Debug)]
pub struct Memory {
    /// What `files` works with.
    pub files: Files,
    /// What `storage` works with.
    pub storage: BTreeMap<String, Str>,
    /// Why nothing can be stored or removed, if that is so.
    pub storage_problem: Option<StorageProblem>,
    /// What `secrets` works with.
    pub secrets: BTreeMap<String, String>,
    /// What every call of `secrets` gives, if they don't work.
    pub secrets_problem: Option<SecretTold>,
    /// The text on the clipboard.
    pub clipboard: Option<Str>,
    /// The picture on the clipboard, as a PNG file. There is only this or a text.
    pub copied_picture: Option<Vec<u8>>,
    /// The program may not write to the clipboard, as in a browser where nobody has pressed anything.
    pub clipboard_is_closed: bool,
    /// Every line that was printed.
    pub printed: Vec<String>,
    /// Every operation that was started, in order.
    pub requests: Vec<Request>,
    /// Addresses that the program wanted to open.
    pub opened: Vec<String>,
    /// Taps that the program gave, in order.
    pub tapped: Vec<Tap>,
    /// Titles that the program gave to windows, in order.
    pub titles: Vec<(u32, String)>,
    /// The program can have more than one window.
    pub has_windows: bool,
    /// What it wanted to open.
    pub windows_opened: Vec<u32>,
    /// Windows that the program wanted to close.
    pub closed: Vec<u32>,
    /// What stands in for foreign functions.
    pub foreign: Table,
    /// The name of the target.
    pub name: String,
    /// The language of the person.
    pub language: String,
    /// The folders of modules, for the pictures of tests. Those of other modules are only kept here.
    pub folders: HashMap<FileId, PathBuf>,
    /// Where the pictures are that come with the program, by the names that it has for them. Others aren't there.
    pub assets: HashMap<String, PathBuf>,
    /// Files with pictures that weren't there before a test, in order.
    pub new_pictures: Vec<PathBuf>,
    /// Files with pictures that are different from the approved ones, in order.
    pub changed_pictures: Vec<PathBuf>,
    pictures: Vec<(FileId, String, Pixmap)>,
    http: Vec<Script>,
    /// What is left of answers that are given in parts.
    parts: HashMap<i32, Vec<u8>>,
    choices: VecDeque<Vec<(Str, Str, Vec<u8>)>>,
    /// How often files were chosen.
    chosen: usize,
    places: VecDeque<String>,
    decisions: VecDeque<bool>,
    /// What somebody does with the next messages that ask something. Without one, nobody sees them.
    pub replies: VecDeque<Chosen>,
    random: Random,
    ready: VecDeque<(OperationId, Answer)>,
    /// Operations that wait until somebody else changes something.
    watching: Vec<(OperationId, Watched)>,
    /// What was changed while nobody waited.
    unseen: Vec<Watched>,
    silence: Silence,
    /// What the program has asked of its players and sounds.
    pub tapes: Vec<TapeCall>,
}

/// Answers for one kind of request.
#[derive(Debug)]
struct Script {
    method: String,
    url: String,
    answers: VecDeque<Result<HttpResponse, HttpFailure>>,
}

/// What can be waited for.
#[derive(Clone, PartialEq, Debug)]
enum Watched {
    File(Vec<String>),
    /// Until a file is different from this.
    Since(Str, u64, Option<f64>),
    Text(String),
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            files: Files::default(),
            storage: BTreeMap::new(),
            storage_problem: None,
            secrets: BTreeMap::new(),
            secrets_problem: None,
            clipboard: None,
            copied_picture: None,
            clipboard_is_closed: false,
            printed: Vec::new(),
            requests: Vec::new(),
            opened: Vec::new(),
            tapped: Vec::new(),
            titles: Vec::new(),
            has_windows: false,
            windows_opened: Vec::new(),
            closed: Vec::new(),
            assets: HashMap::new(),
            foreign: Table::default(),
            name: "web".to_owned(),
            language: "en-US".to_owned(),
            folders: HashMap::new(),
            new_pictures: Vec::new(),
            changed_pictures: Vec::new(),
            pictures: Vec::new(),
            http: Vec::new(),
            parts: HashMap::new(),
            choices: VecDeque::new(),
            chosen: 0,
            places: VecDeque::new(),
            decisions: VecDeque::new(),
            replies: VecDeque::new(),
            // The same as `TestRandom()`.
            random: Random::new(1),
            ready: VecDeque::new(),
            watching: Vec::new(),
            unseen: Vec::new(),
            silence: Silence::default(),
            tapes: Vec::new(),
        }
    }
}

impl Memory {
    /// Prepares an answer to requests with a method such as `GET` and an address. Several are given one after the other, and then the last one
    /// again and again. An answer without an address is from the one that was asked.
    pub fn answer_http(
        &mut self,
        method: &str,
        url: &str,
        answer: Result<HttpResponse, HttpFailure>,
    ) {
        let known = self
            .http
            .iter_mut()
            .find(|script| script.method == method && script.url == url);
        match known {
            Some(script) => script.answers.push_back(answer),
            None => self.http.push(Script {
                method: method.to_owned(),
                url: url.to_owned(),
                answers: VecDeque::from([answer]),
            }),
        }
    }

    /// Prepares what is chosen the next time the program asks for files: names, media types and contents.
    pub fn choose_files(&mut self, files: Vec<(Str, Str, Vec<u8>)>) {
        self.choices.push_back(files);
    }

    /// Prepares the path that is chosen the next time the program asks for a folder, or for the place of a file.
    pub fn choose_place(&mut self, path: &str) {
        self.places.push_back(path.to_owned());
    }

    /// Files that somebody has chosen are in folders of their own.
    fn chosen(&mut self, many: bool) -> Vec<FileEntry> {
        let mut files = self.choices.pop_front().unwrap_or_default();
        if !many {
            files.truncate(1);
        }
        let mut entries = Vec::new();
        for (name, _, content) in files {
            self.chosen += 1;
            let path = format!("chosen/{}/{name}", self.chosen);
            let written = self.files.write(&path, content);
            entries.extend(written.and_then(|()| self.files.entry(&path)));
        }
        entries
    }

    /// The path that was chosen, which can be one where nothing is.
    fn chosen_place(&mut self) -> Option<FileEntry> {
        let path = self.places.pop_front()?;
        let new = |_| FileEntry {
            path: Str::new(&path),
            name: Str::new(path.rsplit('/').next().unwrap_or_default()),
            size: 0,
            changed: None,
            is_folder: false,
        };
        Some(self.files.entry(&path).unwrap_or_else(new))
    }

    /// Prepares the result of the next `save_as`, message of the system, question whether there may be some, or sharing.
    pub fn decide(&mut self, agreed: bool) {
        self.decisions.push_back(agreed);
    }

    /// Writes a file as another program does, or removes it.
    pub fn change_file(&mut self, path: &str, content: Option<Vec<u8>>) -> Result<(), FileFailure> {
        match content {
            Some(content) => self.files.write(path, content)?,
            None => self.files.remove(path)?,
        }
        self.changed(Watched::File(Files::path(path)));
        self.tell_since();
        Ok(())
    }

    /// Changes a text that is kept as another window of the app does, or removes it.
    pub fn change_stored(&mut self, key: &str, value: Option<&str>) {
        self.store(key, value.map(Str::new).as_ref());
        self.changed(Watched::Text(key.to_owned()));
    }

    /// Tells everybody who waits, or the next one who asks.
    fn changed(&mut self, what: Watched) {
        let before = self.watching.len();
        self.watching.retain(|(id, waited)| {
            if *waited == what {
                self.ready.push_back((*id, Answer::Changed));
            }
            *waited != what
        });
        if self.watching.len() == before && !self.unseen.contains(&what) {
            self.unseen.push(what);
        }
    }

    /// Whether a file isn't like this any more.
    fn differs(files: &Files, path: &str, size: u64, changed: Option<f64>) -> bool {
        !files
            .entry(path)
            .is_ok_and(|now| (now.size, now.changed) == (size, changed))
    }

    /// Tells those who wait for a file to be different.
    fn tell_since(&mut self) {
        let files = &self.files;
        self.watching.retain(|(id, waited)| {
            let Watched::Since(path, size, changed) = waited else {
                return true;
            };
            let is_told = Self::differs(files, path, *size, *changed);
            if is_told {
                self.ready.push_back((*id, Answer::Changed));
            }
            !is_told
        });
    }

    fn watch(&mut self, id: OperationId, what: Watched) -> Result<(), Trap> {
        match self.unseen.iter().position(|unseen| *unseen == what) {
            Some(at) => {
                self.unseen.swap_remove(at);
                self.ready.push_back((id, Answer::Changed));
            }
            None => self.watching.push((id, what)),
        }
        Ok(())
    }

    /// The program knows of it now.
    fn saw(&mut self, what: &Watched) {
        self.unseen.retain(|unseen| unseen != what);
    }

    fn http(&mut self, method: &str, url: &str, line: i32) -> Result<Answer, Trap> {
        let script = self
            .http
            .iter_mut()
            .find(|script| script.method == method && script.url == url);
        let Some(script) = script else {
            return Err(Trap::new(
                Code::TestOutside,
                format!(
                    "{method} {url} needs the network, which isn't there. Give `http` a service that answers itself, for example with \
                     `with {{ http: FakeHttp() }}`"
                ),
            ));
        };
        let answer = if script.answers.len() > 1 {
            script.answers.pop_front()
        } else {
            script.answers.front().cloned()
        };
        let mut answer = answer.expect("a script has at least one answer");
        if let Ok(response) = &mut answer
            && response.url.is_empty()
        {
            // As a server's answer has it: what stands behind `#` isn't sent.
            response.url = Str::new(url.split('#').next().unwrap_or_default());
        }
        if line != 0
            && let Ok(response) = &mut answer
        {
            let body = std::mem::take(&mut response.body);
            self.parts.insert(line, body);
        }
        Ok(Answer::Http(answer))
    }

    fn secret(&mut self, name: &str, ask: SecretAsk) -> SecretTold {
        if let Some(problem) = &self.secrets_problem {
            return problem.clone();
        }
        match ask {
            SecretAsk::Get => match self.secrets.get(name) {
                Some(text) => SecretTold::Text(text.clone()),
                None => SecretTold::Nothing,
            },
            SecretAsk::Set(text) => {
                self.secrets.insert(name.to_owned(), text);
                SecretTold::Done
            }
            SecretAsk::Remove => {
                self.secrets.remove(name);
                SecretTold::Done
            }
        }
    }
}

/// Sockets have nobody at the other end.
fn no_network(call: &SocketCall) -> Result<(), Trap> {
    let SocketCall::Open { url, .. } = call else {
        return Ok(());
    };
    let message = format!(
        "a socket for {url} needs the network, which isn't there. Give `socket` a service that answers itself, for example with \
         `with {{ socket: TestSocket() }}`"
    );
    Err(Trap::new(Code::TestOutside, message))
}

impl Platform for Memory {
    fn random(&mut self) -> f64 {
        self.random.float()
    }

    /// As if there were one. A test says with `arrivals.arrive` that a browser has come.
    fn open_door(&mut self, _: &str, _: &str, _: &str) -> Option<u16> {
        Some(51004)
    }

    fn secret(&mut self, bytes: usize) -> Option<String> {
        Some(made_up_secret(bytes, || self.random.float()))
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        self.requests.push(request.clone());
        let answer = match request {
            Request::Http {
                method, url, line, ..
            } => self.http(method, &url, line)?,
            // All of it is the first part.
            Request::HttpPart { line, .. } => {
                let rest = self.parts.get_mut(&line);
                Answer::HttpPart(Ok(rest.map(std::mem::take).unwrap_or_default()))
            }
            Request::ReadFile(path) => {
                self.saw(&Watched::File(Files::path(&path)));
                Answer::Bytes(self.files.read(&path).map(<[u8]>::to_vec))
            }
            Request::WriteFile {
                path,
                data,
                overwrite,
                time,
            } => Answer::Done(if !overwrite && self.files.exists(&path) {
                Err(FileFailure::AlreadyExists)
            } else {
                self.saw(&Watched::File(Files::path(&path)));
                self.files.time = time;
                self.files.write(&path, data)
            }),
            Request::AppendFile { path, data, time } => {
                self.saw(&Watched::File(Files::path(&path)));
                self.files.time = time;
                Answer::Done(self.files.append(&path, &data))
            }
            Request::AlterFiles {
                how,
                from,
                to,
                time,
            } => {
                self.files.time = time;
                Answer::Done(match how {
                    Alteration::MakeFolder => self.files.make_folder(&from),
                    Alteration::Move => self.files.move_to(&from, &to, false),
                    Alteration::Copy => self.files.move_to(&from, &to, true),
                    Alteration::Replace => self.files.replace(&from, &to),
                })
            }
            Request::ReadPart {
                path,
                from,
                to,
                whole_lines,
            } => Answer::Bytes(self.files.read_part(&path, from, to, whole_lines)),
            Request::FileDiffers(path, size, changed) => {
                if !Self::differs(&self.files, &path, size, changed) {
                    let what = Watched::Since(path, size, changed);
                    self.watching.push((id, what));
                    return Ok(());
                }
                Answer::Changed
            }
            Request::FileChanged(path) => {
                let what = Watched::File(Files::path(&path));
                return self.watch(id, what);
            }
            Request::StoredChanged(key) => {
                return self.watch(id, Watched::Text(key.to_string()));
            }
            Request::RemoveFile(path) => Answer::Done(self.files.remove(&path)),
            Request::Entry(path) => Answer::Entry(self.files.entry(&path)),
            Request::Entries(path) => Answer::Entries(self.files.entries(&path)),
            Request::WholePath(path) => {
                Answer::Bytes(self.files.whole_path(&path).map(String::into_bytes))
            }
            Request::ChooseFiles { many, .. } => Answer::Files(self.chosen(many)),
            Request::ChooseFolder | Request::ChoosePlace(_) => {
                Answer::Files(self.chosen_place().into_iter().collect())
            }
            Request::SaveAs(..) | Request::AskToNotify | Request::Notify { .. } => {
                Answer::Agreed(self.decisions.pop_front().unwrap_or(false))
            }
            Request::FullScreen { .. } => Answer::Agreed(true),
            Request::Schedule { .. } => {
                Answer::Scheduled(match self.decisions.pop_front().unwrap_or(false) {
                    true => Scheduled::WhileRunning,
                    false => Scheduled::Refused,
                })
            }
            Request::Question { .. } => {
                Answer::Chosen(self.replies.pop_front().unwrap_or(Chosen::Refused))
            }
            // Nobody says no.
            Request::KeepAwake { .. } => return Ok(()),
            // Nobody hears it.
            Request::Speak { .. } => Answer::Spoken(Spoken::Done),
            // And nobody has a gamepad.
            Request::Pad => return Ok(()),
            // No browser comes.
            Request::Hear(_) => return Ok(()),
            Request::MenuChoice { .. } => Answer::Text(None),
            Request::Share { .. } => Answer::Shared(match self.decisions.pop_front() {
                Some(true) => Sharing::Shared,
                _ => Sharing::Cancelled,
            }),
            Request::Location(_) => {
                return Err(Trap::new(
                    Code::TestOutside,
                    "nobody knows where a test is. Give `location` a service that says it, for example with `with { location: TestLocation() }`"
                        .to_owned(),
                ));
            }
            Request::Socket(call) => return no_network(&call),
            Request::NewsOfTape(line) => {
                self.silence.wait(id, line);
                return Ok(());
            }
            Request::PlaceOfTape(_) => Answer::Place(0.0),
            Request::NewsOfCamera(_) => Answer::Camera(Sight::new(Seen::Silent)),
            Request::Photo(_) => Answer::Photo(Shot::default()),
            Request::NewsOfMicrophone(_) => Answer::Microphone(Heard::new(Sense::Silent)),
            Request::Secret(name, ask) => Answer::Secret(self.secret(&name, ask)),
            Request::Picture(call) => Answer::Converted(call.work()),
            Request::ReadClipboard => Answer::Text(self.clipboard.clone()),
            Request::ReadPicture => {
                Answer::Bytes(self.copied_picture.clone().ok_or(FileFailure::NotFound))
            }
            Request::CopyPicture(data) => {
                if !self.clipboard_is_closed {
                    self.clipboard = None;
                    self.copied_picture = Some(data);
                }
                Answer::Agreed(!self.clipboard_is_closed)
            }
            Request::ReadInput => Answer::Text(None),
            Request::ShowAtPrompt => Answer::Agreed(false),
            Request::Foreign {
                function,
                arguments,
            } => {
                let result = self.foreign.call(Code::TestOutside, &function, &arguments);
                if result
                    .as_ref()
                    .is_err_and(|stop| stop.code() == Code::TestOutside)
                {
                    return result.map(drop);
                }
                Answer::Foreign(result)
            }
        };
        self.ready.push_back((id, answer));
        self.tell_since();
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.ready.pop_front().or_else(|| {
            let (id, news) = self.silence.next_news()?;
            Some((id, Answer::Tape(news)))
        })
    }

    fn tape(&mut self, call: TapeCall) {
        self.silence.call(&call);
        self.tapes.push(call);
    }

    fn cancel(&mut self, id: OperationId) {
        self.silence.cancel(id);
        self.ready.retain(|(other, _)| *other != id);
        self.watching.retain(|(other, _)| *other != id);
    }

    fn close_http(&mut self, line: i32) {
        self.parts.remove(&line);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.saw(&Watched::Text(key.to_owned()));
        self.storage.get(key).cloned()
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        if self.storage_problem.is_some() {
            return;
        }
        match value {
            Some(value) => self.storage.insert(key.to_owned(), value.clone()),
            None => self.storage.remove(key),
        };
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.storage_problem
    }

    fn copy_text(&mut self, text: &str) -> bool {
        if !self.clipboard_is_closed {
            self.clipboard = Some(Str::new(text));
            self.copied_picture = None;
        }
        !self.clipboard_is_closed
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.titles.push((window, title.to_owned()));
    }

    fn open_window(&mut self, window: u32) -> bool {
        if self.has_windows {
            self.windows_opened.push(window);
        }
        self.has_windows
    }

    fn close_window(&mut self, window: u32) {
        self.closed.push(window);
    }

    fn tap(&mut self, tap: Tap) {
        self.tapped.push(tap);
    }

    fn open_url(&mut self, url: &str) {
        self.opened.push(url.to_owned());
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

    fn picture(&mut self, _: ImageRef, source: &Image) -> Option<Picture> {
        match source {
            // A text in Markdown has the names of its pictures in it.
            Image::Url(name) | Image::Asset(name) => {
                let file = std::fs::read(self.assets.get(name.as_str())?).ok()?;
                decode_picture(&file)
            }
            _ => made_picture(source),
        }
    }

    fn matches_picture(
        &mut self,
        file: FileId,
        name: &str,
        picture: &Pixmap,
    ) -> Result<bool, Trap> {
        if let Some(folder) = self.folders.get(&file) {
            let approved = folder.join(format!("{name}.png"));
            let is_new = !approved.exists();
            let is_same = super::compare_picture(folder, name, picture).map_err(|error| {
                Trap::new(
                    Code::TestOutside,
                    format!("the picture {name:?} can't be compared: {error}"),
                )
            })?;
            if !is_same {
                let changed = folder.join(format!("{name}.new.png"));
                self.changed_pictures.push(changed);
            } else if is_new {
                self.new_pictures.push(approved);
            }
            return Ok(is_same);
        }
        let known = self
            .pictures
            .iter()
            .find(|(module, known, _)| *module == file && known == name);
        if let Some((_, _, known)) = known {
            return Ok(known == picture);
        }
        self.pictures.push((file, name.to_owned(), picture.clone()));
        Ok(true)
    }

    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        self.foreign.call(Code::TestOutside, function, arguments)
    }
}

/// Files in memory. A path is a list of names with `/` in between; `.` and `..` mean what they mean elsewhere, and there is no difference
/// between a path with `/` at the start and without.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files {
    all: BTreeMap<Vec<String>, Kept>,
    /// When it is, in ms since 1970, for what changes from now on.
    pub time: f64,
}

/// What is under a path.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    /// None of a folder.
    content: Option<Vec<u8>>,
    changed: f64,
}

fn is_a_folder(path: &str) -> FileFailure {
    FileFailure::Other(format!("{path:?} is a folder"))
}

impl Files {
    fn path(path: &str) -> Vec<String> {
        let mut names = Vec::new();
        for name in path.split('/') {
            match name {
                "" | "." => {}
                ".." => {
                    names.pop();
                }
                name => names.push(name.to_owned()),
            }
        }
        names
    }

    /// Whether nothing was ever here.
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The content of a file.
    pub fn read(&self, path: &str) -> Result<&[u8], FileFailure> {
        let names = Self::path(path);
        match self.all.get(&names) {
            Some(Kept {
                content: Some(content),
                ..
            }) => Ok(content),
            Some(_) => Err(is_a_folder(path)),
            None if names.is_empty() => Err(is_a_folder(path)),
            None => Err(FileFailure::NotFound),
        }
    }

    /// The bytes of a file from a place up to another. With `whole_lines` they end behind the last line break in them, or behind the next one when
    /// there is none.
    pub fn read_part(
        &self,
        path: &str,
        from: i64,
        to: i64,
        whole_lines: bool,
    ) -> Result<Vec<u8>, FileFailure> {
        let content = self.read(path)?;
        let (from, to) = (from.max(0), to.max(0));
        if to.saturating_sub(from) > i32::MAX.into() {
            let why = "a part of a file can have 2 GB at most";
            return Err(FileFailure::Other(why.to_owned()));
        }
        let place = |at: i64| usize::try_from(at).map_or(content.len(), |at| at.min(content.len()));
        let (start, mut end) = (place(from), place(to));
        if start >= end {
            return Ok(Vec::new());
        }
        if whole_lines {
            let is_break = |byte: &u8| *byte == b'\n';
            end = match content[start..end].iter().rposition(is_break) {
                Some(last) => start + last + 1,
                None => {
                    let next = content[end..].iter().position(is_break);
                    next.map_or(content.len(), |next| end + next + 1)
                }
            };
        }
        Ok(content[start..end].to_vec())
    }

    /// Makes the folders above something.
    fn make_above(&mut self, names: &[String]) -> Result<(), FileFailure> {
        for count in 1..names.len() {
            let folder = Kept {
                content: None,
                changed: self.time,
            };
            let above = &names[..count];
            let there = self.all.entry(above.to_vec()).or_insert(folder);
            if there.content.is_some() {
                return Err(FileFailure::Other(format!(
                    "{:?} is a file, not a folder",
                    above.join("/")
                )));
            }
        }
        Ok(())
    }

    /// The path from the top, with the folders above it.
    pub fn whole_path(&mut self, path: &str) -> Result<String, FileFailure> {
        let names = Self::path(path);
        self.make_above(&names)?;
        Ok(format!("/{}", names.join("/")))
    }

    /// Writes a file, and makes the folders above it.
    pub fn write(&mut self, path: &str, content: Vec<u8>) -> Result<(), FileFailure> {
        let names = Self::path(path);
        if self.is_folder(&names) {
            return Err(is_a_folder(path));
        }
        self.make_above(&names)?;
        let file = Kept {
            content: Some(content),
            changed: self.time,
        };
        self.all.insert(names, file);
        Ok(())
    }

    /// Writes at the end of a file, or makes it.
    pub fn append(&mut self, path: &str, data: &[u8]) -> Result<(), FileFailure> {
        let before: &[u8] = match self.read(path) {
            Err(FileFailure::NotFound) => &[],
            before => before?,
        };
        let all = [before, data].concat();
        self.write(path, all)
    }

    fn is_folder(&self, names: &[String]) -> bool {
        names.is_empty() || matches!(self.all.get(names), Some(Kept { content: None, .. }))
    }

    /// Whether a file or a folder is there.
    pub fn exists(&self, path: &str) -> bool {
        self.has(&Self::path(path))
    }

    fn has(&self, names: &[String]) -> bool {
        names.is_empty() || self.all.contains_key(names)
    }

    /// Removes a file.
    pub fn remove(&mut self, path: &str) -> Result<(), FileFailure> {
        self.read(path)?;
        self.all.remove(&Self::path(path));
        Ok(())
    }

    /// What is at a path. As in every test, only files have a time.
    pub fn entry(&self, path: &str) -> Result<FileEntry, FileFailure> {
        let names = Self::path(path);
        if !self.has(&names) {
            return Err(FileFailure::NotFound);
        }
        let mut parts = path.rsplit('/');
        let name = parts.find(|part| !part.is_empty() && *part != ".");
        Ok(self.entry_of(
            path,
            name.filter(|name| *name != "..").unwrap_or(""),
            &names,
        ))
    }

    fn entry_of(&self, path: &str, name: &str, names: &[String]) -> FileEntry {
        let file = self.all.get(names).filter(|kept| kept.content.is_some());
        let content = file.and_then(|file| file.content.as_ref());
        FileEntry {
            path: Str::new(path),
            name: Str::new(name),
            size: content.map_or(0, |content| content.len() as u64),
            changed: file.map(|file| file.changed),
            is_folder: file.is_none(),
        }
    }

    /// The files and folders directly in a folder, by name.
    pub fn entries(&self, path: &str) -> Result<Vec<FileEntry>, FileFailure> {
        let folder = Self::path(path);
        if !self.is_folder(&folder) {
            return Err(match self.has(&folder) {
                true => FileFailure::Other(format!("{path:?} is a file")),
                false => FileFailure::NotFound,
            });
        }
        let is_top = !path.starts_with('/') && path.split('/').all(|part| matches!(part, "" | "."));
        let start = match path {
            _ if is_top => String::new(),
            path if path.ends_with('/') => path.to_owned(),
            path => format!("{path}/"),
        };
        let inside = self.inside(&folder);
        let inside = inside.filter(|names| names.len() == folder.len() + 1);
        let entries = inside.map(|names| {
            let name = &names[folder.len()];
            self.entry_of(&format!("{start}{name}"), name, names)
        });
        Ok(entries.collect())
    }

    /// The paths of something and of all that is in it.
    fn inside<'a>(&'a self, names: &'a [String]) -> impl Iterator<Item = &'a Vec<String>> {
        // It comes directly after it.
        let from = self.all.range(names.to_vec()..).map(|(path, _)| path);
        from.take_while(move |path| path.starts_with(names))
    }

    /// Makes a folder, and those above it.
    pub fn make_folder(&mut self, path: &str) -> Result<(), FileFailure> {
        let mut names = Self::path(path);
        if self.is_folder(&names) {
            return Ok(());
        }
        if self.has(&names) {
            return Err(FileFailure::AlreadyExists);
        }
        names.push(String::new());
        self.make_above(&names)
    }

    /// Gives something another path, where nothing is yet. With `keeps`, it has the old one too.
    pub fn move_to(&mut self, from: &str, to: &str, keeps: bool) -> Result<(), FileFailure> {
        let (old, new) = (Self::path(from), Self::path(to));
        if !self.has(&old) {
            return Err(FileFailure::NotFound);
        }
        if self.has(&new) {
            return Err(FileFailure::AlreadyExists);
        }
        if self.is_folder(&old) && new.starts_with(&old) {
            let done = if keeps { "copied" } else { "moved" };
            return Err(FileFailure::Other(format!(
                "a folder can't be {done} into itself"
            )));
        }
        self.make_above(&new)?;
        let all: Vec<_> = self.inside(&old).cloned().collect();
        for path in all {
            let place = [&new[..], &path[old.len()..]].concat();
            let kept = if keeps {
                self.all.get(&path).map(|kept| Kept {
                    changed: self.time,
                    ..kept.clone()
                })
            } else {
                self.all.remove(&path)
            };
            self.all.extend(kept.map(|kept| (place, kept)));
        }
        Ok(())
    }

    /// Moves a file, also over another one.
    pub fn replace(&mut self, from: &str, to: &str) -> Result<(), FileFailure> {
        let (old, new) = (Self::path(from), Self::path(to));
        if !self.has(&old) {
            return Err(FileFailure::NotFound);
        }
        if self.has(&new) {
            if self.is_folder(&old) || self.is_folder(&new) {
                return Err(FileFailure::AlreadyExists);
            }
            if old == new {
                return Ok(());
            }
            self.all.remove(&new);
        }
        self.move_to(from, to, false)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn others_change_something() {
        let mut memory = Memory::default();
        let path = Str::new("notes/a.txt");
        let ask = |memory: &mut Memory, id: u32, request: Request| {
            memory.start(OperationId(id.into()), request).unwrap();
            memory.finished().map(|(id, answer)| (id.0 as u32, answer))
        };
        let wait = || Request::FileChanged(path.clone());
        assert_eq!(ask(&mut memory, 1, wait()), None);
        let mine = Request::WriteFile {
            path: path.clone(),
            data: vec![1],
            overwrite: true,
            time: 0.0,
        };
        assert_eq!(ask(&mut memory, 2, mine), Some((2, Answer::Done(Ok(())))));
        assert_eq!(memory.finished(), None, "what the program writes itself");
        memory.change_file("/notes/./a.txt", Some(vec![2])).unwrap();
        let told = memory.finished().map(|(id, answer)| (id.0 as u32, answer));
        assert_eq!(told, Some((1, Answer::Changed)));
        // Nobody waits, and the next one hears of it, unless the program has read the file since.
        memory.change_file("notes/a.txt", None).unwrap();
        assert_eq!(ask(&mut memory, 3, wait()), Some((3, Answer::Changed)));
        memory.change_file("notes/a.txt", Some(vec![3])).unwrap();
        let read = Some((4, Answer::Bytes(Ok(vec![3]))));
        assert_eq!(ask(&mut memory, 4, Request::ReadFile(path.clone())), read);
        assert_eq!(ask(&mut memory, 5, wait()), None);
        memory.cancel(OperationId(5));
        // The same for texts.
        let wait = || Request::StoredChanged(Str::new("user"));
        memory.store("user", Some(&Str::new("a")));
        assert_eq!(ask(&mut memory, 6, wait()), None);
        memory.change_stored("other", Some("x"));
        assert_eq!(memory.finished(), None);
        memory.change_stored("user", None);
        assert_eq!(memory.finished().map(|(_, a)| a), Some(Answer::Changed));
        assert_eq!(memory.stored("user"), None);
    }

    #[test]
    fn files() {
        let mut files = Files::default();
        let list = |files: &Files, path: &str| {
            let entries = files.entries(path)?;
            let paths = entries.iter().map(|file| file.path.to_string());
            Ok(paths.collect::<Vec<_>>().join(" "))
        };
        let is = |text: &str| Ok(text.to_owned());
        assert_eq!(list(&files, ""), is(""));
        assert_eq!(list(&files, "notes"), Err(FileFailure::NotFound));
        files.write("notes/b.txt", b"b".to_vec()).unwrap();
        files.write("/notes/./a.txt", b"a".to_vec()).unwrap();
        files
            .write("notes/old/../old/c.txt", b"c".to_vec())
            .unwrap();
        files.write("notes.txt", b"n".to_vec()).unwrap();
        assert_eq!(
            list(&files, "notes/"),
            is("notes/a.txt notes/b.txt notes/old")
        );
        assert_eq!(list(&files, "."), is("notes notes.txt"));
        assert_eq!(list(&files, "/"), is("/notes /notes.txt"));
        assert_eq!(files.read("notes/a.txt"), Ok(&b"a"[..]));
        assert_eq!(files.read("notes/x.txt"), Err(FileFailure::NotFound));
        assert!(matches!(files.read("notes"), Err(FileFailure::Other(_))));
        assert!(matches!(
            files.write("notes/a.txt/x", vec![]),
            Err(FileFailure::Other(_))
        ));
        assert!(matches!(
            files.write("notes", vec![]),
            Err(FileFailure::Other(_))
        ));
        assert!(matches!(
            files.entries("notes/a.txt"),
            Err(FileFailure::Other(_))
        ));
        assert_eq!(files.remove("notes/old/c.txt"), Ok(()));
        assert_eq!(files.remove("notes/old/c.txt"), Err(FileFailure::NotFound));
        assert_eq!(
            list(&files, "notes/old"),
            is(""),
            "a folder stays without files"
        );
    }

    #[test]
    fn parts_of_files() {
        let mut files = Files::default();
        files.write("log", "a\nbé\nlast".into()).unwrap();
        let part = |from, to, whole_lines| {
            let bytes = files.read_part("log", from, to, whole_lines).unwrap();
            String::from_utf8(bytes).unwrap()
        };
        assert_eq!(part(-5, 3, false), "a\nb");
        assert_eq!(part(2, i64::from(i32::MAX), false), "bé\nlast");
        assert_eq!(part(3, 3, true), "");
        assert_eq!(part(5, 2, true), "");
        assert_eq!(part(1 << 40, (1 << 40) + 5, true), "");
        assert_eq!(part(0, 4, true), "a\n", "the last line isn't whole");
        assert_eq!(part(2, 4, true), "bé\n", "it goes on to the end of it");
        assert_eq!(part(6, 8, true), "last");
        assert!(files.read_part("log", 0, i64::MAX, false).is_err());
        assert_eq!(
            files.read_part("other", 0, 1, false),
            Err(FileFailure::NotFound)
        );
    }

    #[test]
    fn files_move_and_are_copied() {
        let mut files = Files {
            time: 5.0,
            ..Files::default()
        };
        files.append("a/b/c.txt", b"one").unwrap();
        files.append("a/b/c.txt", b" two").unwrap();
        files.time = 7.0;
        assert_eq!(files.make_folder("a/b"), Ok(()));
        assert_eq!(files.make_folder("x/y"), Ok(()));
        assert_eq!(
            files.make_folder("a/b/c.txt"),
            Err(FileFailure::AlreadyExists)
        );
        for keeps in [false, true] {
            let to = |files: &mut Files, from, to| files.move_to(from, to, keeps);
            assert_eq!(to(&mut files, "none", "x/z"), Err(FileFailure::NotFound));
            for there in ["a", "x/y", "a/b/c.txt", "."] {
                let same = to(&mut files, "a", there);
                assert_eq!(same, Err(FileFailure::AlreadyExists), "{there}");
            }
            for inside in ["a/new", "a/b/../b/d", "x/../a/q"] {
                let into_itself = to(&mut files, "a", inside);
                assert!(matches!(into_itself, Err(FileFailure::Other(_))));
            }
            assert!(to(&mut files, "x", "a/b/c.txt/x").is_err());
        }
        assert_eq!(files.move_to("a/b", "x/new/b", true), Ok(()));
        assert_eq!(files.move_to("a", "x/moved", false), Ok(()));
        assert!(!files.exists("a"));
        let about = |path: &str| {
            let file = files.entry(path).unwrap();
            (file.name.to_string(), file.size, file.changed)
        };
        let name = || "c.txt".to_owned();
        assert_eq!(about("x/new/b/c.txt"), (name(), 7, Some(7.0)));
        assert_eq!(about("x/moved/b/c.txt"), (name(), 7, Some(5.0)));
        assert_eq!(about("x/moved/b/"), ("b".to_owned(), 0, None));
        assert_eq!(about("x/.."), (String::new(), 0, None));
    }

    #[test]
    fn a_file_is_different() {
        let mut memory = Memory::default();
        memory.change_file("a", Some(vec![1])).unwrap();
        let mut ask = |request: Request| {
            memory.start(OperationId(1), request).unwrap();
            memory.finished().map(|(_, answer)| answer)
        };
        let path = Str::new("a");
        let differs = |size, time| Request::FileDiffers(Str::new("a"), size, time);
        assert_eq!(ask(differs(2, Some(0.0))), Some(Answer::Changed));
        assert_eq!(ask(differs(1, None)), Some(Answer::Changed));
        assert_eq!(ask(differs(1, Some(0.0))), None);
        let append = Request::AppendFile {
            path,
            data: vec![2],
            time: 0.0,
        };
        assert_eq!(ask(append), Some(Answer::Done(Ok(()))));
        assert_eq!(ask(Request::ReadClipboard), Some(Answer::Changed));
    }

    #[test]
    fn chosen_files_are_there() {
        let mut memory = Memory::default();
        memory.choose_files(vec![(Str::new("a.txt"), Str::new("text/plain"), vec![1])]);
        memory.choose_place("new/b.txt");
        let requests = vec![
            Request::ChooseFiles {
                types: vec![],
                many: true,
            },
            Request::ReadFile(Str::new("chosen/1/a.txt")),
            Request::ChoosePlace(Str::new("b.txt")),
            Request::ChooseFolder,
        ];
        let answers = answers(&mut memory, requests);
        assert_eq!(answers[1], Answer::Bytes(Ok(vec![1])));
        let paths = |answer: &Answer| match answer {
            Answer::Files(files) => files.iter().map(|file| file.path.to_string()).collect(),
            _ => Vec::new(),
        };
        assert_eq!(paths(&answers[0]), ["chosen/1/a.txt"]);
        assert_eq!(paths(&answers[2]), ["new/b.txt"]);
        assert_eq!(answers[3], Answer::Files(vec![]));
    }

    fn answers(memory: &mut Memory, requests: Vec<Request>) -> Vec<Answer> {
        for (i, request) in requests.into_iter().enumerate() {
            memory.start(OperationId(i as u64), request).unwrap();
        }
        std::iter::from_fn(|| memory.finished())
            .map(|(_, answer)| answer)
            .collect()
    }

    #[test]
    fn operations() {
        let mut memory = Memory::default();
        let path = Str::new("a.txt");
        let file = FileEntry {
            path: path.clone(),
            name: path.clone(),
            size: 2,
            changed: Some(3.0),
            is_folder: false,
        };
        let requests = vec![
            Request::ReadFile(path.clone()),
            Request::WriteFile {
                path: path.clone(),
                data: vec![1, 2],
                overwrite: true,
                time: 3.0,
            },
            Request::ReadFile(path.clone()),
            Request::Entries(Str::new("")),
            Request::ChooseFiles {
                types: vec![],
                many: true,
            },
            Request::SaveAs(path.clone(), vec![]),
            Request::ReadClipboard,
        ];
        assert_eq!(
            answers(&mut memory, requests),
            [
                Answer::Bytes(Err(FileFailure::NotFound)),
                Answer::Done(Ok(())),
                Answer::Bytes(Ok(vec![1, 2])),
                Answer::Entries(Ok(vec![file])),
                Answer::Files(vec![]),
                Answer::Agreed(false),
                Answer::Text(None),
            ]
        );
    }

    #[test]
    fn cancelled_operations_have_no_answer() {
        let mut memory = Memory::default();
        memory
            .start(OperationId(1), Request::ReadClipboard)
            .unwrap();
        memory
            .start(OperationId(2), Request::ReadClipboard)
            .unwrap();
        memory.cancel(OperationId(1));
        assert_eq!(
            memory.finished(),
            Some((OperationId(2), Answer::Text(None)))
        );
        assert_eq!(memory.finished(), None);
    }

    fn get(url: &str) -> Request {
        Request::Http {
            method: "GET",
            url: Str::new(url),
            headers: vec![],
            body: Vec::new(),
            timeout: 30_000.0,
            redirects: true,
            most: 1000,
            line: 0,
        }
    }

    #[test]
    fn requests_without_an_answer_stop() {
        let mut memory = Memory::default();
        let stop = memory
            .start(OperationId(0), get("https://a.example/"))
            .unwrap_err();
        assert_eq!(stop.code(), Code::TestOutside);
        assert!(
            stop.message().contains("GET https://a.example/"),
            "{}",
            stop.message()
        );
    }

    #[test]
    fn requests_with_answers() {
        let mut memory = Memory::default();
        let page = |body: &str| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: body.into(),
                url: Str::new("https://a.example/"),
                took: Duration::ZERO,
            })
        };
        memory.answer_http("GET", "https://a.example/", page("one"));
        memory.answer_http("GET", "https://a.example/", Err(HttpFailure::Offline));
        let requests = vec![get("https://a.example/"); 3];
        assert_eq!(
            answers(&mut memory, requests),
            [
                Answer::Http(page("one")),
                Answer::Http(Err(HttpFailure::Offline)),
                Answer::Http(Err(HttpFailure::Offline))
            ]
        );
    }

    #[test]
    fn an_answer_says_its_address() {
        let mut memory = Memory::default();
        let answer = |url: &str| {
            Ok(HttpResponse {
                status: 200,
                headers: vec![],
                body: Vec::new(),
                url: Str::new(url),
                took: Duration::ZERO,
            })
        };
        memory.answer_http("GET", "https://a.example/?b=1#c", answer(""));
        memory.answer_http(
            "GET",
            "https://a.example/old",
            answer("https://a.example/new"),
        );
        let requests = vec![
            get("https://a.example/?b=1#c"),
            get("https://a.example/old"),
        ];
        assert_eq!(
            answers(&mut memory, requests),
            [
                Answer::Http(answer("https://a.example/?b=1")),
                Answer::Http(answer("https://a.example/new"))
            ]
        );
    }
}
