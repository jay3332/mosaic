//! Writes any value as text, with the bits of numbers visible. Only the tests of this crate use it, to compare with the interpreter.

use std::fmt::Write;

use mosaic_ir::{IntTy, TyId};

use super::define::Places;
use super::layout::Repr;
use super::owners::address;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

impl Cx<'_> {
    /// Adds the text of what is in `place` to the string `to`.
    pub fn show_place(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let ty = self.layouts.base(ty);
        match &self.layouts.get(ty).repr {
            Repr::Unit | Repr::Nothing => "MOS_EXTEND(to, MOS_C('_'))".into(),
            Repr::Bool => format!("MOS_EXTEND(to, MOS_B({place}))"),
            Repr::Int(IntTy::U64) => format!("MOS_EXTEND(to, MOS_U({place}))"),
            Repr::Int(_) | Repr::Case { .. } => format!("MOS_EXTEND(to, MOS_I({place}))"),
            Repr::F32 | Repr::F64 => {
                format!(
                    "({place} == 0 && 1 / {place} < 0 ? MOS_EXTEND(to, MOS_C('-'), MOS_C('0')) : MOS_EXTEND(to, MOS_F({place})))"
                )
            }
            Repr::Char | Repr::Color => format!("MOS_EXTEND(to, MOS_C('#'), MOS_U({place}))"),
            Repr::Str => format!("MOS_EXTEND(to, MOS_C('\"'), MOS_S({place}), MOS_C('\"'))"),
            _ => {
                needs.add(Item::Op(ty, Op::Show));
                format!("{}(to, {})", self.op_name(ty, Op::Show), address(place))
            }
        }
    }

    pub(super) fn show(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let mut text = format!("{} {{\n", self.op_head(ty, Op::Show));
        let none = "MOS_EXTEND(to, MOS_C('~'))";
        let some = "MOS_EXTEND(to, MOS_C('!'))";
        let put = |c: char| format!("  MOS_EXTEND(to, MOS_C('{c}'));\n");
        match &layout.repr {
            Repr::List(of) | Repr::Set(of) => {
                let is_set = matches!(layout.repr, Repr::Set(_));
                text.push_str(&put(if is_set { '{' } else { '[' }));
                let item = self.show_place(needs, *of, if is_set { "e->key" } else { "*e" });
                if is_set {
                    _ = writeln!(
                        text,
                        "  MOS_ENTRIES({}, e, *x) {{\n    {item}, MOS_EXTEND(to, MOS_C(','));\n  }}",
                        layout.name
                    );
                } else {
                    let of = self.layouts.name(*of);
                    _ = writeln!(
                        text,
                        "  MOS_EACH({of}, e, *x) {{\n    {item}, MOS_EXTEND(to, MOS_C(','));\n  }}"
                    );
                }
                text.push_str(&put(if is_set { '}' } else { ']' }));
            }
            Repr::Map(k, v) => {
                text.push_str(&put('{'));
                let (k, v) = (
                    self.show_place(needs, *k, "e->key"),
                    self.show_place(needs, *v, "e->value"),
                );
                _ = writeln!(
                    text,
                    "  MOS_ENTRIES({}, e, *x) {{\n    {k}, MOS_EXTEND(to, MOS_C(':')), {v}, MOS_EXTEND(to, MOS_C(','));\n  }}",
                    layout.name
                );
                text.push_str(&put('}'));
            }
            Repr::Fn { .. }
            | Repr::Handle(_)
            | Repr::Image
            | Repr::Foreign(_)
            | Repr::View
            | Repr::OptView
            | Repr::Lanes(_) => {
                text.push_str("  MOS_UNUSED(x);\n");
                text.push_str(&put('?'));
            }
            Repr::OptBool
            | Repr::OptCase { .. }
            | Repr::OptPointer(_)
            | Repr::OptBox(_)
            | Repr::Opt(_) => {
                let (of, place) = match (&layout.repr, self.program.types.get(ty)) {
                    (Repr::OptBox(of), _) => (*of, "(*x)->value"),
                    (Repr::Opt(of), _) => (*of, "x->value"),
                    (_, mosaic_ir::Ty::Optional(of)) => (*of, "*x"),
                    _ => return text + "}\n",
                };
                let is_there = self.is_some(ty, "*x").unwrap_or_default();
                let value = self.show_place(needs, of, place);
                _ = writeln!(text, "  if ({is_there}) {some}, {value};\n  else {none};");
            }
            _ => match self.places(ty) {
                Places::Cases(cases) => {
                    text.push_str(
                        "  MOS_EXTEND(to, MOS_C('.'), MOS_I(x->tag));\n  switch (x->tag) {\n",
                    );
                    for (case, parts) in cases {
                        _ = writeln!(text, "    case {case}:");
                        for part in parts {
                            let place = if part.boxed.is_some() {
                                format!("{}->value", part.place)
                            } else {
                                part.place
                            };
                            _ = writeln!(
                                text,
                                "      MOS_EXTEND(to, MOS_C('(')), {}, MOS_EXTEND(to, MOS_C(')'));",
                                self.show_place(needs, part.ty, &place)
                            );
                        }
                        text.push_str("      break;\n");
                    }
                    text.push_str("  }\n");
                }
                Places::All(places) => {
                    text.push_str(&put('('));
                    for (ty, place) in places {
                        _ = writeln!(
                            text,
                            "  {}, MOS_EXTEND(to, MOS_C(','));",
                            self.show_place(needs, ty, &place)
                        );
                    }
                    text.push_str("  MOS_UNUSED(x);\n");
                    text.push_str(&put(')'));
                }
                Places::If(..) => {}
            },
        }
        text + "}\n"
    }
}
