//! What `uses` answers for programs that people write: the last reads, who can point into whom, what lives on and what changes.

use mosaic_base::{Idx, Span};
use mosaic_ir::{
    builder::*,
    uses::{Body as Of, Calls, Changes, Uses},
    visit::{Visitor, read},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// All reads of locals in the order of the text, with a `!` after each that is the last. Then the locals that borrow.
fn answers(program: &Program, func: FuncId) -> String {
    struct Reads<'a>(&'a Func, Uses<'a>, Vec<String>);
    impl Visitor for Reads<'_> {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Local(id) = e.kind {
                let mark = if self.1.is_last(e) { "!" } else { "" };
                self.2.push(format!("{}{mark}", self.0.locals[id].name));
            }
            read::walk_expr(self, e);
        }
    }
    let calls = Calls::of(program);
    let f = &program.funcs[func];
    let FuncBody::Expr(body) = &f.body else {
        panic!("no body")
    };
    let mut reads = Reads(f, Uses::of(&calls, Of::Func(func)), Vec::new());
    reads.expr(body);
    let Reads(_, uses, mut out) = reads;
    let borrowers = f
        .locals
        .iter_enumerated()
        .filter(|(id, _)| uses.local(*id).borrows);
    out.extend(borrowers.map(|(_, local)| format!("&{}", local.name)));
    out.join(" ")
}

/// For each function value that a function makes, whether it may live longer than what it is made for.
fn living_on(program: &Program, func: FuncId, uses: &Uses<'_>) -> Vec<bool> {
    struct Made<'a>(&'a Uses<'a>, Vec<bool>);
    impl Visitor for Made<'_> {
        fn expr(&mut self, e: &Expr) {
            if matches!(e.kind, ExprKind::Closure(..)) {
                self.1.push(self.0.outlives(e));
            }
            read::walk_expr(self, e);
        }
    }
    let FuncBody::Expr(body) = &program.funcs[func].body else {
        panic!("no body")
    };
    let mut made = Made(uses, Vec::new());
    made.expr(body);
    made.1
}

/// Declares `print(value: string)`, which has effects, but none on cells.
fn print(b: &mut Builder) -> FuncId {
    b.intrinsic("print", &[("value", T::STR)], T::VOID)
}

fn defer(e: Expr) -> Stmt {
    stmt(StmtKind::Defer(e))
}

fn arm_some(name: LocalId) -> Pattern {
    Pattern::Some(Box::new(bound(name)))
}

