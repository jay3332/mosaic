//! HTTP on Android, with `HttpURLConnection`.

use super::{Call, Taker};
use crate::ops::HttpProblem;
use crate::services::android::{begin, close, next, send as ask, sent};

/// Closed at the end.
struct Open(i32);

impl Drop for Open {
    fn drop(&mut self) {
        close(self.0);
    }
}

pub(super) fn send(call: &Call, taker: &mut dyn Taker) -> Result<(), HttpProblem> {
    // It can't be interrupted, so what nobody waits for goes on until its time is over.
    if !call.in_parts {
        let mut reply = ask(call, 0)?;
        let body = std::mem::take(&mut reply.body);
        taker.head(reply);
        taker.part(&body);
        return Ok(());
    }
    let open = Open(begin()?);
    let number = open.0;
    taker.on_close(Box::new(move || close(number)));
    if taker.is_over() {
        return Ok(());
    }
    taker.on_count(std::sync::Arc::new(move || sent(number)));
    let reply = ask(call, number)?;
    // Afterwards, the number means nothing.
    taker.sent(sent(number));
    taker.head(reply);
    loop {
        let part = next(number)?;
        if part.is_empty() || !taker.part(&part) {
            return Ok(());
        }
    }
}
