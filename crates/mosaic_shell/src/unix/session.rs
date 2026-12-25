//! What the computer and the user's session are about to do: sleep and end. Only for programs that ask for it.
//!
//! - logind tells of sleep and of switching the computer off, and waits for programs that have asked it to, with a file that they close when they are
//!   ready.
//! - The session managers of GNOME, Cinnamon, MATE and Xfce tell of logging out, too. For a program in a Flatpak the portal does it.
//! - Everything else ends programs with a signal. KDE in Wayland asks windows to close before.

use std::collections::VecDeque;
use std::os::fd::OwnedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use super::bus::{Bus, DAEMON, Kind, Message};
use super::portal::{self, PORTAL, PORTAL_PATH};
use super::{Item, Wake};
use crate::event::Notice;
use crate::options::Options;

const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const INHIBIT: &str = "org.freedesktop.portal.Inhibit";

/// A service that programs of a session can sign up with.
struct Manager {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
    /// Of what it says to a single program.
    client: &'static str,
}

const MANAGERS: [Manager; 2] = [
    Manager {
        name: "org.gnome.SessionManager",
        path: "/org/gnome/SessionManager",
        interface: "org.gnome.SessionManager",
        client: "org.gnome.SessionManager.ClientPrivate",
    },
    Manager {
        name: "org.xfce.SessionManager",
        path: "/org/xfce/SessionManager",
        interface: "org.xfce.Session.Manager",
        client: "org.xfce.Session.Client",
    },
];

/// Who tells of the end of the session.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Teller {
    /// The one at this place in `MANAGERS`.
    Manager(usize),
    Portal,
}

/// The connections to those who know.
pub(super) struct Session {
    /// Shown to a user who looks at what keeps the computer from sleeping.
    name: String,
    id: String,
    system: Option<Bus>,
    /// Who logind is, by the name that nobody else on the bus can have.
    logind: String,
    /// Our calls to it that have no answer yet.
    asked: Vec<u32>,
    /// As long as this is open, the computer waits for us before it sleeps or is switched off, but not for longer than somebody has set.
    delay: Option<OwnedFd>,
    desktop: Option<Bus>,
    teller: Teller,
    /// Our call to sign up, and later who has answered it and the object that it has made for us.
    signing_up: u32,
    manager: String,
    client: String,
    /// The program has heard of the end.
    ending: bool,
    /// It is to end now, without being asked.
    pub(super) over: bool,
    signals: Option<Signals>,
}

impl Session {
    pub(super) fn new(options: &Options, wake: Arc<Wake>) -> Self {
        let mut session = Self {
            name: options.name.clone(),
            id: options.id.clone(),
            system: Bus::system(),
            logind: String::new(),
            asked: Vec::new(),
            delay: None,
            desktop: Bus::session(),
            teller: Teller::Manager(0),
            signing_up: 0,
            manager: String::new(),
            client: String::new(),
            ending: false,
            over: false,
            signals: Signals::new(wake),
        };
        if let Some(bus) = &mut session.system {
            bus.listen(&format!(
                "type='signal',sender='{LOGIND}',interface='{LOGIND_MANAGER}'"
            ));
            bus.listen(&format!(
                "type='signal',sender='{DAEMON}',member='NameOwnerChanged',arg0='{LOGIND}'"
            ));
        }
        session.ask_for_a_delay();
        session.sign_up(if portal::is_sandboxed() {
            Teller::Portal
        } else {
            Teller::Manager(0)
        });
        session
    }

    /// Lets the computer wait for us before it sleeps or is switched off.
    fn ask_for_a_delay(&mut self) {
        let Some(bus) = &mut self.system else { return };
        if self.delay.is_some() || !self.asked.is_empty() {
            return;
        }
        let call = bus.call(
            LOGIND,
            LOGIND_PATH,
            LOGIND_MANAGER,
            "Inhibit",
            "ssss",
            |w| {
                w.string("sleep:shutdown");
                w.string(if self.name.is_empty() {
                    &self.id
                } else {
                    &self.name
                });
                w.string("Saves its work");
                w.string("delay");
            },
        );
        self.asked.push(call);
    }

