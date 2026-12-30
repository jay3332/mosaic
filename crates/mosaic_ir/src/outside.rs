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
    /// `router.visit(places)`: a person goes back or forward with the buttons of a browser.
    Visit,
    /// `arrivals.arrive(path)`: the system has opened an address of the program. Without the service it is [`Self::Push`].
    Arrive,
    /// `arrivals.arrive_files(paths)`: the system has opened files with the program.
    ArriveFiles,
    /// `time_zone.travelled()`: this place has other clocks now, as in another time zone.
    Travelled,
}

impl FromOutside {
    /// The service, and the function as it is named in the program.
    pub const fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Push => ("router", "router.push"),
            Self::Visit => ("router", "router.visit"),
            Self::Arrive => ("arrivals", "arrivals.arrive"),
            Self::ArriveFiles => ("arrivals", "arrivals.arrive_files"),
            Self::Travelled => ("time_zone", "time_zone.travelled"),
        }
    }

    /// The service and the number of the function in it, if the program uses the service.
    pub fn find(self, program: &Program) -> Option<(ServiceId, u32)> {
        let (service, func) = self.names();
        let (id, of) = program.library_service(service)?;
        let mut methods = of.methods.iter();
        let at = methods.position(|method| program.funcs[*method].name == func)?;
        Some((id, at as u32))
    }
}
