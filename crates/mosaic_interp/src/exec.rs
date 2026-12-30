//! Runs compiled code.
//!
//! The loop does what takes few steps itself. Everything else is in functions that aren't inlined, so that the loop keeps its registers.

mod arithmetic;
mod first;
mod map;
mod parts;
mod slow;
#[cfg(test)]
mod tests;

use std::rc::Rc;

use mosaic_ir::{BinaryOp, FuncId};

use self::arithmetic::{bytes_op, int_op, overflow};
pub(crate) use self::parts::to_text;
use crate::code::{Chunk, Op, Pc, Register, Repr, bits};
use crate::context::Outside;
use crate::instance::Scope;
use crate::runtime::Runtime;
use crate::stack::{Frame, window};
use crate::task::Body;
use crate::value::{equal, equal_or_shared, identical, identical_at_a_look};
use crate::{Code, Fields, List, Trap, Value};

/// How often the loop looks whether it should go on.
pub(crate) const TICKS: u32 = 1 << 14;

/// What a slow instruction did.
enum Next {
    /// The next instruction of the same call.
    Same,
    /// A call was pushed, or the one that ran is gone.
    Frame,
    /// The call that was asked for has ended or waits.
    Leave,
}

impl Runtime {
    /// Runs the last frame until it returns, or waits if it belongs to a task. On a stop, all calls since then are gone.
    pub(crate) fn run(&mut self, outside: &mut Outside<'_>) -> Result<(), Trap> {
        let depth = self.stack.frames.len() - 1;
        if let Err(trap) = self.go_deeper() {
            self.stack.unwind(depth);
            return Err(trap);
        }
        self.count_entry();
        let mut result = self.run_frames(outside);
        self.count_exit();
        if let Err(trap) = &mut result {
            self.say_callers(trap, depth);
            if self.stops.is_some() && self.stack.frames.len() > depth {
                self.stack.unwind(depth + 1);
                self.stopped_in = Some(self.stack.save(0).0);
            }
            self.stack.unwind(depth);
        }
        result
    }

    /// Notes who has called the code that stopped, of the calls above `depth`. The place in the last one is known.
    #[cold]
    #[inline(never)]
    fn say_callers(&self, trap: &mut Trap, depth: usize) {
        let mut call = |chunk: &Chunk, op: Pc| {
            if let Some(span) = chunk.spans.get(op as usize) {
                trap.called_at(*span);
            }
        };
        let frames = self.stack.frames.get(depth..).unwrap_or_default();
        for frame in frames.iter().rev().skip(1) {
            call(&frame.chunk, frame.pc.wrapping_sub(1));
        }
        let Some(first) = frames.first() else {
            return;
        };
        let mut task = first.task.clone();
        while let Some(called) = task {
            task = called.awaiters.borrow().first().cloned();
            if let Some(waiting) = &task
                && let Body::Code(saved) = &*waiting.body.borrow()
            {
                // It goes on with the same instruction, which looks again whether the call has ended.
                call(&saved.chunk, saved.pc);
            }
        }
        if let Some(scope) = &first.scope {
            trap.shown_at(|| scope.calls());
        }
    }

