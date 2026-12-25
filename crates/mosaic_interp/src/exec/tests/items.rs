//! Random statements that change fields of items, against the reference. The compiler joins such statements, and what it does then must not be
//! seen: not in lists that were copied before, not in what another position of the same list shows, and not in what stops first.

use mosaic_base::{FileId, Span};
use mosaic_ir::builder::{Body, Builder, make, place, stmt};
use mosaic_ir::*;

use super::common::generate::Rng;
use super::common::reference::{Machine, Outcome};
use super::{compare, runtime, value};
use crate::Value;
use crate::context::Outside;

type T = TypeTable;

struct Vars {
    /// Lists of structs. The last one is a copy of the first.
    lists: [LocalId; 3],
    grid: LocalId,
    one: LocalId,
    ints: [LocalId; 3],
    floats: [LocalId; 2],
    flag: LocalId,
    /// How far loops have come. Statements only read them.
    rounds: [LocalId; 2],
}

struct Gen<'a, 'b> {
    rng: Rng,
    f: &'a mut Body<'b>,
    at: FuncId,
    push: FuncId,
    item: TyId,
    inner: TyId,
    vars: Vars,
    spans: u32,
    /// Whether most statements are about numbers of the same item, which is what the compiler joins.
    is_about_one: bool,
}

/// The fields of the struct: `int`, `float`, `bool`, text, a struct of two numbers, `float32`, `px`.
const FIELDS: [&str; 7] = ["n", "x", "on", "name", "inner", "small", "wide"];

impl Gen<'_, '_> {
    /// Another place in the source, for most.
    fn span(&mut self) -> Span {
        if self.rng.chance(80) {
            self.spans += 1;
        }
        Span::new(FileId(0), self.spans, self.spans + 1)
    }

    fn e(&mut self, kind: ExprKind, ty: TyId) -> Expr {
        let mut e = make(kind, ty);
        e.span = self.span();
        e
    }

    fn int(&mut self, value: i128) -> Expr {
        self.e(ExprKind::Const(Const::Int(value)), T::INT)
    }

    fn local(&mut self, id: LocalId) -> Expr {
        let ty = self.f.get(id).ty;
        self.e(ExprKind::Local(id), ty)
    }

    fn index(&mut self) -> Expr {
        if self.is_about_one && self.rng.chance(85) {
            return self.local(self.vars.ints[0]);
        }
        match self.rng.below(20) {
            0 => {
                let k = self.rng.below(5) as i128 - 1;
                self.int(k)
            }
            1 => self.of(T::INT, 1),
            2..6 => self.local(self.vars.ints[1]),
            6..8 => self.local(self.vars.rounds[0]),
            _ => self.local(self.vars.ints[0]),
        }
    }

    /// An item of one of the lists.
    fn item(&mut self) -> Expr {
        let which = [0, 0, 0, 0, 1, 2][self.rng.below(6)];
        let list = self.local(self.vars.lists[which]);
        let index = self.index();
        self.e(
            ExprKind::Call(self.at, vec![], vec![list, index]),
            self.item,
        )
    }

    /// A field with this type.
    fn field(&mut self, ty: TyId) -> Expr {
        let of = if self.rng.chance(10) {
            self.local(self.vars.one)
        } else {
            self.item()
        };
        let number = match ty {
            T::INT => 0,
            T::FLOAT => 1,
            T::BOOL => 2,
            T::STR => 3,
            T::FLOAT32 => 5,
            _ => 6,
        };
        if number < 2 && self.rng.chance(25) {
            let inner = self.e(ExprKind::Field(Box::new(of), 4), self.inner);
            return self.e(ExprKind::Field(Box::new(inner), number), ty);
        }
        self.e(ExprKind::Field(Box::new(of), number), ty)
    }

