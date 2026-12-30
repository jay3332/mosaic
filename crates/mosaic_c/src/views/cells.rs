//! The functions for the cells of an instance.

use std::fmt::Write;

use mosaic_ir::{CellId, CellKind, CompId, CompKind};

use super::inst::links_of;
use super::plan::{How, Plan, Remembered, Source};
use super::site::Site;
use super::structs::DRESS;
use super::text::{Text, not};
use super::{Views, declared, flag_of};
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};
use crate::types::layout::Repr;

/// Takes a bit away that several share, and marks each of them.
pub(super) fn mark_all(frame: &str, bit: &str) -> String {
    format!(
        "if ({frame}.stale & {bit}) {frame}.stale &= ~(uint32_t){bit}, memset(self->is_old, true, sizeof self->is_old);"
    )
}

impl<'c, 'p> Views<'c, 'p> {
    /// The empty `Load`.
    pub(super) fn loading(&self, needs: &mut Needs, ty: mosaic_ir::TyId) -> String {
        let cx = self.cx;
        let layout = cx.layouts.get(ty);
        let mosaic_ir::Ty::Enum(id, _) = *cx.program.types.get(cx.layouts.base(ty)) else {
            return "0".into();
        };
        let tag = cx.layouts.case_name(id, 0);
        if layout.is_aggregate() {
            format!("({}){{.tag = {tag}}}", cx.ty(needs, ty))
        } else {
            needs.add(Item::Cases(id));
            tag.to_owned()
        }
    }

    /// Whether the field of a cell can be there without a value.
    pub(super) fn can_be_missing(&self, plan: &Plan<'p>, cell: CellId) -> bool {
        matches!(
            plan.cells[cell].how,
            How::Computed | How::Given(_) | How::Let | How::Kept
        ) || matches!(plan.comp.cells[cell].kind, CellKind::Bound)
    }

