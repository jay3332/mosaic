//! Equality and order, and what products need.

use mosaic_ir::{BinaryOp, IntTy};

use super::Lower;
use super::body::{Body, Val};
use crate::shape::{Kind, Shape};

/// `!a`
pub(super) fn not(a: &str) -> String {
    format!("(!{a})")
}

/// `a op b` for two numbers. Those with a point are compared by the library, because compilers turn such comparisons around: see `mo_compared`.
pub(super) fn compared(op: BinaryOp, shape: Shape, a: &str, b: &str) -> String {
    let (symbol, name, x, y) = match op {
        BinaryOp::Lt => ("<", "mo_less", a, b),
        BinaryOp::Le => ("<=", "mo_most", a, b),
        BinaryOp::Gt => (">", "mo_less", b, a),
        BinaryOp::Ge => (">=", "mo_most", b, a),
        _ => ("==", "mo_same", a, b),
    };
    if shape == Shape::Float {
        format!("{name}({x}, {y})")
    } else {
        format!("({a} {symbol} {b})")
    }
}

impl Body<'_, '_> {
    /// The factors of a product of whole numbers. NVIDIA's compiler for Vulkan takes some products for 0 whose factors are both a sum with a
    /// constant, such as the one in `x * x + x` with `x = b * 5 + 65536`. It also makes such products itself: `y * c + y * 8` becomes
    /// `y * (c + 8)`. `^` with a 0 that it doesn't know hides what a factor is made of. Data as it was read has nothing to hide, and a product
    /// with a constant is always right.
    pub fn factors(&self, a: &Val, b: &Val) -> [Val; 2] {
        let is_right = !self.cx.hides_factors || a.known.is_some() || b.known.is_some();
        [a, b].map(|factor| {
            let mut factor = factor.clone();
            if !is_right && !factor.is_data {
                factor.text = match factor.shape {
                    Shape::Int(IntTy::U32) => format!("({} ^ mo_zero())", factor.text),
                    _ => format!("({} ^ int(mo_zero()))", factor.text),
                };
            }
            factor
        })
    }

    /// `a == b`
    pub fn equal(&mut self, a: &Val, b: &Val) -> String {
        if a.shape == Shape::Float && a.text == b.text && a.known.is_none() {
            // Compilers may think that a number is always itself.
            return not(&format!("mo_is_nan({})", a.text));
        }
        if [a, b].iter().any(|v| self.cx.shapes.has_reference(v.shape)) {
            self.unsupported(
                "comparing pictures, or lists of any length,",
                "It only knows where they are.",
            );
            return "false".into();
        }
        if a.shape != b.shape {
            // Lists of different length, or something with one in it.
            return "false".into();
        }
        self.cx.equal(a.shape, &a.text, &b.text)
    }

    /// `a op b` for an operator that orders.
    pub fn ordered(&mut self, op: BinaryOp, a: &Val, b: &Val) -> String {
        let (x, y) = (&a.text, &b.text);
        match a.shape {
            Shape::Bool => {
                let (x, y) = if matches!(op, BinaryOp::Lt | BinaryOp::Le) {
                    (x, y)
                } else {
                    (y, x)
                };
                let sign = if matches!(op, BinaryOp::Lt | BinaryOp::Gt) {
                    "&&"
                } else {
                    "||"
                };
                format!("({} {sign} {y})", not(x))
            }
            Shape::Made(_) => {
                // 0, 1, 2, or 3 if there is no order.
                let order = self.cx.order(a.shape, x, y);
                match op {
                    BinaryOp::Lt => format!("({order} == 0)"),
                    BinaryOp::Le => format!("({order} <= 1)"),
                    BinaryOp::Gt => format!("({order} == 2)"),
                    _ => format!("((({order} - 1) & (-2)) == 0)"),
                }
            }
            _ => compared(op, a.shape, x, y),
        }
    }
}

impl Lower<'_> {
    fn equal(&mut self, shape: Shape, a: &str, b: &str) -> String {
        let Some(made) = self.shapes.get(shape) else {
            return compared(BinaryOp::Eq, shape, a, b);
        };
        let name = format!("equal_{}", made.name);
        let (kind, ty, fields) = (made.kind.clone(), made.name.clone(), made.fields.clone());
        if self.ops_made.insert(name.clone()) {
            let mut text =
                format!("bool {name}({ty} a_in, {ty} b_in) {{\n{ty} a = a_in;\n{ty} b = b_in;\n");
            match kind {
                Kind::Struct(_, shapes) => {
                    for (field, shape) in fields.iter().zip(shapes) {
                        let same = self.equal(shape, &format!("a.{field}"), &format!("b.{field}"));
                        text += &format!("if {} {{ return false; }}\n", not(&same));
                    }
                }
                Kind::List(item, count) => {
                    let same = self.equal(item, "a.at[i]", "b.at[i]");
                    text += &format!(
                        "for (int i = 0; i < {count}; i++) {{\nif {} {{ return false; }}\n}}\n",
                        not(&same)
                    );
                }
            }
            self.ops += &(text + "return true;\n}\n");
        }
        format!("{name}({a}, {b})")
    }

    /// A call that compares two tuples: 0 if `a` comes first, 1 if they are equal, 2 if `b` comes first, and 3 if the first parts that aren't
    /// equal have no order.
    fn order(&mut self, shape: Shape, a: &str, b: &str) -> String {
        let made = self.shapes.get(shape).expect("only structures get here");
        let name = format!("order_{}", made.name);
        let (kind, ty, fields) = (made.kind.clone(), made.name.clone(), made.fields.clone());
        if let Kind::Struct(_, shapes) = kind
            && self.ops_made.insert(name.clone())
        {
            let mut text = format!("int {name}({ty} a, {ty} b) {{\n");
            for (i, (field, shape)) in fields.iter().zip(shapes).enumerate() {
                let (x, y) = (format!("a.{field}"), format!("b.{field}"));
                match shape {
                    Shape::Made(_) => {
                        let inner = self.order(shape, &x, &y);
                        text +=
                            &format!("int o{i} = {inner};\nif (o{i} != 1) {{ return o{i}; }}\n");
                    }
                    Shape::Bool => {
                        text += &format!(
                            "if ({x} != {y}) {{\nif ({x}) {{ return 2; }}\nreturn 0;\n}}\n"
                        );
                    }
                    _ => {
                        // After this check, nothing is left that a compiler could get wrong.
                        if shape == Shape::Float {
                            text +=
                                &format!("if (mo_is_nan({x}) || mo_is_nan({y})) {{ return 3; }}\n");
                        }
                        text += &format!(
                            "if ({x} < {y}) {{ return 0; }}\nif ({x} > {y}) {{ return 2; }}\n"
                        );
                    }
                }
            }
            self.ops += &(text + "return 1;\n}\n");
        }
        format!("{name}({a}, {b})")
    }
}
