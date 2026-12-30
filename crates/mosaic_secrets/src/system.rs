//! The place of each system.

use crate::{Ask, Owner, Told};

/// A system without a place for secrets.
pub struct Place;

impl Place {
    pub fn new(_: Owner) -> Self {
        Self
    }

    pub fn ask(&mut self, _: &str, _: Ask) -> Told {
        Told::Unsupported
    }
}
