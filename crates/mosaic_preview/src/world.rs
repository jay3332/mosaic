//! What programs need from this computer.

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_base::json::Json;
use mosaic_interp::platform::{
    Answer, FileFailure, OperationId, Platform, Request, Sharing, StorageProblem, decode_picture,
    picture_from, picture_of_values,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Str, Trap};
use mosaic_scene::{ImageRef, Picture};

use crate::source::Bell;
use crate::{http, say};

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

/// How a file is, or that there is none.
type State = Option<(SystemTime, u64)>;

fn state(path: &Path) -> State {
    let about = fs::metadata(path).ok()?;
    Some((about.modified().ok()?, about.len()))
}

/// How files were when the program read or wrote them last. It stays locked while the program writes one, so that this is no change by others.
type Known = Mutex<HashMap<PathBuf, State>>;

/// This computer, for one program.
pub struct World {
    language: String,
    epoch: f64,
    secret: RandomState,
    count: Cell<u64>,
    /// The folder with what the program keeps. Without one it changes nothing on this computer.
    data: Option<PathBuf>,
    storage: BTreeMap<String, String>,
    storage_problem: Option<StorageProblem>,
    pub assets: HashMap<String, PathBuf>,
    /// Where paths of pictures start.
    pub folder: PathBuf,
    /// Since the window looked for them last.
    pub wishes: Vec<Wish>,
    /// Pictures that have come since then.
    pub pictures: Vec<(ImageRef, Picture)>,
    answers: VecDeque<(OperationId, Answer)>,
    arrivals: (Sender<Arrival>, Receiver<Arrival>),
    known: Arc<Known>,
    /// Those who wait until a file changes. Their threads end when they aren't here any more.
    watching: Vec<(OperationId, PathBuf, Arc<()>)>,
    /// How many threads work for the program.
    pub at_work: usize,
    bell: Bell,
}

impl World {
    pub fn new(language: String, data: Option<PathBuf>, bell: Bell) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let mut world = Self {
            language,
            epoch: now.map_or(0.0, |time| (time.as_secs_f64() * 1000.0).floor()),
            secret: RandomState::new(),
            count: Cell::new(0),
            data,
            storage: BTreeMap::new(),
            storage_problem: None,
            assets: HashMap::new(),
            folder: PathBuf::new(),
            wishes: Vec::new(),
            pictures: Vec::new(),
            answers: VecDeque::new(),
            arrivals: channel(),
            known: Arc::default(),
            watching: Vec::new(),
            at_work: 0,
            bell,
        };
        world.read_storage();
        world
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

