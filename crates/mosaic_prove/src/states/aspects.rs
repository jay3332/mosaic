//! What states are told apart by.
//!
//! A component has too many states to look at each. They are put into classes by *aspects*: which case an enum is, whether a list is empty,
//! and conditions on cells that the program or the statement itself asks for, such as `count < 100`. All states of a class have the same
//! option of every aspect.

use mosaic_base::Symbol;
use mosaic_ir::{
    Arm, BinaryOp, CellId, CellKind, Code, CompId, Component, Const, Expr, ExprKind, Func,
    FuncBody, FuncId, Pattern, Program, Ty, TyId, TypeTable, View, visit,
};
use mosaic_solver::Formula;

use super::follow::{Code as Any, is_quiet};
use crate::exec::{Frame, Machine, Moment};
use crate::math::{is_false, is_true};
use crate::scope::Scope;
use crate::value::{Value, same_formula};

/// How deep in the values of a cell aspects are.
const DEEPEST: usize = 2;

/// The most conditions of a program that states are told apart by.
const MOST_CONDITIONS: usize = 24;

/// The most aspects of the shape of values.
const MOST_SHAPES: usize = 24;

/// The most fields of a struct that are looked at.
const MOST_FIELDS: usize = 8;

/// How exactly states are told apart.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Detail {
    /// By everything.
    All,
    /// Not by conditions of the program that the statement doesn't have.
    Shapes,
    /// Only by what is directly in a cell, and conditions of the statement.
    Cells,
}

impl Detail {
    pub const FROM_MOST: [Self; 3] = [Self::All, Self::Shapes, Self::Cells];
}

/// One way to tell states apart.
#[derive(Debug)]
pub(super) struct Aspect {
    /// The cell, and the way into its value, as in source: `step.failed.0`. Or a condition.
    pub name: String,
    /// Its options, as in source: `.paid`. The last one can be that there is no such value.
    pub options: Vec<String>,
    kind: Kind,
    /// When a state has each option, for the state before a turn.
    pub before: Vec<Formula>,
}

#[derive(Debug)]
enum Kind {
    /// A part of a cell.
    Shape(CellId, Vec<Step>, Shape),
    /// A condition on cells.
    Holds(Expr),
}

/// A way into a value.
#[derive(Clone, Debug)]
enum Step {
    Part(usize, TyId),
    Case(u32, usize),
}

/// What is told apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    Truth,
    Case(u32),
    IsEmpty,
}

impl Aspect {
    /// The condition for every option when the cells are as they are now. Exactly one of them holds.
    pub fn now(&self, m: &mut Machine<'_>, scope: &Scope) -> Vec<Formula> {
        let ((mut all, exists), _) = m.isolated(|m| self.conditions(m, scope));
        if all.len() < self.options.len() {
            all.iter_mut()
                .for_each(|when| *when = when.clone() & &exists);
            all.push(!exists);
        }
        all
    }

    /// The same for some time.
    pub fn at(&self, m: &mut Machine<'_>, scope: &Scope, moment: &Moment) -> Vec<Formula> {
        m.at_moment(moment, |m| self.now(m, scope))
    }

    fn conditions(&self, m: &mut Machine<'_>, scope: &Scope) -> (Vec<Formula>, Formula) {
        match &self.kind {
            Kind::Holds(condition) => {
                let mut frame = Frame::new(&Default::default(), Some(scope.clone()));
                let holds = m.condition(condition, &mut frame);
                (vec![!&holds, holds], Formula::TRUE)
            }
            Kind::Shape(cell, steps, shape) => {
                let mut value = m.cell(scope, *cell);
                let mut exists = Formula::TRUE;
                for step in steps {
                    match step {
                        Step::Part(index, ty) => value = m.part(&value, *index, *ty),
                        Step::Case(tag, part) => {
                            let (when, parts) = m.case_of(&value, *tag);
                            exists = exists & &when;
                            value = parts.get(*part).cloned().unwrap_or(Value::Void);
                        }
                    }
                    if is_false(&exists) {
                        let count = self.options.len() - 1;
                        return (vec![Formula::FALSE; count], exists);
                    }
                }
                let all = match shape {
                    Shape::Truth => {
                        let holds = m.truth(&value);
                        vec![!&holds, holds]
                    }
                    Shape::Case(count) => (0..*count).map(|tag| m.case_of(&value, tag).0).collect(),
                    Shape::IsEmpty => {
                        let has_any = match m.settle(&value) {
                            Value::Str(text) => m.texts.count(&mut m.g.cx, &text).ge(1),
                            value => m.count(&value).ge(1),
                        };
                        vec![!&has_any, has_any]
                    }
                };
                (all, exists)
            }
        }
    }

