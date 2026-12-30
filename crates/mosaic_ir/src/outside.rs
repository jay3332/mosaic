//! Functions of services that nobody in the program has to call: whoever runs the program calls them, in the same way on every target.
//!
//! Each call is a turn of its own. It goes to the implementation that the whole program has, or the test. A program that doesn't use the
//! service hears nothing.

use crate::intrinsics::normalized;
use crate::visit::{Visitor, read as walk};
use crate::{Const, Expr, ExprKind, FuncBody, Program, ServiceId};

/// A function that is called from outside.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FromOutside {
    /// `router.push(path)`: a person follows a link to a place in the program ([`mosaic_abi::Address::Inside`]), or opens the program with one.
    Push,
    /// `router.visit(places)`: a person goes back or forward with the buttons of a browser.
    Visit,
    /// `router.step_back(only_asks)`: a person goes back with the button or the gesture of a phone.
    StepBack,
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
            Self::StepBack => ("router", "router.step_back"),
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

/// The place in the program that a click on a message of the system opens, if this call shows one: `to` of `notifications.show`, `ask` and `schedule`.
/// None if it is known that it leads nowhere.
pub fn place_of_message<'e>(program: &Program, call: &'e Expr) -> Option<&'e Expr> {
    let (name, args) = match &call.kind {
        ExprKind::CallService(service, method, args) => {
            let method = program.services[*service].methods.get(*method as usize)?;
            (program.funcs[*method].name, args)
        }
        ExprKind::Call(func, _, args) => (program.funcs[*func].name, args),
        _ => return None,
    };
    let to = args.get(match name.as_str() {
        "notifications.show" => 2,
        "notifications.ask" => 3,
        "notifications.schedule" => 4,
        _ => return None,
    })?;
    let is_nowhere = matches!(&to.kind, ExprKind::Const(Const::Str(to)) if to.as_str().is_empty());
    (!is_nowhere).then_some(to)
}

/// Whether the program shows messages that lead to a place in it. Then the system may start it with one.
pub fn has_messages_with_places(program: &Program) -> bool {
    struct Search<'p>(&'p Program, bool);
    impl Visitor for Search<'_> {
        fn expr(&mut self, e: &Expr) {
            self.1 |= place_of_message(self.0, e).is_some();
            if !self.1 {
                walk::walk_expr(self, e);
            }
        }
    }
    let mut search = Search(program, false);
    walk::walk_program(&mut search, program);
    search.1
}

/// Whether the program shows what players play, and not only what is heard of it.
pub fn shows_films(program: &Program) -> bool {
    struct Search<'p>(&'p Program, bool);
    impl Visitor for Search<'_> {
        fn expr(&mut self, e: &Expr) {
            let func = match &e.kind {
                ExprKind::CallService(service, method, _) => {
                    let methods = &self.0.services[*service].methods;
                    methods.get(*method as usize).copied()
                }
                ExprKind::Call(func, ..) => Some(*func),
                _ => None,
            };
            if let Some(func) = func.map(|func| &self.0.funcs[func]) {
                let name = match &func.body {
                    FuncBody::Intrinsic(name) => name.as_str(),
                    _ => func.name.as_str(),
                };
                self.1 |= normalized(name) == "tape.picture";
            }
            if !self.1 {
                walk::walk_expr(self, e);
            }
        }
    }
    let mut search = Search(program, false);
    walk::walk_program(&mut search, program);
    search.1
}
