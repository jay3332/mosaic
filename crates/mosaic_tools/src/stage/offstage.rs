//! The world outside of a program on a stage, which nothing comes from and nothing gets into.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use mosaic_base::FileId;
use mosaic_interp::foreign::Name;
use mosaic_interp::platform::{
    Answer, Files, Memory, OperationId, Platform, Request, StorageProblem, decode_picture,
    has_same_picture,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Code, Trap, Value};
use mosaic_paint::Pixmap;
use mosaic_scene::{ImageRef, Picture, Str};

use super::{Surroundings, Time};

/// Clocks and chance are the same every time. What the program stores and writes is only there as long as the stage. Requests to
/// the network, to files that aren't there and to foreign code never get an answer, so what waits for one shows how it
/// waits. Only pictures of the program itself, its assets, are read.
#[derive(Debug)]
pub struct Offstage {
    /// Files, stored values and the clipboard, all empty at first. Put something in here to have it.
    pub memory: Memory,
    /// What the clocks show at the start.
    pub time: Time,
    /// What was asked for and has no answer: `GET https://example.com/people`.
    pub unanswered: Vec<String>,
    /// The same for the requests that somebody still waits for.
    open: HashMap<OperationId, String>,
    /// Where the pictures are that come with the program, by the names that it has for them.
    pub assets: Rc<HashMap<String, PathBuf>>,
    /// For a test, the folders of the modules, where the pictures are that it compares with.
    folders: Option<Rc<HashMap<FileId, PathBuf>>>,
    /// The assets that a test has asked for, with what the scenes call them.
    wanted: Vec<(ImageRef, String)>,
}

impl Offstage {
    /// The outside for these surroundings.
    pub fn new(around: &Surroundings) -> Self {
        let mut memory = Memory::default();
        memory.language.clone_from(&around.language);
        Self {
            memory,
            time: around.time,
            unanswered: Vec::new(),
            open: HashMap::new(),
            assets: Rc::default(),
            folders: None,
            wanted: Vec::new(),
        }
    }

    /// What a request is for that the program waits for.
    pub fn request(&self, id: OperationId) -> Option<&str> {
        self.open.get(&id).map(String::as_str)
    }

    /// Nobody will answer this request.
    fn leave_open(&mut self, id: OperationId, what: String) {
        self.open.insert(id, what.clone());
        self.leave(what);
    }

    /// The outside for a test, which is as `mosaic test` has it: what it asks for and can't have makes it fail, and it goes by clocks of its
    /// own. Only that nothing is written, because somebody just looks: a picture that isn't there yet is right.
    pub fn for_test(folders: Rc<HashMap<FileId, PathBuf>>) -> Self {
        Self {
            memory: Memory::default(),
            time: Time {
                at: 0.0,
                offset: 0.0,
            },
            unanswered: Vec::new(),
            open: HashMap::new(),
            assets: Rc::default(),
            folders: Some(folders),
            wanted: Vec::new(),
        }
    }

    /// The assets that a test has asked for. It runs without them, on every computer, but who looks at its end wants to see them.
    pub(super) fn take_wanted(&mut self) -> Vec<(ImageRef, Option<Picture>)> {
        let wanted = std::mem::take(&mut self.wanted).into_iter();
        let read = wanted.map(|(image, name)| (image, self.asset(&name)));
        read.collect()
    }

    fn asset(&mut self, name: &str) -> Option<Picture> {
        let file = self.assets.get(name).map(std::fs::read);
        let picture = file
            .and_then(Result::ok)
            .and_then(|file| decode_picture(&file));
        if picture.is_none() {
            self.leave(format!("the picture {name:?}"));
        }
        picture
    }

    fn leave(&mut self, what: String) {
        if !self.unanswered.contains(&what) {
            self.unanswered.push(what);
        }
    }
}

impl Platform for Offstage {
    fn epoch(&self) -> f64 {
        self.time.at
    }

    fn utc_offset(&self, _: f64) -> f64 {
        self.time.offset
    }

    fn random(&mut self) -> f64 {
        self.memory.random()
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if self.folders.is_some() {
            return self.memory.start(id, request);
        }
        let files = &self.memory.files;
        let what = match &request {
            Request::Http { method, url, .. } => format!("{method} {url}"),
            Request::ReadFile(path) if files.read(path).is_err() => {
                self.leave_open(id, format!("the file {path:?}"));
                return Ok(());
            }
            Request::ListFolder(path)
                if *files == Files::default() || files.list(path).is_err() =>
            {
                self.leave_open(id, format!("the files in {path:?}"));
                return Ok(());
            }
            Request::Foreign { function, .. } => {
                format!("`{}` of {}", function.name, function.source)
            }
            _ => return self.memory.start(id, request),
        };
        match self.memory.start(id, request) {
            Err(stop) if stop.code() == Code::TestOutside => {
                self.leave_open(id, what);
                Ok(())
            }
            result => result,
        }
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.memory.finished()
    }

    fn cancel(&mut self, id: OperationId) {
        self.open.remove(&id);
        self.memory.cancel(id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.memory.stored(key)
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.memory.store(key, value);
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.memory.storage_problem()
    }

    fn copy_text(&mut self, text: &str) -> bool {
        self.memory.copy_text(text)
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.memory.set_title(window, title);
    }

    fn close_window(&mut self, window: u32) {
        self.memory.close_window(window);
    }

    fn open_url(&mut self, url: &str) {
        self.memory.open_url(url);
    }

    fn name(&self) -> &str {
        self.memory.name()
    }

    fn language(&self) -> &str {
        self.memory.language()
    }

    fn print(&mut self, line: &str) {
        self.memory.print(line);
    }

    fn matches_picture(
        &mut self,
        file: FileId,
        name: &str,
        picture: &Pixmap,
    ) -> Result<bool, Trap> {
        let folder = self.folders.as_ref().and_then(|all| all.get(&file));
        let Some(folder) = folder else {
            return self.memory.matches_picture(file, name, picture);
        };
        has_same_picture(folder, name, picture).map_err(|error| {
            let message = format!("the picture {name:?} can't be compared: {error}");
            Trap::new(Code::TestOutside, message)
        })
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        match source {
            Image::Url(url) if !self.assets.contains_key(url.as_str()) => {
                self.leave(format!("the picture {:?}", url.as_str()));
                None
            }
            // A text in Markdown has the names of its pictures in it.
            Image::Url(name) | Image::Asset(name) if self.folders.is_some() => {
                self.wanted.push((image, name.as_str().to_owned()));
                None
            }
            Image::Url(name) | Image::Asset(name) => self.asset(name.as_str()),
            _ => self.memory.picture(image, source),
        }
    }

    fn foreign(&mut self, function: &Name, arguments: &[Value]) -> Result<Value, Trap> {
        self.memory.foreign(function, arguments)
    }
}
