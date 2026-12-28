//! Effects and dependencies, on hand-made programs.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{BitSet, Span};
use mosaic_ir::{builder::*, effects, print, *};

type T = TypeTable;

fn set(cells: &[CellId]) -> BitSet {
    cells.iter().map(|c| c.0 as usize).collect()
}

#[test]
fn dependencies_go_through_functions_and_computed_cells() {
    let mut b = Builder::new();
    let c = b.component("Counter");
    let root = BlockId(0);
    let count = b.state(c, "count", int(0));
    let step = b.prop(c, "step", T::INT, Some(int(1)));
    let unused = b.state(c, "unused", int(0));
    // computed twice = next() * 2, where next() = count + step
    let next = b.method(c, root, "next", &[], T::INT, |_| {
        add(cell(count, T::INT), cell(step, T::INT))
    });
    let twice_code = b.code(|f| mul(f.call(next, vec![]), int(2)));
    let twice = b.cell(c, "twice", T::INT, CellKind::Computed(twice_code));
    let label = b.code(|_| convert(Conversion::ToString, cell(twice, T::INT), T::STR));
    let mut text = Node {
        kind: NodeKind::Text,
        comp: None,
        attrs: vec![Attr {
            prop: PropId::Text,
            value: label,
        }],
        rules: vec![],
        handlers: vec![],
        gestures: vec![],
        is_root: true,
        children: vec![],
        span: Span::default(),
    };
    let click = b.method(c, root, "Counter.on_click", &[], T::VOID, |_| {
        steps(vec![assign_cell(count, add(cell(count, T::INT), int(1)))])
    });
    text.handlers.push(Handler {
        event: HandlerEvent::Scene(EventId::Click),
        func: click,
        span: Span::default(),
    });
    b.view(c, root, View::Node(Box::new(text)));
    let p = b.finish();

    let View::Node(node) = &p.comps[c].blocks[root].views[0] else {
        panic!()
    };
    assert_eq!(node.attrs[0].value.deps, set(&[count, step, twice]));
    assert_eq!(p.funcs[next].reads, set(&[count, step]));
    assert!(p.funcs[next].is_pure);
    assert_eq!(p.funcs[click].writes, set(&[count]));
    assert_eq!(p.funcs[click].reads, set(&[count]));
    assert!(!p.funcs[click].is_pure);
    assert!(!p.funcs[next].reads.contains(unused.0 as usize));
    assert_eq!(
        print::component(&p, c),
        "\
component Counter export {
  state @count: int = 0
  property @step: int = 1
  state @unused: int = 0
  computed @twice: int = next#0() * 2 deps {@count, @step}
  block 0() {
    Text root {
      text = text(@twice) deps {@count, @step, @twice}
      on click => Counter.on_click#1
    }
  }
}
"
    );
    assert_eq!(
        print::func(&p, click),
        "\
fn Counter.on_click#1() -> void in Counter reads {@count} writes {@count} = {
  @count = @count + 1
}
"
    );
}

#[test]
fn recursion_reaches_a_fixpoint() {
    let mut b = Builder::new();
    let c = b.component("C");
    let x = b.state(c, "x", int(0));
    let y = b.state(c, "y", int(0));
    let z = b.state(c, "z", int(0));
    // Three functions calling each other in a ring, each with an effect of its own, and one that leads into it.
    let names = ["f", "g", "h", "start"];
    let ids: Vec<FuncId> = names.iter().map(|n| b.declare(n, &[], T::INT)).collect();
    for (i, id) in ids.iter().enumerate() {
        let next = ids[if i == 3 { 0 } else { (i + 1) % 3 }];
        b.define(*id, |f| {
            let call = f.call(next, vec![]);
            match i {
                0 => add(call, cell(x, T::INT)),
                1 => block(vec![assign_cell(y, int(1))], call),
                2 => add(call, cell(z, T::INT)),
                _ => call,
            }
        });
        b.program.funcs[*id].owner = Some((c, BlockId(0)));
    }
    let p = b.finish();
    for id in ids {
        assert_eq!(p.funcs[id].reads, set(&[x, z]), "{}", p.funcs[id].name);
        assert_eq!(p.funcs[id].writes, set(&[y]));
        assert!(!p.funcs[id].is_pure);
    }
}

