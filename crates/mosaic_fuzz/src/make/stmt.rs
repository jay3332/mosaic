//! Statements.

use super::expr::boxed;
use super::lent::part_count;
use super::own::{Own, own};
use super::{Gen, Local};
use crate::ast::*;
use crate::value::Value;

impl Gen {
    /// `let` with a new name, or with a tuple of them.
    pub(crate) fn let_stmt(&mut self, d: u32) -> Stmt {
        let ty = if !self.open_types.is_empty() && self.chance(50) {
            self.open_type()
        } else {
            self.near_type(2)
        };
        self.let_of(&ty, d)
    }

    pub(crate) fn let_of(&mut self, ty: &Type, d: u32) -> Stmt {
        let ty = ty.clone();
        let value = self.expr(&ty, d);
        let mutable = self.chance(35);
        let written = !matches!(own(&value), Own::Fixed | Own::Flexible(true)) || self.chance(25);
        let written = written.then(|| ty.clone());
        let pat = match &ty {
            Type::Tuple(parts) if self.chance(35) => Pat::Tuple(
                parts
                    .iter()
                    .map(|t| {
                        if self.chance(15) {
                            return Pat::Any;
                        }
                        let id = self.name();
                        self.bind(id, t.clone(), mutable);
                        Pat::Name(id)
                    })
                    .collect(),
            ),
            _ => {
                let id = self.name();
                self.bind(id, ty, mutable);
                Pat::Name(id)
            }
        };
        Stmt::Let {
            mutable,
            pat,
            ty: written,
            value,
            other: None,
        }
    }

    /// A block of statements, with names of its own.
    pub(crate) fn stmts(&mut self, count: usize, d: u32) -> Block {
        self.scoped(|g| (0..count).flat_map(|_| g.stmt(d)).collect())
    }

    /// One statement, or a few that belong together, or none if there is nothing to do.
    pub(crate) fn stmt(&mut self, d: u32) -> Vec<Stmt> {
        let names = self.scopes.last().map_or(0, Vec::len);
        let stmts = self.some_stmt(d);
        if stmts.is_empty() {
            self.scopes.last_mut().expect("a block").truncate(names);
        }
        stmts
    }

    fn some_stmt(&mut self, d: u32) -> Vec<Stmt> {
        let has = self.has;
        let n = |b: bool, w: u32| u32::from(b) * w;
        let inner = d.saturating_sub(1);
        let way = self.rng.weighted([
            16,
            10,
            8,
            n(self.effects, 14),
            6,
            n(has.matches, 4),
            n(self.loops < 2, 5),
            n(self.loops < 2, 3),
            n(self.effects && has.defers, 3),
            n(self.effects && self.trace.is_some(), 5),
            n(has.structs || has.enums, 4),
            n(self.loops > 0 || self.result.is_some(), 3),
            n(
                self.effects && self.around.is_some() && self.lambdas == 0,
                10,
            ),
            n(has.lent && !self.lending.is_empty() && self.lambdas == 0, 9),
            n(!self.open_funcs.is_empty(), 14),
            n(!self.families.is_empty() && self.lambdas == 0, 5),
            n(self.lambdas == 0, 4),
        ]);
        match way {
            1 => self.assign(d).into_iter().collect(),
            2 => self.mutate(d).into_iter().collect(),
            3 => vec![self.print_stmt(d)],
            4 => {
                let choice = self.scoped(|g| {
                    let conds = g.conds(d);
                    let count = g.rng.below(3) + 1;
                    let then = g.stmts(count, inner);
                    let names = g.scopes.pop().expect("a block");
                    let count = g.rng.below(2) + 1;
                    let other = g.chance(45).then(|| g.stmts(count, inner));
                    g.scopes.push(names);
                    If { conds, then, other }
                });
                vec![self.choice(choice)]
            }
            5 => {
                let on = self.near_type(2);
                let value = self.alone_of(&on, d);
                let arms = self.arms(&value, &on, inner, &mut |g, d| {
                    let count = g.rng.below(2) + 1;
                    g.stmts(count, d)
                });
                let e = Expr::new(Kind::Match(Box::new(Match { on: value, arms })), Type::Void);
                vec![Stmt::Expr(e)]
            }
            6 => vec![self.for_stmt(d)],
            7 => self.while_stmt(d),
            8 => {
                let saved = (std::mem::take(&mut self.loops), self.result.take());
                // Code after `defer` can't wait, also where the code around it can.
                let around = self.around.clone();
                if let Some(around) = &mut self.around {
                    (around.is_async, around.may_spawn) = (false, false);
                    if around.mount == Some(self.scopes.len()) {
                        around.events.clear();
                    }
                }
                let count = self.rng.below(2) + 1;
                let block = self.stmts(count, inner);
                (self.loops, self.result) = saved;
                self.around = around;
                vec![Stmt::Defer(block)]
            }
            9 => {
                let trace = self.trace.expect("there is one");
                let text = self.expr(&Type::Str, inner);
                vec![Stmt::Expr(self.trace_call(
                    trace,
                    trace.note,
                    vec![text],
                    Type::Void,
                ))]
            }
            10 => self.mutate_own(d).into_iter().collect(),
            11 => self.leave(d).into_iter().collect(),
            12 => self.part_stmt(d),
            13 => self.lend(d),
            14 => self.use_open(d).into_iter().collect(),
            15 => self.mutate_by_trait(d).into_iter().collect(),
            16 => self.entry(d),
            _ => vec![self.let_stmt(d)],
        }
    }

