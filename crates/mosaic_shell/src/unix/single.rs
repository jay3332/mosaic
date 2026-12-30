//! A program that is there only once: the first one has its id as a name on the bus of the session, and the next one hands over what it was started
//! for, by `org.freedesktop.Application`, as desktops do it themselves.
//!
//! Whoever can call this could also start the program with the same addresses, so nothing here is worth more trust than the arguments of `main`.

use std::collections::VecDeque;
use std::path::Path;

use super::bus::{Bus, DAEMON, Kind, Message, Reader};
use super::{Item, Service, poll_for, uri};
use crate::event::Notice;
use crate::options::{Options, fits_once};

const DAEMON_PATH: &str = "/org/freedesktop/DBus";
const APPLICATION: &str = "org.freedesktop.Application";
const TOKEN: &str = "activation-token";

// Of the call `RequestName`.
const DO_NOT_QUEUE: u32 = 4;
const IS_OURS: u32 = 1;
const IS_TAKEN: u32 = 3;

/// How long the bus itself may take, in milliseconds.
const SHORT: f64 = 300.0;
/// How long the program that runs may take. After that, there are two of them, which is better than none.
const LATE: f64 = 2_000.0;

/// How a start goes on.
#[expect(clippy::large_enum_variant, reason = "a program has only one")]
pub(super) enum Start {
    /// The program that runs has what this one was started for.
    IsElsewhere,
    /// This is the program. With a name, others hand over to it.
    Goes(Option<Box<Single>>),
}

/// The name that others find us by.
pub(super) struct Single {
    bus: Option<Bus>,
    path: String,
    token: Option<String>,
    /// Calls that the program doesn't know of yet.
    calls: Vec<Message>,
}

/// The id as a name on the bus. None if it can't be one.
fn name_of(id: &str) -> Option<String> {
    let is_part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    };
    let parts: Vec<String> = id
        .split('.')
        .map(|part| {
            let digit = part.starts_with(|c: char| c.is_ascii_digit());
            format!("{}{part}", if digit { "_" } else { "" })
        })
        .collect();
    let name = parts.join(".");
    (parts.len() > 1 && parts.iter().all(|part| is_part(part)) && name.len() <= 255).then_some(name)
}

/// Where the program is under that name.
fn path_of(name: &str) -> String {
    format!("/{}", name.replace('.', "/").replace('-', "_"))
}

/// Looks for one that runs already.
pub(super) fn begin(options: &Options) -> Start {
    let Some(addresses) = &options.once else {
        return Start::Goes(None);
    };
    let started = name_of(&options.id).and_then(|name| Some((Bus::session()?, name)));
    let Some((mut bus, name)) = started else {
        return Start::Goes(None);
    };
    let path = path_of(&name);
    let call = bus.call(DAEMON, DAEMON_PATH, DAEMON, "RequestName", "su", |w| {
        w.string(&name);
        w.u32(DO_NOT_QUEUE);
    });
    let answer = bus.answer(call, SHORT);
    match answer.and_then(|answer| answer.body().u32()) {
        Some(IS_OURS) => Start::Goes(Some(Box::new(Single {
            bus: Some(bus),
            path,
            token: None,
            calls: Vec::new(),
        }))),
        Some(IS_TAKEN) if hand_over(&mut bus, &name, &path, addresses) => Start::IsElsewhere,
        _ => Start::Goes(None),
    }
}

/// Whether the program with this name has taken the addresses.
fn hand_over(bus: &mut Bus, name: &str, path: &str, addresses: &[String]) -> bool {
    if !fits_once(addresses) || !is_same_user(bus, name) {
        return false;
    }
    let given = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
    let mut given = given.iter().filter_map(|name| std::env::var(name).ok());
    let token = given.find(|token| !token.is_empty());
    let (member, signature) = if addresses.is_empty() {
        ("Activate", "a{sv}")
    } else {
        ("Open", "asa{sv}")
    };
    let call = bus.call(name, path, APPLICATION, member, signature, |w| {
        if !addresses.is_empty() {
            w.array(4, |w| {
                for address in addresses {
                    if address.starts_with('/') {
                        w.string(&uri::encode(Path::new(address)));
                    } else {
                        w.string(address);
                    }
                }
            });
        }
        w.array(8, |w| {
            if let Some(token) = &token {
                w.entry(TOKEN, "s");
                w.string(token);
            }
        });
    });
    bus.answer(call, LATE).is_some()
}

/// Whether somebody on the bus is a program of the same user. The bus is there for one user, but others may be let in.
fn is_same_user(bus: &mut Bus, name: &str) -> bool {
    let call = bus.call(
        DAEMON,
        DAEMON_PATH,
        DAEMON,
        "GetConnectionUnixUser",
        "s",
        |w| w.string(name),
    );
    let user = bus.answer(call, SHORT);
    // SAFETY: always succeeds.
    user.and_then(|user| user.body().u32()) == Some(unsafe { libc::getuid() })
}