    fn write_storage(&mut self) {
        let Some(file) = self.storage_file() else {
            return;
        };
        let entries = self.storage.iter();
        let entries = entries.map(|(key, text)| (key.clone(), Json::Str(text.clone())));
        let text = Json::Obj(entries.collect()).to_string();
        let written = write(&file, text.as_bytes());
        if let Err(why) = &written {
            say(&format!("{}: {why}\n", file.display()));
        }
        self.storage_problem = written.err().map(|why| StorageProblem::of(&why));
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
            let arrival = work();
            let _ = sender.send(Box::new(|world| {
                world.at_work -= 1;
                arrival(world);
            }));
            if let Some(waker) = bell.get() {
                waker.wake();
            }
        });
    }

    /// Changes a file, which the program knows then.
    fn change(
        &self,
        path: &str,
        change: impl FnOnce(&Path) -> io::Result<()>,
    ) -> Result<(), FileFailure> {
        let place = self.place_to_change(path)?;
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        change(&place).map_err(failure)?;
        known.insert(place.clone(), state(&place));
        Ok(())
    }

    /// Waits until somebody else has changed a file since the program looked at it last.
    fn watch(&mut self, id: OperationId, path: &str) {
        // Without a folder there is no file, and never one.
        let Ok(place) = self.place(path) else {
            return;
        };
        let is_wanted = Arc::new(());
        let wanted: Weak<()> = Arc::downgrade(&is_wanted);
        self.watching.push((id, place.clone(), is_wanted));
        let (known, sender, bell) = (
            self.known.clone(),
            self.arrivals.0.clone(),
            self.bell.clone(),
        );
        thread::spawn(move || {
            while wanted.strong_count() > 0 {
                let is_new = {
                    let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
                    let now = state(&place);
                    let before = known.insert(place.clone(), now);
                    before.is_some_and(|before| before != now)
                };
                if is_new {
                    let _ = sender.send(Box::new(move |world| world.changed(&place)));
                    if let Some(waker) = bell.get() {
                        waker.wake();
                    }
                    return;
                }
                thread::sleep(Duration::from_millis(250));
            }
        });
    }

    /// Tells everybody who waits that somebody else has changed a file.
    fn changed(&mut self, place: &Path) {
        let all = std::mem::take(&mut self.watching).into_iter();
        let (told, others): (Vec<_>, Vec<_>) = all.partition(|(_, path, _)| path == place);
        self.watching = others;
        for (id, ..) in told {
            self.answer(id, Answer::Changed);
        }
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
                say(&format!("{}: {why}\n", path.display()));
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
                redirects,
            } => {
                let call = http::Call {
                    method,
                    url: text(&url),
                    headers: headers.iter().map(|(n, v)| (text(n), text(v))).collect(),
                    body: text(&body),
                    timeout,
                    redirects,
                };
                self.work(move || {
                    let reply = http::send(&call);
                    if let Err(why) = &reply {
                        say(&format!("{} {}: {why:?}\n", call.method, call.url));
                    }
                    Box::new(move |world| {
                        let answer = reply.map(http::Reply::into_response);
                        world.answer(id, Answer::Http(answer));
                    })
                });
                return Ok(());
            }
            Request::ReadFile(path) => {
                let place = self.place(&path);
                Answer::Bytes(place.and_then(|place| {
                    let before = state(&place);
                    let bytes = fs::read(&place).map_err(failure);
                    let known = self.known.lock();
                    let known = known
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(place.clone(), before);
                    // Somebody may wait for what the program sees here first.
                    if known.is_some_and(|known| known != before) {
                        self.changed(&place);
                    }
                    bytes
                }))
            }
            Request::WriteFile {
                path,
                data,
                overwrite,
            } => {
                let write = if overwrite { write } else { write_new };
                Answer::Done(self.change(&path, |place| write(place, &data)))
            }
            Request::RemoveFile(path) => {
                Answer::Done(self.change(&path, |place| fs::remove_file(place)))
            }
            Request::FileChanged(path) => {
                self.watch(id, &path);
                return Ok(());
            }
            // Only this program has its texts.
            Request::StoredChanged(_) => return Ok(()),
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
            Request::AskToNotify => {
                say("A preview shows no notifications.\n");
                Answer::Agreed(false)
            }
            Request::Notify { title, text } => {
                say(&format!(
                    "A preview shows no notifications: {title}: {text}\n"
                ));
                Answer::Agreed(false)
            }
            Request::Share { text, url, .. } => {
                say(&format!("A preview shares nothing: {text} {url}\n"));
                Answer::Shared(Sharing::Cancelled)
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
            arrival(self);
        }
        self.answers.pop_front()
    }

    fn cancel(&mut self, id: OperationId) {
        self.answers.retain(|(other, _)| *other != id);
        self.watching.retain(|(other, ..)| *other != id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.storage.get(key).map(|text| Str::new(text))
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        let put = |all: &mut BTreeMap<String, String>, value: Option<String>| match value {
            Some(value) => all.insert(key.to_owned(), value),
            None => all.remove(key),
        };
        let text = value.map(|value| value.as_str().to_owned());
        let before = put(&mut self.storage, text);
        self.write_storage();
        if self.storage_problem == Some(StorageProblem::Full) {
            put(&mut self.storage, before);
        }
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.storage_problem
    }

    fn copy_text(&mut self, text: &str) -> bool {
        self.wishes.push(Wish::Copy(text.to_owned()));
        true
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
        std::env::consts::OS
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        use io::Write;
        // Nobody may be there to read it.
        let _ = writeln!(io::stdout(), "{line}");
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        let place = match source {
            Image::Bytes(bytes) => return decode_picture(&bytes.to_bytes()),
            Image::Pixels(width, colors) => return picture_from(*width, &colors.to_bytes()),
            Image::Values(width, values) => return picture_of_values(*width, values),
            Image::Asset(name) => self.assets.get(name.as_str())?.clone(),
            Image::Url(url) if http::is_web(url) => {
                let url = url.as_str().to_owned();
                self.work(move || {
                    let bytes = http::fetch(&url);
                    Box::new(
                        move |world| match bytes.map(|bytes| decode_picture(&bytes)) {
                            Ok(Some(picture)) => world.pictures.push((image, picture)),
                            Ok(None) => say(&format!("{url}: this isn't a picture\n")),
                            Err(why) => say(&format!("{url}: {why:?}\n")),
                        },
                    )
                });
                return None;
            }
            Image::Url(path) => self.folder.join(path.as_str()),
        };
        let bytes = fs::read(&place).inspect_err(|why| {
            say(&format!("{}: {why}\n", place.display()));
        });
        decode_picture(&bytes.ok()?)
    }
}