    /// Whether it is about a whole cell: the options are the values of a `bool` or the cases of an enum.
    pub fn cell(&self) -> Option<CellId> {
        match &self.kind {
            Kind::Shape(cell, steps, _) if steps.is_empty() => Some(*cell),
            _ => None,
        }
    }

    /// How a state with an option is described: `step is .paid`, `!busy`, `count >= 3`. `None` if there is nothing to say.
    pub fn describe(&self, option: usize) -> Option<String> {
        let name = &self.name;
        let is_last = option + 1 == self.options.len();
        match &self.kind {
            Kind::Shape(_, steps, shape) => {
                let has_case = steps.iter().any(|step| matches!(step, Step::Case(..)));
                if has_case && is_last {
                    return None;
                }
                Some(match (shape, option) {
                    (Shape::Truth, 0) => format!("!{name}"),
                    (Shape::Truth, _) => name.clone(),
                    (Shape::Case(_), _) => format!("{name} is {}", self.options[option]),
                    (Shape::IsEmpty, 0) => format!("{name} is empty"),
                    (Shape::IsEmpty, _) => format!("{name} isn't empty"),
                })
            }
            Kind::Holds(_) if option == 0 => Some(format!("!({name})")),
            Kind::Holds(_) => Some(name.clone()),
        }
    }
}

/// Finds what the states of a component are told apart by.
pub(super) fn aspects_of(
    m: &mut Machine<'_>,
    scope: &Scope,
    statements: &[&Code],
    detail: Detail,
) -> Vec<Aspect> {
    let program = m.program;
    let id = scope.instance().comp;
    let comp = &program.comps[id];
    let mut kinds: Vec<(String, Vec<String>, Kind)> = Vec::new();
    let mut shapes = Shapes {
        program,
        deepest: if detail == Detail::Cells { 0 } else { DEEPEST },
        found: Vec::new(),
    };
    for (cell, it) in comp.cells.iter_enumerated() {
        if it.block.is_none()
            && matches!(
                it.kind,
                CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_)
            )
        {
            shapes.add(cell, it.ty, it.name.to_string(), Vec::new());
        }
    }
    // What is directly in a cell comes first.
    shapes.found.sort_by_key(|(_, _, steps, ..)| steps.len());
    shapes.found.truncate(MOST_SHAPES);
    for (name, cell, steps, shape, mut options) in shapes.found {
        if steps.iter().any(|step| matches!(step, Step::Case(..))) {
            options.push("nothing".into());
        }
        kinds.push((name, options, Kind::Shape(cell, steps, shape)));
    }
    let mut finder = Conditions {
        program,
        id,
        comp,
        funcs: Vec::new(),
        is_here: true,
        found: Vec::new(),
    };
    for statement in statements {
        visit::read::Visitor::expr(&mut finder, &statement.expr);
    }
    if detail == Detail::All {
        visit::read::Visitor::component(&mut finder, comp);
    }
    finder.found.truncate(MOST_CONDITIONS);
    for condition in finder.found {
        let name = words(program, comp, &condition);
        kinds.push((
            name,
            vec!["false".into(), "true".into()],
            Kind::Holds(condition),
        ));
    }
    let mut all: Vec<Aspect> = Vec::new();
    for (name, options, kind) in kinds {
        let mut aspect = Aspect {
            name,
            options,
            kind,
            before: Vec::new(),
        };
        aspect.before = aspect.now(m, scope);
        let says_nothing = aspect.before.iter().any(is_true);
        let is_known = all.iter().any(|old| {
            old.before.len() == aspect.before.len()
                && (old.before.iter().zip(&aspect.before)).all(|(a, b)| same_formula(a, b))
        });
        if !says_nothing && !is_known {
            // Long conditions get names: every question repeats them.
            for when in &mut aspect.before {
                *when = m.short_name(when);
            }
            all.push(aspect);
        }
    }
    all
}

