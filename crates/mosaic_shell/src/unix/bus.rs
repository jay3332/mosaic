//! D-Bus, the message bus of the desktop: just enough of a client for settings, file dialogs, notifications, sleep and accessibility.
//! `mosaic_secrets` has this file as a module too, for the keyring.
//!
//! Everything is read and written without blocking, except for the few calls at the start that wait for at most a moment.

use std::collections::VecDeque;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;

use super::{now, uri};

/// Larger messages than this end the connection. Nothing that is used comes close.
const MAX_MESSAGE: usize = 16 << 20;

/// What a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Kind {
    Call = 1,
    Return = 2,
    Error = 3,
    Signal = 4,
}

/// A message that arrived.
#[derive(Debug, Default)]
pub(super) struct Message {
    pub(super) kind: Option<Kind>,
    no_reply: bool,
    serial: u32,
    /// For answers, the call it belongs to.
    pub(super) reply_to: u32,
    pub(super) path: String,
    pub(super) interface: String,
    pub(super) member: String,
    /// Which error it is, such as `org.freedesktop.DBus.Error.ServiceUnknown`.
    #[allow(dead_code, reason = "only mosaic_secrets tells them apart")]
    pub(super) error: String,
    pub(super) sender: String,
    pub(super) signature: String,
    body: Vec<u8>,
    swapped: bool,
}

impl Message {
    /// The arguments.
    pub(super) fn body(&self) -> Reader<'_> {
        Reader {
            bytes: &self.body,
            at: 0,
            swapped: self.swapped,
        }
    }

    /// Whether it is this signal.
    pub(super) fn is_signal(&self, interface: &str, member: &str) -> bool {
        self.kind == Some(Kind::Signal) && self.interface == interface && self.member == member
    }
}

/// A connection to a message bus.
pub(super) struct Bus {
    stream: UnixStream,
    input: Vec<u8>,
    output: Vec<u8>,
    waiting: VecDeque<Message>,
    serial: u32,
    /// Files that came with messages, in their order. None when nobody may send any.
    files: Option<VecDeque<OwnedFd>>,
    /// Our address on the bus.
    pub(super) name: String,
}

impl Bus {
    /// The bus of the computer. Its services can send files.
    pub(super) fn system() -> Option<Self> {
        const USUAL: &str =
            "unix:path=/run/dbus/system_bus_socket;unix:path=/var/run/dbus/system_bus_socket";
        let address = std::env::var("DBUS_SYSTEM_BUS_ADDRESS")
            .ok()
            .filter(|a| !a.is_empty());
        Self::connect_for(address.as_deref().unwrap_or(USUAL), true)
    }

    /// The bus of the user's session.
    pub(super) fn session() -> Option<Self> {
        let address = std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .ok()
            .filter(|a| !a.is_empty())
            .or_else(|| {
                let path = std::path::Path::new(&std::env::var_os("XDG_RUNTIME_DIR")?).join("bus");
                path.exists()
                    .then(|| format!("unix:path={}", path.display()))
            })?;
        Self::connect(&address)
    }

    /// Connects to the first address in a list that works.
    pub(super) fn connect(addresses: &str) -> Option<Self> {
        Self::connect_for(addresses, false)
    }

    fn connect_for(addresses: &str, files: bool) -> Option<Self> {
        let stream = addresses.split(';').find_map(open)?;
        stream.set_nonblocking(true).ok()?;
        let mut bus = Self {
            stream,
            input: Vec::new(),
            output: Vec::new(),
            waiting: VecDeque::new(),
            serial: 0,
            files: files.then(VecDeque::new),
            name: String::new(),
        };
        // SAFETY: always succeeds.
        let user = unsafe { libc::getuid() }.to_string();
        bus.output.extend_from_slice(b"\0AUTH EXTERNAL ");
        for digit in user.bytes() {
            bus.output
                .extend_from_slice(format!("{digit:02x}").as_bytes());
        }
        // The answer can only be yes or no, so everything goes out at once.
        if files {
            bus.output.extend_from_slice(b"\r\nNEGOTIATE_UNIX_FD");
        }
        bus.output.extend_from_slice(b"\r\nBEGIN\r\n");
        let hello = bus.call(DAEMON, "/org/freedesktop/DBus", DAEMON, "Hello", "", |_| {});
        let deadline = now() + 500.0;
        let mut line = || loop {
            if let Some(end) = bus.input.windows(2).position(|w| w == b"\r\n") {
                break Some(bus.input.drain(..end + 2).collect::<Vec<u8>>());
            }
            if !bus.wait(deadline) || !bus.exchange() {
                break None;
            }
        };
        if !line()?.starts_with(b"OK") {
            return None;
        }
        if files {
            // Whether it agrees or not: without files, there is nothing to take.
            line()?;
        }
        bus.name = bus.answer(hello, 500.0)?.body().string()?.to_owned();
        Some(bus)
    }

