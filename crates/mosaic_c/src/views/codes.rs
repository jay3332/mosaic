//! Walks over the code of a component.

use std::collections::BTreeSet;

use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Code, CompId, Expr, ExprKind, FuncBody, FuncId, Program, ServiceId};

use super::plan::{LayerPiece, On, Piece, Plan, Provides, UsePiece};
use super::reads::{self, Reads};
use crate::context::Cx;
use crate::maps::HashSet;

/// What the code of a component uses besides its cells, anywhere in it.
#[derive(Default)]
pub(crate) struct Used {
    pub services: BTreeSet<ServiceId>,
    pub theme: bool,
}

/// What an instance of a component needs to have at hand.
pub(crate) fn uses_of(cx: &Cx, comp: CompId) -> Used {
    let mut find = FindUses {
        cx,
        found: Used::default(),
        funcs: HashSet::default(),
    };
    find.component(&cx.program.comps[comp]);
    find.found
}

struct FindUses<'c, 'p> {
    cx: &'c Cx<'p>,
    found: Used,
    funcs: HashSet<FuncId>,
}

impl Visitor for FindUses<'_, '_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<mosaic_ir::TyId>>) {
        if self.funcs.insert(*id)
            && let Some(body) = self.cx.body(*id)
        {
            self.expr(body);
        }
    }
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Token(_) => self.found.theme = true,
            ExprKind::ServiceCell(service, _) => _ = self.found.services.insert(*service),
            ExprKind::CallService(service, method, _) => {
                match self
                    .cx
                    .services
                    .function(self.cx.program, *service, *method)
                {
                    Some(func) => self.func_id(&func, None),
                    None => _ = self.found.services.insert(*service),
                }
            }
            _ => {}
        }
        read::walk_expr(self, e);
    }
}

/// Calls `look` with what each code reads whose result the views of a component show.
pub(crate) fn each_shown(cx: &Cx, plan: &Plan, look: &mut dyn FnMut(&Reads)) {
    for (at, frame) in plan.frames.iter().enumerate() {
        in_frame(cx, plan, at, &frame.views, look);
    }
    if let mosaic_ir::CompKind::Layout(func) | mosaic_ir::CompKind::Draw(func) = plan.comp.kind {
        look(&reads::of_func(cx.program, plan.id, func));
    }
    if matches!(plan.comp.kind, mosaic_ir::CompKind::Platform(_)) {
        for prop in &plan.comp.props {
            look(&reads::of_cell(cx.program, plan.id, prop.cell));
        }
    }
}

/// The same for one frame.
pub(crate) fn in_frame(
    cx: &Cx,
    plan: &Plan,
    frame: usize,
    views: &[Piece],
    look: &mut dyn FnMut(&Reads),
) {
    each_piece(views, &mut |code| {
        look(&match code {
            Some(code) => reads::of(cx.program, plan.id, &code.expr),
            None => Reads::width(),
        });
    });
    for (cell, of) in plan.comp.cells.iter_enumerated() {
        if let mosaic_ir::CellKind::Let(value) = &of.kind
            && frame > 0
            && plan.cells[cell].frame == frame
        {
            look(&reads::of(cx.program, plan.id, &value.expr));
        }
    }
}

fn each_layer(layer: &LayerPiece, look: &mut dyn FnMut(Option<&Code>)) {
    for slot in &layer.made.slots {
        look(match slot.source {
            mosaic_ir::style::Source::Code { code, .. } => Some(code),
            mosaic_ir::style::Source::SelfWidth(_) => None,
        });
    }
    layer.theme.into_iter().for_each(|code| look(Some(code)));
    for gesture in &layer.gestures {
        each_use(gesture, look);
    }
}

pub(crate) fn each_use(usage: &UsePiece, look: &mut dyn FnMut(Option<&Code>)) {
    usage
        .usage
        .props
        .iter()
        .for_each(|(_, code)| look(Some(code)));
    if let Some(outer) = &usage.outer {
        each_layer(outer, look);
    }
}

