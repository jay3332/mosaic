//! Changes views of a program.

use std::collections::HashMap;

use mosaic_abi::{Axis, NodeKind, Overflow, PropId};
use mosaic_base::{Idx, Span, Symbol};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{
    Attr, BlockId, Code, CompId, CompUse, Const, Conversion, Expr, ExprKind, Node, Program,
    TokenId, TyId, TypeTable, View,
};

/// The cases of a size.
const SHARE: u32 = 2;
const LENGTH: u32 = 3;

/// What becomes of a view.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Change {
    /// `overflow: .ellipsis`
    Ellipsis,
    /// `min_width: 0px`
    MayBeNarrow,
    /// `width: a` becomes `width: .fill, max_width: a`.
    WidthIsLimit,
    /// `height: a` becomes `min_height: a`.
    HeightIsLeast,
    /// `Row` becomes `Flow`.
    Flow,
    /// It is put into a `Scroll`.
    Scroll(Axis),
    /// Some lengths become another token.
    Token(&'static [PropId], TokenId),
}

/// The name for a string among views, which has none in paths.
pub(super) fn name_of_string(at: Span) -> String {
    format!("{STRING}{at:?}")
}

/// Whether this name is from [`name_of_string`].
pub(super) fn is_string(view: &str) -> bool {
    view.starts_with(STRING)
}

const STRING: &str = "a string at ";

/// Changes a view of a component, which is named as in paths of examples: `Text#2`. False if there is nothing like that.
pub(super) fn apply(program: &mut Program, comp: CompId, view: &str, change: &Change) -> bool {
    let names = program.comps.iter().map(|comp| comp.name).collect();
    let mut changer = Changer {
        names,
        counts: HashMap::new(),
        view,
        change,
        is_done: false,
        wraps: false,
    };
    write::walk_component(&mut changer, &mut program.comps[comp]);
    changer.is_done
}

struct Changer<'a> {
    names: Vec<Symbol>,
    /// Counts views in the same order as [`crate::scene::Names`].
    counts: HashMap<String, u32>,
    view: &'a str,
    change: &'a Change,
    is_done: bool,
    /// The view that was just walked has to be put into another one.
    wraps: bool,
}

impl Changer<'_> {
    fn is_it(&mut self, kind: &str) -> bool {
        let count = self.counts.entry(kind.into()).or_default();
        *count += 1;
        self.view == format!("{kind}#{count}")
    }
}

impl VisitorMut for Changer<'_> {
    fn view(&mut self, block: BlockId, view: &mut View) {
        if let View::Slot { value, span } = view
            && let ExprKind::Convert(Conversion::TextView, text) = &value.expr.kind
            && self.view == name_of_string(*span)
        {
            let text = Code {
                expr: (**text).clone(),
                ..value.clone()
            };
            let mut node = node(NodeKind::Text, PropId::Text, text);
            node.span = *span;
            self.is_done = set(&mut node.attrs, self.change);
            *view = View::Node(Box::new(node));
            return;
        }
        write::walk_view(self, block, view);
        if std::mem::take(&mut self.wraps)
            && let Change::Scroll(axis) = self.change
        {
            let inner = std::mem::replace(view, View::Node(Box::new(scroll(*axis))));
            let View::Node(outer) = view else {
                unreachable!("it was just put there")
            };
            let mut inner = inner;
            match &mut inner {
                View::Node(node) => {
                    outer.span = node.span;
                    outer.is_root = std::mem::take(&mut node.is_root);
                }
                View::Comp(usage) => outer.span = usage.span,
                _ => {}
            }
            outer.children.push(inner);
        }
    }

    fn node(&mut self, block: BlockId, node: &mut Node) {
        let mut wraps = false;
        if self.is_it(node.kind.name()) {
            self.is_done = match self.change {
                Change::Scroll(_) => {
                    wraps = true;
                    true
                }
                Change::Flow => {
                    let is_row = node.kind == NodeKind::Row;
                    if is_row {
                        node.kind = NodeKind::Flow;
                    }
                    is_row
                }
                change => set(&mut node.attrs, change),
            };
        }
        write::walk_node(self, block, node);
        // Not before, or a view inside of it would be taken for it.
        self.wraps = wraps;
    }

    fn comp_use(&mut self, usage: &mut CompUse) {
        let mut wraps = false;
        let name = self.names[usage.comp.index()];
        if self.is_it(name.as_str()) {
            self.is_done = match self.change {
                Change::Scroll(_) => {
                    wraps = true;
                    true
                }
                Change::Flow => false,
                change => set(&mut usage.outer, change),
            };
        }
        write::walk_comp_use(self, usage);
        self.wraps = wraps;
    }
}

