//! Where the device is: from GeoClue on the bus of the computer, or from the portal, which is the only one in a sandbox. Only for programs that ask for it.
//!
//! GeoClue asks the desktop whether a program may know it, and the desktop may ask the person. It knows a program by its desktop file, so GNOME says no to
//! one that isn't installed. The portal wouldn't, but it asks nobody about a program outside of a sandbox, so it isn't used for one.

use std::collections::VecDeque;

use mosaic_abi::{NoLocation, Place};

use super::bus::{Bus, DAEMON, Kind, Message, Reader};
use super::portal::{self, PORTAL, PORTAL_PATH};
use super::{Item, Locating, Service, now, poll_for};
use crate::event::Notice;
use crate::options::Options;

const GEOCLUE: &str = "org.freedesktop.GeoClue2";
const MANAGER_PATH: &str = "/org/freedesktop/GeoClue2/Manager";
const MANAGER: &str = "org.freedesktop.GeoClue2.Manager";
const CLIENT: &str = "org.freedesktop.GeoClue2.Client";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const LOCATION: &str = "org.freedesktop.portal.Location";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";

/// What GeoClue calls a neighborhood, and as exact as it can. The portal counts from 0 without a gap.
const LEVELS: [(u32, u32); 2] = [(5, 3), (8, 5)];
/// After a yes the program most likely wants a place, so the service goes on for so many milliseconds.
const GRACE: f64 = 1000.0;

/// What a call was for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    /// To get a client of GeoClue, or a session of the portal.
    Open,
    Start,
    /// To read a place.
    Read,
}

pub(super) struct Location {
    id: String,
    is_portal: bool,
    bus: Option<Bus>,
    /// Who the service is, by the name that nobody else on the bus can have.
    owner: String,
    /// The client of GeoClue, or the session of the portal. Empty without one.
    path: String,
    /// The portal says here whether it has started.
    request: String,
    calls: Vec<(u32, Step)>,
    /// The program wants to know whether it may, and how exactly.
    asked: Option<bool>,
    /// The program wants to know where the device is.
    wanted: Option<bool>,
    /// What is on its way.
    starting: Option<bool>,
    started: Option<bool>,
    /// It goes on until then without being wanted.
    rests: Option<f64>,
    /// What has come in this time.
    early: Option<Place>,
    /// So many sessions of the portal were there.
    sessions: u32,
}

impl Location {
    pub(super) fn new(options: &Options) -> Self {
        Self {
            id: options.id.clone(),
            is_portal: portal::is_sandboxed(),
            bus: None,
            owner: String::new(),
            path: String::new(),
            request: String::new(),
            calls: Vec::new(),
            asked: None,
            wanted: None,
            starting: None,
            started: None,
            rests: None,
            early: None,
            sessions: 0,
        }
    }

    fn connect(&mut self) {
        if self.bus.is_some() {
            return;
        }
        let (bus, name) = match self.is_portal {
            true => (Bus::session(), PORTAL),
            false => (Bus::system(), GEOCLUE),
        };
        self.bus = bus;
        let Some(bus) = &mut self.bus else { return };
        bus.listen(&format!(
            "type='signal',sender='{DAEMON}',member='NameOwnerChanged',arg0='{name}'"
        ));
        if self.is_portal {
            portal::listen_to(bus, REQUEST, "Response");
            portal::listen_to(bus, LOCATION, "LocationUpdated");
        } else {
            bus.listen(&format!(
                "type='signal',sender='{GEOCLUE}',interface='{CLIENT}',member='LocationUpdated'"
            ));
        }
    }

    /// Does what comes next, if nothing is on its way.
    fn turn(&mut self, queue: &mut VecDeque<Item>) {
        if self.starting.is_some() {
            return;
        }
        if self.asked.is_some() && self.started >= self.asked {
            self.asked = None;
            self.rests = Some(now() + GRACE);
            queue.push_back(Item::Notice(Notice::LocationAllowed(Ok(()))));
        }
        let goal = self.asked.max(self.wanted);
        if self.started == goal {
            return;
        }
        if goal.is_none() && self.rests.is_some_and(|until| until > now()) {
            return;
        }
        self.stop();
        let Some(exact) = goal else { return };
        self.connect();
        if self.bus.is_none() {
            return self.failed(NoLocation::Unsupported, queue);
        }
        self.starting = Some(exact);
        if self.path.is_empty() {
            self.open(exact);
        } else {
            self.start(exact);
        }
    }

