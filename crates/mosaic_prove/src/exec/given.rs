//! What the conditions of a `spec` say that an input is.
//!
//! With `given action == "Play"`, a component is the same as one with `"Play"` in the place of `action`, and so are the answers about it. As a
//! mere fact, the condition would leave everything open that no fact follows from: how wide a text is, or what a function makes of it. So the
//! input is that constant from the beginning.

use mosaic_ir::{BinaryOp, CellKind, Code, CompId, Expr, ExprKind, Pattern, Ty, TyId, UnaryOp};
use mosaic_solver::Formula;

use super::unknown::optional_name;
use super::{Frame, Leaf, Leaves, Machine};
use crate::math::{Range, is_true};
use crate::value::{List, Value};

/// How many items a list has at most that is known from a condition.
const MOST_ITEMS: usize = 64;

/// The same where only their number is known. Items that aren't known are looked at together, and each alone takes longer.
const MOST_COUNTED: i64 = 8;

impl Machine<'_> {
    /// Takes the properties that these conditions set equal to something constant for that. The conditions still have to be met: two of them can
    /// contradict each other.
    pub(crate) fn fix_inputs(&mut self, comp: CompId, givens: &[Code]) {
        let mut fixed = Leaves::new();
        for given in givens {
            self.fix(comp, given, &given.expr, &mut fixed);
        }
        self.stated = fixed;
    }

    /// Texts from outside, and how long lists are, where conditions fix them in other words, such as `"Hi $name" == "Hi Ada"`. `met` is what the
    /// conditions say, and is known already.
    pub(crate) fn decided_inputs(&mut self, met: &Formula) -> Leaves {
        let mut decided = Leaves::new();
        let inputs: Vec<_> = (self.seen.iter())
            .filter(|later| later.is_input && !self.stated.contains_key(&*later.path))
            .cloned()
            .collect();
        for input in &inputs {
            let Some(Value::List(List::Unknown(list))) = input.value.get() else {
                continue;
            };
            if !matches!(self.base(input.ty), Ty::List(_)) {
                continue;
            }
            let Range { lo, hi } = self.g.cx.range_under(&list.count, met);
            let count = lo.filter(|lo| hi.as_ref() == Some(lo));
            if let Some(count) = count.and_then(|count| count.to_i64())
                && (0..=MOST_COUNTED).contains(&count)
                && self.g.cx.prove_near(&list.count.eq(count)).is_some()
            {
                decided.insert(input.path.to_string(), Leaf::Count(count));
            }
        }
        for (path, text) in self.texts.decided(&mut self.g.cx) {
            if inputs.iter().any(|input| input.path == path) {
                decided.insert(path.to_string(), Leaf::Text(text.to_string()));
            }
        }
        decided
    }

    fn fix(&mut self, comp: CompId, code: &Code, condition: &Expr, fixed: &mut Leaves) {
        let mut known = Leaves::new();
        match &condition.kind {
            ExprKind::Block(before, Some(condition)) if before.is_empty() => {
                return self.fix(comp, code, condition, fixed);
            }
            ExprKind::And(a, b) => {
                self.fix(comp, code, a, fixed);
                return self.fix(comp, code, b, fixed);
            }
            ExprKind::Unary(UnaryOp::Not, input) if *self.base(input.ty) == Ty::Bool => {
                let path = self.input_path(comp, input);
                known.extend(path.map(|path| (path, Leaf::Truth(false))));
            }
            ExprKind::Binary(BinaryOp::Eq, a, b) => {
                for (input, constant) in [(a, b), (b, a)] {
                    if let Some(path) = self.input_path(comp, input)
                        && self.is_constant(constant)
                    {
                        let (value, issues) = self.isolated(|m| {
                            let mut frame = Frame::new(&code.locals, None);
                            m.expr(constant, &mut frame)
                        });
                        let is_whole = self.leaves_of(&value, input.ty, &path, &mut known);
                        if !issues.is_empty() || is_whole.is_none() {
                            return;
                        }
                        break;
                    }
                }
            }
            ExprKind::Is(input, pattern) => {
                let tag = match &**pattern {
                    Pattern::Variant(tag, parts) if parts.iter().all(is_any) => *tag,
                    Pattern::None => 0,
                    Pattern::Some(inner) if is_any(inner) => 1,
                    _ => return,
                };
                if let Some(path) = self.input_path(comp, input) {
                    let is_optional = matches!(self.base(input.ty), Ty::Optional(_));
                    let path = if is_optional {
                        optional_name(&path)
                    } else {
                        path
                    };
                    known.insert(path, Leaf::Case(tag));
                }
            }
            _ => {
                let path = self.input_path(comp, condition);
                known.extend(path.map(|path| (path, Leaf::Truth(true))));
            }
        }
        // Of two conditions that contradict each other, the second isn't met by what the first one says.
        for (path, leaf) in known {
            fixed.entry(path).or_insert(leaf);
        }
    }

    /// The path of a property, or of a part of one that is always there.
    fn input_path(&self, comp: CompId, input: &Expr) -> Option<String> {
        match &input.kind {
            ExprKind::Cell(id) => {
                let cell = &self.program.comps[comp].cells[*id];
                match &cell.kind {
                    CellKind::Prop => Some(cell.name.to_string()),
                    CellKind::Computed(code) => self.input_path(comp, &code.expr),
                    _ => None,
                }
            }
            ExprKind::Field(of, index) => {
                let part = match self.base(of.ty) {
                    Ty::Struct(id, _) if !self.is_locale(*id) => {
                        let field = &self.program.structs[*id].fields[*index as usize];
                        field.name.to_string()
                    }
                    Ty::Tuple(_) => index.to_string(),
                    _ => return None,
                };
                Some(format!("{}.{part}", self.input_path(comp, of)?))
            }
            _ => None,
        }
    }

    /// Whether an expression is always the same, whatever the component gets.
    fn is_constant(&self, expr: &Expr) -> bool {
        let all = |parts: &[Expr]| parts.iter().all(|part| self.is_constant(part));
        match &expr.kind {
            ExprKind::Const(_) | ExprKind::None => true,
            ExprKind::Global(id) => self.is_constant(&self.program.globals[*id].value.expr),
            ExprKind::Unary(_, a)
            | ExprKind::Convert(_, a)
            | ExprKind::Field(a, _)
            | ExprKind::Some(a) => self.is_constant(a),
            ExprKind::Binary(_, a, b) => self.is_constant(a) && self.is_constant(b),
            ExprKind::Struct(parts)
            | ExprKind::Tuple(parts)
            | ExprKind::Variant(_, parts)
            | ExprKind::List(parts)
            | ExprKind::Concat(parts) => all(parts),
            _ => false,
        }
    }

    /// The parts of a value as an example has them. `None` if they don't say all of it.
    fn leaves_of(
        &mut self,
        value: &Value,
        ty: TyId,
        path: &str,
        leaves: &mut Leaves,
    ) -> Option<()> {
        let program = self.program;
        let value = self.settle(value);
        let leaf = match (self.base(ty).clone(), &value) {
            (Ty::Struct(id, _), Value::Parts(parts)) if !self.is_locale(id) => {
                for (field, part) in program.structs[id].fields.iter().zip(parts.iter()) {
                    self.leaves_of(part, field.ty, &format!("{path}.{}", field.name), leaves)?;
                }
                return Some(());
            }
            (Ty::Tuple(types), Value::Parts(parts)) => {
                for (i, (ty, part)) in types.iter().zip(parts.iter()).enumerate() {
                    self.leaves_of(part, *ty, &format!("{path}.{i}"), leaves)?;
                }
                return Some(());
            }
            (Ty::Optional(item), Value::Cases(cases)) => {
                let [case] = &cases[..] else { return None };
                if let [part] = &case.parts[..] {
                    self.leaves_of(part, item, path, leaves)?;
                }
                leaves.insert(optional_name(path), Leaf::Case(case.tag));
                return is_true(&case.when).then_some(());
            }
            (Ty::Enum(id, _), Value::Cases(cases)) => {
                let [case] = &cases[..] else { return None };
                let of = &program.enums[id].cases[case.tag as usize];
                for (i, ((name, ty), part)) in of.payload.iter().zip(&case.parts).enumerate() {
                    let name = name.map_or_else(|| i.to_string(), |name| name.to_string());
                    let path = format!("{path}.{}.{name}", of.name);
                    self.leaves_of(part, *ty, &path, leaves)?;
                }
                is_true(&case.when).then_some(Leaf::Case(case.tag))?
            }
            (Ty::List(item), Value::List(List::Known(items))) if items.len() <= MOST_ITEMS => {
                for (i, part) in items.iter().enumerate() {
                    self.leaves_of(part, item, &format!("{path}[{i}]"), leaves)?;
                }
                Leaf::Count(items.len() as i64)
            }
            (_, Value::Bool(holds)) => match holds {
                Formula::Const(holds) => Leaf::Truth(*holds),
                _ => return None,
            },
            (_, Value::Num(number)) => Leaf::Number(number.as_constant()?.clone()),
            (_, Value::Str(text)) => Leaf::Text(text.as_const()?.to_owned()),
            _ => return None,
        };
        leaves.insert(path.to_owned(), leaf);
        Some(())
    }
}

/// Whether a pattern matches everything.
fn is_any(pattern: &Pattern) -> bool {
    matches!(pattern, Pattern::Any)
}
