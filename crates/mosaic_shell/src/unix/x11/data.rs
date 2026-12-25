//! The clipboard, what is selected with the mouse, and files dragged in from other programs. On X11 all are conversations between programs.

use std::collections::VecDeque;
use std::ffi::c_long;
use std::rc::Rc;

use super::connection::Connection;
use super::ffi::*;
use crate::event::{Drop, Event, Notice, RequestId};
use crate::geometry::Point;
use crate::options::WindowId;
use crate::platform::portal::{self, Keyed};
use crate::platform::{Item, Place, now, uri};

/// How long another program may take to answer, in milliseconds.
const PATIENCE: f64 = 3000.0;

/// Something being received: at once, or in pieces when it is large.
struct Transfer {
    property: Atom,
    target: Atom,
    data: Vec<u8>,
    in_pieces: bool,
    deadline: f64,
}

/// Something large being sent in pieces.
struct Sending {
    to: Window,
    property: Atom,
    target: Atom,
    data: Rc<[u8]>,
    sent: usize,
    deadline: f64,
}

/// Something being dragged over one of our windows.
struct Drag {
    source: Window,
    version: c_long,
    window: Window,
    id: WindowId,
    target: Option<Atom>,
    position: Point,
    dropped: Option<Time>,
}

/// A place that text is pasted from.
struct Board {
    selection: Atom,
    /// Where others put their text for us.
    property: Atom,
    /// What is there, if it is ours.
    text: Option<Rc<[u8]>>,
    owned_since: Time,
    reads: VecDeque<RequestId>,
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
    /// Dropped files that the portal has to give us.
    pub(super) keyed: Vec<Keyed>,
}

impl Board {
    fn new(selection: Atom, property: Atom) -> Self {
        Self {
            selection,
            property,
            text: None,
            owned_since: 0,
            reads: VecDeque::new(),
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
            keyed: Vec::new(),
        }
    }

    pub(super) fn write(&mut self, c: &Connection, place: Place, text: &str, time: Time) {
        let board = &mut self.boards[place as usize];
        board.text = Some(text.as_bytes().into());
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
        if let Some(text) = &board.text {
            let text = String::from_utf8_lossy(text).into_owned();
            queue.push_back(Item::Notice(Notice::Clipboard(request, Some(text))));
            return;
        }
        board.reads.push_back(request);
        if board.read.is_none() {
            self.start_read(c, place, c.atoms.UTF8_STRING);
        }
    }

    fn start_read(&mut self, c: &Connection, place: Place, target: Atom) {
        let Board {
            selection,
            property,
            ..
        } = self.boards[place as usize];
        let transfer = self.convert(c, selection, target, property, 0);
        self.boards[place as usize].read = Some(transfer);
    }

    fn slot(&mut self, what: For) -> &mut Option<Transfer> {
        match what {
            For::Paste(place) => &mut self.boards[place as usize].read,
            For::Drop => &mut self.drop,
        }
    }

    /// Ends what waits for an answer, with nothing.
    fn fail(&mut self, c: &Connection, what: For, queue: &mut VecDeque<Item>) {
        match what {
            For::Paste(place) => self.finish_read(c, place, None, queue),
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
    ) -> Transfer {
        // SAFETY: the window exists.
        unsafe {
            (c.x.XDeleteProperty)(c.display, self.helper, property);
            (c.x.XConvertSelection)(c.display, selection, target, property, self.helper, time);
        }
        Transfer {
            property,
            target,
            data: Vec::new(),
            in_pieces: false,
            deadline: now() + PATIENCE,
        }
    }

    fn finish_read(
        &mut self,
        c: &Connection,
        place: Place,
        text: Option<String>,
        queue: &mut VecDeque<Item>,
    ) {
        let board = &mut self.boards[place as usize];
        board.read = None;
        // Everyone who asked meanwhile gets the same answer.
        for request in board.reads.drain(..) {
            queue.push_back(Item::Notice(Notice::Clipboard(request, text.clone())));
        }
        // SAFETY: the window exists.
        unsafe { (c.x.XDeleteProperty)(c.display, self.helper, board.property) };
    }

    /// The next time to give up on somebody.
    pub(super) fn deadline(&self) -> Option<f64> {
        let reads = self.boards.iter().filter_map(|b| b.read.as_ref());
        reads
            .chain(&self.drop)
            .map(|t| t.deadline)
            .chain(self.sending.iter().map(|s| s.deadline))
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
            match what {
                // Very old programs only know Latin-1.
                For::Paste(place) if event.target == c.atoms.UTF8_STRING => {
                    self.start_read(c, place, XA_STRING);
                }
                _ => self.fail(c, what, queue),
            }
            return;
        }
        let (kind, data) = c.property(helper, transfer.property, true);
        if kind == c.atoms.INCR {
            // Reading it deleted it, which asks for the first piece.
            transfer.in_pieces = true;
            transfer.deadline = now() + PATIENCE;
        } else {
            transfer.data = data;
            self.received(c, what, queue);
        }
    }