    fn open(&mut self, exact: bool) {
        let Some(bus) = &mut self.bus else { return };
        let call = if self.is_portal {
            self.sessions += 1;
            let token = format!("mosaic_location{}", self.sessions);
            let accuracy = LEVELS[usize::from(exact)].1;
            bus.call(
                PORTAL,
                PORTAL_PATH,
                LOCATION,
                "CreateSession",
                "a{sv}",
                |w| {
                    w.array(8, |w| {
                        w.entry("session_handle_token", "s");
                        w.string(&token);
                        w.entry("accuracy", "u");
                        w.u32(accuracy);
                    });
                },
            )
        } else {
            bus.call(GEOCLUE, MANAGER_PATH, MANAGER, "GetClient", "", |_| {})
        };
        self.calls.push((call, Step::Open));
    }

    fn start(&mut self, exact: bool) {
        let Some(bus) = &mut self.bus else { return };
        let path = &self.path;
        let call = if self.is_portal {
            let token = format!("mosaic_location{}", self.sessions);
            let sender = bus.name.trim_start_matches(':').replace('.', "_");
            self.request = format!("{PORTAL_PATH}/request/{sender}/{token}");
            bus.call(PORTAL, PORTAL_PATH, LOCATION, "Start", "osa{sv}", |w| {
                w.string(path);
                w.string("");
                w.array(8, |w| {
                    w.entry("handle_token", "s");
                    w.string(&token);
                });
            })
        } else {
            bus.call(GEOCLUE, path, PROPERTIES, "Set", "ssv", |w| {
                w.string(CLIENT);
                w.string("DesktopId");
                w.signature("s");
                w.string(&self.id);
            });
            bus.call(GEOCLUE, path, PROPERTIES, "Set", "ssv", |w| {
                w.string(CLIENT);
                w.string("RequestedAccuracyLevel");
                w.signature("u");
                w.u32(LEVELS[usize::from(exact)].0);
            });
            bus.call(GEOCLUE, path, CLIENT, "Start", "", |_| {})
        };
        self.calls.push((call, Step::Start));
    }

    fn stop(&mut self) {
        self.rests = None;
        self.early = None;
        // A place that is still read was for somebody who doesn't wait any more.
        self.calls.retain(|(_, step)| *step != Step::Read);
        let was = self.started.take();
        let Some(bus) = self.bus.as_mut().filter(|_| was.is_some()) else {
            return;
        };
        if self.is_portal {
            bus.call(PORTAL, &self.path, SESSION, "Close", "", |_| {});
            self.path.clear();
        } else {
            bus.call(GEOCLUE, &self.path, CLIENT, "Stop", "", |_| {});
        }
    }

    fn has_started(&mut self, queue: &mut VecDeque<Item>) {
        self.started = self.starting.take();
        self.turn(queue);
    }

    /// Nothing comes any more. Another try begins from the start.
    fn failed(&mut self, why: NoLocation, queue: &mut VecDeque<Item>) {
        self.calls.clear();
        self.path.clear();
        self.request.clear();
        self.starting = None;
        self.started = None;
        self.rests = None;
        self.early = None;
        if self.asked.take().is_some() {
            queue.push_back(Item::Notice(Notice::LocationAllowed(Err(why))));
        }
        if self.wanted.take().is_some() {
            queue.push_back(Item::Notice(Notice::Location(Err(why))));
        }
    }

    fn found(&mut self, place: Option<Place>, queue: &mut VecDeque<Item>) {
        let Some(place) = place else { return };
        if self.wanted.is_some() {
            queue.push_back(Item::Notice(Notice::Location(Ok(place))));
        } else {
            self.early = Some(place);
        }
    }

    fn answered(&mut self, step: Step, answer: &Message, queue: &mut VecDeque<Item>) {
        let is_ok = answer.kind == Some(Kind::Return);
        match step {
            Step::Open => {
                let path = answer.body().string().filter(|_| is_ok);
                let (Some(path), Some(exact)) = (path, self.starting) else {
                    return self.failed(NoLocation::Unsupported, queue);
                };
                path.clone_into(&mut self.path);
                answer.sender.clone_into(&mut self.owner);
                self.start(exact);
            }
            Step::Start if !is_ok => self.failed(NoLocation::Refused, queue),
            // The portal says it with a signal, when the person has answered.
            Step::Start if self.is_portal => {}
            Step::Start => self.has_started(queue),
            Step::Read => self.found(place(&mut answer.body()), queue),
        }
    }

