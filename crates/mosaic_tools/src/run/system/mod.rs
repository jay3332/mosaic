//! This computer, for a program that runs in the interpreter.
//!
//! What takes time happens on threads, which never touch the program: their results wait in [`Platform::finished`], and whoever shows the
//! program is woken. What only the front end can do, such as using the clipboard, waits on the [`Desk`] between the two.

/// The files of programs in the interpreter are those of finished programs.
#[path = "../../../../mosaic_rt/src/services/disk.rs"]
mod disk;
mod files;
mod http;
pub mod messages;
mod pad;
mod parts;
mod socket;
mod storage;
mod tape;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mosaic_abi::Tap;
use mosaic_gamepad::Pads;
use mosaic_interp::platform::{
    Answer, Chosen, Converted, Heard, HttpFailure, HttpResponse, OperationId, PadAxes,
    PictureFailure, Platform, Request, Scheduled, Seen, Sense, Shot, Sight, Silence,
    StorageProblem, TapeCall, decode_picture, picture_from, picture_of_values,
};
use mosaic_interp::value::Image;
use mosaic_interp::{Str, Trap};
use mosaic_ir::Program;
use mosaic_media::Output;
use mosaic_scene::{ImageRef, Picture};
use mosaic_secrets::{Owner, Told, Vault};
use mosaic_socket::{Door, News};
use mosaic_speech::{Spoken, Voice};

pub use self::files::{chosen, chosen_place, save};

use self::files::{Done, Watch, Work};
use self::http::{Call, Reply, UnderWay};
use self::messages::{Message, Questions, Tells, Which};
use self::parts::Flow;
use self::socket::{Sockets, told};
use self::storage::Storage;
use self::tape::Tapes;

/// Something that the front end does for the program.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Another title for a window.
    Title(u32, String),
    /// A window of the app opens, or comes to the front if it is open.
    Window(u32),
    /// A window closes.
    Close(u32),
    /// An address in the browser.
    Open(String),
    /// A short tap that a finger feels.
    Tap(Tap),
    /// Text for the clipboard.
    Copy(String),
    /// The text on the clipboard. The answer is [`Answer::Text`].
    Paste(OperationId),
    /// Something that the front end shows, or answers with "no".
    Ask(OperationId, Request),
    /// Nobody waits any more for this [`Request::KeepAwake`], [`Request::Location`] or [`Request::MenuChoice`], so the screen needn't stay on,
    /// nothing has to be measured, and the menus go.
    Sleep(OperationId),
    /// A message of the system that somebody can click. Only for front ends that show them: [`Around::shows_messages`].
    Message(Message),
    /// Takes back such messages. Nobody waits for an answer to them any more.
    TakeBack(Which),
}

/// What a thread has found out.
#[derive(Debug)]
enum Found {
    Http(Result<Reply, HttpFailure>),
    HttpPart(Result<Vec<u8>, HttpFailure>),
    Arrived(Option<String>),
    File(Done),
    Agreed(bool),
    Socket(News),
    Tape(mosaic_media::News),
    Captured(mosaic_media::Captured),
    Heard(Heard),
    /// What has happened to the camera.
    Seen(Sight),
    /// A photo.
    Shot(Shot),
    /// Where a player is, in milliseconds.
    Place(f64),
    /// A player has a new picture.
    Frame(i32),
    Pad(mosaic_gamepad::News),
    Secret(Told),
    Converted(Result<Converted, PictureFailure>),
    Scheduled(Scheduled),
    Spoken(Spoken),
    Chosen(Chosen),
    /// The time of a message that leads somewhere has come.
    Due(Message),
    /// Somebody else has changed a file.
    Changed,
    /// The file of a picture, or why there is none, and the run that asked for it.
    Picture(u32, ImageRef, Result<Vec<u8>, String>),
}

/// The operation is nothing for pictures, which nobody waits for.
type Arrival = (Option<OperationId>, Found);

/// Something to do with a file, one after the other.
type Job = Box<dyn FnOnce() + Send>;

/// How a program gets to know that something has finished, on any thread.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Between the program and whoever shows it: what each has for the other.
#[derive(Clone, Default)]
pub struct Desk(Rc<RefCell<OnDesk>>);

#[derive(Default)]
struct OnDesk {
    assets: HashMap<String, PathBuf>,
    /// Pictures have other numbers after the program has changed.
    run: u32,
    pictures: Vec<(ImageRef, Option<Picture>)>,
    wishes: Vec<Wish>,
    printed: Vec<String>,
}

impl std::fmt::Debug for Desk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Desk").finish_non_exhaustive()
    }
}

impl Desk {
    /// For a program whose pictures are in these places.
    pub fn new(assets: HashMap<String, PathBuf>) -> Self {
        let desk = Self::default();
        desk.0.borrow_mut().assets = assets;
        desk
    }

    /// Another program goes on in place of the one before. It has its own pictures.
    pub fn go_on(&self, assets: HashMap<String, PathBuf>) {
        let mut desk = self.0.borrow_mut();
        desk.assets = assets;
        desk.run += 1;
        desk.pictures.clear();
    }

    /// What the front end has to do for the program, since the last call.
    pub fn wishes(&self) -> Vec<Wish> {
        std::mem::take(&mut self.0.borrow_mut().wishes)
    }