type Found = (String, CellId, Vec<Step>, Shape, Vec<String>);

struct Shapes<'p> {
    program: &'p Program,
    deepest: usize,
    found: Vec<Found>,
}

impl Shapes<'_> {
    fn add(&mut self, cell: CellId, ty: TyId, name: String, steps: Vec<Step>) {
        let program = self.program;
        let mut base = ty;
        while let Ty::Refined(id) = program.types.get(base) {
            base = program.refined[*id].base;
        }
        let mut push = |shape: Shape, options: &[&str]| {
            let options = options.iter().map(|o| (*o).to_owned()).collect();
            self.found
                .push((name.clone(), cell, steps.clone(), shape, options));
        };
        let is_deep = steps.len() >= self.deepest;
        let with = |step: Step| [&steps[..], &[step]].concat();
        match program.types.get(base) {
            Ty::Bool => push(Shape::Truth, &["false", "true"]),
            Ty::List(_) | Ty::Set(_) | Ty::Str => push(Shape::IsEmpty, &["empty", "not empty"]),
            Ty::Optional(item) => {
                push(Shape::Case(2), &["none", "some"]);
                if !is_deep {
                    self.add(cell, *item, name.clone(), with(Step::Case(1, 0)));
                }
            }
            Ty::Enum(id, _) => {
                let cases = &program.enums[*id].cases;
                let names: Vec<String> = cases.iter().map(|c| format!(".{}", c.name)).collect();
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                if cases.len() > 1 {
                    push(Shape::Case(cases.len() as u32), &names);
                }
                if is_deep {
                    return;
                }
                for (tag, case) in cases.iter().enumerate() {
                    for (index, (part, ty)) in case.payload.iter().enumerate() {
                        let part = part.map_or_else(|| index.to_string(), |p| p.to_string());
                        let name = format!("{name}.{}.{part}", case.name);
                        self.add(cell, *ty, name, with(Step::Case(tag as u32, index)));
                    }
                }
            }
            Ty::Struct(id, _) if !is_deep => {
                let fields = &program.structs[*id].fields;
                for (index, field) in fields.iter().enumerate().take(MOST_FIELDS) {
                    let name = format!("{name}.{}", field.name);
                    self.add(cell, field.ty, name, with(Step::Part(index, field.ty)));
                }
            }
            Ty::Tuple(items) if !is_deep => {
                for (index, ty) in items.iter().enumerate().take(MOST_FIELDS) {
                    let name = format!("{name}.{index}");
                    self.add(cell, *ty, name, with(Step::Part(index, *ty)));
                }
            }
            _ => {}
        }
    }
}

/// Finds conditions that only depend on the state of a component and constants.
struct Conditions<'p> {
    program: &'p Program,
    id: CompId,
    comp: &'p Component,
    funcs: Vec<FuncId>,
    /// The code belongs to the component.
    is_here: bool,
    found: Vec<Expr>,
}

