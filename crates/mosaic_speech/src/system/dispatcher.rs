//! Linux and BSD: speech-dispatcher, which screen readers use too. It speaks lines of text over a socket, the protocol SSIP. If nobody listens there, it is
//! started as its own library does it.

use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::{PAUSE, Spoken, Stop, tags};

/// How long it may take to answer a line.
const PATIENCE: Duration = Duration::from_secs(10);

/// Why nothing was said.
enum Problem {
    /// It was, but nobody wants to hear more.
    Stopped,
    /// The connection is over, or the other side doesn't speak this protocol.
    Broken,
}

/// `230 OK RECEIVING DATA`, with the lines before it: `249-Anna\tde\tnone`.
struct Reply {
    code: u16,
    lines: Vec<String>,
}

impl Reply {
    fn is_good(&self) -> bool {
        (200..300).contains(&self.code)
    }

    /// Something that has happened, and no answer.
    fn is_news(&self) -> bool {
        (700..800).contains(&self.code)
    }
}

struct Line<'a> {
    socket: UnixStream,
    /// What has come, and belongs to a line that isn't complete.
    rest: Vec<u8>,
    stop: &'a Stop,
}

impl Line<'_> {
    /// One line without its end. `patience` is how long it may take, or none for as long as it takes.
    fn line(&mut self, patience: Option<Duration>) -> Result<String, Problem> {
        let mut waited = Duration::ZERO;
        loop {
            if let Some(end) = self.rest.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.rest.drain(..=end).collect();
                return Ok(String::from_utf8_lossy(&line).trim_end().to_owned());
            }
            if self.stop.is_set() {
                return Err(Problem::Stopped);
            }
            let mut some = [0; 4096];
            match self.socket.read(&mut some) {
                Ok(0) => return Err(Problem::Broken),
                Ok(count) => self.rest.extend_from_slice(&some[..count]),
                Err(why) if matches!(why.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    waited += PAUSE;
                    if patience.is_some_and(|patience| waited >= patience) {
                        return Err(Problem::Broken);
                    }
                }
                Err(why) if why.kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(Problem::Broken),
            }
        }
    }

    fn read(&mut self, patience: Option<Duration>) -> Result<Reply, Problem> {
        let mut lines = Vec::new();
        loop {
            let line = self.line(patience)?;
            let code = line.get(..3).and_then(|code| code.parse().ok());
            let code = code.ok_or(Problem::Broken)?;
            match line.as_bytes().get(3) {
                Some(b'-') => lines.push(line[4..].to_owned()),
                _ => return Ok(Reply { code, lines }),
            }
        }
    }

    /// Not with `write`: if the other side is gone, that ends a whole program that says nothing about `SIGPIPE`.
    fn write(&mut self, mut bytes: &[u8]) -> Result<(), Problem> {
        while !bytes.is_empty() {
            let to = self.socket.as_raw_fd();
            // SAFETY: the socket is open, and the bytes are there.
            let sent =
                unsafe { libc::send(to, bytes.as_ptr().cast(), bytes.len(), libc::MSG_NOSIGNAL) };
            match usize::try_from(sent) {
                Ok(sent) => bytes = &bytes[sent..],
                Err(_) if std::io::Error::last_os_error().kind() == ErrorKind::Interrupted => {}
                Err(_) => return Err(Problem::Broken),
            }
        }
        Ok(())
    }

    /// Says something, and gives the answer.
    fn ask(&mut self, what: &str) -> Result<Reply, Problem> {
        self.write(format!("{what}\r\n").as_bytes())?;
        loop {
            let reply = self.read(Some(PATIENCE))?;
            if !reply.is_news() {
                return Ok(reply);
            }
        }
    }

    fn speak(&mut self, text: &str, language: &str) -> Result<Spoken, Problem> {
        self.ask("SET SELF CLIENT_NAME user:mosaic:speech")?;
        let voices = self.ask("LIST SYNTHESIS_VOICES")?;
        // The name, the language and the kind of each. Some synthesizers can't list them, and get the language as it is.
        let languages = voices.lines.iter();
        let known: Vec<&str> = languages
            .filter_map(|line| line.split('\t').nth(1))
            .collect();
        let main = tags::main_part(language);
        let language = match tags::best(language, known.iter().copied()) {
            Some(at) => known[at],
            None if known.is_empty() => &main,
            None => return Ok(Spoken::NoVoice),
        };
        if !self
            .ask(&format!("SET SELF LANGUAGE {language}"))?
            .is_good()
        {
            return Ok(Spoken::NoVoice);
        }
        // Texts of this kind wait for each other, and for what a screen reader says.
        self.ask("SET SELF PRIORITY TEXT")?;
        let hears_end = self.ask("SET SELF NOTIFICATION END ON")?.is_good();
        let hears_cancel = self.ask("SET SELF NOTIFICATION CANCEL ON")?.is_good();
        if !(hears_end && hears_cancel) || !self.ask("SPEAK")?.is_good() {
            return Ok(Spoken::Failed);
        }
        if !self.ask(&as_data(text))?.is_good() {
            return Ok(Spoken::Failed);
        }
        loop {
            // The end, or somebody has made all voices silent.
            if let 702 | 703 = self.read(None)?.code {
                return Ok(Spoken::Done);
            }
        }
    }
}

