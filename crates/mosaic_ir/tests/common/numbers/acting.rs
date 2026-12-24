//! Function values with effects: written as arguments of pure functions, and kept in cells as actions.

use super::*;

pub(super) struct Acting {
    /// `each(xs, change) -> int`: pure, and calls what it gets.
    each: FuncId,
    /// `scan(change) -> int`: pure, and reads cells before and after it calls what it gets.
    scan: FuncId,
    /// `(x: int) -> int` with effects.
    changes: Vec<FuncId>,
    /// `[k: int, xs: List<int>](x: int) -> void`
    actions: Vec<FuncId>,
    /// `keep(act)`: stores it.
    keep: FuncId,
    act: CellId,
    act_ty: TyId,
}

/// Declares them for a component with these cells.
pub(super) fn acting(
    b: &mut Builder,
    lib: &Library,
    t: &Types,
    comp: CompId,
    cells: &[(CellId, TyId, bool)],
) -> Acting {
    let ints = t.ints;
    let (count, at, items) = (cells[0].0, cells[1].0, cells[2].0);
    let root = BlockId(0);
    let change = b.func_ty(&[T::INT], T::INT);
    let act_ty = b.func_ty(&[T::INT], T::VOID);
    let each = b.func("each", &[("xs", ints), ("change", change)], T::INT, |f| {
        let (sum, declare) = f.var("sum", int(0));
        let x = f.name("x", T::INT);
        let changed = f.call_value(f.param(1), vec![f.get(x)]);
        block(
            vec![declare, for_each(x, f.param(0), vec![assign(sum, changed)])],
            f.get(sum),
        )
    });
    let scan = b.method(comp, root, "scan", &[("change", change)], T::INT, |f| {
        let change = f.call_value(f.param(0), vec![int(2)]);
        let small = add(cell(count, T::INT), int(1000));
        let then = block(vec![discard(change)], small);
        if_else(lt(cell(count, T::INT), int(10)), then, int(0))
    });
    let one = [("x", T::INT)];
    let changes = vec![
        b.method(comp, root, "raise", &one, T::INT, |f| {
            let more = binary(
                BinaryOp::BitAnd,
                add(cell(count, T::INT), f.param(0)),
                int(255),
            );
            block(vec![assign_cell(count, more)], f.param(0))
        }),
        b.method(comp, root, "clear", &one, T::INT, |f| {
            let empty = f.list(T::INT, vec![]);
            block(vec![assign_cell(items, empty)], int(1))
        }),
        b.method(comp, root, "jump", &one, T::INT, |f| {
            block(vec![assign_cell(at, int(i32::MAX))], f.param(0))
        }),
        b.func("same", &one, T::INT, |f| f.param(0)),
    ];
    let captures = [("k", T::INT), ("xs", ints), ("x", T::INT)];
    let actions = vec![
        b.method(comp, root, "store", &captures, T::VOID, |f| {
            steps(vec![
                assign_cell(items, f.param(1)),
                assign_cell(at, f.param(0)),
            ])
        }),
        b.method(comp, root, "add", &captures, T::VOID, |f| {
            let sum = f.call(lib.saturating, vec![f.param(0), f.param(2)]);
            steps(vec![assign_cell(count, sum)])
        }),
        b.func("nothing", &captures, T::VOID, |f| {
            steps(vec![discard(f.call(lib.count, vec![f.param(1)]))])
        }),
    ];
    for id in &actions {
        let f = &mut b.program.funcs[*id];
        (f.captures, f.params) = (2, 1);
    }
    let first = b.code(|f| {
        let empty = f.list(T::INT, vec![]);
        f.closure(actions[2], vec![int(0), empty])
    });
    let act = b.cell(comp, "act", act_ty, CellKind::State(first));
    let keep = b.method(comp, root, "keep", &[("act", act_ty)], T::VOID, |f| {
        steps(vec![assign_cell(act, f.param(0))])
    });
    Acting {
        each,
        scan,
        changes,
        actions,
        keep,
        act,
        act_ty,
    }
}

impl Gen<'_, '_> {
    /// Calls functions with function values, or keeps some of them.
    pub(super) fn act(&mut self, out: &mut Vec<Stmt>) {
        let Some(acting) = self.acting else {
            return self.assign(out);
        };
        match self.rng.below(6) {
            0 | 1 => {
                let change = *self.rng.pick(&acting.changes);
                let change = self.f.closure(change, vec![]);
                let list = self.list();
                let value = self.f.call(acting.each, vec![list, change]);
                out.push(self.make_var(value, false).1);
            }
            2 => {
                let change = *self.rng.pick(&acting.changes);
                let change = self.f.closure(change, vec![]);
                let value = self.f.call(acting.scan, vec![change]);
                out.push(self.make_var(value, false).1);
            }
            kind @ (3 | 4) => {
                let action = *self.rng.pick(&acting.actions);
                let captures = vec![self.int(1), self.list()];
                let action = self.f.closure(action, captures);
                out.push(match (kind, self.rng.chance(50)) {
                    (3, true) => assign_cell(acting.act, action),
                    (3, false) => discard(self.f.call(acting.keep, vec![action])),
                    _ => {
                        let x = self.int(0);
                        discard(self.f.call_value(action, vec![x]))
                    }
                });
            }
            _ => {
                let x = self.int(0);
                out.push(discard(
                    self.f.call_value(cell(acting.act, acting.act_ty), vec![x]),
                ));
            }
        }
    }
}
