//! MPRIS: how players and desktops on Linux speak to each other, over D-Bus.

mod bus;

use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use std::{env, fs, process};

use super::{Ask, Changed, Panel, Program, Shown, Wish};
use crate::threads;
use bus::{Answer, Bus, Message, Value};

const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The program as others see it.
struct Names {
    /// On the bus.
    bus: String,
    /// For people.
    program: String,
    /// The one of the file that says which icon it has.
    desktop: String,
}

/// What the thread that paints leaves for the one that speaks to the bus.
#[derive(Default)]
struct Slot {
    shown: Option<(Shown, Instant)>,
    /// What changed since the other thread looked last.
    text: bool,
    cover: bool,
    place: bool,
    is_over: bool,
}

pub(super) struct Mpris {
    names: Arc<Names>,
    ask: Ask,
    slot: Arc<Mutex<Slot>>,
    /// Whoever writes here wakes the other thread.
    bell: Option<UnixStream>,
    thread: Option<JoinHandle<()>>,
}

fn lock(slot: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Mpris {
    pub fn new(program: Program<'_>, ask: Ask) -> Self {
        let last = program.id.rsplit('.').next().unwrap_or_default();
        let clean = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
        let last: String = last.chars().map(clean).collect();
        // Parts of a name don't begin with a digit. With the number, a program may run twice.
        let is_plain = last.starts_with(|c: char| !c.is_ascii_digit());
        let gap = if is_plain { "" } else { "_" };
        let names = Names {
            bus: format!("{ROOT}.{gap}{last}.instance{}", process::id()),
            program: program.name.to_owned(),
            desktop: program.id.to_owned(),
        };
        Self {
            names: Arc::new(names),
            ask,
            slot: Arc::default(),
            bell: None,
            thread: None,
        }
    }

    fn ring(&mut self) {
        if let Some(bell) = &mut self.bell {
            // If there is no room, the other thread has enough to wake up from.
            let _ = bell.write(&[1]);
        }
    }

    /// Starts the thread, if there is none yet. If it ended because there is no bus, there won't be one later.
    fn start(&mut self) -> io::Result<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        let (mine, other) = UnixStream::pair()?;
        mine.set_nonblocking(true)?;
        other.set_nonblocking(true)?;
        let speaker = Speaker {
            names: Arc::clone(&self.names),
            ask: Arc::clone(&self.ask),
            slot: Arc::clone(&self.slot),
            shown: None,
            covers: Covers::new(&self.names.desktop),
            number: 0,
        };
        let run = move || {
            // Without a bus nobody can ask for anything, and nothing else is wrong.
            let _ = speaker.run(other);
        };
        let thread = threads::begin("media keys", Box::new(run));
        self.thread = Some(thread.ok_or(io::ErrorKind::OutOfMemory)?);
        self.bell = Some(mine);
        Ok(())
    }
}

impl Panel for Mpris {
    fn show(&mut self, shown: &Shown, changed: Changed) {
        {
            let mut slot = lock(&self.slot);
            slot.shown = Some((shown.clone(), Instant::now()));
            slot.text |= changed.text;
            slot.cover |= changed.cover;
            slot.place |= changed.place;
            slot.is_over = false;
        }
        if self.start().is_ok() {
            self.ring();
        }
    }

    fn hide(&mut self) {
        {
            let mut slot = lock(&self.slot);
            slot.shown = None;
            slot.is_over = true;
        }
        self.ring();
        self.bell = None;
        // It ends by itself, and with it the connection. That can take a moment, for which nobody has to wait, but files must
        // not stay behind when the program ends.
        if let Some(thread) = self.thread.take() {
            let limit = Instant::now() + Duration::from_millis(50);
            while !thread.is_finished() && Instant::now() < limit {
                thread::sleep(Duration::from_millis(1));
            }
        }
        // The next one begins with nothing.
        self.slot = Arc::default();
    }
}

/// Pictures for others to read: they are given as files.
struct Covers {
    start: Option<PathBuf>,
    /// The one that is shown and the one before, which somebody may still be reading.
    files: Vec<PathBuf>,
    count: u32,
}

impl Covers {
    fn new(id: &str) -> Self {
        let clean = |c: char| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        };
        let id: String = id.chars().map(clean).collect();
        let folder = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        Self {
            start: folder.map(|folder| folder.join(format!("{id}-cover-{}", process::id()))),
            files: Vec::new(),
            count: 0,
        }
    }

    /// Writes a picture into a file, and gives its address.
    fn add(&mut self, picture: &[u8]) -> Option<String> {
        use std::os::unix::fs::OpenOptionsExt;
        let ending = match picture {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [0xff, 0xd8, ..] => "jpg",
            _ => return None,
        };
        self.count += 1;
        let mut path = self.start.clone()?.into_os_string();
        path.push(format!("-{}.{ending}", self.count));
        let path = PathBuf::from(path);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let result = options
            .open(&path)
            .and_then(|mut file| file.write_all(picture));
        self.files.push(path.clone());
        if self.files.len() > 2 {
            let _ = fs::remove_file(self.files.remove(0));
        }
        result.ok()?;
        Some(address(&path))
    }
}

