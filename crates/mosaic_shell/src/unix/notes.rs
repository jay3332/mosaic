//! Notifications: from the desktop's service for them, or from the portal for a program in a Flatpak. Only for programs that show any.

use std::collections::VecDeque;
use std::time::SystemTime;

use super::bus::{Bus, DAEMON, Kind, Message, Reader};
use super::portal::{self, PORTAL, PORTAL_PATH};
use super::{Item, Service, Showing, now, poll_for};
use crate::event::{Notice, NotificationEvent, RequestId};
use crate::options::{Notification, Options};

const SERVER: &str = "org.freedesktop.Notifications";
const SERVER_PATH: &str = "/org/freedesktop/Notifications";
const PORTAL_NOTES: &str = "org.freedesktop.portal.Notification";

/// How long the service may take to answer, in milliseconds. That is enough to start it.
const LATE: f64 = 25_000.0;
/// How long the end of the program may wait until the last ones are on their way.
const LAST: f64 = 500.0;

/// A click on the notification itself.
const CLICK: &str = "default";

/// What we know about the service.
struct Server {
    /// By the name that nobody else on the bus can have.
    owner: String,
    /// It takes text for a kind of HTML.
    markup: bool,
    /// It can show buttons, or at least tell of clicks.
    actions: bool,
}

struct Note {
    request: RequestId,
    /// Its number there, or 0 as long as it isn't known.
    id: u32,
    /// What is still to be sent.
    next: Option<Notification>,
    /// Our call without an answer yet, and until when we wait.
    call: Option<(u32, f64)>,
    /// To be taken away when the answer has come.
    withdrawn: bool,
}

pub(super) struct Notes {
    name: String,
    id: String,
    bus: Option<Bus>,
    portal: bool,
    server: Option<Server>,
    /// Our question what it can do, and until when we wait.
    asked: Option<(u32, f64)>,
    notes: Vec<Note>,
    /// Who wants to know whether there is a service.
    curious: Vec<RequestId>,
    token: Option<String>,
    /// Tells the numbers of this run from those of others, for the portal, which keeps notifications after the program has ended.
    run: u64,
}

impl Notes {
    pub(super) fn new(options: &Options) -> Self {
        let start = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
        Self {
            name: options.name.clone(),
            id: options.id.clone(),
            bus: None,
            portal: portal::is_sandboxed(),
            server: None,
            asked: None,
            notes: Vec::new(),
            curious: Vec::new(),
            token: None,
            run: start.as_millis() as u64,
        }
    }

    fn connect(&mut self) {
        if self.bus.is_some() {
            return;
        }
        self.bus = Bus::session();
        let Some(bus) = &mut self.bus else { return };
        let (service, interface) = if self.portal {
            (PORTAL, PORTAL_NOTES)
        } else {
            (SERVER, SERVER)
        };
        bus.listen(&format!(
            "type='signal',sender='{service}',interface='{interface}'"
        ));
        bus.listen(&format!(
            "type='signal',sender='{DAEMON}',member='NameOwnerChanged',arg0='{service}'"
        ));
    }

    /// Sends what is to be shown, as soon as it is known what the service can do.
    fn send(&mut self) {
        let Some(bus) = &mut self.bus else { return };
        if self.server.is_none() && !self.portal {
            let is_wanted = !self.curious.is_empty() || self.notes.iter().any(|n| n.next.is_some());
            if self.asked.is_none() && is_wanted {
                let call = bus.call(SERVER, SERVER_PATH, SERVER, "GetCapabilities", "", |_| {});
                self.asked = Some((call, now() + LATE));
            }
            return;
        }
        for note in &mut self.notes {
            // One after the other: the next one needs the number that the last one has got.
            if note.call.is_some() {
                continue;
            }
            let Some(next) = note.next.take() else {
                continue;
            };
            let call = match &self.server {
                Some(server) if !self.portal => {
                    notify(bus, server, (&self.name, &self.id), note.id, &next)
                }
                _ => add(bus, &format!("{:x}-{}", self.run, note.request.0), &next),
            };
            note.call = Some((call, now() + LATE));
        }
    }

