//! Headings that leave out a level. Who can't see the screen jumps from heading to heading, and looks for the part that a level between two of them would
//! have named.
//!
//! The headings are read in the order of the views, also through components. Only two of them that surely follow each other are compared: after
//! something that nobody knows, such as what a function shows, it starts again.

use mosaic_abi::{NodeKind, PropId, Role};
use mosaic_base::{Diagnostic, FixStatus, Span};
use mosaic_ir::{
    Attr, BlockId, CellKind, CompId, CompKind, CompUse, Component, Const, Conversion, Expr,
    ExprKind, Node, Program, Rule, Ty, View,
};

use super::called::{DEEPEST, Scope, is_hidden};
use super::{case, has_any};
use crate::comps::rules::walk::blocks_of;
use crate::hash::Set;
use crate::text::is_inside;

/// So many views are looked at for one component. Those without a heading in them don't count.
const MOST: u32 = 2_000;

/// A heading that the next one can come after.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Heading {
    level: i64,
    /// The view, or the call of the component that has it, in the component that is looked at.
    at: Span,
}

/// The headings that can be the last one so far, depending on the program. `None` if nobody knows.
type Last = Option<Vec<Heading>>;

/// What the properties of a view say about headings.
enum Kind<'n> {
    /// It is none.
    Other,
    /// It is one, with this level.
    Heading(&'n Expr),
    /// It can be one, and its level isn't known.
    Unknown,
}

/// `kind` is that of a node, and nothing for what a component is given from outside.
fn kind_of<'n>(kind: Option<NodeKind>, attrs: &'n [Attr], rules: &[Rule]) -> Kind<'n> {
    let level = attrs.iter().find(|attr| attr.prop == PropId::Level);
    let has_role = attrs.iter().any(|attr| attr.prop == PropId::Role);
    if has_any(&[], rules, &[PropId::Role, PropId::Level]) {
        return Kind::Unknown;
    }
    let role = case(attrs, PropId::Role).and_then(Role::from_u8);
    let is_heading = match role {
        Some(role) => role == Role::Heading,
        None if has_role && level.is_some() => return Kind::Unknown,
        None => !has_role && level.is_some() && kind.is_none_or(|kind| kind == NodeKind::Text),
    };
    match level {
        _ if !is_heading => Kind::Other,
        Some(level) => Kind::Heading(&level.value.expr),
        None => Kind::Unknown,
    }
}

/// The components that have headings, or show something that nobody knows.
pub(super) struct WithHeadings<'p> {
    program: &'p Program,
    comps: Set<CompId>,
}

impl<'p> WithHeadings<'p> {
    pub fn of(program: &'p Program) -> Self {
        let mut found = Self {
            program,
            comps: Set::default(),
        };
        loop {
            let before = found.comps.len();
            for (id, comp) in program.comps.iter_enumerated() {
                let mut blocks = comp.blocks.indices();
                if !found.comps.contains(&id) && blocks.any(|block| found.block(comp, block, true))
                {
                    found.comps.insert(id);
                }
            }
            if found.comps.len() == before {
                return found;
            }
        }
    }

    /// `is_whole`: what the component is given doesn't count, because each call is asked about that.
    fn block(&self, comp: &Component, block: BlockId, is_whole: bool) -> bool {
        let mut views = comp.blocks[block].views.iter();
        views.any(|view| self.view(comp, view, is_whole))
    }

    fn view(&self, comp: &Component, view: &View, is_whole: bool) -> bool {
        match view {
            View::Node(node) => {
                let kind = kind_of(Some(node.kind), &node.attrs, &node.rules);
                let mut children = node.children.iter();
                !matches!(kind, Kind::Other) || children.any(|view| self.view(comp, view, is_whole))
            }
            View::Comp(usage) => self.usage(comp, usage, is_whole),
            View::Slot { value, .. } => self.value(comp, &value.expr, is_whole),
            _ => {
                let mut has_one = false;
                blocks_of(view, &mut |block, _| {
                    has_one = has_one || self.block(comp, block, is_whole);
                });
                has_one
            }
        }
    }