    fn of(&mut self, ty: TyId, depth: u32) -> Expr {
        if depth > 0 && self.rng.chance(45) {
            return self.field(ty);
        }
        let deeper = depth > 0 && self.rng.chance(65);
        match ty {
            T::INT if deeper => {
                let op = *self.rng.pick(&[
                    BinaryOp::Add,
                    BinaryOp::Sub,
                    BinaryOp::Mul,
                    BinaryOp::Div,
                    BinaryOp::Rem,
                    BinaryOp::BitXor,
                ]);
                let (a, b) = (self.of(ty, depth - 1), self.of(ty, depth - 1));
                self.e(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty)
            }
            T::INT => match self.rng.below(4) {
                0 => {
                    let value = *self.rng.pick(&[0, 1, 2, 7, 1_000_003, i32::MAX.into()]);
                    self.int(value)
                }
                1 => self.local(self.vars.rounds[1]),
                _ => {
                    let id = *self.rng.pick(&self.vars.ints);
                    self.local(id)
                }
            },
            T::BOOL if deeper => {
                let of = *self.rng.pick(&[T::INT, T::FLOAT]);
                let op = *self.rng.pick(&[BinaryOp::Lt, BinaryOp::Ge, BinaryOp::Eq]);
                let (a, b) = (self.of(of, depth - 1), self.of(of, depth - 1));
                self.e(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty)
            }
            T::BOOL => match self.rng.below(3) {
                0 => self.e(ExprKind::Const(Const::Bool(true)), ty),
                1 => {
                    let flag = self.local(self.vars.flag);
                    self.e(ExprKind::Unary(UnaryOp::Not, Box::new(flag)), ty)
                }
                _ => self.local(self.vars.flag),
            },
            T::STR => self.e(ExprKind::Const(Const::Str("text".into())), ty),
            // All kinds of floats. The reference doesn't round a `float32`, so there are only sums of those.
            _ if deeper => {
                if ty == T::FLOAT && self.rng.chance(20) {
                    let a = self.of(T::INT, depth - 1);
                    return self.e(ExprKind::Convert(Conversion::IntToFloat, Box::new(a)), ty);
                }
                let ops = [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul, BinaryOp::Div];
                let op = *self.rng.pick(&ops[..if ty == T::FLOAT { 4 } else { 2 }]);
                let (a, b) = (self.of(ty, depth - 1), self.of(ty, depth - 1));
                self.e(ExprKind::Binary(op, Box::new(a), Box::new(b)), ty)
            }
            T::FLOAT if self.rng.chance(60) => {
                let id = *self.rng.pick(&self.vars.floats);
                self.local(id)
            }
            _ => {
                let value = *self.rng.pick(&[0.0, 0.5, -1.25, 3.0]);
                self.e(ExprKind::Const(Const::Float(value)), ty)
            }
        }
    }

    fn change(&mut self, place: Place) -> Stmt {
        let ty = place.ty;
        let value = self.of(ty, 2);
        let numeric = ty != T::BOOL && ty != T::STR;
        let kind = if numeric && self.rng.chance(50) {
            let ops = [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul];
            let op = *self.rng.pick(
                &ops[..if ty == T::PX || ty == T::FLOAT32 {
                    2
                } else {
                    3
                }],
            );
            StmtKind::AssignOp(op, place, value)
        } else {
            StmtKind::Assign(place, value)
        };
        let mut change = stmt(kind);
        change.span = self.span();
        change
    }

    fn variable(&mut self) -> Stmt {
        let ids = [
            self.vars.ints[0],
            self.vars.ints[1],
            self.vars.ints[2],
            self.vars.ints[2],
            self.vars.floats[0],
            self.vars.floats[1],
            self.vars.flag,
        ];
        let id = *self.rng.pick(&ids);
        let ty = self.f.get(id).ty;
        self.change(place(id, ty))
    }

    fn assign(&mut self, place: Place, value: Expr) -> Stmt {
        let mut change = stmt(StmtKind::Assign(place, value));
        change.span = self.span();
        change
    }