    #[allow(clippy::too_many_lines)]
    fn run_frames(&mut self, outside: &mut Outside<'_>) -> Result<(), Trap> {
        'frame: loop {
            let frame = self.stack.frames.last().expect("a frame runs");
            let chunk: Rc<Chunk> = frame.chunk.clone();
            let scope: Option<Rc<Scope>> = frame.scope.clone();
            let (nb, vb) = (frame.n as usize, frame.v as usize);
            let ve = vb + chunk.size.values as usize;
            let start = frame.pc as usize;
            let ops = &chunk.ops[..];
            // The instructions that come next. Going through them is quicker than counting them.
            let mut next = ops[start..].iter();
            // The number of the instruction after the one that runs.
            macro_rules! pc {
                () => {
                    ops.len() - next.len()
                };
            }
            macro_rules! go {
                ($to:expr) => {
                    next = ops[$to as usize..].iter()
                };
            }
            'window: loop {
                let n = window(&mut self.stack.numbers, nb);
                let v = &mut self.stack.values[vb..ve];
                // Leaves with a stop that happened in the last instruction.
                macro_rules! stop {
                    ($trap:expr) => {
                        return Err($trap.at(chunk.spans[pc!() - 1]))
                    };
                }
                macro_rules! check {
                    ($result:expr) => {
                        match $result {
                            Ok(value) => value,
                            Err(trap) => stop!(Trap::from(trap)),
                        }
                    };
                }
                macro_rules! int {
                    ($r:expr) => {
                        n[$r as usize] as i64
                    };
                }
                macro_rules! float {
                    ($r:expr) => {
                        f64::from_bits(n[$r as usize])
                    };
                }
                macro_rules! set {
                    ($d:expr, $value:expr) => {
                        n[$d as usize] = $value as u64
                    };
                }
                macro_rules! set_float {
                    ($d:expr, $value:expr) => {
                        n[$d as usize] = f64::to_bits($value)
                    };
                }
                // An `int` that may be out of range.
                macro_rules! set_int {
                    ($d:expr, $value:expr) => {{
                        let value: i64 = $value;
                        if value as i32 as i64 != value {
                            stop!(overflow());
                        }
                        n[$d as usize] = value as u64;
                    }};
                }
                macro_rules! set_int64 {
                    ($d:expr, $value:expr) => {
                        match $value {
                            Some(value) => n[$d as usize] = value as u64,
                            None => stop!(overflow()),
                        }
                    };
                }
                macro_rules! jump_if {
                    ($cond:expr, $to:expr) => {
                        if $cond {
                            go!($to);
                        }
                    };
                }
                // Jumping back takes a tick.
                macro_rules! again_if {
                    ($cond:expr, $to:expr) => {
                        if $cond {
                            self.ticks -= 1;
                            if self.ticks == 0 {
                                if check!(self.tick(&chunk, pc!(), None)) {
                                    self.stack.frames.last_mut().expect("a frame runs").pc = $to;
                                    return Ok(());
                                }
                                go!($to);
                                continue 'window;
                            }
                            go!($to);
                        }
                    };
                }
                macro_rules! slowly {
                    ($result:expr) => {
                        match $result {
                            Ok(Next::Same) => continue 'window,
                            Ok(Next::Frame) => continue 'frame,
                            Ok(Next::Leave) => return Ok(()),
                            Err(trap) => stop!(trap),
                        }
                    };
                }
                macro_rules! slot {
                    ($hops:expr, $i:expr) => {
                        scope
                            .as_ref()
                            .expect("code with cells has an instance")
                            .slot($hops, $i)
                    };
                }
                loop {
                    // Read where it is: with a copy of it, the loop takes a third longer.
                    let op = next.next().expect("code ends by leaving");
                    match *op {
                        // Constants and moving.
                        Op::Int { d, k } => set!(d, i64::from(k)),
                        Op::Num { d, k } => n[d as usize] = chunk.numbers[k as usize],
                        Op::Nums { d, n: count, k } => {
                            let numbers = &chunk.numbers[k as usize..][..count as usize];
                            n[d as usize..][..count as usize].copy_from_slice(numbers);
                        }
                        Op::Val { d, k } => v[d as usize].put(chunk.values[k as usize].clone()),
                        Op::CopyN { d, s } => n[d as usize] = n[s as usize],
                        Op::Copy { d, s } => v[d as usize].put(v[s as usize].clone()),
                        Op::Move { d, s } => {
                            let value = v[s as usize].take();
                            v[d as usize].put(value);
                        }
                        Op::Drop { s } => v[s as usize] = Value::Void,
                        Op::Box { d, s, class } => v[d as usize].put(class.value(n[s as usize])),
                        Op::Unbox { d, s } => n[d as usize] = bits(&v[s as usize]),

                        // `int`
                        Op::Add { d, a, b } => set_int!(d, int!(a) + int!(b)),
                        Op::Sub { d, a, b } => set_int!(d, int!(a) - int!(b)),
                        Op::Mul { d, a, b } => set_int!(d, int!(a) * int!(b)),
                        Op::AddK { d, a, k } => set_int!(d, int!(a) + i64::from(k)),
                        Op::MulK { d, a, k } => set_int!(d, int!(a) * i64::from(k)),
                        Op::Div { d, a, b } => {
                            let (a, b) = (int!(a), int!(b));
                            if b == 0 {
                                stop!(arithmetic::zero());
                            }
                            set_int!(d, a / b);
                        }
                        Op::Rem { d, a, b } => {
                            let (a, b) = (int!(a), int!(b));
                            if b == 0 {
                                stop!(arithmetic::zero());
                            }
                            set!(d, a % b);
                        }
                        Op::Shl { d, a, b } => {
                            let (a, b) = (int!(a), int!(b));
                            if !(0..32).contains(&b) {
                                stop!(arithmetic::shift());
                            }
                            set!(d, i64::from((a as i32) << b));
                        }
                        Op::Shr { d, a, b } => {
                            let (a, b) = (int!(a), int!(b));
                            if !(0..32).contains(&b) {
                                stop!(arithmetic::shift());
                            }
                            set!(d, a >> b);
                        }
                        Op::Add64 { d, a, b } => set_int64!(d, int!(a).checked_add(int!(b))),
                        Op::Sub64 { d, a, b } => set_int64!(d, int!(a).checked_sub(int!(b))),
                        Op::Mul64 { d, a, b } => set_int64!(d, int!(a).checked_mul(int!(b))),
                        Op::And { d, a, b } => n[d as usize] = n[a as usize] & n[b as usize],
                        Op::Or { d, a, b } => n[d as usize] = n[a as usize] | n[b as usize],
                        Op::Xor { d, a, b } => n[d as usize] = n[a as usize] ^ n[b as usize],
                        Op::Integer { op, ty, d, a, b } => {
                            n[d as usize] = check!(int_op(op, ty, n[a as usize], n[b as usize]));
                        }
                        Op::Neg { ty, d, s } => {
                            n[d as usize] = check!(arithmetic::negate(ty, n[s as usize]))
                        }
                        Op::NotBits { ty, d, s } => {
                            n[d as usize] = arithmetic::not(ty, n[s as usize])
                        }
                        Op::WrapAdd { d, a, b } => {
                            set!(d, i64::from((int!(a) as i32).wrapping_add(int!(b) as i32)))
                        }
                        Op::WrapSub { d, a, b } => {
                            set!(d, i64::from((int!(a) as i32).wrapping_sub(int!(b) as i32)))
                        }
                        Op::WrapMul { d, a, b } => {
                            set!(d, i64::from((int!(a) as i32).wrapping_mul(int!(b) as i32)))
                        }
                        Op::Bytes { op, d, a, b } => {
                            set!(d, check!(bytes_op(op, int!(a), int!(b))))
                        }
                        Op::BytesScale { op, d, a, b } => {
                            set!(d, check!(arithmetic::bytes_scale(op, int!(a), float!(b))));
                        }
                        Op::BytesRatio { d, a, b } => {
                            set_float!(d, arithmetic::bytes_ratio(int!(a), int!(b)))
                        }

                        // Floats
                        Op::AddF { d, a, b } => set_float!(d, float!(a) + float!(b)),
                        Op::SubF { d, a, b } => set_float!(d, float!(a) - float!(b)),
                        Op::MulF { d, a, b } => set_float!(d, float!(a) * float!(b)),
                        Op::DivF { d, a, b } => set_float!(d, float!(a) / float!(b)),
                        Op::RemF { d, a, b } => {
                            set_float!(d, arithmetic::float(BinaryOp::Rem, float!(a), float!(b)))
                        }
                        Op::AddMulF { d, a, b, c } => {
                            set_float!(d, float!(a) + float!(b) * float!(c))
                        }
                        Op::SubMulF { d, a, b, c } => {
                            set_float!(d, float!(a) - float!(b) * float!(c))
                        }
                        Op::MulSubF { d, a, b, c } => {
                            set_float!(d, float!(b) * float!(c) - float!(a))
                        }
                        Op::NegF { d, s } => set_float!(d, -float!(s)),
                        Op::Narrow { d, s } => set_float!(d, f64::from(float!(s) as f32)),
                        Op::FromInt { d, s, narrow } => {
                            let s = int!(s);
                            set_float!(
                                d,
                                if narrow {
                                    f64::from(s as f32)
                                } else {
                                    s as f64
                                }
                            );
                        }
                        Op::FromUInt64 { d, s, narrow } => {
                            let s = n[s as usize];
                            set_float!(
                                d,
                                if narrow {
                                    f64::from(s as f32)
                                } else {
                                    s as f64
                                }
                            );
                        }

                        // Tests
                        Op::Not { d, s } => n[d as usize] = n[s as usize] ^ 1,
                        Op::Lt { d, a, b } => set!(d, int!(a) < int!(b)),
                        Op::Le { d, a, b } => set!(d, int!(a) <= int!(b)),
                        Op::LtU { d, a, b } => set!(d, n[a as usize] < n[b as usize]),
                        Op::LeU { d, a, b } => set!(d, n[a as usize] <= n[b as usize]),
                        Op::LtF { d, a, b } => set!(d, float!(a) < float!(b)),
                        Op::LeF { d, a, b } => set!(d, float!(a) <= float!(b)),
                        Op::Eq { d, a, b } => set!(d, n[a as usize] == n[b as usize]),
                        Op::Ne { d, a, b } => set!(d, n[a as usize] != n[b as usize]),
                        Op::EqF { d, a, b } => set!(d, float!(a) == float!(b)),
                        Op::NeF { d, a, b } => set!(d, float!(a) != float!(b)),
                        Op::EqV { d, a, b, by_memory } => {
                            let (a, b) = (&v[a as usize], &v[b as usize]);
                            let is_equal = if by_memory {
                                equal_or_shared(a, b)
                            } else {
                                equal(a, b)
                            };
                            set!(d, is_equal)
                        }
                        Op::Compare { op, d, a, b } => {
                            set!(d, parts::compares(op, &v[a as usize], &v[b as usize]));
                        }

                        // Jumps
                        Op::Jump { to } => go!(to),
                        Op::Again { to } => again_if!(true, to),
                        Op::If { s, to } => jump_if!(n[s as usize] != 0, to),
                        Op::IfNot { s, to } => jump_if!(n[s as usize] == 0, to),
                        Op::IfLt { a, b, to } => jump_if!(int!(a) < int!(b), to),
                        Op::IfLe { a, b, to } => jump_if!(int!(a) <= int!(b), to),
                        Op::IfEq { a, b, to } => jump_if!(n[a as usize] == n[b as usize], to),
                        Op::IfNe { a, b, to } => jump_if!(n[a as usize] != n[b as usize], to),
                        Op::IfLtK { a, k, to } => jump_if!(int!(a) < i64::from(k), to),
                        Op::IfGeK { a, k, to } => jump_if!(int!(a) >= i64::from(k), to),
                        Op::IfEqK { a, k, to } => jump_if!(int!(a) == i64::from(k), to),
                        Op::IfNeK { a, k, to } => jump_if!(int!(a) != i64::from(k), to),
                        Op::IfLtF { a, b, to } => jump_if!(float!(a) < float!(b), to),
                        Op::IfLeF { a, b, to } => jump_if!(float!(a) <= float!(b), to),
                        Op::IfNotLtF { a, b, to } => {
                            let less = float!(a) < float!(b);
                            jump_if!(!less, to);
                        }
                        Op::IfNotLeF { a, b, to } => {
                            let less = float!(a) <= float!(b);
                            jump_if!(!less, to);
                        }
                        Op::IfNone { s, to } => jump_if!(matches!(v[s as usize], Value::None), to),
                        Op::IfSome { s, to } => jump_if!(!matches!(v[s as usize], Value::None), to),
                        Op::IfCase { s, case, to } => jump_if!(v[s as usize].as_case() == case, to),
                        Op::IfNotCase { s, case, to } => {
                            jump_if!(v[s as usize].as_case() != case, to)
                        }
                        Op::LoopLt { i, end, to } => {
                            let after = int!(i).wrapping_add(1);
                            set!(i, after);
                            again_if!(after < int!(end), to);
                        }
                        Op::LoopLe { i, end, to } => {
                            let now = int!(i);
                            if now < int!(end) {
                                set!(i, now + 1);
                                again_if!(true, to);
                            }
                        }
                        Op::LoopLtU { i, end, to } => {
                            let after = n[i as usize].wrapping_add(1);
                            n[i as usize] = after;
                            again_if!(after < n[end as usize], to);
                        }
                        Op::LoopLeU { i, end, to } => {
                            let now = n[i as usize];
                            if now < n[end as usize] {
                                n[i as usize] = now + 1;
                                again_if!(true, to);
                            }
                        }

                        // Parts
                        Op::Struct { d, at, n: count } => {
                            let parts = Fields::take(&mut v[at as usize..][..count as usize]);
                            v[d as usize].put(Value::Struct(parts));
                        }
                        Op::Enum {
                            d,
                            at,
                            n: count,
                            case,
                        } => {
                            let parts = Fields::take(&mut v[at as usize..][..count as usize]);
                            v[d as usize].put(Value::Enum(case, parts));
                        }
                        Op::List { d, at, n: count } => {
                            let items: Vec<Value> = v[at as usize..][..count as usize]
                                .iter_mut()
                                .map(Value::take)
                                .collect();
                            v[d as usize].put(Value::List(List::from(items)));
                        }
                        Op::Extend { list, at, n: count } => {
                            check!(parts::extend(v, list, at, count));
                        }
                        Op::SetAdd { set, at, n: count } => {
                            let mut to = v[set as usize].take();
                            for item in &mut v[at as usize..][..count as usize] {
                                to.set_mut().insert(item.take());
                            }
                            v[set as usize] = to;
                        }
                        Op::MapAdd { map, at, n: count } => {
                            let mut to = v[map as usize].take();
                            let pairs = &mut v[at as usize..][..2 * count as usize];
                            for pair in pairs.as_chunks_mut::<2>().0 {
                                to.map_mut().insert(pair[0].take(), pair[1].take());
                            }
                            v[map as usize] = to;
                        }
                        Op::Concat { d, at, n: count } => {
                            let some = &mut v[at as usize..][..count as usize];
                            let text = check!(parts::concat(some, &mut self.joined));
                            v[d as usize].put(text);
                        }
                        Op::Field { d, s, i } => {
                            let value = v[s as usize].part(i as usize).clone();
                            v[d as usize].put(value);
                        }
                        Op::FieldN { d, s, i } => {
                            n[d as usize] = bits(v[s as usize].part(i as usize))
                        }
                        Op::Payload { d, s, i } => {
                            let value = v[s as usize].as_payload()[i as usize].clone();
                            v[d as usize].put(value);
                        }
                        Op::PayloadN { d, s, i } => {
                            n[d as usize] = bits(&v[s as usize].as_payload()[i as usize])
                        }
                        Op::Some { d, s } => {
                            let inner = v[s as usize].take();
                            v[d as usize].put(Value::some(inner));
                        }
                        Op::Unwrap { d, s } => {
                            let inner = match &v[s as usize] {
                                Value::Some(inner) => (**inner).clone(),
                                other => other.clone(),
                            };
                            v[d as usize].put(inner);
                        }
                        Op::ToText { d, s, how } => {
                            v[d as usize].put(parts::to_text(how, n[s as usize]));
                        }
                        Op::TextView { d, s } => {
                            let text = v[s as usize].as_str().clone();
                            v[d as usize].put(Value::View(Rc::new(crate::value::View::Text(text))));
                        }

                        // Collections
                        Op::Count { d, s } => set!(d, v[s as usize].as_list().len()),
                        Op::TextCount { d, s } => set!(d, v[s as usize].as_str().char_count()),
                        Op::Item { d, list, i } => {
                            let index = int!(i);
                            let list = v[list as usize].as_list();
                            match usize::try_from(index).ok().and_then(|i| list.get(i)) {
                                Some(item) => v[d as usize].put(item),
                                None => stop!(Trap::index(index, list.len())),
                            }
                        }
                        Op::ItemN { d, list, i } => {
                            let index = int!(i);
                            let list = v[list as usize].as_list();
                            n[d as usize] = match list.item(index as usize) {
                                Some(item) => bits(item),
                                None => check!(parts::byte(list, index)),
                            };
                        }
                        Op::ItemField { d, list, i, field } => {
                            let item = check!(parts::item(v[list as usize].as_list(), int!(i)));
                            let value = item.part(field as usize).clone();
                            v[d as usize].put(value);
                        }
                        Op::ItemFieldN { d, list, i, field } => {
                            let item = check!(parts::item(v[list as usize].as_list(), int!(i)));
                            n[d as usize] = bits(item.part(field as usize));
                        }
                        Op::ItemFieldsN {
                            d,
                            e,
                            list,
                            i,
                            fields: [first, second],
                        } => {
                            let item = check!(parts::item(v[list as usize].as_list(), int!(i)));
                            let parts = item.places();
                            n[d as usize] = bits(&parts[first as usize]);
                            n[e as usize] = bits(&parts[second as usize]);
                        }
                        Op::PushN { list, s, class } => {
                            let item = class.value(n[s as usize]);
                            let list = v[list as usize].list_mut();
                            if list.len() >= parts::CHECKED_ITEMS {
                                check!(crate::value::room_for(list.len() + 1, size_of::<Value>()));
                            }
                            list.push(item);
                        }
                        Op::Push { list, s } => {
                            let item = v[s as usize].take();
                            let list = v[list as usize].list_mut();
                            if list.len() >= parts::CHECKED_ITEMS {
                                check!(crate::value::room_for(list.len() + 1, size_of::<Value>()));
                            }
                            list.push(item);
                        }
                        Op::MapGet { d, map, key } => {
                            let found = v[map as usize].as_map().get(&v[key as usize]).cloned();
                            v[d as usize].put(Value::option(found));
                        }
                        Op::NextItem { d, list, i, to } => {
                            let index = n[i as usize] as usize;
                            match v[list as usize].as_list().get(index) {
                                Some(item) => {
                                    v[d as usize].put(item);
                                    n[i as usize] = index as u64 + 1;
                                }
                                None => go!(to),
                            }
                        }
                        Op::NextItemN { d, list, i, to } => {
                            let index = n[i as usize] as usize;
                            let list = v[list as usize].as_list();
                            let item = match list.as_values() {
                                Some(items) => items.get(index).map(bits),
                                None => list.get(index).as_ref().map(bits),
                            };
                            match item {
                                Some(item) => {
                                    n[d as usize] = item;
                                    n[i as usize] = index as u64 + 1;
                                }
                                None => go!(to),
                            }
                        }
                        Op::NextEntry { d, map, i, to } => {
                            let found = v[map as usize].as_map().entry_from(n[i as usize] as usize);
                            match found.map(|(next, key, value)| (next, key.clone(), value.clone()))
                            {
                                Some((next, key, value)) => {
                                    v[d as usize].put(key);
                                    v[d as usize + 1] = value;
                                    n[i as usize] = next as u64;
                                }
                                None => go!(to),
                            }
                        }
                        Op::NextInSet { d, set, i, to } => {
                            let found = v[set as usize].as_set().item_from(n[i as usize] as usize);
                            match found.map(|(next, item)| (next, item.clone())) {
                                Some((next, item)) => {
                                    v[d as usize].put(item);
                                    n[i as usize] = next as u64;
                                }
                                None => go!(to),
                            }
                        }
                        Op::NextChar { d, text, i, to } => {
                            let at = n[i as usize] as usize;
                            match v[text as usize].as_str()[at..].chars().next() {
                                Some(c) => {
                                    n[d as usize] = u64::from(u32::from(c));
                                    n[i as usize] = (at + c.len_utf8()) as u64;
                                }
                                None => go!(to),
                            }
                        }

                        // Places
                        Op::SetField { target, i, s } => {
                            let value = v[s as usize].take();
                            v[target as usize].part_mut(i as usize).put(value);
                        }
                        Op::SetFieldN {
                            target,
                            i,
                            s,
                            class,
                        } => {
                            let place = v[target as usize].part_mut(i as usize);
                            class.write(n[s as usize], place);
                        }
                        Op::SetItem { list, i, s } => {
                            let value = v[s as usize].take();
                            check!(parts::set_item(v[list as usize].list_mut(), int!(i), value));
                        }
                        Op::SetItemN { list, i, s, class } => {
                            let list = v[list as usize].list_mut();
                            check!(parts::set_number(list, int!(i), class, n[s as usize]));
                        }
                        Op::SetItemField { list, i, field, s } => {
                            let value = v[s as usize].take();
                            let list = v[list as usize].list_mut();
                            let item = check!(parts::item_mut(list, int!(i)));
                            item.part_mut(field as usize).put(value);
                        }
                        Op::SetItemFieldN {
                            list,
                            i,
                            field,
                            s,
                            class,
                        } => {
                            let list = v[list as usize].list_mut();
                            let item = check!(parts::item_mut(list, int!(i)));
                            class.write(n[s as usize], item.part_mut(field as usize));
                        }
                        Op::SetItemFieldsN {
                            list,
                            i,
                            fields: [first, second],
                            s,
                            t,
                            class,
                        } => {
                            let list = v[list as usize].list_mut();
                            let parts = check!(parts::item_mut(list, int!(i))).places_mut();
                            class.write(n[s as usize], &mut parts[first as usize]);
                            class.write(n[t as usize], &mut parts[second as usize]);
                        }
                        Op::GetPath { d, s, path } => {
                            let path = &chunk.paths[path as usize];
                            let found =
                                check!(parts::get(&v[s as usize], path, n, v, Value::clone));
                            v[d as usize].put(found);
                        }
                        Op::GetPathN { d, s, path } => {
                            let path = &chunk.paths[path as usize];
                            n[d as usize] = check!(parts::get(&v[s as usize], path, n, v, bits));
                        }
                        Op::SetPath { target, s, path } => {
                            let path = &chunk.paths[path as usize];
                            let value = v[s as usize].take();
                            check!(parts::set(v, n, target, value, path));
                        }
                        Op::SetPathN {
                            target,
                            s,
                            class,
                            path,
                        } => {
                            let path = &chunk.paths[path as usize];
                            let number = (class, n[s as usize]);
                            check!(parts::set_bits(v, n, target, number, path));
                        }
                        Op::TakePath { d, target, path } => {
                            let path = &chunk.paths[path as usize];
                            check!(parts::take(v, n, target, d, path));
                        }

                        // Cells
                        Op::Cell { d, hops, i } => {
                            v[d as usize].put(slot!(hops, i).value.borrow().clone());
                        }
                        Op::CellN { d, hops, i } => {
                            n[d as usize] = bits(&slot!(hops, i).value.borrow())
                        }
                        Op::TakeCell { d, hops, i } => {
                            v[d as usize].put(slot!(hops, i).value.take())
                        }
                        Op::SetCell { hops, i, s } => {
                            let value = v[s as usize].take();
                            let block = scope
                                .as_ref()
                                .expect("code with cells has an instance")
                                .out(hops);
                            if self.now.log().is_on() {
                                self.now.log().writer(&chunk, pc!() as Pc - 1);
                            }
                            self.now.write(block, i, value);
                        }
                        Op::SetCellN { hops, i, s, class } => {
                            let value = class.value(n[s as usize]);
                            let block = scope
                                .as_ref()
                                .expect("code with cells has an instance")
                                .out(hops);
                            if self.now.log().is_on() {
                                self.now.log().writer(&chunk, pc!() as Pc - 1);
                            }
                            self.now.write(block, i, value);
                        }
                        Op::Bind { hops, i, s } => {
                            let value = v[s as usize].take();
                            slot!(hops, i).value.replace(value);
                        }

                        // Calls
                        Op::Call {
                            func,
                            hops,
                            n: an,
                            v: av,
                        } => {
                            self.ticks -= 1;
                            if self.ticks == 0 && check!(self.tick(&chunk, pc!(), Some(func))) {
                                // It goes on with this call.
                                self.stack.frames.last_mut().expect("a frame runs").pc =
                                    pc!() as Pc - 1;
                                return Ok(());
                            }
                            let callee = match self.code.get(func) {
                                Some(chunk) => chunk,
                                None => check!(self.compiled(func)),
                            };
                            let to = match (&scope, hops) {
                                (Some(scope), 1..) => Some(scope.out(hops).clone()),
                                (scope, _) => scope.clone(),
                            };
                            let frames = &mut self.stack.frames;
                            if frames.len() >= self.most_calls {
                                stop!(too_deep());
                            }
                            frames.last_mut().expect("a frame runs").pc = pc!() as Pc;
                            let (n, v) = ((nb + an as usize) as u32, (vb + av as usize) as u32);
                            self.stack.reserve(n, v, &callee);
                            self.stack.frames.push(Frame {
                                chunk: callee,
                                pc: 0,
                                n,
                                v,
                                scope: to,
                                task: None,
                                is_last: false,
                            });
                            continue 'frame;
                        }
                        Op::Ret | Op::RetN { .. } | Op::RetV { .. } => {
                            let frame = self.stack.frames.last().expect("a frame runs");
                            if frame.task.is_some() {
                                slowly!(self.end_task(*op));
                            }
                            let is_last = frame.is_last;
                            match *op {
                                Op::RetN { s } => n[chunk.result_at as usize] = n[s as usize],
                                Op::RetV { s } => {
                                    let value = v[s as usize].take();
                                    v[chunk.result_at as usize] = value;
                                }
                                _ => {}
                            }
                            // Everything but what the caller wants to have is let go of.
                            let (kept, result) = match (chunk.inout, chunk.result) {
                                (false, Repr::Value) => (0, 0),
                                (true, Repr::Value) => (0, chunk.result_at as usize),
                                (true, _) => (0, 0),
                                (false, _) => (usize::MAX, usize::MAX),
                            };
                            for (i, value) in v.iter_mut().enumerate() {
                                if i != kept && i != result && !matches!(value, Value::Void) {
                                    *value = Value::Void;
                                }
                            }
                            self.stack.frames.pop();
                            if is_last {
                                return Ok(());
                            }
                            continue 'frame;
                        }
                        Op::Library { k, v: at, n: count } => {
                            self.stack.frames.last_mut().expect("a frame runs").pc = pc!() as Pc;
                            check!(self.call_library(
                                &chunk,
                                scope.as_ref(),
                                k,
                                vb + at as usize,
                                count,
                                outside
                            ));
                            continue 'window;
                        }
                        // Each has its name here: then no instruction is left over, and none has to be looked for.
                        Op::ReadCell { .. }
                        | Op::Known { .. }
                        | Op::Reload { .. }
                        | Op::Global { .. }
                        | Op::Token { .. }
                        | Op::ReadService { .. }
                        | Op::CallAsync { .. }
                        | Op::CallValue { .. }
                        | Op::CallService { .. }
                        | Op::CallIn { .. }
                        | Op::CellIn { .. }
                        | Op::LibraryLater { .. }
                        | Op::Foreign { .. }
                        | Op::MapAsync { .. }
                        | Op::First { .. }
                        | Op::Emit { .. }
                        | Op::Closure { .. }
                        | Op::Background { .. }
                        | Op::Block { .. }
                        | Op::MakeView { .. }
                        | Op::MakeService { .. }
                        | Op::Render { .. }
                        | Op::Json { .. }
                        | Op::Holds { .. }
                        | Op::Keep { .. }
                        | Op::Cleaned
                        | Op::Await { .. }
                        | Op::Panic { .. }
                        | Op::Expect { .. }
                        | Op::Proved { .. }
                        | Op::Broken { .. } => {
                            self.stack.frames.last_mut().expect("a frame runs").pc = pc!() as Pc;
                            slowly!(self.slow(*op, &chunk, scope.as_ref(), (nb, vb)));
                        }
                    }
                }
            }
        }
    }

    /// Takes stock: has the program run for too long? True if it is a work in the background that has to make room for a picture now.
    #[cold]
    #[inline(never)]
    fn tick(&mut self, chunk: &Chunk, pc: usize, calls: Option<FuncId>) -> Result<bool, Trap> {
        self.ticks = self.stride();
        self.steps = self.steps.saturating_add(u64::from(self.ticks));
        if self.counter.is_some() {
            self.count_step(chunk.spans[pc - 1], calls);
        }
        if self.step_limit.is_some_and(|most| self.steps > most) {
            return Err(Trap::new(
                Code::Interrupted,
                "the program took too many steps",
            ));
        }
        if self.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Trap::new(Code::Interrupted, "the program was interrupted"));
        }
        // A library function that calls code of the program can't be left in the middle.
        Ok(self.slice.as_mut().is_some_and(|slice| slice.is_over())
            && !self.stack.frames[1..].iter().any(|frame| frame.is_last))
    }

    /// Begins a work in the background, or goes on with it: its frames are the only ones on the stack. Gives the result, or nothing if the
    /// time is over. After a stop, the stack is empty.
    pub(crate) fn run_work(
        &mut self,
        begins: Option<(FuncId, Fields)>,
    ) -> Result<Option<Value>, Trap> {
        if let Some((func, captures)) = begins {
            let chunk = self.compiled(func)?;
            self.push(chunk, None, &captures, &mut [], (0, 0));
        }
        let chunk = self.stack.frames[0].chunk.clone();
        if let Err(mut trap) = self.run_frames(&mut Outside::Nothing) {
            self.say_callers(&mut trap, 0);
            self.stack.unwind(0);
            return Err(trap);
        }
        let has_ended = self.stack.frames.is_empty();
        Ok(has_ended.then(|| self.result(&chunk, 0, 0)))
    }

    /// Stops the program when calls outside of the interpreter's own stack have used up what they may, since the runtime was entered.
    /// Everything asks for this that goes as deep as the program likes.
    pub(crate) fn go_deeper(&mut self) -> Result<(), Trap> {
        let here = 0u8;
        let at = std::ptr::from_ref(&here).addr();
        let first = *self.stack_start.get_or_insert(at);
        if first.abs_diff(at) > self.stack_limit {
            return Err(too_deep());
        }
        Ok(())
    }

    /// Calls code and gives its result as a value. The arguments are taken out of `args`.
    pub(crate) fn call_chunk(
        &mut self,
        chunk: Rc<Chunk>,
        scope: Option<Rc<Scope>>,
        captures: &[Value],
        args: &mut [Value],
        outside: &mut Outside<'_>,
    ) -> Result<Value, Trap> {
        let (n, v) = self.stack.top();
        self.push(chunk.clone(), scope, captures, args, (n, v));
        self.run(outside)?;
        Ok(self.result(&chunk, n, v))
    }

    /// Pushes a frame whose arguments are values.
    pub(crate) fn push(
        &mut self,
        chunk: Rc<Chunk>,
        scope: Option<Rc<Scope>>,
        captures: &[Value],
        args: &mut [Value],
        (n, v): (u32, u32),
    ) {
        self.stack.reserve(n, v, &chunk);
        let (mut next_n, mut next_v) = (n as usize, v as usize);
        for (repr, arg) in chunk.params.iter().zip(args) {
            match repr {
                Repr::Void => {}
                Repr::Number(_) => {
                    self.stack.numbers[next_n] = bits(arg);
                    next_n += 1;
                }
                Repr::Value => {
                    self.stack.values[next_v] = arg.take();
                    next_v += 1;
                }
            }
        }
        self.capture(&chunk, captures, (n, v));
        self.stack.frames.push(Frame {
            chunk,
            pc: 0,
            n,
            v,
            scope,
            task: None,
            is_last: true,
        });
    }

    /// Puts captured values into their registers.
    fn capture(&mut self, chunk: &Chunk, captures: &[Value], (n, v): (u32, u32)) {
        for (register, value) in chunk.captures.iter().zip(captures) {
            match *register {
                Register::None => {}
                Register::N(r) => self.stack.numbers[n as usize + r as usize] = bits(value),
                Register::V(r) => self.stack.values[v as usize + r as usize] = value.clone(),
            }
        }
    }

    /// Takes the result of code that has returned out of its first registers.
    fn result(&mut self, chunk: &Chunk, n: u32, v: u32) -> Value {
        if chunk.is_async {
            return self.stack.values[v as usize].take();
        }
        match chunk.result {
            Repr::Void => Value::Void,
            Repr::Number(class) => {
                class.value(self.stack.numbers[n as usize + chunk.result_at as usize])
            }
            Repr::Value => self.stack.values[v as usize + chunk.result_at as usize].take(),
        }
    }
}

#[cold]
pub(crate) fn too_deep() -> Trap {
    Trap::new(Code::TooDeep, "too many calls inside each other")
}

/// Whether writing a value changes nothing, as far as this can be found out quickly.
pub(crate) fn is_same(old: &Value, new: &Value, is_opaque: impl FnOnce() -> bool) -> bool {
    match (old, new) {
        (
            Value::Bool(_)
            | Value::Int(_)
            | Value::UInt64(_)
            | Value::Float(_)
            | Value::Char(_)
            | Value::Color(_),
            _,
        )
        | (Value::None | Value::Str(_), _) => identical(old, new),
        (Value::Enum(a, x), Value::Enum(b, y)) if x.is_empty() || y.is_empty() => {
            a == b && x.len() == y.len()
        }
        // What was taken out for a change is another value.
        (Value::Void, _) => false,
        _ => !is_opaque() && identical_at_a_look(old, new),
    }
}
