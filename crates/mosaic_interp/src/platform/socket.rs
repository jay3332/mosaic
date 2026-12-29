//! Sockets, as `std/core/sockets.mos` asks for them: single connections, each with a number that the program has chosen.

use mosaic_scene::Str;

/// Something that takes time with a connection. The answer is [`SocketNews`].
#[derive(Clone, PartialEq, Debug)]
pub enum SocketCall {
    /// Connects. The answer is one of the first five kinds of news.
    Open {
        /// Its number.
        line: i32,
        /// Begins with `ws://` or `wss://`.
        url: Str,
        /// Names of protocols, the best one first.
        protocols: Vec<Str>,
    },
    /// Waits for the next message, or for the end.
    Receive(i32),
    /// Sends a text. The answer is [`SocketNews::Done`] when it has left. Without a connection it never comes.
    Send(i32, Str),
    /// The same for bytes.
    SendBytes(i32, Vec<u8>),
    /// Waits until the network is back. Without a way to know it, the answer never comes.
    Online,
}

/// What has happened to a connection: the cases of the library's `What`, in their order, and that something is done.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SocketNews {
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
    Text(Str),
    /// A message.
    Bytes(Vec<u8>),
    /// It is over, with a code and a reason. 1006 says that it broke.
    Closed(u16, String),
    /// What was sent has left, or the network is back.
    Done,
}
