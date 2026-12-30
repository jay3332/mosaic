//! RFC 6455, as a client speaks it: bytes in and bytes out, and nothing of the system.
#![cfg_attr(
    not(all(unix, not(target_vendor = "apple"), not(target_os = "android"))),
    allow(dead_code)
)]

use crate::Call;

/// The code that no server sends: the connection broke.
pub(crate) const BROKEN: u16 = 1006;
/// What a program is told when the server breaks the rules and the system doesn't say which.
#[cfg(any(windows, target_vendor = "apple"))]
pub(crate) const WRONG: &str =
    "The connection was closed because of the server: it sent something that isn't allowed";
/// The largest message that is taken. A server could fill the memory with one that never ends.
pub(crate) const LARGEST: usize = 64 << 20;
/// The largest answer of a server before the first message.
const LARGEST_ANSWER: usize = 64 << 10;

/// What is wrong with a call, whatever a server says.
pub(crate) fn problem(call: &Call) -> Option<&'static str> {
    let is_word = |name: &String| {
        !name.is_empty()
            && (name.bytes()).all(|c| c.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?={}".contains(&c))
    };
    let mut names = call.protocols.iter().enumerate();
    if !names.all(|(i, name)| is_word(name) && !call.protocols[..i].contains(name)) {
        return Some("The name of a protocol can't be used, or is there twice");
    }
    Address::read(&call.url).err()
}

/// The parts of an address.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Address {
    pub is_secure: bool,
    /// The host, and the port if it was written.
    pub host: String,
    /// The path and the query.
    pub path: String,
}

impl Address {
    pub fn read(url: &str) -> Result<Self, &'static str> {
        let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
        let is_secure = scheme.eq_ignore_ascii_case("wss");
        if !is_secure && !scheme.eq_ignore_ascii_case("ws") {
            return Err("The address must begin with wss:// or ws://");
        }
        let rest = rest.split('#').next().unwrap_or_default();
        let (host, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        // Who this is belongs into a message.
        let host = host.rsplit('@').next().unwrap_or_default();
        let name = host.strip_prefix('[').map_or_else(
            || host.split(':').next().unwrap_or_default(),
            |inside| inside.split(']').next().unwrap_or_default(),
        );
        if name.is_empty() {
            return Err("The address has no host");
        }
        if !host.is_ascii() {
            return Err("The host of the address must be written in its form with xn--");
        }
        if !(host.bytes()).all(|c| c.is_ascii_alphanumeric() || b"-._~[]:%".contains(&c)) {
            return Err("The host of the address has a character that isn't possible there");
        }
        let mut written = String::with_capacity(path.len() + 1);
        if !path.starts_with('/') {
            written.push('/');
        }
        for byte in path.bytes() {
            if byte.is_ascii_graphic() {
                written.push(byte.into());
            } else {
                written += &format!("%{byte:02X}");
            }
        }
        Ok(Self {
            is_secure,
            host: host.to_owned(),
            path: written,
        })
    }
}

/// Sixteen random bytes as the key that shows that the server has read the question.
pub(crate) fn key(random: [u8; 16]) -> String {
    base64(&random)
}

/// The question to the server.
pub(crate) fn question(address: &Address, key: &str, call: &Call) -> String {
    let Address { host, path, .. } = address;
    let mut text = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
    );
    if !call.protocols.is_empty() {
        let names = call.protocols.join(", ");
        text += &format!("Sec-WebSocket-Protocol: {names}\r\n");
    }
    if !call.agent.is_empty() && call.agent.bytes().all(|c| c.is_ascii_graphic()) {
        text += &format!("User-Agent: {}\r\n", call.agent);
    }
    text + "\r\n"
}

