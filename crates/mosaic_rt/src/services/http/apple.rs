//! HTTP on Apple systems, with `NSURLSession`.
//!
//! If an answer has no `Content-Type`, the system keeps its first bytes back until it can tell what they are. Nothing is known of the answer until then.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::time::Duration;

use block2::Block;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
    NSURLSessionDataDelegate, NSURLSessionDataTask, NSURLSessionDelegate,
    NSURLSessionResponseDisposition, NSURLSessionTask, NSURLSessionTaskDelegate,
};

use super::{Call, Reply, Taker};
use crate::ops::HttpProblem;

/// What the system tells, in this order.
enum News {
    Head(Reply),
    Part(Vec<u8>),
    End(Option<HttpProblem>),
}

/// What a [`Teller`] knows.
struct Told {
    redirects: bool,
    /// Only one thing waits there, so that the system waits, too, when nobody takes it. A part can be as large as the system likes.
    news: SyncSender<News>,
    /// How many bytes of the body have left.
    sent: Arc<AtomicU64>,
}

declare_class!(
    /// Tells what comes of an answer.
    struct Teller;

    // SAFETY: all threads can use what it has, and nothing is done when it is freed.
    unsafe impl ClassType for Teller {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicTeller";
    }

    impl DeclaredClass for Teller {
        type Ivars = Told;
    }

    unsafe impl NSObjectProtocol for Teller {}

    unsafe impl NSURLSessionDelegate for Teller {}

    // SAFETY: the types are those of the methods.
    unsafe impl NSURLSessionTaskDelegate for Teller {
        #[method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:)]
        fn redirect(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            go_on: &Block<dyn Fn(*mut NSURLRequest)>,
        ) {
            // Without another request, the answer itself is what the task gets.
            go_on.call((if self.ivars().redirects {
                std::ptr::from_ref(request).cast_mut()
            } else {
                std::ptr::null_mut()
            },));
        }

        #[method(URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:)]
        fn sent(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            _count: i64,
            all: i64,
            _expected: i64,
        ) {
            self.ivars()
                .sent
                .store(all.max(0) as u64, Ordering::Relaxed);
        }

        #[method(URLSession:task:didCompleteWithError:)]
        fn complete(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            let _ = self.ivars().news.send(News::End(error.map(problem)));
        }
    }

    // SAFETY: as above.
    unsafe impl NSURLSessionDataDelegate for Teller {
        #[method(URLSession:dataTask:didReceiveResponse:completionHandler:)]
        fn respond(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            go_on: &Block<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            // For an answer without a type, or with `text/plain`, this comes only with its first 512 bytes, because the system guesses the type from
            // them. No public setting changes that.
            let _ = self.ivars().news.send(News::Head(read(response)));
            go_on.call((NSURLSessionResponseDisposition::NSURLSessionResponseAllow,));
        }

        #[method(URLSession:dataTask:didReceiveData:)]
        fn receive(&self, _session: &NSURLSession, _task: &NSURLSessionDataTask, data: &NSData) {
            let part = data.bytes().to_vec();
            let _ = self.ivars().news.send(News::Part(part));
        }
    }
);

impl Teller {
    fn new(told: Told) -> Retained<Self> {
        let this = Self::alloc().set_ivars(told);
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send_id![super(this), init] }
    }
}

