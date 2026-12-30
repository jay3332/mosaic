//! Functions that are part of how programs run: the clock, routes, `claim`, `print`, `panic`, and reading by position and key.

use std::rc::Rc;

use super::Intrinsic::{Later, Now};
use super::{Table, Wait};
use crate::{Closure, Code, Cx, Trap, Value};

pub(super) const TABLE: &Table = &[
    ("advise", Now(advise)),
    ("claim", Now(claim)),
    ("clock.frame", Later(|_, _| Ok(Wait::Frame))),
    ("clock.now", Now(now)),
    ("clock.sleep", Later(sleep)),
    ("func.once", Now(once)),
    ("list.at", Now(list_at)),
    ("map.get", Now(map_get)),
    ("panic", Now(panic)),
    ("print", Now(print)),
    ("router.view", Now(route)),
    ("testclock.frame", Later(|_, _| Ok(Wait::Frame))),
    ("testclock.leap", Now(leap)),
    ("testclock.now", Now(now)),
    ("testclock.pass", Now(pass)),
    ("testclock.sleep", Later(sleep)),
    (
        "until_holds",
        Later(|_, args| Ok(Wait::Until(args[0].as_func().clone()))),
    ),
    ("zone_now", Now(zone_now)),
    ("zone_offset", Now(zone_offset)),
    ("zone_offset_in", Now(zone_offset_in)),
];

fn advise(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    // Where the program calls the component of the library that says it.
    let calls = cx.scope.map(|scope| scope.calls()).unwrap_or_default();
    let span = calls.first().copied().unwrap_or(cx.span());
    cx.runtime.advise(args[0].as_str(), span);
    Ok(Value::Void)
}

fn claim(cx: &mut Cx<'_>, _: &mut [Value]) -> Result<Value, Trap> {
    let gesture = cx.instance().clone();
    cx.runtime.claim(&gesture);
    Ok(Value::Void)
}

fn now(cx: &mut Cx<'_>, _: &mut [Value]) -> Result<Value, Trap> {
    Ok(Value::structure([Value::Float(time(cx))]))
}

/// The milliseconds of `clock.now()`.
pub(super) fn time(cx: &mut Cx<'_>) -> f64 {
    let clock = cx.runtime.test_clock(cx.scope);
    let time = cx.runtime.time_of(clock.as_ref());
    let epoch = if clock.is_some() {
        0.0
    } else {
        cx.platform().epoch()
    };
    epoch + time
}

fn sleep(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Wait, Trap> {
    Ok(Wait::Sleep(args[0].as_float()))
}

/// The time of the system in ms since 1970, also where a test has a clock of its own.
pub(super) fn system_time(cx: &mut Cx<'_>) -> f64 {
    cx.platform().epoch() + cx.runtime.time_of(None)
}

fn zone_now(cx: &mut Cx<'_>, _: &mut [Value]) -> Result<Value, Trap> {
    Ok(Value::structure([Value::Float(system_time(cx))]))
}

fn zone_offset(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let at = args[0].as_struct()[0].as_float();
    Ok(Value::Float(cx.platform().utc_offset(at)))
}

/// Every system has the same tables, so this asks no platform.
fn zone_offset_in(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let ahead = mosaic_locale::zones::offset(args[0].as_str(), args[1].as_float());
    Ok(Value::Float(ahead.unwrap_or(f64::NAN)))
}

fn pass(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let clock = cx.instance().clone();
    cx.runtime.advance(clock.instance(), args[0].as_float())?;
    Ok(Value::Void)
}

fn leap(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let clock = cx.instance().clone();
    cx.runtime.skip(clock.instance(), args[0].as_float())?;
    Ok(Value::Void)
}

/// What the app shows for a path.
fn route(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    Ok(cx.runtime.route_view(args[0].as_str()))
}

fn list_at(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let (list, index) = (args[0].as_list(), args[1].as_int());
    usize::try_from(index)
        .ok()
        .and_then(|i| list.get(i))
        .ok_or_else(|| Trap::index(index, list.len()))
}

fn map_get(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    Ok(Value::option(args[0].as_map().get(&args[1]).cloned()))
}

/// What a work in the background gets in place of a computed value.
fn once(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let func = Closure::once(args[0].take());
    Ok(Value::Func(Rc::new(func)))
}

fn panic(_: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    Err(Trap::new(Code::Panic, args[0].as_str().as_str()))
}

fn print(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    cx.runtime.print(args[0].as_str());
    Ok(Value::Void)
}