/// What a server has said to the question.
#[derive(PartialEq, Eq, Debug)]
pub(crate) enum Said {
    /// Nothing whole yet.
    More,
    /// Yes. So many bytes were the answer, and messages follow.
    Yes(usize),
    /// Another status.
    No(u16),
    /// Something that isn't an answer to it.
    Wrong(&'static str),
}

/// Reads the answer to a question with this key.
pub(crate) fn said(bytes: &[u8], key: &str, protocols: &[String]) -> Said {
    let Some(end) = bytes.windows(4).position(|four| four == b"\r\n\r\n") else {
        return if bytes.len() > LARGEST_ANSWER {
            Said::Wrong("The answer of the server is too long")
        } else {
            Said::More
        };
    };
    let text = String::from_utf8_lossy(&bytes[..end]);
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let is_http = first
        .next()
        .is_some_and(|version| version.starts_with("HTTP/1."));
    let status = first.next().and_then(|status| status.parse().ok());
    let Some(status) = status.filter(|_| is_http) else {
        return Said::Wrong("The server doesn't speak HTTP");
    };
    if status != 101 {
        return Said::No(status);
    }
    let all: Vec<(&str, &str)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name, value.trim()))
        .collect();
    let values = |wanted: &str| {
        let named = all
            .iter()
            .filter(move |(name, _)| name.eq_ignore_ascii_case(wanted));
        let words: Vec<&str> = named
            .flat_map(|(_, value)| value.split(',').map(str::trim))
            .collect();
        words
    };
    let has = |name, wanted: &str| {
        values(name)
            .iter()
            .any(|word| word.eq_ignore_ascii_case(wanted))
    };
    if !has("upgrade", "websocket") || !has("connection", "upgrade") {
        return Said::Wrong("The server doesn't speak WebSocket");
    }
    if values("sec-websocket-accept") != [accepted(key)] {
        return Said::Wrong("The server has answered another question");
    }
    let chosen = values("sec-websocket-protocol");
    let is_known = |name: &&str| protocols.iter().any(|known| known == name);
    if chosen.len() > 1 || !chosen.iter().all(is_known) {
        return Said::Wrong("The server has chosen a protocol that the program doesn't know");
    }
    if !values("sec-websocket-extensions").is_empty() {
        return Said::Wrong("The server uses an extension that nobody has asked for");
    }
    Said::Yes(end + 4)
}

/// What a server makes of a key to show that it has read it.
pub(crate) fn accepted(key: &str) -> String {
    let text = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64(&sha1(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let all = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            text.push(if i <= three.len() {
                SIGNS[(all >> (18 - 6 * i)) as usize & 63].into()
            } else {
                '='
            });
        }
    }
    text
}

/// The protocol wants it. It keeps nothing secret.
fn sha1(bytes: &[u8]) -> [u8; 20] {
    let mut all = bytes.to_vec();
    all.push(0x80);
    all.resize(all.len().next_multiple_of(64), 0);
    if all.len() < bytes.len() + 9 {
        all.resize(all.len() + 64, 0);
    }
    let end = all.len() - 8;
    all[end..].copy_from_slice(&(bytes.len() as u64 * 8).to_be_bytes());
    let mut state: [u32; 5] = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    for block in all.as_chunks::<64>().0 {
        let mut w = [0; 80];
        for (word, four) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*four);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..20 => (b & c | !b & d, 0x5a82_7999),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => (b & c | b & d | c & d, 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6_u32),
            };
            let next = (a.rotate_left(5).wrapping_add(f))
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
        }
        for (sum, now) in state.iter_mut().zip([a, b, c, d, e]) {
            *sum = sum.wrapping_add(now);
        }
    }
    let mut out = [0; 20];
    for (four, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *four = word.to_be_bytes();
    }
    out
}

/// What a frame is, as its number in the protocol.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub(crate) enum Kind {
    Text = 1,
    Bytes = 2,
    Close = 8,
    Ping = 9,
    Pong = 10,
}

/// Writes a whole message as one frame. Clients change each byte with four random ones, so that nobody can make a program send something that looks
/// like another protocol.
pub(crate) fn write(out: &mut Vec<u8>, kind: Kind, data: &[u8], mask: [u8; 4]) {
    const MASKED: u8 = 0x80;
    out.reserve(data.len() + 14);
    out.push(0x80 | kind as u8);
    match data.len() {
        length @ 0..126 => out.push(MASKED | length as u8),
        length @ 126..0x1_0000 => {
            out.push(MASKED | 126);
            out.extend((length as u16).to_be_bytes());
        }
        length => {
            out.push(MASKED | 127);
            out.extend((length as u64).to_be_bytes());
        }
    }
    out.extend(mask);
    let start = out.len();
    out.extend(data);
    for four in out[start..].chunks_mut(4) {
        for (byte, mask) in four.iter_mut().zip(mask) {
            *byte ^= mask;
        }
    }
}