    fn stmt(&mut self, depth: u32) -> Stmt {
        let first = self.vars.lists[0];
        let kind = if self.is_about_one && self.rng.chance(75) {
            self.rng.below(17)
        } else {
            self.rng.below(24)
        };
        match kind {
            0..13 => {
                let list = if self.rng.chance(80) {
                    first
                } else {
                    self.vars.lists[1]
                };
                let types = [
                    T::INT,
                    T::FLOAT,
                    T::FLOAT,
                    T::BOOL,
                    T::STR,
                    T::FLOAT32,
                    T::PX,
                ];
                let count = if self.is_about_one { 3 } else { types.len() };
                let ty = *self.rng.pick(&types[..count]);
                let place = match self.field(ty).kind {
                    ExprKind::Field(of, number) if matches!(of.kind, ExprKind::Field(..)) => {
                        vec![PlaceStep::Field(4), PlaceStep::Field(number)]
                    }
                    ExprKind::Field(_, number) => vec![PlaceStep::Field(number)],
                    _ => unreachable!("a field"),
                };
                let index = PlaceStep::Index(self.index());
                self.change(Place {
                    root: PlaceRoot::Local(list),
                    path: std::iter::once(index).chain(place).collect(),
                    ty,
                })
            }
            13..16 => self.variable(),
            16 => {
                let value = self.of(T::FLOAT, 2);
                let (_, mut stmt) = self.f.bind("new", value);
                stmt.span = self.span();
                stmt
            }
            17 => {
                let value = self.local(first);
                let copy = self.vars.lists[2];
                self.assign(place(copy, value.ty), value)
            }
            18 => {
                let value = self.item();
                let one = self.vars.one;
                self.assign(place(one, value.ty), value)
            }
            19 => {
                let value = self.item();
                let place = Place {
                    root: PlaceRoot::Local(first),
                    path: vec![PlaceStep::Index(self.index())],
                    ty: self.item,
                };
                self.assign(place, value)
            }
            20 => {
                let (y, x) = (self.index(), self.index());
                self.change(Place {
                    root: PlaceRoot::Local(self.vars.grid),
                    path: vec![PlaceStep::Index(y), PlaceStep::Index(x)],
                    ty: T::INT,
                })
            }
            21 => {
                let value = self.item();
                let push = Place {
                    root: PlaceRoot::Local(first),
                    path: vec![],
                    ty: self.f.get(first).ty,
                };
                let call = ExprKind::CallMut(self.push, vec![], Box::new(push), vec![value]);
                let call = self.e(call, T::VOID);
                stmt(StmtKind::Expr(call))
            }
            22 if depth > 0 => {
                let cond = self.of(T::BOOL, 2);
                let then = self.steps(depth - 1);
                let then = ExprKind::If(Box::new(cond), Box::new(then), None);
                let then = self.e(then, T::VOID);
                stmt(StmtKind::Expr(then))
            }
            _ if depth > 0 => {
                let body = self.steps(depth - 1);
                let count = self.rng.below(4) as i128 + 1;
                let (start, end) = (self.int(0), self.int(count));
                let round = self.vars.rounds[2 - depth as usize];
                stmt(StmtKind::For {
                    pattern: Pattern::Bind(PatternVar::Local(round)),
                    iter: Iter::Range {
                        start,
                        end,
                        exclusive: true,
                    },
                    body,
                })
            }
            _ => self.variable(),
        }
    }

    fn steps(&mut self, depth: u32) -> Expr {
        let count = 2 + self.rng.below(6);
        let stmts = (0..count).map(|_| self.stmt(depth)).collect();
        make(ExprKind::Block(stmts, None), T::VOID)
    }
}

