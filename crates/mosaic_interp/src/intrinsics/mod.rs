//! The functions of the standard library that aren't written in Mosaic.
//!
//! [`find`] gives the one with a name like `list.push`. Each module here has a table of its functions.
//!
//! # How to write one
//!
//! ```text
//! fn slice(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
//!     let [list, start, end] = args else { unreachable!() };
//!     …
//! }
//! ```
//!
//! - `args` has every parameter, in the order of the declaration and with defaults filled in. The first one is `self`, except for
//!   `static` functions, functions outside of a type, and functions of a service: those run in an instance, [`Cx::instance`].
//! - A function may take values out of `args` ([`Value::take`]) and leave anything there, so that a list that nobody else has
//!   can be changed without copying it.
//! - A `mutating` function changes `args[0]`. What it leaves there is written back.
//! - Types are erased. Where they matter (`List.filled` of `uint8`, `int64.from`, `encode`), the declaration of what is called
//!   is [`Cx::func`], with the types of parameters and result after `mono`.
//! - An `async` function doesn't wait itself but says for what: see [`Wait`].
//! - Errors get the place in the source from the caller: `Err(Trap::new(Code::…, "…"))` is enough.
//! - Nothing may depend on addresses, on the order of a hash table, or on the time of the machine.

mod collections;
mod core;
mod drawing;
mod lanes;
mod locale;
mod location;
mod look;
mod numbers;
mod pads;
pub(crate) use numbers::quick_math;
mod services;
pub(crate) use services::file_value;
mod secrets;
mod sockets;
pub(crate) mod sorting;
mod test;
mod text;

pub(crate) use test::KEYS;
pub(crate) use text::clusters;

use std::rc::Rc;

use mosaic_ir::intrinsics::normalized;
use mosaic_scene::NamedKey;

use crate::platform::{Answer, Request};
use crate::{Closure, Cx, Trap, Value};

/// A library function that gives its result at once.
pub type Now = fn(&mut Cx<'_>, &mut [Value]) -> Result<Value, Trap>;

/// An `async` library function.
pub type Later = fn(&mut Cx<'_>, &mut [Value]) -> Result<Wait, Trap>;

/// Makes the result of an operation out of what the platform says. The function it is for is [`Cx::func`].
pub type Finish = fn(&mut Cx<'_>, Answer) -> Result<Value, Trap>;

/// A library function.
#[derive(Clone, Copy, Debug)]
pub enum Intrinsic {
    /// Gives its result at once.
    Now(Now),
    /// Is `async`.
    Later(Later),
}

/// What an `async` library function waits for.
#[derive(Debug)]
pub enum Wait {
    /// Nothing: this is the result.
    Done(Value),
    /// Until this many milliseconds have passed on the clock that the function belongs to: [`Cx::instance`]. The result is `void`.
    /// Waits at least until the next turn.
    Sleep(f64),
    /// Until the next frame of that clock. The result is the time since the last one.
    Frame,
    /// Until this function gives `true`.
    Until(Rc<Closure>),
    /// Until somebody wants to close the window of the component that calls: [`Runtime::may_close`](crate::Runtime::may_close). The result is
    /// `void`.
    Closing,
    /// Until the window with the keyboard has got this key, in a turn of its own. The second value says that it repeats. The result is whether
    /// something has used it.
    Key(NamedKey, bool),
    /// An operation of the platform. When it has finished, [`Finish`] makes the result.
    Operation(Request, Finish),
}

/// Functions with their names in lower case.
pub type Table = [(&'static str, Intrinsic)];

/// Every table.
const TABLES: &[&Table] = &[
    collections::TABLE,
    core::TABLE,
    drawing::TABLE,
    crate::json::TABLE,
    crate::kernel::TABLE,
    lanes::TABLE,
    locale::TABLE,
    location::TABLE,
    look::TABLE,
    numbers::TABLE,
    pads::TABLE,
    secrets::TABLE,
    services::TABLE,
    sockets::TABLE,
    test::TABLE,
    text::TABLE,
];

/// The library function called `name`: `type.function` or `function`, in any case.
pub fn find(name: &str) -> Option<Intrinsic> {
    let name = normalized(name);
    let entry = TABLES.iter().copied().flatten().find(|(n, _)| *n == name)?;
    Some(entry.1)
}

#[cfg(test)]
mod tests;