impl Conditions<'_> {
    fn add(&mut self, e: &Expr) {
        let mut reads = false;
        if !self.is_here {
            return;
        }
        let Some(e) = self.about_cells(e, &mut reads) else {
            return;
        };
        if reads {
            self.found.push(e);
        }
    }

    /// `value == constant`, for a pattern.
    fn compared(&mut self, value: &Expr, pattern: &Pattern) {
        let constant = match pattern {
            Pattern::Const(constant) => constant,
            Pattern::Or(all) => {
                all.iter().for_each(|one| self.compared(value, one));
                return;
            }
            _ => return,
        };
        if matches!(constant, Const::Bool(_)) {
            return;
        }
        let constant = Expr {
            kind: ExprKind::Const(constant.clone()),
            ty: value.ty,
            span: value.span,
        };
        self.add(&Expr {
            kind: ExprKind::Binary(BinaryOp::Eq, value.clone().into(), constant.into()),
            ty: TypeTable::BOOL,
            span: value.span,
        });
    }

    /// The expression, if it only reads cells of the component and does nothing. `s.count` of a state in a spec is `count`.
    fn about_cells(&self, e: &Expr, reads: &mut bool) -> Option<Expr> {
        let mut one = |e: &Expr| self.about_cells(e, reads).map(Box::new);
        let kind = match &e.kind {
            ExprKind::Const(_) | ExprKind::Global(_) => e.kind.clone(),
            ExprKind::Cell(id) => {
                let cell = &self.comp.cells[*id];
                *reads |= match &cell.kind {
                    CellKind::State(_) | CellKind::Async { .. } | CellKind::LastValue(_) => true,
                    // Its code is looked at by itself. Whether it reads a state doesn't matter here.
                    CellKind::Computed(_) => true,
                    CellKind::Prop => false,
                    _ => return None,
                };
                if cell.block.is_some() {
                    return None;
                }
                e.kind.clone()
            }
            ExprKind::SpecAttr(of, name) if self.is_state(of) => {
                let mut cells = self.comp.cells.iter_enumerated();
                let cell = cells.find(|(_, c)| c.block.is_none() && c.name == *name)?.0;
                *reads = true;
                ExprKind::Cell(cell)
            }
            ExprKind::Unary(op, a) => ExprKind::Unary(*op, one(a)?),
            ExprKind::Convert(how, a) => ExprKind::Convert(*how, one(a)?),
            ExprKind::Binary(op, a, b) => ExprKind::Binary(*op, one(a)?, one(b)?),
            ExprKind::Field(of, index) => ExprKind::Field(one(of)?, *index),
            ExprKind::None => ExprKind::None,
            ExprKind::Some(a) => ExprKind::Some(one(a)?),
            ExprKind::Variant(tag, parts) => {
                let parts: Option<Vec<Expr>> =
                    parts.iter().map(|e| self.about_cells(e, reads)).collect();
                ExprKind::Variant(*tag, parts?)
            }
            ExprKind::Call(func, types, args) => {
                let it: &Func = &self.program.funcs[*func];
                let only_computes = it.is_pure
                    && !it.is_async
                    && it.reads.is_empty()
                    && args.len() == it.params as usize
                    && is_quiet(self.program, Any::Func(*func));
                if !only_computes {
                    return None;
                }
                let args: Option<Vec<Expr>> =
                    args.iter().map(|e| self.about_cells(e, reads)).collect();
                ExprKind::Call(*func, types.clone(), args?)
            }
            _ => return None,
        };
        Some(Expr {
            kind,
            ty: e.ty,
            span: e.span,
        })
    }

    fn is_state(&self, e: &Expr) -> bool {
        *self.program.types.get(e.ty) == Ty::StateRef(self.id)
    }

    /// Whether the shape of a value says everything about it.
    fn is_plain(&self, ty: TyId) -> bool {
        match self.program.types.get(ty) {
            Ty::Bool => true,
            Ty::Enum(id, _) => {
                let mut cases = self.program.enums[*id].cases.iter();
                cases.all(|case| case.payload.is_empty())
            }
            _ => false,
        }
    }
}

