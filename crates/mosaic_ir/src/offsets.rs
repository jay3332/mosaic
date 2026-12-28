//! Offsets in parts of a view's own size, in programs that have none.
//!
//! `offset_x` is a length and a part, and gives both properties wherever it stands: a rule with a length alone also ends the
//! part from before. Most programs never have a part. Then nothing has to say so.

use mosaic_abi::PropId;

use crate::visit::{Visitor, VisitorMut, read, write};
use crate::{Attr, BlockId, CompUse, Const, Expr, ExprKind, Node, Program, Rule};

/// Takes all parts of offsets out of a program if every one is 0.
pub fn drop_idle(program: &mut Program) {
    let mut finder = Finder::default();
    read::walk_program(&mut finder, program);
    if finder.is_any && !finder.is_used {
        write::walk_program(&mut Dropper, program);
    }
}

fn is_part(attr: &Attr) -> bool {
    matches!(attr.prop, PropId::OffsetXPart | PropId::OffsetYPart)
}

/// Whether a value is 0 in every case.
fn is_zero(value: &Expr) -> bool {
    match &value.kind {
        ExprKind::Const(Const::Float(x)) => *x == 0.0,
        ExprKind::Block(_, Some(last)) => is_zero(last),
        ExprKind::If(_, then, Some(or_else)) => is_zero(then) && is_zero(or_else),
        ExprKind::Match(_, arms) => arms.iter().all(|arm| is_zero(&arm.body)),
        _ => false,
    }
}

#[derive(Default)]
struct Finder {
    is_any: bool,
    is_used: bool,
}

impl Visitor for Finder {
    fn attr(&mut self, attr: &Attr) {
        if is_part(attr) {
            self.is_any = true;
            self.is_used |= !is_zero(&attr.value.expr);
        }
        self.code(&attr.value);
    }
}

struct Dropper;

impl VisitorMut for Dropper {
    fn node(&mut self, block: BlockId, node: &mut Node) {
        node.attrs.retain(|attr| !is_part(attr));
        write::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &mut CompUse) {
        usage.outer.retain(|attr| !is_part(attr));
        write::walk_comp_use(self, usage);
    }

    fn rule(&mut self, rule: &mut Rule) {
        rule.attrs.retain(|attr| !is_part(attr));
        write::walk_rule(self, rule);
    }
}
