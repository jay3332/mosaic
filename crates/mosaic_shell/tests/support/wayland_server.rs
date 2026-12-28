//! A Wayland server that does what a test tells it, also what real ones only do in rare moments. It shows nothing, and has one program.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex, MutexGuard};

pub use super::wayland_wire::Arg::{self, List, Number, Text};
pub use super::wayland_wire::fixed;
use super::wayland_wire::{message, send_file, send_keymap, take};
use super::*;

/// What it offers at first, with versions.
const GLOBALS: [(&str, u32); 6] = [
    ("wl_compositor", 4),
    ("wl_subcompositor", 1),
    ("wl_shm", 1),
    ("wl_data_device_manager", 3),
    ("xdg_wm_base", 6),
    ("wl_seat", 5),
];

/// The room for a window with its title bar: a screen of 1024 by 768 with a panel.
const BOUNDS: [u32; 2] = [1024, 738];

/// Requests that make an object, whose number is their first argument.
const MAKES: [(&str, u16, &str); 21] = [
    ("wl_display", 0, "wl_callback"),
    ("wl_display", 1, "wl_registry"),
    ("wl_compositor", 0, "wl_surface"),
    ("wl_compositor", 1, "wl_region"),
    ("wl_subcompositor", 1, "wl_subsurface"),
    ("wl_shm", 0, "wl_shm_pool"),
    ("wl_shm_pool", 0, "wl_buffer"),
    ("wl_surface", 3, "wl_callback"),
    ("wl_seat", 0, "wl_pointer"),
    ("wl_seat", 1, "wl_keyboard"),
    ("wl_seat", 2, "wl_touch"),
    ("wl_data_device_manager", 0, "wl_data_source"),
    ("wl_data_device_manager", 1, "wl_data_device"),
    (
        "zwp_primary_selection_device_manager_v1",
        0,
        "zwp_primary_selection_source_v1",
    ),
    (
        "zwp_primary_selection_device_manager_v1",
        1,
        "zwp_primary_selection_device_v1",
    ),
    ("xdg_wm_base", 1, "xdg_positioner"),
    ("xdg_wm_base", 2, "xdg_surface"),
    ("xdg_surface", 1, "xdg_toplevel"),
    ("xdg_activation_v1", 1, "xdg_activation_token_v1"),
    ("wp_viewporter", 1, "wp_viewport"),
    (
        "wp_fractional_scale_manager_v1",
        1,
        "wp_fractional_scale_v1",
    ),
];

/// What the program has asked for.
#[derive(Clone, Debug)]
pub struct Request {
    pub object: u32,
    pub interface: &'static str,
    pub number: u16,
    pub words: Vec<u32>,
}

struct State {
    stream: UnixStream,
    objects: HashMap<u32, &'static str>,
    requests: Vec<Request>,
    /// What each surface shows with its next `commit`, and what wants to hear of it.
    attached: HashMap<u32, u32>,
    callbacks: Vec<(u32, u32)>,
    globals: Vec<(u32, &'static str, u32)>,
    /// The newest window: its surfaces, and how far it is.
    window: u32,
    xdg_surface: u32,
    configured: bool,
    shown: bool,
    serial: u32,
}

pub struct Server {
    folder: Folder,
    state: Arc<Mutex<Option<State>>>,
    /// Requests before this were asked for already.
    read: usize,
}

impl Server {
    pub fn start(name: &str) -> Self {
        Self::start_with(name, &[])
    }

