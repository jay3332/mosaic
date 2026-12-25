//! The clipboard, and files dragged in from other programs.

use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _};
use std::rc::Rc;

use super::Wayland;
use super::ffi::{Arg, Connection, Incoming, Proxy};
use super::protocol::*;
use super::window::text as c_text;
use crate::event::{Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::platform::portal::{self, Keyed};
use crate::platform::{Item, now, uri};

/// Names for text, the best first. Some programs write them in capitals.
const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
const FILES: &str = "text/uri-list";
/// Files for programs that may not open those of others. The content is a key.
const FILE_TRANSFER: &str = "application/vnd.portal.filetransfer";
/// How long another program may be silent, in milliseconds.
const PATIENCE: f64 = 5000.0;
/// More than anybody means to paste.
const MAX_BYTES: usize = 256 << 20;
/// How many programs may read what we have copied at the same time. Some never do, and a program can't have many files open.
const MOST_READERS: usize = 64;
/// How long the program lives on when it ends, so that a clipboard manager gets what was copied just now, in milliseconds: after copying, after
/// somebody has asked for it (they ask several times), and for those that are still reading.
const LINGER: [f64; 3] = [500.0, 200.0, 2000.0];

struct Offer {
    proxy: Proxy,
    types: Vec<String>,
}

/// Something being dragged over a window.
struct Drag {
    window: WindowId,
    offer: Option<Proxy>,
    /// The number of its arrival, and what we want of it.
    entered: u32,
    content: Option<(Content, CString)>,
    position: Point,
}

/// What is asked for when something is dropped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    Files,
    /// A key with which the desktop gives files to a program that may not open those of others.
    Transfer,
    Text,
}

enum Purpose {
    Clipboard(RequestId),
    Drop {
        window: WindowId,
        position: Point,
        offer: Proxy,
        content: Content,
    },
}

struct Read {
    pipe: File,
    bytes: Vec<u8>,
    purpose: Purpose,
    deadline: f64,
}

struct Write {
    pipe: File,
    text: Rc<str>,
    done: usize,
}

/// What we have put on the clipboard.
struct Copy {
    source: Proxy,
    text: Rc<str>,
    /// A name among its types that no other copy has.
    mark: String,
    /// Comes when the server has taken or refused it.
    asked: Option<Proxy>,
    /// The server has told us since then what is on the clipboard.
    settled: bool,
}

#[derive(Default)]
pub(super) struct Data {
    device: Option<Proxy>,
    offers: Vec<Offer>,
    selection: Option<Proxy>,
    drag: Option<Drag>,
    copy: Option<Copy>,
    /// The server only takes it as the answer to a key or a button, and there was none yet.
    waiting: Option<Rc<str>>,
    /// Until when somebody may want what we copied.
    wanted: f64,
    reads: Vec<Read>,
    writes: Vec<Write>,
    /// Dropped files that the portal has to give us.
    pub(super) keyed: Vec<Keyed>,
}

impl Data {
    pub(super) fn connect(&mut self, c: &Connection, manager: Proxy, seat: Proxy) {
        if self.device.is_none() {
            let args = [Arg::New, Arg::Object(seat)];
            let opcode = wl_data_device_manager::GET_DATA_DEVICE;
            self.device = Some(c.create(manager, opcode, &WL_DATA_DEVICE, &args));
        }
    }

    pub(super) fn destroy(&mut self, c: &Connection) {
        for offer in self.offers.drain(..) {
            c.end(offer.proxy, wl_data_offer::DESTROY);
        }
        if let Some(copy) = self.copy.take() {
            copy.destroy(c);
        }
        if let Some(device) = self.device.take() {
            if c.version(device) >= 2 {
                c.end(device, wl_data_device::RELEASE);
            } else {
                c.destroy(device);
            }
        }
        *self = Self::default();
    }

    fn types(&self, offer: Option<Proxy>) -> &[String] {
        let known = self.offers.iter().find(|o| Some(o.proxy) == offer);
        known.map_or(&[], |o| &o.types)
    }