    fn handle(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        match message.kind {
            Some(Kind::Return | Kind::Error) => self.answered(message, queue),
            Some(Kind::Signal) => {
                if let Some((SERVER | PORTAL, owner)) = portal::new_owner(message) {
                    self.owner_changed(owner, queue);
                } else if self
                    .server
                    .as_ref()
                    .is_some_and(|s| s.owner == message.sender)
                {
                    self.signal(message, queue);
                }
            }
            _ => {}
        }
    }

    fn answered(&mut self, answer: &Message, queue: &mut VecDeque<Item>) {
        let ok = answer.kind == Some(Kind::Return);
        if self.asked.is_some_and(|a| a.0 == answer.reply_to) {
            self.asked = None;
            if ok {
                let (markup, actions) = abilities(answer.body()).unwrap_or_default();
                self.server = Some(Server {
                    owner: answer.sender.clone(),
                    markup,
                    actions,
                });
                self.found(queue, NotificationEvent::Unplanned);
            } else {
                self.refused(queue, |_| true);
                self.found(queue, NotificationEvent::Refused);
            }
            return;
        }
        let is_it = |n: &Note| n.call.is_some_and(|c| c.0 == answer.reply_to);
        let Some(i) = self.notes.iter().position(is_it) else {
            return;
        };
        if !ok {
            self.refused(queue, is_it);
            return;
        }
        if self.portal {
            self.server = Some(Server {
                owner: answer.sender.clone(),
                markup: false,
                actions: true,
            });
        }
        let note = &mut self.notes[i];
        note.call = None;
        note.id = if self.portal {
            note.request.0
        } else {
            answer.body().u32().unwrap_or_default()
        };
        if note.withdrawn {
            let (id, request) = (note.id, note.request);
            self.notes.swap_remove(i);
            self.close(id, request);
        } else {
            tell(queue, note.request, NotificationEvent::Shown);
        }
    }

    /// Now it is known whether there is a service.
    fn found(&mut self, queue: &mut VecDeque<Item>, event: NotificationEvent) {
        for request in self.curious.drain(..) {
            tell(queue, request, event);
        }
    }

    /// Nobody shows these.
    fn refused(&mut self, queue: &mut VecDeque<Item>, which: impl Fn(&Note) -> bool) {
        self.notes.retain(|note| {
            let is_it = which(note);
            if is_it && !note.withdrawn {
                tell(queue, note.request, NotificationEvent::Refused);
            }
            !is_it
        });
    }

    /// The service has ended, or there is another one, which doesn't know what the last one has shown.
    fn owner_changed(&mut self, owner: &str, queue: &mut VecDeque<Item>) {
        if self.portal {
            // This one keeps them, also when it is started again.
            if let Some(server) = &mut self.server {
                owner.clone_into(&mut server.owner);
            }
            return;
        }
        if self.server.take_if(|s| s.owner != owner).is_none() {
            return;
        }
        self.notes.retain_mut(|note| {
            note.id = 0;
            // The bus answers our calls that it hasn't answered.
            let is_shown = note.next.is_none() && note.call.is_none();
            if is_shown {
                tell(queue, note.request, NotificationEvent::Closed);
            }
            !is_shown
        });
    }

    fn signal(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        let mut body = message.body();
        let id = if self.portal {
            // Those of an earlier run may have the same numbers.
            let parts = body.string().and_then(|id| id.split_once('-'));
            parts
                .filter(|(run, _)| u64::from_str_radix(run, 16) == Ok(self.run))
                .and_then(|(_, id)| id.parse().ok())
        } else {
            body.u32()
        };
        let Some(i) = self
            .notes
            .iter()
            .position(|n| Some(n.id) == id && n.id != 0)
        else {
            return;
        };
        match &*message.member {
            "ActionInvoked" => {
                let Some(key) = body.string() else { return };
                let event = if key == CLICK {
                    NotificationEvent::Clicked
                } else if let Ok(place) = key.parse() {
                    NotificationEvent::Action(place)
                } else {
                    return;
                };
                if self.portal {
                    self.token = token(body);
                }
                let note = self.notes.swap_remove(i);
                tell(queue, note.request, event);
                // Not every service does it by itself.
                self.close(note.id, note.request);
            }
            "ActivationToken" => self.token = body.string().map(str::to_owned),
            "NotificationClosed" => {
                let note = &mut self.notes[i];
                note.id = 0;
                // One that takes its place may be on its way, and stays.
                if note.next.is_none() && note.call.is_none() {
                    let note = self.notes.swap_remove(i);
                    tell(queue, note.request, NotificationEvent::Closed);
                }
            }
            _ => {}
        }
    }