    /// An `if` whose value nobody needs.
    fn choice(&mut self, choice: If) -> Stmt {
        Stmt::Expr(Expr::new(Kind::If(Box::new(choice)), Type::Void))
    }

    /// Something that leaves the loop or function, if a condition holds.
    fn leave(&mut self, d: u32) -> Option<Stmt> {
        let inner = d.saturating_sub(1);
        if self.has.optionals && self.chance(45) {
            // `let x = e else { … }`
            let ty = self.near_type(1);
            let (on, mut binds) = (ty.clone().optional(), Vec::new());
            let value = self.alone_of(&on, d);
            let mut pat = self.pat(&ty, 1, super::expr::At::Opened, &mut Some(&mut binds));
            if matches!(pat, Pat::Any) {
                // `_` also stands for `none`.
                pat = self.name_pat(&ty, &mut binds);
            }
            let other = self.scoped(|g| {
                let mut block = if g.effects && g.chance(40) {
                    vec![g.print_stmt(inner)]
                } else {
                    Vec::new()
                };
                block.push(g.leaving(inner));
                block
            });
            for local in &mut binds {
                local.is_var = false;
            }
            self.scopes.last_mut().expect("a block").extend(binds);
            return Some(Stmt::Let {
                mutable: false,
                pat,
                ty: None,
                value,
                other: Some(other),
            });
        }
        let cond = Cond::Test(self.expr(&Type::Bool, d));
        let then = self.scoped(|g| {
            let mut block = if g.effects && g.chance(40) {
                vec![g.print_stmt(inner)]
            } else {
                Vec::new()
            };
            block.push(g.leaving(inner));
            block
        });
        Some(self.choice(If {
            conds: vec![cond],
            then,
            other: None,
        }))
    }

    fn leaving(&mut self, d: u32) -> Stmt {
        if self.loops > 0 && (self.result.is_none() || self.chance(65)) {
            return if self.chance(50) {
                Stmt::Break
            } else {
                Stmt::Continue
            };
        }
        match self.result.clone() {
            None | Some(Type::Void) => Stmt::Return(None),
            Some(ty) => Stmt::Return(Some(self.expr(&ty, d))),
        }
    }

    /// Prints a value in a way that shows everything in it.
    pub(crate) fn print_stmt(&mut self, d: u32) -> Stmt {
        if self.chance(30) {
            let e = self.interpolation(d);
            return Stmt::Print(e);
        }
        let ty = self.matching_open(|g, t| g.is_describable(t) || g.is_codable(t));
        let value = self.alone_of(&ty, d);
        Stmt::Print(self.shown(value))
    }

    /// The text of a value.
    pub(crate) fn shown(&mut self, value: Expr) -> Expr {
        if self.is_describable(&value.ty) {
            return Expr::new(Kind::Interpolation(vec![Piece::Value(value)]), Type::Str);
        }
        self.static_call(None, "json.encode", vec![value], Type::Str)
    }

