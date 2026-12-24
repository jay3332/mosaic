//! What traits say about values: their text, their order and which function is meant.

use std::cmp::Ordering;

use super::*;

impl Eval<'_> {
    /// The function that a value has for one of a trait.
    pub(super) fn implementation(
        &self,
        func: usize,
        fits: impl Fn(&Program, usize) -> bool,
    ) -> usize {
        let p = self.program;
        let Owner::Trait(of) = p.funcs[func].owner else {
            return func;
        };
        let name = p.name(p.funcs[func].name);
        (0..p.impls.len())
            .find(|i| p.impls[*i].of == Bound::Trait(of) && fits(p, *i))
            .and_then(|i| {
                p.impls[i]
                    .funcs
                    .iter()
                    .copied()
                    .find(|g| p.name(p.funcs[*g].name) == name)
            })
            .unwrap_or(func)
    }

    /// The text of a value in an interpolation.
    pub fn describe(&mut self, value: &Value) -> Result<String, Exit> {
        if let Some(text) = value.describe() {
            return Ok(text);
        }
        let func = self
            .extended(Bound::Describable, value)
            .expect("the type is Describable");
        self.step()?;
        let text = self.call(
            &Frame::default(),
            func,
            Vec::new(),
            Vec::new(),
            Some(value.clone()),
        )?;
        Ok(text.as_str().to_string())
    }

    fn extended(&self, bound: Bound, value: &Value) -> Option<usize> {
        let of = self
            .program
            .impls
            .iter()
            .find(|i| i.of == bound && is_of(value, &i.ty))?;
        Some(of.funcs[0])
    }

    /// `a.compare(b)`.
    pub fn compare(&mut self, a: &Value, b: &Value) -> Result<Ordering, Exit> {
        if let Some(order) = a.compare(b) {
            return Ok(order);
        }
        if let (Value::Tuple(a), Value::Tuple(b)) = (a, b) {
            for (a, b) in a.iter().zip(b.iter()) {
                let order = self.compare(a, b)?;
                if order != Ordering::Equal {
                    return Ok(order);
                }
            }
            return Ok(Ordering::Equal);
        }
        self.step()?;
        let func = self
            .extended(Bound::Comparable, a)
            .unwrap_or_else(|| panic!("{a:?} has no order with {b:?}"));
        let order = self.call(
            &Frame::default(),
            func,
            Vec::new(),
            vec![b.clone()],
            Some(a.clone()),
        )?;
        Ok(match order {
            Value::Enum(ORDER, case, _) => {
                [Ordering::Less, Ordering::Equal, Ordering::Greater][case - LESS]
            }
            other => panic!("compare() gave {other:?}"),
        })
    }

    /// `a op b`.
    pub fn operator(&mut self, op: Op, a: &Value, b: &Value) -> Outcome {
        let holds = match op {
            Op::Eq => a.equals(b),
            Op::Ne => !a.equals(b),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let is_number = matches!(a, Value::Float(_) | Value::Float32(_) | Value::Dim(..));
                if is_number && (a.as_float().is_nan() || b.as_float().is_nan()) {
                    false
                } else {
                    let order = self.compare(a, b)?;
                    match op {
                        Op::Lt => order.is_lt(),
                        Op::Le => order.is_le(),
                        Op::Gt => order.is_gt(),
                        _ => order.is_ge(),
                    }
                }
            }
            _ => {
                let value = ops::binary(op, a, b);
                return self.paid(value);
            }
        };
        Ok(Value::Bool(holds))
    }
}
