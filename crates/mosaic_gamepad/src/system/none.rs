//! Where there are no gamepads yet.

use std::sync::Arc;

use crate::News;
use crate::shared::Desk;

#[derive(Default)]
pub(crate) struct Bell;

impl Bell {
    #[allow(clippy::unused_self, reason = "as on other systems")]
    pub fn ring(&self) {}
}

pub(crate) fn begin(desk: &Arc<Desk>) {
    desk.failed(News::Unsupported);
}