    fn for_stmt(&mut self, d: u32) -> Stmt {
        let inner = d.saturating_sub(1);
        let fixed = self.fixed_lists();
        let (over, item) = if self.chance(45) {
            let low = self.rng.range(-2, 3);
            let high = low + self.rng.range(-1, 5);
            let range = Kind::Range(
                boxed(Expr::int(low)),
                boxed(Expr::int(high)),
                self.chance(60),
            );
            (Expr::new(range, INT.list()), INT)
        } else if !fixed.is_empty() && self.chance(20) {
            let (ty, item) = self.rng.pick(&fixed).clone();
            (self.fixed_of(&ty, d), item)
        } else {
            let ty = self.matching_type(|_, t| {
                matches!(t, Type::List(_) | Type::Set(_) | Type::Map(..) | Type::Str)
            });
            let ty = if ty == INT { INT.list() } else { ty };
            let item = match &ty {
                Type::List(t) | Type::Set(t) => (**t).clone(),
                Type::Map(k, v) => Type::Tuple(vec![(**k).clone(), (**v).clone()]),
                _ => Type::Char,
            };
            let over = self.alone_of(&ty, d);
            // A loop over a text goes over its characters.
            if ty == Type::Str {
                (self.lib(over, "chars", Vec::new(), Type::Char.list()), item)
            } else {
                (over, item)
            }
        };
        self.loops += 1;
        let stmt = self.scoped(|g| {
            let pat = match &item {
                Type::Tuple(parts) if g.chance(60) => Pat::Tuple(
                    parts
                        .iter()
                        .map(|t| {
                            let id = g.name();
                            g.bind(id, t.clone(), false);
                            Pat::Name(id)
                        })
                        .collect(),
                ),
                _ => {
                    let id = g.name();
                    g.bind(id, item, false);
                    Pat::Name(id)
                }
            };
            let count = g.rng.below(3) + 1;
            Stmt::For(pat, over, g.stmts(count, inner))
        });
        self.loops -= 1;
        stmt
    }

    /// A loop with a counter, which nothing else changes.
    fn while_stmt(&mut self, d: u32) -> Vec<Stmt> {
        let inner = d.saturating_sub(1);
        let i = self.name();
        let start = Stmt::Let {
            mutable: true,
            pat: Pat::Name(i),
            ty: None,
            value: Expr::int(0),
            other: None,
        };
        let place = Place {
            root: Root::Local(i),
            path: Vec::new(),
            ty: INT,
        };
        let next = Stmt::Assign(place, Some(Op::Add), Expr::int(1));
        let times = Expr::int(self.rng.range(1, 5));
        let is_open = self.chance(25);
        self.loops += 1;
        let body = self.scoped(|g| {
            let mut block = vec![next];
            if is_open {
                let cond = Cond::Test(Expr::binary(Op::Gt, Expr::var(i, INT), times.clone()));
                block.push(g.choice(If {
                    conds: vec![cond],
                    then: vec![Stmt::Break],
                    other: None,
                }));
            }
            if g.chance(60) {
                // A copy, so that the counter itself stays out of lambdas.
                let copy = g.name();
                g.bind(copy, INT, false);
                block.push(Stmt::Let {
                    mutable: false,
                    pat: Pat::Name(copy),
                    ty: None,
                    value: Expr::var(i, INT),
                    other: None,
                });
            }
            let count = g.rng.below(3) + 1;
            block.extend((0..count).flat_map(|_| g.stmt(inner)).collect::<Vec<_>>());
            block
        });
        self.loops -= 1;
        let cond = if is_open {
            Expr::lit(Value::Bool(true), Type::Bool)
        } else {
            Expr::binary(Op::Lt, Expr::var(i, INT), times)
        };
        vec![start, Stmt::While(vec![Cond::Test(cond)], body)]
    }

    /// Variables that can be changed here.
    pub(super) fn variables(&self) -> Vec<Local> {
        self.locals()
            .filter(|l| l.is_var && self.lambdas == 0 && (self.effects || !l.is_member))
            .cloned()
            .collect()
    }

