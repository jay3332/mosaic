//! A program for the command line: `mosaic run lines.mos -- --most 20`. It has the streams of the command itself, so it can stand in a pipe, and the
//! command ends with its code. It runs once, as the finished program does, so a change of its files is for the next time.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_interp::platform::{Answer, OperationId, Platform, Request, StorageProblem};
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::value::Image;
use mosaic_interp::{Options, Str, Trap};
use mosaic_scene::{ImageRef, Picture};
use mosaic_text::FontDb;
use mosaic_tools::run::system::{Desk, System, Wish};
use mosaic_tools::{Exit, Failure};

use crate::Show;
use crate::source::{self, Bell, Loaded, News, Source};
use crate::streams::{self, Input, Output};
use crate::world::{self, Place};

/// What a program may use of the stack, and what its thread has: enough for the deepest of programs.
const STACK_LIMIT: usize = 32 << 20;
const STACK: usize = 64 << 20;

/// ms from one picture to the next, for what waits for one although there are none.
const FRAME: f64 = 1000.0 / 60.0;

/// Runs a program until it has given its code, or somebody ends it.
pub fn run(show: Show, source: Source) -> Result<Exit, Failure> {
    let thread = thread::Builder::new()
        .name("program".into())
        .stack_size(STACK);
    let running = thread.spawn(move || run_here(&show, source));
    let running =
        running.map_err(|why| Failure::tool(format!("the program can't start: {why}")))?;
    // Panics were told already.
    running
        .join()
        .unwrap_or_else(|why| std::panic::resume_unwind(why))
}

