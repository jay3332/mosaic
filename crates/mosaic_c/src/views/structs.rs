//! The structs of instances and other frames.

use std::fmt::Write;

use mosaic_ir::{CellId, CellKind, CompId};

use super::lists::{KEY, kept_key};
use super::plan::{
    Frame, FrameKind, How, LayerPiece, LinkTo, Piece, Plan, Provides, UsePiece, Yield,
};
use super::{Views, declared, flag_of};
use crate::file::Pieces;
use crate::items::{Item, Needs};

impl<'c, 'p> Views<'c, 'p> {
    pub(super) fn define_names(&self, out: &mut Pieces, comp: CompId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let mut text = String::new();
        for frame in &plan.frames {
            let name = &frame.name;
            _ = writeln!(text, "typedef struct {name} {name};");
            if frame.kind == FrameKind::Shown && !self.block_params(plan, frame).is_empty() {
                _ = writeln!(text, "typedef struct {name}_value {name}_value;");
            }
        }
        if !plan.events.is_empty() {
            let name = &plan.name;
            _ = writeln!(text, "typedef struct {name}_events {name}_events;");
        }
        out.push(&text);
    }

    pub(super) fn define_structs(&self, out: &mut Pieces, comp: CompId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let mut needs = Needs::default();
        needs.add(Item::InstName(comp));
        let written = self.written(plan);
        let mut text = String::new();
        if !plan.events.is_empty() {
            let mut lines = String::new();
            for (event, name) in plan.comp.events.iter().zip(&plan.events) {
                let mut params = String::from("void *cx");
                for (_, ty) in &event.params {
                    let c_type = cx.param_ty(&mut needs, *ty);
                    _ = write!(params, ", {}", c_type.trim_end());
                }
                _ = writeln!(lines, "  void (*{name})({params});");
            }
            _ = writeln!(text, "struct {}_events {{\n{lines}}};", plan.name);
        }
        for (at, frame) in plan.frames.iter().enumerate().rev() {
            if frame.kind == FrameKind::Item {
                text.push_str(&self.list_struct(&mut needs, plan, at));
            }
            if frame.kind == FrameKind::Shown {
                let params = self.block_params(plan, frame);
                if !params.is_empty() {
                    let outer = &plan.frames[frame.up];
                    let mut lines = format!("  uint32_t owners;\n  {} *self;\n", outer.name);
                    for cell in &params {
                        let c_type = cx.ty(&mut needs, plan.comp.cells[*cell].ty).to_owned();
                        let field = &plan.cells[*cell].field;
                        _ = writeln!(lines, "  {};", declared(&c_type, field));
                    }
                    _ = writeln!(text, "struct {}_value {{\n{lines}}};", frame.name);
                }
            }
            let mut lines = Vec::new();
            match frame.kind {
                FrameKind::Inst => self.instance_fields(&mut needs, plan, &mut lines),
                FrameKind::Item => lines.push("mos_block block".to_owned()),
                FrameKind::Shown => lines.push("mos_shown shown".to_owned()),
            }
            self.cell_fields(&mut needs, plan, at, &mut lines);
            if let Some(key) = kept_key(self.cx.program, plan, at) {
                let c_type = self.cx.ty(&mut needs, key.expr.ty).to_owned();
                lines.push(declared(&c_type, KEY));
            }
            if at == 0 {
                self.other_fields(&mut needs, plan, &mut lines);
            }
            if (plan.frames.iter()).any(|f| f.kind == FrameKind::Shown && f.up == at) {
                lines.push("mos_shows shows".into());
            }
            let nodes: Vec<&str> = (written.get(at).iter())
                .flat_map(|w| w.nodes.iter().map(String::as_str))
                .collect();
            if !nodes.is_empty() {
                lines.push(format!("mos_node {}", nodes.join(", ")));
            }
            self.piece_fields(&mut needs, plan, &frame.views, &mut lines);
            let body: String = lines.iter().map(|l| format!("  {l};\n")).collect();
            _ = writeln!(text, "struct {} {{\n{body}}};", frame.name);
        }
        out.need_all(cx, &needs);
        out.push(&text);
    }