    /// A way from a variable to a part of it.
    pub(super) fn place(
        &mut self,
        d: u32,
        test: &dyn Fn(&Self, &Type) -> bool,
        entries: bool,
    ) -> Option<Place> {
        let all = self.variables();
        if all.is_empty() {
            return None;
        }
        for _ in 0..8 {
            let local = self.rng.pick(&all).clone();
            let root = if local.is_member {
                Root::State(local.id)
            } else {
                Root::Local(local.id)
            };
            let (mut path, mut ty) = (Vec::new(), local.ty);
            for _ in 0..4 {
                if test(self, &ty) && self.chance(60) {
                    return Some(Place { root, path, ty });
                }
                ty = match ty.clone() {
                    Type::Tuple(parts) => {
                        let at = self.rng.below(parts.len());
                        path.push(Step::Part(at));
                        parts[at].clone()
                    }
                    Type::Named(def, _) if let Some((item, count)) = self.fixed_list_of(def) => {
                        path.push(Step::Index(self.position_in(count, d)));
                        item
                    }
                    Type::Named(def, args) => {
                        let of = &self.p.types[def];
                        let Shape::Struct(fields) = &of.shape else {
                            break;
                        };
                        if fields.is_empty() {
                            break;
                        }
                        let given: Vec<_> = of.params.iter().copied().zip(args).collect();
                        let types: Vec<Type> = (fields.iter())
                            .map(|f| self.p.filled(&f.ty, &given))
                            .collect();
                        let at = self.rng.below(types.len());
                        path.push(Step::Field(def, at));
                        types[at].clone()
                    }
                    Type::List(_)
                        if self.has.parts && !ends_with_part(&path) && self.chance(15) =>
                    {
                        let (range, _) = self.part_range();
                        path.push(Step::Index(range));
                        ty
                    }
                    Type::List(item) => {
                        let at = if self.chance(80) {
                            Expr::int(self.rng.range(0, 1))
                        } else {
                            self.expr(&INT, d.min(1))
                        };
                        path.push(Step::Index(at));
                        (*item).clone()
                    }
                    Type::Map(key, value) if entries && test(self, &value) => {
                        let at = self.expr(&key, d.min(1));
                        path.push(Step::Index(at));
                        return Some(Place {
                            root,
                            path,
                            ty: (*value).clone(),
                        });
                    }
                    _ => break,
                };
            }
            if test(self, &ty) {
                return Some(Place { root, path, ty });
            }
        }
        None
    }

    fn assign(&mut self, d: u32) -> Option<Stmt> {
        if self.chance(45)
            && let Some(place) = self.place(
                d,
                &|_, t| matches!(t, Type::Int(_) | Type::Float | Type::Str | Type::Dim(_)),
                false,
            )
        {
            let ty = place.ty.clone();
            let op = match ty {
                Type::Str => Op::Add,
                Type::Dim(_) => *self.rng.pick(&[Op::Add, Op::Sub]),
                _ => *self.rng.pick(&[Op::Add, Op::Sub, Op::Mul, Op::Add]),
            };
            let value = self.expr(&ty, d);
            let value = if own(&value) == Own::Not {
                self.keep(value)
            } else {
                value
            };
            return Some(Stmt::Assign(place, Some(op), value));
        }
        let place = self.place(d, &|_, _| true, true)?;
        let ty = place.ty.clone();
        let value = match (part_count(&place), &ty) {
            // Another count stops the program.
            (Some(count), Type::List(item)) if self.chance(85) => {
                let items = (0..count).map(|_| self.expr(item, d)).collect();
                Expr::new(Kind::List(items), ty)
            }
            _ => self.expr(&ty, d),
        };
        Some(Stmt::Assign(place, None, value))
    }