    fn usage(&self, comp: &Component, usage: &CompUse, is_whole: bool) -> bool {
        let of = &self.program.comps[usage.comp];
        let mut props = usage.props.iter();
        self.comps.contains(&usage.comp)
            || !matches!(kind_of(None, &usage.outer, &usage.outer_rules), Kind::Other)
            || props.any(|(cell, value)| {
                matches!(self.program.types.get(of.cells[*cell].ty), Ty::View)
                    && self.value(comp, &value.expr, is_whole)
            })
    }

    fn value(&self, comp: &Component, value: &Expr, is_whole: bool) -> bool {
        match &value.kind {
            ExprKind::ViewBlock(block) => self.block(comp, *block, is_whole),
            ExprKind::MakeView(usage) => self.usage(comp, usage, is_whole),
            ExprKind::Convert(Conversion::TextView, _) | ExprKind::None => false,
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) => {
                self.value(comp, inner, is_whole)
            }
            ExprKind::If(_, then, Some(or_else)) => {
                self.value(comp, then, is_whole) || self.value(comp, or_else, is_whole)
            }
            ExprKind::Cell(cell) => !is_whole || !matches!(comp.cells[*cell].kind, CellKind::Prop),
            _ => true,
        }
    }
}

/// Goes through the headings of a component.
struct Outline<'p> {
    program: &'p Program,
    with: &'p WithHeadings<'p>,
    is_library: &'p dyn Fn(Span) -> bool,
    last: Last,
    /// The call in the component that is looked at, while it goes through another one.
    call: Option<Span>,
    left: u32,
    found: Vec<Diagnostic>,
}

/// What is wrong with the headings of a component of the program.
pub(super) fn jumps(
    program: &Program,
    with: &WithHeadings<'_>,
    is_library: &dyn Fn(Span) -> bool,
    of: CompId,
) -> Vec<Diagnostic> {
    let comp = &program.comps[of];
    if !matches!(comp.kind, CompKind::View) || comp.blocks.is_empty() || !with.comps.contains(&of) {
        return Vec::new();
    }
    let mut outline = Outline {
        program,
        with,
        is_library,
        last: None,
        call: None,
        left: MOST,
        found: Vec::new(),
    };
    let scope = Scope {
        comp,
        call: None,
        depth: 0,
    };
    outline.block(&scope, BlockId(0));
    outline.found
}

/// One of both, whichever it is.
fn either(one: Last, other: Last) -> Last {
    let (mut one, other) = (one?, other?);
    for heading in other {
        if !one.contains(&heading) {
            one.push(heading);
        }
    }
    Some(one)
}