    fn received(&mut self, c: &Connection, what: For, queue: &mut VecDeque<Item>) {
        let transfer = self.slot(what).take();
        let For::Paste(place) = what else {
            return self.finish_drop(c, transfer, queue);
        };
        if let Some(transfer) = transfer {
            let text = if transfer.target == XA_STRING {
                transfer.data.iter().map(|&b| char::from(b)).collect()
            } else {
                String::from_utf8_lossy(&transfer.data).into_owned()
            };
            self.finish_read(c, place, Some(text), queue);
        }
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
                    transfer.deadline = now() + PATIENCE;
                    if piece.is_empty() {
                        self.received(c, what, queue);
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
        let end = (s.sent + largest_piece(c)).min(s.data.len());
        c.set_bytes(to, property, s.target, &s.data[s.sent..end]);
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
                board.text = None;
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
        let ok =
            board.is_some_and(|i| self.answer(c, i, request.requestor, request.target, property));
        let mut event = XEvent { pad: [0; 24] };
        event.selection = XSelectionEvent {
            any: XAnyEvent {
                type_: SelectionNotify,
                serial: 0,
                send_event: 1,
                display: c.display,
                window: request.requestor,
            },
            selection: request.selection,
            target: request.target,
            property: if ok { property } else { 0 },
            time: request.time,
        };
        // SAFETY: the event is complete. An error because the window is gone is ignored.
        unsafe { (c.x.XSendEvent)(c.display, request.requestor, 0, 0, &raw mut event) };
    }

    fn answer(
        &mut self,
        c: &Connection,
        board: usize,
        to: Window,
        target: Atom,
        property: Atom,
    ) -> bool {
        let a = &c.atoms;
        let Some(text) = &self.boards[board].text else {
            return false;
        };
        let texts = [a.UTF8_STRING, a.TEXT_PLAIN_UTF8, a.TEXT_PLAIN, a.TEXT];
        if target == a.TARGETS {
            let all = texts.into_iter().chain([
                XA_STRING,
                a.TARGETS,
                a.MULTIPLE,
                a.TIMESTAMP,
                a.SAVE_TARGETS,
            ]);
            let list: Vec<c_long> = all.map(|t| t as c_long).collect();
            c.set_property(to, property, XA_ATOM, &list);
        } else if target == a.TIMESTAMP {
            c.set_property(
                to,
                property,
                XA_INTEGER,
                &[self.boards[board].owned_since as c_long],
            );
        } else if target == a.MULTIPLE {
            let mut pairs = c.property_longs(to, property);
            for pair in pairs.as_chunks_mut::<2>().0 {
                if pair[0] == a.MULTIPLE || !self.answer(c, board, to, pair[0], pair[1]) {
                    pair[1] = 0;
                }
            }
            let list: Vec<c_long> = pairs.into_iter().map(|t| t as c_long).collect();
            c.set_property(to, property, a.ATOM_PAIR, &list);
        } else if texts.contains(&target) {
            // TEXT lets the owner choose.
            let kind = if target == a.TEXT {
                a.UTF8_STRING
            } else {
                target
            };
            let text = text.clone();
            self.give(c, to, property, kind, text);
        } else if target == XA_STRING {
            let latin: Rc<[u8]> = String::from_utf8_lossy(text)
                .chars()
                .map(|ch| u8::try_from(u32::from(ch)).unwrap_or(b'?'))
                .collect();
            self.give(c, to, property, target, latin);
        } else {
            return false;
        }
        true
    }

    fn give(&mut self, c: &Connection, to: Window, property: Atom, target: Atom, data: Rc<[u8]>) {
        if data.len() <= largest_piece(c) {
            c.set_bytes(to, property, target, &data);
            return;
        }
        // SAFETY: an error because the window is gone is ignored.
        unsafe { (c.x.XSelectInput)(c.display, to, PropertyChangeMask) };
        c.set_property(to, property, c.atoms.INCR, &[data.len() as c_long]);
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
        if self.boards[Place::Clipboard as usize].text.is_none() {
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
        );
        self.boards[Place::Clipboard as usize].read = Some(transfer);
        true
    }

    /// Whether the desktop has taken it, or refused.
    pub(super) fn is_handed_over(&self) -> bool {
        self.boards.iter().all(|b| b.read.is_none()) && self.sending.is_empty()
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
            // The best first.
            let transfer = portal::is_sandboxed().then_some(a.FILE_TRANSFER);
            let known = [
                a.TEXT_URI_LIST,
                a.TEXT_PLAIN_UTF8,
                a.UTF8_STRING,
                a.TEXT_PLAIN,
                XA_STRING,
            ];
            self.drag = Some(Drag {
                source,
                version,
                window: event.any.window,
                id,
                target: transfer
                    .into_iter()
                    .chain(known)
                    .find(|t| offered.contains(t)),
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
                Some(target) => {
                    self.drop = Some(self.convert(c, a.XdndSelection, target, a.MOSAIC_DROP, time));
                }
                None => self.finish_drop(c, None, queue),
            }
        } else {
            return false;
        }
        true
    }

    fn finish_drop(
        &mut self,
        c: &Connection,
        transfer: Option<Transfer>,
        queue: &mut VecDeque<Item>,
    ) {
        self.drop = None;
        let Some(drag) = self.drag.take() else { return };
        let a = &c.atoms;
        let ok = transfer.is_some();
        let action = if ok { a.XdndActionCopy } else { 0 };
        let data = [
            drag.window as c_long,
            c_long::from(ok),
            action as c_long,
            0,
            0,
        ];
        c.send(drag.source, drag.source, a.XdndFinished, data, 0);
        let event = match transfer {
            None => Drop::Left,
            Some(t) if t.target == a.TEXT_URI_LIST => uri::dropped(drag.position, &t.data),
            Some(t) => {
                let text = String::from_utf8_lossy(&t.data).into_owned();
                if t.target == a.FILE_TRANSFER {
                    self.keyed.push(Keyed {
                        window: drag.id,
                        position: drag.position,
                        key: text,
                    });
                    return;
                }
                uri::text_dropped(drag.position, text)
            }
        };
        queue.push_back(Item::Event(drag.id, Event::Drop(event)));
    }
}

/// Bytes that fit into one request.
fn largest_piece(c: &Connection) -> usize {
    // SAFETY: a number that Xlib remembers.
    let words = unsafe { (c.x.XMaxRequestSize)(c.display) };
    (words as usize * 4 - 256).min(1 << 18)
}
