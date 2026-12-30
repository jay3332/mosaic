//! Apple's systems: `NSURLSessionWebSocketTask`. Its functions never hold up a thread, and their handlers come on threads of the system. One thread of ours
//! has the task, and hears of everything over a channel.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::ClassType;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionWebSocketCloseCode, NSURLSessionWebSocketMessage,
    NSURLSessionWebSocketMessageType, NSURLSessionWebSocketTask,
};

use crate::protocol::{Address, BROKEN, LARGEST, WRONG};
use crate::shared::{Leaving, Shared};
use crate::{Call, Data, News, Tell};

/// How long a server may say nothing until it is asked whether it is there, and how long it may take to answer.
const SILENCE: Duration = Duration::from_secs(30);
const PATIENCE: Duration = Duration::from_secs(10);

/// What the thread hears.
enum Told {
    /// The program has done something.
    Look,
    /// The server has answered whether it is there, or the connection is over.
    Pong(bool),
    /// A message has left.
    Sent(u64),
    /// One has come. None is the end.
    Got(Option<News>),
}

/// A connection. Its thread ends some time after this is dropped.
pub(crate) struct Line {
    shared: Arc<Shared>,
    to: Sender<Told>,
}

impl Line {
    pub fn open(call: Call, key: u64, tell: Tell) -> Self {
        let shared = Shared::new(tell);
        let (to, from) = channel();
        let (there, own) = (shared.clone(), to.clone());
        let thread = std::thread::Builder::new().name("socket".to_owned());
        let started = thread.spawn(move || run(&call, key, &there, &own, &from));
        if let Err(error) = started {
            shared.answer(key, News::Failed(error.to_string()));
        }
        Self { shared, to }
    }

    /// The thread may have ended.
    fn look(&self) {
        let _ = self.to.send(Told::Look);
    }

    pub fn receive(&self, key: u64) {
        let had_room = self.shared.state().has_room();
        self.shared.ask(key);
        if !had_room {
            self.look();
        }
    }

    pub fn send(&self, key: u64, data: Data) {
        self.shared.state().out.push_back((key, data));
        self.look();
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.shared.state().is_closing = true;
        self.look();
    }
}

fn task(call: &Call) -> Result<Retained<NSURLSessionWebSocketTask>, News> {
    let wrong = |why: &str| News::Impossible(why.to_owned());
    let Address {
        is_secure,
        host,
        path,
    } = Address::read(&call.url).map_err(wrong)?;
    let scheme = if is_secure { "wss" } else { "ws" };
    // SAFETY: all of these get what their documentation wants.
    unsafe {
        let url = NSString::from_str(&format!("{scheme}://{host}{path}"));
        let url = NSURL::URLWithString(&url).ok_or_else(|| wrong("The address isn't valid"))?;
        let mut request = NSMutableURLRequest::requestWithURL(&url);
        let mut add = |name, value: &str| {
            if !value.is_empty() {
                let (name, value) = (NSString::from_str(name), NSString::from_str(value));
                request.addValue_forHTTPHeaderField(&value, &name);
            }
        };
        add("Sec-WebSocket-Protocol", &call.protocols.join(", "));
        add("User-Agent", &call.agent);
        // Without cookies and files of others.
        let how = NSURLSessionConfiguration::ephemeralSessionConfiguration();
        how.setHTTPShouldSetCookies(false);
        how.setURLCache(None);
        let session = NSURLSession::sessionWithConfiguration(&how);
        let task = session.webSocketTaskWithRequest(&request);
        task.setMaximumMessageSize(LARGEST as isize);
        task.resume();
        session.finishTasksAndInvalidate();
        Ok(task)
    }
}

fn ping(task: &NSURLSessionWebSocketTask, to: &Sender<Told>) {
    let to = to.clone();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = to.send(Told::Pong(error.is_null()));
    });
    // SAFETY: the system keeps the handler.
    unsafe { task.sendPingWithPongReceiveHandler(&done) };
}

fn listen(task: &NSURLSessionWebSocketTask, to: &Sender<Told>) {
    let to = to.clone();
    let done = RcBlock::new(
        move |message: *mut NSURLSessionWebSocketMessage, _: *mut NSError| {
            // SAFETY: it is null or a message, which has a text or data by its type.
            let news = unsafe {
                message.as_ref().map(|message| {
                    if message.r#type() == NSURLSessionWebSocketMessageType::String {
                        News::Text(message.string().map_or_else(String::new, |s| s.to_string()))
                    } else {
                        let data = message.data();
                        News::Bytes(data.map_or_else(Vec::new, |data| data.bytes().to_vec()))
                    }
                })
            };
            let _ = to.send(Told::Got(news));
        },
    );
    // SAFETY: the system keeps the handler.
    unsafe { task.receiveMessageWithCompletionHandler(&done) };
}