    /// The best name for text that is offered.
    fn text_type(&self, offer: Option<Proxy>) -> Option<&str> {
        let types = self.types(offer);
        let offered = |t: &str| types.iter().find(|o| o.eq_ignore_ascii_case(t));
        TEXT.into_iter().find_map(offered).map(String::as_str)
    }

    /// What we want of something that is dragged over a window, and its name.
    fn content(&self, offer: Option<Proxy>) -> Option<(Content, CString)> {
        let has = |name: &str| self.types(offer).iter().any(|t| t == name);
        let (content, name) = if portal::is_sandboxed() && has(FILE_TRANSFER) {
            (Content::Transfer, FILE_TRANSFER)
        } else if has(FILES) {
            (Content::Files, FILES)
        } else {
            (Content::Text, self.text_type(offer)?)
        };
        Some((content, c_text(name)))
    }

    /// Destroys an offer, unless something is still read from it.
    fn forget_offer(&mut self, c: &Connection, proxy: Option<Proxy>) {
        if let Some(i) = self.offers.iter().position(|o| Some(o.proxy) == proxy) {
            c.end(self.offers.remove(i).proxy, wl_data_offer::DESTROY);
        }
    }

    fn receive(&mut self, c: &Connection, offer: Proxy, kind: &CStr, purpose: Purpose) -> bool {
        let Some((pipe, theirs)) = pipe() else {
            return false;
        };
        let args = [Arg::Text(kind), Arg::Int(theirs.as_raw_fd())];
        c.call(offer, wl_data_offer::RECEIVE, &args);
        self.reads.push(Read {
            pipe,
            bytes: Vec::new(),
            purpose,
            deadline: now() + PATIENCE,
        });
        true
    }

    /// The text on the clipboard, if it is ours. The server doesn't say so when it refuses a copy, because somebody has copied something else after
    /// our last key or button.
    fn own_text(&self) -> Option<&Rc<str>> {
        let copy = self.copy.as_ref()?;
        let is_there = !copy.settled || self.types(self.selection).contains(&copy.mark);
        is_there.then_some(&copy.text)
    }

    pub(super) fn read_clipboard(
        &mut self,
        c: &Connection,
        request: RequestId,
        queue: &mut VecDeque<Item>,
    ) {
        if let Some(text) = self.waiting.as_ref().or(self.own_text()) {
            queue.push_back(Item::Notice(Notice::Clipboard(
                request,
                Some(text.to_string()),
            )));
            return;
        }
        let kind = self.text_type(self.selection).map(c_text);
        let asked = match (self.selection, kind) {
            (Some(offer), Some(kind)) => self.receive(c, offer, &kind, Purpose::Clipboard(request)),
            _ => false,
        };
        if !asked {
            queue.push_back(Item::Notice(Notice::Clipboard(request, None)));
        }
    }

    pub(super) fn transfers(&self) -> Vec<libc::pollfd> {
        let reads = self
            .reads
            .iter()
            .map(|r| (r.pipe.as_raw_fd(), libc::POLLIN));
        let writes = self
            .writes
            .iter()
            .map(|w| (w.pipe.as_raw_fd(), libc::POLLOUT));
        reads
            .chain(writes)
            .map(|(fd, events)| libc::pollfd {
                fd,
                events,
                revents: 0,
            })
            .collect()
    }

    pub(super) fn deadline(&self) -> Option<f64> {
        self.reads.iter().map(|r| r.deadline).reduce(f64::min)
    }