/// Calls `look` with every code of these views, but not with those of the items in a `for`, which have a frame of their own.
pub(crate) fn each_piece(pieces: &[Piece], look: &mut dyn FnMut(Option<&Code>)) {
    for piece in pieces {
        match piece {
            Piece::Node(node) => {
                each_layer(&node.layer, look);
                if let Some(inner) = &node.inner {
                    each_use(inner, look);
                }
                each_piece(&node.children, look);
            }
            Piece::Comp(usage) => each_use(usage, look),
            Piece::Choice(choice) => {
                match choice.on {
                    On::If(code) => look(Some(code)),
                    On::Match(code, arms) => {
                        look(Some(code));
                        arms.iter()
                            .filter_map(|a| a.guard.as_ref())
                            .for_each(|code| look(Some(code)));
                    }
                    On::Size => look(None),
                }
                choice
                    .branches
                    .iter()
                    .for_each(|b| each_piece(&b.views, look));
            }
            Piece::For(each) => {
                look(Some(each.iter));
                each.key.into_iter().for_each(|code| look(Some(code)));
            }
            Piece::Slot(slot) => look(Some(slot.value)),
            Piece::Provide(provide) => {
                match provide.what {
                    Provides::Context(_, code) => look(Some(code)),
                    Provides::Service(_, provided) => {
                        provided.props.iter().for_each(|(_, code)| look(Some(code)))
                    }
                }
                each_piece(&provide.views, look);
            }
        }
    }
}

/// The body of a function that is written in Mosaic.
pub(crate) fn body_of(program: &Program, func: FuncId) -> Option<&Expr> {
    match &program.funcs[func].body {
        FuncBody::Expr(body) => Some(body),
        FuncBody::Kernel(kernel) => body_of(program, program.kernels[*kernel].reference),
        _ => None,
    }
}

/// Calls `look` with the position of each value for a context that these views provide, without those in items.
pub(crate) fn each_provided(pieces: &[Piece], look: &mut dyn FnMut(u32, &Code)) {
    for piece in pieces {
        match piece {
            Piece::Node(node) => each_provided(&node.children, look),
            Piece::Choice(choice) => {
                (choice.branches.iter()).for_each(|b| each_provided(&b.views, look));
            }
            Piece::Provide(provide) => {
                if let Provides::Context(_, code) = provide.what {
                    look(provide.pos, code);
                }
                each_provided(&provide.views, look);
            }
            _ => {}
        }
    }
}

/// Calls `look` with every `provide` in the views of a frame, in the order of the source.
pub(crate) fn each_provide<'a, 'p>(
    pieces: &'a [Piece<'p>],
    look: &mut dyn FnMut(&'a super::plan::ProvidePiece<'p>),
) {
    for piece in pieces {
        match piece {
            Piece::Node(node) => each_provide(&node.children, look),
            Piece::Choice(choice) => {
                (choice.branches.iter()).for_each(|b| each_provide(&b.views, look));
            }
            Piece::Provide(provide) => {
                look(provide);
                each_provide(&provide.views, look);
            }
            _ => {}
        }
    }
}

/// Calls `look` with everything that puts a style on a node.
pub(crate) fn each_style<'a, 'p>(
    pieces: &'a [Piece<'p>],
    look: &mut dyn FnMut(&'a LayerPiece<'p>),
) {
    fn usage<'a, 'p>(of: &'a UsePiece<'p>, look: &mut dyn FnMut(&'a LayerPiece<'p>)) {
        if let Some(outer) = &of.outer {
            look(outer);
            outer.gestures.iter().for_each(|g| usage(g, look));
        }
    }
    for piece in pieces {
        match piece {
            Piece::Node(node) => {
                look(&node.layer);
                node.layer.gestures.iter().for_each(|g| usage(g, look));
                if let Some(inner) = &node.inner {
                    usage(inner, look);
                }
                each_style(&node.children, look);
            }
            Piece::Comp(of) => usage(of, look),
            Piece::Choice(choice) => {
                (choice.branches.iter()).for_each(|b| each_style(&b.views, look));
            }
            Piece::Provide(provide) => each_style(&provide.views, look),
            Piece::For(_) | Piece::Slot(_) => {}
        }
    }
}
