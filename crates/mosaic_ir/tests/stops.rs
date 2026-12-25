//! Which conditions of refinement types could stop the program, for the ways in which they are written.

use mosaic_ir::{builder::*, stops::can_stop, *};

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