fn failure(error: io::Error) -> FileFailure {
    match error.kind() {
        io::ErrorKind::NotFound => FileFailure::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => FileFailure::Denied,
        io::ErrorKind::AlreadyExists => FileFailure::AlreadyExists,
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

/// The same, but only where nothing is yet, not even from another program that was a moment faster.
fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = fs::File::create_new(path)?;
    let done = file.write_all(data);
    done.inspect_err(|_| drop(fs::remove_file(path)))
}

/// Where the program at a path keeps its things. Previews never touch what the finished program has.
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
    let path = fs::canonicalize(path).ok()?;
    let name: String = path
        .to_string_lossy()
        .chars()
        .map(|c| {
            let stays = c.is_alphanumeric() || "-_.".contains(c);
            if stays { c } else { '_' }
        })
        .collect();
    Some(base.join("mosaic-preview").join(name.trim_matches('_')))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn others_change_a_file() {
        let folder = std::env::temp_dir().join(format!("mosaic-world-{}", std::process::id()));
        let mut world = World::new("en".to_owned(), Some(folder.clone()), Bell::default());
        let path = Str::new("a.txt");
        let file = folder.join("files/a.txt");
        let write = |world: &mut World, text: &str, overwrite| {
            let request = Request::WriteFile {
                path: path.clone(),
                data: text.into(),
                overwrite,
            };
            world.start(OperationId(1), request).unwrap();
            world.finished().map(|(_, answer)| answer)
        };
        let answers = |world: &mut World, tries: u32| {
            (0..tries).find_map(|_| {
                thread::sleep(Duration::from_millis(20));
                world.finished()
            })
        };
        assert_eq!(write(&mut world, "mine", false), Some(Answer::Done(Ok(()))));
        let there = Answer::Done(Err(FileFailure::AlreadyExists));
        assert_eq!(write(&mut world, "no", false), Some(there));
        let wait = || Request::FileChanged(path.clone());
        world.start(OperationId(2), wait()).unwrap();
        write(&mut world, "mine again", true);
        assert_eq!(answers(&mut world, 30), None);
        fs::write(&file, "by others").unwrap();
        let changed = |id| Some((OperationId(id), Answer::Changed));
        assert_eq!(answers(&mut world, 1000), changed(2));
        fs::remove_file(&file).unwrap();
        world.start(OperationId(3), wait()).unwrap();
        assert_eq!(answers(&mut world, 1000), changed(3));
        world.start(OperationId(4), wait()).unwrap();
        world.cancel(OperationId(4));
        fs::write(&file, "nobody waits").unwrap();
        assert_eq!(answers(&mut world, 30), None);
        // Two parts of the program wait, and one reads the file before anybody has looked.
        write(&mut world, "mine", true);
        world.start(OperationId(5), wait()).unwrap();
        world.start(OperationId(6), wait()).unwrap();
        fs::write(&file, "for both").unwrap();
        let both = [answers(&mut world, 1000), answers(&mut world, 1000)];
        assert_eq!(both, [changed(5), changed(6)]);
        world.start(OperationId(7), wait()).unwrap();
        fs::write(&file, "read at once").unwrap();
        let read = Request::ReadFile(path.clone());
        world.start(OperationId(8), read).unwrap();
        let both = [answers(&mut world, 1000), answers(&mut world, 1000)];
        assert!(both.contains(&changed(7)), "{both:?}");
        fs::remove_dir_all(folder).unwrap();
    }
}
