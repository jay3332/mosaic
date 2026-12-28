//! Which views are lists that people choose from or go through, as far as the code says so: whether the rows of a `RowList` can be pressed depends on
//! what a call gives it. Their texts are those of the rows, so only a `label` says what the list is.

use mosaic_abi::{PropId, Role};
use mosaic_ir::{
    Attr, BinaryOp, CellId, CellKind, CompUse, Component, Const, Expr, ExprKind, LocalId, Node,
    Pattern, PatternVar, Program, Rule, UnaryOp, View,
};

use super::labels::roots;
use super::walk::{Steps, attr};
use crate::hash::Map;

/// How many computed values and components are followed into each other.
const DEEPEST: u32 = 24;

/// What is known about a value without running the program.
#[derive(Clone, PartialEq, Debug)]
enum Known {
    Bool(bool),
    Case(u32),
    None,
    /// An optional with a value, which can be anything.
    Some(Option<Box<Known>>),
}

/// The properties of a component that are known in a call.
type Given = Map<CellId, Known>;

/// What makes a view a list that needs a name.
#[derive(Clone, Default)]
struct Said {
    /// The value is known, or not.
    role: Option<Option<Known>>,
    focus_group: Option<Option<Known>>,
    has_label: bool,
}

/// Values in one component.
struct Values<'p> {
    comp: &'p Component,
    given: &'p Given,
    depth: u32,
}

