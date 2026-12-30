//! Sockets of a program that runs in the interpreter, over the same connections as in native programs.

use std::sync::mpsc::Sender;

use mosaic_interp::Str;
use mosaic_interp::platform::{OperationId, SocketCall, SocketNews};
use mosaic_socket::{Call, Data, Lines, News};

use super::{Arrival, Found, Wake};

/// The connections of a program. They are closed when this is dropped.
pub(super) struct Sockets(Lines);

impl Sockets {
    pub fn new(to_here: Sender<Arrival>, wake: Wake) -> Self {
        // Many threads tell something, and each takes a copy.
        let to_here = std::sync::Mutex::new(to_here);
        Self(Lines::new(std::sync::Arc::new(move |key, news| {
            let to_here = to_here
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let arrival = (Some(OperationId(key)), Found::Socket(news));
            if to_here.send(arrival).is_ok() {
                wake();
            }
        })))
    }

    pub fn start(&mut self, OperationId(key): OperationId, call: SocketCall, agent: &str) {
        match call {
            SocketCall::Open {
                line,
                url,
                protocols,
            } => {
                let call = Call {
                    url: url.to_string(),
                    protocols: protocols.iter().map(ToString::to_string).collect(),
                    agent: agent.to_owned(),
                };
                self.0.open(line, key, call);
            }
            SocketCall::Receive(line) => self.0.receive(line, key),
            SocketCall::Send(line, text) => self.0.send(line, key, Data::Text(text.to_string())),
            SocketCall::SendBytes(line, data) => self.0.send(line, key, Data::Bytes(data)),
            // Nothing here tells it.
            SocketCall::Online => {}
        }
    }

    pub fn close(&mut self, line: i32) {
        self.0.close(line);
    }
}

impl Drop for Sockets {
    fn drop(&mut self) {
        // The command may end right after its program.
        self.0.close_all();
        mosaic_socket::finish();
    }
}

/// Texts of the program stay on its thread, so this happens there.
pub(super) fn told(news: News) -> SocketNews {
    match news {
        News::Open => SocketNews::Open,
        News::Offline => SocketNews::Offline,
        News::Refused(status) => SocketNews::Refused(status),
        News::Failed(why) => SocketNews::Failed(why),
        News::Impossible(why) => SocketNews::Impossible(why),
        News::Text(text) => SocketNews::Text(Str::new(&text)),
        News::Bytes(bytes) => SocketNews::Bytes(bytes),
        News::Closed(code, why) => SocketNews::Closed(code, why),
        News::Done => SocketNews::Done,
    }
}