    /// What the program has printed since the last call, line by line.
    pub fn printed(&self) -> Vec<String> {
        std::mem::take(&mut self.0.borrow_mut().printed)
    }

    /// Pictures that have arrived since the last call, for [`Runtime::set_picture`](mosaic_interp::Runtime::set_picture). Those that can't be
    /// shown are nothing.
    pub fn pictures(&self) -> Vec<(ImageRef, Option<Picture>)> {
        std::mem::take(&mut self.0.borrow_mut().pictures)
    }

    fn wish(&self, wish: Wish) {
        self.0.borrow_mut().wishes.push(wish);
    }

    fn say(&self, line: String) {
        self.0.borrow_mut().printed.push(line);
    }

    fn take(&self, run: u32, image: ImageRef, file: Result<Vec<u8>, String>) {
        if self.0.borrow().run != run {
            return;
        }
        let picture = file.and_then(|bytes| {
            decode_picture(&bytes).ok_or_else(|| "a picture has a form that isn't known".to_owned())
        });
        if let Err(why) = &picture {
            self.say(format!("mosaic: {why}"));
        }
        self.0.borrow_mut().pictures.push((image, picture.ok()));
    }
}

/// This computer.
pub struct System {
    name: &'static str,
    language: String,
    /// What requests say about who sends them.
    agent: String,
    epoch: f64,
    utc_offset: fn(f64) -> f64,
    random: (RandomState, u64),
    folder: PathBuf,
    /// Where the paths of files begin.
    files_in: PathBuf,
    storage: Option<Storage>,
    desk: Desk,
    wake: Wake,
    to_here: Sender<Arrival>,
    arrivals: Receiver<Arrival>,
    files: Option<Sender<Job>>,
    watch: Watch<OperationId>,
    requests: HashMap<OperationId, UnderWay>,
    /// Pictures that are on their way, with the run that asked for them.
    pictures: HashMap<(u32, ImageRef), UnderWay>,
    /// Answers that come in parts, by the numbers that the program has for them.
    answers: HashMap<i32, Arc<Flow>>,
    /// None until the program has one.
    sockets: Option<Sockets>,
    /// Ports that a browser can come to.
    doors: Vec<Door>,
    /// Which pictures of players and of the camera are shown: the run of the program, and the number they have there.
    live: HashMap<i32, (u32, ImageRef)>,
    /// None until something sounds or is seen.
    tapes: Option<Tapes>,
    /// In place of them if nobody shall hear anything.
    silence: Option<Silence>,
    /// Texts that are read aloud.
    voices: HashMap<OperationId, Voice>,
    /// None until the program asks for gamepads.
    pads: Option<Pads>,
    /// None until the program asks for a secret.
    vault: Option<Vault>,
    /// Messages for later, each with whether it still is to be shown.
    plans: HashMap<String, Arc<AtomicBool>>,
    questions: Questions,
    shows_messages: bool,
    /// Whether the desk was asked for something that it does until nobody waits for it any more.
    is_lasting: bool,
}

impl std::fmt::Debug for System {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("System")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// What a [`System`] has to know.
#[derive(Clone)]
pub struct Around {
    /// What `system.platform()` gives: `terminal`, `linux`, …
    pub name: &'static str,
    /// The language of the person, such as `pt-BR`.
    pub language: String,
    /// How far the clocks here are from UTC at a time, both in ms.
    pub utc_offset: fn(f64) -> f64,
    /// Where the program keeps its things. See [`folder_for`].
    pub folder: PathBuf,
    /// Where the paths of its files begin, if not in that folder. For a program of the command line that is where somebody is.
    pub files_in: Option<PathBuf>,
    /// Nothing is heard, because nobody knows that the program runs. Players go by the clock.
    pub is_silent: bool,
    /// How many ms ago the time of the runtime began.
    pub ago: f64,
    /// Whether the front end shows messages of the system by itself: [`Wish::Message`].
    pub shows_messages: bool,
    /// Called on any thread when something has finished.
    pub wake: Wake,
}

/// The folder for the files and the storage of the program with this name, while it is being developed. It isn't the one of the finished program, so that trying
/// something never harms what somebody has in there. `MOSAIC_DATA` names another one.
pub fn folder_for(id: &str) -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(folder) = var("MOSAIC_DATA") {
        return folder.into();
    }
    let base = if cfg!(windows) {
        var("APPDATA").map(PathBuf::from)
    } else if cfg!(target_vendor = "apple") {
        var("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else {
        let own = var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        own.or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/share")))
    };
    let base = base.unwrap_or_else(std::env::temp_dir);
    base.join("mosaic").join("run").join(folder_name(id))
}

/// The name of the app as a folder: nothing that could lead elsewhere.
fn folder_name(id: &str) -> String {
    let is_fine = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    let name: String = id
        .chars()
        .map(|c| if is_fine(c) { c } else { '_' })
        .collect();
    match name.trim_matches('.') {
        "" => "app".to_owned(),
        name => name.to_owned(),
    }
}

impl System {
    /// This computer for a program.
    pub fn new(around: Around, program: &Program, desk: Desk) -> Self {
        let (to_here, arrivals) = channel();
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let agent = program
            .app
            .as_ref()
            .map(|app| format!("{}/{}", app.name, app.version));
        Self {
            name: around.name,
            language: around.language,
            agent: agent
                .filter(|a| a.bytes().all(|c| c.is_ascii_graphic()))
                .unwrap_or_default(),
            epoch: since.map_or(0.0, |time| {
                (time.as_secs_f64() * 1000.0 - around.ago).floor()
            }),
            utc_offset: around.utc_offset,
            random: (RandomState::new(), 0),
            files_in: around
                .files_in
                .unwrap_or_else(|| around.folder.join("files")),
            folder: around.folder,
            storage: None,
            desk,
            wake: around.wake,
            to_here,
            arrivals,
            files: None,
            watch: Watch::new(),
            requests: HashMap::new(),
            pictures: HashMap::new(),
            answers: HashMap::new(),
            sockets: None,
            doors: Vec::new(),
            tapes: None,
            live: HashMap::new(),
            // Tests of `mosaic run` say so, too.
            silence: (around.is_silent || std::env::var_os("MOSAIC_SILENT").is_some())
                .then(Silence::default),
            voices: HashMap::new(),
            pads: None,
            vault: None,
            plans: HashMap::new(),
            questions: Questions::default(),
            shows_messages: around.shows_messages,
            is_lasting: false,
        }
    }

