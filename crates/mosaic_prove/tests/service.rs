//! What may be concluded from cells of services, which every call and `await` may change.

use mosaic_base::{Span, Symbol};
use mosaic_ir::builder::*;
use mosaic_ir::{
    BlockId, CompKind, Expr, ExprKind, FuncId, Program, Service, ServiceId, Ty, TyId, TypeTable,
    UnaryOp,
};
use mosaic_prove::prove::Prover;

const INT: TyId = TypeTable::INT;
const BOOL: TyId = TypeTable::BOOL;

fn total() -> Expr {
    make(ExprKind::ServiceCell(ServiceId(0), 0), INT)
}

fn add_to_cart() -> Expr {
    make(
        ExprKind::CallService(ServiceId(0), 0, vec![int(1)]),
        TypeTable::VOID,
    )
}

/// A program with a service `Cart` and a function that says something about its cell `total`.
fn program(body: impl FnOnce(&mut Body<'_>) -> Expr) -> (Program, FuncId) {
    let mut b = Builder::new();
    let add = b.declare("add", &[("count", INT)], TypeTable::VOID);
    b.program.services.push(Service {
        name: Symbol::new("Cart"),
        span: Span::default(),
        is_library: false,
        methods: vec![add],
        cells: vec![(Symbol::new("total"), INT)],
        default: None,
    });
    let asks = b.func("asks", &[("n", INT)], BOOL, body);
    (b.finish(), asks)
}

fn is_proved(body: impl FnOnce(&mut Body<'_>) -> Expr) -> bool {
    let (program, asks) = program(body);
    let answer = Prover::new(&program).always(asks);
    assert!(
        answer.refutation().is_none(),
        "there is no example: {answer}"
    );
    answer.is_proved()
}

#[test]
fn a_cell_stays_the_same_until_a_call() {
    assert!(is_proved(|_| eq(total(), total())));
    assert!(is_proved(|b| {
        let (before, first) = b.bind("before", total());
        block(vec![first], eq(b.get(before), total()))
    }));
    assert!(!is_proved(|b| {
        let (before, first) = b.bind("before", total());
        block(
            vec![first, discard(add_to_cart())],
            eq(b.get(before), total()),
        )
    }));
}

#[test]
fn a_call_on_one_way_matters_after_it() {
    let ask = |calls: bool| {
        is_proved(move |b| {
            let (before, first) = b.bind("before", total());
            let then = if calls { add_to_cart() } else { steps(vec![]) };
            let way = discard(if_only(lt(b.param(0), int(3)), then));
            block(vec![first, way], eq(b.get(before), total()))
        })
    };
    assert!(ask(false));
    assert!(!ask(true));
}

#[test]
fn rounds_of_a_loop_see_what_the_ones_before_changed() {
    let ask = |calls: bool| {
        is_proved(move |b| {
            let (before, first) = b.bind("before", total());
            let (same, second) = b.var("same", boolean(true));
            let i = b.name("i", INT);
            let differs = unary(UnaryOp::Not, eq(b.get(before), total()));
            let mut round = vec![discard(if_only(
                differs,
                steps(vec![assign(same, boolean(false))]),
            ))];
            if calls {
                round.push(discard(add_to_cart()));
            }
            let end = b.param(0);
            let rounds = for_range(i, int(0), end, round);
            block(vec![first, second, rounds], b.get(same))
        })
    };
    assert!(ask(false));
    assert!(!ask(true));
}

/// `clock.advance(1)`, on a value of an implementation. The function gets one argument more than it has parameters.
#[test]
fn a_call_on_an_implementation_gives_anything() {
    let mut b = Builder::new();
    b.program.services.push(Service {
        name: Symbol::new("Clock"),
        span: Span::default(),
        is_library: true,
        methods: Vec::new(),
        cells: Vec::new(),
        default: None,
    });
    let comp = b.component("TestClock");
    b.program.comps[comp].kind = CompKind::Service;
    let advance = b.func("advance", &[("by", INT)], INT, |b| b.param(0));
    b.program.funcs[advance].owner = Some((comp, BlockId(0)));
    let clock = b.ty(Ty::Service(ServiceId(0), comp));
    let asks = b.func("asks", &[("n", INT)], BOOL, |b| {
        let made = make(ExprKind::MakeService(comp, Vec::new()), clock);
        let (clock, first) = b.bind("clock", made);
        let call = b.call(advance, vec![b.get(clock), int(3)]);
        block(vec![first], eq(call, int(3)))
    });
    let program = b.finish();
    let answer = Prover::new(&program).always(asks);
    assert!(
        !answer.is_proved() && answer.refutation().is_none(),
        "{answer}"
    );
}
