//! Functions of services that nobody in the program has to call: whoever runs the program calls them, in the same way on every target.
//!
//! Each call is a turn of its own. It goes to the implementation that the whole program has, or the test. A program that doesn't use the
//! service hears nothing.

use crate::{Program, ServiceId};

/// A function that is called from outside.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FromOutside {
    /// `router.push(path)`: a person follows a link to a place in the program ([`mosaic_abi::Address::Inside`]), or opens the program with one.
    Push,
    /// `time_zone.travelled()`: this place has other clocks now, as in another time zone.
    Travelled,
}

impl FromOutside {
    /// The service, and the function as it is named in the program.
    pub const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Push => ("router", "router.push"),
            Self::Travelled => ("time_zone", "time_zone.travelled"),
        }
    }

    /// The service and the number of the function in it, if the program uses the service.
    pub fn find(self, program: &Program) -> Option<(ServiceId, u32)> {
        let (service, func) = self.names();
        let mut services = program.services.iter_enumerated();
        services.find_map(|(id, of)| {
            let mut methods = of.methods.iter();
            let is_it = |method: &crate::FuncId| program.funcs[*method].name == func;
            let at = (of.name == service).then(|| methods.position(is_it))??;
            Some((id, at as u32))
        })
    }
}