fn run_here(show: &Show, source: Source) -> Result<Exit, Failure> {
    let name = source.workspace.name();
    let (news, _, _) = source::load(source, false);
    let loaded = match news.recv() {
        Ok(News::Program(loaded)) => *loaded,
        // Its mistakes were told.
        _ => return Ok(Exit::Problem),
    };
    let start = Instant::now();
    let now = || start.elapsed().as_secs_f64() * 1000.0;
    let (sender, wakes) = channel();
    let bell = Bell::default();
    let ring = sender.clone();
    let _ = bell.set(Box::new(move || ring.send(()).unwrap_or_default()));
    streams::listen(move || sender.send(()).unwrap_or_default());
    let name = if name.is_empty() {
        loaded
            .program
            .app
            .as_ref()
            .map_or(String::new(), |app| app.name.to_string())
    } else {
        name
    };
    let given = std::iter::once(name).chain(show.run.arguments.iter().cloned());
    let given = given.map(|word| Str::new(&word)).collect();
    let mut program = Program::start(loaded, show, bell, given)?;
    let mut last_frame = 0.0;
    loop {
        program.pass(now());
        if let Some(code) = program.end() {
            return Ok(code);
        }
        // Nothing waits in here while the program does.
        program.streams.borrow_mut().output.flush();
        if streams::ended_by().is_some() {
            continue;
        }
        let runtime = program.session.runtime();
        let frame = runtime.waits_for_frame().then_some(last_frame + FRAME);
        if let Some(at) = frame
            && at <= now()
        {
            last_frame = now();
            let window = program.session.window();
            program.session.runtime().frame(window, last_frame);
            continue;
        }
        let next = runtime.wake_without_frame_at();
        let waited = match next.into_iter().chain(frame).reduce(f64::min) {
            Some(at) => {
                let ms = (at - now()).clamp(0.0, 3_600_000.0);
                wakes.recv_timeout(Duration::from_secs_f64(ms / 1000.0))
            }
            None => wakes.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if waited == Err(RecvTimeoutError::Disconnected) {
            return Ok(Exit::Failure);
        }
    }
}

struct Program {
    session: Session,
    desk: Desk,
    streams: Rc<RefCell<Streams>>,
    sources: mosaic_base::SourceMap,
    missing: Vec<(String, String)>,
}

impl Program {
    fn start(loaded: Loaded, show: &Show, bell: Bell, given: Vec<Str>) -> Result<Self, Failure> {
        let desk = Desk::new(loaded.assets);
        let place = Place {
            name: std::env::consts::OS,
            language: show.language(&mosaic_tui::language()),
            // Whoever writes a path in a terminal means it from where they are.
            files_in: Some(std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
            bell: bell.clone(),
        };
        let system = place.system(&loaded.program, loaded.data, desk.clone());
        let streams = Rc::new(RefCell::new(Streams {
            output: Output::new(),
            code: None,
        }));
        let platform = AtPrompt {
            system,
            given,
            streams: streams.clone(),
            input: Reading::new(bell),
        };
        let setup = Setup {
            services: loaded.services,
            ..Setup::default()
        };
        let sources = loaded.sources.clone();
        let options = Options {
            places: Some(Rc::new(move |span| sources.locate(span))),
            // It shows nothing.
            fonts: Rc::new(FontDb::new),
            stack_limit: STACK_LIMIT,
            is_live: true,
            ..Options::default()
        };
        let program = Rc::new(loaded.program);
        let session = Session::start(program, Box::new(platform), setup, options)
            .map_err(|wrong| Failure::usage(wrong.to_string()))?;
        Ok(Self {
            session,
            desk,
            streams,
            sources: loaded.sources,
            missing: loaded.missing,
        })
    }

    /// Lets it go on with what has come, and does what it wants from the system.
    fn pass(&mut self, now: f64) {
        let runtime = self.session.runtime();
        while let Some((id, answer)) = runtime.platform().finished() {
            runtime.finished(id, answer);
        }
        runtime.wake(now);
        self.settle();
    }

    fn settle(&mut self) {
        for wish in self.desk.wishes() {
            let runtime = self.session.runtime();
            match wish {
                Wish::Title(..) | Wish::Close(_) | Wish::Copy(_) => {}
                Wish::Open(url) => drop(mosaic_tui::open_url(&url)),
                Wish::Paste(id) => runtime.finished(id, Answer::Text(None)),
                Wish::Ask(id, request) => runtime.finished(id, world::refused(&request)),
            }
        }
    }

    /// The code, if it has given one, or nobody wants it to go on.
    fn end(&mut self) -> Option<Exit> {
        if let Some(trap) = self.session.stopped() {
            self.streams.borrow_mut().output.flush();
            source::stop(&self.sources, trap, &self.missing, false);
            return Some(Exit::Problem);
        }
        let code = streams::ended_by().or(self.streams.borrow().code)?;
        // What it does with `defer` may still write.
        self.session.runtime().end();
        self.settle();
        if let Some(trap) = self.session.stopped() {
            source::stop(&self.sources, trap, &self.missing, false);
            return Some(Exit::Problem);
        }
        self.streams.borrow_mut().output.flush();
        Some(Exit::Program(streams::ended_by().unwrap_or(code)))
    }
}

/// What the program and whoever runs it both have.
struct Streams {
    output: Output,
    /// What the program has ended with.
    code: Option<u8>,
}

/// Reads the input on a thread of its own, one part at a time.
struct Reading {
    input: Arc<Mutex<Input>>,
    sender: Sender<Option<String>>,
    parts: Receiver<Option<String>>,
    bell: Bell,
    /// Who waits for a part, the first one first.
    waiting: VecDeque<OperationId>,
    is_under_way: bool,
    /// What came when nobody waited any more. The next one gets it.
    unread: Option<Option<String>>,
}

impl Reading {
    fn new(bell: Bell) -> Self {
        let (sender, parts) = channel();
        Self {
            input: Arc::default(),
            sender,
            parts,
            bell,
            waiting: VecDeque::new(),
            is_under_way: false,
            unread: None,
        }
    }

    fn start(&mut self, id: OperationId) {
        self.waiting.push_back(id);
        self.go_on();
    }

    /// Reads the next part, if somebody waits for it.
    fn go_on(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        if self.is_under_way || self.unread.is_some() {
            source::ring(&self.bell);
            return;
        }
        self.is_under_way = true;
        let (input, sender, bell) = (self.input.clone(), self.sender.clone(), self.bell.clone());
        thread::spawn(move || {
            let part = input.lock().unwrap_or_else(PoisonError::into_inner).next();
            if sender.send(part).is_ok() {
                source::ring(&bell);
            }
        });
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        if let Ok(part) = self.parts.try_recv() {
            self.is_under_way = false;
            self.unread = Some(part);
        }
        if self.waiting.is_empty() {
            return None;
        }
        let part = self.unread.take()?;
        let id = self.waiting.pop_front()?;
        self.go_on();
        Some((id, Answer::Text(part.map(|text| Str::new(&text)))))
    }
}

/// This computer with a command line.
struct AtPrompt {
    system: System,
    given: Vec<Str>,
    streams: Rc<RefCell<Streams>>,
    input: Reading,
}

impl Platform for AtPrompt {
    fn epoch(&self) -> f64 {
        self.system.epoch()
    }

    fn utc_offset(&self, at: f64) -> f64 {
        self.system.utc_offset(at)
    }

    fn random(&mut self) -> f64 {
        self.system.random()
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if request == Request::ReadInput {
            self.input.start(id);
            return Ok(());
        }
        self.system.start(id, request)
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        self.input.finished().or_else(|| self.system.finished())
    }

    fn cancel(&mut self, id: OperationId) {
        // What is read for it is for the next one.
        self.input.waiting.retain(|waiting| *waiting != id);
        self.system.cancel(id);
    }

    fn stored(&mut self, key: &str) -> Option<Str> {
        self.system.stored(key)
    }

    fn store(&mut self, key: &str, value: Option<&Str>) {
        self.system.store(key, value);
    }

    fn storage_problem(&self) -> Option<StorageProblem> {
        self.system.storage_problem()
    }

    /// Nobody keeps a clipboard for a program that ends a moment later.
    fn copy_text(&mut self, _: &str) -> bool {
        false
    }

    fn open_url(&mut self, url: &str) {
        self.system.open_url(url);
    }

    fn name(&self) -> &str {
        self.system.name()
    }

    fn language(&self) -> &str {
        self.system.language()
    }

    fn print(&mut self, line: &str) {
        // What somebody prints to look for a mistake isn't a part of the output.
        let mut streams = self.streams.borrow_mut();
        streams.output.put(&format!("{line}\n"), true);
    }

    fn arguments(&self) -> Vec<Str> {
        self.given.clone()
    }

    fn is_so(&self, fact: u32) -> bool {
        streams::fact(fact)
    }

    fn write(&mut self, text: &str, is_complaint: bool) {
        self.streams.borrow_mut().output.put(text, is_complaint);
    }

    fn finish(&mut self, code: u8) {
        self.streams.borrow_mut().code.get_or_insert(code);
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        self.system.picture(image, source)
    }
}
