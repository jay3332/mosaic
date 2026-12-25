//! Keeps fields of an item in registers while statements that follow each other use them, as in
//!
//! ```text
//! bodies[i].speed -= bodies[i].at * 0.01
//! bodies[i].at += bodies[i].speed * 0.01
//! ```
//!
//! They are read once before the first statement, and written once after the last. Nobody can tell: the statements only compute with numbers.
//! If one of them stops the program, nothing sees the list again. The one thing to take care of is which stop comes first: the item is looked
//! up at the beginning, so nothing that can stop comes before its first use.

use mosaic_base::Span;
use mosaic_ir::{
    BinaryOp, Const, Conversion, Expr, ExprKind, FuncBody, LocalId, Place, PlaceRoot, PlaceStep,
    Stmt, StmtKind, UnaryOp, intrinsics::normalized,
};

use super::Compiler;
use crate::code::{Class, N, Op, Repr, V};

/// An item of a list in a variable.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Item {
    list: LocalId,
    index: Index,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Index {
    Local(LocalId),
    Const(i32),
}

#[derive(Clone, Copy)]
struct Field {
    number: u8,
    class: Class,
    /// It is read before anything is written to it.
    is_needed: bool,
    is_changed: bool,
}

/// Statements that work on one item.
#[derive(Clone)]
struct Run {
    item: Item,
    fields: Vec<Field>,
    /// How often they are used.
    uses: usize,
    /// Where the item is used first.
    span: Option<Span>,
    /// That is for reading a field.
    is_checked: bool,
}

/// The fields that have a register now.
pub(super) struct Lifted {
    item: Item,
    fields: Vec<(u8, N)>,
}

impl Run {
    /// Notes a use of a field.
    fn uses(&mut self, number: u8, class: Class, is_change: bool, span: Span) {
        if self.span.is_none() {
            self.span = Some(span);
            self.is_checked = !is_change;
        }
        self.uses += 1;
        match self.fields.iter_mut().find(|f| f.number == number) {
            Some(field) => field.is_changed |= is_change,
            None => self.fields.push(Field {
                number,
                class,
                is_needed: !is_change,
                is_changed: is_change,
            }),
        }
    }

    /// Whether it pays off.
    fn is_worth_it(&self) -> bool {
        let needed = self.fields.iter().filter(|f| f.is_needed).count();
        let changed = self.fields.iter().filter(|f| f.is_changed).count();
        self.uses > needed + changed || needed > 1 || changed > 1
    }
}

/// Fields in pairs of the same kind, as far as possible.
fn pairs(mut fields: Vec<Field>) -> Vec<(Field, Option<Field>)> {
    let mut pairs = Vec::new();
    while !fields.is_empty() {
        let first = fields.remove(0);
        let other = fields.iter().position(|f| f.class == first.class);
        pairs.push((first, other.map(|at| fields.remove(at))));
    }
    pairs
}

impl<'p> Compiler<'p> {
    /// Compiles the first few statements together if they work on one item. Says how many, or 0.
    pub(super) fn on_one_item(&mut self, stmts: &'p [Stmt]) -> usize {
        let Some(item) = stmts.first().and_then(|stmt| self.item_of(stmt)) else {
            return 0;
        };
        let mut run = Run {
            item,
            fields: Vec::new(),
            uses: 0,
            span: None,
            is_checked: false,
        };
        let mut count = 0;
        for stmt in stmts {
            let mut longer = run.clone();
            if !self.joins(stmt, &mut longer) {
                break;
            }
            run = longer;
            count += 1;
        }
        if count == 0 || !run.is_worth_it() {
            return 0;
        }
        self.lift(&stmts[..count], &run);
        count
    }

    fn lift(&mut self, stmts: &'p [Stmt], run: &Run) {
        let mark = self.top;
        let outer = self.span;
        let span = run.span.unwrap_or(outer);
        let list = self.registers[run.item.list];
        let list = self.value(list);
        let i = match run.item.index {
            Index::Local(local) => {
                let register = self.registers[local];
                self.number(register)
            }
            Index::Const(k) => {
                let d = self.new_number();
                self.emit(Op::Int { d, k });
                d
            }
        };
        let fields: Vec<(u8, N)> = run
            .fields
            .iter()
            .map(|field| (field.number, self.new_number()))
            .collect();
        let lifted = Lifted {
            item: run.item,
            fields,
        };
        self.span = span;
        self.read_fields(&lifted, run, list, i);
        self.span = outer;
        self.lifted = Some(lifted);
        for stmt in stmts {
            self.stmt(stmt);
        }
        if let Some(lifted) = self.lifted.take() {
            self.span = span;
            self.write_fields(&lifted, run, list, i);
            self.span = outer;
        }
        self.top = mark;
    }