    /// The same, and it offers more.
    pub fn start_with(name: &str, more: &'static [(&str, u32)]) -> Self {
        let folder = Folder::new(name);
        let listener = UnixListener::bind(folder.join("wayland-0")).unwrap();
        let state = Arc::default();
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            serve(stream, more, &shared);
        });
        Self {
            folder,
            state,
            read: 0,
        }
    }

    pub fn probe(&self, variables: &[(&str, &str)]) -> Probe {
        let mut command = isolated(probe_path(""), &self.folder);
        command.env("WAYLAND_DISPLAY", self.folder.join("wayland-0"));
        let mut probe = Probe::start(command, variables);
        probe.wait_for(&["frame 1 "]);
        until("the window is shown", || {
            self.state().as_ref().unwrap().shown
        });
        probe
    }

    fn state(&self) -> MutexGuard<'_, Option<State>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Sends an event. It returns the number of the object, for more of them.
    pub fn send(&self, object: u32, event: u16, args: &[Arg<'_>]) -> u32 {
        self.state().as_mut().unwrap().send(object, event, args);
        object
    }

    /// The same for an event with a file at its end.
    pub fn send_file(&self, object: u32, event: u16, args: &[Arg<'_>], file: impl Into<OwnedFd>) {
        let state = self.state();
        let stream = &state.as_ref().unwrap().stream;
        send_file(stream, &message(object, event, args), &file.into());
    }

    /// The newest object of a kind.
    pub fn last(&self, interface: &str) -> u32 {
        let state = self.state();
        let objects = &state.as_ref().unwrap().objects;
        let of_kind = objects.iter().filter(|o| *o.1 == interface);
        // Those that the server makes come much later.
        *of_kind.map(|o| o.0).max().unwrap()
    }

    /// The title bar of the window, whose first part it is.
    pub fn title_bar(&self) -> u32 {
        let state = self.state();
        let state = state.as_ref().unwrap();
        let is_first =
            |r: &&Request| r.interface == "wl_subcompositor" && r.words[2] == state.window;
        state.requests.iter().find(is_first).unwrap().words[1]
    }

    /// The surface with the content of the window, and not one of its title bar.
    pub fn window(&self) -> u32 {
        self.state().as_ref().unwrap().window
    }

    /// A number that is new, for events that have one.
    pub fn serial(&self) -> Arg<'static> {
        let mut state = self.state();
        let state = state.as_mut().unwrap();
        state.serial += 1;
        Number(state.serial)
    }

    /// Waits for the next request of this kind.
    #[track_caller]
    pub fn wait_for(&mut self, interface: &str, number: u16) -> Request {
        let mut found = None;
        until(&format!("{interface} {number}"), || {
            found = self.next(interface, number);
            found.is_some()
        });
        found.unwrap()
    }

    /// The next request of this kind, if there is one already.
    pub fn next(&mut self, interface: &str, number: u16) -> Option<Request> {
        let state = self.state();
        let requests = &state.as_ref()?.requests;
        let is = |r: &Request| (r.interface, r.number) == (interface, number);
        let at = self.read + requests[self.read..].iter().position(is)?;
        let found = requests[at].clone();
        drop(state);
        self.read = at + 1;
        Some(found)
    }

    /// Forgets what was asked for.
    pub fn forget(&mut self) {
        let len = self.state().as_ref().unwrap().requests.len();
        self.read = len;
    }

    /// Looks at all requests again.
    pub fn rewind(&mut self) {
        self.read = 0;
    }

    /// Something new that programs can use. Returns its name.
    pub fn announce(&self, interface: &'static str, version: u32) -> u32 {
        let mut state = self.state();
        let state = state.as_mut().unwrap();
        let name = state.globals.last().unwrap().0 + 1;
        state.globals.push((name, interface, version));
        let args = [Number(name), Text(interface), Number(version)];
        state.send(2, 0, &args);
        name
    }

    /// What was announced under this name is gone. The first ones are numbered from 1.
    pub fn withdraw(&self, name: u32) {
        self.send(2, 1, &[Number(name)]);
    }

    /// Asks for a size and tells these states.
    pub fn configure(&self, width: u32, height: u32, states: &[u32]) {
        let (surface, toplevel) = (self.last("xdg_surface"), self.last("xdg_toplevel"));
        self.send(toplevel, 0, &[Number(width), Number(height), List(states)]);
        self.send(surface, 0, &[self.serial()]);
    }

    /// The window gets the keyboard, or a surface of it the pointer.
    pub fn keyboard_enters(&self) -> u32 {
        let args = [self.serial(), Number(self.window()), List(&[])];
        self.send(self.last("wl_keyboard"), 1, &args)
    }

    pub fn pointer_enters(&self, surface: u32, x: f64, y: f64) -> u32 {
        let args = [self.serial(), Number(surface), fixed(x), fixed(y)];
        self.send(self.last("wl_pointer"), 0, &args)
    }

    /// Presses or releases a key or a button, by its number in Linux, `ago` milliseconds before now.
    pub fn press(&self, device: u32, code: u32, down: bool, ago: u32) {
        let time = Number(clock().wrapping_sub(ago));
        let args = [self.serial(), time, Number(code), Number(down.into())];
        self.send(device, 3, &args);
    }
}

/// The clock of display servers, in milliseconds.
pub fn clock() -> u32 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `t` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut t) };
    (t.tv_sec * 1000 + t.tv_nsec / 1_000_000) as u32
}

