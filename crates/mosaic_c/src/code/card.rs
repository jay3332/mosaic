//! Kernels with `impl gpu`: what a program needs so that a graphics card can compute one, see `mosaic/card.h`.

use std::fmt::Write;

use mosaic_ir::{IntTy, KernelId, Ty, TyId};
use mosaic_shader::{Kernel, Type};

use super::constant::quoted;
use crate::context::Cx;
use crate::target::System;
use crate::types::layout::Repr;

/// What goes into the loop of a kernel.
pub(super) struct OnCard {
    /// Before its function.
    pub text: String,
    /// In it, where the list of results is there.
    pub first: String,
    /// After the processor has done it.
    pub last: String,
}

/// A part of a value that is a word on a card.
struct Leaf {
    /// Where it is, after the value.
    place: String,
    ty: TyId,
    is_bool: bool,
    is_float: bool,
}

/// Whether programs there can reach a card. The driver is loaded while the program runs, which one without shared libraries can't do.
pub(crate) fn can_have(system: System) -> bool {
    match system {
        System::MacOs | System::Ios { .. } | System::Windows { .. } => true,
        System::Linux { musl } => !musl,
        System::Android | System::Wasm | System::Device => false,
    }
}

impl Cx<'_> {
    /// `params` and `types` are those of the kernel, and `lists` says which of them have a value for each item. Nothing if only the processor computes it.
    pub(super) fn on_card(
        &self,
        id: KernelId,
        lists: u32,
        name: &str,
        types: &[TyId],
        params: &str,
        in_c: &dyn Fn(TyId) -> String,
    ) -> Option<OnCard> {
        let kernel = &self.program.kernels[id];
        let func = &self.program.funcs[kernel.func];
        let card = kernel.card?;
        let is_there = self.options.kernels && can_have(self.options.target.system);
        if !is_there || !self.in_works.contains(&kernel.func) {
            return None;
        }
        let each: Vec<bool> = (0..types.len()).map(|p| lists >> p & 1 == 1).collect();
        // The checker has said why, if there is a reason.
        let made = Kernel::new(self.program, kernel.reference, &each).ok()?;
        let within = if made.exact { 0 } else { card.within? };
        let results = self.leaves(&made.result, func.ret)?;
        if results.is_empty() || results.len() > 64 {
            return None;
        }
        let is_apple = matches!(
            self.options.target.system,
            System::MacOs | System::Ios { .. }
        );
        let mut text = String::from("#if defined(MOS_THREADS)\n");
        let size = if is_apple {
            _ = writeln!(
                text,
                "static const char {name}_code[] = {};",
                quoted(&made.metal)
            );
            made.metal.len()
        } else {
            let words = mosaic_spirv::kernel(&made.wgsl).ok()?;
            _ = write!(text, "static const uint32_t {name}_code[] = {{");
            for (i, word) in words.iter().enumerate() {
                text.push_str(if i % 16 == 0 { "\n  " } else { " " });
                _ = write!(text, "{word},");
            }
            text.push_str("\n};\n");
            words.len() * 4
        };
        let floats = results.iter().enumerate().filter(|(_, leaf)| leaf.is_float);
        let floats = floats.fold(0u64, |all, (i, _)| all | 1 << i);
        _ = writeln!(
            text,
            "static const mos_card_kernel {name}_card = {{{name}_code, {size}, {within}, UINT64_C({floats}), {}, {}, {}}};",
            quoted(func.name.as_str()),
            results.len(),
            types.len()
        );

        // What the thread of the work does before and after the card.
        let (mut before, mut after) = (String::new(), String::new());
        let mut args = Vec::new();
        for (p, ty) in types.iter().enumerate() {
            let of = &made.params[p].ty;
            if let Type::Buffer { item } = of {
                let Repr::List(of) = self.layouts.get(*ty).repr else {
                    return None;
                };
                let leaves = self.leaves(item, of)?;
                let (list, count) = (format!("x{p}->at"), format!("x{p}->head.count"));
                let place = self.sent(p, &leaves, &list, &count, &mut before, &mut after);
                args.push(format!(
                    "{{{place}, {count}, {}, MOS_CARD_WHOLE, {}}}",
                    leaves.len(),
                    self.number_of(&leaves, &list)
                ));
                continue;
            }
            let leaves = self.leaves(of, *ty)?;
            if each[p] {
                let place = self.sent(
                    p,
                    &leaves,
                    &format!("x{p}"),
                    "count",
                    &mut before,
                    &mut after,
                );
                args.push(format!(
                    "{{{place}, count, {}, MOS_CARD_EACH, {}}}",
                    leaves.len(),
                    self.number_of(&leaves, &format!("x{p}"))
                ));
                continue;
            }
            let value = if self.layouts.get(*ty).by_pointer() {
                format!("(*x{p})")
            } else {
                format!("x{p}")
            };
            let words: Vec<_> = leaves.iter().map(|leaf| word(leaf, &value)).collect();
            if words.is_empty() {
                return None;
            }
            _ = writeln!(
                before,
                "  const uint32_t w{p}[] = {{{}}};",
                words.join(", ")
            );
            args.push(format!("{{w{p}, 1, {}, MOS_CARD_SAME, 0}}", words.len()));
        }
        let ret = in_c(func.ret);
        let is_plain = self.are_words(&results);
        let made_at = if is_plain {
            "(uint32_t *)(void *)out"
        } else {
            _ = writeln!(
                before,
                "  uint32_t *made = mos_alloc((size_t)count * {});",
                results.len() * 4
            );
            "made"
        };
        // The number that it gets is only used from now on, so nothing goes wrong if the card can't compute it.
        let kept = self.number_of(&results, "out").replace("false", "true");
        let mut read = String::new();
        if !is_plain {
            read.push_str("  if (is_done) {\n    for (uint32_t i = 0; i < count; i++) {\n");
            for (k, leaf) in results.iter().enumerate() {
                let word = format!("made[(size_t)i * {} + {k}]", results.len());
                let value = match leaf {
                    _ if leaf.is_bool => format!("{word} != 0"),
                    _ if leaf.is_float => format!("mos_f32_of_bits({word})"),
                    _ => format!("({}){word}", self.layouts.name(leaf.ty)),
                };
                _ = writeln!(read, "      out[i]{} = {value};", leaf.place);
            }
            read.push_str("    }\n  }\n");
            _ = writeln!(
                after,
                "  mos_free(made, (size_t)count * {});",
                results.len() * 4
            );
        }
        _ = write!(
            text,
            "static bool {name}_on_card({params}) {{
  if (!mos_is_apart() || !mos_card_wants(&{name}_card, count)) return false;
  mos_card_sweep();
{before}  const mos_card_arg args[] = {{{}}};
  bool is_done = mos_card_over(&{name}_card, args, count, {made_at}, {kept}, mos_card_is_left);
{read}{after}  MOS_LOOK();
  return is_done;
}}
",
            args.join(", ")
        );
        let given = |out: &str, count: &str| {
            let args = (0..types.len()).map(|p| match each[p] {
                true => format!("x{p}->at"),
                false => format!("x{p}"),
            });
            format!("({out}, {}, {count})", args.collect::<Vec<_>>().join(", "))
        };
        let mut first = format!("  if ({name}_on_card{}) {{\n", given("out->at", "count"));
        if self.options.develop {
            let n = results.len();
            _ = write!(
                text,
                "static void {name}_words(const {ret} *x, uint32_t count, uint32_t *to) {{\n  for (uint32_t i = 0; i < count; i++) {{\n"
            );
            for (k, leaf) in results.iter().enumerate() {
                _ = writeln!(
                    text,
                    "    to[(size_t)i * {n} + {k}] = {};",
                    word(leaf, "x[i]")
                );
            }
            text.push_str("  }\n}\n");
            _ = write!(
                first,
                "    uint32_t some = mos_card_checks(count);
    {ret} *right = mos_alloc(some * sizeof *right);
    {name}_each{};
    uint32_t *both = mos_alloc((size_t)some * {});
    {name}_words(out->at, some, both), {name}_words(right, some, both + (size_t)some * {n});
    uint32_t wrong = mos_card_differs(&{name}_card, both, both + (size_t)some * {n}, some);
    mos_free(both, (size_t)some * {}), mos_free(right, some * sizeof *right);
    if (wrong != UINT32_MAX) mos_card_stop(&{name}_card, wrong / {n}, at);
",
                given("right", "some"),
                n * 8,
                n * 8
            );
        }
        first.push_str("    return out;\n  }\n  uint64_t began = mos_help_time();\n");
        text.push_str("#endif\n");
        Some(OnCard {
            text,
            first: format!("#if defined(MOS_THREADS)\n{first}#endif\n"),
            last: format!(
                "#if defined(MOS_THREADS)\n  if (mos_is_apart()) mos_card_took(&{name}_card, count, mos_help_time() - began);\n#endif\n"
            ),
        })
    }

    /// The number with which the card keeps a list, see `mos_card_hold`.
    fn number_of(&self, leaves: &[Leaf], items: &str) -> String {
        if self.are_words(leaves) {
            format!("mos_card_hold({items}, {}, false)", leaves.len())
        } else {
            "0".into()
        }
    }

    /// Where the words of a list are. If its items aren't words as they are, `before` makes them and `after` frees them.
    fn sent(
        &self,
        p: usize,
        leaves: &[Leaf],
        list: &str,
        count: &str,
        before: &mut String,
        after: &mut String,
    ) -> String {
        if self.are_words(leaves) {
            return format!("(const uint32_t *)(const void *){list}");
        }
        let n = leaves.len();
        _ = writeln!(
            before,
            "  uint32_t *w{p} = mos_alloc((size_t){count} * {});",
            n * 4
        );
        _ = writeln!(before, "  for (uint32_t i = 0; i < {count}; i++) {{");
        for (k, leaf) in leaves.iter().enumerate() {
            let value = word(leaf, &format!("{list}[i]"));
            _ = writeln!(before, "    w{p}[(size_t)i * {n} + {k}] = {value};");
        }
        before.push_str("  }\n");
        _ = writeln!(after, "  mos_free(w{p}, (size_t){count} * {});", n * 4);
        format!("w{p}")
    }

    /// Whether values lie in the memory of the program as a card reads them.
    fn are_words(&self, leaves: &[Leaf]) -> bool {
        leaves.iter().all(|leaf| {
            matches!(
                self.layouts.get(leaf.ty).repr,
                Repr::F32 | Repr::Color | Repr::Int(IntTy::I32 | IntTy::U32)
            )
        })
    }

    /// The words of a value in their order. Nothing if it has something else in it.
    fn leaves(&self, ty: &Type, of: TyId) -> Option<Vec<Leaf>> {
        let mut all = Vec::new();
        self.add_leaves(ty, of, String::new(), &mut all)?;
        Some(all)
    }

    fn add_leaves(&self, ty: &Type, of: TyId, place: String, all: &mut Vec<Leaf>) -> Option<()> {
        match ty {
            Type::Bool | Type::Float | Type::Int(_) | Type::Color | Type::Case => all.push(Leaf {
                place,
                ty: of,
                is_bool: *ty == Type::Bool,
                is_float: *ty == Type::Float,
            }),
            Type::Struct { fields, .. } => {
                for (i, (_, ty)) in fields.iter().enumerate() {
                    let (name, part) = match self.program.types.get(self.layouts.base(of)) {
                        Ty::Struct(id, _) => (
                            self.layouts.field_name(*id, i as u32).to_owned(),
                            self.program.structs[*id].fields.get(i)?.ty,
                        ),
                        Ty::Tuple(parts) => (format!("_{i}"), *parts.get(i)?),
                        _ => return None,
                    };
                    self.add_leaves(ty, part, format!("{place}.{name}"), all)?;
                }
            }
            Type::Void | Type::Layer | Type::Picture | Type::Buffer { .. } | Type::List { .. } => {
                return None;
            }
        }
        Some(())
    }
}

/// A word of a value.
fn word(leaf: &Leaf, value: &str) -> String {
    let value = format!("{value}{}", leaf.place);
    if leaf.is_float {
        format!("mos_f32_bits((float){value})")
    } else {
        format!("(uint32_t){value}")
    }
}