    fn read_fields(&mut self, lifted: &Lifted, run: &Run, list: V, i: N) {
        let needed = run.fields.iter().filter(|f| f.is_needed);
        for (first, second) in pairs(needed.copied().collect()) {
            let d = lifted.register(first.number);
            self.emit(match second {
                Some(second) => Op::ItemFieldsN {
                    d,
                    e: lifted.register(second.number),
                    list,
                    i,
                    fields: [first.number, second.number],
                },
                None => Op::ItemFieldN {
                    d,
                    list,
                    i,
                    field: first.number.into(),
                },
            });
        }
    }

    fn write_fields(&mut self, lifted: &Lifted, run: &Run, list: V, i: N) {
        let changed = run.fields.iter().filter(|f| f.is_changed);
        for (first, second) in pairs(changed.copied().collect()) {
            let (s, class) = (lifted.register(first.number), first.class);
            self.emit(match second {
                Some(second) => Op::SetItemFieldsN {
                    list,
                    i,
                    fields: [first.number, second.number],
                    s,
                    t: lifted.register(second.number),
                    class,
                },
                None => Op::SetItemFieldN {
                    list,
                    i,
                    field: first.number.into(),
                    s,
                    class,
                },
            });
        }
    }

    /// The register that has a field at the moment.
    pub(super) fn lifted_field(&self, of: &Expr, field: u32) -> Option<N> {
        let lifted = self.lifted.as_ref()?;
        (self.item(of)? == lifted.item).then(|| lifted.register(field as u8))
    }

    /// The same for a place.
    pub(super) fn lifted_place(&self, place: &Place) -> Option<N> {
        let lifted = self.lifted.as_ref()?;
        let (item, field) = self.field_place(place)?;
        (item == lifted.item).then(|| lifted.register(field))
    }

    /// Whether a register has a field at the moment, so that it is needed after the next instruction.
    pub(super) fn is_lifted(&self, register: N) -> bool {
        let mut fields = self.lifted.iter().flat_map(|lifted| &lifted.fields);
        fields.any(|(_, field)| *field == register)
    }

    // Which statements

    /// The item that a statement changes, or uses first.
    fn item_of(&self, stmt: &Stmt) -> Option<Item> {
        match &stmt.kind {
            StmtKind::Assign(place, value) | StmtKind::AssignOp(_, place, value) => {
                match self.field_place(place) {
                    Some((item, _)) => Some(item),
                    None => self.first_item(value),
                }
            }
            StmtKind::Let(_, value) => self.first_item(value),
            _ => None,
        }
    }

    fn first_item(&self, e: &Expr) -> Option<Item> {
        match &e.kind {
            ExprKind::Field(a, _) => self.item(a),
            ExprKind::Unary(_, a) | ExprKind::Convert(_, a) => self.first_item(a),
            ExprKind::Binary(_, a, b) => self.first_item(a).or_else(|| self.first_item(b)),
            _ => None,
        }
    }

    /// `list[i]` with two variables, or with a constant.
    fn item(&self, e: &Expr) -> Option<Item> {
        let ExprKind::Call(func, _, args) = &e.kind else {
            return None;
        };
        let [list, index] = &args[..] else {
            return None;
        };
        let ExprKind::Local(list) = list.kind else {
            return None;
        };
        let FuncBody::Intrinsic(name) = &self.program.funcs[*func].body else {
            return None;
        };
        if normalized(name.as_str()) != "list.at" {
            return None;
        }
        Some(Item {
            list,
            index: index_of(index)?,
        })
    }

    /// `list[i].field`
    fn field_place(&self, place: &Place) -> Option<(Item, u8)> {
        let (PlaceRoot::Local(list), [PlaceStep::Index(index), PlaceStep::Field(field)]) =
            (place.root, &place.path[..])
        else {
            return None;
        };
        let item = Item {
            list,
            index: index_of(index)?,
        };
        Some((item, u8::try_from(*field).ok()?))
    }