    pub(super) fn descriptor(&self) -> i32 {
        self.stream.as_raw_fd()
    }

    pub(super) fn wants_to_write(&self) -> bool {
        !self.output.is_empty()
    }

    /// Calls a method. The result arrives as a message whose `reply_to` is the number returned here.
    pub(super) fn call(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: impl FnOnce(&mut Writer),
    ) -> u32 {
        let head = Head {
            kind: Kind::Call,
            reply_to: 0,
            path,
            interface,
            member,
            error: "",
            destination,
            signature,
        };
        self.send(&head, body)
    }

    /// Answers a call.
    pub(super) fn reply(
        &mut self,
        call: &Message,
        signature: &str,
        body: impl FnOnce(&mut Writer),
    ) {
        if !call.no_reply {
            let head = Head {
                kind: Kind::Return,
                reply_to: call.serial,
                destination: &call.sender,
                signature,
                ..Head::default()
            };
            self.send(&head, body);
        }
    }

    /// Answers a call with an error.
    pub(super) fn refuse(&mut self, call: &Message, error: &str, text: &str) {
        if !call.no_reply {
            let head = Head {
                kind: Kind::Error,
                reply_to: call.serial,
                error,
                destination: &call.sender,
                signature: "s",
                ..Head::default()
            };
            self.send(&head, |w| w.string(text));
        }
    }

    /// Tells everyone who listens.
    #[cfg(feature = "accessibility")]
    pub(super) fn signal(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        body: impl FnOnce(&mut Writer),
    ) {
        let head = Head {
            path,
            interface,
            member,
            signature,
            ..Head::default()
        };
        self.send(&head, body);
    }

    /// Asks for signals that match a rule.
    pub(super) fn listen(&mut self, rule: &str) {
        self.call(
            DAEMON,
            "/org/freedesktop/DBus",
            DAEMON,
            "AddMatch",
            "s",
            |w| {
                w.string(rule);
            },
        );
    }

    fn send(&mut self, head: &Head<'_>, body: impl FnOnce(&mut Writer)) -> u32 {
        self.serial = self.serial.wrapping_add(1).max(1);
        let mut arguments = Writer::default();
        body(&mut arguments);
        head.write(&mut self.output, self.serial, &arguments.bytes);
        // Not reading: nobody would look at what arrives now until the next message comes.
        self.flush();
        self.serial
    }

    /// The next message, if one has arrived. None after the connection broke, too: see [`exchange`](Self::exchange).
    pub(super) fn next(&mut self) -> Option<Message> {
        if let Some(message) = self.waiting.pop_front() {
            return Some(message);
        }
        self.parse()
    }

