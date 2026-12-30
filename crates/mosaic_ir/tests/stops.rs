//! Which conditions of refinement types could stop the program, for the ways in which they are written.

use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    stops::{can_stop, cell_can_stop, value_can_stop},
    *,
};

type T = TypeTable;

/// Whether the condition that `make` declares could stop.
fn stops(make: impl FnOnce(&mut Builder) -> FuncId) -> bool {
    let mut b = Builder::new();
    let condition = make(&mut b);
    can_stop(&b.finish(), condition, &|_| false)
}

/// Declares a function that asks something of an `int`.
fn condition(b: &mut Builder, body: impl FnOnce(&mut Body<'_>) -> Expr) -> FuncId {
    b.func("condition", &[("x", T::INT)], T::BOOL, body)
}

fn both(a: Expr, b: Expr) -> Expr {
    make(ExprKind::And(Box::new(a), Box::new(b)), T::BOOL)
}

fn is_small(x: Expr) -> Expr {
    lt(x, int(10))
}

/// Stops for 0.
fn is_far(x: Expr) -> Expr {
    lt(int(1), binary(BinaryOp::Div, int(10), x))
}

#[test]
fn operators() {
    let stops = |body: fn(Expr) -> Expr| stops(|b| condition(b, |f| body(f.param(0))));
    assert!(!stops(is_small));
    assert!(!stops(|x| is_small(binary(BinaryOp::Div, x, int(3)))));
    assert!(stops(is_far));
    assert!(stops(|x| is_small(add(x, int(1)))));
    assert!(stops(|x| both(is_small(x.clone()), is_far(x))));
}

/// What a called function does counts, also if nothing else in the condition could stop.
#[test]
fn calls() {
    let stops_in_call = |body: fn(Expr) -> Expr, is_first: bool| {
        stops(|b| {
            let called = condition(b, |f| body(f.param(0)));
            condition(b, |f| {
                let call = f.call(called, vec![f.param(0)]);
                let other = is_small(f.param(0));
                if is_first {
                    both(call, other)
                } else {
                    both(other, call)
                }
            })
        })
    };
    for is_first in [true, false] {
        assert!(!stops_in_call(is_small, is_first));
        assert!(stops_in_call(is_far, is_first));
    }
    // Two calls of a function aren't one that calls itself.
    assert!(!stops(|b| {
        let called = condition(b, |f| is_small(f.param(0)));
        condition(b, |f| {
            let call = || f.call(called, vec![f.param(0)]);
            both(call(), call())
        })
    }));
}

/// They may do so too often.
#[test]
fn functions_that_call_themselves() {
    assert!(stops(|b| {
        let own = b.declare("own", &[("x", T::INT)], T::BOOL);
        b.define(own, |f| {
            both(is_small(f.param(0)), f.call(own, vec![f.param(0)]))
        });
        own
    }));
    assert!(stops(|b| {
        let first = b.declare("first", &[("x", T::INT)], T::BOOL);
        let second = condition(b, |f| f.call(first, vec![f.param(0)]));
        b.define(first, |f| {
            both(f.call(second, vec![f.param(0)]), is_small(f.param(0)))
        });
        first
    }));
}

#[test]
fn constants() {
    let stops_with = |value: Expr| {
        stops(|b| {
            let global = b.global("limit", value);
            condition(b, |f| {
                lt(f.param(0), make(ExprKind::Global(global), T::INT))
            })
        })
    };
    assert!(!stops_with(int(10)));
    assert!(stops_with(binary(BinaryOp::Div, int(10), int(0))));
}

/// A value of views, with the cells that are computed for it.
#[test]
fn values_of_views() {
    let mut b = Builder::new();
    let page = b.component("Page");
    let n = b.state(page, "n", int(1));
    let whole = |id: CellId| cell(id, T::INT);
    let name = |b: &mut Builder, name: &str, value: Expr| {
        let value = b.code(|_| value);
        b.block_cell(page, BlockId(0), name, T::INT, CellKind::Let(value))
    };
    let half = name(&mut b, "half", binary(BinaryOp::Div, whole(n), int(2)));
    let share = name(&mut b, "share", binary(BinaryOp::Div, int(10), whole(n)));
    let same = b.func("same", &[("x", T::INT)], T::INT, |f| {
        let (y, bind) = f.bind("y", f.param(0));
        block(vec![bind], f.get(y))
    });
    let mut call = |value: Expr| b.code(|f| f.call(same, vec![value])).expr;
    let (of_half, of_share) = (call(whole(half)), call(whole(share)));
    let program = b.finish();
    let stops = |value: Expr, has_value: &dyn Fn(CellId) -> bool| {
        value_can_stop(&program, page, &value, &|_| false, has_value)
    };
    let nothing = |_: CellId| false;
    assert!(!stops(whole(n), &nothing));
    assert!(!stops(whole(half), &nothing));
    assert!(stops(whole(share), &nothing));
    assert!(!stops(whole(share), &|id| id == share));
    assert!(stops(add(whole(half), int(1)), &nothing));
    // The statements of a function count one by one.
    assert!(!stops(of_half, &nothing));
    assert!(stops(of_share, &nothing));
}

/// The value of a service is computed by whoever provides it, and the default of a property in the component.
#[test]
fn values_from_elsewhere() {
    let mut b = Builder::new();
    let store = b.program.services.push(Service {
        name: "store".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![],
        cells: vec![("count".into(), T::INT), ("share".into(), T::INT)],
        default: None,
    });
    let own = b.component("Store");
    let count = b.state(own, "count", int(1));
    let share = b.code(|_| binary(BinaryOp::Div, int(10), cell(count, T::INT)));
    let share = b.cell(own, "share", T::INT, CellKind::Computed(share));
    b.program.comps[own].implements = Some(Implements {
        service: store,
        methods: vec![],
        cells: vec![count, share],
    });
    let page = b.component("Page");
    let [count, share] =
        [0, 1].map(|at| b.cell(page, "of_store", T::INT, CellKind::Service(store, at)));
    let safe = b.prop(page, "safe", T::INT, Some(cell(count, T::INT)));
    let unsafe_one = b.prop(page, "part", T::INT, Some(cell(share, T::INT)));
    let program = b.finish();
    let stops = |cell: CellId| cell_can_stop(&program, page, cell, &|_| false);
    assert_eq!([count, safe].map(stops), [false, false]);
    assert_eq!([share, unsafe_one].map(stops), [true, true]);
}
