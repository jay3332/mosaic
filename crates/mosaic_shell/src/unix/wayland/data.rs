//! The clipboard, what is selected with the mouse, and files dragged in from other programs.

use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _};
use std::rc::Rc;

use super::Wayland;
use super::board::{self, Board};
use super::ffi::{Arg, Connection, Incoming, Proxy};
use super::protocol::*;
use super::window::text as c_text;
use crate::event::{Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::platform::portal::{self, Keyed};
use crate::platform::{Item, Place, now, uri};

const FILES: &str = "text/uri-list";
/// Files for programs that may not open those of others. The content is a key.
const FILE_TRANSFER: &str = "application/vnd.portal.filetransfer";
/// How long another program may be silent, in milliseconds.
const PATIENCE: f64 = 5000.0;
/// More than anybody means to paste.
const MAX_BYTES: usize = 256 << 20;
/// How many programs may read what we have copied at the same time. Some never do, and a program can't have many files open.
const MOST_READERS: usize = 64;
/// How long the program lives on when it ends, so that a clipboard manager gets what was copied just now, in milliseconds: after somebody has
/// asked for it (they ask several times), and for those that are still reading.
const LINGER: [f64; 2] = [200.0, 2000.0];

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
    Paste(RequestId),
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

pub(super) struct Data {
    pub(super) clipboard: Board,
    pub(super) primary: Board,
    /// What the server calls the protocol for what is selected with the mouse. A program that never asks for that doesn't even connect to it.
    primary_name: Option<u32>,
    /// Who wants to know what is selected, while the server may still have to tell us.
    asked: Vec<(Proxy, RequestId)>,
    drag: Option<Drag>,
    reads: Vec<Read>,
    writes: Vec<Write>,
    /// Dropped files that the portal has to give us.
    pub(super) keyed: Vec<Keyed>,
}

impl Data {
    pub(super) fn new(manager: Option<Proxy>, primary_name: Option<u32>) -> Self {
        Self {
            clipboard: Board::new(&board::CLIPBOARD, manager),
            primary: Board::new(&board::PRIMARY, None),
            primary_name,
            asked: Vec::new(),
            drag: None,
            reads: Vec::new(),
            writes: Vec::new(),
            keyed: Vec::new(),
        }
    }

    pub(super) fn connect(&mut self, c: &Connection, seat: Proxy) {
        self.clipboard.connect(c, seat);
        self.primary.connect(c, seat);
    }

    pub(super) fn disconnect(&mut self, c: &Connection) {
        self.clipboard.disconnect(c);
        self.primary.disconnect(c);
        self.drag = None;
        self.reads.clear();
        self.writes.clear();
        self.keyed.clear();
    }

    fn board(&mut self, place: Place) -> &mut Board {
        match place {
            Place::Clipboard => &mut self.clipboard,
            Place::Primary => &mut self.primary,
        }
    }

    /// What we want of something that is dragged over a window, and its name.
    fn content(&self, offer: Option<Proxy>) -> Option<(Content, CString)> {
        let has = |name: &str| self.clipboard.types(offer).iter().any(|t| t == name);
        let (content, name) = if portal::is_sandboxed() && has(FILE_TRANSFER) {
            (Content::Transfer, FILE_TRANSFER)
        } else if has(FILES) {
            (Content::Files, FILES)
        } else {
            (Content::Text, self.clipboard.text_type(offer)?)
        };
        Some((content, c_text(name)))
    }

    /// Asks for what is offered. `message` is the number of the request for that.
    fn receive(
        &mut self,
        c: &Connection,
        (offer, message): (Proxy, u32),
        kind: &CStr,
        purpose: Purpose,
    ) -> bool {
        let Some((pipe, theirs)) = pipe() else {
            return false;
        };
        let args = [Arg::Text(kind), Arg::Int(theirs.as_raw_fd())];
        c.call(offer, message, &args);
        self.reads.push(Read {
            pipe,
            bytes: Vec::new(),
            purpose,
            deadline: now() + PATIENCE,
        });
        true
    }

    /// Reads what other programs have copied or selected.
    fn paste(
        &mut self,
        c: &Connection,
        place: Place,
        request: RequestId,
        queue: &mut VecDeque<Item>,
    ) {
        let board = self.board(place);
        let kind = board.text_type(board.selection).map(c_text);
        let asked = match (board.selection, kind) {
            (Some(offer), Some(kind)) => {
                let offer = (offer, board.messages.receive);
                self.receive(c, offer, &kind, Purpose::Paste(request))
            }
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
                Purpose::Paste(request) => {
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
                    self.clipboard.forget_offer(c, Some(offer));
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
    /// Connects to the protocol for what is selected with the mouse, the first time that the program wants it. The server tells what is selected
    /// now, if one of our windows has the keyboard.
    fn use_primary(&mut self) {
        let data = &mut self.data;
        if let (None, Some(name)) = (data.primary.manager, data.primary_name) {
            let interface = &ZWP_PRIMARY_SELECTION_DEVICE_MANAGER_V1;
            data.primary.manager = Some(self.c.bind(self.registry, name, interface, 1));
            if let Some(seat) = &self.seat {
                data.primary.connect(&self.c, seat.proxy);
            }
        }
    }

    pub(super) fn write_text(&mut self, place: Place, text: &str) {
        if place == Place::Primary {
            self.use_primary();
        }
        let serial = self.seat.as_ref().map_or(0, |s| s.serial);
        self.data.board(place).write(&self.c, text, serial);
    }

    pub(super) fn read_text(&mut self, place: Place, request: RequestId) {
        if place == Place::Primary {
            self.use_primary();
        }
        let (c, data) = (&self.c, &mut self.data);
        let board = data.board(place);
        if let Some(text) = board.own_text() {
            let text = Some(text.to_string());
            self.common.notice(Notice::Clipboard(request, text));
        } else if place == Place::Primary && board.device.is_some() && board.selection.is_none() {
            // It is on its way when the program asks for the first time, and when the click for it has brought the keyboard here.
            data.asked.push((c.sync(), request));
        } else {
            data.paste(c, place, request, &mut self.common.queue);
        }
    }

    /// The server has answered a question of ours.
    pub(super) fn on_answer(&mut self, e: &Incoming) {
        let (c, data) = (&self.c, &mut self.data);
        // Only the window with the keyboard hears what is there.
        let has_focus = self.seat.as_ref().is_some_and(|s| s.focus.is_some());
        data.clipboard.copy_decided(c, e.object, has_focus);
        data.primary.copy_decided(c, e.object, has_focus);
        if let Some(i) = data.asked.iter().position(|a| a.0 == e.object) {
            let (proxy, request) = data.asked.remove(i);
            data.paste(c, Place::Primary, request, &mut self.common.queue);
            c.destroy(proxy);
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
            let last = start + LINGER[1];
            let end = match &data.clipboard.copy {
                _ if !data.writes.is_empty() => last,
                // However often somebody asks.
                Some(_) => data.clipboard.wanted.min(last),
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
        for place in [Place::Clipboard, Place::Primary] {
            if let Some(text) = self.data.board(place).waiting.take() {
                self.write_text(place, &text);
            }
        }
    }

    pub(super) fn on_source(&mut self, place: Place, e: &Incoming) {
        let board = self.data.board(place);
        let copy = board.copy.as_ref().filter(|copy| copy.source == e.object);
        if e.opcode == board.messages.on_send {
            // SAFETY: the descriptor came with the event and is ours.
            let pipe = unsafe { File::from_raw_fd(e.int(1)) };
            set_nonblocking(e.int(1));
            if let Some(copy) = copy {
                let text = copy.text.clone();
                board.wanted = now() + LINGER[0];
                let writes = &mut self.data.writes;
                if writes.len() == MOST_READERS {
                    writes.remove(0);
                }
                writes.push(Write {
                    pipe,
                    text,
                    done: 0,
                });
            }
        } else if e.opcode == board.messages.on_cancelled && copy.is_some() {
            // Something else was copied.
            board.drop_copy(&self.c);
        }
    }

    pub(super) fn on_primary_device(&mut self, e: &Incoming) {
        let board = &mut self.data.primary;
        if board.device != Some(e.object) {
            return;
        }
        match e.opcode {
            zwp_primary_selection_device_v1::ON_DATA_OFFER => board.on_offer(e),
            zwp_primary_selection_device_v1::ON_SELECTION => board.on_selection(&self.c, e),
            _ => {}
        }
    }

    pub(super) fn on_data_device(&mut self, e: &Incoming) {
        let (c, data) = (&self.c, &mut self.data);
        if data.clipboard.device != Some(e.object) {
            return;
        }
        match e.opcode {
            wl_data_device::ON_DATA_OFFER => data.clipboard.on_offer(e),
            wl_data_device::ON_SELECTION => data.clipboard.on_selection(c, e),
            wl_data_device::ON_ENTER => {
                let offer = e.object(4);
                let Some(w) = self.windows.iter().find(|w| Some(w.surface) == e.object(1)) else {
                    // Over a title bar, or gone.
                    data.clipboard.forget_offer(c, offer);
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
                    data.clipboard.forget_offer(c, drag.offer);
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
                        let offer = (offer, wl_data_offer::RECEIVE);
                        data.receive(c, offer, kind, purpose)
                    }
                    _ => false,
                };
                if !asked {
                    data.clipboard.forget_offer(c, drag.offer);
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
            purpose: Purpose::Paste(RequestId(1)),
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
