//! The side of a program: it lets tools in, and gets their questions one after the other.
//!
//! One thread waits for tools and sleeps until one comes. Each tool then has a thread, which writes and reads for it, so the program itself
//! only makes the answer. As long as no tool is there, nothing of this costs any time.

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use mosaic_base::json::Json;

use crate::numbers;
use crate::patience::Patience;
use crate::place::{Listener, Places, Stream};
use crate::wire;
use crate::words::{Hello, Lost, Moment, Question, WORDS};

/// How many tools can use a program at once.
const MOST: usize = 8;
/// What a thread for a tool needs. It holds no answer on its stack.
const STACK: usize = 256 << 10;
/// How long somebody may be there without a word. It takes the place of a tool.
const SILENCE: Duration = Duration::from_secs(60);

/// Where a program lets tools in. They can't find it any more when this is gone.
pub struct Door {
    hello: Hello,
    listener: Arc<Listener>,
    shared: Arc<Shared>,
}

struct Shared {
    state: Mutex<State>,
    /// Tells the program that there is something to do.
    wake: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct State {
    /// Questions that the program hasn't begun with, the oldest first.
    open: VecDeque<Open>,
    /// Lines to all tools, by the number of their threads.
    lines: Vec<(u64, Stream)>,
    /// Threads of tools that have asked something.
    asking: Vec<u64>,
    /// The number for the next thread, and that of the next question.
    next: u64,
    is_over: bool,
}

struct Open {
    number: u64,
    question: Question,
    to: Sender<News>,
}

/// What the thread of a tool hears from the program.
enum News {
    Begun,
    Answer(Box<Result<Moment, Lost>>),
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        // Nothing is ever left half done in it.
        self.state
            .lock()
            .unwrap_or_else(|broken| broken.into_inner())
    }
}

impl Door {
    /// Lets tools in from now on. The program gets its number, which is in [`hello`](Self::hello) then. `wake` is called in other threads
    /// each time there may be something to do: a question for [`next`](Self::next), or [`is_used`](Self::is_used) is different.
    ///
    /// # Errors
    /// When there is no folder in which tools could find it. The program runs just as well without.
    pub fn open(
        places: &Places,
        hello: Hello,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let mut hello = Hello {
            words: WORDS,
            ..hello
        };
        let listener = Arc::new(numbers::listen(places, &mut hello)?);
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            wake: Box::new(wake),
        });
        let door = Self {
            hello,
            listener,
            shared,
        };
        let (listener, shared) = (door.listener.clone(), door.shared.clone());
        let hello = door.hello.json();
        let thread = thread::Builder::new().name("door".into());
        thread.stack_size(STACK).spawn(move || {
            while let Some(line) = wait_for_tool(&listener) {
                let (shared, hello) = (shared.clone(), hello.clone());
                let thread = thread::Builder::new().name("tool".into());
                // Without a thread, the line ends here, and the tool hears that.
                let _ = thread
                    .stack_size(STACK)
                    .spawn(move || serve(&shared, line, &hello));
            }
        })?;
        Ok(door)
    }

    /// Who the program is, with its number.
    pub fn hello(&self) -> &Hello {
        &self.hello
    }

    /// The next question, which the program begins with now. Nothing here is lost if it is answered only after some time.
    pub fn next(&self) -> Option<Asked> {
        loop {
            let open = self.shared.state().open.pop_front()?;
            // The tool can be gone.
            if open.to.send(News::Begun).is_ok() {
                return Some(Asked {
                    question: open.question,
                    to: Some(open.to),
                });
            }
        }
    }

    /// Whether there is a tool that has asked something and is still there.
    pub fn is_used(&self) -> bool {
        !self.shared.state().asking.is_empty()
    }
}

impl fmt::Debug for Door {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Door").field(&self.hello).finish()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shared.state().is_over = true;
        // Nobody finds it any more when its tools hear that it is gone.
        self.listener.end();
        let mut state = self.shared.state();
        state.open.clear();
        state.lines.iter().for_each(|(_, line)| line.end());
    }
}

/// A question that the program has begun with.
pub struct Asked {
    question: Question,
    to: Option<Sender<News>>,
}

impl Asked {
    /// What the tool wants.
    pub fn question(&self) -> &Question {
        &self.question
    }

    /// Answers it. The tool can be gone, which is no error.
    pub fn answer(mut self, answer: Result<Moment, Lost>) {
        self.send(answer);
    }

    fn send(&mut self, answer: Result<Moment, Lost>) {
        if let Some(to) = self.to.take() {
            let _ = to.send(News::Answer(Box::new(answer)));
        }
    }
}

impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Asked").field(&self.question).finish()
    }
}

/// One that nobody answers was lost with the program.
impl Drop for Asked {
    fn drop(&mut self) {
        self.send(Err(Lost::Ended));
    }
}

/// The next tool that comes. `None` when the door is closed.
fn wait_for_tool(listener: &Listener) -> Option<Stream> {
    let mut pause = Duration::from_millis(10);
    loop {
        match listener.accept() {
            Ok(line) => return line,
            // There are too many open files, for example. That can pass.
            Err(_) => thread::sleep(pause),
        }
        pause = (pause * 2).min(Duration::from_secs(10));
    }
}

