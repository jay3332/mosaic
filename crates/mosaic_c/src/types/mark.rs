//! Marks what a value owns, before another thread gets it: from then on its owners are counted with atomics. See `mos_mark` in the core, and
//! [`crate::background`].

use std::fmt::Write;

use mosaic_ir::{FuncId, LocalId, TyId};

use super::define::{Part, Places};
use super::layout::Repr;
use super::owners::address;
use crate::background::Apart;
use crate::context::Cx;
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};
use crate::maps::HashSet;

/// What may be in a value besides data.
#[derive(Clone, Copy)]
struct May {
    /// Function values.
    functions: bool,
    /// Handles of C, also in blocks that have several owners.
    handles: bool,
}

impl Cx<'_> {
    /// Whether another thread can get values of a type: functions, views, tasks and images can't go there. Handles can if the program finds them
    /// without going through a list, because each work has to know all of its handles, and lists that are marked already aren't looked through again.
    pub(crate) fn can_go_in(&self, ty: TyId) -> bool {
        let may = May {
            functions: false,
            handles: false,
        };
        self.crosses(ty, may, true, &mut HashSet::default())
    }

    /// Whether nothing of a type is a function or handle, so that any number of threads can have it at once.
    pub(crate) fn is_data(&self, ty: TyId) -> bool {
        let may = May {
            functions: false,
            handles: false,
        };
        self.crosses(ty, may, false, &mut HashSet::default())
    }

    /// Whether another thread can give values of a type.
    pub(crate) fn can_come_out(&self, ty: TyId) -> bool {
        let may = May {
            functions: false,
            handles: true,
        };
        self.crosses(ty, may, true, &mut HashSet::default())
    }

    /// Whether every thread can work with values of a type. Functions are fine, as long as a thread keeps them for itself.
    pub(crate) fn is_known_everywhere(&self, ty: TyId) -> bool {
        let may = May {
            functions: true,
            handles: true,
        };
        self.crosses(ty, may, true, &mut HashSet::default())
    }

    /// `is_direct`: it isn't in a block that has several owners.
    fn crosses(
        &self,
        ty: TyId,
        may: May,
        is_direct: bool,
        seen: &mut HashSet<(TyId, bool)>,
    ) -> bool {
        let ty = self.layouts.first(ty);
        // A part of itself: whoever began with it decides.
        if !seen.insert((ty, is_direct)) {
            return true;
        }
        match &self.layouts.get(ty).repr {
            Repr::Fn { .. } => may.functions,
            // Those of other languages may belong to the thread that made them.
            Repr::Foreign(_) => {
                (may.handles || is_direct)
                    && self
                        .program
                        .externs
                        .iter()
                        .all(|of| of.lang.as_str() == "c")
            }
            Repr::Handle(_) | Repr::Image | Repr::View | Repr::OptView | Repr::Nothing => false,
            Repr::OptPointer(of) => self.crosses(*of, may, is_direct, seen),
            Repr::List(of) | Repr::Set(of) | Repr::OptBox(of) => {
                self.crosses(*of, may, false, seen)
            }
            Repr::Map(k, v) => {
                self.crosses(*k, may, false, seen) && self.crosses(*v, may, false, seen)
            }
            Repr::Struct(_) | Repr::Tuple(_) | Repr::Enum(_) | Repr::Opt(_) => {
                match self.places(ty) {
                    Places::All(parts) => {
                        (parts.iter()).all(|(ty, _)| self.crosses(*ty, may, is_direct, seen))
                    }
                    Places::If(ty, _) => self.crosses(ty, may, is_direct, seen),
                    Places::Cases(cases) => {
                        (cases.iter()).flat_map(|(_, parts)| parts).all(|part| {
                            let is_direct = is_direct && part.boxed.is_none();
                            self.crosses(part.ty, may, is_direct, seen)
                        })
                    }
                }
            }
            // Each by its name, so that nobody forgets this place who adds a kind.
            Repr::Unit
            | Repr::Bool
            | Repr::Int(_)
            | Repr::F32
            | Repr::F64
            | Repr::Char
            | Repr::Color
            | Repr::Case { .. }
            | Repr::Str
            | Repr::Lanes(_)
            | Repr::OptBool
            | Repr::OptCase { .. }
            // Its items are only data.
            | Repr::Fixed { .. } => true,
        }
    }

    /// A statement that marks what the value in a place owns. `None` when that is nothing.
    fn mark(&self, needs: &mut Needs, ty: TyId, place: &str) -> Option<String> {
        if !self.layouts.get(ty).counted {
            return None;
        }
        let ty = self.layouts.first(ty);
        let layout = self.layouts.get(ty);
        Some(match &layout.repr {
            Repr::Str => format!("mos_mark_text({place})"),
            Repr::Foreign(_) => format!("mos_mark_foreign({place})"),
            // Null is skipped.
            Repr::OptPointer(of) => return self.mark(needs, *of, place),
            Repr::OptBox(of) => self.mark_box(needs, *of, place),
            Repr::List(of) | Repr::Set(of) if !self.layouts.get(*of).counted => {
                format!("mos_mark_all({place}, NULL)")
            }
            _ => {
                needs.add(Item::Op(ty, Op::Mark));
                let name = self.op_name(ty, Op::Mark);
                if layout.is_aggregate() {
                    format!("{name}({})", address(place))
                } else {
                    format!("mos_mark_all({place}, {name})")
                }
            }
        })
    }

    fn mark_box(&self, needs: &mut Needs, of: TyId, place: &str) -> String {
        let of = self.layouts.first(of);
        needs.add(Item::At(of, Op::Mark));
        format!("mos_mark_all({place}, {})", self.op_at_name(of, Op::Mark))
    }

    /// `T_mark`: for a struct what is in it, and for a list and the like what is in the block.
    pub(super) fn mark_head(&self, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let what = if layout.is_aggregate() {
            format!("const {} *x", layout.name)
        } else {
            "const void *block".to_owned()
        };
        format!("MOS_LOCAL void {}({what})", self.op_name(ty, Op::Mark))
    }

    /// The same for the block of a value that is a part of its own type.
    pub(super) fn mark_box_head(&self, ty: TyId) -> String {
        let name = self.op_at_name(ty, Op::Mark);
        format!("MOS_LOCAL void {name}(const void *block)")
    }

    pub(super) fn define_mark_box(&self, needs: &mut Needs, ty: TyId) -> String {
        needs.add(Item::Box(ty));
        let mark = (self.mark(needs, ty, "x->value")).unwrap_or_else(|| "MOS_UNUSED(x)".to_owned());
        format!(
            "{} {{\n  {} x = ({1})block;\n  {mark};\n}}\n",
            self.mark_box_head(ty),
            self.layouts.box_name(ty),
        )
    }

    pub(super) fn define_mark(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        let mut text = format!("{} {{\n", self.mark_head(ty));
        if !layout.is_aggregate() {
            _ = writeln!(text, "  {name} x = ({name})block;");
        }
        match &layout.repr {
            Repr::List(of) => {
                let mark = self.mark(needs, *of, "x->at[i]").unwrap_or_default();
                _ = writeln!(
                    text,
                    "  for (uint32_t i = 0; i < x->head.count; i++) {mark};"
                );
            }
            Repr::Set(of) => {
                let mark = self.mark(needs, *of, "e->key").unwrap_or_default();
                _ = writeln!(text, "  MOS_ENTRIES({name}, e, x) {mark};");
            }
            Repr::Map(k, v) => {
                let parts = [
                    self.mark(needs, *k, "e->key"),
                    self.mark(needs, *v, "e->value"),
                ];
                let parts: Vec<String> = parts.into_iter().flatten().collect();
                if parts.is_empty() {
                    text.push_str("  MOS_UNUSED(x);\n");
                } else {
                    _ = writeln!(text, "  MOS_ENTRIES({name}, e, x) {};", parts.join(", "));
                }
            }
            _ => match self.places(ty) {
                Places::All(parts) => {
                    for (ty, place) in parts {
                        if let Some(mark) = self.mark(needs, ty, &place) {
                            _ = writeln!(text, "  {mark};");
                        }
                    }
                }
                Places::If(ty, place) => {
                    let mark = self.mark(needs, ty, &place).unwrap_or_default();
                    _ = writeln!(text, "  if (x->has) {mark};");
                }
                Places::Cases(cases) => {
                    text.push_str("  switch (x->tag) {\n");
                    for (case, parts) in cases {
                        let parts: Vec<String> = (parts.iter())
                            .filter_map(|part| self.mark_part(needs, part))
                            .collect();
                        if !parts.is_empty() {
                            _ = writeln!(text, "    case {case}: {}; break;", parts.join(", "));
                        }
                    }
                    text.push_str("    default: break;\n  }\n");
                }
            },
        }
        text.push_str("}\n");
        text
    }

    fn mark_part(&self, needs: &mut Needs, part: &Part) -> Option<String> {
        if part.boxed.is_some() {
            return Some(self.mark_box(needs, part.ty, &part.place));
        }
        self.mark(needs, part.ty, &part.place)
    }

    /// `f_mark`: marks what the function value of a work, or one in a work, has captured. False if another function value in it can't be shared.
    pub(crate) fn define_work_mark(&self, out: &mut Pieces, func: FuncId) {
        let mut needs = Needs::default();
        let (name, f) = (&self.funcs[func], &self.program.funcs[func]);
        let mut marks = String::new();
        for (i, field) in self.capture_names(func).iter().enumerate() {
            let ty = f.locals[LocalId(i as u32)].ty;
            if self.layouts.is_function(ty) {
                _ = writeln!(marks, "  if (!mos_mark_fn(c->{field})) return false;");
            } else if let Some(mark) = self.mark(&mut needs, ty, &format!("c->{field}")) {
                _ = writeln!(marks, "  {mark};");
            }
        }
        let captured = if marks.is_empty() {
            "  MOS_UNUSED(fn);\n".to_owned()
        } else {
            needs.add(Item::Closure(func));
            format!("  const {name}_data *c = (const {name}_data *)fn;\n")
        };
        // First, so that its own line comes before those of its handles.
        let work = self.apart.get(&func);
        let calls = if work.is_some_and(|work| work.apart == Apart::Calls) {
            "  mos_mark_calls();\n"
        } else {
            ""
        };
        let mut constants = String::new();
        for id in work.into_iter().flat_map(|work| &work.constants) {
            needs.add(Item::Global(*id));
            let (ty, name) = (self.program.globals[*id].ty, &self.globals[*id]);
            let make = (self.mark(&mut needs, ty, &format!("*{name}()")))
                .unwrap_or_else(|| format!("{name}()"));
            // If making it stops, the work does so when it needs it.
            _ = writeln!(constants, "  MOS_ATTEMPT_BEGIN {make}; MOS_ATTEMPT_END");
        }
        out.need_all(self, &needs);
        out.push(&format!(
            "MOS_LOCAL bool {name}_mark(const void *fn) {{\n{captured}{calls}{constants}{marks}  return true;\n}}\n"
        ));
    }
}