    /// Notes what a statement does, if it can be one of those that work on the item.
    fn joins(&self, stmt: &Stmt, run: &mut Run) -> bool {
        let span = if stmt.span == Span::default() {
            self.span
        } else {
            stmt.span
        };
        match &stmt.kind {
            StmtKind::Let(local, value) => {
                self.is_free(*local, run) && self.computes(value, span, run)
            }
            StmtKind::Assign(place, value) => match self.field_place(place) {
                Some((item, field)) => {
                    let Repr::Number(class) = self.repr(place.ty) else {
                        return false;
                    };
                    let is_fine = item == run.item && self.computes(value, span, run);
                    run.uses(field, class, true, span);
                    is_fine
                }
                None => {
                    matches!((place.root, &place.path[..]), (PlaceRoot::Local(local), []) if self.is_free(local, run))
                        && self.computes(value, span, run)
                }
            },
            StmtKind::AssignOp(op, place, value) => {
                let Repr::Number(class) = self.repr(place.ty) else {
                    return false;
                };
                let field = match self.field_place(place) {
                    Some((item, _)) if item != run.item => return false,
                    Some((_, field)) => {
                        run.uses(field, class, false, span);
                        Some(field)
                    }
                    None => match (place.root, &place.path[..]) {
                        (PlaceRoot::Local(local), []) if self.is_free(local, run) => None,
                        _ => return false,
                    },
                };
                if !self.computes(value, span, run) || !may_run(*op, class, run) {
                    return false;
                }
                if let Some(field) = field {
                    run.uses(field, class, true, span);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether a variable is a number that doesn't say which item it is.
    fn is_free(&self, local: LocalId, run: &Run) -> bool {
        self.repr(self.locals[local].ty).is_number() && run.item.index != Index::Local(local)
    }

    /// Whether an expression only computes with numbers. Notes which fields it reads, in the order in which it does.
    fn computes(&self, e: &Expr, outer: Span, run: &mut Run) -> bool {
        let Repr::Number(class) = self.repr(e.ty) else {
            return false;
        };
        let span = if e.span == Span::default() {
            outer
        } else {
            e.span
        };
        match &e.kind {
            ExprKind::Const(c) => !matches!(c, Const::Str(_) | Const::Void | Const::Bytes(_)),
            ExprKind::Local(_) => true,
            ExprKind::Unary(op, a) => {
                self.computes(a, span, run)
                    && (*op == UnaryOp::Not || class == Class::Float || run.is_checked)
            }
            ExprKind::Binary(op, a, b) => {
                let Repr::Number(of) = self.repr(a.ty) else {
                    return false;
                };
                self.computes(a, span, run) && self.computes(b, span, run) && may_run(*op, of, run)
            }
            ExprKind::Convert(
                Conversion::IntToInt
                | Conversion::IntToFloat
                | Conversion::FloatToFloat
                | Conversion::Retag
                | Conversion::Refine,
                a,
            ) => self.computes(a, span, run),
            ExprKind::Field(a, field) => {
                let (Some(item), Ok(field)) = (self.item(a), u8::try_from(*field)) else {
                    return false;
                };
                let at = if a.span == Span::default() {
                    span
                } else {
                    a.span
                };
                if item == run.item {
                    run.uses(field, class, false, at);
                    return true;
                }
                // Of the same list, it could be the same item, which is written only later.
                run.is_checked
                    && (item.list != run.item.list || run.fields.iter().all(|f| !f.is_changed))
            }
            _ => false,
        }
    }
}

/// Integers can stop the program. That is fine only after the item has been looked up.
fn may_run(op: BinaryOp, class: Class, run: &Run) -> bool {
    let compares = matches!(
        op,
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
    );
    compares || class == Class::Float || run.is_checked
}

fn index_of(e: &Expr) -> Option<Index> {
    match &e.kind {
        ExprKind::Local(local) => Some(Index::Local(*local)),
        ExprKind::Const(Const::Int(k)) => Some(Index::Const(i32::try_from(*k).ok()?)),
        _ => None,
    }
}

impl Lifted {
    fn register(&self, field: u8) -> N {
        let found = self.fields.iter().find(|(number, _)| *number == field);
        found.expect("every field was seen before").1
    }
}
