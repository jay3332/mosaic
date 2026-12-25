//! The clipboard, what is selected with the mouse, and files dragged in from other programs.

use std::collections::VecDeque;
use std::ffi::CString;
use std::fs::File;
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::fd::{AsRawFd as _, FromRawFd as _};
use std::rc::Rc;
use std::sync::Arc;

use super::Wayland;
use super::board::{self, Board};
use super::ffi::{Arg, Connection, Incoming, Proxy};
use super::protocol::*;
use super::window::text as c_text;
use crate::clipboard::MAX_BYTES;
use crate::event::{Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::platform::exchange::{
    self, Arrived, Copied, Done, Keyed, Piece, Plain, TEXT, TypesDone,
};
use crate::platform::{Item, Place, now};

/// How long another program may be silent, in milliseconds.
const PATIENCE: f64 = 5000.0;
/// The same when it may have to make what we want first.
const MORE_PATIENCE: f64 = 20_000.0;
/// How long it may take for everything, however often it says something.
const LONGEST: f64 = 120_000.0;
/// How many bytes go through a pipe before the windows have their turn again.
const PER_TURN: usize = 1 << 20;
/// How many programs may read what we have copied at the same time. Some never do, and a program can't have many files open.
const MOST_READERS: usize = 64;
/// How long the program lives on when it ends, so that a clipboard manager gets what was copied just now, in milliseconds: after somebody has
/// asked for it (they ask several times), for those that are still reading, and for those that wait for something that has to be made.
const LINGER: [f64; 3] = [200.0, 2000.0, 10_000.0];

/// Something being dragged over a window.
struct Drag {
    window: WindowId,
    offer: Option<Proxy>,
    /// The number of its arrival, and the type that we want of it.
    entered: u32,
    kind: Option<CString>,
    position: Point,
}

/// Something that arrives.
struct Read {
    from: From,
    bytes: Vec<u8>,
    /// The place of its type among those that were asked for.
    index: usize,
    done: Done,
    /// What was dropped, which ends then.
    dropped: Option<Proxy>,
    patience: f64,
    deadline: f64,
    end: f64,
}

enum From {
    Pipe(File),
    /// From this program itself, which may still have to make it.
    Us(Arc<Piece>),
}

struct Write {
    pipe: File,
    piece: Arc<Piece>,
    done: usize,
}

pub(super) struct Data {
    pub(super) clipboard: Board,
    pub(super) primary: Board,
    drag: Option<Drag>,
    reads: Vec<Read>,
    writes: Vec<Write>,
    /// Dropped files that the portal has to give us.
    pub(super) keyed: Vec<Keyed>,
}

impl Data {
    /// With the managers of both, if the server has them and the program wants them.
    pub(super) fn new(clipboard: Option<Proxy>, primary: Option<Proxy>) -> Self {
        Self {
            clipboard: Board::new(&board::CLIPBOARD, clipboard),
            primary: Board::new(&board::PRIMARY, primary),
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
        // What was asked for still comes through its pipe.
        for read in &mut self.reads {
            read.dropped = None;
        }
        self.writes.clear();
    }

    fn board(&mut self, place: Place) -> &mut Board {
        match place {
            Place::Clipboard => &mut self.clipboard,
            Place::Primary => &mut self.primary,
        }
    }

    /// Asks for what is offered under this name, which has this place among those that can be used. `message` is the number of the request for that.
    /// None when it was asked for, and what has to be told otherwise.
    fn receive(
        &mut self,
        c: &Connection,
        (offer, message): (Proxy, u32),
        (index, kind): (usize, CString),
        patience: f64,
        done: Done,
    ) -> Option<Done> {
        let Some((pipe, theirs)) = pipe() else {
            return Some(done);
        };
        let args = [Arg::Text(&kind), Arg::Int(theirs.as_raw_fd())];
        c.call(offer, message, &args);
        self.reads
            .push(Read::new(From::Pipe(pipe), index, patience, done));
        None
    }

    pub(super) fn transfers(&self) -> Vec<libc::pollfd> {
        let reads = self.reads.iter().filter_map(|r| match &r.from {
            From::Pipe(pipe) => Some((pipe.as_raw_fd(), libc::POLLIN)),
            From::Us(_) => None,
        });
        // The others have nothing to write yet. The loop turns when they do.
        let made = self.writes.iter().filter(|w| w.piece.get().is_some());
        let writes = made.map(|w| (w.pipe.as_raw_fd(), libc::POLLOUT));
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
        // What is ours and there already doesn't wait.
        let is_there = |r: &Read| matches!(&r.from, From::Us(piece) if piece.get().is_some());
        let when = |r: &Read| if is_there(r) { 0.0 } else { r.deadline };
        self.reads.iter().map(when).reduce(f64::min)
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
            if let Some(offer) = read.dropped {
                if complete && c.version(offer) >= 3 {
                    c.call(offer, wl_data_offer::FINISH, &[]);
                }
                self.clipboard.forget_offer(c, Some(offer));
            }
            match (read.done)(complete.then_some((read.index, read.bytes))) {
                Arrived::Told(item) => queue.push_back(item),
                Arrived::Keyed(files) => self.keyed.push(files),
            }
        }
    }
}

impl Drag {
    /// Tells the other program whether we want something of it.
    fn answer(&self, c: &Connection) {
        const COPY: u32 = 1;
        let Some(offer) = self.offer else { return };
        let (kind, action) = match &self.kind {
            Some(name) => (Arg::Text(name), COPY),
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
    fn new(from: From, index: usize, patience: f64, done: Done) -> Self {
        let now = now();
        Self {
            from,
            bytes: Vec::new(),
            index,
            done,
            dropped: None,
            patience,
            deadline: now + patience,
            end: now + LONGEST,
        }
    }

    /// Reads what is there. True when that was all, false when it failed, none when there will be more.
    fn progress(&mut self) -> Option<bool> {
        let pipe = match &mut self.from {
            From::Pipe(pipe) => pipe,
            From::Us(piece) => {
                return match piece.get() {
                    Some(made) => {
                        self.bytes.extend(made.iter().flatten());
                        Some(made.is_some())
                    }
                    None => (now() >= self.deadline).then_some(false),
                };
            }
        };
        let mut chunk = [0; 16384];
        for _ in 0..PER_TURN / chunk.len() {
            match pipe.read(&mut chunk) {
                Ok(0) => return Some(true),
                Ok(n) if self.bytes.len() + n <= MAX_BYTES => {
                    self.bytes.extend_from_slice(&chunk[..n]);
                    let now = now();
                    if now >= self.end {
                        return Some(false);
                    }
                    self.deadline = (now + self.patience).min(self.end);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    return (now() >= self.deadline).then_some(false);
                }
                _ => return Some(false),
            }
        }
        None
    }
}

impl Write {
    fn finished(&mut self) -> bool {
        let made = match self.piece.get() {
            Some(Some(made)) => made,
            Some(None) => return true,
            None => return false,
        };
        for _ in 0..PER_TURN >> 16 {
            let rest = &made[self.done..];
            if rest.is_empty() {
                return true;
            }
            match self.pipe.write(&rest[..rest.len().min(1 << 16)]) {
                Ok(0) => return true,
                Ok(n) => self.done += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // Anything else means that nobody reads any more.
                Err(e) => return e.kind() != ErrorKind::WouldBlock,
            }
        }
        false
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

impl Wayland {
    pub(super) fn write(&mut self, place: Place, what: Rc<dyn Copied>) {
        let serial = self.seat.as_ref().map_or(0, |s| s.serial);
        self.data.board(place).write(&self.c, what, serial);
    }

    pub(super) fn write_text(&mut self, place: Place, text: &str) {
        self.write(place, Plain::copied(text));
    }

    pub(super) fn read_text(&mut self, place: Place, request: RequestId) {
        let own = self.data.board(place).own();
        if let Some(text) = own.and_then(|own| own.text()) {
            let text = Some(text.to_owned());
            return self.common.notice(Notice::Clipboard(request, text));
        }
        self.read(place, TEXT, PATIENCE, exchange::read_text(request));
    }

    /// Asks for the first of these types that is there.
    fn read(
        &mut self,
        place: Place,
        names: impl IntoIterator<Item = impl AsRef<str>>,
        patience: f64,
        done: Done,
    ) {
        let board = self.data.board(place);
        let left = if let Some(own) = board.own() {
            let types = own.types();
            let find = |name: &str| types.iter().position(|t| *t == name);
            let mut names = names.into_iter().enumerate();
            match names.find_map(|(i, name)| Some((i, find(name.as_ref())?))) {
                Some((index, ours)) => {
                    let from = From::Us(own.give(ours));
                    let read = Read::new(from, index, patience, done);
                    self.data.reads.push(read);
                    None
                }
                None => Some(done),
            }
        } else {
            let kind = board.find(board.selection, names);
            let kind = kind.map(|(i, name)| (i, c_text(name)));
            match (board.selection, kind) {
                (Some(offer), Some(kind)) => {
                    let offer = (offer, board.messages.receive);
                    self.data.receive(&self.c, offer, kind, patience, done)
                }
                _ => Some(done),
            }
        };
        if let Some(done) = left
            && let Arrived::Told(item) = done(None)
        {
            self.common.queue.push_back(item);
        }
    }

    pub(super) fn read_clipboard_types(&mut self, done: TypesDone) {
        let board = &self.data.clipboard;
        let types = match board.own() {
            Some(own) => own.types().into_iter().map(str::to_owned).collect(),
            None => board.types(board.selection).to_vec(),
        };
        self.common.queue.push_back(done(types));
    }

    pub(super) fn read_clipboard_as(&mut self, names: Vec<String>, done: Done) {
        self.read(Place::Clipboard, names, MORE_PATIENCE, done);
    }

    /// The server has answered a question of ours.
    pub(super) fn on_answer(&mut self, e: &Incoming) {
        let (c, data) = (&self.c, &mut self.data);
        // Only the window with the keyboard hears what is there.
        let has_focus = self.seat.as_ref().is_some_and(|s| s.focus.is_some());
        data.clipboard.copy_decided(c, e.object, has_focus);
        data.primary.copy_decided(c, e.object, has_focus);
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
            let making = data.writes.iter().any(|w| w.piece.get().is_none());
            let last = start + LINGER[if making { 2 } else { 1 }];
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
            // Nothing here tells us when something is made.
            let left = if making { left.min(10.0) } else { left };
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
            if let Some(what) = self.data.board(place).waiting.take() {
                self.write(place, what);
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
            let ours = copy.and_then(|copy| {
                let types = copy.what.types();
                let index = types.iter().position(|t| Some(*t) == e.text(0))?;
                Some(copy.what.give(index))
            });
            if let Some(piece) = ours {
                board.wanted = now() + LINGER[0];
                let writes = &mut self.data.writes;
                if writes.len() == MOST_READERS {
                    writes.remove(0);
                }
                writes.push(Write {
                    pipe,
                    piece,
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
                let names = exchange::files().chain(TEXT);
                let kind = data.clipboard.find(offer, names);
                let drag = Drag {
                    window: w.id,
                    offer,
                    entered: e.uint(0),
                    kind: kind.map(|(_, name)| c_text(name)),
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
                let name = drag.kind.as_ref().and_then(|k| k.to_str().ok());
                let done = exchange::dropped(drag.window, drag.position, name.unwrap_or_default());
                let left = match (drag.offer, drag.kind) {
                    (Some(offer), Some(kind)) => {
                        let from = (offer, wl_data_offer::RECEIVE);
                        data.receive(c, from, (0, kind), PATIENCE, done)
                    }
                    _ => Some(done),
                };
                if left.is_some() {
                    data.clipboard.forget_offer(c, drag.offer);
                    self.common.event(drag.window, Event::Drop(Drop::Left));
                } else if let Some(read) = data.reads.last_mut() {
                    read.dropped = drag.offer;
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
        Read::new(From::Pipe(pipe), 0, 50.0, exchange::read_text(RequestId(1)))
    }

    fn piece(text: &str) -> Arc<Piece> {
        Plain::copied(text).give(0)
    }

    #[test]
    fn text_larger_than_a_pipe_arrives_whole() {
        let text = "0123456789".repeat(50_000);
        let (ours, theirs) = pipe().unwrap();
        set_nonblocking(theirs.as_raw_fd());
        let mut read = read(ours);
        let mut write = Some(Write {
            pipe: theirs,
            piece: piece(&text),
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
        assert_eq!(read.bytes, text.as_bytes());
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
            piece: piece("x"),
            done: 0,
        };
        assert!(write.finished());
    }

    #[test]
    fn programs_that_never_stop_are_given_up() {
        let (ours, mut theirs) = pipe().unwrap();
        let mut read = read(ours);
        read.end = now() + 20.0;
        let mut turns = 0;
        while read.progress().is_none() {
            theirs.write_all(b"x").unwrap();
            turns += 1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(turns < 20, "{turns}");
    }

    #[test]
    fn nothing_is_written_before_it_is_made() {
        let (ours, theirs) = pipe().unwrap();
        let piece = Arc::new(Piece::new());
        let mut write = Write {
            pipe: theirs,
            piece: piece.clone(),
            done: 0,
        };
        assert!(!write.finished());
        piece.set(Some(b"late".to_vec())).unwrap();
        assert!(write.finished());
        drop(write);
        let mut read = read(ours);
        assert_eq!(read.progress(), Some(true));
        assert_eq!(read.bytes, b"late");
    }
}
