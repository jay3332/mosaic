//! Tools look at the program that is shown here, and use it: `mosaic tree 1`, `mosaic try 1 'click button "Save"'`.
//!
//! They come in through a door with threads of its own, which ring the bell like everything else that a program waits for. The program answers
//! between two things that it does anyway, so a tool sees what a person can see. As long as no tool is there, this asks one question for
//! each thing that happens: whether there is one.

use mosaic_interp::tools::{Lookout, Waited};
use mosaic_live::{Act, Asked, Door, Hello, Lost, Places, Refused};
use mosaic_scene::Size;
use mosaic_tools::live::{Journal, Log, Trace, lookout};

use crate::preview::{Preview, asked_about};
use crate::source::{Bell, Order, Orders, ring};
use crate::tell;
use crate::trouble::Trouble;

/// How long a window may take to get another size, in ms. Some systems never give it.
const RESIZING: f64 = 1000.0;

/// While a tool waits for something, somebody looks at least this often, in ms. A window that nobody sees gets no frames.
const LOOKS: f64 = 100.0;

/// So long after a tool has gone away, the program still notes what happens, in ms: agents look, let a person do something, and ask then.
const AFTERWARDS: f64 = 600_000.0;

/// So long after a tool has gone away, the window still says that one is there, in ms.
const SAID: f64 = 5000.0;

/// So long a tool waits at most for what has come of the files, in ms. A large program needs some time to be checked.
const LOOKING: f64 = 10_000.0;

/// The time between two pictures on most displays, in ms. What needs more comes late.
const FRAME: f64 = 1000.0 / 60.0;

/// The door of a program, and what tools wait for.
pub struct Live {
    pub(crate) door: Door,
    /// What goes out of the program.
    pub trace: Trace,
    /// What has happened in it.
    journal: Journal,
    /// The same for people, also some time after the last tool.
    log: Log,
    /// Until when the log goes on, if somebody has begun it.
    logs_until: Option<f64>,
    /// A tool is there, so everything is noted.
    is_used: bool,
    /// Until when the window says that a tool is there. Most come and go within a moment, and nobody could read that.
    said_until: Option<f64>,
    /// The person doesn't want tools here any more.
    is_ended: bool,
    /// A tool has come, and what it asks waits until somebody has looked whether files were changed just now, but not longer than this.
    looks_until: Option<f64>,
    /// A tool got an answer since the last frame.
    has_answered: bool,
    waiting: Vec<Waiting>,
    /// Only the person can say how large the window is.
    has_fixed_size: bool,
    /// The number of a window, and the size that a tool wants for it.
    wanted_size: Option<(u32, Size)>,
}

/// A question that was begun with, and has its answer later.
struct Waiting {
    asked: Asked,
    /// Why nothing was done.
    refused: Option<Refused>,
    /// What was typed or set is a password.
    is_secret: bool,
    /// The size that the window is to have before.
    size: Option<Size>,
    /// When there is an answer in any case.
    end: f64,
    /// Looks whether it is there that a tool waits for, and what came of it.
    lookout: Option<Lookout>,
    waited: Option<Waited>,
    /// When to look again.
    look_at: f64,
}

impl Live {
    /// Lets tools in, if there is a place where they find the program. Nobody needs that to run a program, so it is only told if there is none.
    pub fn open(hello: Hello, bell: &Bell, has_fixed_size: bool) -> Option<Self> {
        Self::open_in(&Places::usual()?, hello, bell, has_fixed_size)
    }

    /// The same in these places.
    pub fn open_in(
        places: &Places,
        hello: Hello,
        bell: &Bell,
        has_fixed_size: bool,
    ) -> Option<Self> {
        let bell = bell.clone();
        let door = Door::open(places, hello, move || ring(&bell));
        let door = door.inspect_err(|why| {
            tell::note(&format!(
                "Tools can't look at this program while it runs: {why}"
            ));
        });
        Some(Self {
            door: door.ok()?,
            trace: Trace::default(),
            journal: Journal::default(),
            log: Log::default(),
            logs_until: None,
            said_until: None,
            is_ended: false,
            looks_until: None,
            has_answered: false,
            is_used: false,
            waiting: Vec::new(),
            has_fixed_size,
            wanted_size: None,
        })
    }

    /// What tools call the program by.
    pub fn number(&self) -> u32 {
        self.door.hello().number
    }

    /// Whether a tool is there, so that everything is noted.
    #[cfg(test)]
    pub fn is_used(&self) -> bool {
        self.is_used
    }

