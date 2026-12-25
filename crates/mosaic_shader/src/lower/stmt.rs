//! Statements.

use mosaic_base::Span;
use mosaic_ir::{Expr, IntTy, Iter, LocalId, Pattern, Stmt, StmtKind};

use super::body::{Body, Known, Val, added};
use super::expr::int;
use super::ops::not;
use crate::shape::Shape;

/// A loop that takes at most this many rounds, with those of all loops in it, only adds them to the count. So compilers can still unroll it.
/// After about as many, something compares the count with the limit.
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
                self.loops.doubts += 1;
                self.dead = true;
            }
            StmtKind::Continue => {
                self.emit("continue;");
                self.loops.doubts += 1;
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
        if !self.locals[local].mutable {
            self.known[local] = value.known;
        }
        self.data[local] = value.is_data;
        if value.is_there() && value.shape != Shape::Void {
            let name = self.name(local);
            self.declare(&name, value);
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

    /// Counts rounds that take place now: at the start of what is around them if they always do, and here otherwise.
    pub fn count(&mut self, rounds: u32) {
        if self.loops.doubts == 0 && !self.dead {
            self.loops.always = self.loops.always.saturating_add(rounds);
        } else if rounds > 0 {
            self.emit(added(rounds).trim_end());
        }
    }

    /// Whether the run has stopped, also because its loops have taken too many rounds by now.
    pub fn look(&mut self) -> String {
        let site = self.site(None);
        format!("mo_too_long(RUN, {site})")
    }

    /// Up to so many rounds come next that are only counted. The function ends before them if there were too many already, but it doesn't look
    /// at that more often than it has to.
    pub fn go_on(&mut self, rounds: u32) {
        let mut unseen = self.loops.unseen.saturating_add(rounds);
        if self.cx.counts && self.loops.unseen > 0 && unseen > FEW_ROUNDS {
            let look = self.look();
            let (leave, ..) = self.apart(Self::leave_stopped);
            self.emit(&format!("if ({look}) {{\n{leave}}}"));
            unseen = rounds;
        }
        self.loops.unseen = unseen;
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
        self.last_loop = Some(self.span);
        let (steps, _, inside) = self.apart(|s| {
            let around = std::mem::take(&mut s.loops);
            body(s);
            std::mem::replace(&mut s.loops, around)
        });
        let all = |inside: u32| {
            count.map_or(u32::MAX, |count| {
                count.saturating_mul(inside.saturating_add(1))
            })
        };
        self.loops.most = self.loops.most.saturating_add(all(inside.most));
        let unseen = all(inside.unseen);
        // What every round adds.
        let mut each = if self.cx.counts {
            inside.always.saturating_add(1)
        } else {
            0
        };
        let mut look = String::new();
        if inside.vary || (self.cx.counts && unseen > FEW_ROUNDS) {
            let site = self.site(None);
            // The compiler for Vulkan in NVIDIA's driver 580.159.04 ends its process with SIGILL if a loop can end at the last 2 to 4 bits
            // of something that the loop around it counts, as in `for j in 0..<(i & 3)`. So that loop has a way through a round that goes to
            // the last number and skips the rest: then nothing in it grows by the same number in every round.
            let end = if inside.vary {
                format!("{last} continue;")
            } else {
                "break;".into()
            };
            look = format!("if (!mo_round(RUN, {site})) {{ {end} }}\n");
            each = each.saturating_sub(1);
            self.loops.unseen = self.loops.unseen.max(inside.unseen);
        } else if self.cx.counts {
            self.go_on(unseen);
            if !inside.left {
                self.count(all(inside.always));
                each = 0;
            }
        }
        self.emit(&format!("for ({header}) {{"));
        if !self.dead {
            self.out += &look;
            if each > 0 {
                self.out += &added(each);
            }
            self.out += &steps;
        }
        self.emit("}");
        self.loops.vary |= inside.vary || inside.left || count.is_none();
        // It may also have ended the function.
        self.loops.doubts += u32::from(inside.vary || inside.left);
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
        let first = format!("({} <= {})", start.text, end.text);
        self.declare(&more, &Val::new(first, Shape::Bool));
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
