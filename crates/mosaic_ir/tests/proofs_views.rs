//! What must be proved about the cells and views of components, and what must stay open.

#[path = "common/open.rs"]
mod common;

use common::{library, numbers, open, open_in};
use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::Span;
use mosaic_ir::{
    builder::*,
    proofs::{Proofs, Range},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// A text with handlers for clicks.
fn text_node(value: Code, handlers: &[FuncId]) -> View {
    let handlers = handlers.iter().map(|func| Handler {
        event: HandlerEvent::Scene(EventId::Click),
        func: *func,
        span: Span::default(),
    });
    View::Node(Box::new(Node {
        kind: NodeKind::Text,
        comp: None,
        attrs: vec![Attr {
            prop: PropId::Text,
            value,
        }],
        rules: vec![],
        handlers: handlers.collect(),
        gestures: vec![],
        is_root: true,
        children: vec![],
        span: Span::default(),
    }))
}

/// What is open in the texts that a block shows.
fn open_views(program: &Program, proofs: &Proofs<'_>, comp: CompId, id: BlockId) -> Vec<String> {
    let texts = program.comps[comp].blocks[id].views.iter().map(|view| {
        let View::Node(node) = view else { panic!() };
        open_in(program, proofs, comp, &node.attrs[0].value)
    });
    texts.flatten().collect()
}

/// Cells whose every change is known, read by views and handlers.
#[test]
fn components() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let c = b.component("Tabs");
    let page = b.state(c, "page", int(0));
    let given = b.prop(c, "given", T::INT, None);
    let zoom = b.state(c, "zoom", int(1));
    // Handlers: page = (page + 1) % 3, if page > 0 { page -= 1 }, zoom *= 2
    let next = b.method(c, ROOT, "next", &[], T::VOID, |_| {
        let next = binary(BinaryOp::Rem, add(cell(page, T::INT), int(1)), int(3));
        steps(vec![assign_cell(page, next)])
    });
    let change = |id, op, value| {
        stmt(StmtKind::AssignOp(
            op,
            Place {
                root: PlaceRoot::Cell(id),
                path: vec![],
                ty: T::INT,
            },
            value,
        ))
    };
    let back = b.method(c, ROOT, "back", &[], T::VOID, |_| {
        let back = steps(vec![change(page, BinaryOp::Sub, int(1))]);
        steps(vec![discard(if_only(lt(int(0), cell(page, T::INT)), back))])
    });
    let grow = b.method(c, ROOT, "grow", &[], T::VOID, |_| {
        steps(vec![change(zoom, BinaryOp::Mul, int(2))])
    });
    let text = |f: &mut Body<'_>, index| {
        let three = numbers(f, 3);
        convert(Conversion::ToString, lib.at(f, three, index), T::STR)
    };
    let shown = b.code(|f| text(f, cell(page, T::INT)));
    let unknown = b.code(|f| text(f, cell(given, T::INT)));
    let twice = b.code(|_| mul(cell(page, T::INT), int(2)));
    let twice = b.cell(c, "twice", T::INT, CellKind::Computed(twice));
    let five = b.code(|f| {
        let five = numbers(f, 5);
        convert(
            Conversion::ToString,
            lib.at(f, five, cell(twice, T::INT)),
            T::STR,
        )
    });
    // Computed cells follow at once when a cell is set, also through others.
    let place = b.state(c, "place", int(0));
    let after = b.code(|_| add(cell(place, T::INT), int(1)));
    let after = b.cell(c, "after", T::INT, CellKind::Computed(after));
    let later = b.code(|_| add(cell(after, T::INT), int(1)));
    let later = b.cell(c, "later", T::INT, CellKind::Computed(later));
    let [jump, jump_on] = [(after, 2), (later, 3)].map(|(follows, count)| {
        b.method(c, ROOT, "jump", &[], T::VOID, |f| {
            let mut all = Vec::new();
            for at in [0, 5] {
                all.push(assign_cell(place, int(at)));
                let list = numbers(f, count);
                all.push(discard(lib.at(f, list, cell(follows, T::INT))));
            }
            steps(all)
        })
    });
    for value in [shown, unknown, five] {
        b.view(
            c,
            ROOT,
            text_node(value, &[next, back, grow, jump, jump_on]),
        );
    }
    let program = b.finish();
    let proofs = Proofs::of(&program);
    assert_eq!(open(&program, &proofs, next), [""; 0]);
    assert_eq!(open(&program, &proofs, back), [""; 0]);
    assert_eq!(open(&program, &proofs, grow), ["update"]);
    let too_far = open(&program, &proofs, jump);
    assert_eq!(too_far, ["list.at#1([0, 1], @after)"]);
    let too_far = open(&program, &proofs, jump_on);
    assert_eq!(too_far, ["list.at#1([0, 1, 2], @later)"]);
    let shown = open_views(&program, &proofs, c, ROOT);
    assert_eq!(shown, ["list.at#1([0, 1, 2], @given)"]);
    let CellKind::Computed(code) = &program.comps[c].cells[twice].kind else {
        panic!()
    };
    assert_eq!(
        proofs.range(&code.expr),
        Some(Range {
            least: 0,
            greatest: 4
        })
    );
}