#[test]
fn closures_count_where_they_are_made() {
    let mut b = Builder::new();
    let ints = b.list(T::INT);
    let change_ty = b.func_ty(&[T::INT], T::INT);
    let act_ty = b.func_ty(&[T::INT], T::VOID);
    let each = b.func("each", &[("xs", ints), ("act", act_ty)], T::VOID, |f| {
        let x = f.name("x", T::INT);
        let call = f.call_value(f.param(1), vec![f.get(x)]);
        steps(vec![for_each(x, f.param(0), vec![discard(call)])])
    });
    let c = b.component("C");
    let root = BlockId(0);
    let total = b.state(c, "total", int(0));
    let act = b.prop(c, "act", act_ty, None);
    let format = b.prop(c, "format", change_ty, None);
    let add_one = b.method(c, root, "add_one", &[("x", T::INT)], T::VOID, |f| {
        let x = f.param(0);
        steps(vec![assign_cell(total, add(cell(total, T::INT), x))])
    });
    let sum = b.method(c, root, "sum", &[("xs", ints)], T::VOID, |f| {
        let closure = f.closure(add_one, vec![]);
        f.call(each, vec![f.param(0), closure])
    });
    let forward = b.method(c, root, "forward", &[("xs", ints)], T::VOID, |f| {
        f.call(each, vec![f.param(0), cell(act, act_ty)])
    });
    let direct = b.method(c, root, "direct", &[], T::VOID, |f| {
        f.call_value(cell(act, act_ty), vec![int(1)])
    });
    let label = b.method(c, root, "label", &[], T::INT, |f| {
        f.call_value(cell(format, change_ty), vec![int(1)])
    });
    let p = b.finish();
    assert!(p.funcs[each].is_pure, "pure as long as what it is given is");
    assert_eq!(p.funcs[sum].writes, set(&[total]));
    assert!(!p.funcs[sum].is_pure);
    assert!(
        !p.funcs[forward].is_pure,
        "a function from outside that returns nothing has effects"
    );
    assert!(!p.funcs[direct].is_pure);
    assert!(p.funcs[label].is_pure);
    assert_eq!(p.funcs[label].reads, set(&[format]));
}

#[test]
fn services() {
    let mut b = Builder::new();
    // service cart { state items: int; func count_of(n) = items * n; func add() { items += 1 } }
    let interface = [
        b.declare("cart.count_of", &[("n", T::INT)], T::INT),
        b.declare("cart.add", &[], T::VOID),
        b.declare("cart.log", &[], T::VOID),
    ];
    let cart = ServiceId(0);
    b.program.services.push(Service {
        name: "cart".into(),
        span: Span::default(),
        is_library: false,
        methods: interface.to_vec(),
        cells: vec![("other".into(), T::INT), ("items".into(), T::INT)],
        default: Some(CompId(0)),
    });
    let implementation = b.component("Cart");
    let root = BlockId(0);
    let items = b.state(implementation, "items", int(0));
    let other = b.state(implementation, "other", int(0));
    let count_of = b.method(
        implementation,
        root,
        "count_of",
        &[("n", T::INT)],
        T::INT,
        |f| mul(cell(items, T::INT), f.param(0)),
    );
    let add_item = b.method(implementation, root, "add", &[], T::VOID, |_| {
        steps(vec![assign_cell(items, add(cell(items, T::INT), int(1)))])
    });
    let print = b.intrinsic("print", &[("value", T::STR)], T::VOID);
    let log = b.method(implementation, root, "log", &[], T::VOID, |f| {
        f.call(print, vec![string("hi")])
    });
    b.program.comps[implementation].kind = CompKind::Service;
    b.program.comps[implementation].implements = Some(Implements {
        service: cart,
        methods: vec![count_of, add_item, log],
        cells: vec![other, items],
    });

    let user = b.component("Page");
    let _unrelated = b.state(user, "unrelated", int(0));
    let connected = b.cell(user, "items", T::INT, CellKind::Service(cart, 1));
    let call = |method, args, ty| make(ExprKind::CallService(cart, method, args), ty);
    let count = b.method(user, root, "count", &[], T::INT, |_| {
        call(0, vec![int(3)], T::INT)
    });
    let buy = b.method(user, root, "buy", &[], T::VOID, |_| {
        call(1, vec![], T::VOID)
    });
    let chat = b.method(user, root, "chat", &[], T::VOID, |_| {
        call(2, vec![], T::VOID)
    });
    // A free function that needs the service, called from the component.
    let free = b.func("free", &[], T::INT, |_| call(0, vec![int(1)], T::INT));
    let through = b.method(user, root, "through", &[], T::INT, |f| f.call(free, vec![]));
    let read = b.method(user, root, "read", &[], T::INT, |_| cell(connected, T::INT));
    let p = b.finish();

    for (id, pure, reads) in [
        (count, true, set(&[connected])),
        // `items += 1` reads it too.
        (buy, false, set(&[connected])),
        (chat, false, set(&[])),
        (through, true, set(&[connected])),
        (read, true, set(&[connected])),
    ] {
        let f = &p.funcs[id];
        assert_eq!(f.is_pure, pure, "{}", f.name);
        assert_eq!(f.reads, reads, "{}", f.name);
        assert!(f.writes.is_empty(), "{}", f.name);
        assert_eq!(f.needs, [cart], "{}", f.name);
    }
    assert_eq!(p.funcs[free].needs, [cart]);
    assert!(p.funcs[count_of].needs.is_empty());
    assert!(effects::analyze(&p).func(chat).prints);
    assert!(!effects::analyze(&p).func(chat).impure);
}

#[test]
fn waiting_and_starting_tasks_are_effects() {
    let mut b = Builder::new();
    let task = b.ty(Ty::Task(T::INT));
    let work = b.func("work", &[], T::INT, |_| int(1));
    b.program.funcs[work].is_async = true;
    let start = b.func("start", &[], task, |_| {
        make(ExprKind::Call(work, vec![], vec![]), task)
    });
    let wait = b.func("wait", &[], T::INT, |_| {
        make(
            ExprKind::Await(Box::new(make(ExprKind::Call(work, vec![], vec![]), task))),
            T::INT,
        )
    });
    let p = b.finish();
    assert!(p.funcs[work].is_pure);
    assert!(!p.funcs[start].is_pure);
    assert!(!p.funcs[wait].is_pure);
}
