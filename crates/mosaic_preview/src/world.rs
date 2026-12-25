//! What programs need from this computer.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_interp::platform::{
    Answer, FileFailure, OperationId, Platform, Request, decode_picture, picture_from,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Str, Trap};
use mosaic_scene::{ImageRef, Picture};

use crate::source::{Bell, ring};
use crate::{http, tell};

/// Something that only the window can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Title(String),
    Close,
    Open(String),
    Copy(String),
    /// Read the clipboard.
    Paste(OperationId),
    Choose {
        id: OperationId,
        /// Endings, or none for all files.
        types: Vec<String>,
        many: bool,
    },
    SaveAs {
        id: OperationId,
        name: String,
        data: Vec<u8>,
    },
}

/// What another thread has found out. It becomes an answer here, because values of programs stay on one thread.
type Arrival = Box<dyn FnOnce(&mut World) + Send>;

/// This computer, for one program.
pub struct World {
    /// What `platform` is.
    name: &'static str,
    language: String,
    epoch: f64,
    secret: RandomState,
    count: Cell<u64>,
    /// The folder with what the program keeps. Without one it changes nothing on this computer.
    data: Option<PathBuf>,
    storage: BTreeMap<String, String>,
    pub assets: HashMap<String, PathBuf>,
    /// Where paths of pictures start.
    pub folder: PathBuf,
    /// Since the window looked for them last.
    pub wishes: Vec<Wish>,
    /// Pictures that have come since then.
    pub pictures: Vec<(ImageRef, Picture)>,
    answers: VecDeque<(OperationId, Answer)>,
    arrivals: (Sender<Arrival>, Receiver<Arrival>),
    /// How many threads work for the program.
    pub at_work: usize,
    bell: Bell,
    /// Keeps what is printed in place of telling it.
    heard: Option<Vec<String>>,
}

impl World {
    pub fn new(name: &'static str, language: String, data: Option<PathBuf>, bell: Bell) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let mut world = Self {
            name,
            language,
            epoch: now.map_or(0.0, |time| (time.as_secs_f64() * 1000.0).floor()),
            secret: RandomState::new(),
            count: Cell::new(0),
            data,
            storage: BTreeMap::new(),
            assets: HashMap::new(),
            folder: PathBuf::new(),
            wishes: Vec::new(),
            pictures: Vec::new(),
            answers: VecDeque::new(),
            arrivals: channel(),
            at_work: 0,
            bell,
            heard: None,
        };
        world.read_storage();
        world
    }

    /// The same for what lies over the program: it changes nothing here, and what it prints is for [`Self::heard`].
    pub fn alone(self) -> Self {
        Self {
            data: None,
            storage: BTreeMap::new(),
            heard: Some(Vec::new()),
            ..self
        }
    }

    /// What was printed since the last call.
    pub fn heard(&mut self) -> Vec<String> {
        self.heard.as_mut().map(std::mem::take).unwrap_or_default()
    }

    fn storage_file(&self) -> Option<PathBuf> {
        Some(self.data.as_ref()?.join("storage.json"))
    }

    fn read_storage(&mut self) {
        let text = self
            .storage_file()
            .and_then(|file| fs::read_to_string(file).ok());
        if let Some(Ok(Json::Obj(entries))) = text.map(|text| Json::parse(&text)) {
            let texts = entries.into_iter().filter_map(|(key, value)| match value {
                Json::Str(text) => Some((key, text)),
                _ => None,
            });
            self.storage = texts.collect();
        }
    }

    fn write_storage(&self) {
        let Some(file) = self.storage_file() else {
            return;
        };
        let entries = self.storage.iter();
        let entries = entries.map(|(key, text)| (key.clone(), Json::Str(text.clone())));
        let text = Json::Obj(entries.collect()).to_string();
        if let Err(why) = write(&file, text.as_bytes()) {
            tell::note(&format!("{}: {why}", file.display()));
        }
    }

    /// Where a file of the program is. A path without a start is one in the folder of the program.
    fn place(&self, path: &str) -> Result<PathBuf, FileFailure> {
        let path = Path::new(path);
        if path.is_absolute() {
            return Ok(path.to_owned());
        }
        let folder = self.data.as_ref().ok_or(FileFailure::NotFound)?;
        Ok(folder.join("files").join(path))
    }

    /// The same for a file that is going to change.
    fn place_to_change(&self, path: &str) -> Result<PathBuf, FileFailure> {
        match self.data {
            Some(_) => self.place(path),
            None => Err(FileFailure::Denied),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<Str>, FileFailure> {
        // The folder of the program is there from the start.
        let is_own = Path::new(path)
            .components()
            .all(|part| part == std::path::Component::CurDir);
        let entries = match self
            .place(path)
            .and_then(|p| fs::read_dir(p).map_err(failure))
        {
            Err(FileFailure::NotFound) if is_own => return Ok(Vec::new()),
            other => other?,
        };
        let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
        let mut names = names.collect::<io::Result<Vec<_>>>().map_err(failure)?;
        names.sort();
        Ok(names.iter().map(|name| Str::new(name)).collect())
    }

    /// Does something on another thread.
    fn work(&mut self, work: impl FnOnce() -> Arrival + Send + 'static) {
        self.at_work += 1;
        let (sender, bell) = (self.arrivals.0.clone(), self.bell.clone());
        thread::spawn(move || {
            let _ = sender.send(work());
            ring(&bell);
        });
    }

    /// An answer that is there at once.
    fn answer(&mut self, id: OperationId, answer: Answer) {
        self.answers.push_back((id, answer));
    }

    /// Files that the person chose or dropped: names, media types and contents.
    pub fn read_all(paths: &[PathBuf]) -> Vec<(Str, Str, Vec<u8>)> {
        let read = |path: &PathBuf| match fs::read(path) {
            Ok(data) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                Some((Str::new(&name), Str::new(""), data))
            }
            Err(why) => {
                tell::note(&format!("{}: {why}", path.display()));
                None
            }
        };
        paths.iter().filter_map(read).collect()
    }
}

