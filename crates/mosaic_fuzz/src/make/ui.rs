//! Programs with an interface.

use super::{Case, Gen};

impl Gen {
    pub(crate) fn interface_program(&mut self) -> Case {
        self.pure_program()
    }
}