    fn tapes(&mut self) -> &mut Tapes {
        let tapes = self.tapes.get_or_insert_with(|| {
            let name = self.agent.split('/').next().unwrap_or_default();
            let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
            Tapes::new(name, Output::System, to_here, wake)
        });
        tapes.know(&self.desk.0.borrow().assets);
        tapes
    }

    /// Puts the newest picture of a player where the program shows it.
    fn show_frame(&mut self, line: i32) {
        let Some((run, image)) = self.live.get(&line).copied() else {
            return;
        };
        let picture = self.tapes().frame(line);
        let mut desk = self.desk.0.borrow_mut();
        if let Some(picture) = picture
            && desk.run == run
        {
            // One that nobody has fetched yet is too old.
            desk.pictures.retain(|(other, _)| *other != image);
            desk.pictures.push((image, Some(picture)));
        }
    }

    fn storage(&mut self) -> &mut Storage {
        if self.storage.is_none() {
            let loaded = Storage::load(self.folder.join("storage.json"));
            self.storage = Some(loaded.unwrap_or_else(|why| {
                self.desk.say(format!("mosaic: {why}"));
                Storage::default()
            }));
        }
        self.storage.get_or_insert_default()
    }

    /// The secrets of a program that is being developed aren't those of the finished one, as with its folder.
    fn vault(&mut self) -> &mut Vault {
        self.vault.get_or_insert_with(|| {
            let app = self.agent.split('/').next().unwrap_or_default();
            Vault::new(Owner {
                id: format!("mosaic run {}", self.folder.display()),
                name: format!("{app} (mosaic run)"),
                folder: self.folder.clone(),
            })
        })
    }

    /// Does something on a thread of its own, and hands in what comes out.
    fn on_thread(&self, id: Option<OperationId>, work: impl FnOnce() -> Found + Send + 'static) {
        let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
        thread::spawn(move || {
            if to_here.send((id, work())).is_ok() {
                wake();
            }
        });
    }

    /// Only folders among the program's own things are for nobody else.
    fn is_for_others(&self) -> bool {
        !self.files_in.starts_with(&self.folder)
    }

    fn make_folder(&self) -> disk::Make {
        if self.is_for_others() {
            |path| std::fs::create_dir_all(path)
        } else {
            storage::make_folder
        }
    }

    /// A pipe that somebody has given to a program of the command line, as in `tool <(sort a.txt)`. Only its paths begin where somebody is.
    fn given_pipe(&self, path: &str) -> Option<PathBuf> {
        let is_line = self.is_for_others();
        is_line.then(|| files::pipe(&self.files_in, path)).flatten()
    }

    fn wait_for_file(&self, id: OperationId, path: &str, given: Option<(u64, Option<f64>)>) {
        let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
        let tell = move |id| {
            if to_here.send((Some(id), Found::Changed)).is_ok() {
                wake();
            }
        };
        self.watch.wait(&self.files_in, path, given, id, tell);
    }

    /// The name of the program, for messages.
    fn app(&self) -> String {
        self.agent.split('/').next().unwrap_or("").to_owned()
    }

    /// Shows a message and waits for what somebody does with it. Where nobody hears of that, it only waits.
    fn ask(&mut self, id: OperationId, message: Message) {
        if !message.id.is_empty() {
            self.withdraw(&message.id);
        }
        self.questions.add(id, &message.id);
        if self.shows_messages {
            return self.desk.wish(Wish::Message(message));
        }
        let (to_here, wake, app) = (self.to_here.clone(), self.wake.clone(), self.app());
        thread::spawn(move || {
            let is_shown = notify(&app, &message.title, &message.text);
            if !is_shown
                && to_here
                    .send((Some(id), Found::Chosen(Chosen::Refused)))
                    .is_ok()
            {
                wake();
            }
        });
    }

