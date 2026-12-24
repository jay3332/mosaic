//! Plays the user on a Wayland desktop: a virtual mouse, keyboard and input method, written directly in the protocol.

use std::io::{Read as _, Write as _};
use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// US with dead keys, as the desktop would load it.
const KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes { include "evdev+aliases(qwerty)" };
    xkb_types { include "complete" };
    xkb_compat { include "complete" };
    xkb_symbols { include "pc+us(intl)+inet(evdev)" };
};
"#;

/// An argument of a request.
enum Arg<'a> {
    Number(u32),
    Text(&'a str),
}
use Arg::{Number, Text};

pub struct User {
    stream: UnixStream,
    input: Vec<u8>,
    next: u32,
    start: Instant,
    globals: Vec<(u32, String, u32)>,
    pointer: u32,
    keyboard: u32,
    method: Option<u32>,
    /// What the input method was told: how often it was updated, and the text around the caret.
    pub done: u32,
    pub surrounding: Option<(String, u32, u32)>,
    pub active: bool,
}

fn fixed(v: f64) -> Arg<'static> {
    Number((v * 256.0) as i32 as u32)
}

impl User {
    /// Connects, and plugs in the devices.
    pub fn new(socket: &Path, with_method: bool) -> Self {
        let stream = UnixStream::connect(socket).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut user = Self {
            stream,
            input: Vec::new(),
            next: 2,
            start: Instant::now(),
            globals: Vec::new(),
            pointer: 0,
            keyboard: 0,
            method: None,
            done: 0,
            surrounding: None,
            active: false,
        };
        let registry = user.id();
        user.send(1, 1, &[Number(registry)]);
        user.sync();
        let seat = user.bind(registry, "wl_seat", 1);
        let pointers = user.bind(registry, "zwlr_virtual_pointer_manager_v1", 1);
        let keyboards = user.bind(registry, "zwp_virtual_keyboard_manager_v1", 1);
        user.pointer = user.id();
        user.send(pointers, 0, &[Number(seat), Number(user.pointer)]);
        user.keyboard = user.id();
        user.send(keyboards, 0, &[Number(seat), Number(user.keyboard)]);
        user.send_keymap();
        if with_method {
            let methods = user.bind(registry, "zwp_input_method_manager_v2", 1);
            let method = user.id();
            user.send(methods, 0, &[Number(seat), Number(method)]);
            user.method = Some(method);
        }
        user.sync();
        user
    }

    fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn time(&self) -> Arg<'static> {
        Number(self.start.elapsed().as_millis() as u32)
    }

    fn bind(&mut self, registry: u32, interface: &str, version: u32) -> u32 {
        let known = self.globals.iter().find(|g| g.1 == interface);
        let name = known
            .unwrap_or_else(|| panic!("the server has no {interface}"))
            .0;
        let id = self.id();
        self.send(
            registry,
            0,
            &[Number(name), Text(interface), Number(version), Number(id)],
        );
        id
    }

    fn message(object: u32, opcode: u16, args: &[Arg<'_>]) -> Vec<u8> {
        let mut body = Vec::new();
        for arg in args {
            match arg {
                Number(v) => body.extend(v.to_ne_bytes()),
                Text(text) => {
                    body.extend((text.len() as u32 + 1).to_ne_bytes());
                    body.extend(text.as_bytes());
                    body.push(0);
                    body.resize(body.len().next_multiple_of(4), 0);
                }
            }
        }
        let mut out = Vec::new();
        out.extend(object.to_ne_bytes());
        out.extend(((body.len() as u32 + 8) << 16 | u32::from(opcode)).to_ne_bytes());
        out.extend(body);
        out
    }

    fn send(&mut self, object: u32, opcode: u16, args: &[Arg<'_>]) {
        self.stream
            .write_all(&Self::message(object, opcode, args))
            .unwrap();
    }

    fn send_keymap(&mut self) {
        use std::os::fd::FromRawFd as _;
        // SAFETY: a new file in memory that belongs to nobody else.
        let file = unsafe { OwnedFd::from_raw_fd(libc::memfd_create(c"keymap".as_ptr(), 0)) };
        let mut file = std::fs::File::from(file);
        file.write_all(KEYMAP.as_bytes()).unwrap();
        file.write_all(&[0]).unwrap();
        const XKB: u32 = 1;
        let message = Self::message(
            self.keyboard,
            0,
            &[Number(XKB), Number(KEYMAP.len() as u32 + 1)],
        );
        // SAFETY: all pointers are to local values that outlive the call, and the control buffer has room for one descriptor.
        unsafe {
            let mut iov = libc::iovec {
                iov_base: message.as_ptr().cast_mut().cast(),
                iov_len: message.len(),
            };
            let mut control = [0u64; 8];
            let mut header: libc::msghdr = std::mem::zeroed();
            header.msg_iov = &raw mut iov;
            header.msg_iovlen = 1;
            header.msg_control = control.as_mut_ptr().cast();
            header.msg_controllen = libc::CMSG_SPACE(4) as _;
            let c = libc::CMSG_FIRSTHDR(&raw const header);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN(4) as _;
            libc::CMSG_DATA(c)
                .cast::<i32>()
                .write_unaligned(file.as_raw_fd());
            let sent = libc::sendmsg(self.stream.as_raw_fd(), &raw const header, 0);
            assert_eq!(sent, message.len() as isize);
        }
    }

    /// Waits until the server has done everything so far.
    pub fn sync(&mut self) {
        let callback = self.id();
        self.send(1, 0, &[Number(callback)]);
        while !self.read(callback) {}
    }

    /// Reads events, until one for this callback.
    fn read(&mut self, callback: u32) -> bool {
        let mut chunk = [0; 4096];
        let n = self.stream.read(&mut chunk).unwrap();
        assert!(n > 0, "the server has closed the connection");
        self.input.extend(&chunk[..n]);
        let mut found = false;
        while self.input.len() >= 8 {
            let word = |i: usize| u32::from_ne_bytes(self.input[i..i + 4].try_into().unwrap());
            let (object, head) = (word(0), word(4));
            let len = (head >> 16) as usize;
            if self.input.len() < len {
                break;
            }
            let message: Vec<u8> = self.input.drain(..len).collect();
            let opcode = head & 0xffff;
            found |= object == callback;
            self.event(object, opcode, &message[8..]);
        }
        found
    }

    fn event(&mut self, object: u32, opcode: u32, body: &[u8]) {
        let word = |i: usize| u32::from_ne_bytes(body[i..i + 4].try_into().unwrap());
        let text = |i: usize| {
            let len = word(i) as usize;
            let text = String::from_utf8_lossy(&body[i + 4..i + 3 + len]).into_owned();
            (text, i + 4 + len.next_multiple_of(4))
        };
        if object == 1 && opcode == 0 {
            panic!("error of the protocol: {}", text(8).0);
        } else if object == 2 && opcode == 0 {
            let (name, end) = text(4);
            self.globals.push((word(0), name, word(end)));
        } else if Some(object) == self.method {
            match opcode {
                0 => self.active = true,
                1 => self.active = false,
                2 => {
                    let (text, end) = text(0);
                    self.surrounding = Some((text, word(end), word(end + 4)));
                }
                5 => self.done += 1,
                6 => panic!("there is another input method"),
                _ => {}
            }
        }
    }

    fn pause() {
        std::thread::sleep(Duration::from_millis(20));
    }

    /// Moves the pointer to a place on the desktop, which has this size.
    pub fn move_to(&mut self, x: u32, y: u32, (width, height): (u32, u32)) {
        let time = self.time();
        let args = [time, Number(x), Number(y), Number(width), Number(height)];
        self.send(self.pointer, 1, &args);
        self.frame();
    }

    fn frame(&mut self) {
        self.send(self.pointer, 4, &[]);
        self.sync();
        Self::pause();
    }

    /// Presses or releases a button, by its number in Linux.
    pub fn button(&mut self, button: u32, down: bool) {
        let args = [self.time(), Number(button), Number(down.into())];
        self.send(self.pointer, 2, &args);
        self.frame();
    }

    pub fn click(&mut self) {
        self.button(0x110, true);
        self.button(0x110, false);
    }

    /// Turns the wheel by whole notches.
    pub fn wheel(&mut self, notches: i32) {
        self.send(self.pointer, 5, &[Number(0)]);
        let args = [
            self.time(),
            Number(0),
            fixed(f64::from(notches) * 15.0),
            Number(notches as u32),
        ];
        self.send(self.pointer, 7, &args);
        self.frame();
    }

    /// Moves two fingers on a trackpad, and lifts them.
    pub fn swipe(&mut self, steps: &[f64]) {
        for step in steps {
            self.send(self.pointer, 5, &[Number(1)]);
            let args = [self.time(), Number(0), fixed(*step)];
            self.send(self.pointer, 3, &args);
            self.frame();
        }
        self.send(self.pointer, 5, &[Number(1)]);
        let args = [self.time(), Number(0)];
        self.send(self.pointer, 6, &args);
        self.frame();
    }

    /// Presses or releases a key, by its number in Linux.
    pub fn key(&mut self, code: u32, down: bool) {
        let args = [self.time(), Number(code), Number(down.into())];
        self.send(self.keyboard, 1, &args);
        // The server leaves modifiers to the virtual keyboard.
        let mask = match code {
            42 => 1,
            29 => 4,
            _ => 0,
        };
        if mask != 0 {
            let args = [
                Number(if down { mask } else { 0 }),
                Number(0),
                Number(0),
                Number(0),
            ];
            self.send(self.keyboard, 2, &args);
        }
        self.sync();
        Self::pause();
    }

    pub fn tap(&mut self, code: u32) {
        self.key(code, true);
        self.key(code, false);
    }

    /// Presses a key while another is held.
    pub fn chord(&mut self, modifier: u32, code: u32) {
        self.key(modifier, true);
        self.tap(code);
        self.key(modifier, false);
    }

    /// Waits until a text field is there for the input method.
    pub fn wait_for_field(&mut self) {
        let end = Instant::now() + Duration::from_secs(10);
        while !self.active {
            assert!(Instant::now() < end, "no text field");
            Self::pause();
            self.sync();
        }
    }

    /// Lets the input method show a composition, delete around the caret, and commit text.
    pub fn compose(
        &mut self,
        preedit: Option<(&str, i32, i32)>,
        delete: (u32, u32),
        commit: Option<&str>,
    ) {
        let method = self.method.unwrap();
        self.sync();
        if let Some(text) = commit {
            self.send(method, 0, &[Text(text)]);
        }
        if let Some((text, begin, end)) = preedit {
            self.send(
                method,
                1,
                &[Text(text), Number(begin as u32), Number(end as u32)],
            );
        }
        if delete != (0, 0) {
            self.send(method, 2, &[Number(delete.0), Number(delete.1)]);
        }
        self.send(method, 3, &[Number(self.done)]);
        self.sync();
    }
}