    /// Whether there are messages that arrived while waiting for something else, so that nobody may sleep now.
    pub(super) fn has_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Sends as much as possible without waiting. False when the connection is broken.
    fn flush(&mut self) -> bool {
        while !self.output.is_empty() {
            match self.stream.write(&self.output) {
                Ok(0) => return false,
                Ok(n) => drop(self.output.drain(..n)),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        true
    }

    /// Sends and reads as much as possible without waiting. False when the connection is broken.
    pub(super) fn exchange(&mut self) -> bool {
        if !self.flush() {
            return false;
        }
        let mut chunk = [0; 4096];
        loop {
            let result = match &mut self.files {
                Some(files) => read_with_files(&self.stream, &mut chunk, files),
                None => self.stream.read(&mut chunk),
            };
            match result {
                Ok(0) => return false,
                Ok(n) => self.input.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
        self.input.len() <= MAX_MESSAGE * 2
    }

    /// Waits for the answer to a call. None after an error or `timeout` milliseconds.
    pub(super) fn answer(&mut self, call: u32, timeout: f64) -> Option<Message> {
        let message = self.answer_or_error(call, timeout)?;
        (message.kind == Some(Kind::Return)).then_some(message)
    }

    /// The same, also if the answer is an error.
    pub(super) fn answer_or_error(&mut self, call: u32, timeout: f64) -> Option<Message> {
        let deadline = now() + timeout;
        loop {
            let mut answer = None;
            while let Some(message) = self.parse() {
                if message.reply_to == call {
                    answer = Some(message);
                } else {
                    self.waiting.push_back(message);
                }
            }
            if answer.is_some() {
                return answer;
            }
            if !self.wait(deadline) || !self.exchange() {
                return None;
            }
        }
    }

    /// The oldest file that came with a message and that nobody has taken.
    pub(super) fn take_file(&mut self) -> Option<OwnedFd> {
        self.files.as_mut()?.pop_front()
    }

    /// Waits until something arrives. False after the deadline.
    pub(super) fn wait(&self, deadline: f64) -> bool {
        let left = (deadline - now()).ceil();
        if left <= 0.0 {
            return false;
        }
        let mut events = libc::POLLIN;
        if self.wants_to_write() {
            events |= libc::POLLOUT;
        }
        let mut fd = libc::pollfd {
            fd: self.descriptor(),
            events,
            revents: 0,
        };
        // SAFETY: one valid entry.
        unsafe { libc::poll(&raw mut fd, 1, left as i32) > 0 }
    }

    fn parse(&mut self) -> Option<Message> {
        let (message, len) = parse(&self.input)?;
        self.input.drain(..len);
        Some(message)
    }
}

/// Reads what there is, with the files that belong to it.
fn read_with_files(
    stream: &UnixStream,
    chunk: &mut [u8],
    files: &mut VecDeque<OwnedFd>,
) -> std::io::Result<usize> {
    // Aligned as the headers inside have to be, with room for more files than any service sends.
    let mut control = [0u64; 16];
    let mut part = libc::iovec {
        iov_base: chunk.as_mut_ptr().cast(),
        iov_len: chunk.len(),
    };
    // SAFETY: the message is plain data that points to buffers which live until the end. The system says how much of them it has filled, and
    // gives every file to us alone.
    unsafe {
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &raw mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&control) as _;
        let n = libc::recvmsg(stream.as_raw_fd(), &raw mut message, libc::MSG_CMSG_CLOEXEC);
        if n < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut head = libc::CMSG_FIRSTHDR(&raw const message);
        while !head.is_null() {
            if (*head).cmsg_level == libc::SOL_SOCKET && (*head).cmsg_type == libc::SCM_RIGHTS {
                let len = (*head).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
                let data = libc::CMSG_DATA(head).cast::<i32>();
                for i in 0..len / size_of::<i32>() {
                    files.push_back(OwnedFd::from_raw_fd(data.add(i).read_unaligned()));
                }
            }
            head = libc::CMSG_NXTHDR(&raw const message, head);
        }
        Ok(n as usize)
    }
}

/// The bus itself: its name and its interface.
pub(super) const DAEMON: &str = "org.freedesktop.DBus";

/// Opens an address such as `unix:path=/run/user/1000/bus,guid=…`.
fn open(address: &str) -> Option<UnixStream> {
    let options = address.trim().strip_prefix("unix:")?;
    options.split(',').find_map(|option| {
        let (key, value) = option.split_once('=')?;
        let value = uri::decode(value.as_bytes());
        match key {
            "path" => {
                use std::os::unix::ffi::OsStringExt;
                UnixStream::connect(std::ffi::OsString::from_vec(value)).ok()
            }
            #[cfg(target_os = "linux")]
            "abstract" => {
                use std::os::linux::net::SocketAddrExt;
                let address = std::os::unix::net::SocketAddr::from_abstract_name(value).ok()?;
                UnixStream::connect_addr(&address).ok()
            }
            _ => None,
        }
    })
}

/// What is written before the arguments of a message.
struct Head<'a> {
    kind: Kind,
    reply_to: u32,
    path: &'a str,
    interface: &'a str,
    member: &'a str,
    error: &'a str,
    destination: &'a str,
    signature: &'a str,
}

impl Default for Head<'_> {
    fn default() -> Self {
        Self {
            kind: Kind::Signal,
            reply_to: 0,
            path: "",
            interface: "",
            member: "",
            error: "",
            destination: "",
            signature: "",
        }
    }
}

impl Head<'_> {
    fn write(&self, out: &mut Vec<u8>, serial: u32, body: &[u8]) {
        let mut w = Writer::default();
        w.byte(if cfg!(target_endian = "big") {
            b'B'
        } else {
            b'l'
        });
        w.byte(self.kind as u8);
        // Signals and answers want no reply.
        w.byte(u8::from(self.kind != Kind::Call));
        w.byte(1);
        w.u32(body.len() as u32);
        w.u32(serial);
        w.array(8, |w| {
            let mut field = |code: u8, kind: &str, text: &str| {
                if !text.is_empty() {
                    w.align(8);
                    w.byte(code);
                    w.signature(kind);
                    if kind == "g" {
                        w.signature(text);
                    } else {
                        w.string(text);
                    }
                }
            };
            field(1, "o", self.path);
            field(2, "s", self.interface);
            field(3, "s", self.member);
            field(4, "s", self.error);
            field(6, "s", self.destination);
            field(8, "g", self.signature);
            if self.reply_to != 0 {
                w.align(8);
                w.byte(5);
                w.signature("u");
                w.u32(self.reply_to);
            }
        });
        w.align(8);
        out.extend_from_slice(&w.bytes);
        out.extend_from_slice(body);
    }
}