fn scroll(axis: Axis) -> Node {
    let axis = ExprKind::Variant(axis as u32, Vec::new());
    node(
        NodeKind::Scroll,
        PropId::Axis,
        constant(axis, TypeTable::ERROR),
    )
}

/// A view with one property.
fn node(kind: NodeKind, prop: PropId, value: Code) -> Node {
    Node {
        kind,
        comp: None,
        attrs: vec![Attr { prop, value }],
        rules: Vec::new(),
        handlers: Vec::new(),
        gestures: Vec::new(),
        is_root: false,
        children: Vec::new(),
        span: Span::default(),
    }
}

fn put(attrs: &mut Vec<Attr>, prop: PropId, value: Code) {
    match attrs.iter_mut().find(|attr| attr.prop == prop) {
        Some(attr) => attr.value = value,
        None => attrs.push(Attr { prop, value }),
    }
}

fn constant(kind: ExprKind, ty: TyId) -> Code {
    Code::constant(Expr::new(kind, ty, Default::default()))
}

fn number(value: f64) -> ExprKind {
    ExprKind::Const(Const::Float(value))
}

/// Takes a size that is a length away, as a plain length.
fn take_length(attrs: &mut Vec<Attr>, prop: PropId) -> Option<Code> {
    let at = attrs.iter().position(|attr| attr.prop == prop)?;
    let mut code = attrs[at].value.clone();
    while let ExprKind::Some(inner) = code.expr.kind {
        code.expr = *inner;
    }
    code.expr = match code.expr.kind {
        ExprKind::Variant(LENGTH, mut parts) if parts.len() == 1 => parts.remove(0),
        _ => return None,
    };
    attrs.remove(at);
    Some(code)
}

/// Changes the attributes of a view. False if it hasn't got what the change is about.
fn set(attrs: &mut Vec<Attr>, change: &Change) -> bool {
    match change {
        Change::Ellipsis => {
            let value = ExprKind::Variant(Overflow::Ellipsis as u32, Vec::new());
            put(attrs, PropId::Overflow, constant(value, TypeTable::ERROR));
        }
        Change::MayBeNarrow => {
            let zero = constant(number(0.0), TypeTable::FLOAT);
            put(attrs, PropId::MinWidth, zero);
        }
        Change::WidthIsLimit => {
            let Some(width) = take_length(attrs, PropId::Width) else {
                return false;
            };
            let one = Expr::new(number(1.0), TypeTable::FLOAT, Default::default());
            let share = ExprKind::Variant(SHARE, vec![one]);
            put(attrs, PropId::Width, constant(share, TypeTable::ERROR));
            put(attrs, PropId::MaxWidth, width);
        }
        Change::HeightIsLeast => {
            let Some(height) = take_length(attrs, PropId::Height) else {
                return false;
            };
            put(attrs, PropId::MinHeight, height);
        }
        Change::Token(props, token) => {
            for prop in *props {
                let ty = attrs.iter().find(|attr| attr.prop == *prop);
                let Some(ty) = ty.map(|attr| attr.value.expr.ty) else {
                    return false;
                };
                put(attrs, *prop, constant(ExprKind::Token(*token), ty));
            }
        }
        Change::Flow | Change::Scroll(_) => return false,
    }
    true
}