impl Values<'_> {
    fn of(&self, e: &Expr) -> Option<Known> {
        self.with(e, &mut Map::default())
    }

    fn with(&self, e: &Expr, locals: &mut Map<LocalId, Known>) -> Option<Known> {
        match &e.kind {
            ExprKind::Const(Const::Bool(value)) => Some(Known::Bool(*value)),
            ExprKind::Variant(case, _) => Some(Known::Case(*case)),
            ExprKind::None => Some(Known::None),
            ExprKind::Some(inner) => Some(Known::Some(self.with(inner, locals).map(Box::new))),
            ExprKind::Convert(mosaic_ir::Conversion::Wrap, inner) => {
                Some(Known::Some(self.with(inner, locals).map(Box::new)))
            }
            ExprKind::Convert(_, inner) => self.with(inner, locals),
            ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => self.with(last, locals),
            ExprKind::Local(local) => locals.get(local).cloned(),
            ExprKind::Cell(cell) => match &self.comp.cells[*cell].kind {
                CellKind::Prop => self.given.get(cell).cloned(),
                CellKind::Computed(code) | CellKind::Let(code) if self.depth < DEEPEST => {
                    let inside = Values {
                        depth: self.depth + 1,
                        ..*self
                    };
                    inside.of(&code.expr)
                }
                _ => None,
            },
            ExprKind::Unary(UnaryOp::Not, value) => match self.with(value, locals)? {
                Known::Bool(value) => Some(Known::Bool(!value)),
                _ => None,
            },
            ExprKind::And(a, b) => self.either(a, b, false, locals),
            ExprKind::Or(a, b) => self.either(a, b, true, locals),
            ExprKind::Binary(op @ (BinaryOp::Eq | BinaryOp::Ne), a, b) => {
                let (a, b) = (self.with(a, locals)?, self.with(b, locals)?);
                let is_same = match (&a, &b) {
                    (Known::Some(None), Known::Some(_)) | (Known::Some(_), Known::Some(None)) => {
                        return None;
                    }
                    // The case of an enum can hold more.
                    (Known::Case(a), Known::Case(b)) if a == b => return None,
                    _ => a == b,
                };
                Some(Known::Bool(is_same == (*op == BinaryOp::Eq)))
            }
            ExprKind::If(cond, then, Some(or_else)) => match self.with(cond, locals) {
                Some(Known::Bool(true)) => self.with(then, locals),
                Some(Known::Bool(false)) => self.with(or_else, locals),
                _ => {
                    let then = self.with(then, locals)?;
                    (self.with(or_else, locals)? == then).then_some(then)
                }
            },
            ExprKind::Is(value, pattern) => {
                let value = self.with(value, locals)?;
                fits(&value, pattern, locals).map(Known::Bool)
            }
            ExprKind::Match(value, arms) => {
                let value = self.with(value, locals)?;
                for arm in arms {
                    let is_it = fits(&value, &arm.pattern, locals)?;
                    if is_it && arm.guard.is_none() {
                        return self.with(&arm.body, locals);
                    }
                    if is_it {
                        return None;
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// `a || b` if `enough` is true, and otherwise `a && b`: one side can decide it alone.
    fn either(
        &self,
        a: &Expr,
        b: &Expr,
        enough: bool,
        locals: &mut Map<LocalId, Known>,
    ) -> Option<Known> {
        let sides = [self.with(a, locals), self.with(b, locals)];
        let is = |value: bool| move |side: &Option<Known>| *side == Some(Known::Bool(value));
        if sides.iter().any(is(enough)) {
            Some(Known::Bool(enough))
        } else {
            sides
                .iter()
                .all(is(!enough))
                .then_some(Known::Bool(!enough))
        }
    }

    /// Adds what a view and its calls say, where nothing around it has said it already.
    fn add(&self, said: &mut Said, attrs: &[Attr], rules: &[Rule]) {
        for (prop, into) in [
            (PropId::Role, &mut said.role),
            (PropId::FocusGroup, &mut said.focus_group),
        ] {
            if into.is_none()
                && let Some(code) = attr(attrs, rules, prop)
            {
                let is_always = attrs.iter().any(|attr| attr.prop == prop);
                *into = Some(self.of(&code.expr).filter(|_| is_always));
            }
        }
        let is_empty = |e: &Expr| match &e.kind {
            ExprKind::Const(Const::Str(text)) => text.as_str().trim().is_empty(),
            _ => false,
        };
        let label = attr(attrs, rules, PropId::Label);
        said.has_label |= label.is_some_and(|code| !is_empty(&code.expr));
    }
}

/// Whether a value fits a pattern, with the names that it binds.
fn fits(value: &Known, pattern: &Pattern, locals: &mut Map<LocalId, Known>) -> Option<bool> {
    match (pattern, value) {
        (Pattern::Any, _) | (Pattern::Bind(PatternVar::Cell(_)), _) => Some(true),
        (Pattern::Bind(PatternVar::Local(local)), _) => {
            locals.insert(*local, value.clone());
            Some(true)
        }
        (Pattern::None, Known::None) => Some(true),
        (Pattern::None, Known::Some(_)) | (Pattern::Some(_), Known::None) => Some(false),
        (Pattern::Some(inner), Known::Some(value)) => match (&**inner, value) {
            (inner, Some(value)) => fits(value, inner, locals),
            (Pattern::Any | Pattern::Bind(_), None) => Some(true),
            _ => None,
        },
        (Pattern::Const(Const::Bool(a)), Known::Bool(b)) => Some(a == b),
        (Pattern::Variant(a, parts), Known::Case(b)) => match a == b {
            true => parts.is_empty().then_some(true),
            false => Some(false),
        },
        _ => None,
    }
}

impl Said {
    /// Whether it is certainly a list that people use, and nothing says what it is.
    fn lacks_name(&self) -> bool {
        let Some(Some(Known::Case(role))) = &self.role else {
            return false;
        };
        let is_list = match u8::try_from(*role).ok().and_then(Role::from_u8) {
            Some(Role::ListBox | Role::Tree) => true,
            // To read one, nobody has to get to it with a key.
            Some(Role::Table) => matches!(self.focus_group, Some(Some(Known::Some(_)))),
            _ => false,
        };
        is_list && !self.has_label
    }
}

/// Whether a view is a list to use, without a name.
pub(super) fn is_unnamed_node(comp: &Component, node: &Node) -> bool {
    let given = Given::default();
    let values = Values {
        comp,
        given: &given,
        depth: 0,
    };
    let mut said = Said::default();
    values.add(&mut said, &node.attrs, &node.rules);
    said.lacks_name()
}

/// Whether a call of a component makes a list to use at its root, without a name.
pub(super) fn is_unnamed_call(program: &Program, around: &Component, usage: &CompUse) -> bool {
    let given = Given::default();
    let values = Values {
        comp: around,
        given: &given,
        depth: 0,
    };
    let steps = Steps::new();
    call(program, &values, usage, Said::default(), &steps)
}

fn call(
    program: &Program,
    around: &Values<'_>,
    usage: &CompUse,
    mut said: Said,
    steps: &Steps,
) -> bool {
    around.add(&mut said, &usage.outer, &usage.outer_rules);
    if said.has_label || around.depth >= DEEPEST || !steps.next() {
        return false;
    }
    let comp = &program.comps[usage.comp];
    let mut given = Given::default();
    for prop in &comp.props {
        let own = usage
            .props
            .iter()
            .rev()
            .find(|(cell, _)| *cell == prop.cell);
        let value = match (own, &prop.default) {
            (Some((_, code)), _) => around.of(&code.expr),
            (None, Some(code)) => {
                let values = Values {
                    comp,
                    given: &given,
                    depth: around.depth + 1,
                };
                values.of(&code.expr)
            }
            (None, None) => None,
        };
        if let Some(value) = value {
            given.insert(prop.cell, value);
        }
    }
    let inside = Values {
        comp,
        given: &given,
        depth: around.depth + 1,
    };
    // The outermost view of a layout is made by the engine.
    if comp.blocks.is_empty() {
        return said.lacks_name();
    }
    let found = roots(comp);
    // What it can also show is no list, or nobody knows.
    !found.is_empty()
        && found.iter().all(|view| match view {
            View::Node(node) => {
                let mut said = said.clone();
                inside.add(&mut said, &node.attrs, &node.rules);
                said.lacks_name()
            }
            View::Comp(inner) => call(program, &inside, inner, said.clone(), steps),
            _ => false,
        })
}