/// Reads the first complete message and says how long it was. Messages that make no sense come out empty, and nobody answers those.
fn parse(input: &[u8]) -> Option<(Message, usize)> {
    let little = *input.first()? == b'l';
    let swapped = little != cfg!(target_endian = "little");
    let mut r = Reader {
        bytes: input,
        at: 4,
        swapped,
    };
    let body_len = r.u32()? as usize;
    let serial = r.u32()?;
    let fields_len = r.u32()? as usize;
    let start = 16usize.checked_add(fields_len)?.next_multiple_of(8);
    let end = start.checked_add(body_len)?;
    if input.len() < end {
        return None;
    }
    let mut message = Message {
        kind: match input[1] {
            1 => Some(Kind::Call),
            2 => Some(Kind::Return),
            3 => Some(Kind::Error),
            4 => Some(Kind::Signal),
            _ => None,
        },
        no_reply: input[2] & 1 != 0,
        serial,
        body: input[start..end].to_vec(),
        swapped,
        ..Message::default()
    };
    let mut fields = Reader {
        bytes: &input[..16 + fields_len],
        at: 16,
        swapped,
    };
    while fields.at < fields.bytes.len() {
        if fields.field(&mut message).is_none() {
            message.kind = None;
            break;
        }
    }
    Some((message, end))
}

/// Reads arguments. Every method returns nothing when the bytes end too early.
#[derive(Clone)]
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    swapped: bool,
}

macro_rules! read_numbers {
    ($($name:ident: $t:ty, $n:literal;)*) => {$(
        #[allow(dead_code)] // Which ones are used depends on the features.
        pub(super) fn $name(&mut self) -> Option<$t> {
            self.align($n)?;
            let bytes: [u8; $n] = self.take($n)?.try_into().ok()?;
            Some(if self.swapped { <$t>::from_ne_bytes(bytes).swap_bytes() } else { <$t>::from_ne_bytes(bytes) })
        }
    )*};
}

