//! A world that only exists in memory, for tests of programs and for tools that show a program without running it for real.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;

use mosaic_base::FileId;
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture, Str};

use super::{
    Answer, FileFailure, Heard, HttpFailure, HttpResponse, OperationId, Platform, Request, Sense,
    Sharing, Silence, SocketCall, StorageProblem, TapeCall, decode_picture, made_picture,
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
    /// The text on the clipboard.
    pub clipboard: Option<Str>,
    /// The program may not write to the clipboard, as in a browser where nobody has pressed anything.
    pub clipboard_is_closed: bool,
    /// Every line that was printed.
    pub printed: Vec<String>,
    /// Every operation that was started, in order.
    pub requests: Vec<Request>,
    /// Addresses that the program wanted to open.
    pub opened: Vec<String>,
    /// Titles that the program gave to windows, in order.
    pub titles: Vec<(u32, String)>,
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
    choices: VecDeque<Vec<(Str, Str, Vec<u8>)>>,
    decisions: VecDeque<bool>,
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
    Text(String),
}

impl Default for Memory {
    fn default() -> Self {
        Self {
            files: Files::default(),
            storage: BTreeMap::new(),
            storage_problem: None,
            clipboard: None,
            clipboard_is_closed: false,
            printed: Vec::new(),
            requests: Vec::new(),
            opened: Vec::new(),
            titles: Vec::new(),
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
            choices: VecDeque::new(),
            decisions: VecDeque::new(),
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

    fn http(&mut self, method: &str, url: &str) -> Result<Answer, Trap> {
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
        Ok(Answer::Http(answer))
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

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        self.requests.push(request.clone());
        let answer = match request {
            Request::Http { method, url, .. } => self.http(method, &url)?,
            Request::ReadFile(path) => {
                self.saw(&Watched::File(Files::path(&path)));
                Answer::Bytes(self.files.read(&path).map(<[u8]>::to_vec))
            }
            Request::WriteFile {
                path,
                data,
                overwrite,
            } => Answer::Done(if !overwrite && self.files.exists(&path) {
                Err(FileFailure::AlreadyExists)
            } else {
                self.files.write(&path, data)
            }),
            Request::FileChanged(path) => {
                let what = Watched::File(Files::path(&path));
                return self.watch(id, what);
            }
            Request::StoredChanged(key) => {
                return self.watch(id, Watched::Text(key.to_string()));
            }
            Request::RemoveFile(path) => Answer::Done(self.files.remove(&path)),
            Request::ListFolder(path) => {
                let names = self.files.list(&path);
                Answer::Names(names.map(|names| names.iter().map(|name| Str::new(name)).collect()))
            }
            Request::ChooseFiles { many, .. } => {
                let mut files = self.choices.pop_front().unwrap_or_default();
                if !many {
                    files.truncate(1);
                }
                Answer::Files(files)
            }
            Request::SaveAs(..) | Request::AskToNotify | Request::Notify { .. } => {
                Answer::Agreed(self.decisions.pop_front().unwrap_or(false))
            }
            Request::Share { .. } => Answer::Shared(match self.decisions.pop_front() {
                Some(true) => Sharing::Shared,
                _ => Sharing::Cancelled,
            }),
            Request::Socket(call) => return no_network(&call),
            Request::NewsOfTape(line) => {
                self.silence.wait(id, line);
                return Ok(());
            }
            Request::PlaceOfTape(_) => Answer::Place(0.0),
            Request::NewsOfMicrophone(_) => Answer::Microphone(Heard::new(Sense::Silent)),
            Request::ReadClipboard => Answer::Text(self.clipboard.clone()),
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
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.ready.pop_front().or_else(|| {
            let (id, news) = self.silence.next()?;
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
        }
        !self.clipboard_is_closed
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.titles.push((window, title.to_owned()));
    }

    fn close_window(&mut self, window: u32) {
        self.closed.push(window);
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
/// between a path with `/` at the start and without. Folders come and go with what is in them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Files(BTreeMap<Vec<String>, Vec<u8>>);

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

    fn is_folder(&self, path: &[String]) -> bool {
        // Everything in a folder comes directly after it.
        path.is_empty()
            || self
                .0
                .range(path.to_vec()..)
                .find(|(file, _)| *file != path)
                .is_some_and(|(file, _)| file.starts_with(path))
    }

    /// The content of a file.
    pub fn read(&self, path: &str) -> Result<&[u8], FileFailure> {
        let names = Self::path(path);
        match self.0.get(&names) {
            Some(content) => Ok(content),
            None if self.is_folder(&names) => {
                Err(FileFailure::Other(format!("{path:?} is a folder")))
            }
            None => Err(FileFailure::NotFound),
        }
    }

    /// Writes a file, and the folders around it.
    pub fn write(&mut self, path: &str, content: Vec<u8>) -> Result<(), FileFailure> {
        let names = Self::path(path);
        if self.is_folder(&names) {
            return Err(FileFailure::Other(format!("{path:?} is a folder")));
        }
        if let Some(around) = (1..names.len()).find(|n| self.0.contains_key(&names[..*n])) {
            return Err(FileFailure::Other(format!(
                "{:?} is a file, not a folder",
                names[..around].join("/")
            )));
        }
        self.0.insert(names, content);
        Ok(())
    }

    /// Whether a file or a folder is there.
    pub fn exists(&self, path: &str) -> bool {
        let names = Self::path(path);
        self.0.contains_key(&names) || self.is_folder(&names)
    }

    /// Removes a file.
    pub fn remove(&mut self, path: &str) -> Result<(), FileFailure> {
        let names = Self::path(path);
        match self.0.remove(&names) {
            Some(_) => Ok(()),
            None if self.is_folder(&names) => {
                Err(FileFailure::Other(format!("{path:?} is a folder")))
            }
            None => Err(FileFailure::NotFound),
        }
    }

    /// Names of the files and folders directly in a folder, in alphabetical order.
    pub fn list(&self, path: &str) -> Result<Vec<&str>, FileFailure> {
        let names = Self::path(path);
        if !self.is_folder(&names) {
            return Err(match self.0.contains_key(&names) {
                true => FileFailure::Other(format!("{path:?} is a file")),
                false => FileFailure::NotFound,
            });
        }
        let inside = self
            .0
            .range(names.clone()..)
            .map(|(file, _)| file)
            .take_while(|file| file.starts_with(&names));
        let found: BTreeSet<&str> = inside
            .filter_map(|file| file.get(names.len()))
            .map(String::as_str)
            .collect();
        Ok(found.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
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
        assert_eq!(files.list(""), Ok(vec![]));
        assert_eq!(files.list("notes"), Err(FileFailure::NotFound));
        files.write("notes/b.txt", b"b".to_vec()).unwrap();
        files.write("/notes/./a.txt", b"a".to_vec()).unwrap();
        files
            .write("notes/old/../old/c.txt", b"c".to_vec())
            .unwrap();
        files.write("notes.txt", b"n".to_vec()).unwrap();
        assert_eq!(files.list("notes/"), Ok(vec!["a.txt", "b.txt", "old"]));
        assert_eq!(files.list("."), Ok(vec!["notes", "notes.txt"]));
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
            files.list("notes/a.txt"),
            Err(FileFailure::Other(_))
        ));
        assert_eq!(files.remove("notes/old/c.txt"), Ok(()));
        assert_eq!(files.remove("notes/old/c.txt"), Err(FileFailure::NotFound));
        assert_eq!(files.list("notes/old"), Err(FileFailure::NotFound));
        assert_eq!(files.list("notes"), Ok(vec!["a.txt", "b.txt"]));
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
        let requests = vec![
            Request::ReadFile(path.clone()),
            Request::WriteFile {
                path: path.clone(),
                data: vec![1, 2],
                overwrite: true,
            },
            Request::ReadFile(path.clone()),
            Request::ListFolder(Str::new("")),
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
                Answer::Names(Ok(vec![path])),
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
            body: Str::default(),
            timeout: 30_000.0,
            redirects: true,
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
                body: Str::new(body),
                url: Str::new("https://a.example/"),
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
                body: Str::default(),
                url: Str::new(url),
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
