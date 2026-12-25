//! Sorting by a key.
//!
//! `list.sorted(by: n => (n.tick, n.id))` asks for the keys of two items each time it compares them. Where nobody can tell the difference, the
//! keys are worked out once, and tuples among them are taken apart.

use std::cmp::Ordering;

use mosaic_ir::{Program, Ty, TyId};

use super::Intrinsic::{self, Now};
use crate::code::{Chunk, Op};
use crate::value::{Callee, compare};
use crate::{Cx, Trap, Value};

/// Gives the sorted list of `List.sorted_with`, whose order is that of the first thing it took along, a function that gives keys. Gives nothing if
/// the library has to sort, because the function does more than looking at the item, or because something stops it: then the library stops at the
/// same place.
pub(crate) const BY_KEY: Intrinsic = Now(by_key);

/// How many calls are inside each other when the library asks for a key.
const DEPTH: usize = 4;

/// Whether keys of a type have the order of [`order`]. Types with an order of their own don't.
pub(crate) fn has_order(program: &Program, key: TyId) -> bool {
    match program.types.get(key) {
        Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Str | Ty::Char | Ty::Bool => true,
        Ty::Tuple(parts) => parts.iter().all(|part| has_order(program, *part)),
        _ => false,
    }
}

fn by_key(cx: &mut Cx<'_>, args: &mut [Value]) -> Result<Value, Trap> {
    let [Value::List(list), Value::Func(order)] = args else {
        unreachable!("the compiler has looked at the types")
    };
    let Some(Value::Func(by)) = order.captures.first() else {
        unreachable!("the function that gives keys is what it took along")
    };
    let Callee::Func(func) = by.callee else {
        return Ok(Value::None);
    };
    let runtime = &mut *cx.runtime;
    let is_possible = list.len() > 1
        && runtime.stack.frames.len() + DEPTH < runtime.most_calls
        && match runtime.compiled(func) {
            Ok(chunk) => only_looks(runtime.program(), &chunk),
            Err(_) => false,
        };
    if !is_possible {
        return Ok(Value::None);
    }
    // The parts of all keys, one key after the other.
    let mut parts = Vec::with_capacity(list.len());
    for item in list.iter() {
        match cx.call(by, &mut [item]) {
            Ok(key) => take_apart(key, &mut parts),
            Err(_) => return Ok(Value::None),
        }
    }
    let width = parts.len() / list.len();
    let key = |at: u32| &parts[at as usize * width..][..width];
    let mut places: Vec<u32> = (0..list.len() as u32).collect();
    // Equal items keep their order here too.
    places.sort_by(|a, b| {
        let both = key(*a).iter().zip(key(*b));
        both.map(|(a, b)| order_of(a, b))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    });
    let sorted = places.into_iter().filter_map(|at| list.get(at as usize));
    Ok(Value::List(sorted.collect()))
}

fn take_apart(key: Value, parts: &mut Vec<Value>) {
    match key {
        Value::Struct(fields) => fields
            .iter()
            .for_each(|field| take_apart(field.clone(), parts)),
        part => parts.push(part),
    }
}

/// The `compare` of the standard library: NaN comes after everything else.
fn order_of(a: &Value, b: &Value) -> Ordering {
    compare(a, b).unwrap_or_else(|| {
        let is_nan = |value: &Value| matches!(value, Value::Float(x) if x.is_nan());
        is_nan(a).cmp(&is_nan(b))
    })
}

/// Whether code does nothing but look at what it gets and calculate, without a loop. It can still be stopped, for example by a sum that is too large.
fn only_looks(program: &Program, chunk: &Chunk) -> bool {
    !chunk.is_async
        && chunk.ops.iter().all(|op| match op {
            Op::Library { k, .. } => {
                let library = &chunk.library[*k as usize];
                let func = &program.funcs[library.func];
                let calls = |ty: TyId| matches!(program.types.get(ty), Ty::Func { .. });
                func.is_pure
                    && !library.mutating
                    && func.owner.is_none()
                    && func.needs.is_empty()
                    && !func.locals.iter().any(|local| calls(local.ty))
            }
            Op::Int { .. }
            | Op::Num { .. }
            | Op::Nums { .. }
            | Op::Val { .. }
            | Op::CopyN { .. }
            | Op::Copy { .. }
            | Op::Move { .. }
            | Op::Drop { .. }
            | Op::Box { .. }
            | Op::Unbox { .. }
            | Op::Add { .. }
            | Op::Sub { .. }
            | Op::Mul { .. }
            | Op::AddK { .. }
            | Op::MulK { .. }
            | Op::Div { .. }
            | Op::Rem { .. }
            | Op::Integer { .. }
            | Op::Neg { .. }
            | Op::AddF { .. }
            | Op::SubF { .. }
            | Op::MulF { .. }
            | Op::DivF { .. }
            | Op::RemF { .. }
            | Op::AddMulF { .. }
            | Op::SubMulF { .. }
            | Op::MulSubF { .. }
            | Op::NegF { .. }
            | Op::Narrow { .. }
            | Op::FromInt { .. }
            | Op::FromUInt64 { .. }
            | Op::Not { .. }
            | Op::Lt { .. }
            | Op::Le { .. }
            | Op::LtF { .. }
            | Op::LeF { .. }
            | Op::Eq { .. }
            | Op::Ne { .. }
            | Op::EqF { .. }
            | Op::NeF { .. }
            | Op::EqV { .. }
            | Op::Compare { .. }
            | Op::Jump { .. }
            | Op::If { .. }
            | Op::IfNot { .. }
            | Op::IfLt { .. }
            | Op::IfLe { .. }
            | Op::IfEq { .. }
            | Op::IfNe { .. }
            | Op::IfLtK { .. }
            | Op::IfGeK { .. }
            | Op::IfEqK { .. }
            | Op::IfNeK { .. }
            | Op::IfLtF { .. }
            | Op::IfLeF { .. }
            | Op::IfNotLtF { .. }
            | Op::IfNotLeF { .. }
            | Op::IfNone { .. }
            | Op::IfSome { .. }
            | Op::IfCase { .. }
            | Op::IfNotCase { .. }
            | Op::Struct { .. }
            | Op::Field { .. }
            | Op::FieldN { .. }
            | Op::Payload { .. }
            | Op::PayloadN { .. }
            | Op::Unwrap { .. }
            | Op::Count { .. }
            | Op::TextCount { .. }
            | Op::Item { .. }
            | Op::ItemN { .. }
            | Op::ItemField { .. }
            | Op::ItemFieldN { .. }
            | Op::MapGet { .. }
            | Op::Cell { .. }
            | Op::CellN { .. }
            | Op::Ret
            | Op::RetN { .. }
            | Op::RetV { .. } => true,
            _ => false,
        })
}