    /// Shows a message at a time, as long as the program runs. One that is on the screen and leads nowhere can't be taken away again here.
    fn plan(&mut self, id: OperationId, at: f64, message: Message) {
        self.withdraw(&message.id);
        let is_for_window = self.shows_messages && !message.to.is_empty();
        // Nothing else here shows messages on Windows: see `notify`.
        if cfg!(windows) && !is_for_window {
            return self.on_thread(Some(id), || Found::Scheduled(Scheduled::Refused));
        }
        let is_wanted = Arc::new(AtomicBool::new(true));
        self.plans.insert(message.id.clone(), is_wanted.clone());
        let app = self.app();
        let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
        thread::spawn(move || {
            while is_wanted.load(Ordering::Relaxed) {
                let now = UNIX_EPOCH.elapsed().unwrap_or_default();
                let left = at - now.as_secs_f64() * 1000.0;
                // Also for a time that is no number.
                if left <= 0.0 || left.is_nan() {
                    if !is_for_window {
                        notify(&app, &message.title, &message.text);
                    } else if to_here.send((None, Found::Due(message))).is_ok() {
                        wake();
                    }
                    return;
                }
                // In steps, because it may be taken back, and because the computer may sleep.
                thread::sleep(Duration::from_secs_f64(left.min(500.0) / 1000.0));
            }
        });
        self.on_thread(Some(id), || Found::Scheduled(Scheduled::WhileRunning));
    }

    /// Does something with a file, after everything that was asked for before.
    fn with_file(&mut self, id: OperationId, path: &Str, work: Work) {
        let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
        let (folder, path) = (self.files_in.clone(), path.to_string());
        let watch = self.watch.clone();
        let is_for_others = self.is_for_others();
        let job: Job = Box::new(move || {
            if is_for_others
                && matches!(work, Work::Write { .. })
                && let Some(parent) = folder.join(&path).parent()
            {
                // If it can't be made, writing says why.
                let _ = std::fs::create_dir_all(parent);
            }
            let done = watch.work(&folder, &path, work);
            if to_here.send((Some(id), Found::File(done))).is_ok() {
                wake();
            }
        });
        let files = self.files.get_or_insert_with(|| {
            let (files, jobs) = channel::<Job>();
            thread::spawn(move || jobs.into_iter().for_each(|job| job()));
            files
        });
        // The thread only ends when this is gone.
        let _ = files.send(job);
    }

    fn fetch(&mut self, image: ImageRef, url: &str) {
        let call = Call {
            method: "GET",
            url: url.to_owned(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: 60_000.0,
            redirects: true,
            // As for a request of a program that says nothing else.
            most: 100_000_000,
            counts: false,
        };
        let run = self.desk.0.borrow().run;
        let under_way = UnderWay::default();
        self.pictures.insert((run, image), under_way.clone());
        self.on_thread(None, move || {
            let file = match http::send(&call, &under_way) {
                Ok(reply) if (200..300).contains(&reply.status) => Ok(reply.body),
                Ok(reply) => Err(format!("the server answered with {}", reply.status)),
                Err(HttpFailure::Offline) => Err("no connection".to_owned()),
                Err(HttpFailure::Timeout) => Err("the server took too long to answer".to_owned()),
                Err(HttpFailure::Other(why)) => Err(why),
            };
            Found::Picture(
                run,
                image,
                file.map_err(|why| format!("{}: {why}", call.url)),
            )
        });
    }
}

/// Makes the program silent that has stopped. It is still shown, so its [`System`] stays.
pub fn hush() {
    mosaic_speech::stop_all();
}

/// Another run of the program plans its own messages, and nobody waits for answers any more.
impl Drop for System {
    fn drop(&mut self) {
        for plan in self.plans.values() {
            plan.store(false, Ordering::Relaxed);
        }
        for answer in self.answers.values() {
            answer.close();
        }
        for call in self.requests.values().chain(self.pictures.values()) {
            call.give_up();
        }
        self.voices.clear();
        // The command may end right after its program, also for a voice whose task was cancelled just now.
        mosaic_speech::finish();
    }
}

impl Platform for System {
    fn epoch(&self) -> f64 {
        self.epoch
    }

    fn utc_offset(&self, at: f64) -> f64 {
        (self.utc_offset)(at)
    }

    fn random(&mut self) -> f64 {
        // The standard library asks the system for the secret, and its hashes don't tell it.
        self.random.1 += 1;
        let number = self.random.0.hash_one(self.random.1);
        (number >> 11) as f64 / (1u64 << 53) as f64
    }

