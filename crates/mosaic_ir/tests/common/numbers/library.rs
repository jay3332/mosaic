//! Functions and types that every program about numbers has.

use mosaic_ir::{builder::*, *};

use super::T;

/// Functions that every program has.
pub(super) struct Library {
    pub count: FuncId,
    pub at: FuncId,
    pub get: FuncId,
    pub push: FuncId,
    pub insert: FuncId,
    pub remove: FuncId,
    pub slice: FuncId,
    pub concat: FuncId,
    pub concat_pairs: FuncId,
    pub byte: FuncId,
    pub clamped: FuncId,
    pub saturating: FuncId,
    pub wrapping: FuncId,
    pub min: FuncId,
    pub max: FuncId,
    pub clamp: FuncId,
    pub is_empty: FuncId,
    pub pop: FuncId,
    pub index_of: FuncId,
    pub fill: FuncId,
    pub small: RefinedId,
}

pub(super) struct Types {
    pub ints: TyId,
    pub maybe: TyId,
    pub small: TyId,
    pub maybe_small: TyId,
    pub maybe_byte: TyId,
    pub byte: TyId,
    pub grid: TyId,
    pub step: TyId,
    pub pairs: TyId,
}

pub(super) fn library(b: &mut Builder, t: &Types, small: RefinedId) -> Library {
    let (ints, maybe) = (t.ints, t.maybe);
    let list = ("self", ints);
    let count = b.intrinsic("list.count", &[list], T::INT);
    let at = b.intrinsic("list.at", &[list, ("index", T::INT)], T::INT);
    let get = b.intrinsic("list.get", &[list, ("index", T::INT)], maybe);
    let push = b.intrinsic("list.push", &[list, ("item", T::INT)], T::VOID);
    let insert = b.intrinsic(
        "list.insert",
        &[list, ("item", T::INT), ("at", T::INT)],
        T::VOID,
    );
    let remove = b.intrinsic("list.remove", &[list, ("at", T::INT)], T::INT);
    let slice = b.intrinsic(
        "list.slice",
        &[list, ("start", T::INT), ("end", T::INT)],
        ints,
    );
    let concat = b.intrinsic("list.concat", &[list, ("other", ints)], ints);
    let pairs = t.pairs;
    let concat_pairs = b.intrinsic("list.concat", &[("self", pairs), ("other", pairs)], pairs);
    let byte = b.intrinsic("uint8.from", &[("value", T::INT)], t.maybe_byte);
    let clamped = b.intrinsic("uint8.clamped", &[("value", T::INT)], t.byte);
    let two = [("a", T::INT), ("b", T::INT)];
    let saturating = b.intrinsic("saturating_add", &two, T::INT);
    let wrapping = b.intrinsic("wrapping_mul", &two, T::INT);
    let least =
        |f: &mut Body<'_>, op| if_else(binary(op, f.param(0), f.param(1)), f.param(0), f.param(1));
    let min = b.func("min", &two, T::INT, |f| least(f, BinaryOp::Lt));
    let max = b.func("max", &two, T::INT, |f| least(f, BinaryOp::Gt));
    let three = [("x", T::INT), ("low", T::INT), ("high", T::INT)];
    let clamp = b.func("clamp", &three, T::INT, |f| {
        let top = f.call(min, vec![f.param(0), f.param(2)]);
        f.call(max, vec![top, f.param(1)])
    });
    let is_empty = b.func("is_empty", &[list], T::BOOL, |f| {
        eq(f.call(count, vec![f.param(0)]), int(0))
    });
    let pop = b.declare("pop", &[list], maybe);
    for f in [push, insert, remove, pop] {
        b.program.funcs[f].inout_self = true;
    }
    b.define(pop, |f| {
        let last = sub(f.call(count, vec![f.param(0)]), int(1));
        let gone = f.call_mut(remove, LocalId(0), vec![last]);
        let gone = f.some(gone);
        if_else(
            f.call(is_empty, vec![f.param(0)]),
            make(ExprKind::None, maybe),
            gone,
        )
    });
    let index_of = b.func("index_of", &[list, ("item", T::INT)], maybe, |f| {
        let i = f.name("i", T::INT);
        let found = eq(f.call(at, vec![f.param(0), f.get(i)]), f.param(1));
        let some = f.some(f.get(i));
        let end = f.call(count, vec![f.param(0)]);
        let find = if_only(found, steps(vec![ret(some)]));
        block(
            vec![for_range(i, int(0), end, vec![discard(find)])],
            make(ExprKind::None, maybe),
        )
    });
    let fill = b.func("fill", &[("n", T::INT)], ints, |f| {
        let none = make(ExprKind::List(vec![]), ints);
        let (out, declare) = f.var("out", none);
        let i = f.name("i", T::INT);
        let more = f.call_mut(push, out, vec![f.get(i)]);
        let end = if_else(lt(f.param(0), int(9)), f.param(0), int(9));
        block(
            vec![declare, for_range(i, int(0), end, vec![discard(more)])],
            f.get(out),
        )
    });
    Library {
        count,
        at,
        get,
        push,
        insert,
        remove,
        slice,
        concat,
        concat_pairs,
        byte,
        clamped,
        saturating,
        wrapping,
        min,
        max,
        clamp,
        is_empty,
        pop,
        index_of,
        fill,
        small,
    }
}