    /// The first fields of an instance.
    pub(super) fn instance_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        lines: &mut Vec<String>,
    ) {
        lines.push("mos_inst inst".into());
        if let Some(implements) = &plan.comp.implements {
            if self.only(implements.service).is_none() {
                let name = &self.service_names[implements.service];
                needs.add(Item::Calls(implements.service));
                lines.push(format!("const {name}_calls *calls"));
            }
            lines.push("mos_source source".into());
            if plan.may_stop != 0 {
                lines.push("uint32_t heard".into());
            }
        }
        if plan.shared() != 0 {
            lines.push(format!("bool is_old[{}]", plan.shared()));
        }
        if !plan.events.is_empty() {
            lines.push(format!("const {}_events *on", plan.name));
        }
        if plan.is_dressed {
            lines.push(DRESS.into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            lines.push("void *cx".into());
        }
        if plan.has_given() {
            lines.push("uint32_t given".into());
        }
        if plan.seeks_root() {
            lines.push("mos_node asked".into());
        }
        if plan.uses_size {
            lines.push("mos_size size".into());
            lines.push("bool has_size".into());
        }
        for (to, field) in &plan.links {
            lines.push(match to {
                LinkTo::Around => format!("mos_around *{field}"),
                LinkTo::Context(context) => {
                    needs.add(Item::Context(*context));
                    format!("{} *{field}", self.context_names[*context])
                }
                LinkTo::Service(service) => {
                    format!("{} *{field}", self.service_ty(needs, *service))
                }
            });
            lines.push(format!("mos_link link_{field}"));
        }
    }

    pub(super) fn cell_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        at: usize,
        lines: &mut Vec<String>,
    ) {
        for (cell, of) in plan.comp.cells.iter_enumerated() {
            let how = &plan.cells[cell];
            if how.frame != at
                || how.field.is_empty()
                || how.how == How::Fresh
                || matches!(of.kind, CellKind::SelfWidth | CellKind::SelfHeight)
            {
                continue;
            }
            let c_type = self.cx.ty(needs, of.ty).to_owned();
            lines.push(declared(&c_type, &how.field));
            if self.can_be_missing(plan, cell) && self.needs_flag(of.ty) {
                lines.push(format!("bool {}", flag_of(plan, cell)));
            }
        }
    }

    /// What `watch` and `async computed` need.
    pub(super) fn other_fields(&self, needs: &mut Needs, plan: &Plan<'p>, lines: &mut Vec<String>) {
        let cx = self.cx;
        for (watch, name) in plan.comp.watches.iter().zip(&plan.watches) {
            let ty = watch.value.expr.ty;
            let c_type = cx.ty(needs, ty).to_owned();
            lines.push(declared(&c_type, name));
            if super::plan::waits(cx, plan.id, &watch.value) && self.needs_flag(ty) {
                lines.push(format!("bool has_{name}"));
            }
            if cx.program.funcs[watch.func].is_async {
                lines.push(format!("mos_run {name}_run"));
            }
        }
        for load in &plan.loads {
            lines.push(format!("bool reload_{}", plan.cells[load.cell].field));
            lines.push(format!("mos_run {}_run", load.name));
            if load.only_computes {
                lines.push(format!("mos_late {}_late", load.name));
            }
            if load.waits {
                lines.push(format!("bool {}_started", load.name));
            }
            for (i, input) in load.inputs.iter().enumerate() {
                let ty = plan.comp.cells[*input].ty;
                let c_type = cx.ty(needs, ty).to_owned();
                lines.push(declared(&c_type, &format!("{}_for_{i}", load.name)));
                if self.needs_flag(ty) {
                    lines.push(format!("bool has_{}_for_{i}", load.name));
                }
                if self.cell_can_stop(plan.id, *input) {
                    lines.push(format!("bool lacks_{}_for_{i}", load.name));
                }
            }
        }
    }

    pub(super) fn layer_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        layer: &LayerPiece<'p>,
        lines: &mut Vec<String>,
    ) {
        for gesture in &layer.gestures {
            self.use_fields(needs, plan, gesture, lines);
        }
        if let Some(wait) = &layer.wait {
            lines.push(format!("mos_frame *{wait}"));
        }
        if let Some(spot) = layer.spot {
            let field = &plan.spots[spot].field;
            lines.push(format!("mos_around *{field}"));
            lines.push(format!("mos_link link_{field}"));
        }
    }

    pub(super) fn use_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        usage: &UsePiece<'p>,
        lines: &mut Vec<String>,
    ) {
        let Some(child) = self.plan_of(usage.usage.comp) else {
            return;
        };
        needs.add(Item::InstName(child.id));
        lines.push(format!("{} *{}", child.name, usage.name));
        if let Some(outer) = &usage.outer {
            if child.frames[0].yields != Yield::One {
                lines.push(format!("uint32_t {}_layer", usage.name));
            }
            self.layer_fields(needs, plan, outer, lines);
        }
    }

    pub(super) fn piece_fields(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        views: &[Piece<'p>],
        lines: &mut Vec<String>,
    ) {
        for piece in views {
            match piece {
                Piece::Node(node) => {
                    self.layer_fields(needs, plan, &node.layer, lines);
                    if let Some(inner) = &node.inner {
                        self.use_fields(needs, plan, inner, lines);
                    }
                    self.piece_fields(needs, plan, &node.children, lines);
                }
                Piece::Comp(usage) => self.use_fields(needs, plan, usage, lines),
                Piece::Choice(choice) => {
                    lines.push(format!("uint8_t {}", choice.name));
                    for branch in &choice.branches {
                        self.piece_fields(needs, plan, &branch.views, lines);
                    }
                }
                Piece::For(each) => {
                    if each.lazy {
                        let list = format!("{}_list", plan.frames[each.frame].name);
                        lines.push(format!("mos_lazy {}", each.name));
                        lines.push(format!("struct {list} {}_in", each.name));
                    } else {
                        lines.push(format!("mos_each {}", each.name));
                    }
                }
                Piece::Slot(slot) => lines.push(format!("mos_slot {}", slot.name)),
                Piece::Provide(provide) => {
                    match provide.what {
                        Provides::Context(context, _) => {
                            needs.add(Item::Context(context));
                            lines.push(format!("{} {}", self.context_names[context], provide.name));
                        }
                        Provides::Service(_, of) => {
                            if let Some(child) = self.plan_of(of.comp) {
                                needs.add(Item::InstName(child.id));
                                lines.push(format!("{} *{}", child.name, provide.name));
                            }
                        }
                    }
                    self.piece_fields(needs, plan, &provide.views, lines);
                }
            }
        }
    }

    /// The parameters of a block that is shown.
    pub(super) fn block_params(&self, plan: &Plan<'p>, frame: &Frame<'p>) -> Vec<CellId> {
        match (frame.kind, frame.block) {
            (FrameKind::Shown, Some(block)) => plan.comp.blocks[block].params.clone(),
            _ => Vec::new(),
        }
    }
}

/// The function that a use of a component gives, which is called with each new root view, and with 0 before one goes.
pub(super) const DRESS: &str = "void (*dress)(void *cx, mos_frame *at, mos_node root)";