    /// Asks somebody to tell us when the user logs out.
    fn sign_up(&mut self, teller: Teller) {
        let Some(bus) = &mut self.desktop else { return };
        self.teller = teller;
        self.signing_up = match teller {
            Teller::Manager(i) => {
                let m = &MANAGERS[i];
                bus.call(m.name, m.path, m.interface, "RegisterClient", "ss", |w| {
                    w.string(&self.id);
                    // Who starts programs again in the next session knows them by this. Nobody does so for ours.
                    w.string("");
                })
            }
            Teller::Portal => {
                portal::listen_to(bus, INHIBIT, "StateChanged");
                bus.call(
                    PORTAL,
                    PORTAL_PATH,
                    INHIBIT,
                    "CreateMonitor",
                    "sa{sv}",
                    |w| {
                        w.string("");
                        w.array(8, |w| {
                            for name in ["handle_token", "session_handle_token"] {
                                w.entry(name, "s");
                                w.string("mosaic_session");
                            }
                        });
                    },
                )
            }
        };
    }

    /// What to wait for. Negative numbers are nothing.
    pub(super) fn descriptors(&self) -> [libc::pollfd; 2] {
        [&self.system, &self.desktop].map(|bus| libc::pollfd {
            fd: bus.as_ref().map_or(-1, Bus::descriptor),
            events: match bus {
                Some(bus) if bus.wants_to_write() => libc::POLLIN | libc::POLLOUT,
                _ => libc::POLLIN,
            },
            revents: 0,
        })
    }

    pub(super) fn has_waiting(&self) -> bool {
        [&self.system, &self.desktop]
            .iter()
            .any(|bus| bus.as_ref().is_some_and(Bus::has_waiting))
    }

    /// Handles what arrived.
    pub(super) fn pump(&mut self, queue: &mut VecDeque<Item>) {
        if let Some(bus) = &mut self.system {
            let alive = bus.exchange();
            while let Some(message) = self.system.as_mut().and_then(Bus::next) {
                self.system_said(&message, queue);
            }
            if !alive {
                self.system = None;
            }
        }
        if let Some(bus) = &mut self.desktop {
            let alive = bus.exchange();
            while let Some(message) = self.desktop.as_mut().and_then(Bus::next) {
                self.desktop_said(&message, queue);
            }
            if !alive {
                self.desktop = None;
            }
        }
        if self.signals.as_ref().is_some_and(Signals::take) {
            self.end(queue);
            self.over = true;
        }
    }

    fn system_said(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        if matches!(message.kind, Some(Kind::Return | Kind::Error)) {
            if let Some(i) = self.asked.iter().position(|&call| call == message.reply_to) {
                self.asked.swap_remove(i);
                message.sender.clone_into(&mut self.logind);
                self.delay = self.system.as_mut().and_then(Bus::take_file);
            }
        } else if let Some((LOGIND, owner)) = portal::new_owner(message) {
            // It may be another one, which still knows who has asked the last.
            owner.clone_into(&mut self.logind);
            if !owner.is_empty() {
                self.ask_for_a_delay();
            }
        } else if message.sender == self.logind {
            // Everybody can send signals.
            let begins = message.body().bool() == Some(true);
            if message.is_signal(LOGIND_MANAGER, "PrepareForSleep") {
                if begins {
                    queue.push_back(Item::Notice(Notice::Sleep));
                } else {
                    queue.push_back(Item::Notice(Notice::Wake));
                    self.ask_for_a_delay();
                }
            } else if message.is_signal(LOGIND_MANAGER, "PrepareForShutdown") {
                if begins {
                    self.end(queue);
                } else {
                    self.goes_on();
                }
            }
        }
    }