    fn secret(&mut self, bytes: usize) -> Option<String> {
        mosaic_secrets::fresh(bytes)
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        match request {
            Request::Http {
                method,
                url,
                headers,
                body,
                timeout,
                redirects,
                most,
                line,
            } => {
                let headers = headers.iter().map(|(n, v)| (n.to_string(), v.to_string()));
                let mut call = Call {
                    method,
                    url: url.to_string(),
                    headers: headers.collect(),
                    body,
                    timeout,
                    redirects,
                    most,
                    counts: false,
                };
                if !call.has("user-agent") && !self.agent.is_empty() {
                    call.headers.push(("User-Agent".into(), self.agent.clone()));
                }
                if line != 0 {
                    self.close_http(line);
                    call.timeout = f64::INFINITY;
                    call.counts = !call.body.is_empty();
                    match Flow::open(call) {
                        Ok(flow) => {
                            self.answers.insert(line, flow.clone());
                            self.on_thread(Some(id), move || Found::Http(flow.head(timeout)));
                        }
                        Err(why) => self.on_thread(Some(id), move || Found::Http(Err(why))),
                    }
                    return Ok(());
                }
                let under_way = UnderWay::default();
                self.requests.insert(id, under_way.clone());
                self.on_thread(Some(id), move || Found::Http(http::send(&call, &under_way)));
            }
            Request::HttpPart { line, timeout } => {
                // Without the connection, nobody waits for the answer.
                if let Some(flow) = self.answers.get(&line).cloned() {
                    self.on_thread(Some(id), move || Found::HttpPart(flow.next(timeout)));
                }
            }
            Request::ReadFile(path) => match self.given_pipe(&path) {
                // Nobody waits for whoever writes into it, but this read.
                Some(pipe) => {
                    self.on_thread(Some(id), move || Found::File(files::read_pipe(&pipe)))
                }
                None => self.with_file(id, &path, Work::Read),
            },
            Request::WriteFile {
                path,
                data: bytes,
                overwrite,
                time: _,
            } => self.with_file(id, &path, Work::Write { bytes, overwrite }),
            Request::ReadPart {
                path,
                from,
                to,
                whole_lines,
            } => {
                let part = Work::Part {
                    from,
                    to,
                    whole_lines,
                };
                self.with_file(id, &path, part);
            }
            Request::AppendFile {
                path,
                data: bytes,
                time: _,
            } => {
                let make = self.make_folder();
                self.with_file(id, &path, Work::Append { bytes, make });
            }
            Request::AlterFiles {
                how,
                from,
                to,
                time: _,
            } => {
                let (to, make) = (to.to_string(), self.make_folder());
                self.with_file(id, &from, Work::Alter { how, to, make });
            }
            Request::FileChanged(path) => self.wait_for_file(id, &path, None),
            Request::FileDiffers(path, size, time) => {
                self.wait_for_file(id, &path, Some((size, time)));
            }
            // Nobody else changes what a program keeps while it is developed.
            Request::StoredChanged(_) => {}
            Request::RemoveFile(path) => self.with_file(id, &path, Work::Remove),
            Request::Entry(path) => self.with_file(id, &path, Work::Entry),
            Request::Entries(path) => self.with_file(id, &path, Work::Entries),
            Request::WholePath(path) => {
                let make = self.make_folder();
                self.with_file(id, &path, Work::Whole { make });
            }
            Request::Socket(call) => {
                let sockets = (self.sockets)
                    .get_or_insert_with(|| Sockets::new(self.to_here.clone(), self.wake.clone()));
                sockets.start(id, call, &self.agent);
            }
            Request::NewsOfTape(line) => match &mut self.silence {
                Some(silence) => silence.wait(id, line),
                None => self.tapes().news(id, line),
            },
            Request::NewsOfCamera(number) => {
                if self.silence.is_none() {
                    self.tapes().news_of_camera(id, number);
                } else {
                    // Like a place, below.
                    let silent = Found::Seen(Sight::new(Seen::Silent));
                    let _ = self.to_here.send((Some(id), silent));
                    (self.wake)();
                }
            }
            Request::Photo(number) => {
                if self.silence.is_none() {
                    self.tapes().shoot(id, number);
                } else {
                    let _ = self.to_here.send((Some(id), Found::Shot(Shot::default())));
                    (self.wake)();
                }
            }
            Request::NewsOfMicrophone(number) => {
                if self.silence.is_none() {
                    self.tapes().news_of_microphone(id, number);
                } else {
                    // Like a place, below.
                    let silent = Found::Heard(Heard::new(Sense::Silent));
                    let _ = self.to_here.send((Some(id), silent));
                    (self.wake)();
                }
            }
            Request::PlaceOfTape(line) => {
                let place = self.tapes.as_ref().map_or(0.0, |tapes| tapes.place(line));
                // It is an answer like any other, but nobody has to be woken for it: whoever starts something looks for answers next.
                let _ = self.to_here.send((Some(id), Found::Place(place)));
                (self.wake)();
            }
            Request::Pad => {
                let pads = (self.pads)
                    .get_or_insert_with(|| pad::pads(self.to_here.clone(), self.wake.clone()));
                // `cancel` says when nobody waits any more.
                pads.next(id.0, || false);
            }
            Request::Hear(port) => {
                let door = self.doors.iter().find(|d| i32::from(d.port()) == port);
                let ear = door.map(Door::ear);
                self.on_thread(Some(id), move || {
                    Found::Arrived(ear.and_then(|ear| ear.next()))
                });
            }
            Request::Secret(name, ask) => {
                let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
                self.vault().ask(&name, ask, move |told| {
                    if to_here.send((Some(id), Found::Secret(told))).is_ok() {
                        wake();
                    }
                });
            }
            Request::Picture(call) => {
                self.on_thread(Some(id), move || Found::Converted(call.work()));
            }
            Request::KeepAwake { .. } | Request::Location(_) | Request::MenuChoice { .. } => {
                self.is_lasting = true;
                self.desk.wish(Wish::Ask(id, request));
            }
            Request::Speak { text, language } => {
                let (to_here, wake) = (self.to_here.clone(), self.wake.clone());
                let done = move |spoken| {
                    if to_here.send((Some(id), Found::Spoken(spoken))).is_ok() {
                        wake();
                    }
                };
                let voice = Voice::new(text.to_string(), language.to_string(), done);
                self.voices.insert(id, voice);
            }
            Request::ReadClipboard => self.desk.wish(Wish::Paste(id)),
            // The program that shows them needs no permission.
            Request::AskToNotify => self.on_thread(Some(id), || Found::Agreed(true)),
            Request::Notify { title, text, to } if self.shows_messages && !to.is_empty() => {
                self.desk.wish(Wish::Message(Message {
                    tells: Tells::Shown(id),
                    id: String::new(),
                    title: title.to_string(),
                    text: text.to_string(),
                    buttons: Vec::new(),
                    to: to.to_string(),
                }));
            }
            Request::Notify { title, text, .. } => {
                let app = self.app();
                let (title, text) = (title.to_string(), text.to_string());
                self.on_thread(Some(id), move || Found::Agreed(notify(&app, &title, &text)));
            }
            Request::Question {
                title,
                text,
                buttons,
                to,
                id: name,
            } => {
                let message = Message {
                    tells: Tells::Chosen(id),
                    id: name.to_string(),
                    title: title.to_string(),
                    text: text.to_string(),
                    buttons: buttons.iter().map(ToString::to_string).collect(),
                    to: to.to_string(),
                };
                self.ask(id, message);
            }
            Request::Schedule {
                title,
                text,
                at,
                id: name,
                to,
            } => {
                let message = Message {
                    tells: Tells::Nothing,
                    id: name.to_string(),
                    title: title.to_string(),
                    text: text.to_string(),
                    buttons: Vec::new(),
                    to: to.to_string(),
                };
                self.plan(id, at, message);
            }
            request @ (Request::ReadInput
            | Request::ShowAtPrompt
            | Request::ChooseFiles { .. }
            | Request::ChooseFolder
            | Request::ChoosePlace(_)
            | Request::SaveAs(..)
            | Request::Share { .. }
            | Request::FullScreen { .. }
            | Request::ReadPicture
            | Request::CopyPicture(_)
            | Request::Foreign { .. }) => self.desk.wish(Wish::Ask(id, request)),
        }
        Ok(())
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        while let Ok((id, found)) = self.arrivals.try_recv() {
            let answer = match found {
                Found::Picture(run, image, file) => {
                    self.pictures.remove(&(run, image));
                    self.desk.take(run, image, file);
                    continue;
                }
                Found::Frame(line) => {
                    self.show_frame(line);
                    continue;
                }
                Found::Due(message) => {
                    // It may have been taken back on the way here.
                    let is_wanted = self.plans.get(&message.id);
                    if is_wanted.is_some_and(|plan| plan.load(Ordering::Relaxed)) {
                        self.desk.wish(Wish::Message(message));
                    }
                    continue;
                }
                Found::Http(reply) => Answer::Http(reply.map(|reply| {
                    let headers = reply.headers.iter();
                    HttpResponse {
                        status: reply.status,
                        headers: headers.map(|(n, v)| (Str::new(n), Str::new(v))).collect(),
                        body: reply.body,
                        url: Str::new(&reply.url),
                        took: reply.took,
                    }
                })),
                Found::HttpPart(part) => Answer::HttpPart(part),
                Found::Arrived(place) => Answer::Text(place.map(|place| Str::new(&place))),
                Found::File(Done::Bytes(bytes)) => Answer::Bytes(bytes),
                Found::File(Done::Nothing(done)) => Answer::Done(done),
                Found::File(Done::Entry(entry)) => Answer::Entry(entry.map(files::given)),
                Found::File(Done::Entries(entries)) => {
                    let given = |all: Vec<_>| all.into_iter().map(files::given).collect();
                    Answer::Entries(entries.map(given))
                }
                Found::Agreed(done) => Answer::Agreed(done),
                Found::Scheduled(who) => Answer::Scheduled(who),
                Found::Chosen(what) => Answer::Chosen(what),
                Found::Changed => Answer::Changed,
                Found::Socket(news) => Answer::Socket(told(news)),
                Found::Tape(news) => Answer::Tape(tape::told(news)),
                Found::Place(place) => Answer::Place(place),
                Found::Captured(news) => Answer::Microphone(tape::captured(news)),
                Found::Heard(heard) => Answer::Microphone(heard),
                Found::Seen(sight) => Answer::Camera(sight),
                Found::Shot(shot) => Answer::Photo(shot),
                Found::Pad(news) => Answer::Pad(pad::told(news)),
                Found::Secret(told) => Answer::Secret(told),
                Found::Converted(made) => Answer::Converted(made),
                Found::Spoken(how) => Answer::Spoken(how),
            };
            let Some(id) = id else { continue };
            self.requests.remove(&id);
            self.voices.remove(&id);
            return Some((id, answer));
        }
        let (id, news) = self.silence.as_mut()?.next_news()?;
        Some((id, Answer::Tape(news)))
    }

