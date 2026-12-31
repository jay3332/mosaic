//! Where a handler for `key` belongs to a text field: `TextField(on key(k) => …)`.
//!
//! A key that types text goes to the field with the focus before it goes to the views around that. Whoever writes `on key` into the call of a
//! `TextField` means the field, although the handler is on the outermost view of the component, with the name and the outline in it. So the
//! engines have to know those views, and this gives them [`PropId::FieldKeys`].
//!
//! A component is a field if it has an event `change`, and exactly one text field among the views that it writes: a `TextInput`, or a component
//! that is a field itself. A form has several, and a page has no `change`.

use mosaic_abi::{EventId, NodeKind, PropId};
use mosaic_base::{Idx, Span};

use crate::visit::read::{self, Visitor};
use crate::visit::write::{self, VisitorMut};
use crate::{
    Attr, BlockId, CellKind, CompId, CompKind, CompUse, Component, Const, Expr, ExprKind, FuncBody,
    FuncId, Handler, HandlerEvent, Program, TypeTable, View,
};

/// Marks the uses of fields that have a handler for `key`. The optimizer can leave out a field or write one in the place of its component, so this
/// is done before it, and only once.
pub(crate) fn mark(program: &mut Program) {
    let is_new = |comp: &Component| comp.uses_size.is_none();
    if !program.comps.iter().any(is_new) {
        return;
    }
    let mut look = Look {
        program,
        known: vec![None; program.comps.len()],
        inside: Vec::new(),
    };
    let fields: Vec<bool> = (program.comps.indices())
        .map(|id| look.is_field(id))
        .collect();
    if !fields.contains(&true) {
        return;
    }
    let gestures: Vec<bool> = (program.comps.iter())
        .map(|comp| match &comp.kind {
            CompKind::Gesture { phases, .. } => phases.iter().any(|phase| hears_keys(phase)),
            _ => false,
        })
        .collect();
    let mut marks = Marks { fields, gestures };
    for comp in program.comps.iter_mut().filter(|comp| is_new(comp)) {
        marks.component(comp);
    }
    for func in program.funcs.iter_mut() {
        marks.func(func);
    }
}

fn hears_keys(handlers: &[Handler]) -> bool {
    (handlers.iter()).any(|handler| handler.event == HandlerEvent::Scene(EventId::Key))
}

/// Finds the components that are fields.
struct Look<'a> {
    program: &'a Program,
    known: Vec<Option<bool>>,
    /// Functions that are being looked at.
    inside: Vec<FuncId>,
}

impl Look<'_> {
    fn is_field(&mut self, id: CompId) -> bool {
        if let Some(known) = self.known[id.index()] {
            return known;
        }
        // One that shows itself isn't one because of that.
        self.known[id.index()] = Some(false);
        let comp = &self.program.comps[id];
        let changes = comp.events.iter().any(|event| event.name == "change");
        let is_field = changes && !comp.blocks.is_empty() && self.in_block(comp, BlockId(0)) == 1;
        self.known[id.index()] = Some(is_field);
        is_field
    }

    /// How many fields a block can show at once. All that are more than one are 2, here and below.
    fn in_block(&mut self, comp: &Component, block: BlockId) -> u8 {
        let block = &comp.blocks[block];
        let mut count = 0;
        for cell in &block.lets {
            if let CellKind::Let(code) = &comp.cells[*cell].kind {
                count += self.in_views(comp, &code.expr);
            }
        }
        for view in &block.views {
            count = (count + self.in_view(comp, view)).min(2);
        }
        count.min(2)
    }

    fn in_view(&mut self, comp: &Component, view: &View) -> u8 {
        let count = match view {
            View::Node(node) => {
                let mut count = u8::from(node.kind == NodeKind::TextInput);
                if let Some(usage) = &node.comp {
                    count += self.in_use(comp, usage);
                }
                for child in &node.children {
                    count = (count + self.in_view(comp, child)).min(2);
                }
                count
            }
            View::Comp(usage) => self.in_use(comp, usage),
            View::If { then, or_else, .. } => {
                let other = or_else.map_or(0, |block| self.in_block(comp, block));
                self.in_block(comp, *then).max(other)
            }
            View::Match { arms, .. } => {
                let counts = arms.iter().map(|arm| self.in_block(comp, arm.body));
                counts.max().unwrap_or(0)
            }
            View::For { body, .. } => 2 * self.in_block(comp, *body),
            View::Slot { value, .. } => self.in_views(comp, &value.expr),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.in_block(comp, *body)
            }
        };
        count.min(2)
    }

    /// Those of a component that is used, and those that are written into its slots.
    fn in_use(&mut self, comp: &Component, usage: &CompUse) -> u8 {
        let mut count = u8::from(self.is_field(usage.comp));
        for (_, code) in &usage.props {
            count = (count + self.in_views(comp, &code.expr)).min(2);
        }
        count
    }

    /// Those in the views that an expression makes.
    fn in_views(&mut self, comp: &Component, e: &Expr) -> u8 {
        let mut made = Made {
            look: self,
            comp,
            count: 0,
        };
        made.expr(e);
        made.count
    }

    /// Those in the views that a function gives.
    fn in_func(&mut self, comp: &Component, id: FuncId) -> u8 {
        let func = &self.program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            return 0;
        };
        if func.ret != TypeTable::VIEW || self.inside.contains(&id) {
            return 0;
        }
        self.inside.push(id);
        let count = self.in_views(comp, body);
        self.inside.pop();
        count
    }
}

/// Counts the fields in the views that an expression makes.
struct Made<'l, 'a, 'c> {
    look: &'l mut Look<'a>,
    comp: &'c Component,
    count: u8,
}

impl Visitor for Made<'_, '_, '_> {
    fn expr(&mut self, e: &Expr) {
        let comp = self.comp;
        let more = match &e.kind {
            ExprKind::ViewBlock(block) => {
                let count = self.look.in_block(comp, *block);
                // With parameters it can be shown again and again.
                match comp.blocks[*block].params.is_empty() {
                    true => count,
                    false => 2 * count,
                }
            }
            ExprKind::Closure(func, _) => 2 * self.look.in_func(comp, *func),
            ExprKind::Call(func, ..) => self.look.in_func(comp, *func),
            ExprKind::MakeView(usage) => self.look.in_use(comp, usage),
            _ => 0,
        };
        self.count = (self.count + more).min(2);
        // What a component is given is counted with it.
        if !matches!(e.kind, ExprKind::MakeView(_)) {
            read::walk_expr(self, e);
        }
    }
}

/// Gives the property to uses of fields.
struct Marks {
    fields: Vec<bool>,
    /// The gestures that hear of keys.
    gestures: Vec<bool>,
}

impl VisitorMut for Marks {
    fn comp_use(&mut self, usage: &mut CompUse) {
        let mut gestures = usage.outer_gestures.iter();
        if self.fields[usage.comp.index()]
            && (usage.outer.iter()).all(|attr| attr.prop != PropId::FieldKeys)
            && (hears_keys(&usage.outer_handlers)
                || gestures.any(|gesture| self.gestures[gesture.comp.index()]))
        {
            let yes = Expr::new(
                ExprKind::Const(Const::Bool(true)),
                TypeTable::BOOL,
                Span::default(),
            );
            (usage.outer).push(Attr::constant(PropId::FieldKeys, yes));
        }
        write::walk_comp_use(self, usage);
    }
}
