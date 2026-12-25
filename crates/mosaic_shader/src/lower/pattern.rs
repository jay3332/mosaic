//! Patterns, `match` and `is`.

use mosaic_ir::{Arm, BinaryOp, Const, Expr, LocalId, Pattern, PatternVar};

use super::body::{Body, Val};
use super::expr::{float, int};
use super::ops::compared;
use crate::shape::Shape;

const ALWAYS: &str = "true";

impl<'a> Body<'a, '_> {
    fn no_pattern(&mut self) -> String {
        self.unsupported(
            "a pattern for an optional or a case with values",
            "Shaders have neither.",
        );
        ALWAYS.into()
    }

    fn pattern_constant(&mut self, value: &Const, shape: Shape) -> Option<Val> {
        Some(match (value, shape) {
            (Const::Int(value), Shape::Int(ty)) => int(*value as i64, ty),
            (Const::Float(value), Shape::Float) => float(*value),
            (Const::Bool(value), Shape::Bool) => Val::new(value.to_string(), shape),
            (Const::Color(value), Shape::Color) => Val::new(format!("{value}u"), shape),
            _ => return None,
        })
    }

    /// Whether a pattern matches. `value` is a name or a part of one.
    pub fn test(&mut self, pattern: &Pattern, value: &str, shape: Shape) -> String {
        match pattern {
            Pattern::Any | Pattern::Bind(_) => ALWAYS.into(),
            Pattern::Const(expected) => match self.pattern_constant(expected, shape) {
                Some(expected) => compared(BinaryOp::Eq, shape, value, &expected.text),
                None => self.no_pattern(),
            },
            Pattern::Range(first, last, exclusive) => {
                let first = self.pattern_constant(first, shape);
                let last = self.pattern_constant(last, shape);
                let (Some(first), Some(last)) = (first, last) else {
                    return self.no_pattern();
                };
                let below = if *exclusive {
                    BinaryOp::Lt
                } else {
                    BinaryOp::Le
                };
                format!(
                    "({} && {})",
                    compared(BinaryOp::Ge, shape, value, &first.text),
                    compared(below, shape, value, &last.text)
                )
            }
            Pattern::Variant(case, parts) if parts.is_empty() && shape == Shape::Case => {
                format!("({value} == {case}u)")
            }
            Pattern::Variant(..) | Pattern::None | Pattern::Some(_) => self.no_pattern(),
            Pattern::Tuple(parts) => {
                let mut all = String::from(ALWAYS);
                for (i, part) in parts.iter().enumerate() {
                    if let Some((name, shape)) = self.part(value, shape, i) {
                        let test = self.test(part, &name, shape);
                        all = joined(all, "&&", test);
                    }
                }
                all
            }
            Pattern::Or(all) => {
                let mut any = String::new();
                for pattern in all {
                    let test = self.test(pattern, value, shape);
                    if test == ALWAYS {
                        return test;
                    }
                    any = if any.is_empty() {
                        test
                    } else {
                        joined(any, "||", test)
                    };
                }
                any
            }
        }
    }

    fn part(&self, value: &str, shape: Shape, i: usize) -> Option<(String, Shape)> {
        let (name, shape) = self.cx.shapes.field(shape, i as u32)?;
        Some((format!("{value}.{name}"), shape))
    }

    /// Declares what a pattern names. Before the values of `is` are known, that is at the start of the function.
    fn introduce(&mut self, pattern: &Pattern, shape: Shape, at_top: bool) {
        match pattern {
            Pattern::Bind(PatternVar::Local(local)) => self.introduce_local(*local, shape, at_top),
            Pattern::Tuple(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    if let Some((_, shape)) = self.part("", shape, i) {
                        self.introduce(part, shape, at_top);
                    }
                }
            }
            // All of them have the same names.
            Pattern::Or(all) => {
                if let Some(first) = all.first() {
                    self.introduce(first, shape, at_top);
                }
            }
            _ => {}
        }
    }

    fn introduce_local(&mut self, local: LocalId, shape: Shape, at_top: bool) {
        self.shapes[local] = Some(shape);
        if matches!(shape, Shape::Void | Shape::Never | Shape::Error) {
            return;
        }
        let line = format!("{} {};", self.cx.shapes.name(shape), self.name(local));
        if at_top {
            self.top += &line;
            self.top.push('\n');
        } else {
            self.emit(&line);
        }
    }

    /// Gives names their values, after the pattern has matched.
    fn assign_names(&mut self, pattern: &Pattern, value: &str, shape: Shape) {
        match pattern {
            Pattern::Bind(PatternVar::Local(local)) => {
                if !matches!(shape, Shape::Void | Shape::Never | Shape::Error) {
                    let name = self.name(*local);
                    self.emit(&format!("{name} = {value};"));
                }
            }
            Pattern::Tuple(parts) => {
                for (i, part) in parts.iter().enumerate() {
                    if let Some((name, shape)) = self.part(value, shape, i) {
                        self.assign_names(part, &name, shape);
                    }
                }
            }
            Pattern::Or(all) if has_names(pattern) => {
                // The first one that matches.
                for (i, pattern) in all.iter().enumerate() {
                    let test = self.test(pattern, value, shape);
                    self.emit(&if i == 0 {
                        format!("if ({test}) {{")
                    } else {
                        format!("}} else if ({test}) {{")
                    });
                    self.assign_names(pattern, value, shape);
                }
                self.emit("}");
            }
            _ => {}
        }
    }

    /// Declares the names of a pattern that has matched, or always does, and gives them their values.
    pub fn bind(&mut self, pattern: &Pattern, value: &Val) {
        self.introduce(pattern, value.shape, false);
        self.assign_names(pattern, &value.text, value.shape);
        if let Pattern::Bind(PatternVar::Local(local)) = pattern {
            self.data[*local] = value.is_data;
        }
    }

    pub fn is(&mut self, value: &'a Expr, pattern: &'a Pattern) -> Val {
        let value = self.expr(value);
        if !value.is_there() {
            return value;
        }
        let names = has_names(pattern);
        // What has names is read again later.
        let value = if names && value.varies {
            self.pin(value)
        } else {
            self.short(value)
        };
        self.introduce(pattern, value.shape, true);
        let test = self.test(pattern, &value.text, value.shape);
        if !names {
            return Val::of(test, Shape::Bool, &[&value]);
        }
        let result = self.pin(Val::new(test, Shape::Bool));
        self.emit(&format!("if ({}) {{", result.text));
        self.assign_names(pattern, &value.text, value.shape);
        self.emit("}");
        result
    }

    pub fn cases(&mut self, value: &'a Expr, arms: &'a [Arm]) -> Val {
        let value = self.expr(value);
        // Guards and arms can change what it was read from.
        let value = if value.varies {
            self.pin(value)
        } else {
            self.short(value)
        };
        let is_known = value.is_there();
        let mut done = Vec::new();
        let mut shape = Shape::Never;
        let mut all_end = true;
        for arm in arms {
            let test = if is_known {
                self.test(&arm.pattern, &value.text, value.shape)
            } else {
                String::new()
            };
            let (steps, ends, (guard, result)) = self.apart(|s| {
                if is_known {
                    s.bind(&arm.pattern, &value);
                } else {
                    s.introduce(&arm.pattern, value.shape, false);
                }
                let guard = arm.guard.as_ref().map(|guard| {
                    let guard = s.expr(guard);
                    // What comes before the guard, and what after it.
                    (std::mem::take(&mut s.out), guard)
                });
                (guard, s.expr(&arm.body))
            });
            shape = self.same(shape, result.shape);
            all_end &= ends;
            let takes_the_rest = test == ALWAYS && guard.is_none();
            done.push((test, guard, steps, ends, result));
            if takes_the_rest {
                break;
            }
        }
        if !is_known {
            return value;
        }
        let result = self.room(shape);
        let open = self.temp();
        // The last arm has to match if no other does, and an arm needs to know whether one before it did.
        self.declare(&open, &Val::new("true", Shape::Bool));
        let count = done.len();
        for (i, (test, guard, steps, ends, value)) in done.into_iter().enumerate() {
            let is_last = i + 1 == count && guard.is_none();
            let test = if is_last { ALWAYS.into() } else { test };
            let test = match i {
                0 => test,
                _ => joined(open.clone(), "&&", test),
            };
            self.emit(&format!("if ({test}) {{"));
            let is_guarded = guard.is_some();
            if let Some((before, guard)) = guard {
                self.out += &before;
                // One that always stops lets nothing through.
                if !guard.is_there() {
                    self.emit("}");
                    continue;
                }
                self.emit(&format!("if ({}) {{", guard.text));
            }
            if !is_last {
                self.emit(&format!("{open} = false;"));
            }
            self.branch(&steps, ends, &value, result.as_ref());
            if is_guarded {
                self.emit("}");
            }
            self.emit("}");
        }
        if all_end {
            self.dead = true;
            return Val::never();
        }
        result.unwrap_or(Val {
            shape,
            ..Val::void()
        })
    }
}

fn joined(a: String, op: &str, b: String) -> String {
    match (a.as_str(), b.as_str()) {
        (ALWAYS, _) => b,
        (_, ALWAYS) => a,
        _ => format!("({a} {op} {b})"),
    }
}

fn has_names(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Bind(_) => true,
        Pattern::Tuple(all) | Pattern::Or(all) | Pattern::Variant(_, all) => {
            all.iter().any(has_names)
        }
        Pattern::Some(inner) => has_names(inner),
        _ => false,
    }
}