    /// Takes one away. It may be gone already.
    fn close(&mut self, id: u32, request: RequestId) {
        let Some(bus) = &mut self.bus else { return };
        if self.portal {
            bus.call(
                PORTAL,
                PORTAL_PATH,
                PORTAL_NOTES,
                "RemoveNotification",
                "s",
                |w| w.string(&format!("{:x}-{}", self.run, request.0)),
            );
        } else {
            bus.call(SERVER, SERVER_PATH, SERVER, "CloseNotification", "u", |w| {
                w.u32(id)
            });
        }
    }

    /// Whether something hasn't been sent yet.
    fn is_behind(&self) -> bool {
        self.bus.is_some() && self.notes.iter().any(|n| n.next.is_some())
    }
}

impl Service for Notes {
    fn descriptors(&self) -> [libc::pollfd; 2] {
        [poll_for(self.bus.as_ref()), poll_for(None)]
    }

    fn has_waiting(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::has_waiting)
    }

    fn deadline(&self) -> Option<f64> {
        let calls = self.notes.iter().filter_map(|n| n.call);
        calls.chain(self.asked).map(|c| c.1).reduce(f64::min)
    }

    fn pump(&mut self, queue: &mut VecDeque<Item>) {
        let Some(bus) = &mut self.bus else { return };
        let alive = bus.exchange();
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            self.handle(&message, queue);
        }
        let now = now();
        if !alive {
            self.bus = None;
            self.asked = None;
            self.owner_changed("", queue);
            self.refused(queue, |_| true);
            self.found(queue, NotificationEvent::Refused);
        } else if self.asked.is_some_and(|a| a.1 <= now) {
            self.asked = None;
            self.refused(queue, |_| true);
            self.found(queue, NotificationEvent::Refused);
        } else {
            self.refused(queue, |n| n.call.is_some_and(|c| c.1 <= now));
        }
        self.send();
    }
}

impl Showing for Notes {
    fn show(&mut self, request: RequestId, notification: Notification, queue: &mut VecDeque<Item>) {
        self.connect();
        if self.bus.is_none() {
            tell(queue, request, NotificationEvent::Refused);
            return;
        }
        let place = self.notes.iter().position(|n| n.request == request);
        let i = place.unwrap_or_else(|| {
            self.notes.push(Note {
                request,
                id: 0,
                next: None,
                call: None,
                withdrawn: false,
            });
            self.notes.len() - 1
        });
        let note = &mut self.notes[i];
        note.next = Some(notification);
        note.withdrawn = false;
        self.send();
    }

    fn withdraw(&mut self, request: RequestId) {
        let Some(i) = self.notes.iter().position(|n| n.request == request) else {
            return;
        };
        let note = &mut self.notes[i];
        note.next = None;
        if note.call.is_some() {
            note.withdrawn = true;
            return;
        }
        let id = note.id;
        self.notes.swap_remove(i);
        if id != 0 {
            self.close(id, request);
        }
    }

    fn look_for(&mut self, request: RequestId, queue: &mut VecDeque<Item>) {
        self.connect();
        if self.bus.is_none() {
            tell(queue, request, NotificationEvent::Refused);
        } else if self.portal || self.server.is_some() {
            tell(queue, request, NotificationEvent::Unplanned);
        } else {
            self.curious.push(request);
            self.send();
        }
    }

    fn take_token(&mut self) -> Option<String> {
        self.token.take()
    }

    fn finish(&mut self) {
        let end = now() + LAST;
        while self.is_behind() && self.bus.as_ref().is_some_and(|bus| bus.wait(end)) {
            // Nobody hears of it any more.
            self.pump(&mut VecDeque::new());
        }
        while let Some(bus) = &mut self.bus
            && bus.wants_to_write()
            && bus.wait(end)
            && bus.exchange()
        {}
    }
}

fn tell(queue: &mut VecDeque<Item>, request: RequestId, event: NotificationEvent) {
    queue.push_back(Item::Notice(Notice::Notification(request, event)));
}

