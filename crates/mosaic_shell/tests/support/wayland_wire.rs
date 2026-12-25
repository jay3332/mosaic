//! Messages of the Wayland protocol, for the tests that write them themselves.

use std::fs::File;
use std::io::Write as _;
use std::os::fd::{AsRawFd, FromRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;

/// US with dead keys, as the desktop would load it.
const KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes { include "evdev+aliases(qwerty)" };
    xkb_types { include "complete" };
    xkb_compat { include "complete" };
    xkb_symbols { include "pc+us(intl)+inet(evdev)" };
};
"#;

/// An argument of a message.
#[derive(Clone, Copy)]
pub enum Arg<'a> {
    Number(u32),
    Text(&'a str),
    /// An array of numbers.
    List(&'a [u32]),
}
use Arg::{List, Number, Text};

pub fn fixed(v: f64) -> Arg<'static> {
    Number((v * 256.0) as i32 as u32)
}

pub fn message(object: u32, opcode: u16, args: &[Arg<'_>]) -> Vec<u8> {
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
            List(list) => {
                body.extend((list.len() as u32 * 4).to_ne_bytes());
                body.extend(list.iter().flat_map(|v| v.to_ne_bytes()));
            }
        }
    }
    let mut out = Vec::new();
    out.extend(object.to_ne_bytes());
    out.extend(((body.len() as u32 + 8) << 16 | u32::from(opcode)).to_ne_bytes());
    out.extend(body);
    out
}

/// Takes the first message out of what has arrived, if all of it is there: its object, its opcode and the arguments.
pub fn take(input: &mut Vec<u8>) -> Option<(u32, u16, Vec<u8>)> {
    let word = |i: usize| Some(u32::from_ne_bytes(input.get(i..i + 4)?.try_into().unwrap()));
    let (object, head) = (word(0)?, word(4)?);
    let len = (head >> 16) as usize;
    if input.len() < len {
        return None;
    }
    let message: Vec<u8> = input.drain(..len).collect();
    Some((object, head as u16, message[8..].to_vec()))
}

/// Sends a message with a file.
pub fn send_file(stream: &UnixStream, message: &[u8], file: &impl AsRawFd) {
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
        let sent = libc::sendmsg(stream.as_raw_fd(), &raw const header, 0);
        assert_eq!(sent, message.len() as isize);
    }
}

/// Sends the layout to `wl_keyboard`, or to a virtual keyboard, whose message is the same.
pub fn send_keymap(stream: &UnixStream, keyboard: u32) {
    // SAFETY: a new file in memory that belongs to nobody else.
    let file = unsafe { OwnedFd::from_raw_fd(libc::memfd_create(c"keymap".as_ptr(), 0)) };
    let mut file = File::from(file);
    file.write_all(KEYMAP.as_bytes()).unwrap();
    file.write_all(&[0]).unwrap();
    const XKB: u32 = 1;
    let args = [Number(XKB), Number(KEYMAP.len() as u32 + 1)];
    send_file(stream, &message(keyboard, 0, &args), &file);
}
