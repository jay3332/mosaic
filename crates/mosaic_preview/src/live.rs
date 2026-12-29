//! Tools look at the program that is shown here, and use it: `mosaic tree 1`, `mosaic try 1 'click button "Save"'`.
//!
//! They come in through a door with threads of its own, which ring the bell like everything else that a program waits for. The program answers
//! between two things that it does anyway, so a tool sees what a person can see. As long as no tool is there, this asks one question for
//! each thing that happens: whether there is one.

use mosaic_interp::tools::{Lookout, Waited};
use mosaic_live::{Act, Asked, Door, Hello, Lost, Places, Refused};
use mosaic_scene::Size;
use mosaic_tools::live::{Journal, Trace, lookout};

use crate::preview::{Preview, asked_about};
use crate::source::{Bell, ring};
use crate::tell;
use crate::trouble::Trouble;

/// How long a window may take to get another size, in ms. Some systems never give it.
const RESIZING: f64 = 1000.0;

/// While a tool waits for something, somebody looks at least this often, in ms. A window that nobody sees gets no frames.
const LOOKS: f64 = 100.0;

/// The door of a program, and what tools wait for.
pub struct Live {
    door: Door,
    /// What goes out of the program.
    pub trace: Trace,
    /// What has happened in it.
    journal: Journal,
    /// A tool is there, so everything is noted.
    is_used: bool,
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

    /// The size that a tool wants for the window with this number, once.
    pub fn wanted_size(&mut self) -> Option<(u32, Size)> {
        self.wanted_size.take()
    }

    /// When somebody has to look after a question that waits.
    pub fn next(&self) -> Option<f64> {
        let waiting = self.waiting.iter();
        let next = waiting.map(|waiting| waiting.end.min(waiting.look_at));
        next.reduce(f64::min)
    }

    /// Another program is there now, also if it is only a new version. What has happened before means nothing in it.
    pub fn anew(&mut self, program: &mut Preview) {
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
        now: f64,
    ) {
        let is_used = self.door.is_used();
        if is_used != self.is_used {
            self.is_used = is_used;
            self.trace.listen(is_used);
            self.journal.clear();
            if let (false, Some(program)) = (is_used, &mut program) {
                program.session.stop_tracing();
            }
        }
        if !is_used {
            self.waiting.clear();
            return;
        }
        if let Some(program) = &mut program {
            program.session.trace();
        }
        while let Some(asked) = self.door.next() {
            // What comes later in the line must not be in the answers to those before it.
            let waiting = self.begin(asked, program.as_deref_mut(), now);
            self.waiting.push(waiting);
            self.finish(program.as_deref_mut(), trouble, now);
        }
        self.finish(program.as_deref_mut(), trouble, now);
        self.note(program);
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
                let acted = program.act(act);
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
            self.note(Some(program));
            let mut moment = program.tell(&self.journal, asked.question(), now);
            if asked.question().notes {
                moment.waits_for = self.trace.waiting();
            }
            moment.is_old = trouble.is_some_and(|trouble| !trouble.is_stop);
            moment.refused = moment.refused.or(refused);
            moment.is_secret = is_secret;
            moment.waited = waited.map(|waited| program.waited(waited));
            mosaic_tools::live::hide(&program.session, &mut moment);
            asked.answer(Ok(moment));
        }
    }

    /// Notes what has happened since the last time.
    fn note(&mut self, program: Option<&mut Preview>) {
        let turns = program.map(|program| program.session.take_turns());
        self.journal
            .add(turns.unwrap_or_default(), self.trace.take());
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