#[test]
fn last_reads() {
    let mut b = Builder::new();
    let print = print(&mut b);
    let strs = b.list(T::STR);
    let two = b.func("two", &[("a", T::STR), ("b", T::STR)], T::STR, |f| {
        f.param(0)
    });
    let size = b.intrinsic("string.count", &[("self", T::STR)], T::INT);
    let mut list: Vec<(FuncId, &str)> = Vec::new();
    let params = [("s", T::STR), ("t", T::STR), ("c", T::BOOL)];

    // two(s, s): nobody knows which one a backend evaluates first. print(s)
    let f = b.func("same", &params, T::VOID, |f| {
        let both = f.call(two, vec![f.param(0), f.param(0)]);
        steps(vec![
            discard(both),
            discard(f.call(print, vec![f.param(0)])),
        ])
    });
    list.push((f, "s s s!"));

    // two(s, two(t, s)): the first `s` may be evaluated late.
    let f = b.func("nested", &params, T::STR, |f| {
        let inner = f.call(two, vec![f.param(1), f.param(0)]);
        f.call(two, vec![f.param(0), inner])
    });
    list.push((f, "s t! s"));

    // if c { print(s) } else { print(s); print(t) }: on the way without `t`, nobody reads it.
    let f = b.func("ways", &params, T::VOID, |f| {
        let s = |f: &Body<'_>| discard(f.call(print, vec![f.param(0)]));
        let then = steps(vec![s(f)]);
        let or_else = steps(vec![s(f), discard(f.call(print, vec![f.param(1)]))]);
        if_else(f.param(2), then, or_else)
    });
    list.push((f, "c! s! s! t!"));

    // if count(s) == 0 { print(s) }, then print(t) in a loop.
    let f = b.func("rounds", &params, T::VOID, |f| {
        let i = f.name("i", T::INT);
        let cond = eq(f.call(size, vec![f.param(0)]), int(0));
        let first = if_only(cond, f.call(print, vec![f.param(0)]));
        let body = vec![discard(f.call(print, vec![f.param(1)]))];
        steps(vec![discard(first), for_range(i, int(0), int(3), body)])
    });
    list.push((f, "s s! t"));

    // for _ in 0..<3 { print(x); x = t }: each round has its own value of `x`. And a loop that ends after the read.
    let f = b.func("renewed", &params, T::VOID, |f| {
        let (x, declare) = f.var("x", f.param(0));
        let (i, j) = (f.name("i", T::INT), f.name("j", T::INT));
        let round = vec![
            discard(f.call(print, vec![f.get(x)])),
            assign(x, f.param(1)),
        ];
        let once = vec![
            discard(f.call(print, vec![f.param(0)])),
            stmt(StmtKind::Break),
        ];
        steps(vec![
            for_range(j, int(0), int(3), once),
            declare,
            for_range(i, int(0), int(3), round),
        ])
    });
    list.push((f, "s s! x! t"));

    // defer print(s): it is read when the block ends, on every way out.
    let f = b.func("deferred", &params, T::STR, |f| {
        let last = f.call(print, vec![f.param(0)]);
        let early = if_only(f.param(2), steps(vec![ret(f.param(0))]));
        block(vec![defer(last), discard(early)], f.param(1))
    });
    list.push((f, "s c! s t!"));

    // let u = s: gives it away. let v = two(u, "") is a new value.
    let f = b.func("moved", &params, T::STR, |f| {
        let (u, declare) = f.bind("u", f.param(0));
        let (v, second) = f.bind("v", f.call(two, vec![f.get(u), string("")]));
        block(vec![declare, second], f.get(v))
    });
    list.push((f, "s! u! v!"));

    // A list in a loop over it stays, as the loop goes through it.
    let f = b.func("looped", &[("xs", strs)], strs, |f| {
        let x = f.name("x", T::STR);
        let round = vec![ret(f.param(0))];
        block(vec![for_each(x, f.param(0), round)], f.param(0))
    });
    list.push((f, "xs xs xs! &x"));

    // c && { x = t; true }, then print(x): when `c` is false, `x` still has its first value.
    let f = b.func("short", &params, T::VOID, |f| {
        let (x, declare) = f.var("x", f.param(0));
        let first = discard(f.call(print, vec![f.get(x)]));
        let renew = block(vec![assign(x, f.param(1))], boolean(true));
        let both = make(
            ExprKind::And(Box::new(f.param(2)), Box::new(renew)),
            T::BOOL,
        );
        steps(vec![
            declare,
            first,
            discard(both),
            discard(f.call(print, vec![f.get(x)])),
        ])
    });
    list.push((f, "s! x c! t! x!"));

    // match m { some(_) if check(m) => print(t), _ => print(s) }: after the guard, the value is tested again.
    let maybe = b.optional(T::STR);
    let check = b.func("check", &[("m", maybe)], T::BOOL, |_| boolean(true));
    let f = b.func(
        "guarded",
        &[("s", T::STR), ("t", T::STR), ("m", maybe)],
        T::VOID,
        |f| {
            let guard = f.call(check, vec![f.param(2)]);
            let arms = vec![
                (
                    Pattern::Some(Box::new(Pattern::Any)),
                    f.call(print, vec![f.param(1)]),
                ),
                (Pattern::Any, f.call(print, vec![f.param(0)])),
            ];
            let mut all = match_on(f.param(2), arms);
            if let ExprKind::Match(_, arms) = &mut all.kind {
                arms[0].guard = Some(guard);
            }
            all
        },
    );
    list.push((f, "m m t! s!"));

    // var p = q; let all = p; p.name = t: changing a part needs the rest, so `p` can't have been given to `all`.
    let person = b.strukt("Person", &[], &[("name", T::STR), ("age", T::INT)]);
    let person = b.struct_ty(person);
    let part = |p: LocalId| Place {
        root: PlaceRoot::Local(p),
        path: vec![PlaceStep::Field(0)],
        ty: T::STR,
    };
    let f = b.func("part", &[("q", person), ("t", T::STR)], person, |f| {
        let (p, first) = f.var("p", f.param(0));
        let (all, second) = f.bind("all", f.get(p));
        let change = stmt(StmtKind::Assign(part(p), f.param(1)));
        block(vec![first, second, change], f.get(all))
    });
    list.push((f, "q! p t! all!"));

    // var x = s; x += x: the first one is still there while the second is read. Then p.name += name, which may grow in place,
    // so `name` can't point there.
    let f = b.func("itself", &[("s", T::STR), ("q", person)], T::VOID, |f| {
        let (x, first) = f.var("x", f.param(0));
        let twice = assign_op(BinaryOp::Add, x, f.get(x));
        let (p, second) = f.var("p", f.param(1));
        let (name, third) = f.bind("name", f.field(f.get(p), 0));
        let more = stmt(StmtKind::AssignOp(BinaryOp::Add, part(p), f.get(name)));
        steps(vec![first, twice, second, third, more])
    });
    list.push((f, "s! x q! p name!"));

    // let name = p.name; defer p = q; name: on both ways out, `p` changes after `name` was read, and before anybody uses it.
    for returns in [false, true] {
        let f = b.func(
            "late change",
            &[("q", person), ("r", person)],
            T::STR,
            |f| {
                let (p, first) = f.var("p", f.param(0));
                let (name, second) = f.bind("name", f.field(f.get(p), 0));
                let last = defer(steps(vec![assign(p, f.param(1))]));
                if returns {
                    let leave = if_only(boolean(true), steps(vec![ret(f.get(name))]));
                    block(vec![first, second, last, discard(leave)], string(""))
                } else {
                    block(vec![first, second, last], f.get(name))
                }
            },
        );
        list.push((f, "q! p! r name!"));
    }

    let program = b.finish();
    for (func, expected) in list {
        assert_eq!(
            answers(&program, func),
            expected,
            "{}",
            program.funcs[func].name
        );
    }
}

