//! Lists that get longer in a window where nothing scrolls. What doesn't fit there is cut off.
//!
//! Only a list that the program itself makes longer counts: a board of four rows stays as it is. And every view around the list has
//! to be known, from the window on. Where one of them has a height of its own or cuts something off, the program decides
//! what is shown.

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::visit::each_expr;
use mosaic_ir::{
    Attr, BinaryOp, BlockId, CellId, CellKind, CompId, CompUse, Expr, ExprKind, FuncBody, FuncId,
    Place, PlaceRoot, PlaceStep, Program, Rule, ServiceId, Ty, TypeTable, View,
};

use super::{LENGTH, has_any};
use crate::hash::Set;

/// How many views are looked at for one window.
const MOST: u32 = 10_000;

/// A component, what it is given, and the one that uses it.
#[derive(Clone, Copy)]
struct Used<'p> {
    comp: CompId,
    by: Option<(&'p CompUse, &'p Self)>,
}

/// A list in a state, or in the fields of one.
struct Kept {
    owner: Owner,
    name: Symbol,
    fields: Vec<u32>,
}

#[derive(Clone, Copy)]
enum Owner {
    Component(CompId, CellId),
    /// What every implementation of the service has.
    Service(ServiceId, u32),
}

struct Growing {
    name: Symbol,
    /// Where it gets longer.
    by: Span,
}

struct Search<'p> {
    program: &'p Program,
    is_library: &'p dyn Fn(Span) -> bool,
    left: u32,
}

/// Finds the first list of each window that nothing scrolls.
pub(super) fn lists_without_scroll(
    program: &Program,
    is_library: &dyn Fn(Span) -> bool,
) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut seen = Set::default();
    for window in program.app.iter().flat_map(|app| &app.windows) {
        let mut search = Search {
            program,
            is_library,
            left: MOST,
        };
        let shown = Used {
            comp: window.comp,
            by: None,
        };
        let Some(list) = search.component(&shown, false) else {
            continue;
        };
        let Some(view) = search.outermost(window.comp) else {
            continue;
        };
        if !seen.insert(view) {
            continue;
        }
        let edit = |span, text: &str| Edit {
            span,
            text: text.into(),
        };
        let edits = vec![
            edit(view.at_start(), "Scroll(width: .fill, height: .fill) { "),
            edit(view.at_end(), " }"),
        ];
        let name = list.name;
        found.push(
            Diagnostic::warning(
                "layout.overflow",
                view,
                format!(
                    "nothing scrolls here, and `{name}` can get longer than the window is high"
                ),
            )
            .label(list.by, "it gets longer here")
            .note("what doesn't fit into a window is cut off, unless it is in a `Scroll`")
            .fix_edits(FixStatus::Likely, "put it into a `Scroll`", edits),
        );
    }
    found
}

/// Whether a condition compares numbers, such as how many there are.
fn counts(cond: &Expr) -> bool {
    let mut found = false;
    each_expr(cond, &mut |e| {
        use BinaryOp::{Ge, Gt, Le, Lt};
        found |= matches!(e.kind, ExprKind::Binary(Lt | Le | Gt | Ge, ..));
    });
    found
}

