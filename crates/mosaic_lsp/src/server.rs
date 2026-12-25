//! The server: takes messages in the order in which they come, answers them, and checks packages when they have changed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::LOOK_STACK;
use mosaic_check::package::Loader;

use crate::analysis::{Analysis, Background, Done, Found, Job};
use crate::completion::Offered;
use crate::diagnostics::Published;
use crate::documents::{self, Document, Place};
use crate::library::Library;
use crate::packages::{Package, Packages};
use crate::protocol::{Client, Problem, uri as uri_of};
use crate::tokens::Colored;
use crate::{capabilities, requests, transport, uri};

/// When somebody types without a pause, a check that is out of date is finished after all if the last one is older.
const OLD: Duration = Duration::from_millis(1500);

/// When nothing has happened for this long, memory that is only kept for the next moment is given back. Nobody who types waits so long
/// between two letters.
const REST: Duration = Duration::from_millis(300);

/// The most threads that look at files that see a change in another one, and how many files each of them looks at.
const MOST_LOOKING: usize = 4;
const TOGETHER: usize = 8;

/// Something that the server has to do.
pub(crate) enum Event {
    Message(Json),
    /// A message that isn't JSON.
    Broken(String),
    Checked(Done),
    /// Packages from repositories are there now.
    Fetched(u64),
    /// Nothing more can be heard, because the client is gone or for this reason.
    Closed(Option<String>),
}

/// Which requests wait for an answer, and which of them nobody wants any more.
#[derive(Default)]
struct Waiting {
    requests: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Something has come from the client since the server has looked last.
    is_new: AtomicBool,
}

impl Waiting {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        let requests = self.requests.lock();
        requests.unwrap_or_else(PoisonError::into_inner)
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
/// be told apart any more, or nobody hears the answers. It calls `rest` when nothing has happened for a while, which is the time to give
/// memory back to the system.
pub fn serve(
    input: impl BufRead + Send + 'static,
    output: impl Write + Send,
    rest: impl Fn() + Send + 'static,
) -> io::Result<bool> {
    // It checks code, which needs a large stack.
    thread::scope(|scope| {
        thread::Builder::new()
            .name("answering".into())
            .stack_size(LOOK_STACK)
            .spawn_scoped(scope, || start(input, output, rest))?
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

fn start(
    input: impl BufRead + Send + 'static,
    output: impl Write,
    rest: impl Fn() + Send + 'static,
) -> io::Result<bool> {
    let (events, incoming) = channel();
    let waiting = Arc::new(Waiting::default());
    let listener = (events.clone(), waiting.clone());
    thread::Builder::new()
        .name("listening".into())
        .spawn(move || listen(input, &listener.0, &listener.1))?;
    let done = events.clone();
    let done = move |result| done.send(Event::Checked(result)).is_ok();
    let background = Background::start(done, rest);
    let mut server = Server {
        output,
        events,
        waiting,
        background,
        client: Client::default(),
        documents: HashMap::new(),
        packages: Packages::new(Library::Asked),
        published: Published::default(),
        offered: Offered::default(),
        colored: Colored::default(),
        sent: 0,
        state: State::New,
        fetching: HashSet::new(),
        is_resting: false,
    };
    server.run(&incoming)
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
        waiting.is_new.store(true, Ordering::Relaxed);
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

/// What the server knows.
pub(crate) struct Server<W> {
    output: W,
    events: Sender<Event>,
    waiting: Arc<Waiting>,
    background: Background,
    pub client: Client,
    /// Open documents by their addresses.
    pub documents: HashMap<String, Document>,
    pub packages: Packages,
    published: Published,
    /// What completion has offered last.
    pub offered: Offered,
    pub colored: Colored,
    /// How many requests were sent to the client.
    sent: u64,
    state: State,
    /// Packages for which others are being fetched, or were.
    fetching: HashSet<u64>,
    /// Nothing has happened since it gave memory back.
    is_resting: bool,
}

impl<W: Write> Server<W> {
    fn run(&mut self, incoming: &Receiver<Event>) -> io::Result<bool> {
        let mut queue: VecDeque<Event> = VecDeque::new();
        loop {
            self.waiting.is_new.store(false, Ordering::Relaxed);
            queue.extend(incoming.try_iter());
            let event = match queue.pop_front() {
                Some(event) => event,
                None => {
                    for package in self.packages.iter_mut() {
                        self.background.free(package.take_old());
                    }
                    self.start_checks();
                    if self.look_first()? {
                        continue;
                    }
                    match self.wait(incoming) {
                        Some(event) => event,
                        None => return Ok(false),
                    }
                }
            };
            self.is_resting = false;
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
                Event::Fetched(number) => {
                    if let Some(package) = self.packages.numbered(number) {
                        package.refresh();
                    }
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
                                self.notice(method, params)?;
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
                            self.answer(&id, "error", problem.json())?;
                        }
                    }
                }
            }
        }
    }

    /// Waits for something to do. `None` if nothing can come any more.
    fn wait(&mut self, incoming: &Receiver<Event>) -> Option<Event> {
        let is_checking = self
            .packages
            .iter()
            .any(|package| package.running.is_some());
        if !is_checking && !self.is_resting {
            match incoming.recv_timeout(REST) {
                Err(RecvTimeoutError::Timeout) => {
                    self.is_resting = true;
                    self.offered.rest();
                    self.background.rest();
                }
                other => return other.ok(),
            }
        }
        incoming.recv().ok()
    }

    /// Sends a message.
    fn send(&mut self, message: Json) -> io::Result<()> {
        transport::write(&mut self.output, &message)
    }

    /// Tells the client something.
    pub fn notify(&mut self, method: &str, params: Json) -> io::Result<()> {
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
        self.client.retried.iter().any(|retried| retried == method)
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
                (_, State::New) => {
                    let error = obj! { "code" => -32002, "message" => "`initialize` comes first" };
                    return self.answer(id, "error", error);
                }
                (_, State::Ending) => Err(Problem::Misplaced("the server is ending".into())),
                ("initialize", _) => Err(Problem::Misplaced("the server is running".into())),
                _ => requests::reply(self, method, params, &stop),
            }
        };
        match reply {
            Ok(result) => self.answer(id, "result", result),
            Err(problem) => self.answer(id, "error", problem.json()),
        }
    }

