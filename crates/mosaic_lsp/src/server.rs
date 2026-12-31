//! The server: takes messages in the order in which they come, answers them, and checks packages when they have changed.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::package::Loader;
use mosaic_check::{LOOK_STACK, Seen};

use crate::analysis::{Background, Done, Early, Job};
use crate::answers::{Answers, answer};
use crate::diagnostics::Published;
use crate::documents::{self, Document, Place};
use crate::library::Library;
use crate::packages::Package;
use crate::protocol::{Client, Problem, Reply, uri as uri_of};
use crate::{capabilities, transport, uri};

/// When somebody types without a pause, a check that is out of date is finished after all if the last one is older.
const OLD: Duration = Duration::from_millis(1500);

/// What clients are asked for to hear of files.
const WATCHING: &str = "workspace/didChangeWatchedFiles";

/// Something that the server has to do.
enum Event {
    Message(Json),
    /// A message that isn't JSON.
    Broken(String),
    Checked(Done),
    Early(Early),
    /// Packages from repositories are there now.
    Fetched(u64),
    /// Nothing more can be heard, because the client is gone or for this reason.
    Closed(Option<String>),
}

/// Which requests wait for an answer, and which of them nobody wants any more.
#[derive(Default)]
struct Waiting(Mutex<HashMap<String, Arc<AtomicBool>>>);

