//! One connection from its question to its end, over a stream of bytes. It runs on a thread of its own.

use std::collections::VecDeque;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, ErrorKind};
use std::time::{Duration, Instant};

use crate::protocol::{self, Address, BROKEN, Event, Kind, Reader, Said, Wrong};
use crate::shared::{Leaving, Shared};
use crate::{Call, Data, News};

/// A connection that never holds up its thread.
pub(crate) trait Stream {
    /// Reads what is there. 0 is the end, and [`ErrorKind::WouldBlock`] that there is nothing yet.
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize>;
    /// Writes as much as goes. After [`ErrorKind::WouldBlock`], it is called again with the same bytes at the same place.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize>;
    /// Waits until there is something to read, if that is wanted, or until writing goes on, or [`Line`](crate::system::Line) wakes it, or for so long.
    fn wait(&mut self, reads: bool, writes: bool, limit: Duration) -> io::Result<()>;
}

/// How long a connection may take.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Times {
    /// Until the server has answered the question.
    pub question: Duration,
    /// Without a word from the server, until it is asked whether it is there.
    pub silence: Duration,
    /// Until it must have answered that.
    pub patience: Duration,
    /// After our last message, until the server has closed too.
    pub parting: Duration,
}

impl Times {
    pub const USUAL: Self = Self {
        question: Duration::from_secs(30),
        silence: Duration::from_secs(30),
        patience: Duration::from_secs(10),
        parting: Duration::from_secs(1),
    };
}

/// A whole number of messages is written in pieces of about this size.
const PIECE: usize = 64 << 10;

/// Numbers that nobody can guess, from the secret that the standard library gets from the system.
struct Random(RandomState, u64);

impl Random {
    fn next(&mut self) -> [u8; 8] {
        self.1 += 1;
        self.0.hash_one(self.1).to_le_bytes()
    }

    fn mask(&mut self) -> [u8; 4] {
        let [a, b, c, d, ..] = self.next();
        [a, b, c, d]
    }
}

/// What is on its way out.
#[derive(Default)]
struct Out {
    /// Stays where it is until all of it is written.
    piece: Vec<u8>,
    written: usize,
    /// Where messages end in it, with the keys of their answers.
    ends: VecDeque<(usize, u64)>,
    /// About the connection, so that it goes before other messages.
    first: Vec<(Kind, Vec<u8>)>,
}

/// Runs a connection until its end.
pub(crate) fn run(mut stream: impl Stream, call: &Call, key: u64, shared: &Shared, times: Times) {
    let mut random = Random(RandomState::new(), 0);
    let mut reader = Reader::default();
    let news = ask(&mut stream, call, shared, times, &mut random, &mut reader);
    // Before the program knows of it, so that it can't close it and end meanwhile.
    let leaving = (news == News::Open).then(Leaving::new);
    shared.answer(key, news);
    if let Some(leaving) = leaving {
        talk(
            &mut stream,
            shared,
            leaving,
            times,
            &mut random,
            &mut reader,
        );
    }
}

fn is_nothing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
}

/// Asks the server to speak WebSocket. What it has sent behind its answer goes to the reader.
fn ask(
    stream: &mut impl Stream,
    call: &Call,
    shared: &Shared,
    times: Times,
    random: &mut Random,
    reader: &mut Reader,
) -> News {
    let address = match Address::read(&call.url) {
        Ok(address) => address,
        Err(why) => return News::Impossible(why.to_owned()),
    };
    let mut secret = [0; 16];
    secret[..8].copy_from_slice(&random.next());
    secret[8..].copy_from_slice(&random.next());
    let key = protocol::key(secret);
    let question = protocol::question(&address, &key, call).into_bytes();
    let (mut written, mut answer) = (0, Vec::new());
    let end = Instant::now() + times.question;
    let mut bytes = vec![0; 4 << 10];
    loop {
        if shared.state().is_closing || Instant::now() >= end {
            return News::Offline;
        }
        if written < question.len() {
            match stream.write(&question[written..]) {
                Ok(count) => written += count,
                Err(error) if is_nothing(&error) => {}
                Err(_) => return News::Offline,
            }
        }
        match stream.read(&mut bytes) {
            Ok(0) => return News::Offline,
            Ok(count) => {
                answer.extend_from_slice(&bytes[..count]);
                match protocol::said(&answer, &key, &call.protocols) {
                    Said::More => {}
                    Said::Yes(used) => {
                        reader.feed(&answer[used..]);
                        return News::Open;
                    }
                    Said::No(status) => return News::Refused(status),
                    Said::Wrong(why) => return News::Failed(why.to_owned()),
                }
                continue;
            }
            Err(error) if is_nothing(&error) => {}
            Err(_) => return News::Offline,
        }
        let left = end.saturating_duration_since(Instant::now());
        if stream.wait(true, written < question.len(), left).is_err() {
            return News::Offline;
        }
    }
}

/// Whether the server was asked if it is still there.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Asked {
    No,
    /// The question waits behind other messages, and since then nothing of them has left.
    Waits(Instant),
    /// It has left.
    At(Instant),
}

