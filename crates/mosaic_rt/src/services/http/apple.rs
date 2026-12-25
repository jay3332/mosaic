//! HTTP on Apple systems, with `NSURLSession`.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use block2::{Block, RcBlock};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, DeclaredClass, declare_class, msg_send_id, mutability};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSObject, NSObjectProtocol, NSString,
    NSURL, NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
    NSURLSessionDelegate, NSURLSessionTask, NSURLSessionTaskDelegate,
};

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};

declare_class!(
    /// Stays where it is when an answer leads elsewhere.
    struct Stay;

    // SAFETY: it has nothing, so that all threads can use it, and nothing is done when it is freed.
    unsafe impl ClassType for Stay {
        type Super = NSObject;
        type Mutability = mutability::Immutable;
        const NAME: &'static str = "MosaicStay";
    }

    impl DeclaredClass for Stay {}

    unsafe impl NSObjectProtocol for Stay {}

    unsafe impl NSURLSessionDelegate for Stay {}

    // SAFETY: the types are those of the method.
    unsafe impl NSURLSessionTaskDelegate for Stay {
        #[method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:)]
        fn redirect(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            _response: &NSHTTPURLResponse,
            _request: &NSURLRequest,
            go_on: &Block<dyn Fn(*mut NSURLRequest)>,
        ) {
            // Without another request, the answer itself is what the task gets.
            go_on.call((std::ptr::null_mut(),));
        }
    }
);

impl Stay {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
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

/// Copies what arrived.
///
/// # Safety
/// The pointers are those that a data task gives to its handler.
unsafe fn read(
    data: *mut NSData,
    response: *mut NSURLResponse,
    error: *mut NSError,
) -> Result<Reply, HttpProblem> {
    // SAFETY: they are null or objects, and an address with http or https always has a response of this class.
    unsafe {
        if let Some(error) = error.as_ref() {
            return Err(problem(error));
        }
        let nothing = || HttpProblem::Failed("There was no answer".to_owned());
        let response = response
            .cast::<NSHTTPURLResponse>()
            .as_ref()
            .ok_or_else(nothing)?;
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
            body: data
                .as_ref()
                .map_or_else(Vec::new, |data| data.bytes().to_vec()),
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
            let session = if call.redirects {
                NSURLSession::sessionWithConfiguration(&how)
            } else {
                // The session keeps it as long as it needs it.
                let stay = Stay::new();
                NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                    &how,
                    Some(ProtocolObject::from_ref(&*stay)),
                    None,
                )
            };
            let (answer, answers) = mpsc::channel();
            let done = RcBlock::new(move |data, response, error| {
                // These are the arguments of the handler.
                let _ = answer.send(read(data, response, error));
            });
            let task = session.dataTaskWithRequest_completionHandler(&request, &done);
            task.resume();
            session.finishTasksAndInvalidate();
            loop {
                match answers.recv_timeout(Duration::from_millis(100)) {
                    Ok(answer) => return answer,
                    // The handler comes afterwards, with an error.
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