    /// Moves what can be moved through the pipes.
    pub(super) fn pump(&mut self, c: &Connection, queue: &mut VecDeque<Item>) {
        self.writes.retain_mut(|w| !w.finished());
        let mut i = 0;
        while i < self.reads.len() {
            let Some(complete) = self.reads[i].progress() else {
                i += 1;
                continue;
            };
            let read = self.reads.remove(i);
            let bytes = if complete { read.bytes } else { Vec::new() };
            match read.purpose {
                Purpose::Clipboard(request) => {
                    let text = complete.then(|| decode(bytes));
                    queue.push_back(Item::Notice(Notice::Clipboard(request, text)));
                }
                Purpose::Drop {
                    window,
                    position,
                    offer,
                    content,
                } => {
                    if complete && c.version(offer) >= 3 {
                        c.call(offer, wl_data_offer::FINISH, &[]);
                    }
                    self.forget_offer(c, Some(offer));
                    let drop = match content {
                        _ if !complete => Drop::Left,
                        Content::Text => uri::text_dropped(position, decode(bytes)),
                        Content::Files => uri::dropped(position, &bytes),
                        Content::Transfer => {
                            let key = decode(bytes);
                            self.keyed.push(Keyed {
                                window,
                                position,
                                key,
                            });
                            continue;
                        }
                    };
                    queue.push_back(Item::Event(window, Event::Drop(drop)));
                }
            }
        }
    }
}

impl Copy {
    fn destroy(self, c: &Connection) {
        c.end(self.source, wl_data_source::DESTROY);
        if let Some(asked) = self.asked {
            c.destroy(asked);
        }
    }
}

impl Drag {
    /// Tells the other program whether we want something of it.
    fn answer(&self, c: &Connection) {
        const COPY: u32 = 1;
        let Some(offer) = self.offer else { return };
        let (kind, action) = match &self.content {
            Some((_, name)) => (Arg::Text(name), COPY),
            None => (Arg::Null, 0),
        };
        c.call(
            offer,
            wl_data_offer::ACCEPT,
            &[Arg::Uint(self.entered), kind],
        );
        if c.version(offer) >= 3 {
            c.call(offer, wl_data_offer::SET_ACTIONS, &[Arg::Uint(action); 2]);
        }
    }
}

impl Read {
    /// Reads what is there. True when that was all, false when it failed, none when there will be more.
    fn progress(&mut self) -> Option<bool> {
        let mut chunk = [0; 16384];
        loop {
            match self.pipe.read(&mut chunk) {
                Ok(0) => return Some(true),
                Ok(n) if self.bytes.len() + n <= MAX_BYTES => {
                    self.bytes.extend_from_slice(&chunk[..n]);
                    self.deadline = now() + PATIENCE;
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    return (now() >= self.deadline).then_some(false);
                }
                _ => return Some(false),
            }
        }
    }
}

impl Write {
    fn finished(&mut self) -> bool {
        loop {
            let rest = &self.text.as_bytes()[self.done..];
            if rest.is_empty() {
                return true;
            }
            match self.pipe.write(rest) {
                Ok(0) => return true,
                Ok(n) => self.done += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // Anything else means that nobody reads any more.
                Err(e) => return e.kind() != ErrorKind::WouldBlock,
            }
        }
    }
}

/// A pipe from another program: our end, which doesn't block, and theirs.
fn pipe() -> Option<(File, File)> {
    let mut fds = [0; 2];
    // SAFETY: `fds` has room for two. Both are new and belong to nobody else.
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return None;
        }
        let ends = (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1]));
        set_nonblocking(fds[0]);
        Some(ends)
    }
}

fn set_nonblocking(fd: i32) {
    // SAFETY: changing the flags of a descriptor that is open.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
    }
}