    fn answer(&mut self, id: &Json, key: &str, value: Json) -> io::Result<()> {
        self.waiting.answered(id);
        self.send(obj! { "jsonrpc" => "2.0", "id" => id.clone(), key => value })
    }

    fn initialize(&mut self, params: &Json) -> Json {
        self.client = Client::new(params.get("capabilities").unwrap_or(&Json::Null));
        self.state = State::Running;
        if !self.client.documents_of_server {
            let cache = Loader::default().cache;
            self.packages.library_files = Library::in_cache(&cache, env!("CARGO_PKG_VERSION"));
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
                self.packages.open_folder(&folder);
            }
        }
        capabilities::server(&self.client)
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
                self.packages.open(&document);
                self.documents.insert(uri.to_owned(), document);
            }
            "textDocument/didChange" => {
                let Ok(uri) = uri_of(params) else {
                    return Ok(());
                };
                let Some(document) = self.documents.get_mut(uri) else {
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
                self.packages.change(document);
                // Nothing is checked when the text is the same, but this version hears about it too.
                if let Some(number) = self.packages.number_of(document)
                    && let Some(package) = self.packages.with_number(number)
                    && package.full().is_some()
                {
                    return self.say(number);
                }
            }
            "textDocument/didClose" => {
                if let Some(document) = uri_of(params)
                    .ok()
                    .and_then(|uri| self.documents.remove(uri))
                {
                    self.published.close(&document.uri);
                    self.colored.forget(&document.uri);
                    let others: Vec<&Document> = self.documents.values().collect();
                    let gone = self.packages.close(&document, &others);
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
                    self.packages.open_folder(&folder);
                }
                for folder in folders("event.removed") {
                    let open: Vec<&Document> = self.documents.values().collect();
                    let gone = self.packages.close_folder(&folder, &open);
                    self.forget(gone)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Ends what is going on for packages that are closed, and takes their problems off the screen.
    fn forget(&mut self, gone: Vec<Package>) -> io::Result<()> {
        for package in gone {
            if let Some((_, stop)) = &package.running {
                stop.store(true, Ordering::Relaxed);
            }
            let messages = self.published.forget(package.number);
            self.publish(messages)?;
        }
        Ok(())
    }

    fn place(&self, uri: &str) -> Place {
        if let Some(shown) = self.packages.library_files.shown(uri) {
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
            let document = self.documents.get(**uri);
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
            .collect();
        if changed.is_empty() {
            return;
        }
        for package in self.packages.iter_mut() {
            let folders = package.workspace().map(|w| w.loaded().packages.iter());
            let is_inside = folders.is_some_and(|mut folders| {
                folders.any(|p| p.git.is_none() && changed.iter().any(|c| c.starts_with(&p.folder)))
            });
            if is_inside {
                package.refresh();
                self.fetching.remove(&package.number);
            }
        }
    }

    /// Asks the client to watch the files that matter, if it can't know that by itself.
    fn watch(&mut self) -> io::Result<()> {
        if !self.client.watches_files {
            return Ok(());
        }
        let files = "**/{*.mos,*.mosaic,mosaic.toml,mosaic.lock,languages/*.toml}";
        let watchers = obj! {
            "watchers" => vec![obj! { "globPattern" => files }],
        };
        let registration = obj! {
            "id" => "mosaic-files",
            "method" => "workspace/didChangeWatchedFiles",
            "registerOptions" => watchers,
        };
        self.ask(
            "client/registerCapability",
            obj! { "registrations" => vec![registration] },
        )
    }

    fn log(&mut self, message: &str) -> io::Result<()> {
        self.notify(
            "window/logMessage",
            obj! { "type" => 1, "message" => message },
        )
    }

    // Checking

    /// Starts the checks that are due.
    fn start_checks(&mut self) {
        let mut missing = Vec::new();
        for package in self.packages.iter_mut().filter(|p| p.is_due) {
            if let Some((_, stop)) = &package.running {
                if package.fresh.elapsed() > OLD {
                    // It goes on. The next one starts when it is done.
                    continue;
                }
                stop.store(true, Ordering::Relaxed);
            }
            package.is_due = false;
            let stop = Arc::new(AtomicBool::new(false));
            package.running = Some((package.changes, stop.clone()));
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

    /// Looks at a file that has changed, or says what is wrong with it, so that nobody has to wait for everything else. Gives whether there
    /// was something to do. When something new comes in between, that is more urgent.
    fn look_first(&mut self) -> io::Result<bool> {
        let unsaid = self
            .packages
            .iter_mut()
            .find_map(|package| Some((package.next_unsaid()?, package)));
        let Some((file, package)) = unsaid else {
            return self.look_at_users();
        };
        let is_new = &self.waiting.is_new;
        if let Ok(near) = package.near(file, is_new)
            && !is_new.load(Ordering::Relaxed)
        {
            package.say_first(file, &near);
            let number = package.number;
            self.say(number)?;
        }
        Ok(true)
    }

    /// Looks at a few files that see a change in another one. What is wrong in all others comes with the check of everything. Gives whether
    /// there was something to do.
    fn look_at_users(&mut self) -> io::Result<bool> {
        // One is for the check of everything.
        let threads = thread::available_parallelism().map_or(1, usize::from) - 1;
        let mut packages = self.packages.iter_mut();
        let found = packages.find(|package| !package.users().is_empty());
        let Some(package) = found.filter(|_| threads > 1) else {
            return Ok(false);
        };
        let project = package.snapshot();
        let users = package.users().chunks(TOGETHER);
        let users: Vec<_> = users.take(threads.min(MOST_LOOKING)).collect();
        let is_new = &self.waiting.is_new;
        let early = thread::scope(|scope| {
            let looks = users.iter().map(|group| {
                let look = || Analysis::early(&project, group, is_new);
                let thread = thread::Builder::new().name("looking".into());
                thread.stack_size(LOOK_STACK).spawn_scoped(scope, look)
            });
            let looks = looks.collect::<io::Result<Vec<_>>>()?;
            let said = looks.into_iter().map(|look| match look.join() {
                Ok(early) => early,
                Err(panic) => std::panic::resume_unwind(panic),
            });
            io::Result::Ok(said.collect::<Option<Vec<_>>>())
        })?;
        if let Some(early) = early {
            let users = users.concat();
            package.say_users(&users, &project, &early.concat());
            let number = package.number;
            self.say(number)?;
        }
        Ok(true)
    }

    /// Tells the client what is known now of a package, where that is different.
    fn say(&mut self, package: u64) -> io::Result<()> {
        let messages =
            self.published
                .update(&self.packages, package, &self.documents, &self.client);
        self.publish(messages)
    }

    /// Takes in the result of a check.
    fn checked(&mut self, done: Done) -> io::Result<()> {
        let Some(package) = self.packages.numbered(done.package) else {
            return Ok(());
        };
        if let Found::Early(project, diagnostics) = done.found {
            return match package.set_early(done.changes, project, diagnostics) {
                true => self.say(done.package),
                false => Ok(()),
            };
        }
        if package
            .running
            .as_ref()
            .is_some_and(|(c, _)| *c == done.changes)
        {
            package.running = None;
        }
        let Found::Everything(analysis) = done.found else {
            return Ok(());
        };
        if !package.set_full(done.changes, analysis) {
            return Ok(());
        }
        let is_current = package.full().is_some();
        // An editor asks about a document again when that has changed, but not when another one has.
        let is_other = is_current && std::mem::take(&mut package.is_other);
        self.say(done.package)?;
        let documents = self.documents.values();
        let own = documents.filter(|d| self.packages.number_of(d) == Some(done.package));
        if !is_current || !is_other && own.count() < 2 {
            return Ok(());
        }
        if self.client.refresh_tokens {
            self.ask("workspace/semanticTokens/refresh", Json::Null)?;
        }
        if self.client.refresh_hints {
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
