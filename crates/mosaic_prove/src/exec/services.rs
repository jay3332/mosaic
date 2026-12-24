//! Services: what their cells say now, and calls of an implementation that code has a value of.

use std::collections::HashMap;

use mosaic_ir::{Func, ServiceId, TyId};

use super::Machine;
use crate::value::Value;

/// What cells of services were found to be.
#[derive(Debug, Default)]
pub(super) struct Services {
    /// By time: 0 is before any code ran that may change services.
    known: HashMap<(u32, ServiceId, u32), Value>,
    now: u32,
    /// The latest time there was.
    last: u32,
}

impl Services {
    /// Code runs from the start again.
    pub(super) fn start_again(&mut self) {
        self.now = 0;
    }
}

impl Machine<'_> {
    /// A cell of a service. It keeps its value until code runs that may change it.
    pub(super) fn service_cell(&mut self, id: ServiceId, index: u32) -> Value {
        let key = (self.services.now, id, index);
        if let Some(value) = self.services.known.get(&key) {
            return value.clone();
        }
        let service = &self.program.services[id];
        let (name, ty) = service.cells[index as usize];
        let value = self.outside_value(&format!("{}.{name}", service.name), ty);
        self.services.known.insert(key, value.clone());
        value
    }

    /// Cells of services may have other values from here on. Whoever adds [`super::Effects`] doesn't need this for calls and `await`.
    pub fn services_change(&mut self) {
        self.services.last += 1;
        self.services.now = self.services.last;
    }

    /// The cells of services that were looked at, with what they were at any time.
    pub(crate) fn service_values(&self) -> Vec<(ServiceId, u32, Value)> {
        let mut all: Vec<_> = self.services.known.iter().collect();
        all.sort_by_key(|((time, service, cell), _)| (*service, *cell, *time));
        all.into_iter()
            .map(|((_, service, cell), value)| (*service, *cell, value.clone()))
            .collect()
    }

    /// Which of the times services were looked at it is now.
    pub(super) fn time_of_services(&self) -> u32 {
        self.services.now
    }

    pub(super) fn set_time_of_services(&mut self, time: u32) {
        self.services.now = time;
    }

    /// How often services may have changed.
    pub(super) fn times_of_services(&self) -> u32 {
        self.services.last
    }

    /// Whether services may say something else than before the code ran.
    pub(super) fn have_services_changed(&self) -> bool {
        self.services.now != 0
    }

    /// Does something with the services as they were before the code ran.
    pub(super) fn with_first_services<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let now = std::mem::take(&mut self.services.now);
        let result = f(self);
        self.services.now = now;
        result
    }

    /// `clock.advance(1s)` on a value of an implementation. It has cells of its own, which aren't followed.
    pub(super) fn call_on_service(&mut self, func: &Func, args: &[Value], ret: TyId) -> Value {
        let what = format!("what `{}` gives", func.name);
        self.unfollowed(func, &what, None, args);
        self.services_change();
        self.any(&what, ret)
    }
}