    fn tape(&mut self, call: TapeCall) {
        match &mut self.silence {
            Some(silence) => {
                silence.call(&call);
                (self.wake)();
            }
            None if call == TapeCall::EndAll => self.tapes = None,
            None => self.tapes().call(call),
        }
    }

    fn cancel(&mut self, id: OperationId) {
        if let Some(silence) = &mut self.silence {
            silence.cancel(id);
        }
        if let Some(under_way) = self.requests.remove(&id) {
            under_way.give_up();
        }
        self.watch.cancel(id);
        self.voices.remove(&id);
        if let Some(pads) = &self.pads {
            pads.give_up(id.0);
        }
        if self.is_lasting {
            self.desk.wish(Wish::Sleep(id));
        }
        if self.questions.remove(id) {
            self.desk.wish(Wish::TakeBack(Which::Of(id)));
        }
    }

    fn close_http(&mut self, line: i32) {
        if let Some(flow) = self.answers.remove(&line) {
            flow.close();
        }
    }

    fn open_door(&mut self, path: &str, language: &str, text: &str) -> Option<u16> {
        let door = Door::open(path, language, text)?;
        let port = door.port();
        self.doors.push(door);
        Some(port)
    }

    fn close_door(&mut self, port: i32) {
        self.doors.retain(|door| i32::from(door.port()) != port);
    }

