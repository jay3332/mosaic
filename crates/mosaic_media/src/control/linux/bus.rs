//! D-Bus, as far as a program needs it that is asked and says what is new.

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

/// Longer messages end the connection. Nobody sends anything that comes close.
const LONGEST: usize = 1 << 20;
/// How long the bus may take for an answer or to read what is sent.
const PATIENCE: Duration = Duration::from_secs(2);

/// A value that can be sent.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Value {
    Text(String),
    /// The name of an object, which begins with a slash.
    Path(String),
    Yes(bool),
    Float(f64),
    Long(i64),
    Texts(Vec<String>),
    /// Names with values of any type.
    Map(Vec<(&'static str, Value)>),
}

impl Value {
    pub fn text(text: &str) -> Self {
        // D-Bus has no texts with a zero in them.
        Self::Text(text.replace('\0', ""))
    }

    fn signature(&self) -> &'static str {
        match self {
            Self::Text(_) => "s",
            Self::Path(_) => "o",
            Self::Yes(_) => "b",
            Self::Float(_) => "d",
            Self::Long(_) => "x",
            Self::Texts(_) => "as",
            Self::Map(_) => "a{sv}",
        }
    }
}

/// Writes in the way of the bus: everything begins at a multiple of its size.
#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }

    fn number(&mut self, value: u32) {
        self.align(4);
        self.0.extend(value.to_le_bytes());
    }

    fn text(&mut self, text: &str) {
        self.number(text.len() as u32);
        self.0.extend(text.as_bytes());
        self.0.push(0);
    }

    fn signature(&mut self, signature: &str) {
        self.0.push(signature.len() as u8);
        self.0.extend(signature.as_bytes());
        self.0.push(0);
    }

    /// A list whose items begin at multiples of `align`.
    fn list(&mut self, align: usize, items: impl FnOnce(&mut Self)) {
        self.number(0);
        let length = self.0.len();
        self.align(align);
        let start = self.0.len();
        items(self);
        let bytes = (self.0.len() - start) as u32;
        self.0[length - 4..length].copy_from_slice(&bytes.to_le_bytes());
    }

    fn any(&mut self, value: &Value) {
        self.signature(value.signature());
        self.value(value);
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Text(text) | Value::Path(text) => self.text(text),
            Value::Yes(yes) => self.number(u32::from(*yes)),
            Value::Float(value) => {
                self.align(8);
                self.0.extend(value.to_le_bytes());
            }
            Value::Long(value) => {
                self.align(8);
                self.0.extend(value.to_le_bytes());
            }
            Value::Texts(texts) => self.list(4, |list| {
                for text in texts {
                    list.text(text);
                }
            }),
            Value::Map(entries) => self.list(8, |list| {
                for (name, value) in entries {
                    list.align(8);
                    list.text(name);
                    list.any(value);
                }
            }),
        }
    }
}

/// Reads arguments. Everything gives nothing if the bytes end too early.
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    is_little: bool,
}

impl<'a> Reader<'a> {
    fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let bytes = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(bytes)
    }

    fn number(&mut self) -> Option<u32> {
        self.align(4);
        let bytes = self.take(4)?.try_into().ok()?;
        Some(match self.is_little {
            true => u32::from_le_bytes(bytes),
            false => u32::from_be_bytes(bytes),
        })
    }

    pub fn long(&mut self) -> Option<i64> {
        self.align(8);
        let bytes = self.take(8)?.try_into().ok()?;
        Some(match self.is_little {
            true => i64::from_le_bytes(bytes),
            false => i64::from_be_bytes(bytes),
        })
    }

    pub fn text(&mut self) -> Option<&'a str> {
        let length = self.number()? as usize;
        let text = std::str::from_utf8(self.take(length)?).ok()?;
        self.take(1)?;
        Some(text)
    }

    fn signature(&mut self) -> Option<&'a str> {
        let length = usize::from(self.take(1)?[0]);
        let text = std::str::from_utf8(self.take(length)?).ok()?;
        self.take(1)?;
        Some(text)
    }
}

