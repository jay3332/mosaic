//! For the systems that call the program, instead of the program asking them what happened.
//!
//! Such a call can come at any time, even while the program is running, because it asked the system for something. So what happens is put into a
//! queue, and the program hears of it as soon as it isn't running. Everything is on the main thread.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use crate::app::App;
use crate::event::{Event, Notice};
use crate::options::WindowId;
use crate::shell::{Backend, Shell};

/// What the program has to hear.
pub(crate) enum Item {
    Event(WindowId, Event),
    Notice(Notice),
    /// Its timer is due, or another thread woke it.
    Wake,
}

struct Program {
    app: Box<dyn App>,
    shell: Shell,
}

thread_local! {
    /// Not there while it runs, and before the start and after the end.
    static PROGRAM: RefCell<Option<Program>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Item>> = const { RefCell::new(VecDeque::new()) };
    static ENDED: Cell<bool> = const { Cell::new(false) };
}

/// Starts the program.
pub(crate) fn start(app: Box<dyn App>, shell: Shell) {
    ENDED.set(false);
    PROGRAM.set(Some(Program { app, shell }));
    with(|app, shell| app.start(shell));
}

/// Ends the program: it hears of nothing anymore.
#[cfg_attr(not(windows), allow(dead_code))] // Elsewhere the process ends.
pub(crate) fn end() {
    ENDED.set(true);
    QUEUE.take().clear();
    drop(PROGRAM.take());
}

/// Tells the program something, now or when it is done with what it does.
pub(crate) fn post(item: Item) {
    queue(item);
    drain();
}

/// Tells the program something with the next [`drain`].
pub(crate) fn queue(item: Item) {
    if !ENDED.get() {
        QUEUE.with_borrow_mut(|q| q.push_back(item));
    }
}

/// Calls the program, and then tells it what happened meanwhile. None while it is running already.
pub(crate) fn with<R>(call: impl FnOnce(&mut dyn App, &mut Shell) -> R) -> Option<R> {
    let result = peek(call);
    if result.is_some() {
        drain();
    }
    result
}

/// Calls the program, but leaves what happened meanwhile for later. None while it is running already.
pub(crate) fn peek<R>(call: impl FnOnce(&mut dyn App, &mut Shell) -> R) -> Option<R> {
    /// Puts the program back, also after a panic that somebody catches.
    struct Running(Option<Program>);
    impl Drop for Running {
        fn drop(&mut self) {
            if !ENDED.get() {
                PROGRAM.set(self.0.take());
            }
        }
    }
    let mut running = Running(Some(PROGRAM.take()?));
    let program = running.0.as_mut()?;
    Some(call(&mut *program.app, &mut program.shell))
}

/// Delivers what has queued up, unless the program is running: then the call that runs it does this at its end.
pub(crate) fn drain() {
    while let Some(mut program) = PROGRAM.take() {
        let item = QUEUE.with_borrow_mut(VecDeque::pop_front);
        let done = item.is_none();
        if let Some(item) = item {
            deliver(&mut program, item);
        }
        if ENDED.get() {
            return;
        }
        PROGRAM.set(Some(program));
        if done {
            return;
        }
    }
}

fn deliver(program: &mut Program, item: Item) {
    let Program { app, shell } = program;
    match item {
        // Events of a window that was closed meanwhile.
        Item::Event(window, _) if shell.backend.metrics(window).is_none() => {}
        Item::Event(window, event) => app.event(shell, window, event),
        Item::Notice(notice) => app.notice(shell, notice),
        Item::Wake => app.wake(shell),
    }
}