/// Text from another program. Some end it with a zero.
fn decode(mut bytes: Vec<u8>) -> String {
    while bytes.last() == Some(&0) {
        bytes.pop();
    }
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

impl Wayland {
    pub(super) fn write_text(&mut self, text: &str) {
        let serial = self.seat.as_ref().map_or(0, |s| s.serial);
        let (Some(manager), Some(device)) = (self.globals.data, self.data.device) else {
            return;
        };
        let text: Rc<str> = text.into();
        if serial == 0 {
            self.data.waiting = Some(text);
            return;
        }
        self.data.waiting = None;
        let c = &self.c;
        let opcode = wl_data_device_manager::CREATE_DATA_SOURCE;
        let source = c.create(manager, opcode, &WL_DATA_SOURCE, &[Arg::New]);
        for kind in TEXT {
            c.call(source, wl_data_source::OFFER, &[Arg::Text(&c_text(kind))]);
        }
        let mark = format!("application/x-mosaic-copy-{:x}", now().to_bits());
        c.call(source, wl_data_source::OFFER, &[Arg::Text(&c_text(&mark))]);
        let args = [Arg::Object(source), Arg::Uint(serial)];
        c.call(device, wl_data_device::SET_SELECTION, &args);
        self.data.wanted = now() + LINGER[0];
        let copy = Copy {
            source,
            text,
            mark,
            asked: Some(c.sync()),
            settled: false,
        };
        if let Some(old) = self.data.copy.replace(copy) {
            old.destroy(c);
        }
    }

    /// The server has taken our copy or refused it.
    pub(super) fn copy_decided(&mut self, e: &Incoming) {
        if let Some(copy) = &mut self.data.copy
            && copy.asked == Some(e.object)
        {
            copy.asked = None;
            // Only the window with the keyboard hears what is on the clipboard now. The others hear it when they get the keyboard.
            copy.settled = self.seat.as_ref().is_some_and(|s| s.focus.is_some());
            self.c.destroy(e.object);
        }
    }

    /// Waits until others have read what was copied just before the program ends.
    pub(super) fn hand_over_copy(&mut self) {
        let start = now();
        // Nobody would get these any more.
        self.data.reads.clear();
        loop {
            self.handle_events();
            let data = &mut self.data;
            data.writes.retain_mut(|w| !w.finished());
            let last = start + LINGER[2];
            let end = match &data.copy {
                _ if !data.writes.is_empty() => last,
                // However often somebody asks.
                Some(_) => data.wanted.min(last),
                None => return,
            };
            let left = end - now();
            if left <= 0.0 {
                return;
            }
            self.c.flush();
            let mut fds = self.data.transfers();
            fds.push(libc::pollfd {
                fd: self.c.descriptor(),
                events: libc::POLLIN,
                revents: 0,
            });
            let (count, left) = (fds.len() as libc::nfds_t, left.ceil() as i32);
            // SAFETY: `fds` is valid for its length.
            unsafe { libc::poll(fds.as_mut_ptr(), count, left) };
            if !self.c.read() {
                return;
            }
        }
    }

    /// There was a key or a button at last.
    pub(super) fn offer_waiting_copy(&mut self) {
        if let Some(text) = self.data.waiting.take() {
            self.write_text(&text);
        }
    }

    pub(super) fn on_data_source(&mut self, e: &Incoming) {
        match e.opcode {
            wl_data_source::ON_SEND => {
                // SAFETY: the descriptor came with the event and is ours.
                let pipe = unsafe { File::from_raw_fd(e.int(1)) };
                set_nonblocking(e.int(1));
                if let Some(copy) = &self.data.copy
                    && copy.source == e.object
                {
                    if self.data.writes.len() == MOST_READERS {
                        self.data.writes.remove(0);
                    }
                    self.data.writes.push(Write {
                        pipe,
                        text: copy.text.clone(),
                        done: 0,
                    });
                    self.data.wanted = now() + LINGER[1];
                }
            }
            // Something else was copied.
            wl_data_source::ON_CANCELLED => {
                if let Some(copy) = self.data.copy.take_if(|copy| copy.source == e.object) {
                    copy.destroy(&self.c);
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_data_offer(&mut self, e: &Incoming) {
        if e.opcode == wl_data_offer::ON_OFFER
            && let Some(offer) = self.data.offers.iter_mut().find(|o| o.proxy == e.object)
            && offer.types.len() < 256
        {
            offer.types.extend(e.text(0).map(str::to_owned));
        }
    }

    pub(super) fn on_data_device(&mut self, e: &Incoming) {
        let (c, data) = (&self.c, &mut self.data);
        if data.device != Some(e.object) {
            return;
        }
        match e.opcode {
            wl_data_device::ON_DATA_OFFER => {
                data.offers.extend(e.object(0).map(|proxy| Offer {
                    proxy,
                    types: Vec::new(),
                }));
            }
            wl_data_device::ON_SELECTION => {
                let old = std::mem::replace(&mut data.selection, e.object(0));
                if old != data.selection {
                    data.forget_offer(c, old);
                }
                if let Some(copy) = &mut data.copy {
                    copy.settled = copy.asked.is_none();
                }
            }
            wl_data_device::ON_ENTER => {
                let offer = e.object(4);
                let Some(w) = self.windows.iter().find(|w| Some(w.surface) == e.object(1)) else {
                    // Over a title bar, or gone.
                    data.forget_offer(c, offer);
                    return;
                };
                let drag = Drag {
                    window: w.id,
                    offer,
                    entered: e.uint(0),
                    content: data.content(offer),
                    position: Point::new(e.fixed(2), e.fixed(3)),
                };
                drag.answer(c);
                let over = Drop::Over(drag.position);
                self.common.event(drag.window, Event::Drop(over));
                data.drag = Some(drag);
            }
            wl_data_device::ON_MOTION => {
                if let Some(drag) = &mut data.drag {
                    drag.position = Point::new(e.fixed(1), e.fixed(2));
                    // Every time, because GNOME also takes a late answer from the window where it was before.
                    drag.answer(c);
                    let over = Drop::Over(drag.position);
                    self.common.event(drag.window, Event::Drop(over));
                }
            }
            wl_data_device::ON_LEAVE => {
                if let Some(drag) = data.drag.take() {
                    data.forget_offer(c, drag.offer);
                    self.common.event(drag.window, Event::Drop(Drop::Left));
                }
            }
            wl_data_device::ON_DROP => {
                let Some(drag) = data.drag.take() else { return };
                let asked = match (drag.offer, &drag.content) {
                    (Some(offer), Some((content, kind))) => {
                        let purpose = Purpose::Drop {
                            window: drag.window,
                            position: drag.position,
                            offer,
                            content: *content,
                        };
                        data.receive(c, offer, kind, purpose)
                    }
                    _ => false,
                };
                if !asked {
                    data.forget_offer(c, drag.offer);
                    self.common.event(drag.window, Event::Drop(Drop::Left));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pipe: File) -> Read {
        Read {
            pipe,
            bytes: Vec::new(),
            purpose: Purpose::Clipboard(RequestId(1)),
            deadline: now() + 50.0,
        }
    }

    #[test]
    fn text_larger_than_a_pipe_arrives_whole() {
        let text: Rc<str> = "0123456789".repeat(50_000).into();
        let (ours, theirs) = pipe().unwrap();
        set_nonblocking(theirs.as_raw_fd());
        let mut read = read(ours);
        let mut write = Some(Write {
            pipe: theirs,
            text: text.clone(),
            done: 0,
        });
        loop {
            if write.as_mut().is_some_and(Write::finished) {
                write = None;
            }
            match read.progress() {
                Some(complete) => break assert!(complete),
                None => assert!(write.is_some() || !read.bytes.is_empty()),
            }
        }
        assert_eq!(decode(read.bytes), &*text);
    }

    #[test]
    fn silent_programs_are_given_up() {
        let (ours, _theirs) = pipe().unwrap();
        let mut read = read(ours);
        assert_eq!(read.progress(), None);
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(read.progress(), Some(false));
    }

    #[test]
    fn a_reader_that_went_away_ends_the_transfer() {
        let (ours, theirs) = pipe().unwrap();
        drop(ours);
        let mut write = Write {
            pipe: theirs,
            text: "x".into(),
            done: 0,
        };
        assert!(write.finished());
    }

    #[test]
    fn bad_bytes_and_final_zeros() {
        assert_eq!(decode(b"a\0b\0\0".to_vec()), "a\0b");
        assert_eq!(decode(vec![0xff, b'a']), "\u{fffd}a");
    }
}
