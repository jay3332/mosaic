//! The connections of sockets, as `wire` in `std/core/sockets.mos` asks for them. [`mosaic_socket`] has them.

use std::sync::{Arc, Mutex, PoisonError};

use mosaic_socket::{Call, Data, Lines, News};

use crate::abi::{List, Op, SocketNews, TextRef, c_text};
use crate::convert::strings;
use crate::core::{borrow, give_bytes, give_new};
use crate::ops::{Answer, Arrival, Give, Ticket, arrive, done};
use crate::runtime::with;

static LINES: Mutex<Option<Lines>> = Mutex::new(None);

/// Does something with the connections. Nothing of the program runs meanwhile.
fn lines<R>(f: impl FnOnce(&mut Lines) -> R) -> R {
    let mut lines = LINES.lock().unwrap_or_else(PoisonError::into_inner);
    f(lines.get_or_insert_with(|| {
        #[cfg(not(target_family = "wasm"))]
        crate::ops::at_end(mosaic_socket::finish);
        Lines::new(Arc::new(tell))
    }))
}

/// On any thread.
fn tell(ticket: Ticket, news: News) {
    let give = Give(Box::new(move |op| give(op, &news)));
    arrive(Arrival::Answer(ticket, Answer::Other(give)));
}

fn give(op: *mut Op, news: &News) {
    let (what, code, text, data) = match news {
        // `mos_socket_send` and `mos_socket_send_bytes` promise nothing else.
        News::Done => return done(op, ()),
        News::Open => (0, 0, "", &[][..]),
        News::Offline => (1, 0, "", &[][..]),
        News::Refused(status) => (2, *status, "", &[][..]),
        News::Failed(why) => (3, 0, why.as_str(), &[][..]),
        News::Impossible(why) => (4, 0, why.as_str(), &[][..]),
        News::Text(text) => (5, 0, text.as_str(), &[][..]),
        News::Bytes(data) => (6, 0, "", &data[..]),
        News::Closed(code, why) => (7, *code, why.as_str(), &[][..]),
    };
    done(
        op,
        SocketNews {
            what,
            code: code.into(),
            text: give_new(text),
            data: give_bytes(data),
        },
    );
}

/// `wire.open`
///
/// # Safety
/// `url` is a string of the program, and `protocols` a list of its strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_socket_open(
    op: *mut Op,
    line: i32,
    url: TextRef,
    protocols: *const List<TextRef>,
) {
    let app = with(|rt| rt.app);
    // SAFETY: the caller promises it.
    let call = unsafe {
        Call {
            url: borrow(url).to_owned(),
            protocols: strings(protocols),
            agent: format!("{}/{}", c_text(app.name), c_text(app.version)),
        }
    };
    #[cfg(feature = "test")]
    if crate::testing::is_running() {
        crate::testing::outside(format!(
            "a socket for {} needs the network, which isn't there. Give `socket` a service that answers itself, for example with \
             `with {{ socket: TestSocket() }}`",
            call.url
        ));
    }
    let ticket = with(|rt| rt.ops.add(op));
    lines(|lines| lines.open(line, ticket, call));
}

/// `wire.receive`
#[unsafe(no_mangle)]
pub extern "C" fn mos_socket_receive(op: *mut Op, line: i32) {
    let ticket = with(|rt| rt.ops.add_listening(op));
    lines(|lines| lines.receive(line, ticket));
}

/// `wire.send`
///
/// # Safety
/// `text` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_socket_send(op: *mut Op, line: i32, text: TextRef) {
    // SAFETY: the caller promises it.
    let text = unsafe { borrow(text) }.to_owned();
    let ticket = with(|rt| rt.ops.add(op));
    lines(|lines| lines.send(line, ticket, Data::Text(text)));
}

/// `wire.send_bytes`
///
/// # Safety
/// `data` is a list of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_socket_send_bytes(op: *mut Op, line: i32, data: *const List<u8>) {
    // SAFETY: the caller promises it.
    let data = unsafe { List::items(data) }.to_vec();
    let ticket = with(|rt| rt.ops.add(op));
    lines(|lines| lines.send(line, ticket, Data::Bytes(data)));
}

/// `wire.close`
#[unsafe(no_mangle)]
pub extern "C" fn mos_socket_close(line: i32) {
    lines(|lines| lines.close(line));
}

/// `wire.online`. Nothing tells it here, so the operation isn't even noted, and never ends.
#[unsafe(no_mangle)]
pub extern "C" fn mos_socket_online(op: *mut Op) {
    let _ = op;
}