/// Shows one with the desktop's service, in the place of `old` unless that is 0. The answer is its number.
fn notify(
    bus: &mut Bus,
    server: &Server,
    (name, id): (&str, &str),
    old: u32,
    new: &Notification,
) -> u32 {
    bus.call(
        SERVER,
        SERVER_PATH,
        SERVER,
        "Notify",
        "susssasa{sv}i",
        |w| {
            w.string(name);
            w.u32(old);
            w.string(id); // The icon of an installed program has its name.
            w.string(&new.title);
            if server.markup {
                w.string(&escaped(&new.text));
            } else {
                w.string(&new.text);
            }
            w.array(4, |w| {
                // Some of those that can't show buttons make a dialog of it.
                if server.actions {
                    w.string(CLICK);
                    w.string("");
                    for (i, label) in new.actions.iter().enumerate() {
                        w.string(&i.to_string());
                        w.string(label);
                    }
                }
            });
            w.array(8, |w| {
                if !id.is_empty() {
                    w.entry("desktop-entry", "s");
                    w.string(id);
                }
            });
            w.u32(u32::MAX); // -1: it goes away when the desktop wants.
        },
    )
}

/// Shows one with the portal, in the place of the one with the same name.
fn add(bus: &mut Bus, id: &str, new: &Notification) -> u32 {
    bus.call(
        PORTAL,
        PORTAL_PATH,
        PORTAL_NOTES,
        "AddNotification",
        "sa{sv}",
        |w| {
            w.string(id);
            w.array(8, |w| {
                let mut text = |name: &str, text: &str| {
                    w.entry(name, "s");
                    w.string(text);
                };
                text("title", &new.title);
                text("body", &defused(&new.text));
                text("default-action", CLICK);
                w.entry("buttons", "aa{sv}");
                w.array(4, |w| {
                    for (i, label) in new.actions.iter().enumerate() {
                        w.array(8, |w| {
                            w.entry("label", "s");
                            w.string(label);
                            w.entry("action", "s");
                            w.string(&i.to_string());
                        });
                    }
                });
            });
        },
    )
}

/// Whether the service takes text for a kind of HTML, and whether it has buttons.
fn abilities(mut body: Reader<'_>) -> Option<(bool, bool)> {
    let mut list = body.array(4)?;
    let mut found = (false, false);
    while !list.is_empty() {
        match list.string()? {
            "body-markup" => found.0 = true,
            "actions" => found.1 = true,
            _ => {}
        }
    }
    Some(found)
}

/// What the portal says besides a click that lets a window have the focus.
fn token(mut body: Reader<'_>) -> Option<String> {
    let mut parameters = body.array(1)?;
    while !parameters.is_empty() {
        let signature = parameters.signature()?;
        if signature != "a{sv}" {
            parameters.skip(signature)?;
            continue;
        }
        let mut data = parameters.array(8)?;
        while data.more() {
            let (name, signature) = (data.string()?, data.signature()?);
            if name == "activation-token" && signature == "s" {
                return data.string().map(str::to_owned);
            }
            data.skip(signature)?;
        }
    }
    None
}

/// Text for a service that takes it for a kind of HTML.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Text for a service that doesn't say whether it takes it for a kind of HTML. The portal shows it as it is, but the one for GTK gives it to the service of
/// the desktop without a word. A sign that nobody sees keeps `<b>` and `&lt;` from meaning anything there.
fn defused(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        let means = |next: &char| {
            next.is_ascii_alphabetic()
                || match c {
                    '<' => matches!(next, '/' | '!' | '?'),
                    _ => *next == '#',
                }
        };
        if matches!(c, '<' | '&') && chars.peek().is_some_and(means) {
            out.push('\u{2060}');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_has_no_meaning() {
        assert_eq!(
            escaped("<b>a</b> &amp; b"),
            "&lt;b&gt;a&lt;/b&gt; &amp;amp; b"
        );
        let same = "1 < 2 & 3 > 2, <3, a && b, &";
        assert_eq!(defused(same), same);
        assert_eq!(
            defused("<b>AT&T</b> &#65; <"),
            "<\u{2060}b>AT&\u{2060}T<\u{2060}/b> &\u{2060}#65; <"
        );
    }
}
