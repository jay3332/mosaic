//! HTTP on Apple systems, with `NSURLSession`.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration,
};

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};

/// Systems before 2023 only take addresses in ASCII.
fn in_ascii(url: &str) -> String {
    let after_host = url.find("://").map_or(0, |at| at + 3);
    let path = url[after_host..]
        .find('/')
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
                .map(|(name, value)| (text(name), text(value)))
                .collect(),
            body: data
                .as_ref()
                .map_or_else(Vec::new, |data| data.bytes().to_vec()),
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
                let (name, value) = (NSString::from_str(name), NSString::from_str(value));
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
            let session = NSURLSession::sessionWithConfiguration(&how);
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