    fn desktop_said(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        if matches!(message.kind, Some(Kind::Return | Kind::Error)) {
            if message.reply_to != self.signing_up {
                return;
            }
            self.signing_up = 0;
            message.sender.clone_into(&mut self.manager);
            match self.teller {
                Teller::Manager(i) if message.kind == Some(Kind::Return) => {
                    if let (Some(bus), Some(path)) = (&mut self.desktop, message.body().string()) {
                        let Manager { name, client, .. } = &MANAGERS[i];
                        bus.listen(&format!(
                            "type='signal',sender='{name}',interface='{client}',path='{path}'"
                        ));
                        path.clone_into(&mut self.client);
                    }
                }
                Teller::Manager(i) if i + 1 < MANAGERS.len() => {
                    self.sign_up(Teller::Manager(i + 1));
                }
                _ => {}
            }
            return;
        }
        if message.kind != Some(Kind::Signal) || message.sender != self.manager {
            return;
        }
        match self.teller {
            Teller::Manager(i) if message.interface == MANAGERS[i].client => {
                match &*message.member {
                    "QueryEndSession" => self.agree(),
                    // The answer comes when the program has heard it, if it hasn't yet.
                    "EndSession" if self.ending => self.agree(),
                    "EndSession" => self.end(queue),
                    "CancelEndSession" => self.goes_on(),
                    "Stop" => {
                        self.end(queue);
                        self.over = true;
                    }
                    _ => {}
                }
            }
            Teller::Portal if message.is_signal(INHIBIT, "StateChanged") => {
                let state = state(message);
                if let Some((session, _)) = state {
                    session.clone_into(&mut self.client);
                }
                match state {
                    Some((_, 1)) if self.ending => self.goes_on(),
                    Some((_, 2)) => self.agree(),
                    Some((_, 3)) => self.end(queue),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// Has nothing against the end of the session.
    fn agree(&mut self) {
        let Some(bus) = &mut self.desktop else { return };
        if self.client.is_empty() {
            return;
        }
        match self.teller {
            Teller::Manager(i) => {
                let Manager { name, client, .. } = MANAGERS[i];
                bus.call(
                    name,
                    &self.client,
                    client,
                    "EndSessionResponse",
                    "bs",
                    |w| {
                        w.bool(true);
                        w.string("");
                    },
                );
            }
            Teller::Portal => {
                bus.call(PORTAL, PORTAL_PATH, INHIBIT, "QueryEndResponse", "o", |w| {
                    w.string(&self.client)
                });
            }
        }
    }

    /// Lets the program hear of the end, once.
    fn end(&mut self, queue: &mut VecDeque<Item>) {
        if self.ends() {
            queue.push_back(Item::Notice(Notice::Ending));
        }
    }

    /// Whether the program doesn't know yet that this is the end.
    pub(super) fn ends(&mut self) -> bool {
        !std::mem::replace(&mut self.ending, true)
    }

    /// The program has heard of sleep or of the end, and has done what it wanted to do.
    pub(super) fn heard(&mut self, end: bool) {
        self.delay = None;
        if end && self.teller != Teller::Portal {
            self.agree();
        }
    }

    /// The end was called off.
    fn goes_on(&mut self) {
        self.ending = false;
        self.ask_for_a_delay();
    }
}

/// What the portal says about the session: which of its objects says it, and a number for what happens.
fn state(message: &Message) -> Option<(&str, u32)> {
    let mut body = message.body();
    let session = body.string()?;
    let mut entries = body.array(8)?;
    while entries.more() {
        let name = entries.string()?;
        let signature = entries.signature()?;
        if name == "session-state" && signature == "u" {
            return Some((session, entries.u32()?));
        }
        entries.skip(signature)?;
    }
    None
}

/// The signals with which programs are ended. The first is for all of them, and some that belong to a terminal or a login get the second right after it.
const SIGNALS: [i32; 2] = [libc::SIGTERM, libc::SIGHUP];

/// Where to write when one of them comes, or a negative number.
static TELL: AtomicI32 = AtomicI32::new(-1);
static CAME: AtomicBool = AtomicBool::new(false);

extern "C" fn came(_: i32) {
    CAME.store(true, Ordering::Release);
    let fd = TELL.load(Ordering::Acquire);
    // SAFETY: allowed in a handler. If the pipe is gone or full, nothing happens, and nobody needs the reason.
    unsafe { libc::write(fd, [1u8].as_ptr().cast(), 1) };
}

/// Hears of signals instead of being ended by them, as long as it exists.
struct Signals {
    /// Those that would have ended the program. A program that has its own way with one keeps it.
    ours: Vec<(i32, libc::sigaction)>,
    /// It has the pipe.
    _wake: Arc<Wake>,
}

impl Signals {
    fn new(wake: Arc<Wake>) -> Option<Self> {
        let is_free = TELL
            .compare_exchange(-1, wake.sender(), Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if !is_free {
            return None;
        }
        CAME.store(false, Ordering::Release);
        let mut ours = Vec::new();
        for signal in SIGNALS {
            // SAFETY: the structures are plain data, and the handler does only what is allowed in one.
            unsafe {
                let mut old: libc::sigaction = std::mem::zeroed();
                libc::sigaction(signal, std::ptr::null(), &raw mut old);
                if old.sa_sigaction != libc::SIG_DFL {
                    continue;
                }
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = came as extern "C" fn(i32) as usize;
                // A second one ends a program that hangs.
                new.sa_flags = libc::SA_RESTART | libc::SA_RESETHAND;
                if libc::sigaction(signal, &raw const new, std::ptr::null_mut()) == 0 {
                    ours.push((signal, old));
                }
            }
        }
        Some(Self { ours, _wake: wake })
    }

    /// Whether one has come since the last call.
    fn take(&self) -> bool {
        CAME.swap(false, Ordering::AcqRel)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        for (signal, old) in &self.ours {
            // SAFETY: what was there before.
            unsafe { libc::sigaction(*signal, &raw const *old, std::ptr::null_mut()) };
        }
        TELL.store(-1, Ordering::Release);
    }
}