impl Search<'_> {
    /// The view that a window shows, or that its only component does.
    fn outermost(&self, mut comp: CompId) -> Option<Span> {
        let mut around = vec![comp];
        loop {
            let root = self.program.comps[comp].blocks.iter().next()?;
            let [view] = &root.views[..] else {
                return None;
            };
            match view {
                View::Node(node) => return Some(node.span),
                View::Comp(usage) => {
                    let inner = &self.program.comps[usage.comp];
                    let root = inner.blocks.iter().next().map(|block| &block.views[..]);
                    let goes_on = matches!(root, Some([View::Node(_) | View::Comp(_)]))
                        && !(self.is_library)(inner.span);
                    if !goes_on || around.contains(&usage.comp) {
                        return Some(usage.span);
                    }
                    around.push(usage.comp);
                    comp = usage.comp;
                }
                _ => return None,
            }
        }
    }

    fn component(&mut self, used: &Used<'_>, is_beside: bool) -> Option<Growing> {
        self.block(used, BlockId(0), is_beside)
    }

    fn block(&mut self, used: &Used<'_>, block: BlockId, is_beside: bool) -> Option<Growing> {
        let program = self.program;
        let block = program.comps[used.comp].blocks.get(block)?;
        self.views(used, &block.views, is_beside)
    }

    /// `is_beside` says that the views stand beside or on top of each other, so that more of them aren't higher.
    fn views(&mut self, used: &Used<'_>, views: &[View], is_beside: bool) -> Option<Growing> {
        views
            .iter()
            .find_map(|view| self.view(used, view, is_beside))
    }

    fn view(&mut self, used: &Used<'_>, view: &View, is_beside: bool) -> Option<Growing> {
        self.left = self.left.checked_sub(1)?;
        match view {
            View::Node(node) => {
                let is_beside = match node.kind {
                    NodeKind::Column | NodeKind::Grid | NodeKind::Flow => false,
                    NodeKind::Row | NodeKind::Box => true,
                    _ => return None,
                };
                if self.has_own_height(&node.attrs, &node.rules) {
                    return None;
                }
                self.views(used, &node.children, is_beside)
            }
            View::Comp(usage) => self.usage(used, usage, is_beside),
            View::If {
                cond,
                then,
                or_else,
                ..
            } if !counts(&cond.expr) => {
                let found = self.block(used, *then, is_beside);
                found.or_else(|| self.block(used, (*or_else)?, is_beside))
            }
            View::Match { value, arms, .. } if !counts(&value.expr) => {
                let mut arms = arms.iter().filter(|arm| arm.guard.is_none());
                arms.find_map(|arm| self.block(used, arm.body, is_beside))
            }
            View::For {
                iter, range, body, ..
            } => {
                let list = match range.is_none() && !is_beside && self.takes_room(used.comp, *body)
                {
                    true => self.kept(used, &iter.expr),
                    false => None,
                };
                let growing = list.and_then(|list| {
                    let by = self.longer(&list)?;
                    Some(Growing {
                        name: list.name,
                        by,
                    })
                });
                growing.or_else(|| self.block(used, *body, is_beside))
            }
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.block(used, *body, is_beside)
            }
            View::Slot { value, .. } => self.value(used, &value.expr, is_beside),
            View::If { .. } | View::Match { .. } => None,
        }
    }

    fn usage(&mut self, used: &Used<'_>, usage: &CompUse, is_beside: bool) -> Option<Growing> {
        if is_around(used, usage.comp) || self.has_own_height(&usage.outer, &usage.outer_rules) {
            return None;
        }
        let inner = Used {
            comp: usage.comp,
            by: Some((usage, used)),
        };
        self.component(&inner, is_beside)
    }

    /// The views that a value holds, such as the children that a component is given.
    fn value(&mut self, used: &Used<'_>, value: &Expr, is_beside: bool) -> Option<Growing> {
        match &value.kind {
            ExprKind::Cell(cell) => {
                let (usage, by) = used.by?;
                let (_, given) = usage.props.iter().find(|(prop, _)| prop == cell)?;
                self.value(by, &given.expr, is_beside)
            }
            ExprKind::Some(value) => self.value(used, value, is_beside),
            ExprKind::ViewBlock(block) => self.block(used, *block, is_beside),
            ExprKind::MakeView(usage) => self.usage(used, usage, is_beside),
            _ => None,
        }
    }

    /// Whether something decides how high a view is, besides what is in it and around it.
    fn has_own_height(&self, attrs: &[Attr], rules: &[Rule]) -> bool {
        let of_rules = rules.iter().flat_map(|rule| &rule.attrs);
        let mut heights = attrs
            .iter()
            .chain(of_rules)
            .filter(|attr| attr.prop == PropId::Height);
        heights.any(|attr| self.may_be_length(&attr.value.expr))
            || has_any(attrs, rules, &[PropId::MaxHeight, PropId::Clip])
    }

    fn may_be_length(&self, extent: &Expr) -> bool {
        match &extent.kind {
            ExprKind::Global(id) => self.may_be_length(&self.program.globals[*id].value.expr),
            ExprKind::Variant(case, _) => *case == LENGTH,
            _ => true,
        }
    }

    /// Whether what a block shows always takes room below what is before it, unlike a layer.
    fn takes_room(&self, comp: CompId, block: BlockId) -> bool {
        let mut views = &self.program.comps[comp].blocks[block].views;
        // A component can be the outermost view of another one, but not without an end.
        for _ in 0..8 {
            let Some(view) = views
                .iter()
                .find(|v| matches!(v, View::Node(_) | View::Comp(_)))
            else {
                return false;
            };
            match view {
                View::Node(node) => return node.kind != NodeKind::Layer,
                View::Comp(usage) => match self.program.comps[usage.comp].blocks.iter().next() {
                    Some(block) => views = &block.views,
                    None => return false,
                },
                _ => {}
            }
        }
        false
    }

    /// The list that an expression shows all of, or as much of as a function says that is called for each item.
    fn kept(&self, used: &Used<'_>, e: &Expr) -> Option<Kept> {
        let program = self.program;
        match &e.kind {
            ExprKind::Cell(id) => {
                let cell = &program.comps[used.comp].cells[*id];
                let owner = match &cell.kind {
                    CellKind::State(_) => Owner::Component(used.comp, *id),
                    CellKind::Service(service, number) => Owner::Service(*service, *number),
                    CellKind::Computed(code) | CellKind::Let(code) => {
                        return self.kept(used, &code.expr);
                    }
                    CellKind::Prop => {
                        let (usage, by) = used.by?;
                        let (_, given) = usage.props.iter().find(|(prop, _)| prop == id)?;
                        return self.kept(by, &given.expr);
                    }
                    _ => return None,
                };
                Some(Kept {
                    owner,
                    name: cell.name,
                    fields: Vec::new(),
                })
            }
            ExprKind::Field(object, field) => {
                let mut kept = self.kept(used, object)?;
                kept.fields.push(*field);
                if let Ty::Struct(id, _) = program.types.get(object.ty) {
                    kept.name = program.structs[*id].fields[*field as usize].name;
                }
                Some(kept)
            }
            ExprKind::Convert(_, value) => self.kept(used, value),
            ExprKind::Call(func, _, args) if (self.is_library)(program.funcs[*func].span) => {
                let (list, others) = args.split_first()?;
                let is_function = |e: &Expr| matches!(program.types.get(e.ty), Ty::Func { .. });
                others
                    .iter()
                    .all(is_function)
                    .then(|| self.kept(used, list))?
            }
            _ => None,
        }
    }

    /// Where the program puts something into a list.
    fn longer(&self, list: &Kept) -> Option<Span> {
        let program = self.program;
        let cell_of = |comp: CompId| match list.owner {
            Owner::Component(of, cell) => (of == comp).then_some(cell),
            Owner::Service(service, number) => {
                let implements = program.comps[comp].implements.as_ref()?;
                let is_it = implements.service == service;
                implements
                    .cells
                    .get(number as usize)
                    .filter(|_| is_it)
                    .copied()
            }
        };
        program.funcs.iter().find_map(|func| {
            let cell = cell_of(func.owner?.0)?;
            let FuncBody::Expr(body) = &func.body else {
                return None;
            };
            let mut found = None;
            each_expr(body, &mut |e| {
                if let ExprKind::CallMut(called, _, place, _) = &e.kind
                    && found.is_none()
                    && is_at(place, cell, &list.fields)
                    && self.adds(*called, place)
                {
                    found = Some(e.span);
                }
            });
            found
        })
    }

    /// Whether a function of lists takes an item or several, as `push` does, and gives nothing back.
    fn adds(&self, called: FuncId, place: &Place) -> bool {
        let types = &self.program.types;
        let func = &self.program.funcs[called];
        let Some(first) = func.locals.iter().nth(func.captures as usize + 1) else {
            return false;
        };
        let is_item = |ty| matches!(types.get(ty), Ty::Param(0, _));
        matches!(types.get(place.ty), Ty::List(_))
            && func.ret == TypeTable::VOID
            && (is_item(first.ty)
                || matches!(types.get(first.ty), Ty::List(item) if is_item(*item)))
    }
}

/// Whether a component is already around the one that uses it.
fn is_around(used: &Used<'_>, comp: CompId) -> bool {
    used.comp == comp || used.by.is_some_and(|(_, by)| is_around(by, comp))
}

/// Whether a place is this cell, or this field in it.
fn is_at(place: &Place, cell: CellId, fields: &[u32]) -> bool {
    let is_cell = matches!(place.root, PlaceRoot::Cell(root) if root == cell);
    let mut path = place.path.iter().zip(fields);
    is_cell
        && place.path.len() == fields.len()
        && path.all(|(step, field)| matches!(step, PlaceStep::Field(of) if of == field))
}
