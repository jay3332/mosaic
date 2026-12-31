//! An address of this computer for one answer of a browser, as `arrivals.listen` in `std/core/services.mos` asks for it: the way back to a
//! program from a page on which somebody signs in (RFC 8252, 7.3).
//!
//! It is as little of a server as can be: it takes `GET` with one path, says so with a page that never changes, and everything else isn't found.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a connection may take to say what it wants. Browsers open some that never say anything.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a request can be, with all headers. Browsers send the cookies of all other programs on this computer along.
const MOST: usize = 64 << 10;
/// How many connections there can be at once.
const CONNECTIONS: usize = 16;
/// How many answers wait for the program.
const WAITING: usize = 16;

/// The port in a test, where nothing is open.
pub const MADE_UP_PORT: u16 = 51004;

/// Open as long as it lives.
#[derive(Debug)]
pub struct Door {
    port: u16,
    room: Arc<Room>,
}

#[derive(Debug)]
struct Room {
    path: String,
    page: String,
    patience: Duration,
    connections: AtomicUsize,
    is_closed: AtomicBool,
    came: Mutex<VecDeque<String>>,
    news: Condvar,
}

/// Hears what comes to a [`Door`], on another thread.
#[derive(Clone, Debug)]
pub struct Ear(Arc<Room>);

impl Door {
    /// Opens a port that the system chooses, only for this computer. `path` is `/signed-in`, `language` is `de`, and `text` is what the browser
    /// shows then. Nothing on phones, which stop a program while the browser is in front.
    pub fn open(path: &str, language: &str, text: &str) -> Option<Self> {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return None;
        }
        Self::with(path, language, text, PATIENCE).ok()
    }

    fn with(path: &str, language: &str, text: &str, patience: Duration) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let room = Arc::new(Room {
            path: path.to_owned(),
            page: page(language, text),
            patience,
            connections: AtomicUsize::new(0),
            is_closed: AtomicBool::new(false),
            came: Mutex::default(),
            news: Condvar::new(),
        });
        let inside = room.clone();
        thread::Builder::new()
            .name("door".into())
            .spawn(move || inside.take_all(&listener))?;
        Ok(Self { port, room })
    }

    /// The port that the system has chosen.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Hears what comes, also on another thread. The door stays open only as long as `self` is there.
    pub fn ear(&self) -> Ear {
        Ear(self.room.clone())
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.room.is_closed.store(true, Ordering::SeqCst);
        // Under the lock, so that nobody looks just before and waits just after.
        drop(self.room.came.lock());
        self.room.news.notify_all();
        // The listener waits for a connection, so it gets one.
        let _ = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, self.port).into(),
            Duration::from_secs(1),
        );
    }
}