#[test]
fn captures_and_what_is_changed_in_place() {
    let mut b = Builder::new();
    let print = print(&mut b);
    let strs = b.list(T::STR);
    let push = b.intrinsic("list.push", &[("self", strs), ("item", T::STR)], T::VOID);
    b.program.funcs[push].inout_self = true;
    let say = b.func("say", &[("s", T::STR)], T::VOID, |f| {
        f.call(print, vec![f.param(0)])
    });
    (b.program.funcs[say].captures, b.program.funcs[say].params) = (1, 0);

    // The value of `self` is still needed at the end. `let first = self` is a copy, as `self` changes before `first` is read.
    let add = b.func("add", &[("self", strs), ("s", T::STR)], strs, |f| {
        let (before, declare) = f.bind("before", f.param(0));
        let push = f.call_mut(push, LocalId(0), vec![f.param(1)]);
        block(vec![declare, discard(push)], f.get(before))
    });
    b.program.funcs[add].inout_self = true;

    // let act = () => print(s); act(); act()
    let make = b.func("make", &[("s", T::STR)], T::VOID, |f| {
        let made = f.closure(say, vec![f.param(0)]);
        let (act, declare) = f.bind("act", made);
        let call = |f: &Body<'_>| discard(f.call_value(f.get(act), vec![]));
        steps(vec![declare, call(f), call(f)])
    });
    let program = b.finish();
    assert_eq!(answers(&program, say), "s", "it can be called again");
    assert_eq!(answers(&program, add), "self s! before!");
    assert_eq!(answers(&program, make), "s! act act!");
    let calls = Calls::of(&program);
    let uses = Uses::of(&calls, Of::Func(add));
    assert!(uses.local(LocalId(0)).is_changed && !uses.local(LocalId(1)).is_changed);
    let uses = Uses::of(&calls, Of::Func(make));
    assert!(uses.local(LocalId(0)).is_captured && !uses.local(LocalId(1)).is_captured);
}