impl Outline<'_> {
    fn block(&mut self, scope: &Scope<'_>, block: BlockId) {
        for view in &scope.comp.blocks[block].views {
            self.view(scope, view);
        }
    }

    fn view(&mut self, scope: &Scope<'_>, view: &View) {
        let Some(left) = self.left.checked_sub(1) else {
            self.last = None;
            return;
        };
        self.left = left;
        match view {
            View::Node(node) => self.node(scope, node),
            View::Comp(usage) => self.usage(scope, usage),
            View::Slot { value, .. } => self.shown(scope, &value.expr),
            View::If { then, or_else, .. } => {
                let blocks: Vec<BlockId> = [*then].into_iter().chain(*or_else).collect();
                self.one_of(scope, &blocks, or_else.is_none());
            }
            View::Match { arms, .. } => {
                let blocks: Vec<BlockId> = arms.iter().map(|arm| arm.body).collect();
                self.one_of(scope, &blocks, false);
            }
            View::For { body, .. } => self.one_of(scope, &[*body], true),
            View::ProvideContext { body, .. } | View::ProvideService { body, .. } => {
                self.block(scope, *body);
            }
        }
    }

    /// Only one of these is shown, or perhaps none.
    fn one_of(&mut self, scope: &Scope<'_>, blocks: &[BlockId], can_be_none: bool) {
        let before = self.last.take();
        let mut after = can_be_none.then(|| before.clone());
        for block in blocks {
            self.last.clone_from(&before);
            self.block(scope, *block);
            let way = self.last.take();
            after = Some(match after {
                Some(other) => either(other, way),
                None => way,
            });
        }
        self.last = after.unwrap_or(before);
    }

    fn node(&mut self, scope: &Scope<'_>, node: &Node) {
        if is_hidden(&node.attrs) {
            return;
        }
        match kind_of(Some(node.kind), &node.attrs, &node.rules) {
            Kind::Heading(level) => self.heading(scope, node.span, level),
            Kind::Unknown => self.last = None,
            // A dialog or a menu has an outline of its own.
            Kind::Other if node.kind == NodeKind::Layer => {
                let outside = self.last.take();
                self.children(scope, node);
                self.last = outside;
            }
            Kind::Other => self.children(scope, node),
        }
    }

    fn children(&mut self, scope: &Scope<'_>, node: &Node) {
        for view in &node.children {
            self.view(scope, view);
        }
    }

    fn usage(&mut self, scope: &Scope<'_>, usage: &CompUse) {
        if is_hidden(&usage.outer) || !self.with.usage(scope.comp, usage, false) {
            return;
        }
        let from_outside = kind_of(None, &usage.outer, &usage.outer_rules);
        if scope.depth >= DEEPEST || !matches!(from_outside, Kind::Other) {
            self.last = None;
            return;
        }
        let outer = self.call;
        if scope.call.is_none() {
            self.call = Some(usage.span);
        }
        let comp = &self.program.comps[usage.comp];
        let inside = Scope {
            comp,
            call: Some((usage, scope)),
            depth: scope.depth + 1,
        };
        if comp.blocks.is_empty() {
            // A layout shows what it is given.
            for (cell, value) in &usage.props {
                if matches!(self.program.types.get(comp.cells[*cell].ty), Ty::View) {
                    self.shown(scope, &value.expr);
                }
            }
        } else {
            self.block(&inside, BlockId(0));
        }
        self.call = outer;
    }

    /// What a value of the type `View` shows.
    fn shown(&mut self, scope: &Scope<'_>, value: &Expr) {
        match &value.kind {
            ExprKind::ViewBlock(block) => self.block(scope, *block),
            ExprKind::MakeView(usage) => self.usage(scope, usage),
            ExprKind::Convert(Conversion::TextView, _) | ExprKind::None => {}
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) => self.shown(scope, inner),
            ExprKind::Cell(cell) => {
                let known = scope.follow(*cell, |scope, code| {
                    self.shown(scope, &code.expr);
                    Some(())
                });
                if known.is_none() {
                    self.last = None;
                }
            }
            _ => self.last = None,
        }
    }

    fn heading(&mut self, scope: &Scope<'_>, node: Span, level: &Expr) {
        let Some((level, written)) = constant(scope, level) else {
            self.last = None;
            return;
        };
        // A text with this level is no heading.
        if level == 0 {
            return;
        }
        let call = self.call.filter(|_| scope.call.is_some());
        let at = call.unwrap_or(node);
        let last = self.last.replace(vec![Heading { level, at }]);
        // Two in the same call are looked at in the component that has them.
        let is_jump = |before: &Heading| level > before.level + 1 && before.at != at;
        let Some(last) = last.filter(|last| last.iter().all(is_jump)) else {
            return;
        };
        let Some(before) = last.iter().max_by_key(|heading| heading.level) else {
            return;
        };
        let is_here = is_inside(written, at);
        // Nobody can change the level of a heading that the library has.
        if !is_here && (self.is_library)(written) {
            return;
        }
        let what = if is_here {
            "this heading"
        } else {
            "the first heading in this"
        };
        let message = format!(
            "{what} has level {level}, and the one before it has level {}",
            before.level
        );
        let place = if is_here { written } else { at };
        let mut found = Diagnostic::warning("access.heading_jump", place, message)
            .label(before.at, "the heading before it is here")
            .note("who jumps from heading to heading looks for the part between them");
        if is_here {
            let better = before.level + 1;
            found = found.fix(
                FixStatus::Likely,
                format!("give it level {better}"),
                written,
                better.to_string(),
            );
        }
        self.found.push(found);
    }
}

/// A level that is always the same, and where it is written.
fn constant(scope: &Scope<'_>, value: &Expr) -> Option<(i64, Span)> {
    match &value.kind {
        ExprKind::Const(Const::Int(level)) => Some((i64::try_from(*level).ok()?, value.span)),
        ExprKind::Some(inner) | ExprKind::Convert(_, inner) => constant(scope, inner),
        ExprKind::Block(stmts, Some(last)) if stmts.is_empty() => constant(scope, last),
        ExprKind::Cell(cell) => scope.follow(*cell, |scope, code| constant(scope, &code.expr)),
        _ => None,
    }
}