    fn http_left(&mut self, line: i32) -> i32 {
        self.answers.get(&line).map_or(0, |flow| flow.sent())
    }

    fn close_socket(&mut self, line: i32) {
        if let Some(sockets) = &mut self.sockets {
            sockets.close(line);
        }
    }

    fn pad_axes(&mut self, pad: i32) -> PadAxes {
        (self.pads.as_ref()).map_or_else(PadAxes::default, |pads| pad::axes(pads, pad))
    }

    fn rumble(&mut self, pad: i32, strong: f64, weak: f64, time: f64) {
        if let Some(pads) = &self.pads {
            pads.rumble(pad, strong, weak, time);
        }
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.storage().get(key).map(Str::new)
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        if let Err(why) = self.storage().set(key, value.map(|value| &**value)) {
            self.desk.say(format!("mosaic: {why}"));
        }
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.storage.as_ref()?.problem
    }

    fn copy_text(&mut self, text: &str) -> bool {
        self.desk.wish(Wish::Copy(text.to_owned()));
        true
    }

    fn set_title(&mut self, window: u32, title: &str) {
        self.desk.wish(Wish::Title(window, title.to_owned()));
    }

    fn open_window(&mut self, window: u32) -> bool {
        // A terminal has only the first one.
        let has_windows = self.name != "terminal";
        if has_windows {
            self.desk.wish(Wish::Window(window));
        }
        has_windows
    }

    fn close_window(&mut self, window: u32) {
        self.desk.wish(Wish::Close(window));
    }

    fn tap(&mut self, tap: Tap) {
        self.desk.wish(Wish::Tap(tap));
    }

    fn open_url(&mut self, url: &str) {
        self.desk.wish(Wish::Open(url.to_owned()));
    }

    fn withdraw(&mut self, id: &str) {
        if let Some(plan) = self.plans.remove(id) {
            plan.store(false, Ordering::Relaxed);
        }
        if id.is_empty() {
            return;
        }
        for question in self.questions.take(id) {
            self.on_thread(Some(question), || Found::Chosen(Chosen::Closed));
        }
        if self.shows_messages {
            self.desk.wish(Wish::TakeBack(Which::Named(id.to_owned())));
        }
    }

    fn name(&self) -> &str {
        self.name
    }

    fn language(&self) -> &str {
        &self.language
    }

    fn print(&mut self, line: &str) {
        self.desk.say(line.to_owned());
    }