/// Everything with one tool, until one side ends it.
fn serve(shared: &Shared, mut line: Stream, hello: &Json) {
    let Some(tool) = Tool::enter(shared, &line) else {
        let _ = wire::write(&mut line, &Lost::Full.json(), &[]);
        return;
    };
    // Whoever only wants to know whether somebody is here goes away without a word.
    let first = wire::read(&mut line, wire::QUESTION, Some(SILENCE));
    let Some(patience) = first.ok().and_then(|(first, _)| Patience::read(&first)) else {
        return;
    };
    if wire::write(&mut line, hello, &[]).is_err() {
        return;
    }
    loop {
        let question = match wire::read(&mut line, wire::QUESTION, None) {
            Ok((json, _)) => Question::read(&json),
            Err(why) if why.kind() == io::ErrorKind::InvalidData => Err(why.to_string()),
            Err(_) => return,
        };
        let answer = match question {
            Ok(question) => tool.ask(question, patience),
            Err(why) => Err(Lost::Broken(why)),
        };
        // The program goes on with its own things while this is written.
        let written = match &answer {
            Ok(moment) => {
                let (json, pixels) = moment.json();
                wire::write(&mut line, &json, pixels)
            }
            Err(lost) => wire::write(&mut line, &lost.json(), &[]),
        };
        if written.is_err() || matches!(answer, Err(Lost::Ended | Lost::Broken(_))) {
            return;
        }
    }
}

/// A tool that is here. The program hears when it goes.
struct Tool<'a> {
    shared: &'a Shared,
    number: u64,
}

impl<'a> Tool<'a> {
    fn enter(shared: &'a Shared, line: &Stream) -> Option<Self> {
        let mut state = shared.state();
        if state.lines.len() >= MOST || state.is_over {
            return None;
        }
        let line = line.another().ok()?;
        state.next += 1;
        let number = state.next;
        state.lines.push((number, line));
        Some(Self { shared, number })
    }

    /// Gives a question to the program, and waits for the answer.
    fn ask(&self, question: Question, patience: Patience) -> Result<Moment, Lost> {
        let answer = patience.until_answer(&question);
        let start = Instant::now();
        let (to, news) = mpsc::channel();
        let number = {
            let mut state = self.shared.state();
            if state.is_over {
                return Err(Lost::Ended);
            }
            if !state.asking.contains(&self.number) {
                state.asking.push(self.number);
            }
            state.next += 1;
            let number = state.next;
            state.open.push_back(Open {
                number,
                question,
                to,
            });
            number
        };
        (self.shared.wake)();
        let begun = news.recv_timeout(patience.begin);
        if matches!(begun, Err(RecvTimeoutError::Timeout)) {
            // Nobody begins with it after this, so whoever asked can be sure that nothing happens.
            let mut state = self.shared.state();
            let count = state.open.len();
            state.open.retain(|open| open.number != number);
            if state.open.len() < count {
                return Err(busy(start, false));
            }
        }
        wait_for_answer(&news, answer).unwrap_or_else(|| Err(busy(start, true)))
    }
}

impl Drop for Tool<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.state();
        state.lines.retain(|(number, _)| *number != self.number);
        state.asking.retain(|number| *number != self.number);
        drop(state);
        (self.shared.wake)();
    }
}

fn busy(since: Instant, has_begun: bool) -> Lost {
    Lost::Busy {
        ms: since.elapsed().as_millis().try_into().unwrap_or(u32::MAX),
        has_begun,
    }
}

/// `None` if it takes too long.
fn wait_for_answer(news: &Receiver<News>, most: Duration) -> Option<Result<Moment, Lost>> {
    loop {
        match news.recv_timeout(most) {
            Ok(News::Begun) => {}
            Ok(News::Answer(answer)) => return Some(*answer),
            Err(RecvTimeoutError::Timeout) => return None,
            Err(RecvTimeoutError::Disconnected) => return Some(Err(Lost::Ended)),
        }
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;
    use crate::place;

    const NOW: Duration = Duration::from_millis(20);
    const LATER: Duration = Duration::from_secs(600);

    /// Asks a program that has only so much time, and gives why there was no answer. `program` is what that one does. The tool itself waits as
    /// long as it takes.
    fn ask(name: &str, patience: Patience, program: impl FnOnce(&Door)) -> Lost {
        let name = format!("mosaic-door-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let (wake, wakes) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let door = Door::open(&Places::only(&folder), Hello::default(), wake).expect("it opens");
        let mut line = place::connect(&folder, 1).expect("it is there");
        let mut say = |words: &Json| {
            wire::write(&mut line, words, &[]).expect("somebody reads");
        };
        say(&patience.json());
        say(&Question::default().json());
        let mut hear = || {
            wire::read(&mut line, wire::ANSWER, None)
                .expect("somebody writes")
                .0
        };
        hear();
        wakes.recv().expect("a question");
        program(&door);
        let answer = Lost::read(&hear()).expect("there is no answer");
        assert!(door.next().is_none());
        drop(door);
        let _ = std::fs::remove_dir_all(&folder);
        answer
    }

    #[test]
    fn nothing_happens_after_a_tool_has_given_up() {
        let patience = Patience {
            begin: NOW,
            answer: LATER,
        };
        let lost = ask("busy", patience, |_| {});
        assert!(matches!(lost, Lost::Busy { has_begun, .. } if !has_begun));
    }

    #[test]
    fn a_tool_hears_that_something_may_still_happen() {
        let patience = Patience {
            begin: LATER,
            answer: NOW,
        };
        let mut kept = None;
        let lost = ask("late", patience, |door| kept = door.next());
        assert!(matches!(lost, Lost::Busy { has_begun, .. } if has_begun));
        // It is too late, and does no harm.
        kept.expect("a question").answer(Ok(Moment::default()));
    }
}