/// `let <kept> = <from>; <between>; print(kept)` for a component with all kinds of cells: whether `kept` can point into `from`.
/// `xs.push(xs.last ?? 0)` needs no second owner, because the function gets a number. When it gets a text of the list, somebody has to keep that.
#[test]
fn arguments_are_there_before_a_call() {
    let mut b = Builder::new();
    let mut found = Vec::new();
    for item in [T::INT, T::STR] {
        let items = b.list(item);
        let maybe = b.optional(item);
        let push = b.intrinsic("list.push", &[("self", items), ("item", item)], T::VOID);
        b.program.funcs[push].inout_self = true;
        let get = b.intrinsic("list.get", &[("self", items), ("index", T::INT)], maybe);
        let func = b.func("grow", &[("given", items)], T::VOID, |f| {
            let (xs, first) = f.var("xs", f.param(0));
            let (this, second) = f.bind("this", f.get(xs));
            let it = f.name("it", item);
            let arm = |pattern, body| Arm {
                pattern,
                guard: None,
                body,
            };
            let none = if item == T::INT { int(0) } else { string("") };
            let value = make(
                ExprKind::Match(
                    Box::new(f.call(get, vec![f.get(this), int(0)])),
                    vec![arm(arm_some(it), f.get(it)), arm(Pattern::None, none)],
                ),
                item,
            );
            let change = f.call_mut(push, xs, vec![block(vec![second], value)]);
            steps(vec![first, discard(change)])
        });
        found.push(func);
    }
    let program = b.finish();
    let found: Vec<String> = found.iter().map(|f| answers(&program, *f)).collect();
    assert_eq!(
        found,
        ["given! xs this! it! &this &it", "given! xs this! it!"]
    );
}