/// A function without parameters that ends with everything it has changed.
fn program(seed: u64) -> (Program, FuncId) {
    let mut b = Builder::new();
    let mut rng = Rng::new(seed);
    let inner = b.strukt("Inner", &[], &[("n", T::INT), ("x", T::FLOAT)]);
    let inner = b.struct_ty(inner);
    let types = [T::INT, T::FLOAT, T::BOOL, T::STR, inner, T::FLOAT32, T::PX];
    let fields: Vec<(&str, TyId)> = FIELDS.into_iter().zip(types).collect();
    let item = b.strukt("Item", &[], &fields);
    let item = b.struct_ty(item);
    let generic = b.param(0, "T");
    let list = b.list(generic);
    let at = b.intrinsic("list.at", &[("self", list), ("index", T::INT)], generic);
    b.generics(at, &["T"]);
    let push = b.intrinsic("list.push", &[("self", list), ("item", generic)], T::VOID);
    b.generics(push, &["T"]);
    b.program.funcs[push].inout_self = true;
    let ints = b.list(T::INT);
    let items = b.list(item);
    let row = b.list(ints);
    let parts = [
        items,
        items,
        items,
        row,
        item,
        T::INT,
        T::INT,
        T::INT,
        T::FLOAT,
        T::FLOAT,
        T::BOOL,
    ];
    let ret = b.tuple(&parts);
    let func = b.func("main", &[], ret, |f| {
        let new = |f: &mut Body<'_>, n: i32| {
            let inner = make(
                ExprKind::Struct(vec![builder::int(n * 3), builder::float(0.75)]),
                inner,
            );
            let small = make(ExprKind::Const(Const::Float(1.5)), T::FLOAT32);
            let parts = vec![
                builder::int(n),
                builder::float(f64::from(n) + 0.25),
                builder::boolean(n % 2 == 0),
                builder::string("name"),
                inner,
                small,
                builder::px(f64::from(n)),
            ];
            let _ = f;
            make(ExprKind::Struct(parts), item)
        };
        let mut stmts = Vec::new();
        let mut var = |f: &mut Body<'_>, name: &str, value: Expr| {
            let (id, stmt) = f.var(name, value);
            stmts.push(stmt);
            id
        };
        let some = (0..3).map(|n| new(f, n)).collect();
        let first = f.list(item, some);
        let first = var(f, "first", first);
        let some = (5..7).map(|n| new(f, n)).collect();
        let second = f.list(item, some);
        let second = var(f, "second", second);
        let copy = f.get(first);
        let third = var(f, "third", copy);
        let rows = (0..3)
            .map(|y| f.list(T::INT, (0..3).map(|x| builder::int(x + y * 3)).collect()))
            .collect();
        let grid = f.list(ints, rows);
        let grid = var(f, "grid", grid);
        let one = new(f, 9);
        let one = var(f, "one", one);
        let vars = Vars {
            lists: [first, second, third],
            grid,
            one,
            ints: [
                var(f, "i", builder::int(1)),
                var(f, "j", builder::int(2)),
                var(f, "k", builder::int(40)),
            ],
            floats: [
                var(f, "x", builder::float(0.1)),
                var(f, "y", builder::float(-2.0)),
            ],
            flag: var(f, "flag", builder::boolean(false)),
            rounds: [
                var(f, "round", builder::int(0)),
                var(f, "again", builder::int(1)),
            ],
        };
        let results = [
            first,
            second,
            third,
            grid,
            one,
            vars.ints[0],
            vars.ints[1],
            vars.ints[2],
            vars.floats[0],
            vars.floats[1],
            vars.flag,
        ];
        rng.next();
        let mut g = Gen {
            rng,
            f,
            at,
            push,
            item,
            inner,
            vars,
            spans: 100,
            is_about_one: seed.is_multiple_of(2),
        };
        let body = g.steps(2);
        stmts.push(stmt(StmtKind::Expr(body)));
        let results = results.iter().map(|id| f.get(*id)).collect();
        let end = f.tuple(results);
        builder::block(stmts, end)
    });
    (b.finish(), func)
}

fn check(seed: u64) -> Result<bool, String> {
    let (program, func) = program(seed);
    let wanted = Machine::new(&program, None).run(func, vec![]);
    let mut rt = runtime(&program);
    let chunk = rt.compiled(func).map_err(|trap| trap.to_string())?;
    if std::env::var("SHOW").is_ok() {
        println!("{:#?}\n{}", chunk.ops, print::program(&program));
    }
    let got = rt.call_chunk(chunk, None, &[], &mut [], &mut Outside::Nothing);
    compare("it", &wanted, &got)?;
    if let (Outcome::Value(wanted), Ok(got @ Value::Struct(_))) = (&wanted, &got) {
        assert_eq!(&value(wanted), got);
    }
    Ok(matches!(wanted, Outcome::Value(_)))
}

/// More with `SEEDS=100000 cargo test --release`.
#[test]
fn items_change_as_in_the_reference() {
    let number = |name, default| {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let (first, count): (u64, u64) = (number("FIRST_SEED", 1), number("SEEDS", 2000));
    let (mut failed, mut ended) = (0, 0);
    for seed in first..first + count {
        let result =
            std::panic::catch_unwind(|| check(seed)).unwrap_or_else(|_| Err("panicked".to_owned()));
        match result {
            Ok(has_ended) => ended += u64::from(has_ended),
            Err(message) => {
                failed += 1;
                println!("seed {seed}: {message}");
            }
        }
    }
    println!("{ended} of {count} programs ran to their end");
    assert_eq!(failed, 0, "of {count} programs");
}