impl<'a> Reader<'a> {
    read_numbers! { u32: u32, 4; i32: i32, 4; u64: u64, 8; }

    fn field(&mut self, message: &mut Message) -> Option<()> {
        self.align(8)?;
        let code = self.byte()?;
        let signature = self.signature()?;
        if code == 5 {
            message.reply_to = self.u32()?;
            return Some(());
        }
        let slot = match code {
            1 => &mut message.path,
            2 => &mut message.interface,
            3 => &mut message.member,
            4 => &mut message.error,
            7 => &mut message.sender,
            8 => {
                message.signature = self.signature()?.to_owned();
                return Some(());
            }
            _ => return self.skip(signature),
        };
        *slot = self.string()?.to_owned();
        Some(())
    }

    fn align(&mut self, to: usize) -> Option<()> {
        self.at = self.at.next_multiple_of(to);
        (self.at <= self.bytes.len()).then_some(())
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let bytes = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(bytes)
    }

    pub(super) fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    pub(super) fn bool(&mut self) -> Option<bool> {
        Some(self.u32()? != 0)
    }

    pub(super) fn f64(&mut self) -> Option<f64> {
        Some(f64::from_bits(self.u64()?))
    }

    /// A string or an object path.
    pub(super) fn string(&mut self) -> Option<&'a str> {
        let n = self.u32()? as usize;
        let text = self.take(n)?;
        self.take(1)?;
        std::str::from_utf8(text).ok()
    }

    pub(super) fn signature(&mut self) -> Option<&'a str> {
        let n = usize::from(self.byte()?);
        let text = self.take(n)?;
        self.take(1)?;
        std::str::from_utf8(text).ok()
    }

    /// The elements of an array whose type needs this alignment.
    pub(super) fn array(&mut self, align: usize) -> Option<Self> {
        let n = self.u32()? as usize;
        self.align(align)?;
        let end = self.at.checked_add(n)?;
        let inner = Self {
            bytes: self.bytes.get(..end)?,
            at: self.at,
            swapped: self.swapped,
        };
        self.at = end;
        Some(inner)
    }

    /// Goes to the next struct or dictionary entry of an array. False at its end.
    pub(super) fn more(&mut self) -> bool {
        self.at < self.bytes.len() && self.align(8).is_some()
    }

    /// Whether everything was read.
    pub(super) fn is_empty(&self) -> bool {
        self.at >= self.bytes.len()
    }

    /// Passes over a value of this type.
    pub(super) fn skip(&mut self, signature: &str) -> Option<()> {
        let mut rest = signature.as_bytes();
        while !rest.is_empty() {
            let n = type_len(rest, 0)?;
            self.skip_one(&rest[..n], 0)?;
            rest = &rest[n..];
        }
        Some(())
    }

    fn skip_one(&mut self, one: &[u8], depth: u32) -> Option<()> {
        if depth > 32 {
            return None;
        }
        match one[0] {
            b'y' => drop(self.byte()?),
            b'n' | b'q' => {
                self.align(2)?;
                self.take(2)?;
            }
            b'b' | b'i' | b'u' | b'h' => drop(self.u32()?),
            b'x' | b't' | b'd' => drop(self.u64()?),
            b's' | b'o' => {
                let n = self.u32()? as usize;
                self.take(n.checked_add(1)?)?;
            }
            b'g' => drop(self.signature()?),
            b'v' => {
                let inner = self.signature()?.as_bytes();
                if inner.is_empty() || type_len(inner, 0)? != inner.len() {
                    return None;
                }
                self.skip_one(inner, depth + 1)?;
            }
            b'a' => {
                self.array(alignment(*one.get(1)?))?;
            }
            b'(' | b'{' => {
                self.align(8)?;
                let mut inner = &one[1..one.len() - 1];
                while !inner.is_empty() {
                    let n = type_len(inner, 0)?;
                    self.skip_one(&inner[..n], depth + 1)?;
                    inner = &inner[n..];
                }
            }
            _ => return None,
        }
        Some(())
    }
}

fn alignment(kind: u8) -> usize {
    match kind {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 4,
    }
}

