//! Where there are no sockets yet.

use crate::{Call, Data, News, Tell};

pub(crate) struct Line;

impl Line {
    #[allow(clippy::needless_pass_by_value, reason = "as on other systems")]
    pub fn open(_: Call, key: u64, tell: Tell) -> Self {
        let why = "Sockets don't work on this system yet";
        tell(key, News::Impossible(why.to_owned()));
        Self
    }

    pub fn receive(&self, _: u64) {}

    pub fn send(&self, _: u64, _: Data) {}
}