fn send(task: &NSURLSessionWebSocketTask, key: u64, data: &Data, to: &Sender<Told>) {
    let to = to.clone();
    let done = RcBlock::new(move |error: *mut NSError| {
        if error.is_null() {
            let _ = to.send(Told::Sent(key));
        }
    });
    let new = NSURLSessionWebSocketMessage::alloc();
    // SAFETY: the system keeps the message and the handler.
    unsafe {
        let message = match data {
            Data::Text(text) => {
                NSURLSessionWebSocketMessage::initWithString(new, &NSString::from_str(text))
            }
            Data::Bytes(bytes) => {
                NSURLSessionWebSocketMessage::initWithData(new, &NSData::with_bytes(bytes))
            }
        };
        task.sendMessage_completionHandler(&message, &done);
    }
}

/// Why there was no connection.
fn refused(task: &NSURLSessionWebSocketTask) -> News {
    // SAFETY: the answer to such an address is one of HTTP.
    let status = unsafe {
        let response = task.response();
        response
            .map(|response| (*Retained::as_ptr(&response).cast::<NSHTTPURLResponse>()).statusCode())
    };
    if let Some(status) = status.filter(|status| *status != 101) {
        return News::Refused(status as u16);
    }
    // SAFETY: always possible.
    match unsafe { task.error() } {
        // The numbers of `NSURLError`: too late, no such server, nobody there, the connection broke, no network.
        Some(error) if !matches!(error.code(), -1009 | -1006..=-1003 | -1001) => {
            News::Failed(error.localizedDescription().to_string())
        }
        _ => News::Offline,
    }
}

/// What the server has said at the end.
fn end(task: &NSURLSessionWebSocketTask) -> News {
    // SAFETY: always possible.
    let (code, why) = unsafe { (task.closeCode().0, task.closeReason()) };
    let why = why.map_or_else(String::new, |why| {
        String::from_utf8_lossy(why.bytes()).into_owned()
    });
    // The system closes the connection itself when the server breaks the rules, and only says so here: 100 is `EPROTO`.
    // SAFETY: always possible.
    let error = unsafe { task.error() };
    if code == 0
        && error.is_some_and(|e| e.code() == 100 && e.domain().to_string() == "NSPOSIXErrorDomain")
    {
        return News::Failed(WRONG.to_owned());
    }
    // 0 is none.
    News::Closed(if code == 0 { BROKEN } else { code as u16 }, why)
}

fn run(call: &Call, key: u64, shared: &Shared, to: &Sender<Told>, from: &Receiver<Told>) {
    autoreleasepool(|_| {
        let task = match task(call) {
            Ok(task) => task,
            Err(news) => return shared.answer(key, news),
        };
        // The first answer to this says that there is a connection.
        ping(&task, to);
        let start = Instant::now();
        loop {
            match from.recv_timeout(Duration::from_millis(500)) {
                Ok(Told::Pong(true)) => break,
                Ok(Told::Pong(false)) => return shared.answer(key, refused(&task)),
                _ if shared.state().is_closing || start.elapsed() > SILENCE => {
                    // SAFETY: always possible.
                    unsafe { task.cancel() };
                    return shared.answer(key, News::Offline);
                }
                _ => {}
            }
        }
        // Before the program knows of it, so that it can't close it and end meanwhile.
        let leaving = Leaving::new();
        shared.answer(key, News::Open);
        talk(&task, shared, to, from);
        // SAFETY: always possible. If the server has closed, it does nothing.
        unsafe {
            let code = NSURLSessionWebSocketCloseCode::NormalClosure;
            task.cancelWithCloseCode_reason(code, None);
        }
        // The system doesn't say when that has left.
        std::thread::sleep(Duration::from_millis(100));
        drop(leaving);
    });
}

/// Sends and receives until one side closes.
fn talk(
    task: &NSURLSessionWebSocketTask,
    shared: &Shared,
    to: &Sender<Told>,
    from: &Receiver<Told>,
) {
    let mut heard = Instant::now();
    let (mut is_asked, mut is_listening) = (false, false);
    loop {
        let (out, has_room) = {
            let mut state = shared.state();
            if state.is_closing {
                return;
            }
            (std::mem::take(&mut state.out), state.has_room())
        };
        for (key, data) in &out {
            send(task, *key, data, to);
        }
        if has_room && !is_listening {
            is_listening = true;
            listen(task, to);
        }
        let due = heard
            + if is_asked {
                SILENCE + PATIENCE
            } else {
                SILENCE
            };
        match from.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Told::Look) => {}
            Ok(Told::Sent(key)) => shared.answer(key, News::Done),
            Ok(Told::Got(Some(news))) => {
                shared.arrived(news);
                is_listening = false;
                (heard, is_asked) = (Instant::now(), false);
            }
            Ok(Told::Got(None)) => return shared.arrived(end(task)),
            Ok(Told::Pong(true)) => (heard, is_asked) = (Instant::now(), false),
            // `Got` says why.
            Ok(Told::Pong(false)) if is_listening => (heard, is_asked) = (Instant::now(), false),
            Ok(Told::Pong(false)) => return shared.arrived(end(task)),
            Err(RecvTimeoutError::Timeout) if !is_asked => {
                is_asked = true;
                ping(task, to);
            }
            Err(_) => return shared.arrived(News::Closed(BROKEN, String::new())),
        }
    }
}