    /// `App *App_new(mos_frame *up, uint32_t pos, …)`
    pub(super) fn new_head(&self, needs: &mut Needs, plan: &Plan<'p>) -> String {
        needs.add(Item::InstName(plan.id));
        let mut params = vec!["mos_frame *up".to_owned(), "uint32_t pos".to_owned()];
        match plan.comp.kind {
            CompKind::Service => {}
            CompKind::View => {
                params.push("mos_node parent".into());
                params.push("mos_node before".into());
            }
            _ => params.push("mos_node parent".into()),
        }
        if !plan.events.is_empty() {
            params.push(format!("const {}_events *on", plan.name));
        }
        if plan.is_dressed {
            params.push(DRESS.into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            params.push("void *cx".into());
        }
        if plan.has_given() {
            params.push("uint32_t given".into());
        }
        for prop in &plan.comp.props {
            let of = &plan.comp.cells[prop.cell];
            let c_type = self.cx.ty(needs, of.ty).to_owned();
            params.push(declared(&c_type, &crate::names::property(of.name.as_str())));
        }
        format!("{} *{}({})", plan.name, plan.new, params.join(", "))
    }

    /// `void Row_set_name(Row *self, mos_str given)`
    pub(super) fn setter_head(&self, needs: &mut Needs, plan: &Plan<'p>, cell: CellId) -> String {
        needs.add(Item::InstName(plan.id));
        let c_type = self.cx.ty(needs, plan.comp.cells[cell].ty).to_owned();
        format!(
            "void {}({} *self, {})",
            plan.cells[cell].set,
            plan.name,
            declared(&c_type, "given")
        )
    }

    pub(super) fn define_setter(&self, out: &mut Pieces, comp: CompId, cell: CellId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let mut needs = Needs::default();
        let head = self.setter_head(&mut needs, plan, cell);
        needs.add(Item::Inst(comp));
        let ty = plan.comp.cells[cell].ty;
        let place = format!("self->{}", plan.cells[cell].field);
        let source = Source::Cell(cell);
        let (dirty, stale) = (plan.dirty_of(source), plan.stales(source));
        let same = cx.op(&mut needs, Op::Same, ty, &place, "given");
        let mut text = String::new();
        match cx.drop(&mut needs, ty, "given") {
            _ if same == "false" => {}
            Some(drop) => _ = writeln!(text, "  if ({same}) {{\n    {drop};\n    return;\n  }}"),
            None => _ = writeln!(text, "  if ({same}) return;"),
        }
        _ = writeln!(text, "  {};", cx.set(&mut needs, ty, &place, "given"));
        if dirty != 0 || stale != 0 || plan.seen.contains(&source) {
            _ = writeln!(
                text,
                "  mos_props_changed(&self->inst, {}, {});",
                plan.bit_names(dirty),
                plan.bit_names(stale)
            );
        }
        out.need_all(cx, &needs);
        out.push_function(&format!("static {head} {{\n{text}}}\n"));
    }

    /// `int32_t App_total(App *self)`
    pub(super) fn computed_head(&self, needs: &mut Needs, plan: &Plan<'p>, cell: CellId) -> String {
        needs.add(Item::InstName(plan.id));
        let of = &plan.cells[cell];
        let ty = plan.comp.cells[cell].ty;
        let frame = &plan.frames[of.frame];
        let ret = if matches!(of.how, How::Computed | How::Given(_)) {
            self.cx.param_ty(needs, ty)
        } else {
            self.cx.result_ty(needs, ty)
        };
        format!("{ret}{}({} *{})", of.get, frame.name, frame.var())
    }

    /// The function that gives a cell which is computed from others.
    pub(super) fn define_computed(&self, out: &mut Pieces, comp: CompId, cell: CellId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let of = &plan.cells[cell];
        let code = match &plan.comp.cells[cell].kind {
            CellKind::Computed(code) | CellKind::Let(code) => Some(code),
            _ => (plan.comp.props.iter())
                .find(|p| p.cell == cell)
                .and_then(|p| p.default.as_ref()),
        };
        let Some(code) = code else { return };
        let mut t = Text::new(self);
        t.need(Item::Inst(comp));
        let head = self.computed_head(&mut t.needs, plan, cell);
        let site = Site {
            spot: (plan.comp.cells[cell].block).and_then(|block| plan.spot_of[block]),
            ..Site::new(self, plan, of.frame)
        };
        t.mark(code.expr.span);
        if !matches!(of.how, How::Computed | How::Given(_)) {
            let value = t.value(&site, code, "value");
            t.line(&format!("return {};", value.text));
        } else {
            let bit = plan.stale.get(&cell).copied().unwrap_or(0);
            let bit_name = plan.bit_names(bit);
            let place = site.place(cell);
            let flag = format!("self->{}", flag_of(plan, cell));
            let given = match of.how {
                How::Given(given) => format!(" && !(self->given & {given})"),
                _ => String::new(),
            };
            let from = plan.from.get(&cell).cloned().unwrap_or_default();
            let tells = plan.tells.get(&cell).map(|bit| bit | plan.any());
            let mark = plan.mark_of(Remembered::Cell(cell), bit);
            let clear = match &mark {
                None => format!("self->inst.frame.stale &= ~(uint32_t){bit_name};"),
                Some(mark) => format!("{mark} = false;"),
            };
            // If it stops, and somebody puts it off, the value is still missing.
            let can_stop = self.cell_can_stop(comp, cell);
            let body = t.aside(1, |t| {
                if !can_stop {
                    t.line(&clear);
                }
                for look in links_of(plan, &from) {
                    t.line(&format!("{look};"));
                }
                let mut value = t.value(&site, code, "value");
                if can_stop {
                    value = t.after(value, &clear);
                }
                self.store_computed(t, value, &place, &flag, tells, plan);
                if plan.may_stop & bit != 0 {
                    t.line(&format!("self->heard &= ~(uint32_t){bit_name};"));
                }
            });
            if mark.is_some() {
                t.line(&mark_all("self->inst.frame", &bit_name));
            }
            t.line(&match &mark {
                None => format!("if (self->inst.frame.stale & {bit_name}{given}) {{"),
                Some(mark) => format!("if ({mark}{given}) {{"),
            });
            t.out.push_str(&body);
            t.line("}");
            let by_pointer = cx.layouts.get(plan.comp.cells[cell].ty).by_pointer();
            t.line(&format!(
                "return {}{place};",
                if by_pointer { "&" } else { "" }
            ));
        }
        let start = plan.frames_around(&mut t.needs, of.frame, &t.out);
        let var = plan.frames[of.frame].var();
        let unused = if crate::code::function::mentions(&t.out, var)
            || crate::code::function::mentions(&start, var)
        {
            String::new()
        } else {
            format!("  MOS_UNUSED({var});\n")
        };
        out.problems.append(&mut t.problems);
        out.need_all(cx, &t.needs);
        out.push_function(&format!("static {head} {{\n{unused}{start}{}}}\n", t.out));
    }

    /// Stores a value that was computed. When `tells` has bits, others hear of it if it is another one.
    pub(super) fn store_computed<'v>(
        &'v self,
        t: &mut Text<'v, 'c, 'p>,
        value: super::text::Value,
        place: &str,
        flag: &str,
        tells: Option<u32>,
        plan: &Plan<'p>,
    ) {
        let cx = self.cx;
        let Some(bits) = tells else {
            let set = self.set_new(&mut t.needs, value.ty, place, flag, &value.text);
            t.line(&format!("{set};"));
            return;
        };
        let layout = cx.layouts.get(value.ty);
        let c_type = t.ty(value.ty);
        t.line(&format!("{c_type}now = {};", value.text));
        let same = cx.op(&mut t.needs, Op::Same, value.ty, place, "now");
        let is_there = if self.needs_flag(value.ty) {
            format!("{flag} && ")
        } else if layout.counted && layout.is_pointer() {
            format!("{place} && ")
        } else if layout.counted {
            format!("{place}.kind && ")
        } else {
            String::new()
        };
        let set = self.set_new(&mut t.needs, value.ty, place, flag, "now");
        let drop = cx.drop(&mut t.needs, value.ty, "now");
        // Who has heard of it already looks at it anyway.
        let heard = plan.may_stop & bits;
        let new = if heard == 0 {
            String::new()
        } else {
            format!("if (!(self->heard & {})) ", plan.bit_names(heard))
        };
        let body = t.aside(1, |t| {
            t.line(&format!("{set};"));
            t.line(&format!(
                "{new}self->inst.frame.dirty |= {};",
                plan.bit_names(bits)
            ));
        });
        // Nothing and `none` look the same.
        let is_opt = matches!(
            layout.repr,
            Repr::Opt(_) | Repr::OptPointer(_) | Repr::OptBox(_)
        );
        let is_there = if is_opt { String::new() } else { is_there };
        t.braces(
            &format!("if ({})", not(&format!("{is_there}{same}"))),
            &body,
        );
        if let Some(drop) = drop {
            t.line(&format!("else {drop};"));
        }
    }
}