#[test]
fn borrowing_from_cells() {
    let mut b = Builder::new();
    let print = print(&mut b);
    let strs = b.list(T::STR);
    let shop = ServiceId(0);
    let buy = b.declare("shop.buy", &[], T::VOID);
    let look = b.declare("shop.look", &[], T::VOID);
    b.program.services.push(Service {
        name: "shop".into(),
        span: Span::default(),
        is_library: false,
        methods: vec![buy, look],
        cells: vec![("items".into(), strs)],
        default: Some(CompId(0)),
    });
    let implementation = b.component("Shop");
    let sold = b.cell(
        implementation,
        "sold",
        strs,
        CellKind::State(Code::constant(make(ExprKind::List(vec![]), strs))),
    );
    let buy_it = b.method(implementation, ROOT, "buy", &[], T::VOID, |f| {
        steps(vec![assign_cell(sold, f.list(T::STR, vec![]))])
    });
    let look_at_it = b.method(implementation, ROOT, "look", &[], T::VOID, |f| {
        f.call(print, vec![string("")])
    });
    b.program.comps[implementation].implements = Some(Implements {
        service: shop,
        methods: vec![buy_it, look_at_it],
        cells: vec![sold],
    });

    let c = b.component("C");
    let empty = || CellKind::State(Code::constant(make(ExprKind::List(vec![]), strs)));
    let items = b.cell(c, "items", strs, empty());
    let other = b.cell(c, "other", strs, empty());
    let given = b.prop(c, "given", strs, None);
    let first = b.code(|_| cell(items, strs));
    let first = b.cell(c, "first", strs, CellKind::Computed(first));
    let second = b.code(|_| cell(first, strs));
    let second = b.cell(c, "second", strs, CellKind::Computed(second));
    let bought = b.cell(c, "bought", strs, CellKind::Service(shop, 0));
    b.program.comps[c].events.push(Event {
        name: "done".into(),
        params: vec![],
        optional: true,
        span: Span::default(),
    });
    let set = b.method(c, ROOT, "set", &[], T::VOID, |f| {
        steps(vec![assign_cell(items, f.list(T::STR, vec![]))])
    });
    let set_later = b.method(c, ROOT, "set_later", &[], T::VOID, |f| f.call(set, vec![]));
    let sleep = b.intrinsic("clock.sleep", &[("time", T::INT)], T::VOID);
    b.program.funcs[sleep].is_async = true;
    let act = b.func_ty(&[], T::VOID);

    let all = [items, other, given, first, second, bought];
    // What happens in between, and for each of the cells whether a local can still point into it.
    type Between<'a> = Box<dyn Fn(&mut Body<'_>) -> Expr + 'a>;
    let service =
        |method| move |_: &mut Body<'_>| make(ExprKind::CallService(shop, method, vec![]), T::VOID);
    let cases: Vec<(&str, Between<'_>, [bool; 6])> = vec![
        (
            "print",
            Box::new(|f| f.call(print, vec![string("")])),
            [true; 6],
        ),
        (
            "set",
            Box::new(|f| f.call(set, vec![])),
            [false, true, true, false, false, true],
        ),
        (
            "set later",
            Box::new(|f| f.call(set_later, vec![])),
            [false, true, true, false, false, true],
        ),
        (
            "event",
            Box::new(|_| make(ExprKind::Emit(0, vec![]), T::VOID)),
            [false, false, true, false, false, false],
        ),
        (
            "buy",
            Box::new(service(0)),
            [true, true, true, true, true, false],
        ),
        ("look", Box::new(service(1)), [true; 6]),
        (
            "act",
            Box::new(|f| f.call_value(f.param(0), vec![])),
            [false, false, true, false, false, false],
        ),
        (
            "wait",
            Box::new(|f| {
                make(
                    ExprKind::Await(Box::new(f.call(sleep, vec![int(1)]))),
                    T::VOID,
                )
            }),
            [false; 6],
        ),
        (
            "known act",
            Box::new(|f| {
                let act = f.closure(set, vec![]);
                f.call_value(act, vec![])
            }),
            [false, true, true, false, false, true],
        ),
    ];
    let mut tests = Vec::new();
    for (name, between, expected) in &cases {
        for (from, expected) in all.iter().zip(expected) {
            let func = b.method(c, ROOT, name, &[("act", act)], strs, |f| {
                let (kept, declare) = f.bind("kept", cell(*from, strs));
                let between = discard(between(f));
                block(vec![declare, between], f.get(kept))
            });
            b.program.funcs[func].is_async = *name == "wait";
            tests.push((func, *from, *expected));
        }
    }
    drop(cases);
    let program = b.finish();
    let calls = Calls::of(&program);
    for (func, from, expected) in tests {
        let uses = Uses::of(&calls, Of::Func(func));
        let name = &program.funcs[func].name;
        assert_eq!(
            uses.local(LocalId(1)).borrows,
            expected,
            "{name} and {}",
            program.comps[c].cells[from].name
        );
        // The other way to ask says the same.
        let FuncBody::Expr(Expr {
            kind: ExprKind::Block(stmts, _),
            ..
        }) = &program.funcs[func].body
        else {
            panic!()
        };
        let StmtKind::Expr(between) = &stmts[1].kind else {
            panic!()
        };
        assert_eq!(uses.changes(between).cell(from), !expected, "{name}");
        assert_eq!(
            uses.changes_of_call(between).cell(from),
            !expected,
            "{name}"
        );
        if *name == "set" {
            assert_eq!(calls.changes(set).cell(from), !expected);
        }
        if *name == "event" {
            // Also when something else is added.
            let mut around = uses.changes(between);
            around.cells.insert(items.index());
            let mut more = Changes::default();
            more.add(&around);
            more.add(&calls.changes(set));
            for all in [&around, &more] {
                assert_eq!(all.cell(from), from != given);
            }
        }
    }
}

