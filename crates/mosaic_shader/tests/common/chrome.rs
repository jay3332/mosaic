//! Chrome for tests in browsers. It gets an empty profile of its own, shows no window, and loads nothing but the pages of a test.
//! `MOSAIC_CHROME` is the program if it isn't where it usually is, and `MOSAIC_CHROME_ARGS` has more arguments for it, such as those that choose a driver.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

struct Browser {
    child: Child,
    profile: PathBuf,
}

impl Drop for Browser {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

fn browser(address: &str) -> Browser {
    let usual = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
    ];
    let program = std::env::var("MOSAIC_CHROME").ok().or_else(|| {
        let mut usual = usual
            .iter()
            .filter(|path| std::path::Path::new(path).exists());
        usual.next().map(|path| (*path).to_owned())
    });
    let program = program.expect("there is no Chrome; MOSAIC_CHROME can say where it is");
    let profile = std::env::temp_dir().join(format!("mosaic-browser-{}", std::process::id()));
    std::fs::create_dir_all(&profile).expect("a folder for the profile");
    let more = std::env::var("MOSAIC_CHROME_ARGS").unwrap_or_default();
    let child = Command::new(program)
        .arg("--headless=new")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-extensions",
            "--disable-sync",
            "--use-mock-keychain",
            "--enable-unsafe-webgpu",
        ])
        .args(more.split_whitespace())
        .arg(address)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the browser starts");
    Browser { child, profile }
}

struct Request {
    path: String,
    body: Vec<u8>,
}

fn receive(stream: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    stream.read_line(&mut line).ok()?;
    let path = line.split(' ').nth(1)?.to_owned();
    let mut length = 0;
    loop {
        line.clear();
        stream.read_line(&mut line).ok()?;
        if line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).ok()?;
    Some(Request { path, body })
}

fn answer(stream: &mut TcpStream, kind: &str, body: &[u8]) {
    // If the browser is gone, waiting for the next request says so.
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .and_then(|()| stream.write_all(body));
}

/// What a page is told.
pub enum Reply {
    /// A type and the content.
    Page(&'static str, Vec<u8>),
    /// The test is over.
    End,
}

/// One browser at a time.
static BROWSER: Mutex<()> = Mutex::new(());

/// Shows a page of this server in a browser, and answers its requests, which have a path without the first `/`, and a body.
pub fn serve(page: &str, mut reply: impl FnMut(&str, Vec<u8>) -> Reply) {
    let _alone = BROWSER.lock().unwrap_or_else(PoisonError::into_inner);
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    listener.set_nonblocking(true).expect("it can");
    let address = listener.local_addr().expect("it has one");
    let _browser = browser(&format!("http://{address}/{page}"));
    let mut last = Instant::now();
    loop {
        let Ok((stream, _)) = listener.accept() else {
            assert!(
                last.elapsed() < Duration::from_secs(90),
                "the browser says nothing any more"
            );
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        stream.set_nonblocking(false).expect("it can");
        // Browsers open connections that they don't use yet.
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .expect("it can");
        let mut stream = BufReader::new(stream);
        let Some(request) = receive(&mut stream) else {
            continue;
        };
        last = Instant::now();
        let path = request.path.trim_start_matches('/');
        match reply(path, request.body) {
            Reply::Page(kind, body) => answer(stream.get_mut(), kind, &body),
            Reply::End => return answer(stream.get_mut(), "text/plain", b""),
        }
    }
}
