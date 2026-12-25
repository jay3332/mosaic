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
use crate::place::{Listener, Places, Stream};
use crate::wire;
use crate::words::{Hello, Lost, Moment, Question, WORDS};

/// How many tools can use a program at once.
const MOST: usize = 8;
/// What a thread for a tool needs. It holds no answer on its stack.
const STACK: usize = 256 << 10;

/// How long a tool waits for a program that is busy.
#[derive(Clone, Copy)]
struct Times {
    /// Until it begins with a question. After that nobody waits any more, and it is never asked.
    begin: Duration,
    /// From then on until there is an answer, besides what the question itself waits for.
    answer: Duration,
}

const TIMES: Times = Times {
    begin: Duration::from_secs(3),
    answer: Duration::from_secs(15),
};

/// The most that a tool waits for an answer that comes, with some time for the way.
pub(crate) fn longest(question: &Question) -> Duration {
    TIMES.begin + TIMES.answer + own_wait(question) + Duration::from_secs(2)
}

fn own_wait(question: &Question) -> Duration {
    let ms = question.wait.as_ref().map_or(0.0, |wait| wait.within);
    Duration::try_from_secs_f64(ms / 1000.0).unwrap_or(Duration::from_secs(3600))
}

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
    times: Times,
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
        Self::with_times(places, hello, wake, TIMES)
    }

    fn with_times(
        places: &Places,
        hello: Hello,
        wake: impl Fn() + Send + Sync + 'static,
        times: Times,
    ) -> io::Result<Self> {
        let mut hello = Hello {
            words: WORDS,
            ..hello
        };
        let listener = Arc::new(numbers::listen(places, &mut hello)?);
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            wake: Box::new(wake),
            times,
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
    let Ok((first, _)) = wire::read(&mut line, wire::QUESTION, Some(shared.times.answer)) else {
        return;
    };
    if first.get("words").is_none() || wire::write(&mut line, hello, &[]).is_err() {
        return;
    }
    loop {
        let question = match wire::read(&mut line, wire::QUESTION, None) {
            Ok((json, _)) => Question::read(&json),
            Err(why) if why.kind() == io::ErrorKind::InvalidData => Err(why.to_string()),
            Err(_) => return,
        };
        let answer = match question {
            Ok(question) => tool.ask(question),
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
    fn ask(&self, question: Question) -> Result<Moment, Lost> {
        let Times { begin, answer } = self.shared.times;
        let answer = answer + own_wait(&question);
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
        if matches!(news.recv_timeout(begin), Err(RecvTimeoutError::Timeout)) {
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
    use crate::words::Program;
    use crate::{Connection, Places};

    const NOW: Duration = Duration::from_millis(20);
    const LATER: Duration = Duration::from_secs(600);

    /// Asks a program whose tools wait only so long, and gives what it had to say, with what is left for the program.
    fn ask(name: &str, times: Times, program: impl FnOnce(&Door)) -> Result<Moment, Lost> {
        let name = format!("mosaic-door-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let places = Places::only(&folder);
        let (wake, wakes) = mpsc::channel();
        let wake = move || {
            let _ = wake.send(());
        };
        let door = Door::with_times(&places, Hello::default(), wake, times).expect("it opens");
        let mut tool = Connection::open(&places, 1).expect("it is there");
        let tool = thread::spawn(move || tool.ask(&Question::default()));
        wakes.recv().expect("a question");
        program(&door);
        let answer = tool.join().expect("the tool is content");
        assert!(door.next().is_none());
        drop(door);
        let _ = std::fs::remove_dir_all(&folder);
        answer
    }

    #[test]
    fn nothing_happens_after_a_tool_has_given_up() {
        let times = Times {
            begin: NOW,
            answer: LATER,
        };
        let answer = ask("busy", times, |_| {});
        assert!(matches!(
            answer,
            Err(Lost::Busy {
                has_begun: false,
                ..
            })
        ));
    }

    #[test]
    fn a_tool_hears_that_something_may_still_happen() {
        let times = Times {
            begin: LATER,
            answer: NOW,
        };
        let mut kept = None;
        let answer = ask("late", times, |door| kept = door.next());
        assert!(matches!(
            answer,
            Err(Lost::Busy {
                has_begun: true,
                ..
            })
        ));
        // It is too late, and does no harm.
        kept.expect("a question").answer(Ok(Moment::default()));
    }
}
