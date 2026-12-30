//! A program for the command line: `mosaic run lines.mos -- --most 20`. It has the streams of the command itself, so it can stand in a pipe, and the
//! command ends with its code. It runs once, as the finished program does, so a change of its files is for the next time.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use mosaic_interp::platform::{
    Answer, OperationId, PadAxes, Platform, Request, StorageProblem, TapeCall,
};
use mosaic_interp::tools::{Session, Setup};
use mosaic_interp::value::Image;
use mosaic_interp::{Options, Str, Trap};
use mosaic_scene::{ImageRef, Picture};
use mosaic_text::{Cells, FontDb};
use mosaic_tools::run::system::{Desk, System, Wish};
use mosaic_tools::{Exit, Failure};
use mosaic_tui::{CELL_HEIGHT, CELL_WIDTH, Waker};

use crate::source::{self, Bell, Loaded, News, Source};
use crate::streams::{self, Input, Output};
use crate::world::{self, Place};
use crate::{Show, prompt};

/// The case of the library's `Fact` that is about the terminal and not about the streams.
const CAN_SHOW: u32 = 4;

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
    let now = mosaic_tui::now;
    let (sender, wakes) = channel();
    let bell = Bell::default();
    let waker = Arc::new(Mutex::new(None::<Waker>));
    let at_prompt = waker.clone();
    let _ = bell.set(Box::new(move || {
        sender.send(()).unwrap_or_default();
        let waker = at_prompt.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(waker) = &*waker {
            waker.wake();
        }
    }));
    // Whoever ends it also ends what is shown.
    let at_end = bell.clone();
    streams::listen(move || source::ring(&at_end));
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
    let mut program = Program::start(loaded, show, bell, waker, given)?;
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
        let asked = program.streams.borrow().asked;
        if let Some(asked) = asked {
            program.streams.borrow_mut().held = Some(Vec::new());
            let is_shown = prompt::show(&mut program, show, asked);
            program.streams.borrow_mut().shown(asked, is_shown);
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

pub(crate) struct Program {
    pub session: Session,
    pub desk: Desk,
    pub streams: Rc<RefCell<Streams>>,
    /// Whether the terminal joins emoji.
    pub joins: Rc<Cell<bool>>,
    /// Wakes what is shown below the prompt, while there is something.
    waker: Arc<Mutex<Option<Waker>>>,
    sources: mosaic_base::SourceMap,
    missing: Vec<(String, String)>,
}

impl Program {
    fn start(
        loaded: Loaded,
        show: &Show,
        bell: Bell,
        waker: Arc<Mutex<Option<Waker>>>,
        given: Vec<Str>,
    ) -> Result<Self, Failure> {
        let desk = Desk::new(loaded.assets);
        let place = Place {
            name: std::env::consts::OS,
            language: show.language(&mosaic_tui::language()),
            // Whoever writes a path in a terminal means it from where they are.
            files_in: Some(std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))),
            is_silent: false,
            shows_messages: false,
            bell: bell.clone(),
        };
        let system = place.system(&loaded.program, loaded.data, desk.clone());
        let streams = Rc::new(RefCell::new(Streams {
            output: Output::new(),
            code: None,
            asked: None,
            held: None,
            answered: None,
        }));
        let platform = AtPrompt {
            system,
            given,
            streams: streams.clone(),
            input: Reading::new(bell, streams.clone()),
        };
        let setup = Setup {
            services: loaded.services,
            ..Setup::default()
        };
        let sources = loaded.sources.clone();
        let joins = Rc::new(Cell::new(false));
        let for_fonts = joins.clone();
        let options = Options {
            places: Some(Rc::new(move |span| sources.locate(span))),
            // For what it shows below the prompt.
            fonts: Rc::new(move || {
                FontDb::cells(Cells {
                    width: CELL_WIDTH,
                    height: CELL_HEIGHT,
                    joins: for_fonts.get(),
                })
            }),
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
            joins,
            waker,
            sources: loaded.sources,
            missing: loaded.missing,
        })
    }

    /// Lets it go on with what has come, and does what it wants from the system.
    fn pass(&mut self, now: f64) {
        self.go_on(now);
        self.settle();
    }

    /// Lets it go on with what has come.
    pub fn go_on(&mut self, now: f64) {
        let runtime = self.session.runtime();
        while let Some((id, answer)) = runtime.platform().finished() {
            // Each has a time of its own: many in a row can take seconds, and nobody has looked at the clock while the program waited.
            runtime.pass_time(mosaic_tui::now());
            runtime.finished(id, answer);
        }
        runtime.wake(now);
    }

    /// What wakes it besides, while something is shown.
    pub fn wakes(&self, waker: Option<Waker>) {
        *self.waker.lock().unwrap_or_else(PoisonError::into_inner) = waker;
    }

    /// Whether it has given its code, or can't go on.
    pub fn has_ended(&self) -> bool {
        let is_told = streams::ended_by().or(self.streams.borrow().code).is_some();
        is_told || self.session.stopped().is_some()
    }

    fn settle(&mut self) {
        for wish in self.desk.wishes() {
            let runtime = self.session.runtime();
            match wish {
                Wish::Title(..)
                | Wish::Window(_)
                | Wish::Close(_)
                | Wish::Copy(_)
                | Wish::Sleep(_)
                | Wish::Message(_)
                | Wish::TakeBack(_)
                | Wish::Tap(_) => {}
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
pub(crate) struct Streams {
    output: Output,
    /// What the program has ended with.
    code: Option<u8>,
    /// Who waits for something to be shown below the prompt, until it has its answer.
    pub asked: Option<OperationId>,
    /// What was written while something is shown there, and whether it is a complaint. It comes after it.
    held: Option<Vec<(String, bool)>>,
    /// Who has waited, and whether it was shown.
    answered: Option<(OperationId, bool)>,
}

impl Streams {
    fn put(&mut self, text: &str, is_complaint: bool) {
        match &mut self.held {
            Some(held) => held.push((text.to_owned(), is_complaint)),
            None => self.output.put(text, is_complaint),
        }
    }

    /// Nothing is shown any more.
    fn shown(&mut self, asked: OperationId, is_shown: bool) {
        for (text, is_complaint) in self.held.take().unwrap_or_default() {
            self.output.put(&text, is_complaint);
        }
        // Another one may have asked already.
        self.asked.take_if(|now| *now == asked);
        self.answered = Some((asked, is_shown));
    }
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
    streams: Rc<RefCell<Streams>>,
}

impl Reading {
    fn new(bell: Bell, streams: Rc<RefCell<Streams>>) -> Self {
        let (sender, parts) = channel();
        Self {
            input: Arc::default(),
            sender,
            parts,
            bell,
            waiting: VecDeque::new(),
            is_under_way: false,
            unread: None,
            streams,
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
        // Somebody types for what is shown.
        if self.streams.borrow().held.is_some() && prompt::has_keys() {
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
        if !self.is_under_way && self.unread.is_none() {
            // It had to wait for something else.
            self.go_on();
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

    fn secret(&mut self, bytes: usize) -> Option<String> {
        self.system.secret(bytes)
    }

    fn open_door(&mut self, path: &str, language: &str, text: &str) -> Option<u16> {
        self.system.open_door(path, language, text)
    }

    fn close_door(&mut self, port: i32) {
        self.system.close_door(port);
    }

    fn start(&mut self, id: OperationId, request: Request) -> Result<(), Trap> {
        if request == Request::ReadInput {
            self.input.start(id);
            return Ok(());
        }
        if request == Request::ShowAtPrompt {
            let mut streams = self.streams.borrow_mut();
            streams.asked = Some(id);
            return Ok(());
        }
        self.system.start(id, request)
    }

    fn finished(&mut self) -> Option<(OperationId, Answer)> {
        let answered = self.streams.borrow_mut().answered.take();
        if let Some((id, is_shown)) = answered {
            return Some((id, Answer::Agreed(is_shown)));
        }
        self.input.finished().or_else(|| self.system.finished())
    }

    fn cancel(&mut self, id: OperationId) {
        // What is read for it is for the next one.
        self.input.waiting.retain(|waiting| *waiting != id);
        self.streams
            .borrow_mut()
            .asked
            .take_if(|asked| *asked == id);
        self.system.cancel(id);
    }

    fn tape(&mut self, call: TapeCall) {
        self.system.tape(call);
    }

    fn close_socket(&mut self, line: i32) {
        self.system.close_socket(line);
    }

    fn close_http(&mut self, line: i32) {
        self.system.close_http(line);
    }

    fn pad_axes(&mut self, pad: i32) -> PadAxes {
        self.system.pad_axes(pad)
    }

    fn rumble(&mut self, pad: i32, strong: f64, weak: f64, time: f64) {
        self.system.rumble(pad, strong, weak, time);
    }

    fn http_left(&mut self, line: i32) -> i32 {
        self.system.http_left(line)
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

    fn withdraw(&mut self, id: &str) {
        self.system.withdraw(id);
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
        streams.put(&format!("{line}\n"), true);
    }

    fn arguments(&self) -> Vec<Str> {
        self.given.clone()
    }

    fn is_so(&self, fact: u32) -> bool {
        match fact {
            CAN_SHOW => mosaic_tui::can_ask(),
            _ => streams::fact(fact),
        }
    }

    fn write(&mut self, text: &str, is_complaint: bool) {
        self.streams.borrow_mut().put(text, is_complaint);
    }

    fn finish(&mut self, code: u8) {
        self.streams.borrow_mut().code.get_or_insert(code);
    }

    fn leave_prompt(&mut self) {
        self.streams.borrow_mut().asked = None;
    }

    fn picture(&mut self, image: ImageRef, source: &Image) -> Option<Picture> {
        self.system.picture(image, source)
    }
}
