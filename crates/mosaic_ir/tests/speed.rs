//! How long the passes take on a large program. Run with `cargo test --release -p mosaic_ir --test speed -- --ignored --nocapture`.

mod common;

use std::time::Duration;

use common::{ROOT, column, numbers::numbers, text_node};
use mosaic_abi::PropId;
use mosaic_ir::{
    builder::*,
    effects,
    mono::mono,
    opt::{OptLevel, OptOptions, opt},
    print,
    proofs::Proofs,
    uses::{Body as Of, Calls, Uses},
    validate::{Stage, validate},
    visit::{Visitor, read},
    *,
};

type T = TypeTable;

/// Many components, each with state, handlers that call into a shared library, and a list of rows.
fn large(count: usize) -> Program {
    let mut b = Builder::new();
    let t = b.param(0, "T");
    let u = b.param(1, "U");
    let list_t = b.list(t);
    let list_u = b.list(u);
    let push = b.intrinsic("list.push", &[("self", list_t), ("item", t)], T::VOID);
    b.generics(push, &["T"]);
    b.program.funcs[push].inout_self = true;
    let change = b.func_ty(&[t], u);
    let map = b.func(
        "List.map",
        &[("self", list_t), ("change", change)],
        list_u,
        |f| {
            let empty = f.list(u, vec![]);
            let (out, declare) = f.var("out", empty);
            let x = f.name("x", t);
            let changed = f.call_value(f.param(1), vec![f.get(x)]);
            let call = make(
                ExprKind::CallMut(push, vec![u], Box::new(place(out, list_u)), vec![changed]),
                T::VOID,
            );
            block(
                vec![declare, for_each(x, f.param(0), vec![discard(call)])],
                f.get(out),
            )
        },
    );
    b.generics(map, &["T", "U"]);
    let ints = b.list(T::INT);
    let clamp = b.func(
        "clamp",
        &[("x", T::INT), ("low", T::INT), ("high", T::INT)],
        T::INT,
        |f| {
            let over = if_else(lt(f.param(2), f.param(0)), f.param(2), f.param(0));
            if_else(lt(f.param(0), f.param(1)), f.param(1), over)
        },
    );
    for i in 0..count {
        let comp = b.component(&format!("Card{i}"));
        let size = b.global(&format!("size{i}"), mul(px(4.0), float(i as f64 % 7.0)));
        let title = b.prop(comp, "title", T::STR, Some(string("Card")));
        let selected = b.state(comp, "selected", int(0));
        let items = b.state(
            comp,
            "items",
            make(ExprKind::List((0..5).map(int).collect()), ints),
        );
        let double = b.func("closure", &[("by", T::INT), ("x", T::INT)], T::INT, |f| {
            f.call(clamp, vec![mul(f.param(1), f.param(0)), int(0), int(100)])
        });
        (
            b.program.funcs[double].captures,
            b.program.funcs[double].params,
        ) = (1, 1);
        let shown = b.code(|f| {
            let closure = f.closure(double, vec![cell(selected, T::INT)]);
            make(
                ExprKind::Call(map, vec![T::INT, T::INT], vec![cell(items, ints), closure]),
                ints,
            )
        });
        let shown = b.cell(comp, "shown", ints, CellKind::Computed(shown));
        let select = b.method(comp, ROOT, "select", &[("i", T::INT)], T::VOID, |f| {
            let (n, bind) = f.bind("n", f.call(clamp, vec![f.param(0), int(0), int(9)]));
            let same = eq(f.get(n), cell(selected, T::INT));
            let leave = make(
                ExprKind::Block(vec![stmt(StmtKind::Return(None))], None),
                T::NEVER,
            );
            steps(vec![
                bind,
                discard(if_only(same, leave)),
                assign_cell(selected, f.get(n)),
            ])
        });
        let start = b.method(comp, ROOT, "start", &[], T::VOID, |f| {
            steps(
                (0..4)
                    .map(|i| discard(f.call(select, vec![int(i)])))
                    .collect(),
            )
        });
        b.program.funcs[start].is_async = true;
        b.program.comps[comp].mounts.push(start);
        let each = b.block(comp, ROOT);
        let item = b.block_cell(comp, each, "item", T::INT, CellKind::Item);
        let label = make(
            ExprKind::Concat(vec![
                string("Item "),
                convert(Conversion::ToString, cell(item, T::INT), T::STR),
            ]),
            T::STR,
        );
        b.view(
            comp,
            each,
            View::Node(Box::new(text_node(Code::constant(label)))),
        );
        let mut root = column(vec![
            View::Node(Box::new(text_node(Code::constant(cell(title, T::STR))))),
            View::For {
                iter: Code::constant(cell(shown, ints)),
                range: None,
                pattern: Pattern::Bind(PatternVar::Cell(item)),
                key: None,
                body: each,
                span: mosaic_base::Span::default(),
            },
        ]);
        root.attrs.push(Attr::constant(
            PropId::PadTop,
            add(make(ExprKind::Global(size), T::PX), px(2.0)),
        ));
        b.view(comp, ROOT, View::Node(Box::new(root)));
    }
    b.finish()
}

