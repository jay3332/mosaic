//! Components that are parts of a `Text`, and properties that hold such parts.
//!
//! A component whose outermost view is a `Span` can stand in a `Text`. Whether it is one is read from what is written, before anything of
//! it is checked, because another component can use it first.

use mosaic_abi::NodeKind;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, CompId, Expr, ExprKind, View};
use mosaic_syntax::ast::{self, StmtKind};

use super::super::Body;
use super::args::Use;
use super::block::is_shown;
use super::sheet::Styling;
use crate::checker::Checker;
use crate::comps::{InstanceKind, Sort, ViewSig, ViewTarget};
use crate::decl::{Def, ModuleId};

/// The type of a property that holds what can stand in a `Text`.
pub(crate) const TEXT_PART: &str = "TextPart";

/// Whether a type is written as `TextPart`.
pub(crate) fn is_part(ty: &ast::Type) -> bool {
    match &ty.kind {
        ast::TypeKind::Named(path, args) => {
            args.is_empty() && matches!(&path.parts[..], [one] if one.name.as_str() == TEXT_PART)
        }
        _ => false,
    }
}

/// Whether everything that is shown in one of several cases is a `Span`. Strings alone say nothing.
fn all_of(cases: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let known = cases.into_iter().flatten();
    known.reduce(|all, one| all && one)
}

impl<'a> Checker<'a> {
    /// Whether the outermost view of a component is a `Span`.
    pub(super) fn is_in_text(&mut self, comp: CompId) -> bool {
        if let Some(known) = self.comps[comp].in_text {
            return known;
        }
        // One that shows itself is no part of a text.
        self.comps[comp].in_text = Some(false);
        if self.comps[comp].sort != Sort::Component {
            return false;
        }
        let module = self.comps[comp].module;
        let members = self.comps[comp].written.clone();
        let views = members.iter().filter_map(|of| match &of.member.kind {
            ast::MemberKind::View(stmt) => Some(stmt),
            _ => None,
        });
        let views: Vec<Option<bool>> = views.map(|stmt| self.stmt_in_text(module, stmt)).collect();
        let found = all_of(views) == Some(true);
        self.comps[comp].in_text = Some(found);
        found
    }

    fn stmt_in_text(&mut self, module: ModuleId, stmt: &'a ast::Stmt) -> Option<bool> {
        match &stmt.kind {
            StmtKind::Let { .. } => None,
            StmtKind::Expr(e) => self.view_in_text(module, e),
            _ => Some(false),
        }
    }

    fn block_in_text(&mut self, module: ModuleId, block: &'a ast::Block) -> Option<bool> {
        let views = block.stmts.iter();
        let views: Vec<_> = views.map(|stmt| self.stmt_in_text(module, stmt)).collect();
        all_of(views)
    }

    fn view_in_text(&mut self, module: ModuleId, e: &'a ast::Expr) -> Option<bool> {
        match &e.kind {
            ast::ExprKind::Paren(inner) => self.view_in_text(module, inner),
            // A name can be a string. What it is otherwise is reported where it stands.
            ast::ExprKind::Str(_)
            | ast::ExprKind::Raw(_)
            | ast::ExprKind::Name(_)
            | ast::ExprKind::Member { .. }
            | ast::ExprKind::Error => None,
            ast::ExprKind::Block(block) => self.block_in_text(module, block),
            ast::ExprKind::If(i) => {
                let then = self.block_in_text(module, &i.then);
                let or_else = i.or_else.as_ref();
                let or_else = or_else.and_then(|block| self.block_in_text(module, block));
                all_of([then, or_else])
            }
            ast::ExprKind::Match(m) => {
                let arms = m.arms.iter();
                let arms: Vec<_> = arms.map(|a| self.block_in_text(module, &a.body)).collect();
                all_of(arms)
            }
            ast::ExprKind::Binary(ast::BinaryOp::And | ast::BinaryOp::Or, _, shown)
                if is_shown(shown) =>
            {
                self.view_in_text(module, shown)
            }
            ast::ExprKind::Call(call) => {
                let ast::ExprKind::Name(name) = &call.callee.kind else {
                    return Some(false);
                };
                let Some(Def::Other(id)) = self.lookup(module, *name).map(|entry| entry.def) else {
                    return Some(false);
                };
                let sig = self.view_sig(id);
                Some(sig.is_some_and(|sig| self.shows_span(&sig)))
            }
            _ => Some(false),
        }
    }

    /// Whether what a call shows is a part of a `Text`.
    pub(super) fn shows_span(&mut self, sig: &ViewSig) -> bool {
        match sig.target {
            ViewTarget::Node(kind) => kind == NodeKind::Span,
            ViewTarget::Comp(comp) => self.is_in_text(comp),
            _ => false,
        }
    }

    /// Whether a property is a `TextPart`.
    pub(super) fn is_part_prop(&self, sig: &ViewSig, prop: usize) -> bool {
        let ViewTarget::Comp(comp) = sig.target else {
            return false;
        };
        sig.cells
            .get(prop)
            .is_some_and(|cell| self.comps[comp].parts.contains(cell))
    }

