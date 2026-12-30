//! WebSockets, for native programs and for the interpreter: single connections, as the service `wire` in `std/core/sockets.mos` asks for them.
//! What is around them, such as connecting again, is written in Mosaic.
//!
//! On Linux and BSD, [`protocol`] speaks RFC 6455 over a connection of libcurl, which knows the certificates and proxies of the machine. Windows and
//! Apple's systems have WebSockets of their own.

#[cfg(not(target_family = "wasm"))]
mod door;
mod protocol;
#[cfg(feature = "server")]
pub mod server;
#[cfg_attr(not(any(unix, windows)), allow(dead_code))]
#[cfg_attr(target_os = "android", allow(dead_code))]
mod shared;

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod session;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "system/curl.rs"]
mod system;
#[cfg(windows)]
#[path = "system/windows.rs"]
mod system;
#[cfg(target_vendor = "apple")]
#[path = "system/apple.rs"]
mod system;
#[cfg(not(any(unix, windows)))]
#[path = "system/none.rs"]
mod system;
#[cfg(target_os = "android")]
#[path = "system/none.rs"]
mod system;

use std::collections::HashMap;
use std::sync::Arc;

#[cfg(not(target_family = "wasm"))]
pub use door::{Door, Ear, MADE_UP_PORT};
pub use shared::finish;

/// What has happened to a connection.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum News {
    /// It is there.
    Open,
    /// Nobody answers.
    Offline,
    /// The server has refused with this status.
    Refused(u16),
    /// Something else is wrong, which may be better the next time.
    Failed(String),
    /// Something else is wrong, and always will be.
    Impossible(String),
    /// A message.
    Text(String),
    /// A message.
    Bytes(Vec<u8>),
    /// It is over, with a code and a reason. 1006 says that it broke.
    Closed(u16, String),
    /// What was sent has left.
    Done,
}

/// What is sent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Data {
    /// A message with a text.
    Text(String),
    /// One with bytes.
    Bytes(Vec<u8>),
}

/// Whom to connect to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Call {
    /// Begins with `ws://` or `wss://`.
    pub url: String,
    /// Names of protocols, the best one first.
    pub protocols: Vec<String>,
    /// What the server is told about the program, or empty.
    pub agent: String,
}

/// Gets every answer, with the key of the question, on any thread.
pub type Tell = Arc<dyn Fn(u64, News) + Send + Sync>;

/// The connections of a program, by the numbers that it has given them.
pub struct Lines {
    lines: HashMap<i32, system::Line>,
    tell: Tell,
}

impl std::fmt::Debug for Lines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lines").finish_non_exhaustive()
    }
}

impl Lines {
    /// None yet. `tell` gets all answers.
    pub fn new(tell: Tell) -> Self {
        Self {
            lines: HashMap::new(),
            tell,
        }
    }

    /// Connects. The answer is `Open`, `Offline`, `Refused`, `Failed` or `Impossible`.
    pub fn open(&mut self, line: i32, key: u64, call: Call) {
        if let Some(why) = protocol::problem(&call) {
            return (self.tell)(key, News::Impossible(why.to_owned()));
        }
        let made = system::Line::open(call, key, self.tell.clone());
        self.lines.insert(line, made);
    }

    /// Asks for the next message, or the end: `Text`, `Bytes`, `Closed` or `Failed`.
    pub fn receive(&mut self, line: i32, key: u64) {
        match self.lines.get(&line) {
            Some(line) => line.receive(key),
            None => (self.tell)(key, News::Closed(protocol::BROKEN, String::new())),
        }
    }

    /// Sends a message, after those before it. The answer is `Done` when it has left. It never comes if the connection is over before.
    pub fn send(&mut self, line: i32, key: u64, data: Data) {
        if let Some(line) = self.lines.get(&line) {
            line.send(key, data);
        }
    }

    /// Closes a connection with the code 1000, or gives up connecting, and forgets it.
    pub fn close(&mut self, line: i32) {
        // `Line` does it when it is dropped.
        self.lines.remove(&line);
    }

    /// Does that with all of them.
    pub fn close_all(&mut self) {
        self.lines.clear();
    }
}