#[test]
fn borrowing_in_patterns_and_loops() {
    let mut b = Builder::new();
    let print = print(&mut b);
    let strs = b.list(T::STR);
    let maybe = b.optional(T::STR);
    let numbers = b.optional(T::INT);
    let person = b.strukt("Person", &[], &[("name", T::STR), ("age", T::INT)]);
    let person = b.struct_ty(person);
    let mut list: Vec<(FuncId, &str)> = Vec::new();

    // match m { some(n) => { print(n) }, none => {} }, and the same with a change of `m` before the read.
    for changes in [false, true] {
        let func = b.func("matched", &[("p", maybe)], T::VOID, |f| {
            let (m, declare) = f.var("m", f.param(0));
            let n = f.name("n", T::STR);
            let mut then = vec![discard(f.call(print, vec![f.get(n)]))];
            if changes {
                then.insert(0, assign(m, make(ExprKind::None, maybe)));
            }
            let arms = vec![(arm_some(n), steps(then)), (Pattern::None, steps(vec![]))];
            steps(vec![declare, discard(match_on(f.get(m), arms))])
        });
        list.push((func, if changes { "p! m! n!" } else { "p! m! n! &n" }));
    }

    // var name = p.name; p.age += 1; print(name): fields share their owner, so any change of `p` counts. A number is simply
    // read again from `q`, as nobody changes it.
    let func = b.func("fields", &[("q", person)], T::VOID, |f| {
        let (p, first) = f.var("p", f.param(0));
        let (name, second) = f.bind("name", f.field(f.get(p), 0));
        let (age, third) = f.bind("age", f.field(f.param(0), 1));
        let older = stmt(StmtKind::AssignOp(
            BinaryOp::Add,
            Place {
                root: PlaceRoot::Local(p),
                path: vec![PlaceStep::Field(1)],
                ty: T::INT,
            },
            f.get(age),
        ));
        steps(vec![
            first,
            second,
            third,
            older,
            discard(f.call(print, vec![f.get(name)])),
        ])
    });
    list.push((func, "q p q! age! name! &age"));

    // for x in xs { print(x); xs = [] }: `x` is read before the change in every round, but in the next one the loop goes on.
    let func = b.func("changed", &[("p", strs)], T::VOID, |f| {
        let (xs, declare) = f.var("xs", f.param(0));
        let x = f.name("x", T::STR);
        let clear = assign(xs, f.list(T::STR, vec![]));
        let round = vec![discard(f.call(print, vec![f.get(x)])), clear];
        steps(vec![declare, for_each(x, f.get(xs), round)])
    });
    list.push((func, "p! xs! x! &x"));

    // The same with the read after the change.
    let func = b.func("late", &[("p", strs)], T::VOID, |f| {
        let (xs, declare) = f.var("xs", f.param(0));
        let x = f.name("x", T::STR);
        let clear = assign(xs, f.list(T::STR, vec![]));
        let round = vec![clear, discard(f.call(print, vec![f.get(x)]))];
        steps(vec![declare, for_each(x, f.get(xs), round)])
    });
    list.push((func, "p! xs! x!"));

    // Someone who gets the whole value while a part of it is still needed: the number is copied, the text stays.
    let func = b.func("parts", &[("p", person), ("m", numbers)], person, |f| {
        let n = f.name("n", T::INT);
        let (name, declare) = f.bind("name", f.field(f.param(0), 0));
        let (all, second) = f.bind("all", f.param(0));
        let first = if_only(
            make(
                ExprKind::Is(Box::new(f.param(1)), Box::new(arm_some(n))),
                T::BOOL,
            ),
            steps(vec![]),
        );
        let print = discard(f.call(print, vec![f.get(name)]));
        block(vec![declare, second, discard(first), print], f.get(all))
    });
    list.push((func, "p p m! name! all! &n &name &all"));

    let program = b.finish();
    for (func, expected) in list {
        assert_eq!(
            answers(&program, func),
            expected,
            "{}",
            program.funcs[func].name
        );
    }
}