/// Length of the first complete type in a signature.
fn type_len(signature: &[u8], depth: u32) -> Option<usize> {
    if depth > 32 {
        return None;
    }
    let close = match signature.first()? {
        b'a' => return Some(1 + type_len(&signature[1..], depth + 1)?),
        b'(' => b')',
        b'{' => b'}',
        _ => return Some(1),
    };
    let mut at = 1;
    while *signature.get(at)? != close {
        at += type_len(&signature[at..], depth + 1)?;
    }
    Some(at + 1)
}

/// Writes arguments.
#[derive(Default)]
pub(super) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// What was written, for tests.
    #[cfg(test)]
    pub(super) fn read(&self) -> Reader<'_> {
        Reader {
            bytes: &self.bytes,
            at: 0,
            swapped: false,
        }
    }

    /// Fills up to the next multiple. Needed before structs and dictionary entries, with 8.
    pub(super) fn align(&mut self, to: usize) {
        self.bytes.resize(self.bytes.len().next_multiple_of(to), 0);
    }

    pub(super) fn byte(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub(super) fn u32(&mut self, value: u32) {
        self.align(4);
        self.bytes.extend_from_slice(&value.to_ne_bytes());
    }

    #[cfg(feature = "accessibility")]
    pub(super) fn i32(&mut self, value: i32) {
        self.u32(value as u32);
    }

    #[cfg(any(feature = "accessibility", test))]
    pub(super) fn f64(&mut self, value: f64) {
        self.align(8);
        self.bytes.extend_from_slice(&value.to_ne_bytes());
    }

    pub(super) fn bool(&mut self, value: bool) {
        self.u32(u32::from(value));
    }

    /// A string or an object path. The bus closes the connection of a program that sends a zero byte inside of one.
    pub(super) fn string(&mut self, value: &str) {
        let whole;
        let value = if value.contains('\0') {
            whole = value.replace('\0', "\u{fffd}");
            &whole
        } else {
            value
        };
        self.u32(value.len() as u32);
        self.bytes.extend_from_slice(value.as_bytes());
        self.bytes.push(0);
    }

    pub(super) fn signature(&mut self, value: &str) {
        self.bytes.push(value.len() as u8);
        self.bytes.extend_from_slice(value.as_bytes());
        self.bytes.push(0);
    }

    /// An array whose elements need this alignment.
    pub(super) fn array(&mut self, align: usize, elements: impl FnOnce(&mut Self)) {
        self.u32(0);
        let length_at = self.bytes.len() - 4;
        self.align(align);
        let start = self.bytes.len();
        elements(self);
        let len = (self.bytes.len() - start) as u32;
        self.bytes[length_at..length_at + 4].copy_from_slice(&len.to_ne_bytes());
    }

    /// An entry of an `a{sv}`: the name and the type of the value, which must follow.
    pub(super) fn entry(&mut self, name: &str, signature: &str) {
        self.align(8);
        self.string(name);
        self.signature(signature);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(signature: &str, body: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut arguments = Writer::default();
        body(&mut arguments);
        let mut out = Vec::new();
        let head = Head {
            kind: Kind::Call,
            path: "/a/b",
            interface: "org.example.I",
            member: "Do",
            destination: ":1.5",
            signature,
            ..Head::default()
        };
        head.write(&mut out, 7, &arguments.bytes);
        out
    }

    /// All of the start in one piece, with a signal behind it, and then silence: nobody may wait for more, nor forget the signal.
    #[test]
    fn answers_that_come_together_are_all_seen() {
        let path = std::env::temp_dir().join(format!("mosaic-shell-bus-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0; 1024];
            assert!(stream.read(&mut buffer).unwrap() > 20);
            let mut out = b"OK 1234\r\n".to_vec();
            let mut name = Writer::default();
            name.string(":1.7");
            let answer = Head {
                kind: Kind::Return,
                reply_to: 1,
                signature: "s",
                ..Head::default()
            };
            answer.write(&mut out, 1, &name.bytes);
            let signal = Head {
                path: "/a",
                interface: "org.example.I",
                member: "Changed",
                ..Head::default()
            };
            signal.write(&mut out, 2, &[]);
            stream.write_all(&out).unwrap();
            // Keeps it open until the other side ends.
            while stream.read(&mut buffer).is_ok_and(|n| n > 0) {}
        });
        let start = now();
        let mut bus = Bus::connect(&format!("unix:path={}", path.display())).unwrap();
        assert!(now() - start < 400.0);
        assert_eq!(bus.name, ":1.7");
        assert!(bus.has_waiting());
        assert!(bus.next().unwrap().is_signal("org.example.I", "Changed"));
        assert!(!bus.has_waiting() && bus.next().is_none());
        drop(bus);
        server.join().unwrap();
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn messages_survive_writing_and_reading() {
        let bytes = message("sa{sv}bu", |w| {
            w.string("héllo");
            w.array(8, |w| {
                w.entry("one", "u");
                w.u32(1);
                w.entry("two", "a(ii)");
                w.array(8, |w| {
                    for i in 0..3 {
                        w.align(8);
                        w.u32(i);
                        w.u32(i);
                    }
                });
                w.entry("three", "s");
                w.string("3");
            });
            w.bool(true);
            w.u32(99);
        });
        // Nothing until all of it is there.
        for n in 0..bytes.len() {
            assert!(parse(&bytes[..n]).is_none(), "{n}");
        }
        let (m, len) = parse(&bytes).unwrap();
        assert_eq!(len, bytes.len());
        assert_eq!(m.kind, Some(Kind::Call));
        assert_eq!((m.path.as_str(), m.member.as_str()), ("/a/b", "Do"));
        assert_eq!(m.interface, "org.example.I");
        assert_eq!((m.serial, m.signature.as_str()), (7, "sa{sv}bu"));
        let mut r = m.body();
        assert_eq!(r.string(), Some("héllo"));
        let mut entries = r.array(8).unwrap();
        let mut seen = Vec::new();
        while entries.more() {
            let name = entries.string().unwrap();
            let signature = entries.signature().unwrap();
            if signature == "s" {
                assert_eq!(entries.string(), Some("3"));
            } else {
                entries.skip(signature).unwrap();
            }
            seen.push(name);
        }
        assert_eq!(seen, ["one", "two", "three"]);
        assert_eq!(r.bool(), Some(true));
        assert_eq!(r.u32(), Some(99));
        assert!(r.is_empty() && r.u32().is_none());
    }

    #[test]
    fn strings_have_no_zero_inside() {
        let bytes = message("su", |w| {
            w.string("a\0b");
            w.u32(5);
        });
        let (m, _) = parse(&bytes).unwrap();
        let mut r = m.body();
        assert_eq!((r.string(), r.u32()), (Some("a\u{fffd}b"), Some(5)));
    }

    #[test]
    fn skipping_follows_the_signature() {
        let bytes = message("(yv)s", |w| {
            w.align(8);
            w.byte(1);
            w.signature("a{sv}");
            w.array(8, |w| {
                w.entry("x", "as");
                w.array(4, |w| w.string("y"));
            });
            w.string("end");
        });
        let (m, _) = parse(&bytes).unwrap();
        let mut r = m.body();
        r.skip("(yv)").unwrap();
        assert_eq!(r.string(), Some("end"));
    }

    #[test]
    fn nonsense_never_panics() {
        let good = message("a{sv}s", |w| {
            w.array(8, |w| {
                w.entry("k", "v");
                w.signature("i");
                w.u32(5);
            });
            w.string("text");
        });
        let mut seed = 1u32;
        for _ in 0..20_000 {
            let mut bytes = good.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let at = (seed >> 8) as usize % bytes.len();
                bytes[at] = seed as u8;
            }
            if let Some((m, _)) = parse(&bytes) {
                let mut r = m.body();
                let _ = r.skip("a{sv}");
                let _ = r.string();
                let signature = m.signature.clone();
                let _ = m.body().skip(&signature);
            }
        }
        assert_eq!(type_len(&[b'a'; 200], 0), None);
        assert_eq!(type_len(b"(ii", 0), None);
    }
}
