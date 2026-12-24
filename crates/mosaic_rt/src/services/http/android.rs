//! HTTP on Android, with `HttpURLConnection`.

use super::{Call, Reply};
use crate::ops::{Dropped, HttpProblem};

/// It can't be interrupted, so what nobody waits for goes on until its time is over.
pub(super) fn send(call: &Call, _: &Dropped) -> Result<Reply, HttpProblem> {
    crate::services::android::send(call)
}