/// Systems before 2023 only take addresses in ASCII.
fn in_ascii(url: &str) -> String {
    let after_host = url.find("://").map_or(0, |at| at + 3);
    let path = url[after_host..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |at| after_host + at);
    let mut out = url[..path].to_owned();
    for byte in url[path..].bytes() {
        if byte.is_ascii_graphic() {
            out.push(byte.into());
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The system sends each character of a header as one byte, as it was a long time ago. With one for each byte of UTF-8 it sends UTF-8, as others do.
fn as_bytes(text: &str) -> String {
    text.bytes().map(char::from).collect()
}

/// The other way: what the system made of the bytes of a header, which are UTF-8 nearly always.
fn from_bytes(text: String) -> String {
    let bytes: Result<Vec<u8>, _> = text.chars().map(u8::try_from).collect();
    bytes
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or(text)
}

fn problem(error: &NSError) -> HttpProblem {
    // The numbers of `NSURLError`.
    match error.code() {
        -1001 => HttpProblem::Timeout,
        // No server with this name, nobody there, the connection broke, no network.
        -1009 | -1006..=-1003 => HttpProblem::Offline,
        // No right to read a file. Only an answer leads to one, and the system doesn't ask us before it refuses. In the words of `led_on`.
        -1102 => HttpProblem::Failed(
            "the server leads to an address that isn't one of the web".to_owned(),
        ),
        _ => HttpProblem::Failed(error.localizedDescription().to_string()),
    }
}

fn read(response: &NSURLResponse) -> Reply {
    // SAFETY: an address with http or https always has a response of this class.
    unsafe {
        let response = &*std::ptr::from_ref(response).cast::<NSHTTPURLResponse>();
        let all = response.allHeaderFields();
        let (names, values) = all.to_vecs();
        let text = |object: &objc2::runtime::AnyObject| {
            // Both are strings here.
            (*std::ptr::from_ref(object).cast::<NSString>()).to_string()
        };
        let headers = names.into_iter().zip(values);
        Reply {
            status: response.statusCode() as i32,
            headers: headers
                .map(|(name, value)| (text(name), from_bytes(text(value))))
                .collect(),
            body: Vec::new(),
            url: response
                .URL()
                .and_then(|url| url.absoluteString())
                .map_or_else(String::new, |url| url.to_string()),
        }
    }
}

pub(super) fn send(call: &Call, taker: &mut dyn Taker) -> Result<(), HttpProblem> {
    autoreleasepool(|_| {
        let url = NSString::from_str(&in_ascii(&call.url));
        // SAFETY: all of these get what their documentation wants.
        unsafe {
            let url = NSURL::URLWithString(&url)
                .ok_or_else(|| HttpProblem::Failed("The address isn't valid".to_owned()))?;
            let mut request = NSMutableURLRequest::requestWithURL(&url);
            request.setHTTPMethod(&NSString::from_str(call.method));
            for (name, value) in &call.headers {
                let (name, value) = (
                    NSString::from_str(name),
                    NSString::from_str(&as_bytes(value)),
                );
                request.addValue_forHTTPHeaderField(&value, &name);
            }
            if !call.body.is_empty() {
                request.setHTTPBody(Some(&NSData::with_bytes(&call.body)));
            }
            // Without cookies and files of others.
            let how = NSURLSessionConfiguration::ephemeralSessionConfiguration();
            how.setHTTPShouldSetCookies(false);
            how.setURLCache(None);
            if call.in_parts {
                // The taker counts the time, and the system would end a silence of one minute.
                const LONG: f64 = 7.0 * 24.0 * 3600.0;
                how.setTimeoutIntervalForRequest(LONG);
            } else if call.timeout.is_finite() {
                let seconds = (call.timeout / 1000.0).max(0.001);
                how.setTimeoutIntervalForRequest(seconds);
                how.setTimeoutIntervalForResource(seconds);
            }
            let (news, told) = mpsc::sync_channel(1);
            let sent = Arc::new(AtomicU64::new(0));
            let teller = Teller::new(Told {
                redirects: call.redirects,
                news,
                sent: sent.clone(),
            });
            // The session keeps it as long as it needs it, and calls it on one thread at a time.
            let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &how,
                Some(ProtocolObject::from_ref(&*teller)),
                None,
            );
            let task = session.dataTaskWithRequest(&request);
            task.resume();
            session.finishTasksAndInvalidate();
            let nothing = || HttpProblem::Failed("There was no answer".to_owned());
            let mut has_head = false;
            loop {
                let news = told.recv_timeout(Duration::from_millis(100));
                taker.sent(sent.load(Ordering::Relaxed));
                let goes_on = match news {
                    Ok(News::Head(reply)) => {
                        has_head = true;
                        taker.head(reply);
                        true
                    }
                    Ok(News::Part(bytes)) => taker.part(&bytes),
                    Ok(News::End(Some(problem))) => return Err(problem),
                    Ok(News::End(None)) if has_head => return Ok(()),
                    Ok(News::End(None)) | Err(RecvTimeoutError::Disconnected) => {
                        return Err(nothing());
                    }
                    Err(RecvTimeoutError::Timeout) => !taker.is_over(),
                };
                if !goes_on {
                    task.cancel();
                    return Ok(());
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{as_bytes, from_bytes, in_ascii};

    #[test]
    fn addresses_are_ascii() {
        assert_eq!(
            in_ascii("https://a.org/bär?q=ä"),
            "https://a.org/b%C3%A4r?q=%C3%A4"
        );
        assert_eq!(in_ascii("https://a.org?q=ä"), "https://a.org?q=%C3%A4");
    }

    #[test]
    fn headers_are_utf_8() {
        assert_eq!(as_bytes("bär"), "bÃ¤r");
        for text in ["", "plain", "bär ß 日 🌱"] {
            assert_eq!(from_bytes(as_bytes(text)), text);
        }
        // An old server sent this as one byte.
        assert_eq!(from_bytes("bär".into()), "bär");
        assert_eq!(from_bytes("日".into()), "日");
    }
}
