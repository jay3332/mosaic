//! What a work in the background gets handed over.

use mosaic_ir::{
    builder::*,
    mono::{MonoOptions, mono_with},
    print,
    validate::{Stage, assert_valid},
    *,
};

type T = TypeTable;

const ROOT: BlockId = BlockId(0);

/// A component with the state `n`.
struct Made {
    b: Builder,
    page: CompId,
    n: CellId,
}

impl Made {
    fn new() -> Self {
        let mut b = Builder::new();
        let page = b.component("Page");
        let n = b.state(page, "n", int(1));
        Self { b, page, n }
    }

    fn n(&self) -> Expr {
        cell(self.n, T::INT)
    }

    fn computed(&mut self, name: &str, body: impl FnOnce(&mut Body<'_>) -> Expr) -> CellId {
        let code = self.b.code(body);
        let ty = code.expr.ty;
        self.b.cell(self.page, name, ty, CellKind::Computed(code))
    }

    /// `async func start() -> int = await in_background(work)`
    fn start(&mut self, work: FuncId, captures: Vec<Expr>) {
        let task = self.b.ty(Ty::Task(T::INT));
        let work = make(ExprKind::Background(work, captures), task);
        let start = self.b.method(self.page, ROOT, "start", &[], T::INT, |_| {
            make(ExprKind::Await(Box::new(work)), T::INT)
        });
        self.b.program.funcs[start].is_async = true;
    }

    /// A lambda without parameters.
    fn lambda(&mut self, name: &str, body: impl FnOnce(&mut Body<'_>) -> Expr) -> FuncId {
        self.b.method(self.page, ROOT, name, &[], T::INT, body)
    }

    /// The program after [`mono`] as text, without the numbers of functions. It must be valid, and doing it again changes nothing.
    fn done(self) -> String {
        let options = MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        };
        let program = mono_with(self.b.finish(), &options).expect("a program that ends");
        assert_valid(&program, Stage::Mono);
        let text = shown(&program);
        let again = mono_with(program, &options).expect("a program that ends");
        assert_eq!(shown(&again), text);
        text
    }
}

fn shown(program: &Program) -> String {
    let text = print::program(program);
    let mut parts = text.split('#');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |text, part| {
        text + part.trim_start_matches(|c: char| c.is_ascii_digit())
    })
}

/// Checks that all of these are in the text.
#[track_caller]
fn has(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(text.contains(line), "no `{line}` in\n{text}");
    }
}

#[test]
fn a_work_that_reads_nothing_stays_as_it_is() {
    let mut m = Made::new();
    let work = m.b.func("work", &[], T::INT, |_| int(3));
    m.start(work, vec![]);
    has(
        &m.done(),
        &["async fn start() -> int in Page = await(background work[])"],
    );
}

#[test]
fn cells_are_captured() {
    let mut m = Made::new();
    let n = m.n();
    let page = m.page;
    let plus =
        m.b.method(page, ROOT, "plus", &[("more", T::INT)], T::INT, |f| {
            add(n, f.param(0))
        });
    let n = m.n();
    let work = m.lambda("work", |f| mul(f.call(plus, vec![int(2)]), n));
    m.start(work, vec![]);
    has(
        &m.done(),
        &[
            "await(background work[@n])",
            "fn work[n: int]() -> int pure = plus(2, n) * n",
            "fn plus(more: int, n: int) -> int pure = n + more",
        ],
    );
}

#[test]
fn what_is_computed_is_handed_on_as_a_function() {
    let mut m = Made::new();
    let n = m.n();
    let twice = m.computed("twice", |_| mul(n, int(2)));
    let fourfold = m.computed("fourfold", |_| mul(cell(twice, T::INT), int(2)));
    let n = m.n();
    let work = m.lambda("work", |_| {
        if_else(lt(n, int(0)), int(0), cell(fourfold, T::INT))
    });
    m.start(work, vec![]);
    has(
        &m.done(),
        &[
            // The work says itself whether it needs a value, so all that is known is handed over.
            "await(background work[@n, known(@twice), known(@fourfold)])",
            "fn work[n: int, twice.1: int?, fourfold.2: int?]() -> int pure = {
  let twice.3 = once(closure twice[twice.1, n])
  let fourfold.4 = once(closure fourfold[fourfold.2, twice.3])
  closure work[n, fourfold.4]()
}",
            "fn work[n: int, fourfold: () -> int]() -> int pure = if n < 0 then 0 else fourfold()",
            "  some(fourfold.2) => fourfold.2\n  none => twice() * 2",
            "  some(twice.2) => twice.2\n  none => n * 2",
            "intrinsic func.once",
        ],
    );
}

#[test]
fn functions_that_call_each_other() {
    let mut m = Made::new();
    let n = m.n();
    let params = [("left", T::INT)];
    let [a, b] = ["a", "b"].map(|name| m.b.declare(name, &params, T::INT));
    for (own, other) in [(a, b), (b, a)] {
        let n = n.clone();
        m.b.program.funcs[own].owner = Some((m.page, ROOT));
        m.b.define(own, |f| {
            let next = f.call(other, vec![sub(f.param(0), int(1))]);
            if_else(lt(f.param(0), int(1)), n, next)
        });
    }
    let work = m.lambda("work", |f| f.call(a, vec![int(5)]));
    m.start(work, vec![]);
    has(
        &m.done(),
        &[
            "fn work[n: int]() -> int pure = a(5, n)",
            "fn a(left: int, n: int) -> int pure = if left < 1 then n else b(left - 1, n)",
            "fn b(left: int, n: int) -> int pure = if left < 1 then n else a(left - 1, n)",
        ],
    );
}
