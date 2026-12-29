//! Lets go of values as early as possible.
//!
//! Collections are changed in place only when nothing else has them, so a register must not keep one that isn't needed any more. This pass finds
//! out where each value is used for the last time: a copy becomes a move there, and after anything else the register is emptied.

use mosaic_base::BitSet;

use crate::code::{Chunk, Op, Pc, Register, Repr, Step, V};

/// What an instruction does with a value register.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    Read,
    /// Reads it and leaves it empty.
    Take,
    Write,
}

/// Turns the last copies into moves, and empties registers after their last use. Positions of labels, spans and cleanups follow.
pub(super) fn shorten(chunk: &mut Chunk, labels: &mut [Option<Pc>], calls: &[(Pc, V)]) {
    let count = chunk.ops.len();
    if chunk.size.values == 0 || count == 0 {
        return;
    }
    let before = live(chunk, labels, calls);
    let position = |label: Pc| labels[label as usize].map(|pc| pc as usize);

    // What can still be full where an instruction starts, though nothing needs it.
    let mut stale: Vec<Vec<V>> = vec![Vec::new(); count + 1];
    let mut ops = chunk.ops.clone();
    for (pc, op) in chunk.ops.iter().enumerate() {
        let mut full = before[pc].clone();
        each(chunk, op, calls_at(calls, pc), &mut |v, access| {
            let v = usize::from(v);
            match access {
                Access::Take => {
                    full.remove(v);
                }
                Access::Read | Access::Write => {
                    full.insert(v);
                }
            }
        });
        if let Op::Copy { d, s } = *op
            && !next(chunk, pc).any(|at| before[at].contains(s.into()))
        {
            ops[pc] = Op::Move { d, s };
            full.remove(s.into());
        }
        let mut leaves = |to: usize| {
            if to < count {
                for v in full.iter().filter(|v| !before[to].contains(*v)) {
                    let v = v as V;
                    if !stale[to].contains(&v) {
                        stale[to].push(v);
                    }
                }
            }
        };
        next(chunk, pc).for_each(&mut leaves);
        if let Some(to) = target(op).and_then(position) {
            leaves(to);
        }
        if let Ok(at) = chunk.cleanups.binary_search_by_key(&(pc as Pc), |c| c.0)
            && let Some(to) = position(chunk.cleanups[at].1)
        {
            leaves(to);
        }
    }
    if stale.iter().all(Vec::is_empty) {
        chunk.ops = ops;
        return;
    }

    // Everything moves by the number of instructions put in before it.
    let mut moved = Vec::with_capacity(count + 1);
    let (mut new, mut spans) = (
        Vec::with_capacity(count * 5 / 4),
        Vec::with_capacity(count * 5 / 4),
    );
    let mut starts = Vec::with_capacity(count + 1);
    for (pc, op) in ops.into_iter().enumerate() {
        starts.push(new.len() as Pc);
        stale[pc].sort_unstable();
        for &s in &stale[pc] {
            new.push(Op::Drop { s });
            spans.push(chunk.spans[pc]);
        }
        moved.push(new.len() as Pc);
        new.push(op);
        spans.push(chunk.spans[pc]);
    }
    starts.push(new.len() as Pc);
    chunk.ops = new;
    chunk.spans = spans;
    // Jumps go to where the registers are emptied.
    for label in labels.iter_mut().flatten() {
        *label = starts[*label as usize];
    }
    for (pc, _) in &mut chunk.cleanups {
        *pc = moved[*pc as usize];
    }
}

fn calls_at(calls: &[(Pc, V)], pc: usize) -> Option<V> {
    calls
        .binary_search_by_key(&(pc as Pc), |c| c.0)
        .ok()
        .map(|at| calls[at].1)
}

fn target(op: &Op) -> Option<Pc> {
    let mut op = *op;
    op.target().copied()
}

/// The instruction after this one, if it can come next.
fn next(chunk: &Chunk, pc: usize) -> impl Iterator<Item = usize> + use<> {
    let ends = matches!(
        chunk.ops[pc],
        Op::Jump { .. }
            | Op::Again { .. }
            | Op::Ret
            | Op::RetN { .. }
            | Op::RetV { .. }
            | Op::Keep { .. }
            | Op::Cleaned
            | Op::Panic { .. }
            | Op::Broken { .. }
    );
    (!ends && pc + 1 < chunk.ops.len())
        .then_some(pc + 1)
        .into_iter()
}