impl visit::read::Visitor for Conditions<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Binary(op, a, _) if is_comparison(*op) => {
                let compares_cases = matches!(op, BinaryOp::Eq | BinaryOp::Ne);
                if !(compares_cases && self.is_plain(a.ty)) {
                    self.add(e);
                }
            }
            ExprKind::Call(..) if e.ty == TypeTable::BOOL => self.add(e),
            ExprKind::Match(value, arms) => {
                for Arm { pattern, .. } in arms {
                    self.compared(value, pattern);
                }
            }
            ExprKind::Is(value, pattern) => self.compared(value, pattern),
            _ => {}
        }
        visit::read::walk_expr(self, e);
    }

    fn view(&mut self, block: mosaic_ir::BlockId, view: &View) {
        if let View::Match { value, arms, .. } = view {
            for arm in arms {
                self.compared(&value.expr, &arm.pattern);
            }
        }
        visit::read::walk_view(self, block, view);
    }

    /// Statements of specs are looked at one by one.
    fn spec(&mut self, _: &mosaic_ir::Spec) {}

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if self.funcs.contains(id) {
            return;
        }
        self.funcs.push(*id);
        let func = &self.program.funcs[*id];
        if let FuncBody::Expr(body) = &func.body {
            let is_here = func.owner.is_some_and(|(comp, _)| comp == self.id);
            let outer = std::mem::replace(&mut self.is_here, is_here);
            self.expr(body);
            self.is_here = outer;
        }
    }
}

fn is_comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
    )
}

/// A condition as in source, as far as it is short.
fn words(program: &Program, comp: &Component, e: &Expr) -> String {
    let one = |e: &Expr| words(program, comp, e);
    match &e.kind {
        ExprKind::Const(constant) => match constant {
            Const::Bool(value) => value.to_string(),
            Const::Int(value) => value.to_string(),
            Const::Float(value) => value.to_string(),
            Const::Char(value) => format!("{value:?}"),
            Const::Str(value) => format!("{:?}", value.as_str()),
            Const::Color(value) => format!("#{value:08x}"),
            Const::Void => "void".into(),
            Const::Bytes(value) => format!("{} bytes", value.len()),
        },
        ExprKind::Global(id) => program.globals[*id].name.to_string(),
        ExprKind::Cell(id) => comp.cells[*id].name.to_string(),
        ExprKind::Unary(op, a) => match op {
            mosaic_ir::UnaryOp::Not => format!("!{}", one(a)),
            _ => format!("-{}", one(a)),
        },
        ExprKind::Convert(_, a) => one(a),
        ExprKind::Binary(op, a, b) => {
            format!("{} {} {}", one(a), crate::answer::symbol(*op), one(b))
        }
        ExprKind::Field(of, index) => {
            let name = match program.types.get(of.ty) {
                Ty::Struct(id, _) => {
                    let fields = &program.structs[*id].fields;
                    fields.get(*index as usize).map(|f| f.name)
                }
                _ => None,
            };
            let name = name.map_or_else(|| index.to_string(), |name: Symbol| name.to_string());
            format!("{}.{name}", one(of))
        }
        ExprKind::None => "none".into(),
        ExprKind::Some(a) => one(a),
        ExprKind::Variant(tag, parts) => {
            let name = match program.types.get(e.ty) {
                Ty::Enum(id, _) => program.enums[*id].cases[*tag as usize].name.to_string(),
                _ => tag.to_string(),
            };
            let parts: Vec<String> = parts.iter().map(one).collect();
            if parts.is_empty() {
                format!(".{name}")
            } else {
                format!(".{name}({})", parts.join(", "))
            }
        }
        ExprKind::Call(func, _, args) => {
            let name = program.funcs[*func].name;
            let short = name.as_str().rsplit('.').next().unwrap_or_default();
            let args: Vec<String> = args.iter().map(one).collect();
            // Functions of a type are written behind a value of it.
            match args.split_first() {
                Some((of, rest)) if name.as_str().contains('.') => {
                    format!("{of}.{short}({})", rest.join(", "))
                }
                _ => format!("{short}({})", args.join(", ")),
            }
        }
        _ => "…".into(),
    }
}