impl Ear {
    /// Waits for the next place, such as `/signed-in?code=1`. Nothing once the door is closed.
    pub fn next(&self) -> Option<String> {
        let mut came = self.0.came.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if self.0.is_closed.load(Ordering::SeqCst) {
                return None;
            }
            if let Some(place) = came.pop_front() {
                return Some(place);
            }
            came = (self.0.news.wait(came)).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Room {
    fn take_all(self: Arc<Self>, listener: &TcpListener) {
        loop {
            let taken = listener.accept();
            if self.is_closed.load(Ordering::SeqCst) {
                return;
            }
            let Ok((stream, _)) = taken else {
                // Such as too many open files. It gets better, or the door is closed.
                thread::sleep(Duration::from_millis(100));
                continue;
            };
            if self.connections.fetch_add(1, Ordering::SeqCst) >= CONNECTIONS {
                self.connections.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let room = self.clone();
            let guest = thread::Builder::new()
                .name("guest".into())
                .stack_size(256 << 10)
                .spawn(move || {
                    let _ = room.answer(stream);
                    room.connections.fetch_sub(1, Ordering::SeqCst);
                });
            if guest.is_err() {
                self.connections.fetch_sub(1, Ordering::SeqCst);
            }
        }
    }

    fn answer(&self, mut stream: TcpStream) -> io::Result<()> {
        stream.set_write_timeout(Some(self.patience))?;
        let Some(head) = self.head(&mut stream)? else {
            return Ok(());
        };
        let place = self.place(&head);
        let told = match &place {
            Some(_) => self.tell(&mut stream, "200 OK", &self.page),
            None => self.tell(&mut stream, "404 Not Found", ""),
        };
        // Only now, so that the program doesn't end while the page is on its way. It counts also if the browser didn't wait for the page.
        if let Some(place) = place {
            let mut came = self.came.lock().unwrap_or_else(PoisonError::into_inner);
            if came.len() < WAITING {
                came.push_back(place);
                self.news.notify_all();
            }
        }
        told
    }

    fn tell(&self, stream: &mut TcpStream, status: &str, page: &str) -> io::Result<()> {
        write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
             Content-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
            page.len()
        )?;
        stream.flush()?;
        stream.shutdown(Shutdown::Write)
    }

    /// The first line and the headers. Nothing if the connection is over, too slow, or says too much.
    fn head(&self, stream: &mut TcpStream) -> io::Result<Option<Vec<u8>>> {
        let end = Instant::now() + self.patience;
        let mut head = Vec::new();
        let mut part = [0; 4096];
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() || self.is_closed.load(Ordering::SeqCst) {
                return Ok(None);
            }
            stream.set_read_timeout(Some(left))?;
            let count = stream.read(&mut part)?;
            if count == 0 {
                return Ok(None);
            }
            // The end can be split over two parts.
            let from = head.len().saturating_sub(3);
            head.extend_from_slice(&part[..count]);
            if head[from..].windows(4).any(|four| four == b"\r\n\r\n") {
                return Ok(Some(head));
            }
            if head.len() > MOST {
                return Ok(None);
            }
        }
    }

    /// The place in `GET /signed-in?code=1 HTTP/1.1`, if it is ours.
    fn place(&self, head: &[u8]) -> Option<String> {
        let line = head.split(|byte| *byte == b'\r').next()?;
        let mut words = std::str::from_utf8(line).ok()?.split(' ');
        let (method, place, version) = (words.next()?, words.next()?, words.next()?);
        let is_ours = method == "GET"
            && version.starts_with("HTTP/1.")
            && words.next().is_none()
            && place.split('?').next() == Some(&self.path)
            && place.bytes().all(|byte| byte.is_ascii_graphic());
        is_ours.then(|| place.to_owned())
    }
}

/// Nothing of the address gets into it, no script, and nothing that the browser would load.
fn page(language: &str, text: &str) -> String {
    let safe = |text: &str| {
        let text = text.replace('&', "&amp;").replace('<', "&lt;");
        text.replace('"', "&quot;")
    };
    let (language, text) = (safe(language), safe(text));
    format!(
        "<!DOCTYPE html><html lang=\"{language}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"color-scheme\" content=\"light dark\"><title>{text}</title><main><p>{text}</p></main></html>\n"
    )
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv6Addr, SocketAddr};

    use super::*;

    fn door(patience: Duration) -> Door {
        Door::with("/signed-in", "de", "Zurück & \"weiter\" <hier>", patience).unwrap()
    }

    fn connect(door: &Door) -> TcpStream {
        TcpStream::connect((Ipv4Addr::LOCALHOST, door.port())).unwrap()
    }

    fn all_of(mut stream: TcpStream) -> String {
        let mut text = Vec::new();
        // A connection may also be cut off.
        let _ = stream.read_to_end(&mut text);
        String::from_utf8(text).unwrap()
    }

    fn ask(door: &Door, request: &str) -> String {
        let mut stream = connect(door);
        let _ = stream.write_all(request.as_bytes());
        all_of(stream)
    }