/// Sends and receives until the end, and tells the program about it unless that has closed the connection itself.
fn talk(
    stream: &mut impl Stream,
    shared: &Shared,
    leaving: Leaving,
    times: Times,
    random: &mut Random,
    reader: &mut Reader,
) {
    let mut leaving = Some(leaving);
    let mut out = Out::default();
    let mut bytes = vec![0; PIECE];
    let mut heard = Instant::now();
    let mut asked = Asked::No;
    // One side has said its last word: when the other one isn't waited for any more.
    let mut parting: Option<Instant> = None;
    let broken = |parting: Option<Instant>| {
        if parting.is_none() {
            shared.arrived(News::Closed(BROKEN, String::new()));
        }
    };
    loop {
        let (is_closing, has_room) = {
            let state = shared.state();
            (state.is_closing, state.has_room())
        };
        if is_closing && parting.is_none() {
            out.first.push((Kind::Close, protocol::closing(1000, "")));
            parting = Some(Instant::now() + times.parting);
        }
        if fill(&mut out, shared, parting.is_some(), random) {
            match stream.write(&out.piece[out.written..]) {
                Ok(count) => {
                    out.written += count;
                    while let Some((end, key)) = out.ends.front().copied()
                        && end <= out.written
                    {
                        out.ends.pop_front();
                        shared.answer(key, News::Done);
                    }
                    if let Asked::Waits(_) = asked {
                        let now = Instant::now();
                        asked = if out.has_left() {
                            Asked::At(now)
                        } else {
                            Asked::Waits(now)
                        };
                    }
                }
                Err(error) if is_nothing(&error) => {}
                Err(_) => return broken(parting),
            }
        }
        if parting.is_some() && out.has_left() {
            drop(leaving.take());
        }

        // After the last word, only the end is waited for.
        let reads = has_room || parting.is_some();
        let mut has_read = false;
        if reads {
            match stream.read(&mut bytes) {
                Ok(0) => return broken(parting),
                Ok(count) => {
                    has_read = true;
                    reader.feed(&bytes[..count]);
                }
                Err(error) if is_nothing(&error) => {}
                Err(_) => return broken(parting),
            }
        }
        // In the first round, there may be something that has come behind the answer.
        loop {
            match reader.read() {
                Ok(None) => break,
                Ok(Some(Event::Close(..))) if parting.is_some() => {
                    // It has answered ours.
                    if out.has_left() {
                        return;
                    }
                }
                Ok(Some(_)) if parting.is_some() => {}
                Ok(Some(Event::Text(text))) => shared.arrived(News::Text(text)),
                Ok(Some(Event::Bytes(bytes))) => shared.arrived(News::Bytes(bytes)),
                Ok(Some(Event::Pong)) => {}
                Ok(Some(Event::Ping(data))) => {
                    // Only the last one needs an answer.
                    out.first.retain(|(kind, _)| *kind != Kind::Pong);
                    out.first.push((Kind::Pong, data));
                }
                Ok(Some(Event::Close(code, why))) => {
                    let answer = match code {
                        1005 => Vec::new(),
                        code => protocol::closing(code, ""),
                    };
                    out.first.push((Kind::Close, answer));
                    parting = Some(Instant::now() + times.parting);
                    shared.arrived(News::Closed(code, why));
                }
                Err(_) if parting.is_some() => return,
                Err(Wrong(code, why)) => {
                    out.first.push((Kind::Close, protocol::closing(code, why)));
                    parting = Some(Instant::now() + times.parting);
                    let why = format!("The connection was closed because of the server: {why}");
                    shared.arrived(News::Failed(why));
                    break;
                }
            }
        }
        if has_read || !reads {
            // While nothing is read, nobody knows whether the server says something.
            heard = Instant::now();
            asked = Asked::No;
        }
        if has_read {
            continue;
        }

        let now = Instant::now();
        let due = match (parting, asked) {
            (Some(end), _) => end,
            (None, Asked::No) => heard + times.silence,
            (None, Asked::Waits(since) | Asked::At(since)) => since + times.patience,
        };
        if now >= due {
            if parting.is_some() || asked != Asked::No {
                return broken(parting);
            }
            out.first.push((Kind::Ping, Vec::new()));
            asked = Asked::Waits(now);
            continue;
        }
        let writes = !out.has_left() || parting.is_none() && !shared.state().out.is_empty();
        let left = due.saturating_duration_since(now);
        if stream.wait(reads, writes, left).is_err() {
            return broken(parting);
        }
    }
}

impl Out {
    /// Whether all that was taken from the program is written.
    fn has_left(&self) -> bool {
        self.written == self.piece.len() && self.first.is_empty()
    }
}

/// Makes the next piece when the last one is written. True if there is something to write.
fn fill(out: &mut Out, shared: &Shared, is_parting: bool, random: &mut Random) -> bool {
    if out.written < out.piece.len() {
        return true;
    }
    out.piece.clear();
    out.piece.shrink_to(PIECE * 2);
    out.written = 0;
    for (kind, data) in out.first.drain(..) {
        protocol::write(&mut out.piece, kind, &data, random.mask());
    }
    while !is_parting && out.piece.len() < PIECE {
        let Some((key, data)) = shared.state().out.pop_front() else {
            break;
        };
        let (kind, data) = match &data {
            Data::Text(text) => (Kind::Text, text.as_bytes()),
            Data::Bytes(bytes) => (Kind::Bytes, &bytes[..]),
        };
        protocol::write(&mut out.piece, kind, data, random.mask());
        out.ends.push_back((out.piece.len(), key));
    }
    !out.piece.is_empty()
}

#[cfg(test)]
mod tests;
