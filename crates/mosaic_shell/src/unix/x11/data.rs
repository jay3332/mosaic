//! The clipboard, what is selected with the mouse, and files dragged in from other programs. On X11 all are conversations between programs.

use std::collections::VecDeque;
use std::ffi::c_long;
use std::rc::Rc;
use std::sync::Arc;

use super::connection::Connection;
use super::ffi::*;
use crate::clipboard::MAX_BYTES;
use crate::event::{Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::platform::exchange::{
    self, Arrived, Copied, Done, FILE_TRANSFER, FILES, Keyed, Piece, Plain, TEXT, TypesDone,
};
use crate::platform::{Item, Place, now};

/// How long another program may take to answer, in milliseconds.
const PATIENCE: f64 = 3000.0;
/// The same when it may have to make what we want first.
pub(super) const MORE_PATIENCE: f64 = 20_000.0;
/// How long it may take for everything, however often it says something.
const LONGEST: f64 = 120_000.0;
/// How many programs may read what we have copied at the same time. Some never do.
const MOST_READERS: usize = 64;
/// How many types something may have.
const MOST_TYPES: usize = 256;

/// Something being received: at once, or in pieces when it is large.
struct Transfer {
    property: Atom,
    target: Atom,
    data: Vec<u8>,
    in_pieces: bool,
    patience: f64,
    deadline: f64,
    end: f64,
}

/// Something large being sent in pieces.
struct Sending {
    to: Window,
    property: Atom,
    target: Atom,
    data: Bytes,
    sent: usize,
    deadline: f64,
}

/// What another program gets of something that we have copied.
enum Bytes {
    Shared(Arc<Piece>),
    /// In the letters of Western Europe, for very old programs.
    Latin(Vec<u8>),
}

impl Bytes {
    /// None when it is still being made, or couldn't be.
    fn get(&self) -> Option<&[u8]> {
        match self {
            Self::Shared(piece) => piece.get()?.as_deref(),
            Self::Latin(bytes) => Some(bytes),
        }
    }
}

/// Another program that wants something that is still being made.
struct Waiting {
    reply: XSelectionEvent,
    /// What has to go where: a type, a property, and the content.
    parts: Vec<(Atom, Atom, Arc<Piece>)>,
    /// All types and properties, when it has asked for several at once.
    pairs: Option<Vec<Atom>>,
    deadline: f64,
}

/// What we can say to a program that asks.
enum Answer {
    Given,
    Refused,
    /// It is being made.
    Later(Arc<Piece>),
}

/// Something being dragged over one of our windows.
struct Drag {
    source: Window,
    version: c_long,
    window: Window,
    id: WindowId,
    /// The type that we want, and its name.
    target: Option<(Atom, &'static str)>,
    position: Point,
    dropped: Option<Time>,
}

/// Something that we have copied.
struct Copy {
    what: Rc<dyn Copied>,
    /// Its types as numbers.
    types: Vec<Atom>,
}

/// What the program wants to know of a place.
enum Ask {
    Types(TypesDone),
    /// The first of these types that is there. Those before `next` aren't.
    Content {
        types: Vec<Atom>,
        next: usize,
        patience: f64,
        done: Done,
    },
}

/// A place that something is pasted from.
struct Board {
    selection: Atom,
    /// Where others put their content for us.
    property: Atom,
    /// What is there, if it is ours.
    copy: Option<Copy>,
    owned_since: Time,
    /// The first is being asked at the moment.
    asked: VecDeque<Ask>,
    read: Option<Transfer>,
}

/// What an answer from another program is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum For {
    Paste(Place),
    Drop,
}

const EACH: [For; 3] = [
    For::Paste(Place::Clipboard),
    For::Paste(Place::Primary),
    For::Drop,
];

pub(super) struct Data {
    /// A window nobody sees, which owns what we copy and receives data. It outlives all others.
    helper: Window,
    /// In the order of [`Place`].
    boards: [Board; 2],
    drag: Option<Drag>,
    drop: Option<Transfer>,
    sending: Vec<Sending>,
    waiting: Vec<Waiting>,
    /// Dropped files that the portal has to give us.
    pub(super) keyed: Vec<Keyed>,
}

impl Board {
    fn new(selection: Atom, property: Atom) -> Self {
        Self {
            selection,
            property,
            copy: None,
            owned_since: 0,
            asked: VecDeque::new(),
            read: None,
        }
    }
}

impl Data {
    pub(super) fn new(c: &Connection) -> Self {
        // SAFETY: a window of the default kind that is never shown. Zero is valid for the attributes, of which only one is read.
        let helper = unsafe {
            let mut attributes: XSetWindowAttributes = std::mem::zeroed();
            attributes.event_mask = PropertyChangeMask;
            (c.x.XCreateWindow)(
                c.display,
                c.root,
                -10,
                -10,
                1,
                1,
                0,
                0,
                2, // InputOnly
                std::ptr::null_mut(),
                CWEventMask,
                &raw mut attributes,
            )
        };
        Self {
            helper,
            boards: [
                Board::new(c.atoms.CLIPBOARD, c.atoms.MOSAIC_CLIPBOARD),
                // The property has the same name, which every server knows.
                Board::new(XA_PRIMARY, XA_PRIMARY),
            ],
            drag: None,
            drop: None,
            sending: Vec::new(),
            waiting: Vec::new(),
            keyed: Vec::new(),
        }
    }

    pub(super) fn write(&mut self, c: &Connection, place: Place, text: &str, time: Time) {
        // These are known, so that copying text asks the server nothing.
        let a = &c.atoms;
        let types = [
            a.TEXT_PLAIN_UTF8,
            a.UTF8_STRING,
            a.TEXT_PLAIN,
            a.TEXT,
            XA_STRING,
        ];
        self.copy(c, place, Plain::copied(text), types.to_vec(), time);
    }

    /// Puts something of ours there. `types` are the numbers of its types.
    pub(super) fn copy(
        &mut self,
        c: &Connection,
        place: Place,
        what: Rc<dyn Copied>,
        types: Vec<Atom>,
        time: Time,
    ) {
        let board = &mut self.boards[place as usize];
        board.copy = Some(Copy { what, types });
        board.owned_since = time;
        // SAFETY: the window exists.
        unsafe { (c.x.XSetSelectionOwner)(c.display, board.selection, self.helper, time) };
    }

    pub(super) fn read(
        &mut self,
        c: &Connection,
        place: Place,
        request: RequestId,
        queue: &mut VecDeque<Item>,
    ) {
        let board = &mut self.boards[place as usize];
        if let Some(text) = board.copy.as_ref().and_then(|copy| copy.what.text()) {
            let text = Some(text.to_owned());
            queue.push_back(Item::Notice(Notice::Clipboard(request, text)));
            return;
        }
        // Very old programs only know Latin-1.
        let types = vec![c.atoms.UTF8_STRING, XA_STRING];
        self.read_as(c, place, types, PATIENCE, exchange::read_text(request));
    }

    /// Asks for the first of these types that is there, also this program itself.
    pub(super) fn read_as(
        &mut self,
        c: &Connection,
        place: Place,
        types: Vec<Atom>,
        patience: f64,
        done: Done,
    ) {
        self.ask(
            c,
            place,
            Ask::Content {
                types,
                next: 0,
                patience,
                done,
            },
        );
    }

    pub(super) fn read_types(&mut self, c: &Connection, place: Place, done: TypesDone) {
        self.ask(c, place, Ask::Types(done));
    }

    fn ask(&mut self, c: &Connection, place: Place, ask: Ask) {
        let board = &mut self.boards[place as usize];
        board.asked.push_back(ask);
        if board.read.is_none() {
            self.start_read(c, place);
        }
    }

    /// Asks the owner for what the program wants next.
    fn start_read(&mut self, c: &Connection, place: Place) {
        let board = &self.boards[place as usize];
        let (target, patience) = match board.asked.front() {
            Some(Ask::Types(_)) => (c.atoms.TARGETS, PATIENCE),
            Some(Ask::Content {
                types,
                next,
                patience,
                ..
            }) => (types[*next], *patience),
            None => return,
        };
        let (selection, property) = (board.selection, board.property);
        let transfer = self.convert(c, selection, target, property, 0, patience);
        self.boards[place as usize].read = Some(transfer);
    }

    fn slot(&mut self, what: For) -> &mut Option<Transfer> {
        match what {
            For::Paste(place) => &mut self.boards[place as usize].read,
            For::Drop => &mut self.drop,
        }
    }

    /// Nobody answers. What was asked for meanwhile would wait for the same program.
    fn fail(&mut self, c: &Connection, what: For, queue: &mut VecDeque<Item>) {
        match what {
            For::Paste(place) => {
                for ask in std::mem::take(&mut self.boards[place as usize].asked) {
                    self.told(c, ask, None, queue);
                }
                self.finish_read(c, place);
            }
            For::Drop => self.finish_drop(c, None, queue),
        }
    }

    fn convert(
        &self,
        c: &Connection,
        selection: Atom,
        target: Atom,
        property: Atom,
        time: Time,
        patience: f64,
    ) -> Transfer {
        // SAFETY: the window exists.
        unsafe {
            (c.x.XDeleteProperty)(c.display, self.helper, property);
            (c.x.XConvertSelection)(c.display, selection, target, property, self.helper, time);
        }
        let now = now();
        Transfer {
            property,
            target,
            data: Vec::new(),
            in_pieces: false,
            patience,
            deadline: now + patience,
            end: now + LONGEST,
        }
    }

    /// Tells the program what was there.
    fn told(
        &mut self,
        c: &Connection,
        ask: Ask,
        bytes: Option<Vec<u8>>,
        queue: &mut VecDeque<Item>,
    ) {
        match ask {
            Ask::Types(done) => {
                let atoms = bytes.as_deref().map(longs).unwrap_or_default();
                let atoms = &atoms[..atoms.len().min(MOST_TYPES)];
                queue.push_back(done(c.atom_names(atoms)));
            }
            Ask::Content { next, done, .. } => {
                self.arrived(done(bytes.map(|bytes| (next, bytes))), queue);
            }
        }
    }

    fn arrived(&mut self, what: Arrived, queue: &mut VecDeque<Item>) {
        match what {
            Arrived::Told(item) => queue.push_back(item),
            Arrived::Keyed(files) => self.keyed.push(files),
        }
    }

    /// The program has its answer, and the next question can be asked.
    fn finish_read(&mut self, c: &Connection, place: Place) {
        let board = &mut self.boards[place as usize];
        board.read = None;
        // SAFETY: the window exists.
        unsafe { (c.x.XDeleteProperty)(c.display, self.helper, board.property) };
        self.start_read(c, place);
    }

    /// The next time to give up on somebody.
    pub(super) fn deadline(&self) -> Option<f64> {
        let reads = self.boards.iter().filter_map(|b| b.read.as_ref());
        reads
            .chain(&self.drop)
            .map(|t| t.deadline)
            .chain(self.sending.iter().map(|s| s.deadline))
            .chain(self.waiting.iter().map(|w| w.deadline))
            .reduce(f64::min)
    }

    pub(super) fn give_up(&mut self, c: &Connection, now: f64, queue: &mut VecDeque<Item>) {
        for what in EACH {
            let transfer = self.slot(what).as_ref();
            if transfer.is_some_and(|t| t.deadline <= now) {
                self.fail(c, what, queue);
            }
        }
        self.sending.retain(|s| s.deadline > now);
        self.give_waiting(c, now);
    }

    /// An answer to `XConvertSelection`.
    pub(super) fn on_selection(
        &mut self,
        c: &Connection,
        event: &XSelectionEvent,
        queue: &mut VecDeque<Item>,
    ) {
        if event.any.window != self.helper {
            return;
        }
        let what = if event.selection == c.atoms.XdndSelection {
            For::Drop
        } else if event.selection == XA_PRIMARY {
            For::Paste(Place::Primary)
        } else {
            For::Paste(Place::Clipboard)
        };
        let helper = self.helper;
        let Some(transfer) = self.slot(what) else {
            return;
        };
        if transfer.target != event.target {
            return;
        }
        if event.property == 0 {
            return self.refused(c, what, queue);
        }
        let (kind, data) = c.property(helper, transfer.property, true);
        if kind == c.atoms.INCR {
            // Reading it deleted it, which asks for the first piece.
            transfer.in_pieces = true;
            transfer.deadline = now() + transfer.patience;
        } else if data.len() > MAX_BYTES {
            self.fail(c, what, queue);
        } else {
            transfer.data = data;
            self.received(c, what, queue);
        }
    }

    /// It isn't there as this type, or not at all.
    fn refused(&mut self, c: &Connection, what: For, queue: &mut VecDeque<Item>) {
        let For::Paste(place) = what else {
            return self.finish_drop(c, None, queue);
        };
        let board = &mut self.boards[place as usize];
        if let Some(Ask::Content { types, next, .. }) = board.asked.front_mut()
            && *next + 1 < types.len()
        {
            *next += 1;
            return self.start_read(c, place);
        }
        if let Some(ask) = board.asked.pop_front() {
            self.told(c, ask, None, queue);
        }
        self.finish_read(c, place);
    }

    fn received(&mut self, c: &Connection, what: For, queue: &mut VecDeque<Item>) {
        let Some(mut transfer) = self.slot(what).take() else {
            return;
        };
        if transfer.target == XA_STRING {
            let letters = transfer.data.iter().map(|&b| char::from(b));
            transfer.data = letters.collect::<String>().into_bytes();
        }
        let For::Paste(place) = what else {
            return self.finish_drop(c, Some(transfer.data), queue);
        };
        if let Some(ask) = self.boards[place as usize].asked.pop_front() {
            self.told(c, ask, Some(transfer.data), queue);
        }
        self.finish_read(c, place);
    }

    /// A property changed, here or in a window that receives something large from us.
    pub(super) fn on_property(
        &mut self,
        c: &Connection,
        event: &XPropertyEvent,
        queue: &mut VecDeque<Item>,
    ) {
        let deleted = event.state == PropertyDelete;
        if event.any.window == self.helper && !deleted {
            let helper = self.helper;
            for what in EACH {
                if let Some(transfer) = self.slot(what)
                    && transfer.in_pieces
                    && transfer.property == event.atom
                {
                    let (_, piece) = c.property(helper, event.atom, true);
                    transfer.deadline = (now() + transfer.patience).min(transfer.end);
                    if piece.is_empty() {
                        self.received(c, what, queue);
                    } else if transfer.data.len() + piece.len() > MAX_BYTES {
                        self.fail(c, what, queue);
                    } else {
                        transfer.data.extend_from_slice(&piece);
                    }
                    return;
                }
            }
        } else if deleted {
            self.send_piece(c, event.any.window, event.atom);
        }
    }

    fn send_piece(&mut self, c: &Connection, to: Window, property: Atom) {
        let Some(i) = self
            .sending
            .iter()
            .position(|s| s.to == to && s.property == property)
        else {
            return;
        };
        let s = &mut self.sending[i];
        let data = s.data.get().unwrap_or_default();
        let end = (s.sent + largest_piece(c)).min(data.len());
        c.set_bytes(to, property, s.target, &data[s.sent..end]);
        s.deadline = now() + PATIENCE;
        // An empty piece says that it was the last.
        if s.sent == end {
            self.sending.swap_remove(i);
        } else {
            s.sent = end;
        }
    }

    /// Another program has copied or selected something.
    pub(super) fn on_clear(&mut self, selection: Atom) {
        for board in &mut self.boards {
            if board.selection == selection {
                board.copy = None;
            }
        }
    }

    /// Another program wants what we have copied.
    pub(super) fn on_request(&mut self, c: &Connection, request: &XSelectionRequestEvent) {
        // Old programs leave the property to us.
        let property = if request.property == 0 {
            request.target
        } else {
            request.property
        };
        let board = self
            .boards
            .iter()
            .position(|b| b.selection == request.selection);
        let mut reply = XSelectionEvent {
            any: XAnyEvent {
                type_: SelectionNotify,
                serial: 0,
                send_event: 1,
                display: c.display,
                window: request.requestor,
            },
            selection: request.selection,
            target: request.target,
            property,
            time: request.time,
        };
        let (to, target) = (request.requestor, request.target);
        let mut parts = Vec::new();
        let mut pairs = None;
        let answer = match board {
            None => Answer::Refused,
            Some(i) if target == c.atoms.MULTIPLE => {
                let mut all = c.property_longs(to, property);
                all.truncate(2 * MOST_TYPES);
                for pair in all.as_chunks_mut::<2>().0 {
                    match self.answer(c, i, to, pair[0], pair[1]) {
                        Answer::Given => {}
                        Answer::Refused => pair[1] = 0,
                        Answer::Later(piece) => parts.push((pair[0], pair[1], piece)),
                    }
                }
                pairs = Some(all);
                Answer::Given
            }
            Some(i) => self.answer(c, i, to, target, property),
        };
        match answer {
            Answer::Given => {}
            Answer::Refused => reply.property = 0,
            Answer::Later(piece) => parts.push((target, property, piece)),
        }
        let waiting = Waiting {
            reply,
            parts,
            pairs,
            deadline: now() + LONGEST,
        };
        if waiting.parts.is_empty() {
            return waiting.reply(c);
        }
        if self.waiting.len() == MOST_READERS {
            self.waiting.remove(0);
        }
        self.waiting.push(waiting);
    }

    /// Gives others what has been made meanwhile.
    fn give_waiting(&mut self, c: &Connection, now: f64) {
        let mut i = 0;
        while i < self.waiting.len() {
            let waiting = &mut self.waiting[i];
            let is_late = waiting.deadline <= now;
            let to = waiting.reply.any.window;
            let is_done = |part: &mut (Atom, Atom, Arc<Piece>)| is_late || part.2.get().is_some();
            let made: Vec<_> = waiting.parts.extract_if(.., is_done).collect();
            for (target, property, piece) in made {
                if piece.get().is_some_and(Option::is_some) {
                    self.give(c, to, property, target, piece);
                } else if let Some(pairs) = &mut self.waiting[i].pairs {
                    for pair in pairs.as_chunks_mut::<2>().0 {
                        if *pair == [target, property] {
                            pair[1] = 0;
                        }
                    }
                } else {
                    self.waiting[i].reply.property = 0;
                }
            }
            if self.waiting[i].parts.is_empty() {
                self.waiting.remove(i).reply(c);
            } else {
                i += 1;
            }
        }
    }

    fn answer(
        &mut self,
        c: &Connection,
        board: usize,
        to: Window,
        target: Atom,
        property: Atom,
    ) -> Answer {
        let a = &c.atoms;
        let Some(copy) = &self.boards[board].copy else {
            return Answer::Refused;
        };
        if target == a.TARGETS {
            let own = [a.TARGETS, a.MULTIPLE, a.TIMESTAMP, a.SAVE_TARGETS];
            let all = copy.types.iter().copied().chain(own);
            let list: Vec<c_long> = all.map(|t| t as c_long).collect();
            c.set_property(to, property, XA_ATOM, &list);
        } else if target == a.TIMESTAMP {
            c.set_property(
                to,
                property,
                XA_INTEGER,
                &[self.boards[board].owned_since as c_long],
            );
        } else if let Some(i) = copy.types.iter().position(|&t| t == target) {
            let piece = copy.what.give(i);
            match piece.get() {
                None => return Answer::Later(piece),
                Some(None) => return Answer::Refused,
                Some(Some(_)) => self.give(c, to, property, target, piece),
            }
        } else {
            return Answer::Refused;
        }
        Answer::Given
    }

    /// Gives another program something that is made.
    fn give(
        &mut self,
        c: &Connection,
        to: Window,
        property: Atom,
        target: Atom,
        piece: Arc<Piece>,
    ) {
        let data = if target == XA_STRING {
            let bytes = piece.get().and_then(Option::as_deref).unwrap_or_default();
            let text = String::from_utf8_lossy(bytes);
            let letters = text.chars().map(|ch| u8::try_from(ch).unwrap_or(b'?'));
            Bytes::Latin(letters.collect())
        } else {
            Bytes::Shared(piece)
        };
        // TEXT lets the owner choose.
        let target = if target == c.atoms.TEXT {
            c.atoms.UTF8_STRING
        } else {
            target
        };
        let bytes = data.get().unwrap_or_default();
        if bytes.len() <= largest_piece(c) {
            c.set_bytes(to, property, target, bytes);
            return;
        }
        // SAFETY: an error because the window is gone is ignored.
        unsafe { (c.x.XSelectInput)(c.display, to, PropertyChangeMask) };
        c.set_property(to, property, c.atoms.INCR, &[bytes.len() as c_long]);
        if self.sending.len() == MOST_READERS {
            self.sending.remove(0);
        }
        self.sending.push(Sending {
            to,
            property,
            target,
            data,
            sent: 0,
            deadline: now() + PATIENCE,
        });
    }

    /// Whether what is on the clipboard should be handed to the desktop, because we are about to end.
    pub(super) fn hand_over(&mut self, c: &Connection) -> bool {
        if self.boards[Place::Clipboard as usize].copy.is_none() {
            return false;
        }
        // SAFETY: the window exists.
        let manager = unsafe { (c.x.XGetSelectionOwner)(c.display, c.atoms.CLIPBOARD_MANAGER) };
        if manager == 0 {
            return false;
        }
        let transfer = self.convert(
            c,
            c.atoms.CLIPBOARD_MANAGER,
            c.atoms.SAVE_TARGETS,
            c.atoms.MOSAIC_CLIPBOARD,
            0,
            PATIENCE,
        );
        self.boards[Place::Clipboard as usize].read = Some(transfer);
        true
    }

    /// Whether the desktop has taken it, or refused.
    pub(super) fn is_handed_over(&self) -> bool {
        self.boards.iter().all(|b| b.read.is_none()) && self.sending.is_empty()
    }

    /// Whether somebody waits for something that is still being made.
    pub(super) fn is_making(&self) -> bool {
        !self.waiting.is_empty()
    }

    // Dragging, after the specification "Drag-and-Drop Protocol for the X Window System", version 5.

    /// A message of the protocol. `find` gives the window it is for, and `translate` turns a position on the screen into one in it.
    pub(super) fn on_drag_message(
        &mut self,
        c: &Connection,
        id: WindowId,
        event: &XClientMessageEvent,
        translate: impl FnOnce(i32, i32) -> Point,
        queue: &mut VecDeque<Item>,
    ) -> bool {
        let a = &c.atoms;
        let source = event.data[0] as Window;
        let kind = event.message_type;
        if kind == a.XdndEnter {
            let version = event.data[1] >> 24;
            let offered = if event.data[1] & 1 != 0 {
                c.property_longs(source, a.XdndTypeList)
            } else {
                event.data[2..5].iter().map(|&t| t as Atom).collect()
            };
            let find = |name| {
                let atom = match name {
                    FILE_TRANSFER => a.FILE_TRANSFER,
                    FILES => a.TEXT_URI_LIST,
                    "text/plain;charset=utf-8" => a.TEXT_PLAIN_UTF8,
                    "UTF8_STRING" => a.UTF8_STRING,
                    "text/plain" => a.TEXT_PLAIN,
                    "STRING" => XA_STRING,
                    _ => return None,
                };
                offered.contains(&atom).then_some((atom, name))
            };
            self.drag = Some(Drag {
                source,
                version,
                window: event.any.window,
                id,
                target: exchange::files().chain(TEXT).find_map(find),
                position: Point::default(),
                dropped: None,
            });
            return true;
        }
        let Some(drag) = self.drag.as_mut().filter(|d| d.source == source) else {
            return [a.XdndPosition, a.XdndLeave, a.XdndDrop].contains(&kind);
        };
        if kind == a.XdndPosition {
            drag.position = translate(
                (event.data[2] >> 16) as i16 as i32,
                event.data[2] as i16 as i32,
            );
            let accept = c_long::from(drag.target.is_some());
            let action = if drag.target.is_some() {
                a.XdndActionCopy
            } else {
                0
            };
            // Bit 1: keep telling about every movement.
            let data = [drag.window as c_long, accept | 2, 0, 0, action as c_long];
            c.send(source, source, a.XdndStatus, data, 0);
            if drag.target.is_some() {
                queue.push_back(Item::Event(id, Event::Drop(Drop::Over(drag.position))));
            }
        } else if kind == a.XdndLeave {
            if drag.target.is_some() {
                queue.push_back(Item::Event(id, Event::Drop(Drop::Left)));
            }
            self.drag = None;
        } else if kind == a.XdndDrop {
            let time = if drag.version >= 1 {
                event.data[2] as Time
            } else {
                0
            };
            drag.dropped = Some(time);
            match drag.target {
                Some((target, _)) => {
                    let (from, to) = (a.XdndSelection, a.MOSAIC_DROP);
                    self.drop = Some(self.convert(c, from, target, to, time, PATIENCE));
                }
                None => self.finish_drop(c, None, queue),
            }
        } else {
            return false;
        }
        true
    }

    fn finish_drop(&mut self, c: &Connection, bytes: Option<Vec<u8>>, queue: &mut VecDeque<Item>) {
        self.drop = None;
        let Some(drag) = self.drag.take() else { return };
        let a = &c.atoms;
        let ok = bytes.is_some();
        let action = if ok { a.XdndActionCopy } else { 0 };
        let data = [
            drag.window as c_long,
            c_long::from(ok),
            action as c_long,
            0,
            0,
        ];
        c.send(drag.source, drag.source, a.XdndFinished, data, 0);
        let name = drag.target.map_or("", |(_, name)| name);
        let done = exchange::dropped(drag.id, drag.position, name);
        self.arrived(done(bytes.map(|bytes| (0, bytes))), queue);
    }
}

impl Waiting {
    /// Tells the other program that its answer is there.
    fn reply(self, c: &Connection) {
        let to = self.reply.any.window;
        if let Some(pairs) = self.pairs {
            let list: Vec<c_long> = pairs.into_iter().map(|t| t as c_long).collect();
            c.set_property(to, self.reply.property, c.atoms.ATOM_PAIR, &list);
        }
        let mut event = XEvent { pad: [0; 24] };
        event.selection = self.reply;
        // SAFETY: the event is complete. An error because the window is gone is ignored.
        unsafe { (c.x.XSendEvent)(c.display, to, 0, 0, &raw mut event) };
    }
}

/// The numbers in a property, which Xlib gives as longs.
fn longs(bytes: &[u8]) -> Vec<Atom> {
    let (longs, _) = bytes.as_chunks::<{ size_of::<Atom>() }>();
    longs.iter().map(|b| Atom::from_ne_bytes(*b)).collect()
}

/// Bytes that fit into one request.
fn largest_piece(c: &Connection) -> usize {
    // SAFETY: a number that Xlib remembers.
    let words = unsafe { (c.x.XMaxRequestSize)(c.display) };
    (words as usize * 4 - 256).min(1 << 18)
}
