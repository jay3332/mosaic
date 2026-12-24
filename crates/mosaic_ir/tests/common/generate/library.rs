//! A small standard library for random programs.

use super::*;

/// Functions like those of the standard library.
pub(super) struct Std {
    pub(super) print: FuncId,
    pub(super) count: FuncId,
    pub(super) at: FuncId,
    pub(super) get: FuncId,
    pub(super) push: FuncId,
    pub(super) remove: FuncId,
    pub(super) map: FuncId,
    pub(super) fold: FuncId,
    pub(super) apply: FuncId,
}

pub(super) fn library(b: &mut Builder, t: &Types) -> Std {
    let print = b.intrinsic("print", &[("value", T::STR)], T::VOID);
    b.program.funcs[print].is_pure = false;
    let count = b.intrinsic("list.count", &[("self", t.ints)], T::INT);
    let at = b.intrinsic("list.at", &[("self", t.ints), ("index", T::INT)], T::INT);
    let get = b.intrinsic("list.get", &[("self", t.ints), ("index", T::INT)], t.maybe);
    let push = b.intrinsic("list.push", &[("self", t.ints), ("item", T::INT)], T::VOID);
    let remove = b.intrinsic("list.remove", &[("self", t.ints), ("at", T::INT)], T::INT);
    for f in [push, remove] {
        b.program.funcs[f].inout_self = true;
    }
    let ints = t.ints;
    let map = b.func(
        "List.map",
        &[("self", ints), ("change", t.change)],
        ints,
        |f| {
            let empty = make(ExprKind::List(vec![]), ints);
            let (out, declare) = f.var("out", empty);
            let x = f.name("x", T::INT);
            let changed = f.call_value(f.param(1), vec![f.get(x)]);
            let push = f.call_mut(push, out, vec![changed]);
            block(
                vec![declare, for_each(x, f.param(0), vec![discard(push)])],
                f.get(out),
            )
        },
    );
    let step = b.func_ty(&[T::INT, T::INT], T::INT);
    let fold = b.func(
        "List.fold",
        &[("self", ints), ("start", T::INT), ("combine", step)],
        T::INT,
        |f| {
            let (out, declare) = f.var("out", f.param(1));
            let x = f.name("x", T::INT);
            let combined = f.call_value(f.param(2), vec![f.get(out), f.get(x)]);
            steps_with_return(
                vec![
                    declare,
                    for_each(x, f.param(0), vec![assign(out, combined)]),
                ],
                f.get(out),
            )
        },
    );
    let apply = b.func(
        "apply",
        &[("change", t.change), ("x", T::INT)],
        T::INT,
        |f| {
            let once = f.call_value(f.param(0), vec![f.param(1)]);
            let (once, declare) = f.bind("once", once);
            let twice = f.call_value(f.param(0), vec![f.get(once)]);
            block(vec![declare], twice)
        },
    );
    Std {
        print,
        count,
        at,
        get,
        push,
        remove,
        map,
        fold,
        apply,
    }
}

impl Gen {
    pub(super) fn library_calls(&mut self) {
        let (ints, maybe) = (self.t.ints, self.t.maybe);
        let std = &self.std;
        let mut add = |id, params: &[TyId], ret, mutating| {
            self.funcs.push(Callable {
                id,
                params: params.to_vec(),
                ret,
                owned: false,
                effects: false,
                mutating,
            });
        };
        add(std.count, &[ints], T::INT, false);
        add(std.at, &[ints, T::INT], T::INT, false);
        add(std.get, &[ints, T::INT], maybe, false);
        add(std.remove, &[ints, T::INT], T::INT, true);
        add(std.push, &[ints, T::INT], T::VOID, true);
        let mut intrinsic = |name: &str, params: &[(&str, TyId)], ret| {
            let id = self.b.intrinsic(name, params, ret);
            let params = params.iter().map(|(_, ty)| *ty).collect();
            self.funcs.push(Callable {
                id,
                params,
                ret,
                owned: false,
                effects: false,
                mutating: false,
            });
        };
        intrinsic("string.count", &[("self", T::STR)], T::INT);
        intrinsic(
            "string.slice",
            &[("self", T::STR), ("start", T::INT), ("end", T::INT)],
            T::STR,
        );
        intrinsic("saturating_add", &[("a", T::INT), ("b", T::INT)], T::INT);
        intrinsic("float.floor", &[("self", T::FLOAT)], T::INT);
    }
}