impl Drop for Covers {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = fs::remove_file(file);
        }
    }
}

/// The address of a file.
fn address(path: &Path) -> String {
    let mut out = "file://".to_owned();
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(*byte));
            }
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The one that speaks to the bus, on a thread of its own.
struct Speaker {
    names: Arc<Names>,
    ask: Ask,
    slot: Arc<Mutex<Slot>>,
    shown: Option<Now>,
    covers: Covers,
    /// How many recordings there were.
    number: u32,
}

/// What is shown now.
struct Now {
    shown: Shown,
    since: Instant,
    cover: Option<String>,
}

impl Now {
    /// Where it is, in millionths of a second.
    fn position(&self) -> i64 {
        let passed = match self.shown.is_running {
            true => self.since.elapsed().as_secs_f64() * self.shown.speed,
            false => 0.0,
        };
        let position = self.shown.position + Duration::from_secs_f64(passed.max(0.0));
        micros(
            self.shown
                .length
                .map_or(position, |length| position.min(length)),
        )
    }
}

fn micros(time: Duration) -> i64 {
    i64::try_from(time.as_micros()).unwrap_or(i64::MAX)
}

impl Speaker {
    fn run(mut self, mut bell: UnixStream) -> io::Result<()> {
        let mut bus = Bus::open()?;
        self.look(&mut bus, false)?;
        bus.take_name(&self.names.bus)?;
        loop {
            while let Some(message) = bus.next()? {
                if message.is_call() {
                    self.answer(&mut bus, &message)?;
                }
            }
            let wait = |fd: &UnixStream| libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let mut waiting = [wait(bus.stream()), wait(&bell)];
            // SAFETY: there are two valid entries, and both are open.
            if unsafe { libc::poll(waiting.as_mut_ptr(), 2, -1) } < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if waiting[0].revents != 0 {
                bus.receive()?;
            }
            if waiting[1].revents != 0 {
                let mut rings = [0; 64];
                let _ = bell.read(&mut rings);
                if lock(&self.slot).is_over {
                    return Ok(());
                }
                self.look(&mut bus, true)?;
            }
        }
    }

    /// Takes what the thread that paints has left, and tells others what is new.
    fn look(&mut self, bus: &mut Bus, is_known: bool) -> io::Result<()> {
        let (new, text, cover, place) = {
            let mut slot = lock(&self.slot);
            let Some(new) = slot.shown.take() else {
                return Ok(());
            };
            let take = std::mem::take;
            (
                new,
                take(&mut slot.text),
                take(&mut slot.cover),
                take(&mut slot.place),
            )
        };
        let (shown, since) = new;
        let old = self.shown.take();
        let cover = match old {
            Some(old) if !cover => old.cover,
            _ => shown
                .cover
                .as_ref()
                .and_then(|cover| self.covers.add(cover)),
        };
        if text {
            self.number += 1;
        }
        self.shown = Some(Now {
            shown,
            since,
            cover,
        });
        if !is_known {
            return Ok(());
        }
        let changes = PLAYER_PROPERTIES
            .iter()
            // The place isn't told: everybody goes on from the last one.
            .filter(|name| **name != "Position")
            .filter_map(|name| Some((*name, self.property(PLAYER, name)?)));
        let changes = Value::Map(changes.collect());
        let values = [Value::text(PLAYER), changes, Value::Texts(Vec::new())];
        bus.tell(PATH, PROPERTIES, "PropertiesChanged", "sa{sv}as", &values)?;
        if let (true, Some(now)) = (place || text, &self.shown) {
            let position = Value::Long(now.position());
            bus.tell(PATH, PLAYER, "Seeked", "x", &[position])?;
        }
        Ok(())
    }