    /// See [`Shown::has_tool`](crate::shown::Shown::has_tool).
    pub fn has_tool(&self) -> bool {
        self.said_until.is_some()
    }

    /// What has come of the files until a tool came is there.
    pub fn looked(&mut self) {
        self.looks_until = None;
    }

    /// Closes the program to tools, because the person wants that, until it is started again.
    pub fn end_by_person(&mut self, program: Option<&mut Preview>) {
        self.is_ended = true;
        for waiting in self.waiting.drain(..) {
            waiting.asked.answer(Err(Lost::ByPerson));
        }
        while let Some(asked) = self.door.next() {
            asked.answer(Err(Lost::ByPerson));
        }
        (self.said_until, self.looks_until, self.logs_until) = (None, None, None);
        self.is_used = false;
        self.trace.listen(false);
        self.journal.clear();
        self.log = Log::default();
        if let Some(program) = program {
            program.session.stop_tracing();
        }
        tell::note("Tools can't look at this program any more until it is started again.");
    }

    /// The size that a tool wants for the window with this number, once.
    pub fn wanted_size(&mut self) -> Option<(u32, Size)> {
        self.wanted_size.take()
    }

    /// When there is something to do, also if it is only for the person.
    pub fn next(&self) -> Option<f64> {
        let all = [self.next_answer(), self.said_until, self.looks_until];
        all.into_iter().flatten().reduce(f64::min)
    }

    /// When somebody has to look after a question that waits.
    pub fn next_answer(&self) -> Option<f64> {
        let waiting = self.waiting.iter();
        let next = waiting.map(|waiting| waiting.end.min(waiting.look_at));
        next.reduce(f64::min)
    }

    /// Another program is there now, also if it is only a new version. What has happened before means nothing in it.
    pub fn anew(&mut self, program: &mut Preview, now: f64) {
        let logs = self.logs_until.is_some();
        if logs {
            self.note(Some(program), false);
            self.log.say(now, "another version of the program");
        }
        program.session.take_turns();
        self.journal.clear();
        let lookouts = self.waiting.iter_mut();
        let lookouts = lookouts.filter_map(|waiting| waiting.lookout.as_mut());
        lookouts.for_each(Lookout::anew);
    }

    /// Does what tools want, and answers them when it is time. `trouble` is what lies over the program, or why there is none.
    pub fn serve(
        &mut self,
        mut program: Option<&mut Preview>,
        trouble: Option<&Trouble>,
        orders: &Orders,
        now: f64,
    ) {
        if self.is_ended {
            while let Some(asked) = self.door.next() {
                asked.answer(Err(Lost::ByPerson));
            }
            return;
        }
        let is_used = self.door.is_used();
        if is_used {
            self.said_until = Some(now + SAID);
        } else if self.said_until.is_some_and(|until| until <= now) {
            self.said_until = None;
        }
        if is_used != self.is_used {
            self.is_used = is_used;
            self.journal.clear();
            // Somebody may have written a file and ask for what has come of it right after that.
            let looks = is_used && orders.give(Order::Look);
            self.looks_until = looks.then_some(now + LOOKING);
        }
        if is_used {
            if self.logs_until.is_none() {
                self.trace.listen(true);
                self.log.begin(now);
            }
            self.logs_until = Some(now + AFTERWARDS);
        } else {
            self.waiting.clear();
            match self.logs_until {
                None => {}
                Some(until) if now < until => self.note(program, false),
                Some(_) => {
                    self.logs_until = None;
                    self.trace.listen(false);
                    self.log = Log::default();
                    if let Some(program) = program {
                        program.session.stop_tracing();
                    }
                }
            }
            return;
        }
        if let Some(program) = &mut program {
            program.session.trace();
        }
        if self.looks_until.is_some_and(|until| now < until) {
            self.note(program, false);
            return;
        }
        self.looks_until = None;
        while let Some(asked) = self.door.next() {
            // What comes later in the line must not be in the answers to those before it.
            let waiting = self.begin(asked, program.as_deref_mut(), now);
            self.waiting.push(waiting);
            self.finish(program.as_deref_mut(), trouble, now);
        }
        self.finish(program.as_deref_mut(), trouble, now);
        self.note(program, false);
    }

