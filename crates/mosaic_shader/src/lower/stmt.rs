//! Statements.

use mosaic_base::Span;
use mosaic_ir::{Expr, IntTy, Iter, LocalId, Pattern, Stmt, StmtKind};

use super::body::{Body, Known, Val};
use super::expr::int;
use super::ops::not;
use crate::shape::Shape;

/// Loops that take together at most this many rounds, as far as that is known when translating, don't count them while they run. So the
/// compiler can still unroll them.
const FEW_ROUNDS: u32 = 1024;

impl<'a> Body<'a, '_> {
    pub fn stmt(&mut self, stmt: &'a Stmt) {
        let outer = self.span;
        if stmt.span != Span::default() {
            self.span = stmt.span;
        }
        match &stmt.kind {
            StmtKind::Let(local, value) => {
                let value = self.expr(value);
                self.set(*local, &value);
            }
            StmtKind::LetPattern(pattern, value, or_else) => {
                self.destructure(pattern, value, or_else.as_ref())
            }
            StmtKind::Assign(place, value) => self.assign(place, value),
            StmtKind::AssignOp(op, place, value) => self.assign_op(*op, place, value),
            StmtKind::Expr(value) => {
                // What can be noticed of it has been written.
                self.expr(value);
            }
            StmtKind::Return(value) => {
                let value = value.as_ref().map_or(Val::void(), |value| self.expr(value));
                self.leave(&value);
            }
            StmtKind::Break => {
                self.emit("break;");
                self.loops.left = true;
                self.dead = true;
            }
            StmtKind::Continue => {
                self.emit("continue;");
                self.dead = true;
            }
            StmtKind::While(cond, body) => {
                self.unsupported(
                    "`while`",
                    "A loop that never ends would hang the screen. `for i in 0..<100` with `break` says how often it runs at most.",
                );
                // For what else is wrong.
                self.apart(|s| (s.expr(cond), s.expr(body)));
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => match iter {
                Iter::Value(list) => self.for_each(pattern, list, body),
                Iter::Range {
                    start,
                    end,
                    exclusive,
                } => self.for_range(pattern, [start, end], *exclusive, body),
            },
            StmtKind::Defer(_) => {
                self.unsupported("`defer`", "Shaders have nothing that has to be put away.");
            }
            StmtKind::Expect(_) => {
                self.unsupported("`expect`", "It belongs to tests and specs.");
            }
        }
        self.span = outer;
    }

    /// `let local = value`
    fn set(&mut self, local: LocalId, value: &Val) {
        self.shapes[local] = Some(value.shape);
        self.data[local] = value.is_data;
        if value.is_there() && value.shape != Shape::Void {
            let name = self.name(local);
            self.declare(&name, value.shape, &value.text);
        }
    }

    fn destructure(&mut self, pattern: &'a Pattern, value: &'a Expr, or_else: Option<&'a Expr>) {
        let value = self.expr(value);
        let value = if value.varies {
            self.pin(value)
        } else {
            self.short(value)
        };
        if let Some(or_else) = or_else {
            let test = if value.is_there() {
                self.test(pattern, &value.text, value.shape)
            } else {
                String::new()
            };
            let (steps, ..) = self.apart(|s| s.expr(or_else));
            self.emit(&format!("if {} {{", not(&test)));
            if !self.dead {
                self.out += &steps;
            }
            self.emit("}");
        }
        self.bind(pattern, &value);
    }

    /// Writes a loop. `count` is its number of rounds, if known, `header` what is in the parentheses after `for`, and `last` gives the variables
    /// in it the values of the last round.
    fn repeat(
        &mut self,
        header: &str,
        count: Option<u32>,
        last: &str,
        body: impl FnOnce(&mut Self),
    ) {
        let before = std::mem::take(&mut self.loops);
        let (steps, ..) = self.apart(body);
        let inside = std::mem::replace(&mut self.loops, before);
        let all = count.and_then(|count| count.checked_mul(inside.rounds.saturating_add(1)));
        self.loops.vary |= inside.vary || inside.left || count.is_none();
        self.emit(&format!("for ({header}) {{"));
        match all {
            Some(all) if all <= FEW_ROUNDS && !inside.vary => {
                self.loops.rounds = self.loops.rounds.saturating_add(all);
            }
            _ => {
                self.loops.rounds = self.loops.rounds.saturating_add(inside.rounds);
                let site = self.site(None);
                // The compiler for Vulkan in NVIDIA's driver 580.159.04 ends its process with SIGILL if a loop can end at the last 2 to 4 bits
                // of something that the loop around it counts, as in `for j in 0..<(i & 3)`. So that loop has a way through a round that goes to
                // the last number and skips the rest: then nothing in it grows by the same number in every round.
                let end = if inside.vary {
                    format!("{last} continue;")
                } else {
                    "break;".into()
                };
                self.emit(&format!("if (!mo_round(RUN, {site})) {{ {end} }}"));
            }
        }
        if !self.dead {
            self.out += &steps;
        }
        self.emit("}");
    }

    fn for_each(&mut self, pattern: &'a Pattern, list: &'a Expr, body: &'a Expr) {
        let list = self.expr(list);
        // The loop goes through what the list is now.
        let list = if list.varies {
            self.pin(list)
        } else {
            self.short(list)
        };
        if let Shape::Buffer(number) = list.shape {
            let k = self.temp();
            let header = format!("int {k} = 0; {k} < int(run.mo_n{number}); {k}++");
            let last = format!("{k} = int(run.mo_n{number}) - 1;");
            self.repeat(&header, None, &last, |s| {
                let item = s.item(list, &Val::new(k, Shape::Int(IntTy::I32)));
                s.bind(pattern, &item);
                s.expr(body);
            });
            return;
        }
        let Some((item, count)) = self.cx.shapes.as_list(list.shape) else {
            self.apart(|s| {
                s.bind(pattern, &Val::error());
                s.expr(body);
            });
            return;
        };
        let k = self.temp();
        let header = format!("int {k} = 0; {k} < {count}; {k}++");
        let last = format!("{k} = {};", count.saturating_sub(1));
        self.repeat(&header, Some(count), &last, |s| {
            let item = Val {
                is_data: list.is_data,
                ..Val::new(format!("{}.at[{k}]", list.text), item)
            };
            s.bind(pattern, &item);
            s.expr(body);
        });
    }

    fn for_range(
        &mut self,
        pattern: &'a Pattern,
        ends: [&'a Expr; 2],
        exclusive: bool,
        body: &'a Expr,
    ) {
        let mut values = self.operands(&ends).into_iter();
        let [start, end] = [(); 2].map(|()| values.next().expect("one for each"));
        let Shape::Int(ty) = start.shape else {
            self.apart(|s| {
                s.bind(pattern, &start);
                s.expr(body);
            });
            return;
        };
        let k = self.temp();
        let kind = self.cx.shapes.name(start.shape).to_owned();
        let item = Val::new(k.clone(), start.shape);
        if let (Some(Known::Int(first)), Some(Known::Int(last))) = (start.known, end.known) {
            let past = if exclusive { last } else { last + 1 };
            let most = if ty == IntTy::U32 {
                i64::from(u32::MAX)
            } else {
                i64::from(i32::MAX)
            };
            if past <= most {
                let header = format!(
                    "{kind} {k} = {}; {k} < {}; {k}++",
                    start.text,
                    int(past, ty).text
                );
                let count = u32::try_from((past - first).max(0)).ok();
                let last = format!("{k} = {};", int((past - 1).max(first), ty).text);
                self.repeat(&header, count, &last, |s| {
                    s.bind(pattern, &item);
                    s.expr(body);
                });
                return;
            }
        }
        // They are computed once, before the first round.
        let end = self.pin(end);
        if exclusive {
            let header = format!("{kind} {k} = {}; {k} < {}; {k}++", start.text, end.text);
            let last = format!("{k} = {} - {};", end.text, int(1, ty).text);
            self.repeat(&header, None, &last, |s| {
                s.bind(pattern, &item);
                s.expr(body);
            });
            return;
        }
        // After the greatest `int` comes nothing, so the last round has to be known before the next number.
        let start = self.pin(start);
        let more = self.temp();
        self.declare(
            &more,
            Shape::Bool,
            &format!("({} <= {})", start.text, end.text),
        );
        let one = int(1, IntTy::U32).text;
        let header = format!(
            "{kind} {k} = {}; {more}; {k} = {kind}(uint({k}) + {one})",
            start.text
        );
        let last = format!("{k} = {}; {more} = false;", end.text);
        self.repeat(&header, None, &last, |s| {
            s.emit(&format!("{more} = ({k} < {});", end.text));
            s.bind(pattern, &item);
            s.expr(body);
        });
    }
}