    fn mutate(&mut self, d: u32) -> Option<Stmt> {
        let on = self.place(
            d,
            &|_, t| matches!(t, Type::List(_) | Type::Set(_) | Type::Map(..)),
            false,
        )?;
        let arg = |label, value| LibArg { label, value };
        // Most functions change the count, and then the program stops for a part.
        let is_part = part_count(&on).is_some() && self.chance(85);
        let way = if is_part { 9 } else { self.rng.below(10) };
        let (name, args, result) = match on.ty.clone() {
            Type::List(item) => match way {
                0..4 => ("push", vec![arg(None, self.expr(&item, d))], None),
                4 => {
                    let value = self.expr(&item, d);
                    (
                        "insert",
                        vec![
                            arg(None, value),
                            arg(Some("at"), Expr::int(self.rng.range(0, 1))),
                        ],
                        None,
                    )
                }
                5 => (
                    "remove",
                    vec![arg(Some("at"), Expr::int(0))],
                    Some((*item).clone()),
                ),
                6 => ("pop", Vec::new(), Some((*item).clone().optional())),
                7 => ("append", vec![arg(None, self.expr(&on.ty, d))], None),
                8 if self.has.lambdas => {
                    let test = self.lambda(&[(*item).clone()], &Type::Bool, d, false);
                    ("remove_where", vec![arg(None, test)], None)
                }
                9 if self.has.lambdas && !is_part && !matches!(*item, Type::Optional(_)) => {
                    let before = (*item).clone().optional();
                    let value = self.expr(&item, d);
                    let before = self.expr(&before, d);
                    let by = self.lambda(&[(*item).clone()], &INT, d.min(1), false);
                    let by = self.with_types(by);
                    let args = vec![
                        arg(None, value),
                        arg(Some("before"), before),
                        arg(Some("by"), by),
                    ];
                    ("place", args, None)
                }
                _ => {
                    let args = vec![
                        arg(None, Expr::int(0)),
                        arg(None, Expr::int(self.rng.range(0, 1))),
                    ];
                    ("swap", args, None)
                }
            },
            Type::Set(item) => {
                let value = self.expr(&item, d);
                match self.rng.below(3) {
                    0 => ("insert", vec![arg(None, value)], Some(Type::Bool)),
                    1 => ("remove", vec![arg(None, value)], Some(Type::Bool)),
                    _ => ("toggle", vec![arg(None, value)], None),
                }
            }
            Type::Map(key, value) => (
                "remove",
                vec![arg(None, self.expr(&key, d))],
                Some((*value).clone().optional()),
            ),
            _ => return None,
        };
        let into = result
            .filter(|_| self.chance(50))
            .map(|ty| (self.name(), ty));
        if let Some((id, ty)) = &into {
            self.bind(*id, ty.clone(), false);
        }
        Some(Stmt::Mutate {
            on,
            name,
            args,
            into,
        })
    }

    fn mutate_own(&mut self, d: u32) -> Option<Stmt> {
        let funcs: Vec<(usize, usize)> = (self.p.funcs.iter().enumerate())
            .filter_map(|(i, f)| match f.owner {
                Owner::Type(def)
                    if f.mode == Mode::Mutating && self.p.types[def].members.contains(&i) =>
                {
                    Some((i, def))
                }
                _ => None,
            })
            .collect();
        if funcs.is_empty() {
            return None;
        }
        let (func, def) = *self.rng.pick(&funcs);
        let on = self.place(
            d,
            &|_, t| matches!(t, Type::Named(of, _) if *of == def),
            false,
        )?;
        let Type::Named(_, types) = &on.ty else {
            return None;
        };
        let given: Vec<_> = self.p.types[def]
            .params
            .iter()
            .copied()
            .zip(types.iter().cloned())
            .collect();
        let params = self.p.funcs[func].params.clone();
        let open: Vec<Field> = (params.iter().cloned())
            .map(|field| Field {
                ty: self.p.filled(&field.ty, &given),
                ..field
            })
            .collect();
        let places = self.lent_places(&open, &[], &mut Vec::new(), true, Some(&on), d)?;
        let mut args = self.args_around(places, &params, &given, false, d);
        self.arrange(&mut args, &params);
        let result = self.p.filled(&self.p.funcs[func].result, &given);
        let into = (result != Type::Void && self.chance(60)).then(|| (self.name(), result));
        if let Some((id, ty)) = &into {
            self.bind(*id, ty.clone(), false);
        }
        Some(Stmt::MutateOwn {
            on,
            func,
            args,
            into,
        })
    }
}

/// Whether a path ends with a part of a list.
fn ends_with_part(path: &[Step]) -> bool {
    matches!(path.last(), Some(Step::Index(e)) if matches!(e.kind, Kind::Range(..)))
}