    /// Does what a question wants done.
    fn begin(&mut self, asked: Asked, mut program: Option<&mut Preview>, now: f64) -> Waiting {
        let question = asked.question();
        let window = asked_about(question);
        let is_open = program.as_deref_mut();
        let is_open = is_open.is_some_and(|program| program.use_window(window));
        let refused = |why: &str| {
            Some(Refused {
                why: why.to_owned(),
                ..Refused::default()
            })
        };
        let wait = question.wait.as_ref();
        let mut waiting = Waiting {
            refused: None,
            is_secret: false,
            size: None,
            end: now + wait.map_or(0.0, |wait| wait.within),
            lookout: wait.and_then(|wait| lookout(wait, now)),
            waited: None,
            look_at: f64::MAX,
            asked,
        };
        waiting.refused = match (&waiting.asked.question().act, program) {
            (None, _) | (_, None) => None,
            (Some(_), _) if !is_open => refused("this window isn't open"),
            (Some(Act::Resize(_)), _) if self.has_fixed_size => {
                refused("only the person can change the size of a terminal")
            }
            (Some(Act::Resize([width, height])), _) => {
                let size = Size::new(*width, *height);
                self.wanted_size = Some((window, size));
                waiting.size = Some(size);
                waiting.end = waiting.end.max(now + RESIZING);
                None
            }
            (Some(act), Some(program)) => {
                // What the person did until now isn't the tool's.
                self.note(Some(program), false);
                let acted = program.act(act);
                self.note(Some(program), true);
                waiting.is_secret = acted.is_secret;
                acted.refused
            }
        };
        waiting
    }

    /// Answers the questions whose time has come.
    fn finish(&mut self, mut program: Option<&mut Preview>, trouble: Option<&Trouble>, now: f64) {
        let mut at = 0;
        while let Some(waiting) = self.waiting.get_mut(at) {
            if program
                .as_deref_mut()
                .is_some_and(|p| waiting.is_open(p, now))
            {
                at += 1;
                continue;
            }
            let Waiting {
                asked,
                refused,
                is_secret,
                waited,
                ..
            } = self.waiting.remove(at);
            let Some(program) = &mut program else {
                let first = trouble.and_then(|trouble| trouble.problems.first());
                let why = first.map_or(String::new(), |first| first.message.clone());
                asked.answer(Err(Lost::Mistakes(why)));
                continue;
            };
            self.note(Some(program), false);
            self.has_answered = true;
            let mut moment = program.tell(&self.journal, asked.question(), now);
            if asked.question().notes {
                moment.waits_for = self.trace.waiting();
            }
            moment.is_old = trouble.is_some_and(|trouble| !trouble.is_stop);
            moment.refused = moment.refused.or(refused);
            moment.is_secret = is_secret;
            moment.waited = waited.map(|waited| program.waited(waited));
            if let Some(within) = asked.question().log {
                (moment.log, moment.log_left_out, moment.log_noted) = self.log.tell(within, now);
            }
            mosaic_tools::live::hide(&program.session, &mut moment);
            asked.answer(Ok(moment));
        }
    }

    /// Notes what has happened since the last time, and whether a tool did it.
    fn note(&mut self, program: Option<&mut Preview>, by_tool: bool) {
        let happened = self.trace.take();
        let mut turns = Vec::new();
        if let Some(program) = program {
            turns = program.session.take_turns();
            program.log(&mut self.log, &turns, &happened, by_tool);
        }
        if self.is_used {
            self.journal.add(turns, happened);
        }
    }

    /// A frame needed so many ms for the code with the places of all views, and to paint.
    pub fn frame_took(&mut self, code: f64, paint: f64, now: f64) {
        let has_answered = std::mem::take(&mut self.has_answered);
        if self.logs_until.is_none() || code + paint <= FRAME {
            return;
        }
        let mut why =
            format!("{code:.0}ms for the code and the places of views, {paint:.0}ms to paint");
        if has_answered {
            why.push_str(". A tool got an answer in it");
        }
        self.log.late(now, code + paint, why);
    }
}

impl Waiting {
    /// Whether there is still something to wait for.
    fn is_open(&mut self, program: &mut Preview, now: f64) -> bool {
        if !program.use_window(asked_about(self.asked.question())) {
            return false;
        }
        if let Some(size) = self.size {
            return self.end > now && program.session.scene().window_size() != size;
        }
        let Some(lookout) = &mut self.lookout else {
            return self.end > now;
        };
        self.waited = program.look_out(lookout, now);
        self.look_at = lookout.next().min(now + LOOKS);
        self.waited.is_none()
    }
}