    /// Whether what a component shows, or something that is given to it, is a part of a `Text`.
    pub(super) fn has_parts(&mut self, sig: &ViewSig) -> bool {
        match sig.target {
            ViewTarget::Comp(comp) => !self.comps[comp].parts.is_empty() || self.is_in_text(comp),
            _ => false,
        }
    }
}

impl<'a> Body<'_, 'a> {
    /// Whether a cell of the component around the code is a `TextPart`.
    fn is_part_cell(&self, cell: CellId) -> bool {
        self.comp()
            .is_some_and(|comp| self.c.comps[comp].parts.contains(&cell))
    }

    /// Whether a value is a property that is a `TextPart`.
    pub(super) fn is_part_value(&self, value: &Expr) -> bool {
        matches!(value.kind, ExprKind::Cell(cell) if self.is_part_cell(cell))
    }

    /// Notes that an expression stands where a part of a `Text` can be named.
    pub(super) fn part_can_stand(&mut self, e: &ast::Expr) {
        if matches!(e.kind, ast::ExprKind::Name(_)) {
            self.part_places.push(e.span);
        }
    }

    /// Reports a property of the type `TextPart` that is used in another way than to be shown in a `Text`.
    pub(in crate::body) fn part_read(&mut self, cell: CellId, name: Symbol, span: Span) {
        if !self.is_part_cell(cell) || self.part_places.contains(&span) {
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "text.children",
            span,
            format!("`{name}` is a `TextPart`, and there is no `Text` around it"),
        );
        if self.view_place == Some(span) {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                "show it in a `Text`",
                span,
                format!("Text {{ {name} }}"),
            );
        }
        self.report(diagnostic.note(
            "it can only stand in the braces of a `Text`, or be given to another `TextPart`",
        ));
    }

    /// Looks at what is given for properties that are parts of a `Text`, before anything is evaluated.
    pub(super) fn parts_given(&mut self, call: &Use<'a>) {
        for value in &call.own {
            if !self.c.is_part_prop(&call.sig, value.prop) {
                continue;
            }
            let mut given = value.value;
            while let ast::ExprKind::Paren(inner) = &given.kind {
                given = inner;
            }
            let is_right = match &given.kind {
                ast::ExprKind::Views(_) | ast::ExprKind::Error => true,
                ast::ExprKind::Name(name) => self.is_part_name(*name),
                _ => false,
            };
            if is_right {
                self.part_places.push(given.span);
                continue;
            }
            let name = call.sig.sig.params[value.prop].name;
            let mut diagnostic = Diagnostic::error(
                "text.children",
                given.span,
                format!("`{name}` is a `TextPart`, which takes what a `Text` has in its braces"),
            );
            if matches!(given.kind, ast::ExprKind::Str(_) | ast::ExprKind::Raw(_)) {
                let text = self.c.text(given.span);
                diagnostic = diagnostic.fix(
                    FixStatus::Certain,
                    "put the text into braces",
                    given.span,
                    format!("{{ {text} }}"),
                );
            }
            self.report(diagnostic);
        }
    }

    /// Whether a name is one of a property of the component around the code that is a `TextPart`.
    fn is_part_name(&self, name: Symbol) -> bool {
        let Some(comp) = self.comp() else {
            return false;
        };
        let member = self.c.comps[comp].members.get(&name);
        member.is_some_and(
            |member| matches!(member.kind, InstanceKind::Cell(cell, _) if self.is_part_cell(cell)),
        )
    }

    /// Whether the braces behind a call hold parts of a `Text`.
    pub(super) fn takes_parts(&self, sig: &ViewSig) -> bool {
        let children = || sig.prop(Symbol::new("children"));
        sig.target == ViewTarget::Node(NodeKind::Text)
            || children().is_some_and(|prop| self.c.is_part_prop(sig, prop))
    }

    /// Puts a component that is a part of a `Text` into one of its own.
    pub(super) fn text_of_its_own(&mut self, part: View, span: Span) -> View {
        let styling = Styling::default();
        let node = self.node(NodeKind::Text, styling, Vec::new(), vec![part], span);
        View::Node(Box::new(node))
    }

    /// Reports what belongs to a box, in a component that is a part of a `Text`.
    pub(super) fn no_box(&mut self, semantics: &[&'a [ast::Arg]]) {
        let (comp, _) = self.here();
        let of = self.c.comps[comp].name;
        if let Some(first) = semantics.iter().find_map(|args| args.first()) {
            self.report(
                Diagnostic::error(
                    "text.children",
                    first.span,
                    format!("`{of}` is a part of a `Text`, which is read out as one text"),
                )
                .note("the `Text` around it can have a meaning of its own"),
            );
        }
        if let Some((name, span)) = self.c.comps[comp].sizes.first().copied() {
            self.report(Diagnostic::error(
                "text.children",
                span,
                format!("`{of}` is a part of a `Text`, so it has no `{name}` of its own"),
            ));
        }
    }
}