    fn unseen(&mut self, _: ImageRef, source: &Image) {
        if let Image::Live(line) = *source
            && self.live.remove(&line).is_some()
        {
            self.tapes().see(line, false);
        }
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        match source {
            // It comes when there is one.
            &Image::Live(line) => {
                let run = self.desk.0.borrow().run;
                self.live.insert(line, (run, image));
                if self.silence.is_none() {
                    self.tapes().see(line, true);
                }
                None
            }
            Image::Bytes(bytes) => decode_picture(&bytes.to_bytes()),
            Image::Pixels(width, colors) => picture_from(*width, &colors.to_bytes()),
            Image::Values(width, values) => picture_of_values(*width, values),
            // A text in Markdown has the names of its pictures in it.
            Image::Url(url) if !self.desk.0.borrow().assets.contains_key(&**url) => {
                self.fetch(image, url);
                None
            }
            Image::Url(name) | Image::Asset(name) => {
                let place = self.desk.0.borrow().assets.get(&**name)?.clone();
                let file = std::fs::read(&place);
                match file.map_err(|why| why.to_string()).and_then(|bytes| {
                    decode_picture(&bytes).ok_or_else(|| "it has a form that isn't known".into())
                }) {
                    Ok(picture) => Some(picture),
                    Err(why) => {
                        let line = format!("mosaic: {} can't be shown: {why}", place.display());
                        self.desk.say(line);
                        None
                    }
                }
            }
        }
    }
}

/// Shows a message of the system. False if nobody will see it.
fn notify(app: &str, title: &str, text: &str) -> bool {
    let mut command;
    if cfg!(target_vendor = "apple") {
        // Values come as arguments, so that nothing in them is a part of the script.
        command = Command::new("osascript");
        command.args(["-e", "on run argv"]);
        command.args([
            "-e",
            "display notification (item 2 of argv) with title (item 1 of argv)",
        ]);
        command.args(["-e", "end run", "--", title, text]);
    } else if cfg!(windows) {
        return false;
    } else {
        command = Command::new("notify-send");
        command
            .arg(format!("--app-name={app}"))
            .args(["--", title, text]);
    }
    let quiet = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    quiet.status().is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use mosaic_interp::platform::FileFailure;

    use super::*;
    use crate::testing::TestFolder;

    fn system(folder: &TestFolder) -> System {
        let around = Around {
            name: "terminal",
            language: "de-DE".into(),
            utc_offset: |_| 3_600_000.0,
            folder: folder.path().to_owned(),
            files_in: None,
            is_silent: true,
            ago: 0.0,
            shows_messages: true,
            wake: Arc::new(|| {}),
        };
        System::new(around, &Program::default(), Desk::default())
    }

    fn wait(system: &mut System) -> (OperationId, Answer) {
        for _ in 0..2000 {
            if let Some(found) = system.finished() {
                return found;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing has arrived");
    }

    #[test]
    fn files_come_one_after_the_other() {
        let folder = TestFolder::new(&[]);
        let mut system = system(&folder);
        for number in 0..50 {
            let text = number.to_string().into_bytes();
            let write = Request::WriteFile {
                path: "a.txt".into(),
                data: text.clone(),
                overwrite: true,
                time: 0.0,
            };
            system.start(OperationId(2 * number), write).unwrap();
            let read = Request::ReadFile("a.txt".into());
            system.start(OperationId(2 * number + 1), read).unwrap();
        }
        for number in 0..50 {
            assert_eq!(
                wait(&mut system),
                (OperationId(2 * number), Answer::Done(Ok(())))
            );
            let text = number.to_string().into_bytes();
            assert_eq!(
                wait(&mut system),
                (OperationId(2 * number + 1), Answer::Bytes(Ok(text)))
            );
        }
        system
            .start(OperationId(200), Request::ReadFile("b".into()))
            .unwrap();
        let missing = Answer::Bytes(Err(FileFailure::NotFound));
        assert_eq!(wait(&mut system), (OperationId(200), missing));
    }

    /// Somebody else could read what the program has sent, and who it said that it is.
    #[test]
    fn nothing_is_left_of_what_is_under_way() {
        let folder = TestFolder::new(&[]);
        let mut system = system(&folder);
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Str::new(&format!("http://{}", server.local_addr().unwrap()));
        let sends = Request::Http {
            method: "POST",
            url: url.clone(),
            headers: Vec::new(),
            body: b"password".to_vec(),
            timeout: 20_000.0,
            redirects: true,
            most: 1000,
            line: 0,
        };
        system.start(OperationId(1), sends).unwrap();
        assert!(system.picture(ImageRef(1), &Image::Url(url)).is_none());
        // It answers neither of them.
        let _asked = [server.accept().unwrap(), server.accept().unwrap()];
        let calls = system.requests.values().chain(system.pictures.values());
        let files: Vec<_> = calls.flat_map(UnderWay::files).collect();
        // The heads of both answers, and what is sent.
        assert_eq!(files.len(), 3);
        assert!(files.iter().all(|file| file.exists()));
        drop(system);
        assert!(!files.iter().any(|file| file.exists()));
    }

    #[test]
    fn what_is_kept() {
        let folder = TestFolder::new(&[]);
        let mut first = system(&folder);
        first.store("a", Some(&"1".into()));
        first.store("b", Some(&"2".into()));
        first.store("a", None);
        let mut next = system(&folder);
        assert_eq!(
            (next.stored("a"), next.stored("b")),
            (None, Some("2".into()))
        );
        assert_eq!(next.desk.printed(), Vec::<String>::new());
        // Nothing can be written over a folder.
        let (file, aside) = (folder.join("storage.json"), folder.join("aside"));
        std::fs::rename(&file, &aside).unwrap();
        std::fs::create_dir(&file).unwrap();
        next.store("b", Some(&"4".into()));
        assert_eq!(next.stored("b"), Some("4".into()));
        assert_eq!(next.storage_problem(), Some(StorageProblem::Refused));
        std::fs::remove_dir(&file).unwrap();
        next.store("b", Some(&"4".into()));
        assert_eq!(next.storage_problem(), None);
        folder.write("storage.json", "[]");
        let mut broken = system(&folder);
        assert_eq!(broken.stored("b"), None);
        broken.store("b", Some(&"3".into()));
        assert_eq!(broken.stored("b"), Some("3".into()));
        assert_eq!(broken.storage_problem(), Some(StorageProblem::Refused));
        assert_eq!(folder.read("storage.json"), "[]");
        assert!(broken.desk.printed()[0].contains("can't be read"));
    }

    #[test]
    fn names_stay_inside() {
        assert_eq!(folder_name("org.example.notes"), "org.example.notes");
        assert_eq!(folder_name("../../etc"), "_.._etc");
        assert_eq!(folder_name(".."), "app");
        assert_eq!(folder_name(""), "app");
    }

    #[test]
    fn numbers_differ() {
        let folder = TestFolder::new(&[]);
        let mut system = system(&folder);
        let numbers: Vec<f64> = (0..1000).map(|_| system.random()).collect();
        assert!(numbers.iter().all(|n| (0.0..1.0).contains(n)));
        let mean = numbers.iter().sum::<f64>() / 1000.0;
        assert!((0.4..0.6).contains(&mean), "{mean}");
    }
}