#[test]
fn what_lives_on() {
    let mut b = Builder::new();
    let ints = b.list(T::INT);
    let change = b.func_ty(&[T::INT], T::INT);
    let changes = b.list(change);
    let one = b.func("one", &[("n", T::INT), ("x", T::INT)], T::INT, |f| {
        add(f.param(0), f.param(1))
    });
    (b.program.funcs[one].captures, b.program.funcs[one].params) = (1, 1);
    let map = b.func("map", &[("xs", ints), ("change", change)], ints, |f| {
        let x = f.name("x", T::INT);
        let call = f.call_value(f.param(1), vec![f.get(x)]);
        block(
            vec![for_each(x, f.param(0), vec![discard(call)])],
            f.param(0),
        )
    });
    let through = b.func("through", &[("change", change)], change, |f| f.param(0));
    let wrapped = b.func("wrapped", &[("change", change)], changes, |f| {
        let (g, declare) = f.bind("g", f.call(through, vec![f.param(0)]));
        block(vec![declare], f.list(change, vec![f.get(g)]))
    });
    let apply = b.func("apply", &[("change", change), ("n", T::INT)], T::INT, |f| {
        let again = f.call(FuncId(4), vec![f.param(0), f.param(1)]);
        if_else(
            lt(f.param(1), int(0)),
            again,
            f.call_value(f.param(0), vec![f.param(1)]),
        )
    });
    assert_eq!(apply, FuncId(4));
    let c = b.component("C");
    let kept = b.cell(c, "kept", change, CellKind::Prop);
    let keep = b.method(c, ROOT, "keep", &[("change", change)], T::VOID, |f| {
        steps(vec![assign_cell(kept, f.param(0))])
    });
    let start = b.func("start", &[("change", change)], T::INT, |f| {
        f.call_value(f.param(0), vec![int(1)])
    });
    b.program.funcs[start].is_async = true;

    let mut list = Vec::new();
    let mut check =
        |b: &mut Builder, name: &str, outlives: bool, go: &dyn Fn(&mut Body<'_>, Expr) -> Expr| {
            let func = b.method(
                c,
                ROOT,
                name,
                &[("n", T::INT), ("xs", ints)],
                T::VOID,
                |f| {
                    let made = f.closure(one, vec![f.param(0)]);
                    let used = go(f, made);
                    steps(vec![discard(used)])
                },
            );
            list.push((func, outlives));
        };
    check(&mut b, "to map", false, &|f, made| {
        f.call(map, vec![f.param(1), made])
    });
    check(&mut b, "called", false, &|f, made| {
        f.call_value(made, vec![int(1)])
    });
    check(
        &mut b,
        "through a function and called",
        false,
        &|f, made| {
            let same = f.call(through, vec![made]);
            f.call_value(same, vec![int(1)])
        },
    );
    check(
        &mut b,
        "to a function that calls itself",
        false,
        &|f, made| f.call(apply, vec![made, int(1)]),
    );
    check(
        &mut b,
        "in a list that a loop goes through",
        true,
        &|f, made| {
            let list = f.list(change, vec![made]);
            let item = f.name("item", change);
            let call = f.call_value(f.get(item), vec![int(1)]);
            steps(vec![for_each(item, list, vec![discard(call)])])
        },
    );
    check(&mut b, "named", true, &|f, made| {
        let (g, declare) = f.bind("g", made);
        steps(vec![declare, discard(f.call_value(f.get(g), vec![int(1)]))])
    });
    check(&mut b, "stored", true, &|f, made| f.call(keep, vec![made]));
    check(&mut b, "in a list with a name", true, &|f, made| {
        let (g, declare) = f.bind("g", f.call(wrapped, vec![made]));
        steps(vec![declare, discard(f.get(g))])
    });
    check(&mut b, "returned", true, &|f, made| {
        let g = f.call(through, vec![made]);
        if_only(boolean(true), steps(vec![assign_cell(kept, g)]))
    });
    check(&mut b, "to an async function", true, &|f, made| {
        make(
            ExprKind::Spawn(Box::new(f.call(start, vec![made]))),
            T::VOID,
        )
    });
    let program = b.finish();
    let calls = Calls::of(&program);
    let keeps =
        [map, through, wrapped, apply, keep, start].map(|f| calls.keeps(f, u32::from(f == map)));
    assert_eq!(keeps, [false, true, true, false, true, true]);
    for (func, outlives) in list {
        let uses = Uses::of(&calls, Of::Func(func));
        let name = &program.funcs[func].name;
        assert_eq!(living_on(&program, func, &uses), [outlives], "{name}");
        assert_eq!(uses.local(LocalId(0)).is_captured, outlives, "{name}");
    }
}

