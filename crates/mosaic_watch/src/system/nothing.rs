//! A system that tells nothing, or of which nobody has written down how it does.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::{Place, Told};

#[derive(Debug, Default)]
pub(crate) struct System(Bell);

/// Whether somebody has rung.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bell(Arc<(Mutex<bool>, Condvar)>);

impl Bell {
    pub fn ring(&self) {
        let (has_rung, waiting) = &*self.0;
        *has_rung.lock().unwrap_or_else(PoisonError::into_inner) = true;
        waiting.notify_one();
    }
}

impl System {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn follow(&mut self, _: Vec<Place>) {}

    pub fn hears_all(&self) -> bool {
        false
    }

    pub fn bell(&self) -> Bell {
        self.0.clone()
    }

    pub fn wait(&mut self, limit: Option<Duration>, told: &mut Told) {
        let (has_rung, waiting) = &*self.0.0;
        let mut has_rung = has_rung.lock().unwrap_or_else(PoisonError::into_inner);
        if !*has_rung {
            has_rung = match limit {
                None => waiting
                    .wait(has_rung)
                    .unwrap_or_else(PoisonError::into_inner),
                Some(limit) => {
                    let over = waiting.wait_timeout(has_rung, limit);
                    over.unwrap_or_else(PoisonError::into_inner).0
                }
            };
        }
        told.is_woken = std::mem::take(&mut has_rung);
    }
}