/// A message that has arrived.
#[derive(Default, Debug)]
pub(super) struct Message {
    kind: u8,
    wants_answer: bool,
    serial: u32,
    /// For answers, to which call.
    answers: u32,
    pub interface: String,
    pub member: String,
    sender: String,
    /// The types of the arguments.
    pub signature: String,
    is_little: bool,
    body: Vec<u8>,
}

const CALL: u8 = 1;
const ANSWER: u8 = 2;
const ERROR: u8 = 3;
const SIGNAL: u8 = 4;

impl Message {
    pub fn is_call(&self) -> bool {
        self.kind == CALL
    }

    pub fn arguments(&self) -> Reader<'_> {
        Reader {
            bytes: &self.body,
            at: 0,
            is_little: self.is_little,
        }
    }

    /// The first message in what has arrived, and how long it is. Nothing if it isn't complete, and an error if it is none.
    fn read(bytes: &[u8]) -> io::Result<Option<(Self, usize)>> {
        let wrong = || io::Error::from(io::ErrorKind::InvalidData);
        let Some(head) = bytes.get(..16) else {
            return Ok(None);
        };
        let is_little = head[0] == b'l';
        let mut reader = Reader {
            bytes,
            at: 4,
            is_little,
        };
        let mut number = || {
            reader
                .number()
                .map(|number| number as usize)
                .ok_or_else(wrong)
        };
        let (body, serial, fields) = (number()?, number()?, number()?);
        if body > LONGEST || fields > LONGEST {
            return Err(wrong());
        }
        let start = (16 + fields).next_multiple_of(8);
        let Some(content) = bytes.get(start..start + body) else {
            return Ok(None);
        };
        let mut message = Self {
            kind: head[1],
            wants_answer: head[2] & 1 == 0,
            serial: serial as u32,
            is_little,
            body: content.to_vec(),
            ..Self::default()
        };
        reader.bytes = &bytes[..16 + fields];
        while reader.at < reader.bytes.len() {
            message.field(&mut reader).ok_or_else(wrong)?;
        }
        Ok(Some((message, start + body)))
    }

    /// One of the things that are said before the arguments.
    fn field(&mut self, reader: &mut Reader<'_>) -> Option<()> {
        reader.align(8);
        let code = reader.take(1)?[0];
        match reader.signature()? {
            "u" => {
                let number = reader.number()?;
                if code == 5 {
                    self.answers = number;
                }
            }
            "g" => {
                let signature = reader.signature()?;
                if code == 8 {
                    signature.clone_into(&mut self.signature);
                }
            }
            "s" | "o" => {
                let text = reader.text()?;
                match code {
                    2 => text.clone_into(&mut self.interface),
                    3 => text.clone_into(&mut self.member),
                    7 => text.clone_into(&mut self.sender),
                    _ => {}
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// A connection to the bus of the person who is signed in.
pub(super) struct Bus {
    stream: UnixStream,
    input: Vec<u8>,
    serial: u32,
}

impl Bus {
    pub fn open() -> io::Result<Self> {
        let stream = connect()?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let mut this = Self {
            stream,
            input: Vec::new(),
            serial: 0,
        };
        // SAFETY: this always succeeds.
        let user = unsafe { libc::getuid() }.to_string();
        let user: String = user.bytes().map(|digit| format!("{digit:02x}")).collect();
        this.stream
            .write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes())?;
        let mut answer = Vec::new();
        while !answer.ends_with(b"\r\n") {
            let mut byte = [0];
            this.stream.read_exact(&mut byte)?;
            answer.push(byte[0]);
            if answer.len() > 1000 {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        if !answer.starts_with(b"OK ") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        this.stream.write_all(b"BEGIN\r\n")?;
        this.ask_bus("Hello", "", |_| {})?;
        Ok(this)
    }

    /// Takes a name, by which others find this program.
    pub fn take_name(&mut self, name: &str) -> io::Result<()> {
        /// Not to wait until somebody else gives it up.
        const NOW_OR_NEVER: u32 = 4;
        self.ask_bus("RequestName", "su", |arguments| {
            arguments.text(name);
            arguments.number(NOW_OR_NEVER);
        })
    }

    /// Asks the bus itself for something, and waits until it is done.
    fn ask_bus(
        &mut self,
        member: &str,
        signature: &str,
        arguments: impl FnOnce(&mut Writer),
    ) -> io::Result<()> {
        const BUS: &str = "org.freedesktop.DBus";
        let fields = [
            (1, "o", "/org/freedesktop/DBus"),
            (2, "s", BUS),
            (3, "s", member),
            (6, "s", BUS),
            (8, "g", signature),
        ];
        let call = self.send(CALL, 0, &fields, arguments)?;
        loop {
            // Nobody knows this program yet, so nobody else asks for anything.
            let message = match self.next()? {
                Some(message) => message,
                None => self.wait()?,
            };
            if message.answers == call {
                return match message.kind {
                    ANSWER => Ok(()),
                    _ => Err(io::ErrorKind::PermissionDenied.into()),
                };
            }
        }
    }

    /// Waits for a message.
    fn wait(&mut self) -> io::Result<Message> {
        loop {
            self.receive()?;
            if let Some(message) = self.next()? {
                return Ok(message);
            }
        }
    }

    /// Reads what has arrived, and waits if that is nothing.
    pub fn receive(&mut self) -> io::Result<()> {
        let mut chunk = [0; 4096];
        match self.stream.read(&mut chunk)? {
            0 => Err(io::ErrorKind::UnexpectedEof.into()),
            count => {
                self.input.extend(&chunk[..count]);
                Ok(())
            }
        }
    }

    /// The next message, if there is one.
    pub fn next(&mut self) -> io::Result<Option<Message>> {
        let Some((message, length)) = Message::read(&self.input)? else {
            return Ok(None);
        };
        self.input.drain(..length);
        Ok(Some(message))
    }

    pub fn stream(&self) -> &UnixStream {
        &self.stream
    }

    /// Answers a call with values.
    pub fn answer(&mut self, call: &Message, signature: &str, values: &[Answer]) -> io::Result<()> {
        if !call.wants_answer {
            return Ok(());
        }
        let fields = [(6, "s", call.sender.as_str()), (8, "g", signature)];
        self.send(ANSWER, call.serial, &fields, |arguments| {
            for value in values {
                match value {
                    Answer::Any(value) => arguments.any(value),
                    Answer::Just(value) => arguments.value(value),
                }
            }
        })
        .map(drop)
    }

    /// Says that something can't be done.
    pub fn refuse(&mut self, call: &Message, error: &str, text: &str) -> io::Result<()> {
        if !call.wants_answer {
            return Ok(());
        }
        let fields = [
            (4, "s", error),
            (6, "s", call.sender.as_str()),
            (8, "g", "s"),
        ];
        self.send(ERROR, call.serial, &fields, |arguments| {
            arguments.text(text)
        })
        .map(drop)
    }

    /// Tells everybody who listens.
    pub fn tell(
        &mut self,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        values: &[Value],
    ) -> io::Result<()> {
        let fields = [
            (1, "o", path),
            (2, "s", interface),
            (3, "s", member),
            (8, "g", signature),
        ];
        self.send(SIGNAL, 0, &fields, |arguments| {
            for value in values {
                arguments.value(value);
            }
        })
        .map(drop)
    }

    /// Sends a message, and gives its number.
    fn send(
        &mut self,
        kind: u8,
        answers: u32,
        fields: &[(u8, &str, &str)],
        arguments: impl FnOnce(&mut Writer),
    ) -> io::Result<u32> {
        self.serial = self.serial.wrapping_add(1).max(1);
        let mut body = Writer::default();
        arguments(&mut body);
        let mut out = Writer::default();
        out.0.extend([b'l', kind, u8::from(kind != CALL), 1]);
        out.number(body.0.len() as u32);
        out.number(self.serial);
        out.list(8, |list| {
            for (code, kind, text) in fields.iter().filter(|field| !field.2.is_empty()) {
                list.align(8);
                list.0.push(*code);
                list.signature(kind);
                match *kind {
                    "g" => list.signature(text),
                    _ => list.text(text),
                }
            }
            if answers != 0 {
                list.align(8);
                list.0.push(5);
                list.signature("u");
                list.number(answers);
            }
        });
        out.align(8);
        out.0.extend(body.0);
        self.stream.write_all(&out.0)?;
        Ok(self.serial)
    }
}

/// How a value is sent as an answer.
pub(super) enum Answer {
    /// With its type, because the one who asks can't know it.
    Any(Value),
    Just(Value),
}

/// Finds the bus and connects to it.
fn connect() -> io::Result<UnixStream> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let Some(addresses) = std::env::var("DBUS_SESSION_BUS_ADDRESS")
        .ok()
        .filter(|addresses| !addresses.is_empty())
    else {
        let folder = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(missing)?;
        return UnixStream::connect(PathBuf::from(folder).join("bus"));
    };
    let connect = |address: &str| {
        let options = address.trim().strip_prefix("unix:")?;
        options.split(',').find_map(|option| {
            let (key, value) = option.split_once('=')?;
            match key {
                "path" => UnixStream::connect(PathBuf::from(decode(value)?)).ok(),
                #[cfg(target_os = "linux")]
                "abstract" => {
                    use std::os::linux::net::SocketAddrExt;
                    let name = decode(value)?;
                    let name = name.as_encoded_bytes();
                    let address = std::os::unix::net::SocketAddr::from_abstract_name(name).ok()?;
                    UnixStream::connect_addr(&address).ok()
                }
                _ => None,
            }
        })
    };
    addresses.split(';').find_map(connect).ok_or_else(missing)
}

/// Takes `%20` and the like out of an address.
fn decode(text: &str) -> Option<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'%' => {
                let digits =
                    [bytes.next()?, bytes.next()?].map(|digit| (digit as char).to_digit(16));
                (digits[0]? * 16 + digits[1]?) as u8
            }
            byte => byte,
        });
    }
    Some(std::ffi::OsString::from_vec(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_from_others_never_panic() {
        // A call with two texts and a number.
        let (mine, other) = UnixStream::pair().unwrap();
        let mut bus = Bus {
            stream: mine,
            input: Vec::new(),
            serial: 0,
        };
        let fields = [
            (1, "o", "/a"),
            (2, "s", "b.c"),
            (3, "s", "Do"),
            (7, "s", ":1.2"),
            (8, "g", "sx"),
        ];
        bus.send(CALL, 0, &fields, |arguments| {
            arguments.text("one");
            arguments.value(&Value::Long(-5));
        })
        .unwrap();
        drop(bus);
        let mut bytes = Vec::new();
        (&other).read_to_end(&mut bytes).unwrap();
        let (message, length) = Message::read(&bytes).unwrap().unwrap();
        assert_eq!(length, bytes.len());
        let names = (&*message.interface, &*message.member, &*message.sender);
        assert_eq!(names, ("b.c", "Do", ":1.2"));
        let mut arguments = message.arguments();
        assert_eq!(
            (arguments.text(), arguments.long()),
            (Some("one"), Some(-5))
        );
        assert_eq!(arguments.long(), None);

        // Pieces, and every byte with other values.
        for length in 0..bytes.len() {
            assert!(Message::read(&bytes[..length]).unwrap().is_none());
        }
        for at in 0..bytes.len() {
            for value in [0, 1, 7, 0x40, 0x7f, 0x80, 0xff] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                if let Ok(Some((message, _))) = Message::read(&damaged) {
                    let mut arguments = message.arguments();
                    let _ = (arguments.text(), arguments.long(), arguments.signature());
                }
            }
        }
    }

    #[test]
    fn addresses_are_decoded() {
        assert_eq!(decode("/a%20b%2f"), Some("/a b/".into()));
        assert_eq!(decode("/a%2"), None);
        assert_eq!(decode("/a%zz"), None);
    }
}