/// `xs.map(x => { count += 1; x })`: the only way for effects to get into a pure function.
#[test]
fn lambdas_with_effects() {
    let mut b = Builder::new();
    let ints = b.list(T::INT);
    let change = b.func_ty(&[T::INT], T::INT);
    let map = b.func("map", &[("xs", ints), ("change", change)], ints, |f| {
        let x = f.name("x", T::INT);
        let call = f.call_value(f.param(1), vec![f.get(x)]);
        block(
            vec![for_each(x, f.param(0), vec![discard(call)])],
            f.param(0),
        )
    });
    // Gives it on.
    let twice = b.func("twice", &[("xs", ints), ("change", change)], ints, |f| {
        let once = f.call(map, vec![f.param(0), f.param(1)]);
        f.call(map, vec![once, f.param(1)])
    });
    let c = b.component("C");
    let count = b.state(c, "count", int(0));
    let other = b.state(c, "other", int(0));
    let given = b.prop(c, "given", ints, None);
    let step = b.method(c, ROOT, "step", &[("x", T::INT)], T::INT, |f| {
        block(
            vec![assign_cell(count, add(cell(count, T::INT), int(1)))],
            f.param(0),
        )
    });
    let quiet = b.func("quiet", &[("x", T::INT)], T::INT, |f| f.param(0));
    let use_them = b.method(c, ROOT, "use_them", &[("xs", ints)], T::VOID, |f| {
        let acting = f.closure(step, vec![]);
        let first = f.call(twice, vec![f.param(0), acting]);
        let calm = f.closure(quiet, vec![]);
        let second = f.call(twice, vec![f.param(0), calm]);
        steps(vec![discard(first), discard(second)])
    });
    let program = b.finish();
    let calls = Calls::of(&program);
    // Whoever calls them, with whatever.
    for func in [map, twice] {
        let changes = calls.changes(func);
        assert!(changes.everything && changes.cell(count) && !changes.waits);
    }
    assert!(calls.changes(quiet).is_nothing());
    let uses = Uses::of(&calls, Of::Func(use_them));
    let FuncBody::Expr(Expr {
        kind: ExprKind::Block(stmts, _),
        ..
    }) = &program.funcs[use_them].body
    else {
        panic!()
    };
    let of = |i: usize| match &stmts[i].kind {
        StmtKind::Expr(e) => [uses.changes(e), uses.changes_of_call(e)],
        _ => panic!(),
    };
    for changes in of(0) {
        assert!(
            changes.cell(count)
                && !changes.cell(other)
                && !changes.cell(given)
                && !changes.contexts()
        );
    }
    assert!(of(1).iter().all(Changes::is_nothing));
}

/// Codes of components have locals too, and what views use can be read at any time.
#[test]
fn codes_of_components() {
    let mut b = Builder::new();
    let join = b.func("join", &[("a", T::STR), ("b", T::STR)], T::STR, |f| {
        f.param(0)
    });
    let c = b.component("C");
    let name = b.state(c, "name", string("a"));
    let shown = b.code(|f| {
        let (a, first) = f.bind("a", cell(name, T::STR));
        let (long, second) = f.bind("long", f.call(join, vec![f.get(a), string("b")]));
        block(
            vec![first, second],
            f.call(join, vec![f.get(long), f.get(a)]),
        )
    });
    let shown = b.cell(c, "shown", T::STR, CellKind::Computed(shown));
    let child = b.component("Child");
    let text = b.prop(child, "text", T::STR, None);
    let make_view = b.method(
        c,
        ROOT,
        "make_view",
        &[("s", T::STR), ("t", T::STR)],
        T::STR,
        |f| {
            let (view, declare) = f.bind(
                "view",
                make(
                    ExprKind::MakeView(Box::new(instance(child, vec![(text, f.param(0))]))),
                    T::VIEW,
                ),
            );
            let (kept, second) = f.bind("kept", f.param(1));
            block(
                vec![declare, second, discard(f.get(view))],
                f.call(join, vec![f.param(0), f.get(kept)]),
            )
        },
    );
    let program = b.finish();
    let calls = Calls::of(&program);
    let CellKind::Computed(code) = &program.comps[c].cells[shown].kind else {
        panic!()
    };
    let uses = Uses::of(&calls, Of::Code(Some(c), code));
    let [a, long] = [LocalId(0), LocalId(1)].map(|id| uses.local(id));
    assert!(a.borrows && !long.borrows && !a.is_changed && !a.is_captured);
    let ExprKind::Block(_, Some(value)) = &code.expr.kind else {
        panic!()
    };
    let ExprKind::Call(_, _, args) = &value.kind else {
        panic!()
    };
    assert_eq!(
        [uses.is_last(&args[0]), uses.is_last(&args[1])],
        [true, true]
    );

    assert_eq!(answers(&program, make_view), "s t! view! s kept!");
    let uses = Uses::of(&calls, Of::Func(make_view));
    assert!(uses.local(LocalId(0)).is_captured && !uses.local(LocalId(1)).is_captured);
}