/// What the end of a connection says about its reason.
pub(crate) fn closing(code: u16, why: &str) -> Vec<u8> {
    // No frame of this kind has more than 125 bytes.
    let mut end = why.len().min(123);
    while !why.is_char_boundary(end) {
        end -= 1;
    }
    let why = &why[..end];
    [&code.to_be_bytes(), why.as_bytes()].concat()
}

/// What a server has sent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Event {
    Text(String),
    Bytes(Vec<u8>),
    Ping(Vec<u8>),
    Pong,
    /// 1005 is a server that gives no code.
    Close(u16, String),
}

/// A server that doesn't keep to the protocol, or sends too much: the code for it, and why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Wrong(pub u16, pub &'static str);

/// Makes messages of bytes that come in pieces of any size.
#[derive(Debug, Default)]
pub(crate) struct Reader {
    /// What wasn't read yet begins at `at`.
    bytes: Vec<u8>,
    at: usize,
    /// A message whose end hasn't come: whether it is a text.
    is_text: Option<bool>,
    message: Vec<u8>,
}

impl Reader {
    pub fn feed(&mut self, bytes: &[u8]) {
        // What was read is dropped here, once for many small messages.
        self.bytes.drain(..self.at);
        self.at = 0;
        self.bytes.extend_from_slice(bytes);
    }

    /// The next message, if all of it is there.
    pub fn read(&mut self) -> Result<Option<Event>, Wrong> {
        const PROTOCOL: u16 = 1002;
        loop {
            let bytes = &self.bytes[self.at..];
            let &[first, second, ref rest @ ..] = bytes else {
                return Ok(None);
            };
            let (is_last, kind) = (first & 0x80 != 0, first & 15);
            if first & 0x70 != 0 {
                return Err(Wrong(PROTOCOL, "it uses bits that mean nothing"));
            }
            if second & 0x80 != 0 {
                return Err(Wrong(PROTOCOL, "it sends as a client does"));
            }
            let (length, head) = match (second, rest) {
                (126, &[a, b, ..]) => (u64::from(u16::from_be_bytes([a, b])), 4),
                (127, &[a, b, c, d, e, f, g, h, ..]) => {
                    (u64::from_be_bytes([a, b, c, d, e, f, g, h]), 10)
                }
                (126 | 127, _) => return Ok(None),
                (length, _) => (length.into(), 2),
            };
            let is_control = kind >= 8;
            if is_control && (!is_last || length > 125) {
                return Err(Wrong(
                    PROTOCOL,
                    "a message about the connection is too long",
                ));
            }
            if !is_control && length.saturating_add(self.message.len() as u64) > LARGEST as u64 {
                return Err(Wrong(1009, "a message has more than 64 MB"));
            }
            let Some(data) = bytes.get(head..head + length as usize) else {
                return Ok(None);
            };
            self.at += head + data.len();
            match kind {
                0..=2 => {
                    match (kind, self.is_text) {
                        (0, Some(_)) => {}
                        (1 | 2, None) => self.is_text = Some(kind == 1),
                        _ => return Err(Wrong(PROTOCOL, "the parts of a message are mixed up")),
                    }
                    self.message.extend_from_slice(data);
                    if !is_last {
                        continue;
                    }
                    let message = std::mem::take(&mut self.message);
                    if self.is_text.take() == Some(false) {
                        return Ok(Some(Event::Bytes(message)));
                    }
                    let text = String::from_utf8(message)
                        .map_err(|_| Wrong(1007, "a text isn't UTF-8"))?;
                    return Ok(Some(Event::Text(text)));
                }
                8 => return closed(data).map(Some),
                9 => return Ok(Some(Event::Ping(data.to_vec()))),
                10 => return Ok(Some(Event::Pong)),
                _ => return Err(Wrong(PROTOCOL, "it sends something unknown")),
            }
        }
    }
}

fn closed(data: &[u8]) -> Result<Event, Wrong> {
    let (code, why) = match data {
        [] => return Ok(Event::Close(1005, String::new())),
        &[a, b, ref why @ ..] => (u16::from_be_bytes([a, b]), why),
        [_] => return Err(Wrong(1002, "it closes with half of a code")),
    };
    if !matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999) {
        return Err(Wrong(1002, "it closes with a code that doesn't exist"));
    }
    match std::str::from_utf8(why) {
        Ok(why) => Ok(Event::Close(code, why.to_owned())),
        Err(_) => Err(Wrong(1007, "a text isn't UTF-8")),
    }
}

#[cfg(test)]
mod tests;