/// The registers whose values are needed where each instruction starts.
fn live(chunk: &Chunk, labels: &[Option<Pc>], calls: &[(Pc, V)]) -> Vec<BitSet> {
    let count = chunk.ops.len();
    let mut before = vec![BitSet::new(); count];
    let position = |label: Pc| {
        labels[label as usize]
            .map(|pc| pc as usize)
            .filter(|pc| *pc < count)
    };
    loop {
        let mut changed = false;
        for pc in (0..count).rev() {
            let op = &chunk.ops[pc];
            let mut now = BitSet::new();
            for to in next(chunk, pc).chain(target(op).and_then(position)) {
                now.union_with(&before[to]);
            }
            if let Ok(at) = chunk.cleanups.binary_search_by_key(&(pc as Pc), |c| c.0)
                && let Some(to) = position(chunk.cleanups[at].1)
            {
                now.union_with(&before[to]);
            }
            let call = calls_at(calls, pc);
            each(chunk, op, call, &mut |v, access| {
                if access == Access::Write {
                    now.remove(v.into());
                }
            });
            each(chunk, op, call, &mut |v, access| {
                if access != Access::Write {
                    now.insert(v.into());
                }
            });
            if now != before[pc] {
                before[pc] = now;
                changed = true;
            }
        }
        // Only loops need another look.
        if !changed {
            return before;
        }
    }
}