impl Waiting {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, id: &Json) {
        self.lock().insert(id.to_string(), Arc::default());
    }

    fn cancel(&self, id: &Json) {
        if let Some(stop) = self.lock().get(&id.to_string()) {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn stop(&self, id: &Json) -> Arc<AtomicBool> {
        let known = self.lock().get(&id.to_string()).cloned();
        known.unwrap_or_default()
    }

    fn answered(&self, id: &Json) {
        self.lock().remove(&id.to_string());
    }
}

/// Runs a server until the client ends it. Gives whether it ended as it should, after a `shutdown`. It is an error if messages can't
/// be told apart any more, or nobody hears the answers.
pub fn serve(input: impl BufRead + Send + 'static, output: impl Write + Send) -> io::Result<bool> {
    // It checks code, which needs a large stack.
    thread::scope(|scope| {
        thread::Builder::new()
            .name("answering".into())
            .stack_size(LOOK_STACK)
            .spawn_scoped(scope, || start(input, output))?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn start(input: impl BufRead + Send + 'static, output: impl Write) -> io::Result<bool> {
    let (events, incoming) = channel();
    let waiting = Arc::new(Waiting::default());
    let listener = (events.clone(), waiting.clone());
    thread::Builder::new()
        .name("listening".into())
        .spawn(move || listen(input, &listener.0, &listener.1))?;
    let done = events.clone();
    let early = events.clone();
    let background = Background::start(
        move |result| done.send(Event::Checked(result)).is_ok(),
        move |found| early.send(Event::Early(found)).is_ok(),
    );
    let mut server = Server {
        output,
        events,
        waiting,
        background,
        answers: Answers::for_client(Client::default(), Loader::default().cache),
        checks: HashMap::new(),
        published: Published::default(),
        sent: 0,
        state: State::New,
        fetching: HashSet::new(),
        watched: BTreeSet::new(),
    };
    server.run(&incoming)
}

/// What to do next. A panel that follows every key needs nothing that is checked, so it doesn't wait behind requests that do. Nor does what
/// was found early. Everything else stays in its order.
fn next_of(queue: &mut VecDeque<Event>) -> Option<Event> {
    let is_early = |event: &Event| matches!(event, Event::Early(_));
    if let Some(at) = queue.iter().position(is_early) {
        return queue.remove(at);
    }
    let is = |event: &Event, method: &str| match event {
        Event::Message(message) => message.get("method").and_then(Json::as_str) == Some(method),
        _ => false,
    };
    let can_wait = |event: &&Event| match event {
        Event::Message(message) => message.get("id").is_some(),
        Event::Checked(_) => true,
        _ => false,
    };
    let mut waiting = queue.iter().take_while(can_wait);
    match waiting.position(|event| is(event, "mosaic/preview")) {
        Some(at) => queue.remove(at),
        None => queue.pop_front(),
    }
}

/// Reads messages until there are no more.
fn listen(mut input: impl BufRead, events: &Sender<Event>, waiting: &Waiting) {
    loop {
        let event = match transport::read(&mut input) {
            Ok(Some(message)) => {
                if let Some(id) = message
                    .get("id")
                    .filter(|_| message.get("method").is_some())
                {
                    waiting.add(id);
                }
                // This is heard while the server still works on the request.
                if message.get("method").and_then(Json::as_str) == Some("$/cancelRequest")
                    && let Some(id) = message.at("params.id")
                {
                    waiting.cancel(id);
                    continue;
                }
                Event::Message(message)
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                Event::Broken(error.to_string())
            }
            Ok(None) => Event::Closed(None),
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                Event::Closed(Some("a message ends before it is complete".into()))
            }
            Err(error) => Event::Closed(Some(error.to_string())),
        };
        let is_end = matches!(event, Event::Closed(_));
        if events.send(event).is_err() || is_end {
            return;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    /// Before `initialize`.
    New,
    Running,
    /// After `shutdown`.
    Ending,
}

/// When a package is checked as a whole.
struct Check {
    /// The number of changes in the package that this is about.
    changes: u64,
    /// There was one since the last check began.
    is_due: bool,
    /// The check that is running, and what ends it.
    running: Option<(u64, Arc<AtomicBool>)>,
    /// What ends the last look at a file that has changed.
    first: Arc<AtomicBool>,
    /// When the last one was finished, or the package was opened.
    fresh: Instant,
}

/// What the server knows.
struct Server<W> {
    output: W,
    events: Sender<Event>,
    waiting: Arc<Waiting>,
    background: Background,
    answers: Answers,
    /// By the numbers of the packages.
    checks: HashMap<u64, Check>,
    published: Published,
    /// How many requests were sent to the client.
    sent: u64,
    state: State,
    /// Packages for which others are being fetched, or were.
    fetching: HashSet<u64>,
    /// Patterns for the files that `asset` names, which the client watches.
    watched: BTreeSet<Pattern>,
}

impl<W: Write> Server<W> {
    fn run(&mut self, incoming: &Receiver<Event>) -> io::Result<bool> {
        let mut queue: VecDeque<Event> = VecDeque::new();
        loop {
            queue.extend(incoming.try_iter());
            let event = match next_of(&mut queue) {
                Some(event) => event,
                None => {
                    self.start_checks();
                    self.answers.packages.iter_mut().for_each(Package::clean);
                    match incoming.recv() {
                        Ok(event) => event,
                        Err(_) => return Ok(false),
                    }
                }
            };
            match event {
                Event::Closed(Some(problem)) if self.state != State::Ending => {
                    return Err(io::Error::other(problem));
                }
                Event::Closed(_) => return Ok(self.state == State::Ending),
                Event::Broken(problem) => {
                    let error = obj! { "code" => -32700, "message" => problem };
                    self.send(obj! { "jsonrpc" => "2.0", "id" => Json::Null, "error" => error })?;
                }
                Event::Checked(done) => self.checked(done)?,
                Event::Early(early) => self.found_early(early)?,
                Event::Fetched(number) => {
                    let before = self.answers.packages.changes();
                    if let Some(package) = self.answers.packages.numbered(number) {
                        package.refresh();
                    }
                    self.tell_previews(before)?;
                }
                Event::Message(message) => {
                    let method = message.get("method").and_then(Json::as_str);
                    match (method, message.get("id")) {
                        (Some("exit"), None) => return Ok(self.state == State::Ending),
                        (Some(method), Some(id)) => {
                            let is_late = self.is_out_of_date(method, &message, &queue);
                            self.request(method, id, &message, is_late)?;
                        }
                        (Some(method), None) => {
                            let params = message.get("params").unwrap_or(&Json::Null);
                            if self.state == State::Running {
                                let before = self.answers.packages.changes();
                                self.notice(method, params)?;
                                // Whoever changes a document knows it.
                                if !matches!(
                                    method,
                                    "textDocument/didChange" | "textDocument/didOpen"
                                ) {
                                    self.tell_previews(before)?;
                                }
                            }
                        }
                        // Answers to what the server has asked say nothing that it needs.
                        (None, Some(_))
                            if message.get("result").or(message.get("error")).is_some() => {}
                        // Whoever has sent this can wait for an answer.
                        (None, id) => {
                            let problem = match message {
                                Json::Arr(_) => "messages come one by one, and not in a list",
                                _ => "a message needs a `method`",
                            };
                            let id = id.cloned().unwrap_or(Json::Null);
                            let problem = Problem::Misplaced(problem.into());
                            self.answer(&id, Err(problem))?;
                        }
                    }
                }
            }
            self.note_changes();
            let changes = |event: &Event| match event {
                Event::Message(message) => {
                    let method = message.get("method").and_then(Json::as_str);
                    method == Some("textDocument/didChange")
                }
                _ => false,
            };
            if !queue.iter().any(changes) {
                self.look_first();
            }
        }
    }

    /// Sends a message.
    fn send(&mut self, message: Json) -> io::Result<()> {
        transport::write(&mut self.output, &message)
    }

    /// Tells the client something.
    fn notify(&mut self, method: &str, params: Json) -> io::Result<()> {
        self.send(obj! { "jsonrpc" => "2.0", "method" => method, "params" => params })
    }

    /// Asks the client for something.
    fn ask(&mut self, method: &str, params: Json) -> io::Result<()> {
        self.sent += 1;
        let id = format!("mosaic-{}", self.sent);
        self.send(obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => params })
    }

    // Requests

    /// Whether the document of a request changes with a message that is here already, and the client asks again then.
    fn is_out_of_date(&self, method: &str, request: &Json, queue: &VecDeque<Event>) -> bool {
        let Some(uri) = request.at("params.textDocument.uri") else {
            return false;
        };
        self.answers
            .client
            .retried
            .iter()
            .any(|retried| retried == method)
            && queue.iter().any(|event| match event {
                Event::Message(message) => {
                    message.get("method").and_then(Json::as_str) == Some("textDocument/didChange")
                        && message.at("params.textDocument.uri") == Some(uri)
                }
                _ => false,
            })
    }

    fn request(
        &mut self,
        method: &str,
        id: &Json,
        request: &Json,
        is_late: bool,
    ) -> io::Result<()> {
        let params = request.get("params").unwrap_or(&Json::Null);
        let stop = self.waiting.stop(id);
        let reply = if stop.load(Ordering::Relaxed) {
            Err(Problem::Canceled)
        } else if is_late {
            Err(Problem::Changed)
        } else {
            match (method, self.state) {
                ("initialize", State::New) => Ok(self.initialize(params)),
                ("shutdown", _) => {
                    self.state = State::Ending;
                    Ok(Json::Null)
                }
                (_, State::New) => Err(Problem::TooEarly),
                (_, State::Ending) => Err(Problem::Misplaced("the server is ending".into())),
                ("initialize", _) => Err(Problem::Misplaced("the server is running".into())),
                _ => self.answers.reply(method, params, &stop),
            }
        };
        self.answer(id, reply)
    }

    fn answer(&mut self, id: &Json, reply: Reply) -> io::Result<()> {
        self.waiting.answered(id);
        self.send(answer(id, reply))
    }

    fn initialize(&mut self, params: &Json) -> Json {
        self.answers.client = Client::new(params.get("capabilities").unwrap_or(&Json::Null));
        self.state = State::Running;
        if !self.answers.client.documents_of_server {
            let cache = Loader::default().cache;
            self.answers.packages.library_files =
                Library::in_cache(&cache, env!("CARGO_PKG_VERSION"));
        }
        let folders = params.get("workspaceFolders").and_then(Json::as_arr);
        let folders = folders.unwrap_or_default().iter();
        let mut folders: Vec<&str> = folders
            .filter_map(|folder| folder.get("uri")?.as_str())
            .collect();
        if folders.is_empty() {
            folders.extend(params.get("rootUri").and_then(Json::as_str));
        }
        for folder in folders {
            if let Some(folder) = uri::to_path(folder) {
                self.answers.packages.open_folder(&folder);
            }
        }
        capabilities::server(&self.answers.client)
    }

    // What the client tells

    fn notice(&mut self, method: &str, params: &Json) -> io::Result<()> {
        match method {
            "initialized" => self.watch()?,
            "textDocument/didOpen" => {
                let get = |key: &str| params.get("textDocument")?.get(key);
                let (Some(uri), Some(text)) = (
                    get("uri").and_then(Json::as_str),
                    get("text").and_then(Json::as_str),
                ) else {
                    return Ok(());
                };
                let document = Document {
                    uri: uri.to_owned(),
                    version: get("version").and_then(Json::as_i64).unwrap_or(0),
                    text: text.into(),
                    place: self.place(uri),
                };
                self.answers.packages.open(&document);
                self.answers.documents.insert(uri.to_owned(), document);
                self.tell_of_version(uri)?;
            }
            "textDocument/didChange" => {
                let Ok(uri) = uri_of(params) else {
                    return Ok(());
                };
                let Some(document) = self.answers.documents.get_mut(uri) else {
                    return Ok(());
                };
                let changes = params.get("contentChanges").and_then(Json::as_arr);
                match documents::change(&document.text, changes.unwrap_or_default()) {
                    Ok(text) => document.text = text,
                    Err(problem) => {
                        let message = problem.json();
                        return self.log(&message.to_string());
                    }
                }
                let version = params.at("textDocument.version").and_then(Json::as_i64);
                document.version = version.unwrap_or(document.version + 1);
                self.answers.packages.change(document);
                self.tell_of_version(uri)?;
            }
            "textDocument/didClose" => {
                if let Some(document) = uri_of(params)
                    .ok()
                    .and_then(|uri| self.answers.documents.remove(uri))
                {
                    self.published.close(&document.uri);
                    self.answers.colored.forget(&document.uri);
                    let others: Vec<&Document> = self.answers.documents.values().collect();
                    let gone = self.answers.packages.close(&document, &others);
                    self.forget(gone)?;
                }
            }
            "textDocument/didSave" => self.files_changed(&[uri_of(params).unwrap_or_default()]),
            "workspace/didChangeWatchedFiles" => {
                let changes = params.get("changes").and_then(Json::as_arr);
                let changes = changes.unwrap_or_default().iter();
                let changes: Vec<&str> = changes.filter_map(|c| c.get("uri")?.as_str()).collect();
                self.files_changed(&changes);
            }
            "workspace/didChangeWorkspaceFolders" => {
                let folders = |which: &str| -> Vec<_> {
                    let folders = params.at(which).and_then(Json::as_arr);
                    let folders = folders.unwrap_or_default().iter();
                    folders
                        .filter_map(|folder| uri::to_path(folder.get("uri")?.as_str()?))
                        .collect()
                };
                for folder in folders("event.added") {
                    self.answers.packages.open_folder(&folder);
                }
                for folder in folders("event.removed") {
                    let open: Vec<&Document> = self.answers.documents.values().collect();
                    let gone = self.answers.packages.close_folder(&folder, &open);
                    self.forget(gone)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A new version of a document can have the text that is checked already. Then no check is due that would tell about it.
    fn tell_of_version(&mut self, uri: &str) -> io::Result<()> {
        let packages = &self.answers.packages;
        let document = self.answers.documents.get(uri);
        let number = document.and_then(|document| packages.number_of(document));
        let checked = number.filter(|number| {
            let package = packages.with_number(*number);
            package.is_some_and(|package| package.full().is_some())
        });
        let Some(number) = checked else {
            return Ok(());
        };
        let (documents, client) = (&self.answers.documents, &self.answers.client);
        let messages = (self.published).update(packages, number, documents, client);
        self.publish(messages)
    }

    /// Ends what is going on for packages that are closed, and takes their problems off the screen.
    fn forget(&mut self, gone: Vec<Package>) -> io::Result<()> {
        for package in gone {
            let check = self.checks.remove(&package.number);
            if let Some((_, stop)) = check.and_then(|check| check.running) {
                stop.store(true, Ordering::Relaxed);
            }
            let messages = self.published.forget(package.number);
            self.publish(messages)?;
        }
        Ok(())
    }

    fn place(&self, uri: &str) -> Place {
        if let Some(shown) = self.answers.packages.library_files.shown(uri) {
            let library = mosaic_check::Project::new();
            if let Some(file) = library.find(&shown) {
                return Place::Library(file);
            }
        }
        uri::to_path(uri).map_or(Place::Memory, Place::Disk)
    }

    /// Reads packages again after something has changed on the disk. What editors have open counts more than that.
    fn files_changed(&mut self, uris: &[&str]) {
        let is_new = |uri: &&&str| {
            let document = self.answers.documents.get(**uri);
            // An editor that writes what it has changes nothing.
            document.is_none_or(|document| match &document.place {
                Place::Disk(path) => {
                    std::fs::read(path).is_ok_and(|text| text != document.text.as_bytes())
                }
                _ => false,
            })
        };
        let changed: Vec<_> = uris
            .iter()
            .filter(is_new)
            .filter_map(|u| uri::to_path(u))
            .filter(|path| matters(path))
            .collect();
        for package in self.answers.packages.iter_mut() {
            let folders = package.workspace().map(|w| w.loaded().packages.iter());
            let is_inside = folders.is_some_and(|mut folders| {
                folders.any(|p| p.git.is_none() && changed.iter().any(|c| c.starts_with(&p.folder)))
            });
            if is_inside || package.is_outdated() {
                package.refresh();
                self.fetching.remove(&package.number);
            }
        }
    }

    /// Asks the client to watch the files that matter, if it can't know that by itself.
    fn watch(&mut self) -> io::Result<()> {
        if !self.answers.client.watches_files {
            return Ok(());
        }
        let files = "**/{*.mos,*.mosaic,mosaic.toml,mosaic.lock,languages/*.toml}";
        // When a folder comes, goes, or has another name, editors don't name the files in it.
        let (created, deleted) = (1, 4);
        let folders = Pattern {
            kind: Some(created + deleted),
            ..Pattern::everywhere("**/*")
        };
        self.watch_files("mosaic-files", [&Pattern::everywhere(files), &folders])
    }

    fn watch_files<'g>(
        &mut self,
        id: &str,
        patterns: impl IntoIterator<Item = &'g Pattern>,
    ) -> io::Result<()> {
        let patterns = patterns.into_iter();
        let watchers: Vec<_> = patterns.map(Pattern::watcher).collect();
        let registration = obj! {
            "id" => id,
            "method" => WATCHING,
            "registerOptions" => obj! { "watchers" => watchers },
        };
        self.ask(
            "client/registerCapability",
            obj! { "registrations" => vec![registration] },
        )
    }

    /// Tells panels that files are different, if they are since this number of changes.
    fn tell_previews(&mut self, before: u64) -> io::Result<()> {
        if self.answers.previews.is_empty() || self.answers.packages.changes() == before {
            return Ok(());
        }
        self.notify("mosaic/previewChanged", obj! {})
    }

    /// Lets the client watch the files that `asset` names, when they are other ones than before.
    fn watch_assets(&mut self) -> io::Result<()> {
        if !self.answers.client.watches_files {
            return Ok(());
        }
        let can_be_elsewhere = self.answers.client.watches_elsewhere;
        let patterns = self.answers.packages.iter().flat_map(|package| {
            let folder = package.folder();
            package.seen().iter().map(move |seen| {
                let is_inside = folder.is_none_or(|folder| seen.place().starts_with(folder));
                Pattern::of(seen, can_be_elsewhere && !is_inside)
            })
        });
        let patterns: BTreeSet<Pattern> = patterns.collect();
        if patterns == self.watched {
            return Ok(());
        }
        let id = "mosaic-assets";
        if !self.watched.is_empty() {
            let registration = obj! { "id" => id, "method" => WATCHING };
            // The protocol writes it like that.
            let registrations = obj! { "unregisterations" => vec![registration] };
            self.ask("client/unregisterCapability", registrations)?;
        }
        if !patterns.is_empty() {
            self.watch_files(id, &patterns)?;
        }
        self.watched = patterns;
        Ok(())
    }

    fn log(&mut self, message: &str) -> io::Result<()> {
        self.notify(
            "window/logMessage",
            obj! { "type" => 1, "message" => message },
        )
    }

    // Checking

    /// Looks which packages have changed, and so have to be checked.
    fn note_changes(&mut self) {
        for package in self.answers.packages.iter() {
            let new = || Check {
                changes: package.changes,
                is_due: true,
                running: None,
                first: Arc::default(),
                fresh: Instant::now(),
            };
            let check = self.checks.entry(package.number).or_insert_with(new);
            if check.changes != package.changes {
                check.changes = package.changes;
                check.is_due = true;
            }
        }
    }

    /// Looks at the files that have just changed, which takes less time than checking their packages.
    fn look_first(&mut self) {
        for package in self.answers.packages.iter_mut() {
            let Some(file) = package.take_changed_file() else {
                continue;
            };
            let Some(check) = self.checks.get_mut(&package.number) else {
                continue;
            };
            check.first.store(true, Ordering::Relaxed);
            check.first = Arc::default();
            let job = Job {
                package: package.number,
                changes: package.changes,
                project: package.snapshot(),
                stop: check.first.clone(),
            };
            self.background.look_first(file, job);
        }
    }

    /// Starts the checks that are due.
    fn start_checks(&mut self) {
        let mut missing = Vec::new();
        for package in self.answers.packages.iter_mut() {
            let Some(check) = self.checks.get_mut(&package.number) else {
                continue;
            };
            if !check.is_due {
                continue;
            }
            if let Some((_, stop)) = &check.running {
                if check.fresh.elapsed() > OLD {
                    // It goes on. The next one starts when it is done.
                    continue;
                }
                stop.store(true, Ordering::Relaxed);
            }
            check.is_due = false;
            let stop = Arc::new(AtomicBool::new(false));
            check.running = Some((package.changes, stop.clone()));
            self.background.check(Job {
                package: package.number,
                changes: package.changes,
                project: package.snapshot(),
                stop,
            });
            if package.misses_packages() && self.fetching.insert(package.number) {
                missing.extend(package.folder().map(|f| (package.number, f.to_owned())));
            }
        }
        for (number, folder) in missing {
            let events = self.events.clone();
            // The network can take long, and the editor has something to show without it.
            thread::spawn(move || {
                Loader::default().load(&folder);
                let _ = events.send(Event::Fetched(number));
            });
        }
    }

    /// Tells what is wrong with a file that has just changed.
    fn found_early(&mut self, early: Early) -> io::Result<()> {
        let number = early.package;
        let package = self.answers.packages.numbered(number);
        if !package.is_some_and(|package| package.set_early(early)) {
            return Ok(());
        }
        let messages = self.published.update(
            &self.answers.packages,
            number,
            &self.answers.documents,
            &self.answers.client,
        );
        self.publish(messages)
    }

    /// Takes in the result of a check.
    fn checked(&mut self, done: Done) -> io::Result<()> {
        let Some(package) = self.answers.packages.numbered(done.package) else {
            return Ok(());
        };
        let check = self.checks.get_mut(&done.package);
        if let Some(check) = check {
            check
                .running
                .take_if(|(changes, _)| *changes == done.changes);
            if done.analysis.is_some() {
                check.fresh = Instant::now();
            }
        }
        let Some(analysis) = done.analysis else {
            return Ok(());
        };
        if let Some(old) = package.set_full(done.changes, analysis) {
            self.background.free(old);
        }
        if package.is_outdated() {
            // A file has changed while it was checked.
            package.refresh();
        }
        let is_current = package.full().is_some();
        // An editor asks about a document again when that has changed, but not when another one has.
        let is_other = is_current && std::mem::take(&mut package.is_other);
        let messages = self.published.update(
            &self.answers.packages,
            done.package,
            &self.answers.documents,
            &self.answers.client,
        );
        self.publish(messages)?;
        self.watch_assets()?;
        let documents = self.answers.documents.values();
        let own = documents.filter(|d| self.answers.packages.number_of(d) == Some(done.package));
        if !is_current || !is_other && own.count() < 2 {
            return Ok(());
        }
        if self.answers.client.refresh_tokens {
            self.ask("workspace/semanticTokens/refresh", Json::Null)?;
        }
        if self.answers.client.refresh_hints {
            self.ask("workspace/inlayHint/refresh", Json::Null)?;
        }
        Ok(())
    }

    fn publish(&mut self, messages: Vec<Json>) -> io::Result<()> {
        for message in messages {
            self.notify("textDocument/publishDiagnostics", message)?;
        }
        Ok(())
    }
}

/// Which files the client watches.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Pattern {
    /// The address of the folder that it counts from. Without one, it is for all folders that are open.
    from: Option<String>,
    text: String,
    /// Which changes count, as the protocol numbers them. Without a word, all do.
    kind: Option<i32>,
}

impl Pattern {
    fn everywhere(text: &str) -> Self {
        Self {
            from: None,
            text: text.to_owned(),
            kind: None,
        }
    }

    /// For the changes of a file, or of all files in a folder. Unless it is `elsewhere`, it ends like the path does, so there are few others
    /// that it fits.
    fn of(seen: &Seen, elsewhere: bool) -> Self {
        let place = seen.place();
        if elsewhere {
            let (from, text) = match (place.parent(), place.file_name()) {
                (Some(folder), Some(name)) if !seen.is_folder() => (folder, plain(name)),
                _ => (place, "**".to_owned()),
            };
            return Self {
                from: Some(uri::of_path(from)),
                text,
                kind: None,
            };
        }
        let parts: Vec<_> = place.iter().rev().take(2).collect();
        let mut text = "**".to_owned();
        for part in parts.into_iter().rev() {
            text.push('/');
            text.push_str(&plain(part));
        }
        if seen.is_folder() {
            text.push_str("/**");
        }
        Self::everywhere(&text)
    }

    fn watcher(&self) -> Json {
        let text = self.text.as_str();
        let pattern: Json = match &self.from {
            None => text.into(),
            Some(from) => obj! { "baseUri" => from.as_str(), "pattern" => text },
        };
        match self.kind {
            None => obj! { "globPattern" => pattern },
            Some(kind) => obj! { "globPattern" => pattern, "kind" => kind },
        }
    }
}

/// A name in a pattern. What has a meaning there becomes one character that fits everything.
fn plain(name: &OsStr) -> String {
    let name = name.to_string_lossy();
    let signs = name.chars().map(|c| match c {
        '*' | '?' | '[' | ']' | '{' | '}' | '\\' | '/' => '?',
        c => c,
    });
    signs.collect()
}

/// Whether something that is different on the disk can be a file of a package, or a folder with such files. One that is gone can have been
/// a folder.
fn matters(path: &Path) -> bool {
    match path.extension().and_then(|ending| ending.to_str()) {
        Some("mos" | "mosaic" | "toml" | "lock") => true,
        Some(_) => path.is_dir(),
        None => !path.is_file(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preview_passes_by_what_can_wait() {
        let request = |method: &str, id: i32| obj! { "method" => method, "id" => id };
        let change = || Event::Message(obj! { "method" => "textDocument/didChange" });
        let mut queue: VecDeque<Event> = VecDeque::new();
        queue.push_back(Event::Message(request("textDocument/hover", 1)));
        queue.push_back(Event::Message(request("mosaic/preview", 2)));
        queue.push_back(change());
        queue.push_back(Event::Message(request("mosaic/preview", 3)));
        let mut ids = Vec::new();
        while let Some(event) = next_of(&mut queue) {
            let Event::Message(message) = event else {
                continue;
            };
            ids.push(message.get("id").and_then(Json::as_i64));
        }
        // Not by a change that came first: it would show the text from before.
        assert_eq!(ids, [Some(2), Some(1), None, Some(3)]);
    }
}
