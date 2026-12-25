//! Equality and order.

use mosaic_ir::BinaryOp;

use super::Lower;
use super::body::{Body, Val};
use crate::shape::{Kind, Shape};

/// `!a`. The driver of NVIDIA for OpenGL (580.159.04) turns `!(a < b)` into `a >= b`, although neither is true for NaN, and computes `!(a != b)`
/// with 16 bits, so that 1000.1 is equal to 1000.2. Mesa 26.2 does the first too, also with `(a < b) == false` and with a choice between two
/// values. Both leave numbers alone.
pub(super) fn not(a: &str) -> String {
    format!("((uint({a}) ^ 1u) != 0u)")
}

impl Body<'_, '_> {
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

    /// `a op b` for an operator that orders, written as `symbol`.
    pub fn ordered(&mut self, op: BinaryOp, symbol: &str, a: &Val, b: &Val) -> String {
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
            _ => format!("({x} {symbol} {y})"),
        }
    }
}

impl Lower<'_> {
    fn equal(&mut self, shape: Shape, a: &str, b: &str) -> String {
        let Some(made) = self.shapes.get(shape) else {
            return format!("({a} == {b})");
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
                        text += &format!(
                            "if ({x} < {y}) {{ return 0; }}\nif ({x} > {y}) {{ return 2; }}\n"
                        );
                        if shape == Shape::Float {
                            text +=
                                &format!("if (mo_is_nan({x}) || mo_is_nan({y})) {{ return 3; }}\n");
                        }
                    }
                }
            }
            self.ops += &(text + "return 1;\n}\n");
        }
        format!("{name}({a}, {b})")
    }
}
