//! HTTP with what the system has for it: libcurl, WinHTTP, NSURLSession, HttpURLConnection, or `fetch` in a browser. They know the proxies,
//! certificates and protocols of the machine, and cost a program a few kB.

#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
#[path = "curl.rs"]
mod system;
#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(target_vendor = "apple")]
#[path = "apple.rs"]
mod system;
#[cfg(target_os = "android")]
#[path = "android.rs"]
mod system;

use crate::abi::{List, Op, Request, c_text};
use crate::core::{borrow, entries};
use crate::ops::{Answer, Answered, HttpProblem};
#[cfg(not(target_family = "wasm"))]
use crate::ops::{Dropped, start};
use crate::runtime::with;

/// What is sent.
#[derive(Debug)]
pub(crate) struct Call {
    pub url: String,
    /// In capital letters.
    pub method: &'static str,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// ms until the last byte.
    pub timeout: f64,
    /// Whether an answer that leads elsewhere is followed.
    pub redirects: bool,
    /// How many bytes of the answer are wanted, after it was unpacked. The rest isn't loaded.
    pub most: usize,
}

/// What comes back, as it comes.
#[derive(Debug, Default)]
pub(crate) struct Reply {
    pub status: i32,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address that answered, after all redirects.
    pub url: String,
}

/// By the number of the case of `Method`.
const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// Whether a text can be a part of the head of a request. Otherwise it could add others.
fn is_one_line(text: &str) -> bool {
    !text.contains(['\r', '\n', '\0'])
}

impl Call {
    fn has(&self, name: &str) -> bool {
        self.headers.iter().any(|h| h.0.eq_ignore_ascii_case(name))
    }

    /// What is wrong with it, if something is.
    fn problem(&self) -> Option<&'static str> {
        let scheme = self.url.split_once("://").map_or("", |(scheme, _)| scheme);
        let is_web = ["http", "https"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web));
        if !is_web || !is_one_line(&self.url) {
            return Some("The address must begin with http:// or https://");
        }
        let is_good = |(name, value): &(String, String)| {
            let is_token = |c: char| c.is_ascii_graphic() && !"()<>@,;:\\\"/[]?={}".contains(c);
            !name.is_empty() && name.chars().all(is_token) && is_one_line(value)
        };
        if !self.headers.iter().all(is_good) {
            return Some("A header has a character that isn't possible there");
        }
        None
    }
}

impl From<Reply> for Answered {
    fn from(reply: Reply) -> Self {
        let mut headers: Vec<(String, String)> = Vec::with_capacity(reply.headers.len());
        for (name, value) in reply.headers {
            // Names mean the same in any case, and programs look them up.
            let name = name.to_ascii_lowercase();
            match headers.iter_mut().find(|(other, _)| *other == name) {
                Some((_, before)) => {
                    before.push_str(", ");
                    before.push_str(&value);
                }
                None => headers.push((name, value)),
            }
        }
        // What stands behind the `#` was never sent. Only some systems leave it there.
        let url = reply.url.split('#').next().unwrap_or_default().to_owned();
        Self {
            status: reply.status,
            headers,
            body: reply.body,
            url,
            took: std::time::Duration::ZERO,
        }
    }
}

/// `http.exchange`
///
/// # Safety
/// `request` is one of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_http_send(op: *mut Op, request: *const Request) {
    // SAFETY: the caller promises it.
    let (mut call, agent) = unsafe {
        let request = &*request;
        let app = with(|rt| rt.app);
        let call = Call {
            url: borrow(request.url).to_owned(),
            method: METHODS[usize::from(request.method).min(METHODS.len() - 1)],
            headers: entries(request.headers),
            body: List::items(request.body).to_vec(),
            timeout: request.timeout,
            redirects: request.redirects,
            most: request.most.max(0) as usize,
        };
        (
            call,
            format!("{}/{}", c_text(app.name), c_text(app.version)),
        )
    };
    #[cfg(feature = "test")]
    if crate::testing::is_running() {
        crate::testing::outside(format!(
            "{} {} needs the network, which isn't there. Give `http` a service that answers itself, for example with \
             `with {{ http: FakeHttp() }}`",
            call.method, call.url
        ));
    }
    if !call.has("user-agent") && agent.bytes().all(|c| c.is_ascii_graphic()) {
        call.headers.push(("User-Agent".to_owned(), agent));
    }
    if let Some(problem) = call.problem() {
        let answer = Answer::Http(Err(HttpProblem::Failed(problem.to_owned())));
        return crate::ops::answer_later(op, answer);
    }
    #[cfg(not(target_family = "wasm"))]
    start(op, "http", move |dropped| {
        let start = std::time::Instant::now();
        Answer::Http(system::send(&call, dropped).map(|reply| Answered {
            took: start.elapsed(),
            ..reply.into()
        }))
    });
    #[cfg(target_family = "wasm")]
    crate::front::web::http_send(op, &call);
}

/// What is at an address, for pictures.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn fetch(address: &str) -> Result<Vec<u8>, String> {
    let call = Call {
        url: address.to_owned(),
        method: "GET",
        headers: Vec::new(),
        body: Vec::new(),
        timeout: 60_000.0,
        redirects: true,
        // As for a request of a program that says nothing else.
        most: 100_000_000,
    };
    if let Some(problem) = call.problem() {
        return Err(problem.to_owned());
    }
    match system::send(&call, &Dropped::default()) {
        Ok(reply) if (200..300).contains(&reply.status) => Ok(reply.body),
        Ok(reply) => Err(format!("the server answered with {}", reply.status)),
        Err(HttpProblem::Offline) => Err("no connection".to_owned()),
        Err(HttpProblem::Timeout) => Err("the server took too long to answer".to_owned()),
        Err(HttpProblem::Failed(why)) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(url: &str, header: (&str, &str)) -> Call {
        Call {
            url: url.into(),
            method: "GET",
            headers: vec![(header.0.into(), header.1.into())],
            body: Vec::new(),
            timeout: 1000.0,
            redirects: true,
            most: 1000,
        }
    }

    #[test]
    fn nothing_can_be_smuggled_into_a_request() {
        let good = ("X-A", "b c");
        assert_eq!(call("https://example.org/ä", good).problem(), None);
        assert_eq!(call("HTTP://example.org", good).problem(), None);
        for url in ["file:///etc/passwd", "example.org", "http://a/\r\nX: y", ""] {
            assert!(call(url, good).problem().is_some(), "{url:?}");
        }
        for header in [("", "x"), ("A: b", "x"), ("A", "x\r\nB: c"), ("A\n", "x")] {
            assert!(call("http://a", header).problem().is_some(), "{header:?}");
        }
    }

    #[test]
    fn answers_for_programs() {
        let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let reply = Reply {
            status: 200,
            headers: vec![
                header("Content-Type", "text/plain"),
                header("X-A", "1"),
                header("x-a", "2"),
            ],
            body: b"a\xffb".to_vec(),
            url: "http://a/b?c#d".into(),
        };
        let answered = Answered::from(reply);
        let headers = [header("content-type", "text/plain"), header("x-a", "1, 2")];
        assert_eq!(answered.headers, headers);
        assert_eq!(answered.body, b"a\xffb");
        assert_eq!(answered.url, "http://a/b?c");
    }
}
