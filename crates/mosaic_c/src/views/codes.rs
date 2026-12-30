//! Walks over the code of a component.

use std::collections::BTreeSet;

use mosaic_abi::ValueKind;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellKind, Code, CompId, Component, Expr, ExprKind, FuncId, Program, ServiceId, TokenId,
};

use super::plan::{How, LayerPiece, On, Piece, Plan, Provides, UsePiece};
use super::reads::{self, Reads};
use crate::context::Cx;
use crate::maps::HashSet;

/// What the code of a component uses besides its cells, anywhere in it.
#[derive(Default)]
pub(crate) struct Used {
    pub services: BTreeSet<ServiceId>,
    pub theme: bool,
}

/// Something in the views of a component that has to be looked at again when it changes.
#[derive(Clone, Copy)]
pub(crate) enum Look<'a> {
    Code(&'a Code),
    /// The value of a slot, and whether it can be missing.
    Slot(&'a Expr, bool),
    /// The width of the instance.
    Width,
}

impl Look<'_> {
    /// What it reads.
    pub fn reads(self, program: &Program, comp: CompId) -> Reads {
        match self {
            Self::Code(code) => reads::of(program, comp, &code.expr),
            Self::Slot(expr, may_miss) => reads::of_slot(program, comp, expr, may_miss),
            Self::Width => Reads::width(),
        }
    }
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
    fn attr(&mut self, attr: &mosaic_ir::Attr) {
        let e = super::style::bare(&attr.value.expr);
        let may_miss = matches!(self.cx.program.types.get(e.ty), mosaic_ir::Ty::Optional(_));
        reads::each_computed(e, may_miss, &mut |_| {}, &mut |e| self.expr(e));
    }
}

/// Whether somebody can notice that a service is made, or when, if nobody reads it: it does something by itself, making it can stop the program, or its
/// first values aren't always the same.
pub(crate) fn is_noticed(cx: &Cx, service: ServiceId, seen: &mut Vec<ServiceId>) -> bool {
    if seen.contains(&service) {
        return false;
    }
    seen.push(service);
    let of = |comp: &&Component| {
        (comp.implements.as_ref()).is_some_and(|implements| implements.service == service)
    };
    cx.program.comps.iter().filter(of).any(|comp| {
        !comp.mounts.is_empty()
            || !comp.watches.is_empty()
            || (comp.cells.iter()).any(|cell| match &cell.kind {
                CellKind::Async { .. } => true,
                CellKind::State(code) => !is_plain(&code.expr),
                _ => false,
            })
            || (comp.consumes.iter()).any(|service| is_noticed(cx, *service, seen))
    })
}

/// Whether a value is made of constants only.
fn is_plain(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Const(_) | ExprKind::None | ExprKind::Global(_) => true,
        ExprKind::Some(a) | ExprKind::Convert(_, a) => is_plain(a),
        ExprKind::Struct(parts)
        | ExprKind::Tuple(parts)
        | ExprKind::Variant(_, parts)
        | ExprKind::List(parts) => parts.iter().all(is_plain),
        _ => false,
    }
}

/// The tokens that these components choose for slots, and whether it is for a thing in space.
pub(crate) fn chosen_tokens(
    program: &Program,
    comps: &HashSet<CompId>,
) -> BTreeSet<(TokenId, bool)> {
    struct Find(BTreeSet<(TokenId, bool)>);
    impl Visitor for Find {
        fn attr(&mut self, attr: &mosaic_ir::Attr) {
            let e = super::style::bare(&attr.value.expr);
            let in_space = attr.prop.kind() == ValueKind::Numbers;
            let mut add = |token| _ = self.0.insert((token, in_space));
            reads::each_computed(e, false, &mut add, &mut |_| {});
            read::walk_code(self, &attr.value);
        }
    }
    let mut find = Find(BTreeSet::new());
    for comp in comps {
        find.component(&program.comps[*comp]);
    }
    find.0
}

/// Calls `look` with what each code reads whose result the views of a component show.
pub(crate) fn each_shown(cx: &Cx, plan: &Plan, look: &mut dyn FnMut(&Reads)) {
    for (at, frame) in plan.frames.iter().enumerate() {
        in_frame(cx, plan, at, &frame.views, look);
    }
    if let mosaic_ir::CompKind::Layout(func) | mosaic_ir::CompKind::Draw(func) = plan.comp.kind {
        let func = super::pixel::looks_with(plan.comp, func);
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
    each_piece(views, &mut |of| look(&of.reads(cx.program, plan.id)));
    for (cell, of) in plan.comp.cells.iter_enumerated() {
        if let mosaic_ir::CellKind::Let(value) = &of.kind
            && matches!(plan.cells[cell].how, How::Let | How::Kept)
            && plan.cells[cell].frame == frame
        {
            look(&reads::of(cx.program, plan.id, &value.expr));
        }
    }
}

fn each_layer(layer: &LayerPiece, look: &mut dyn FnMut(Look)) {
    for slot in &layer.made.slots {
        look(match slot.source {
            mosaic_ir::style::Source::Code { expr, .. } => Look::Slot(expr, slot.some.is_some()),
            mosaic_ir::style::Source::SelfWidth(_) => Look::Width,
        });
    }
    layer
        .theme
        .into_iter()
        .for_each(|code| look(Look::Code(code)));
    if let Some(carry) = layer.carry.filter(|carry| carry.is_optional) {
        look(Look::Code(carry.value));
    }
    for gesture in &layer.gestures {
        each_use(gesture, look);
    }
}

pub(crate) fn each_use(usage: &UsePiece, look: &mut dyn FnMut(Look)) {
    usage
        .usage
        .props
        .iter()
        .for_each(|(_, code)| look(Look::Code(code)));
    if let Some(outer) = &usage.outer {
        each_layer(outer, look);
    }
}

/// Calls `look` with every code of these views, but not with those of the items in a `for`, which have a frame of their own.
pub(crate) fn each_piece(pieces: &[Piece], look: &mut dyn FnMut(Look)) {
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
                    On::If(code) => look(Look::Code(code)),
                    On::Match(code, arms) => {
                        look(Look::Code(code));
                        arms.iter()
                            .filter_map(|a| a.guard.as_ref())
                            .for_each(|code| look(Look::Code(code)));
                    }
                    On::Size => look(Look::Width),
                }
                choice
                    .branches
                    .iter()
                    .for_each(|b| each_piece(&b.views, look));
            }
            Piece::For(each) => {
                look(Look::Code(each.iter));
                each.key.into_iter().for_each(|code| look(Look::Code(code)));
            }
            Piece::Slot(slot) => look(Look::Code(slot.value)),
            Piece::Provide(provide) => {
                match provide.what {
                    Provides::Context(_, code) => look(Look::Code(code)),
                    Provides::Service(_, provided) => provided
                        .props
                        .iter()
                        .for_each(|(_, code)| look(Look::Code(code))),
                }
                each_piece(&provide.views, look);
            }
        }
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