    fn property(&self, interface: &str, name: &str) -> Option<Value> {
        if interface == ROOT {
            return Some(match name {
                "Identity" => Value::text(&self.names.program),
                "DesktopEntry" => Value::text(&self.names.desktop),
                "CanRaise" => Value::Yes(true),
                "CanQuit" | "HasTrackList" => Value::Yes(false),
                "SupportedUriSchemes" | "SupportedMimeTypes" => Value::Texts(Vec::new()),
                _ => return None,
            });
        }
        if interface != PLAYER {
            return None;
        }
        let now = self.shown.as_ref()?;
        let shown = &now.shown;
        Some(match name {
            "PlaybackStatus" => Value::text(match shown.is_running {
                true => "Playing",
                false => "Paused",
            }),
            "Rate" => Value::Float(shown.speed),
            // Nobody else can change it.
            "MinimumRate" => Value::Float(shown.speed.min(1.0)),
            "MaximumRate" => Value::Float(shown.speed.max(1.0)),
            "Volume" => Value::Float(1.0),
            "Position" => Value::Long(now.position()),
            "CanGoNext" => Value::Yes(shown.has_next),
            "CanGoPrevious" => Value::Yes(shown.has_previous),
            "CanPlay" | "CanPause" | "CanControl" => Value::Yes(true),
            "CanSeek" => Value::Yes(shown.length.is_some()),
            "Metadata" => {
                let track = format!("/org/mpris/MediaPlayer2/track/{}", self.number);
                let mut entries = vec![("mpris:trackid", Value::Path(track))];
                if let Some(length) = shown.length {
                    entries.push(("mpris:length", Value::Long(micros(length))));
                }
                if let Some(cover) = &now.cover {
                    entries.push(("mpris:artUrl", Value::text(cover)));
                }
                entries.push(("xesam:title", Value::text(&shown.title)));
                if !shown.by.is_empty() {
                    let by = shown.by.replace('\0', "");
                    entries.push(("xesam:artist", Value::Texts(vec![by])));
                }
                if !shown.album.is_empty() {
                    entries.push(("xesam:album", Value::text(&shown.album)));
                }
                Value::Map(entries)
            }
            _ => return None,
        })
    }

    /// Does what a call asks for.
    fn answer(&self, bus: &mut Bus, call: &Message) -> io::Result<()> {
        const UNKNOWN: &str = "org.freedesktop.DBus.Error.UnknownMethod";
        const WRONG: &str = "org.freedesktop.DBus.Error.InvalidArgs";
        let mut arguments = call.arguments();
        if call.interface == PROPERTIES {
            let interface = arguments.text().unwrap_or_default();
            return match &*call.member {
                "Get" => match self.property(interface, arguments.text().unwrap_or_default()) {
                    Some(value) => bus.answer(call, "v", &[Answer::Any(value)]),
                    None => bus.refuse(call, WRONG, "There is no such property"),
                },
                "GetAll" => {
                    let names = match interface {
                        ROOT => ROOT_PROPERTIES,
                        PLAYER => PLAYER_PROPERTIES,
                        _ => &[],
                    };
                    let all = names
                        .iter()
                        .filter_map(|name| Some((*name, self.property(interface, name)?)));
                    let all = Value::Map(all.collect());
                    bus.answer(call, "a{sv}", &[Answer::Just(all)])
                }
                // The volume and the speed belong to the program.
                "Set" => bus.refuse(call, WRONG, "This can't be changed from outside"),
                _ => bus.refuse(call, UNKNOWN, "There is no such method"),
            };
        }
        // Whoever leaves the interface out means whichever has the method.
        let wish = match &*call.member {
            _ if !["", ROOT, PLAYER].contains(&&*call.interface) => None,
            "Raise" => Some(Wish::Raise),
            "Play" => Some(Wish::Resume),
            "Pause" => Some(Wish::Pause),
            "PlayPause" => Some(Wish::Toggle),
            "Stop" => Some(Wish::Stop),
            "Next" => Some(Wish::Next),
            "Previous" => Some(Wish::Previous),
            "Seek" if call.signature == "x" => {
                let by = arguments.long().unwrap_or_default();
                Some(Wish::Skip(by as f64 / 1e6))
            }
            "SetPosition" if call.signature == "ox" => {
                let track = arguments.text().unwrap_or_default();
                let number = track
                    .rsplit('/')
                    .next()
                    .and_then(|number| number.parse().ok());
                let to = arguments.long().and_then(|to| u64::try_from(to).ok());
                match to {
                    // Too late: something else plays already.
                    Some(to) if number == Some(self.number) => {
                        Some(Wish::Seek(Duration::from_micros(to)))
                    }
                    _ => return bus.answer(call, "", &[]),
                }
            }
            _ => None,
        };
        match wish {
            Some(wish) => {
                (self.ask)(wish);
                bus.answer(call, "", &[])
            }
            None => bus.refuse(call, UNKNOWN, "There is no such method"),
        }
    }
}

const ROOT_PROPERTIES: &[&str] = &[
    "Identity",
    "DesktopEntry",
    "CanRaise",
    "CanQuit",
    "HasTrackList",
    "SupportedUriSchemes",
    "SupportedMimeTypes",
];

const PLAYER_PROPERTIES: &[&str] = &[
    "PlaybackStatus",
    "Rate",
    "MinimumRate",
    "MaximumRate",
    "Volume",
    "Position",
    "CanGoNext",
    "CanGoPrevious",
    "CanPlay",
    "CanPause",
    "CanControl",
    "CanSeek",
    "Metadata",
];