/// A text as the protocol wants it. A line with only a dot is its end, so other dots at the beginning of a line are doubled.
fn as_data(text: &str) -> String {
    let mut data = String::with_capacity(text.len() + 8);
    for line in text.lines() {
        if line.starts_with('.') {
            data.push('.');
        }
        data.push_str(line);
        data.push_str("\r\n");
    }
    data.push('.');
    data
}

/// Where it listens. None if it is on the network, which nobody does for a program.
fn place() -> Option<PathBuf> {
    if let Ok(address) = std::env::var("SPEECHD_ADDRESS") {
        let (kind, path) = address.split_once(':').unwrap_or((address.as_str(), ""));
        if kind != "unix_socket" {
            return None;
        }
        if !path.is_empty() {
            return Some(path.into());
        }
    }
    let folder = |name| std::env::var_os(name).filter(|path| !path.is_empty());
    let own = folder("XDG_RUNTIME_DIR").map(PathBuf::from);
    let own = own.or_else(|| Some(PathBuf::from(folder("HOME")?).join(".cache")))?;
    Some(own.join("speech-dispatcher/speechd.sock"))
}

/// Starts it. It goes on by itself, and ends some time after its last connection.
fn start(path: &Path) -> bool {
    let command = std::env::var_os("SPEECHD_CMD").unwrap_or_else(|| "speech-dispatcher".into());
    Command::new(command)
        .args(["--spawn", "--communication-method", "unix_socket"])
        .arg("--socket-path")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn connect(path: &Path) -> Option<UnixStream> {
    if let Ok(socket) = UnixStream::connect(path) {
        return Some(socket);
    }
    if !start(path) {
        return None;
    }
    // It says that it runs before it listens.
    (0..20).find_map(|_| {
        let socket = UnixStream::connect(path).ok();
        if socket.is_none() {
            std::thread::sleep(PAUSE);
        }
        socket
    })
}

fn speak_over(socket: UnixStream, text: &str, language: &str, stop: &Stop) -> Spoken {
    if socket.set_read_timeout(Some(PAUSE)).is_err() {
        return Spoken::Failed;
    }
    let mut line = Line {
        socket,
        rest: Vec::new(),
        stop,
    };
    let spoken = line.speak(text, language);
    let last: &[u8] = match spoken {
        // Otherwise it would speak on: it is another program.
        Err(Problem::Stopped) => b"CANCEL SELF\r\nQUIT\r\n",
        _ => b"QUIT\r\n",
    };
    let _ = line.write(last);
    spoken.unwrap_or(Spoken::Failed)
}

pub(crate) fn speak(text: &str, language: &str, stop: &Stop) -> Spoken {
    match place().and_then(|path| connect(&path)) {
        Some(socket) => speak_over(socket, text, language, stop),
        None => Spoken::Unsupported,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::thread::JoinHandle;

    use super::*;

    /// Another side that answers as speech-dispatcher does. It gives every line that it got. `says` is what comes after the text.
    fn other_side(
        voices: &'static str,
        says: &'static str,
    ) -> (UnixStream, JoinHandle<Vec<String>>) {
        let (ours, theirs) = UnixStream::pair().expect("two ends");
        let thread = std::thread::spawn(move || {
            let mut to = theirs.try_clone().expect("another one");
            let mut heard = Vec::new();
            let mut is_text = false;
            for line in BufReader::new(theirs).lines() {
                let Ok(line) = line else { break };
                let answer = match line.as_str() {
                    "." if is_text => {
                        is_text = false;
                        format!("225-7\r\n225 OK MESSAGE QUEUED\r\n{says}")
                    }
                    _ if is_text => String::new(),
                    "SPEAK" => {
                        is_text = true;
                        "230 OK RECEIVING DATA\r\n".to_owned()
                    }
                    "LIST SYNTHESIS_VOICES" => voices.to_owned(),
                    "CANCEL SELF" => "213 OK CANCELED\r\n".to_owned(),
                    "QUIT" => "231 HAPPY HACKING\r\n".to_owned(),
                    _ => "208 OK\r\n".to_owned(),
                };
                heard.push(line);
                if to.write_all(answer.as_bytes()).is_err() {
                    break;
                }
            }
            heard
        });
        (ours, thread)
    }

    const VOICES: &str = "249-Anna\tde\tnone\r\n249-Joe\ten-US\tnone\r\n249 OK VOICE LIST SENT\r\n";
    const END: &str = "701-7\r\n701-1\r\n701 BEGIN\r\n702-7\r\n702-1\r\n702 END\r\n";

    #[test]
    fn a_text_is_read_until_its_end() {
        let (socket, other) = other_side(VOICES, END);
        let spoken = speak_over(socket, "Hello\n.\n.net", "en-GB", &Stop::default());
        assert_eq!(spoken, Spoken::Done);
        let heard = other.join().expect("it has listened");
        assert!(
            heard.contains(&"SET SELF LANGUAGE en-US".to_owned()),
            "{heard:?}"
        );
        let from = heard
            .iter()
            .position(|line| line == "SPEAK")
            .expect("it spoke");
        assert_eq!(heard[from + 1..], ["Hello", "..", "..net", ".", "QUIT"]);
    }

    #[test]
    fn a_language_without_a_voice_is_not_read() {
        let (socket, other) = other_side(VOICES, END);
        let spoken = speak_over(socket, "Bonjour", "fr", &Stop::default());
        assert_eq!(spoken, Spoken::NoVoice);
        let heard = other.join().expect("it has listened");
        assert!(!heard.contains(&"SPEAK".to_owned()), "{heard:?}");
        // This one can't say which voices it has.
        let (socket, _other) = other_side("321 ERR MODULE CANT REPORT VOICES\r\n", END);
        let spoken = speak_over(socket, "Bonjour", "fr-CA", &Stop::default());
        assert_eq!(spoken, Spoken::Done);
    }

    #[test]
    fn a_text_that_nobody_wants_is_cancelled() {
        let (socket, other) = other_side(VOICES, "701-7\r\n701-1\r\n701 BEGIN\r\n");
        let stop = Stop::default();
        std::thread::scope(|scope| {
            let reads = scope.spawn(|| speak_over(socket, "A long story", "en", &stop));
            std::thread::sleep(Duration::from_millis(200));
            stop.set();
            reads.join().expect("it ends");
        });
        let heard = other.join().expect("it has listened");
        assert!(
            heard.ends_with(&["CANCEL SELF".to_owned(), "QUIT".to_owned()]),
            "{heard:?}"
        );
    }

    #[test]
    fn an_end_in_the_middle_is_a_failure() {
        let (ours, theirs) = UnixStream::pair().expect("two ends");
        drop(theirs);
        let spoken = speak_over(ours, "Hello", "en", &Stop::default());
        assert_eq!(spoken, Spoken::Failed);
    }
}