/// Names that a `for`, a `match` or an `if let` in a view gives to something. A text in there takes an item from one list that is
/// long enough for every value of the name, and from one that is too short by one.
#[test]
fn names_in_views() {
    let mut b = Builder::new();
    let lib = &library(&mut b);
    let pair = b.tuple(&[T::INT, T::INT]);
    let pairs = b.list(pair);
    let c = b.component("Names");
    let from = b.state(c, "from", int(1));
    let given = b.prop(c, "given", lib.ints, None);
    let chosen = b.state(c, "chosen", int(0));
    let two = make(
        ExprKind::Convert(Conversion::Wrap, Box::new(int(2))),
        lib.maybe,
    );
    let maybe = b.state(c, "maybe", two);
    let forget = b.method(c, ROOT, "forget", &[], T::VOID, |_| {
        steps(vec![assign_cell(maybe, make(ExprKind::None, lib.maybe))])
    });

    let ends = |start, end| make(ExprKind::Tuple(vec![start, end]), pair);
    let ints = |list: &[i32]| {
        let items = list.iter().map(|x| int(*x)).collect();
        make(ExprKind::List(items), lib.ints)
    };
    let two_pairs = make(
        ExprKind::List(vec![ends(int(0), int(9)), ends(int(3), int(9))]),
        pairs,
    );
    let name = |name| Pattern::Bind(PatternVar::Cell(name));
    let inside = |cell| Pattern::Some(Box::new(name(cell)));
    let each = |iter, range, pattern, body| View::For {
        iter: Code::constant(iter),
        range,
        pattern,
        key: None,
        body,
        span: Span::default(),
    };
    type Shows<'a> = &'a dyn Fn(CellId, BlockId) -> View;
    let list: [(&str, Shows<'_>, Option<i32>); 8] = [
        (
            "before",
            &|i, body| each(ends(int(0), int(3)), Some(true), name(i), body),
            Some(3),
        ),
        (
            "to",
            &|i, body| each(ends(int(0), int(3)), Some(false), name(i), body),
            Some(4),
        ),
        (
            "from",
            &|i, body| each(ends(cell(from, T::INT), int(5)), Some(true), name(i), body),
            Some(5),
        ),
        (
            "item",
            &|i, body| each(ints(&[4, 0, 2]), None, name(i), body),
            Some(5),
        ),
        (
            "part",
            &|i, body| {
                let first = Pattern::Tuple(vec![name(i), Pattern::Any]);
                each(two_pairs.clone(), None, first, body)
            },
            Some(4),
        ),
        (
            "any",
            &|i, body| each(cell(given, lib.ints), None, name(i), body),
            None,
        ),
        (
            "matched",
            &|i, body| View::Match {
                value: Code::constant(cell(maybe, lib.maybe)),
                arms: vec![ViewArm {
                    pattern: inside(i),
                    guard: None,
                    body,
                }],
                span: Span::default(),
            },
            Some(3),
        ),
        (
            "tested",
            &|i, body| {
                let is = ExprKind::Is(Box::new(cell(maybe, lib.maybe)), Box::new(inside(i)));
                View::If {
                    cond: Code::constant(make(is, T::BOOL)),
                    then: body,
                    or_else: None,
                    span: Span::default(),
                }
            },
            Some(3),
        ),
    ];
    let mut blocks = Vec::new();
    for (name, shows, enough) in list {
        let body = b.block(c, ROOT);
        let i = b.block_cell(c, body, name, T::INT, CellKind::Item);
        let handlers = if name == "item" {
            // Clicking on an item chooses it.
            let choose = b.method(c, body, "choose", &[], T::VOID, |_| {
                steps(vec![assign_cell(chosen, cell(i, T::INT))])
            });
            vec![choose, forget]
        } else {
            vec![]
        };
        for count in [enough.unwrap_or(9), enough.unwrap_or(9) - 1] {
            let text = b.code(|f| {
                let list = numbers(f, count);
                convert(
                    Conversion::ToString,
                    lib.at(f, list, cell(i, T::INT)),
                    T::STR,
                )
            });
            b.view(c, body, text_node(text, &handlers));
        }
        let view = shows(i, body);
        b.view(c, ROOT, view);
        blocks.push((name, body, enough));
    }
    let five = b.code(|f| {
        let list = numbers(f, 5);
        lib.at(f, list, cell(chosen, T::INT))
    });
    let five = b.cell(c, "five", T::INT, CellKind::Computed(five));

    let program = b.finish();
    let proofs = Proofs::of(&program);
    for (name, body, enough) in blocks {
        let open = open_views(&program, &proofs, c, body);
        assert_eq!(
            open.len(),
            if enough.is_some() { 1 } else { 2 },
            "{name}: {open:?}"
        );
    }
    let CellKind::Computed(code) = &program.comps[c].cells[five].kind else {
        panic!()
    };
    assert_eq!(open_in(&program, &proofs, c, code), [""; 0]);
}