impl Platform for World {
    fn epoch(&self) -> f64 {
        self.epoch
    }

    fn utc_offset(&self, at: f64) -> f64 {
        utc_offset(at)
    }

    fn random(&mut self) -> f64 {
        // As in mosaic_rt: nobody can find out the secret from hashes.
        self.count.set(self.count.get() + 1);
        (self.secret.hash_one(self.count.get()) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        let text = |text: &Str| text.as_str().to_owned();
        let answer = match request {
            Request::Http {
                method,
                url,
                headers,
                body,
                timeout,
            } => {
                let call = http::Call {
                    method,
                    url: text(&url),
                    headers: headers.iter().map(|(n, v)| (text(n), text(v))).collect(),
                    body: text(&body),
                    timeout,
                };
                self.work(move || {
                    let reply = http::send(&call);
                    if let Err(why) = &reply {
                        tell::note(&format!("{} {}: {why:?}", call.method, call.url));
                    }
                    Box::new(move |world| {
                        let answer = reply.map(http::Reply::into_response);
                        world.answer(id, Answer::Http(answer));
                    })
                });
                return Ok(());
            }
            Request::ReadFile(path) => {
                Answer::Bytes(self.place(&path).and_then(|p| fs::read(p).map_err(failure)))
            }
            Request::WriteFile(path, data) => {
                let place = self.place_to_change(&path);
                Answer::Done(place.and_then(|p| write(&p, &data).map_err(failure)))
            }
            Request::RemoveFile(path) => {
                let place = self.place_to_change(&path);
                Answer::Done(place.and_then(|p| fs::remove_file(p).map_err(failure)))
            }
            Request::ListFolder(path) => Answer::Names(self.list(&path)),
            Request::ChooseFiles { types, many } => {
                let types = types.iter().map(text).collect();
                self.wishes.push(Wish::Choose { id, types, many });
                return Ok(());
            }
            Request::SaveAs(name, data) => {
                let name = text(&name);
                self.wishes.push(Wish::SaveAs { id, name, data });
                return Ok(());
            }
            Request::ReadClipboard => {
                self.wishes.push(Wish::Paste(id));
                return Ok(());
            }
            Request::Notify { title, text } => {
                tell::note(&format!(
                    "`mosaic run` can't show messages of the system yet: {title}: {text}"
                ));
                Answer::Agreed(false)
            }
            Request::Share { text, url, .. } => {
                tell::note(&format!(
                    "`mosaic run` can't share with other programs yet: {text} {url}"
                ));
                Answer::Agreed(false)
            }
            Request::Foreign { function, .. } => {
                return Err(function.missing(mosaic_interp::Code::Unsupported));
            }
        };
        self.answer(id, answer);
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        while let Ok(arrival) = self.arrivals.1.try_recv() {
            self.at_work -= 1;
            arrival(self);
        }
        self.answers.pop_front()
    }

    fn cancel(&mut self, id: OperationId) {
        self.answers.retain(|(other, _)| *other != id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.storage.get(key).map(|text| Str::new(text))
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        match value {
            Some(value) => self
                .storage
                .insert(key.to_owned(), value.as_str().to_owned()),
            None => self.storage.remove(key),
        };
        self.write_storage();
    }

    fn copy_text(&mut self, text: &str) {
        self.wishes.push(Wish::Copy(text.to_owned()));
    }

    fn set_title(&mut self, window: u32, title: &str) {
        if window == 0 {
            self.wishes.push(Wish::Title(title.to_owned()));
        }
    }

    fn close_window(&mut self, window: u32) {
        if window == 0 {
            self.wishes.push(Wish::Close);
        }
    }

    fn open_url(&mut self, url: &str) {
        self.wishes.push(Wish::Open(url.to_owned()));
    }

    fn name(&self) -> &str {
        self.name
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        match &mut self.heard {
            Some(heard) => heard.push(line.to_owned()),
            None => tell::printed(line),
        }
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        let place = match source {
            Image::Bytes(bytes) => return decode_picture(&bytes.to_bytes()),
            Image::Pixels(width, colors) => return picture_from(*width, &colors.to_bytes()),
            Image::Asset(name) => self.assets.get(name.as_str())?.clone(),
            Image::Url(url) if http::is_web(url) => {
                let url = url.as_str().to_owned();
                self.work(move || {
                    let bytes = http::fetch(&url);
                    Box::new(
                        move |world| match bytes.map(|bytes| decode_picture(&bytes)) {
                            Ok(Some(picture)) => world.pictures.push((image, picture)),
                            Ok(None) => tell::note(&format!("{url}: this isn't a picture")),
                            Err(why) => tell::note(&format!("{url}: {why:?}")),
                        },
                    )
                });
                return None;
            }
            Image::Url(path) => self.folder.join(path.as_str()),
        };
        let bytes = fs::read(&place).inspect_err(|why| {
            tell::note(&format!("{}: {why}", place.display()));
        });
        decode_picture(&bytes.ok()?)
    }
}

fn failure(error: io::Error) -> FileFailure {
    match error.kind() {
        io::ErrorKind::NotFound => FileFailure::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => FileFailure::Denied,
        _ => FileFailure::Other(error.to_string()),
    }
}

/// Writes a file and the folders around it in one step: whoever reads it finds the old content or the new one.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    // A link stays one.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    let new = path.with_file_name(name);
    let done = fs::write(&new, data).and_then(|()| {
        if let Ok(old) = fs::metadata(path) {
            fs::set_permissions(&new, old.permissions())?;
        }
        fs::rename(&new, path)
    });
    done.inspect_err(|_| drop(fs::remove_file(&new)))
}

/// Where the program of a package keeps its things while it is written. It never touches what the finished program has.
pub fn data_folder(path: &Path) -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(var("APPDATA")?)
    } else if cfg!(target_vendor = "apple") {
        PathBuf::from(var("HOME")?).join("Library/Application Support")
    } else {
        let home = || Some(PathBuf::from(var("HOME")?).join(".local/share"));
        var("XDG_DATA_HOME").map(PathBuf::from).or_else(home)?
    };
    // Something of the library belongs to no package.
    let path = Some(path).filter(|path| !path.as_os_str().is_empty());
    let path = fs::canonicalize(path?).ok()?;
    let name: String = path
        .to_string_lossy()
        .chars()
        .map(|c| {
            let stays = c.is_alphanumeric() || "-_.".contains(c);
            if stays { c } else { '_' }
        })
        .collect();
    Some(base.join("mosaic-run").join(name.trim_matches('_')))
}

#[cfg(unix)]
fn utc_offset(at: f64) -> f64 {
    let seconds = (at / 1000.0).floor() as libc::time_t;
    // SAFETY: `localtime_r` only writes to `parts`.
    unsafe {
        let mut parts: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&raw const seconds, &raw mut parts).is_null() {
            return 0.0;
        }
        parts.tm_gmtoff as f64 * 1000.0
    }
}

/// Windows needs more than one call for this. Clocks of a preview show UTC there.
#[cfg(not(unix))]
fn utc_offset(_: f64) -> f64 {
    0.0
}
