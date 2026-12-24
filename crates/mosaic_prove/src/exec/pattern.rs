//! Patterns.

use mosaic_ir::{Pattern, PatternVar};
use mosaic_solver::Formula;

use super::expr::constant;
use super::{Frame, Machine};
use crate::math::{is_false, is_true};
use crate::value::Value;

/// What a pattern names.
type Names = Vec<(PatternVar, Value)>;

impl Machine<'_> {
    /// Whether a value matches. The names of the pattern are bound, and mean something where it does.
    pub fn matches(&mut self, pattern: &Pattern, value: &Value, frame: &mut Frame) -> Formula {
        let mut names = Names::new();
        let when = self.pattern(pattern, value, &mut names);
        for (var, value) in names {
            match var {
                PatternVar::Local(id) => frame.set(id, value),
                PatternVar::Cell(id) => {
                    if let Some(scope) = &frame.scope {
                        let comp = &self.program.comps[scope.instance().comp];
                        scope.home(comp.cells[id].block).set(id, value);
                    }
                }
            }
        }
        when
    }

    fn pattern(&mut self, pattern: &Pattern, value: &Value, names: &mut Names) -> Formula {
        match pattern {
            Pattern::Any => Formula::TRUE,
            Pattern::Bind(var) => {
                names.push((*var, value.clone()));
                Formula::TRUE
            }
            Pattern::Const(c) => match constant(c) {
                Some(c) => self.equal(value, &c),
                // Only numbers that aren't finite match, and there are none here.
                None => Formula::FALSE,
            },
            Pattern::Range(from, to, exclusive) => {
                let (Some(from), Some(to)) = (constant(from), constant(to)) else {
                    return self.unsure();
                };
                let value = self.num(value);
                let (from, to) = (self.num(&from), self.num(&to));
                let below = if *exclusive {
                    self.g.cx.lt(&value, &to)
                } else {
                    self.g.cx.le(&value, &to)
                };
                self.g.cx.le(&from, &value) & below
            }
            Pattern::Variant(tag, parts) => self.case(*tag, parts, value, names),
            Pattern::None => self.case(0, &[], value, names),
            Pattern::Some(inner) => self.case(1, std::slice::from_ref(&**inner), value, names),
            Pattern::Tuple(parts) => {
                let mut all = Vec::new();
                for (i, part) in parts.iter().enumerate() {
                    let value = self.part(value, i, mosaic_ir::TypeTable::ERROR);
                    all.push(self.pattern(part, &value, names));
                }
                Formula::and(all)
            }
            Pattern::Or(alternatives) => {
                let mut any = Formula::FALSE;
                let mut bound: Option<Names> = None;
                for alternative in alternatives {
                    let mut own = Names::new();
                    let when = self.pattern(alternative, value, &mut own);
                    bound = Some(match bound {
                        None => own,
                        Some(first) => first
                            .into_iter()
                            .map(|(var, value)| {
                                let other = own.iter().find(|(v, _)| *v == var);
                                let other = other.map_or(Value::Void, |(_, value)| value.clone());
                                (var, self.join(&any, value, other))
                            })
                            .collect(),
                    });
                    any = any | when;
                    if is_true(&any) {
                        break;
                    }
                }
                names.extend(bound.into_iter().flatten());
                any
            }
        }
    }

    fn case(
        &mut self,
        tag: u32,
        patterns: &[Pattern],
        value: &Value,
        names: &mut Names,
    ) -> Formula {
        let (when, parts) = self.case_of(value, tag);
        let mut all = vec![when.clone()];
        for (i, pattern) in patterns.iter().enumerate() {
            // Without the case there is no payload, but names still need something to stand for.
            let part = match parts.get(i) {
                Some(part) => part.clone(),
                None if is_false(&when) => Value::Void,
                None => self.any("a value of an unknown type", mosaic_ir::TypeTable::ERROR),
            };
            let inner = self.pattern(pattern, &part, names);
            if !is_false(&when) {
                all.push(inner);
            }
        }
        Formula::and(all)
    }
}
