//! HTTP on Apple systems, with `NSURLSession`.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use block2::Block;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLRequest, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate,
    NSURLSessionDataTask, NSURLSessionDelegate, NSURLSessionTask, NSURLSessionTaskDelegate,
};

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};

/// What a [`Taker`] knows.
struct Taken {
    redirects: bool,
    /// How many bytes are wanted.
    most: usize,
    body: Mutex<Vec<u8>>,
    answer: Sender<Result<Reply, HttpProblem>>,
}

impl Taken {
    fn body(&self) -> MutexGuard<'_, Vec<u8>> {
        self.body.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

declare_class!(
    /// Takes an answer as it comes.
    struct Taker;

    // SAFETY: all threads can use what it has, and nothing is done when it is freed.
    unsafe impl ClassType for Taker {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicTaker";
    }

    impl DeclaredClass for Taker {
        type Ivars = Taken;
    }

    unsafe impl NSObjectProtocol for Taker {}

    unsafe impl NSURLSessionDelegate for Taker {}

    // SAFETY: the types are those of the methods.
    unsafe impl NSURLSessionTaskDelegate for Taker {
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

        #[method(URLSession:task:didCompleteWithError:)]
        fn complete(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            let taken = self.ivars();
            let body = std::mem::take(&mut *taken.body());
            // With enough bytes, the error is that it was cancelled.
            let error = error.filter(|_| body.len() < taken.most);
            let _ = taken.answer.send(match error {
                Some(error) => Err(problem(error)),
                None => read(task, body),
            });
        }
    }

    // SAFETY: as above.
    unsafe impl NSURLSessionDataDelegate for Taker {
        #[method(URLSession:dataTask:didReceiveData:)]
        fn receive(&self, _session: &NSURLSession, task: &NSURLSessionDataTask, data: &NSData) {
            let taken = self.ivars();
            let mut body = taken.body();
            let bytes = data.bytes();
            let count = bytes.len().min(taken.most - body.len());
            body.extend_from_slice(&bytes[..count]);
            if body.len() == taken.most {
                // SAFETY: always possible.
                unsafe { task.cancel() };
            }
        }
    }
);

impl Taker {
    fn new(taken: Taken) -> Retained<Self> {
        let this = Self::alloc().set_ivars(taken);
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
        _ => HttpProblem::Failed(error.localizedDescription().to_string()),
    }
}

/// What a task has got.
fn read(task: &NSURLSessionTask, body: Vec<u8>) -> Result<Reply, HttpProblem> {
    let nothing = || HttpProblem::Failed("There was no answer".to_owned());
    // SAFETY: an address with http or https always has a response of this class.
    unsafe {
        let response = task.response().ok_or_else(nothing)?;
        let response = &*Retained::as_ptr(&response).cast::<NSHTTPURLResponse>();
        let all = response.allHeaderFields();
        let (names, values) = all.to_vecs();
        let text = |object: &objc2::runtime::AnyObject| {
            // Both are strings here.
            (*std::ptr::from_ref(object).cast::<NSString>()).to_string()
        };
        let headers = names.into_iter().zip(values);
        Ok(Reply {
            status: response.statusCode() as i32,
            headers: headers
                .map(|(name, value)| (text(name), from_bytes(text(value))))
                .collect(),
            body,
            url: response
                .URL()
                .and_then(|url| url.absoluteString())
                .map_or_else(String::new, |url| url.to_string()),
        })
    }
}

pub(super) fn send(call: &Call, dropped: &Dropped) -> Result<Reply, HttpProblem> {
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
            if call.timeout.is_finite() {
                let seconds = (call.timeout / 1000.0).max(0.001);
                how.setTimeoutIntervalForRequest(seconds);
                how.setTimeoutIntervalForResource(seconds);
            }
            let (answer, answers) = mpsc::channel();
            let taker = Taker::new(Taken {
                redirects: call.redirects,
                most: call.most,
                body: Mutex::default(),
                answer,
            });
            // The session keeps it as long as it needs it, and calls it on one thread at a time.
            let session = NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &how,
                Some(ProtocolObject::from_ref(&*taker)),
                None,
            );
            let task = session.dataTaskWithRequest(&request);
            task.resume();
            session.finishTasksAndInvalidate();
            loop {
                match answers.recv_timeout(Duration::from_millis(100)) {
                    Ok(answer) => return answer,
                    // It is told afterwards, with an error.
                    Err(RecvTimeoutError::Timeout) if dropped.is() => task.cancel(),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => {
                        return Err(HttpProblem::Failed("There was no answer".to_owned()));
                    }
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