fn nodes(program: &Program) -> usize {
    struct Count(usize);
    impl Visitor for Count {
        fn expr(&mut self, e: &Expr) {
            self.0 += 1;
            read::walk_expr(self, e);
        }
        fn stmt(&mut self, s: &Stmt) {
            self.0 += 1;
            read::walk_stmt(self, s);
        }
        fn pattern(&mut self, p: &Pattern) {
            self.0 += 1;
            read::walk_pattern(self, p);
        }
    }
    let mut count = Count(0);
    read::walk_program(&mut count, program);
    count.0
}

/// Time that this thread has been running, which other programs on the machine have less influence on than on the time that passes.
fn running() -> Duration {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let nanos = stat.and_then(|s| s.split(' ').next()?.parse().ok());
    nanos.map_or_else(
        || {
            std::time::SystemTime::UNIX_EPOCH
                .elapsed()
                .unwrap_or_default()
        },
        Duration::from_nanos,
    )
}

fn timed<R>(what: &str, size: usize, f: impl Fn() -> R) -> R {
    let mut best = Duration::MAX;
    let mut result = None;
    for _ in 0..3 {
        let start = running();
        result = Some(f());
        best = best.min(running() - start);
    }
    let per_second = size as f64 / best.as_secs_f64() / 1e6;
    println!(
        "{what:<16} {:>8.2} ms   {per_second:>6.1} M nodes/s",
        best.as_secs_f64() * 1e3
    );
    result.unwrap()
}

#[test]
#[ignore = "measures time"]
fn speed() {
    let only = std::env::var("COUNT").ok().and_then(|s| s.parse().ok());
    for count in only.map_or_else(|| vec![500, 5000], |n| vec![n]) {
        let program = large(count);
        let size = nodes(&program);
        println!(
            "{count} components, {} functions, {size} nodes",
            program.funcs.len()
        );
        timed("clone", size, || program.clone());
        timed("effects", size, || effects::compute(&mut program.clone()));
        timed("validate", size, || {
            validate(&program, Stage::Checked).len()
        });
        timed("print", size, || print::program(&program).len());
        let special = timed("mono", size, || mono(program.clone()).unwrap());
        for (name, options) in [
            (
                "dev",
                OptOptions {
                    level: OptLevel::Dev,
                    ..OptOptions::default()
                },
            ),
            ("release", OptOptions::release(Optimize::Balanced)),
            ("release speed", OptOptions::release(Optimize::Speed)),
            ("release size", OptOptions::release(Optimize::Size)),
        ] {
            let after = timed(name, size, || opt(special.clone(), &options));
            println!(
                "    {} functions, {} nodes",
                after.funcs.len(),
                nodes(&after)
            );
        }
    }
}

#[test]
#[ignore = "measures time"]
fn speed_of_facts() {
    let count = std::env::var("COUNT").map_or(5000, |s| s.parse().unwrap());
    let program = mono(large(count)).unwrap();
    let size = nodes(&program);
    println!(
        "{count} components, {size} nodes, {} lines",
        print::program(&program).lines().count()
    );
    timed("proofs", size, || Proofs::of(&program).runs(&int(0)));
    timed("calls", size, || drop(Calls::of(&program)));
    timed("uses", size, || all_uses(&program));
    // Loops, conditions and arithmetic, which is what proofs are about.
    let programs: Vec<Program> = (0..count as u64 / 10)
        .map(|seed| numbers(seed).program)
        .collect();
    let size = programs.iter().map(nodes).sum();
    let lines: usize = programs
        .iter()
        .map(|p| print::program(p).lines().count())
        .sum();
    println!(
        "{} programs about numbers, {size} nodes, {lines} lines",
        programs.len()
    );
    timed("proofs", size, || {
        programs
            .iter()
            .map(|p| usize::from(Proofs::of(p).runs(&int(0))))
            .sum::<usize>()
    });
    timed("uses", size, || {
        programs.iter().map(all_uses).sum::<usize>()
    });
}

/// What a generator asks for about a whole program.
fn all_uses(program: &Program) -> usize {
    let calls = Calls::of(program);
    let mut count = 0;
    for func in program.funcs.indices() {
        let uses = Uses::of(&calls, Of::Func(func));
        count += program.funcs[func]
            .locals
            .indices()
            .filter(|id| uses.local(*id).borrows)
            .count();
    }
    let mut codes = Vec::new();
    for (id, comp) in program.comps.iter_enumerated() {
        codes.extend(comp.cells.iter().filter_map(|cell| match &cell.kind {
            CellKind::Computed(code) | CellKind::Let(code) | CellKind::State(code) => {
                Some((Some(id), code))
            }
            _ => None,
        }));
    }
    for (comp, code) in codes {
        let uses = Uses::of(&calls, Of::Code(comp, code));
        count += code
            .locals
            .indices()
            .filter(|id| uses.local(*id).borrows)
            .count();
    }
    count
}
