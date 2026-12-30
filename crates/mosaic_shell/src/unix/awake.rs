//! Keeping the screen on: with the desktop's service for screen savers, or the portal. Only for programs that ask for it.

use std::collections::VecDeque;

use super::bus::{Bus, DAEMON, Kind, Message};
use super::portal::{self, PORTAL, PORTAL_PATH};
use super::{Item, Service, Staying, now, poll_for};
use crate::event::{NotAwake, Notice};
use crate::options::Options;

const SAVER: &str = "org.freedesktop.ScreenSaver";
const SAVER_PATH: &str = "/org/freedesktop/ScreenSaver";
const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// What the portal calls the time without input.
const IDLE: u32 = 8;
/// How long a service may take to answer, in milliseconds. That is enough to start it.
const LATE: f64 = 25_000.0;

/// Who keeps it on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Keeper {
    Saver,
    Portal,
}

/// What takes back that it stays on.
enum Hold {
    Saver(u32),
    /// The path of the request.
    Portal(String),
}

pub(super) struct Awake {
    name: String,
    bus: Option<Bus>,
    is_wanted: bool,
    keeper: Keeper,
    /// Our call without an answer yet, and until when we wait.
    asked: Option<(u32, f64)>,
    hold: Option<Hold>,
}

impl Awake {
    pub(super) fn new(options: &Options) -> Self {
        let name = if options.name.is_empty() {
            &options.id
        } else {
            &options.name
        };
        Self {
            name: name.clone(),
            bus: None,
            is_wanted: false,
            keeper: Self::first(),
            asked: None,
            hold: None,
        }
    }

    fn first() -> Keeper {
        if portal::is_sandboxed() {
            Keeper::Portal
        } else {
            Keeper::Saver
        }
    }

    fn connect(&mut self) {
        if self.bus.is_some() {
            return;
        }
        self.bus = Bus::session();
        let Some(bus) = &mut self.bus else { return };
        for name in [SAVER, PORTAL] {
            bus.listen(&format!(
                "type='signal',sender='{DAEMON}',member='NameOwnerChanged',arg0='{name}'"
            ));
        }
    }

    fn ask(&mut self) {
        let Some(bus) = &mut self.bus else { return };
        let why = "Shows something";
        let call = match self.keeper {
            Keeper::Saver => bus.call(SAVER, SAVER_PATH, SAVER, "Inhibit", "ss", |w| {
                w.string(&self.name);
                w.string(why);
            }),
            Keeper::Portal => bus.call(PORTAL, PORTAL_PATH, INHIBIT, "Inhibit", "sua{sv}", |w| {
                w.string("");
                w.u32(IDLE);
                w.array(8, |w| {
                    w.entry("reason", "s");
                    w.string(why);
                });
            }),
        };
        self.asked = Some((call, now() + LATE));
    }

    /// Nobody keeps it on any more, or this one doesn't do it.
    fn failed(&mut self, queue: &mut VecDeque<Item>) {
        self.asked = None;
        if !self.is_wanted {
            return;
        }
        if self.keeper == Keeper::Saver && self.bus.is_some() {
            self.keeper = Keeper::Portal;
            return self.ask();
        }
        self.is_wanted = false;
        self.keeper = Self::first();
        let why = if self.bus.is_some() && portal::is_sandboxed() {
            NotAwake::Refused
        } else {
            NotAwake::Unsupported
        };
        queue.push_back(Item::Notice(Notice::NotAwake(why)));
    }

    fn answered(&mut self, answer: &Message, queue: &mut VecDeque<Item>) {
        let mut body = answer.body();
        let hold = match self.keeper {
            _ if answer.kind != Some(Kind::Return) => None,
            Keeper::Saver => body.u32().map(Hold::Saver),
            Keeper::Portal => body.string().map(|path| Hold::Portal(path.to_owned())),
        };
        if hold.is_none() {
            return self.failed(queue);
        }
        self.asked = None;
        self.hold = hold;
        if !self.is_wanted {
            self.let_go();
        }
    }

    fn let_go(&mut self) {
        let (Some(bus), Some(hold)) = (&mut self.bus, self.hold.take()) else {
            return;
        };
        match hold {
            Hold::Saver(id) => {
                bus.call(SAVER, SAVER_PATH, SAVER, "UnInhibit", "u", |w| w.u32(id));
            }
            Hold::Portal(path) => {
                bus.call(PORTAL, &path, REQUEST, "Close", "", |_| {});
            }
        }
    }

    fn handle(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        if matches!(message.kind, Some(Kind::Return | Kind::Error)) {
            if self.asked.is_some_and(|(call, _)| call == message.reply_to) {
                self.answered(message, queue);
            }
            return;
        }
        let Some((name, _)) = portal::new_owner(message) else {
            return;
        };
        let is_ours = match self.keeper {
            Keeper::Saver => name == SAVER,
            Keeper::Portal => name == PORTAL,
        };
        // Another one doesn't know what the last one has promised.
        if is_ours && self.hold.is_some() {
            self.hold = None;
            if self.is_wanted {
                self.ask();
            }
        }
    }
}

impl Service for Awake {
    fn descriptors(&self) -> [libc::pollfd; 2] {
        [poll_for(self.bus.as_ref()), poll_for(None)]
    }

    fn has_waiting(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::has_waiting)
    }

    fn deadline(&self) -> Option<f64> {
        self.asked.map(|(_, until)| until)
    }

    fn pump(&mut self, queue: &mut VecDeque<Item>) {
        let Some(bus) = &mut self.bus else { return };
        let alive = bus.exchange();
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            self.handle(&message, queue);
        }
        if !alive {
            self.bus = None;
            self.hold = None;
            self.failed(queue);
        } else if self.asked.is_some_and(|(_, until)| until <= now()) {
            self.failed(queue);
        }
    }
}

impl Staying for Awake {
    fn keep(&mut self, on: bool, queue: &mut VecDeque<Item>) {
        self.is_wanted = on;
        if !on {
            // What has no answer yet is let go when it comes.
            return self.let_go();
        }
        if self.asked.is_some() || self.hold.is_some() {
            return;
        }
        self.connect();
        if self.bus.is_none() {
            self.failed(queue);
        } else {
            self.ask();
        }
    }
}