    fn handle(&mut self, message: &Message, queue: &mut VecDeque<Item>) {
        if matches!(message.kind, Some(Kind::Return | Kind::Error)) {
            let at = self
                .calls
                .iter()
                .position(|(call, _)| *call == message.reply_to);
            if let Some(at) = at {
                let (_, step) = self.calls.swap_remove(at);
                self.answered(step, message, queue);
            }
        } else if let Some((GEOCLUE | PORTAL, _)) = portal::new_owner(message) {
            // It comes when it is called, and then the first one is news, too.
            if !self.path.is_empty() {
                self.failed(NoLocation::Unavailable, queue);
            }
        } else if message.sender != self.owner || self.owner.is_empty() {
            // Everybody can send signals.
        } else if message.is_signal(REQUEST, "Response") {
            if message.path == self.request && self.starting.is_some() {
                self.request.clear();
                match message.body().u32() {
                    Some(0) => self.has_started(queue),
                    _ => self.failed(NoLocation::Refused, queue),
                }
            }
        } else if message.is_signal(LOCATION, "LocationUpdated") {
            let mut body = message.body();
            if body.string() == Some(self.path.as_str()) {
                self.found(place(&mut body), queue);
            }
        } else if message.is_signal(CLIENT, "LocationUpdated") && message.path == self.path {
            let mut body = message.body();
            let new = body.string().and_then(|_| body.string());
            if let (Some(bus), Some(new)) = (&mut self.bus, new) {
                let call = bus.call(GEOCLUE, new, PROPERTIES, "GetAll", "s", |w| {
                    w.string("org.freedesktop.GeoClue2.Location");
                });
                self.calls.push((call, Step::Read));
            }
        }
    }
}

/// A place from an `a{sv}`, which looks the same in both services.
fn place(body: &mut Reader<'_>) -> Option<Place> {
    let mut entries = body.array(8)?;
    let (mut latitude, mut longitude) = (f64::NAN, f64::NAN);
    let mut accuracy = f64::NAN;
    let mut at = None;
    while entries.more() {
        let name = entries.string()?;
        let signature = entries.signature()?;
        match (name, signature) {
            ("Latitude", "d") => latitude = entries.f64()?,
            ("Longitude", "d") => longitude = entries.f64()?,
            ("Accuracy", "d") => accuracy = entries.f64()?,
            // Seconds and microseconds.
            ("Timestamp", "(tt)") => {
                let (seconds, rest) = (entries.u64()?, entries.u64()?);
                at = Some(seconds as f64 * 1000.0 + rest as f64 / 1000.0);
            }
            _ => entries.skip(signature)?,
        }
    }
    let since = std::time::UNIX_EPOCH.elapsed();
    let now = since.map_or(0.0, |since| since.as_secs_f64() * 1000.0);
    let at = at.filter(|at| *at > 0.0).unwrap_or(now);
    Place::checked(latitude, longitude, accuracy, at)
}

impl Service for Location {
    fn descriptors(&self) -> [libc::pollfd; 2] {
        [poll_for(self.bus.as_ref()), poll_for(None)]
    }

    fn has_waiting(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::has_waiting)
    }

    fn deadline(&self) -> Option<f64> {
        self.rests
    }

    fn pump(&mut self, queue: &mut VecDeque<Item>) {
        let Some(bus) = &mut self.bus else { return };
        let alive = bus.exchange();
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            self.handle(&message, queue);
        }
        if !alive {
            self.bus = None;
            self.failed(NoLocation::Unavailable, queue);
        }
        if self.rests.is_some_and(|until| until <= now()) {
            self.rests = None;
            self.turn(queue);
        }
    }
}

impl Locating for Location {
    fn ask(&mut self, exact: bool, queue: &mut VecDeque<Item>) {
        self.asked = Some(exact);
        self.turn(queue);
    }

    fn locate(&mut self, exact: Option<bool>, queue: &mut VecDeque<Item>) {
        self.wanted = exact;
        if exact.is_none() {
            self.rests = None;
        }
        self.turn(queue);
        if self.wanted.is_some() && self.started == self.wanted {
            let early = self.early.take();
            self.found(early, queue);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::bus::Writer;
    use super::*;

    #[test]
    fn places_come_with_more_than_is_needed() {
        let read = |latitude: f64, time: bool| {
            let mut w = Writer::default();
            w.array(8, |w| {
                w.entry("Description", "s");
                w.string("somewhere");
                w.entry("Latitude", "d");
                w.f64(latitude);
                w.entry("Altitude", "d");
                w.f64(f64::MIN);
                w.entry("Longitude", "d");
                w.f64(18.1);
                w.entry("Accuracy", "d");
                w.f64(300.0);
                if time {
                    w.entry("Timestamp", "(tt)");
                    w.align(8);
                    for half in [2_u32, 0, 500_000, 0] {
                        w.u32(half);
                    }
                }
            });
            place(&mut w.read())
        };
        let found = read(59.3, true).expect("a place");
        assert_eq!((found.latitude, found.longitude), (59.3, 18.1));
        assert_eq!((found.accuracy, found.at), (300.0, 2500.0));
        assert!(read(59.3, false).expect("a place").at > 1.7e12);
        assert_eq!(read(95.0, true), None);
    }
}