/// Calls `f` for every value register that an instruction uses.
fn each(chunk: &Chunk, op: &Op, call: Option<V>, f: &mut impl FnMut(V, Access)) {
    use Access::{Read, Take, Write};
    let row = |at: V, n: u16| at..at + n;
    match *op {
        Op::Val { d, .. }
        | Op::Box { d, .. }
        | Op::ToText { d, .. }
        | Op::Cell { d, .. }
        | Op::TakeCell { d, .. }
        | Op::ReadCell { d, .. }
        | Op::Known { d, .. }
        | Op::Global { d, .. }
        | Op::Token { d, .. }
        | Op::ReadService { d, .. }
        | Op::Block { d, .. } => f(d, Write),
        Op::Drop { s } => f(s, Take),
        Op::Copy { d, s }
        | Op::Field { d, s, .. }
        | Op::Payload { d, s, .. }
        | Op::Unwrap { d, s }
        | Op::TextView { d, s }
        | Op::Json { d, s, .. }
        | Op::CellIn { d, s, .. } => {
            f(s, Read);
            f(d, Write);
        }
        Op::Move { d, s } | Op::Some { d, s } => {
            f(s, Take);
            f(d, Write);
        }
        Op::Unbox { s, .. }
        | Op::FieldN { s, .. }
        | Op::PayloadN { s, .. }
        | Op::IfNone { s, .. }
        | Op::IfSome { s, .. }
        | Op::IfCase { s, .. }
        | Op::IfNotCase { s, .. }
        | Op::Count { s, .. }
        | Op::TextCount { s, .. }
        | Op::Holds { s, .. }
        | Op::Proved { s, .. }
        | Op::Panic { s } => f(s, Read),
        Op::EqV { a, b, .. } | Op::Compare { a, b, .. } => {
            f(a, Read);
            f(b, Read);
        }
        Op::Struct { d, at, n }
        | Op::Enum { d, at, n, .. }
        | Op::List { d, at, n }
        | Op::Concat { d, at, n }
        | Op::Closure { d, at, n, .. }
        | Op::Background { d, at, n, .. } => {
            row(at, n).for_each(|v| f(v, Take));
            f(d, Write);
        }
        Op::Extend { list: to, at, n } | Op::SetAdd { set: to, at, n } => {
            f(to, Read);
            row(at, n).for_each(|v| f(v, Take));
        }
        Op::MapAdd { map, at, n } => {
            f(map, Read);
            row(at, 2 * n).for_each(|v| f(v, Take));
        }
        Op::Item { d, list, .. }
        | Op::ItemField { d, list, .. }
        | Op::NextItem { d, list, .. }
        | Op::NextInSet { d, set: list, .. } => {
            f(list, Read);
            f(d, Write);
        }
        Op::NextEntry { d, map, .. } => {
            f(map, Read);
            f(d, Write);
            f(d + 1, Write);
        }
        Op::ItemN { list, .. }
        | Op::NextItemN { list, .. }
        | Op::NextChar { text: list, .. }
        | Op::ItemFieldN { list, .. }
        | Op::ItemFieldsN { list, .. }
        | Op::PushN { list, .. }
        | Op::SetFieldN { target: list, .. }
        | Op::SetItemFieldN { list, .. }
        | Op::SetItemFieldsN { list, .. }
        | Op::SetItemN { list, .. } => f(list, Read),
        Op::Push { list, s }
        | Op::SetItem { list, s, .. }
        | Op::SetItemField { list, s, .. }
        | Op::SetField {
            target: list, s, ..
        } => {
            f(list, Read);
            f(s, Take);
        }
        Op::MapGet { d, map, key } => {
            f(map, Read);
            f(key, Read);
            f(d, Write);
        }
        Op::GetPath { d, s, path } | Op::TakePath { d, target: s, path } => {
            f(s, Read);
            keys(chunk, path).for_each(|v| f(v, Read));
            f(d, Write);
        }
        Op::GetPathN { s, path, .. } => {
            f(s, Read);
            keys(chunk, path).for_each(|v| f(v, Read));
        }
        Op::SetPathN { target, path, .. } => {
            f(target, Read);
            keys(chunk, path).for_each(|v| f(v, Take));
        }
        Op::SetPath { target, s, path } => {
            f(target, Read);
            f(s, Take);
            keys(chunk, path).for_each(|v| f(v, Take));
        }
        Op::SetCell { s, .. } | Op::Bind { s, .. } => f(s, Take),
        Op::Ret | Op::RetN { .. } | Op::RetV { .. } => {
            if let Op::RetV { s } = *op {
                f(s, Take);
            }
            // The changed `self` goes back to the caller.
            if chunk.inout && chunk.params.first() == Some(&Repr::Value) {
                f(0, Read);
            }
        }
        Op::Call { v, .. } | Op::CallAsync { v, .. } | Op::CallService { v, .. } => {
            called(v, call, f)
        }
        Op::CallValue { f: callee, v, .. } | Op::CallIn { f: callee, v, .. } => {
            f(callee, Read);
            called(v, call, f);
        }
        Op::Library { v, n, .. } | Op::LibraryLater { v, n, .. } | Op::Foreign { v, n, .. } => {
            row(v, n).for_each(|v| f(v, Take));
            f(v, Write);
            f(v + 1, Write);
        }
        Op::First { v } => {
            f(v, Take);
            f(v, Write);
        }
        Op::MapAsync { v } => {
            row(v, 3).for_each(|v| f(v, Take));
            f(v, Write);
        }
        Op::Emit { v, n, .. } => row(v, n).for_each(|v| f(v, Take)),
        Op::Await { at, n } => row(at, n).for_each(|v| {
            f(v, Take);
            f(v, Write);
        }),
        Op::MakeView { d, k, at } => {
            row(at, chunk.uses[k as usize].given).for_each(|v| f(v, Take));
            f(d, Write);
        }
        Op::MakeService { d, k, at } => {
            row(at, chunk.services[k as usize].1.len() as u16).for_each(|v| f(v, Take));
            f(d, Write);
        }
        Op::Render { d, k, at } => {
            row(at, chunk.renders[k as usize].values()).for_each(|v| f(v, Take));
            f(d, Write);
        }
        Op::Expect { k, .. } => {
            let expect = &chunk.expects[k as usize];
            let sides = expect.sides.iter().flatten().map(|side| side.0);
            let given = expect.asked.iter().flat_map(|asked| &asked.given);
            let items = expect.among.iter().map(|item| item.value);
            for register in sides.chain(items).chain(given.map(|given| given.value)) {
                if let Register::V(v) = register {
                    f(v, Read);
                }
            }
            if let Some((v, _)) = expect.tried {
                f(v, Read);
            }
        }
        _ => {}
    }
}

fn called(v: V, above: Option<V>, f: &mut impl FnMut(V, Access)) {
    (v..above.unwrap_or(v)).for_each(|v| f(v, Access::Take));
    f(v, Access::Write);
    f(v + 1, Access::Write);
}

fn keys(chunk: &Chunk, path: u32) -> impl Iterator<Item = V> + '_ {
    chunk.paths[path as usize]
        .steps
        .iter()
        .filter_map(|step| match step {
            Step::Key(v) => Some(*v),
            _ => None,
        })
}