/// The addresses of a call, if there are any, and what lets a window have the focus.
fn opened(member: &str, mut body: Reader<'_>) -> Option<(Vec<String>, Option<String>)> {
    let mut addresses = Vec::new();
    if member == "Open" {
        let mut list = body.array(4)?;
        while !list.is_empty() {
            addresses.push(list.string()?.to_owned());
        }
    }
    let mut data = body.array(8)?;
    let mut token = None;
    while data.more() {
        let (name, signature) = (data.string()?, data.signature()?);
        if name == TOKEN && signature == "s" {
            token = data.string().map(str::to_owned);
        } else {
            data.skip(signature)?;
        }
    }
    fits_once(&addresses).then_some((addresses, token))
}

impl Single {
    fn called(&mut self, call: Message, queue: &mut VecDeque<Item>) {
        let Some(bus) = &mut self.bus else { return };
        let is_known = call.path == self.path
            && call.interface == APPLICATION
            && ["Open", "Activate"].contains(&&*call.member);
        if !is_known {
            let error = "org.freedesktop.DBus.Error.UnknownMethod";
            bus.refuse(&call, error, "only `Open` and `Activate` are offered here");
            return;
        }
        if !is_same_user(bus, &call.sender) {
            let error = "org.freedesktop.DBus.Error.AccessDenied";
            bus.refuse(&call, error, "only for programs of the same user");
            return;
        }
        let Some((addresses, token)) = opened(&call.member, call.body()) else {
            let error = "org.freedesktop.DBus.Error.InvalidArgs";
            bus.refuse(&call, error, "these are no addresses, or too many");
            return;
        };
        self.calls.push(call);
        self.token = token;
        queue.push_back(Item::Notice(Notice::Open(addresses)));
    }

    /// The program has heard of everything, and goes on. If it ends instead, nobody answers, and the other one starts.
    pub(super) fn goes_on(&mut self) {
        let Some(bus) = &mut self.bus else { return };
        for call in self.calls.drain(..) {
            bus.reply(&call, "", |_| {});
        }
    }

    /// What lets a window have the focus after a call.
    pub(super) fn take_token(&mut self) -> Option<String> {
        self.token.take()
    }
}

impl Service for Single {
    fn descriptors(&self) -> [libc::pollfd; 2] {
        [poll_for(self.bus.as_ref()), poll_for(None)]
    }

    fn has_waiting(&self) -> bool {
        self.bus.as_ref().is_some_and(Bus::has_waiting)
    }

    fn pump(&mut self, queue: &mut VecDeque<Item>) {
        let is_there = self.bus.as_mut().is_some_and(Bus::exchange);
        while let Some(message) = self.bus.as_mut().and_then(Bus::next) {
            if message.kind == Some(Kind::Call) {
                self.called(message, queue);
            }
        }
        if !is_there {
            self.bus = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left_out::left_out;

    #[test]
    fn names_of_programs() {
        for (id, name, path) in [
            ("com.example.todo", "com.example.todo", "/com/example/todo"),
            ("com.my-place.app", "com.my-place.app", "/com/my_place/app"),
            ("com.7up.todo", "com._7up.todo", "/com/_7up/todo"),
        ] {
            assert_eq!(name_of(id).as_deref(), Some(name));
            assert_eq!(path_of(name), path);
        }
        for id in ["", "todo", "com..todo", "com.a b", "com.ü"] {
            assert_eq!(name_of(id), None, "{id}");
        }
    }

    #[test]
    fn a_second_start_hands_over() {
        let found = std::process::Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut daemon) = found else {
            left_out("there is no dbus-daemon");
            return;
        };
        let mut address = String::new();
        let out = daemon.stdout.take().expect("it is a pipe");
        std::io::BufRead::read_line(&mut std::io::BufReader::new(out), &mut address)
            .expect("it says where it is");
        let address = address.trim();
        let name = "com.example.todo";
        let path = path_of(name);

        let mut first = Bus::connect(address).expect("a bus");
        let call = first.call(DAEMON, DAEMON_PATH, DAEMON, "RequestName", "su", |w| {
            w.string(name);
            w.u32(4);
        });
        let answer = first.answer(call, 5000.0).expect("an answer");
        assert_eq!(answer.body().u32(), Some(1));
        let mut single = Single {
            bus: Some(first),
            path: path.clone(),
            token: None,
            calls: Vec::new(),
        };

        let given = ["todo:/lists/7", "/home/me/a b.todo"].map(str::to_owned);
        let many = vec![String::new(); 100_000];
        let address = address.to_owned();
        let second = std::thread::spawn(move || {
            let mut second = Bus::connect(&address).expect("a bus");
            assert!(!hand_over(&mut second, name, "/another", &given));
            assert!(!hand_over(&mut second, name, &path, &many));
            assert!(hand_over(&mut second, name, &path, &given));
        });
        let mut queue = VecDeque::new();
        while !second.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(1));
            single.pump(&mut queue);
            single.goes_on();
        }
        second.join().expect("it was handed over");
        _ = daemon.kill();
        _ = daemon.wait();
        assert_eq!(queue.len(), 1);
        let Some(Item::Notice(Notice::Open(addresses))) = queue.pop_front() else {
            panic!("something else has come");
        };
        assert_eq!(addresses, ["todo:/lists/7", "file:///home/me/a%20b.todo"]);
    }
}