fn serve(mut stream: UnixStream, more: &[(&'static str, u32)], shared: &Mutex<Option<State>>) {
    let lock = || {
        shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    };
    let globals = (1..).zip(GLOBALS.iter().chain(more));
    *lock() = Some(State {
        stream: stream.try_clone().unwrap(),
        objects: HashMap::from([(1, "wl_display")]),
        requests: Vec::new(),
        attached: HashMap::new(),
        callbacks: Vec::new(),
        globals: globals.map(|(i, g)| (i, g.0, g.1)).collect(),
        window: 0,
        xdg_surface: 0,
        configured: false,
        shown: false,
        serial: 100,
    });
    let (mut input, mut chunk) = (Vec::new(), [0; 4096]);
    // Files that come with messages are closed by the system, because nobody takes them.
    while let Ok(n @ 1..) = stream.read(&mut chunk) {
        input.extend(&chunk[..n]);
        let mut state = lock();
        while let Some((object, number, body)) = take(&mut input) {
            state.as_mut().unwrap().requested(object, number, &body);
        }
    }
}

impl State {
    fn send(&mut self, object: u32, event: u16, args: &[Arg<'_>]) {
        // The only objects that the server makes.
        let made = match self.objects.get(&object) {
            Some(&"wl_data_device") => Some("wl_data_offer"),
            Some(&"zwp_primary_selection_device_v1") => Some("zwp_primary_selection_offer_v1"),
            _ => None,
        };
        if let (Some(made), 0, [Number(offer)]) = (made, event, args) {
            self.objects.insert(*offer, made);
        }
        // The program may have ended, which is what the test looks for then.
        let _ = self.stream.write_all(&message(object, event, args));
    }

    /// Does what every program expects, and remembers the rest for the test.
    fn requested(&mut self, object: u32, number: u16, body: &[u8]) {
        let words = body.as_chunks::<4>().0.iter();
        let words: Vec<u32> = words.map(|w| u32::from_ne_bytes(*w)).collect();
        let interface = self.objects[&object];
        if let Some(made) = MAKES.iter().find(|m| (m.0, m.1) == (interface, number)) {
            self.objects.insert(words[0], made.2);
        }
        match (interface, number) {
            ("wl_display", 0) => self.send(words[0], 0, &[Number(0)]),
            ("wl_display", 1) => {
                for (name, interface, version) in self.globals.clone() {
                    let args = [Number(name), Text(interface), Number(version)];
                    self.send(words[0], 0, &args);
                }
            }
            // The number of the new object comes last here.
            ("wl_registry", 0) => {
                let bound = self.globals.iter().find(|g| g.0 == words[0]).unwrap().1;
                let id = *words.last().unwrap();
                self.objects.insert(id, bound);
                if bound == "wl_seat" {
                    // A mouse and a keyboard.
                    self.send(id, 0, &[Number(3)]);
                }
            }
            ("wl_seat", 1) => {
                send_keymap(&self.stream, words[0]);
                // 25 times a second, after 300 milliseconds.
                self.send(words[0], 5, &[Number(25), Number(300)]);
            }
            ("xdg_wm_base", 2) => {
                (self.xdg_surface, self.window) = (words[0], words[1]);
                (self.configured, self.shown) = (false, false);
            }
            ("xdg_activation_token_v1", 3) => self.send(object, 0, &[Text("token")]),
            ("wl_surface", 1) => drop(self.attached.insert(object, words[0])),
            ("wl_surface", 3) => self.callbacks.push((object, words[0])),
            ("wl_surface", 6) => {
                if let Some(buffer) = self.attached.remove(&object).filter(|b| *b != 0) {
                    self.send(buffer, 0, &[]);
                    self.shown |= object == self.window;
                }
                let of_this = |c: &mut (u32, u32)| c.0 == object;
                for (_, callback) in self.callbacks.extract_if(.., of_this).collect::<Vec<_>>() {
                    self.send(callback, 0, &[Number(clock())]);
                }
                if object == self.window && !std::mem::replace(&mut self.configured, true) {
                    let objects = self.objects.iter();
                    let toplevels = objects.filter(|o| *o.1 == "xdg_toplevel");
                    if let Some(toplevel) = toplevels.map(|o| *o.0).max() {
                        self.send(toplevel, 2, &BOUNDS.map(Number));
                    }
                    self.send(self.xdg_surface, 0, &[Number(1)]);
                }
            }
            _ => {}
        }
        self.requests.push(Request {
            object,
            interface,
            number,
            words,
        });
    }
}