    #[test]
    fn only_the_right_path_is_an_answer() {
        let door = door(PATIENCE);
        for other in [
            "GET /favicon.ico HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\n\r\n",
            "GET /signed-in/more?code=1 HTTP/1.1\r\n\r\n",
            "GET /signed-in2 HTTP/1.1\r\n\r\n",
            "GET http://127.0.0.1/signed-in HTTP/1.1\r\n\r\n",
            "POST /signed-in?code=1 HTTP/1.1\r\n\r\n",
            "HEAD /signed-in?code=1 HTTP/1.1\r\n\r\n",
            "GET /signed-in?code=\u{1} HTTP/1.1\r\n\r\n",
            "GET /signed-in?code=1 2 HTTP/1.1\r\n\r\n",
            "GET /signed-in\r\n\r\n",
            "\r\n\r\n",
        ] {
            assert!(ask(&door, other).starts_with("HTTP/1.1 404 "), "{other}");
        }
        let page = ask(
            &door,
            "GET /signed-in?code=geheim&state=s HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
        assert!(page.contains("\r\nCache-Control: no-store\r\n"));
        assert!(page.contains("<html lang=\"de\">"));
        assert!(page.contains("<p>Zurück &amp; &quot;weiter&quot; &lt;hier></p>"));
        assert!(!page.contains("geheim") && !page.contains("<script"));
        let (head, body) = page.split_once("\r\n\r\n").unwrap();
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert_eq!(door.ear().next().unwrap(), "/signed-in?code=geheim&state=s");
    }

    #[test]
    fn nobody_else_is_there() {
        let door = door(PATIENCE);
        // No other program gets the port as well, and no other address of this computer has it.
        let port = door.port();
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_err());
        let second = Ipv4Addr::new(127, 0, 0, 2);
        for other in [IpAddr::from(second), Ipv6Addr::LOCALHOST.into()] {
            let at = SocketAddr::from((other, port));
            assert!(TcpStream::connect_timeout(&at, Duration::from_secs(1)).is_err());
        }
        assert!(ask(&door, "GET /signed-in HTTP/1.1\r\n\r\n").contains(" 200 "));
    }

    #[test]
    fn who_says_nothing_holds_nobody_up() {
        let door = door(Duration::from_millis(300));
        let silent = connect(&door);
        let mut slow = connect(&door);
        slow.write_all(b"GET /signed-in?code=0 HTTP/1.1\r\n")
            .unwrap();
        // In parts, of which the last one splits the end.
        let mut other = connect(&door);
        for part in ["GET /signed", "-in?code=1 HTTP/1.1\r\n\r", "\n"] {
            other.write_all(part.as_bytes()).unwrap();
            thread::sleep(Duration::from_millis(20));
        }
        assert!(all_of(other).starts_with("HTTP/1.1 200 "));
        assert_eq!(door.ear().next().unwrap(), "/signed-in?code=1");
        assert_eq!(
            (all_of(silent), all_of(slow)),
            (String::new(), String::new())
        );
    }

    #[test]
    fn a_line_that_is_too_long_is_cut_off() {
        let door = door(PATIENCE);
        let long = format!(
            "GET /signed-in?code={} HTTP/1.1\r\n\r\n",
            "1".repeat(MOST * 2)
        );
        assert_eq!(ask(&door, &long), "");
        assert!(ask(&door, "GET /signed-in?code=2 HTTP/1.1\r\n\r\n").contains(" 200 "));
        assert_eq!(door.ear().next().unwrap(), "/signed-in?code=2");
    }

    #[test]
    fn more_than_there_is_room_for() {
        let door = door(PATIENCE);
        let many: Vec<_> = (0..CONNECTIONS).map(|_| connect(&door)).collect();
        // They are taken in their order, so this one is turned away.
        assert_eq!(ask(&door, "GET /signed-in HTTP/1.1\r\n\r\n"), "");
        drop(many);
        let end = Instant::now() + PATIENCE;
        while !ask(&door, "GET /signed-in HTTP/1.1\r\n\r\n").contains(" 200 ") {
            assert!(Instant::now() < end);
        }
    }

    #[test]
    fn nobody_waits_any_more() {
        let door = door(PATIENCE);
        let (port, ear) = (door.port(), door.ear());
        let waits = thread::spawn(move || ear.next());
        thread::sleep(Duration::from_millis(50));
        drop(door);
        assert_eq!(waits.join().unwrap(), None);
        // The thread needs a moment to let the port go.
        let end = Instant::now() + PATIENCE;
        while TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
            assert!(Instant::now() < end);
            thread::sleep(Duration::from_millis(10));
        }
    }
}
