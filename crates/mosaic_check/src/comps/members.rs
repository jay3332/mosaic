//! The code of the members of everything with instances.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::{
    BlockId, CellId, CellKind, Code, CompId, ContextId, Expr, ExprKind, Ty, TyId, ViewKind, Watch,
};
use mosaic_syntax::ast::{self, MemberKind};

use super::{Sort, Written};
use crate::checker::{Checker, each_part};
use crate::hash::Set;

impl<'a> Checker<'a> {
    /// Checks the members of all components, services and drawings, and lowers their views.
    pub fn component_bodies(&mut self) {
        for id in (0..self.contexts.len()).map(|i| ContextId(i as u32)) {
            let place = self.contexts[id].ast;
            let ty = self.program.contexts[id].ty;
            let at = place.ty.span;
            self.no_view_inside(ty, at, "a context");
        }
        // What was made for functions while they were checked is complete.
        for comp in (0..self.comps.len()).map(|i| CompId(i as u32)) {
            let info = &self.comps[comp];
            // What it takes over from a service in another file belongs to that file.
            let def = info.def.map(|def| self.index.definitions[def].span);
            let is_looked_at = self.is_code_looked_at(info.module, def)
                || info
                    .written
                    .iter()
                    .any(|w| !w.quiet && self.is_code_looked_at(w.module, Some(w.member.span)));
            let is_other = matches!(self.comps[comp].sort, Sort::Made | Sort::Template(_));
            let waits = self.is_known_right(info.module);
            if !is_other && !waits && is_looked_at && !self.is_stopped() {
                self.member_code(comp);
            }
        }
        self.template_bodies();
    }

    /// Checks everything in a component, service or drawing except for its functions.
    pub fn member_code(&mut self, comp: CompId) {
        let written = self.comps[comp].written.clone();
        for cell in (0..self.comps[comp].cells.len()).map(|i| CellId(i as u32)) {
            self.cell_code(comp, cell, Span::default());
            let of = &self.program.comps[comp].cells[cell];
            if matches!(of.kind, CellKind::State(_)) && !self.comps[comp].cells[cell].quiet {
                self.no_view_inside(of.ty, of.span, "a state");
            }
        }
        let mut views = Vec::new();
        let mut semantics: Vec<&'a [ast::Arg]> = Vec::new();
        let mut first_semantics = None;
        let mut first_page = None;
        for of in &written {
            match &of.member.kind {
                MemberKind::Watch { value, needs, body } => {
                    let code = self.watched_value(comp, of.module, needs, value, of.quiet);
                    let func = self.started_block(comp, of.module, needs, body, "watch", of.quiet);
                    let watches = &mut self.program.comps[comp].watches;
                    watches.push(Watch { value: code, func });
                }
                MemberKind::Mount { needs, body } => {
                    let func = self.started_block(comp, of.module, needs, body, "mount", of.quiet);
                    self.program.comps[comp].mounts.push(func);
                }
                MemberKind::Semantics(args) => {
                    let word = self.first_word(of);
                    if let Some(first) = first_semantics.replace(word) {
                        self.report(
                            Diagnostic::error(
                                "component.semantics",
                                word,
                                "a component has one `semantics`, which can say everything",
                            )
                            .label(first, "the first one is here"),
                        );
                    }
                    semantics.push(args);
                }
                MemberKind::Page(args) => {
                    let word = self.first_word(of);
                    if let Some(first) = first_page {
                        self.report(
                            Diagnostic::error(
                                "component.page",
                                word,
                                "a component has one `page`, which can say everything",
                            )
                            .label(first, "the first one is here"),
                        );
                        continue;
                    }
                    first_page = Some(word);
                    self.page_facts(comp, of.module, args);
                }
                MemberKind::View(stmt) => views.push(stmt),
                MemberKind::Spec(spec) => self.spec(comp, of.module, spec, of.quiet),
                _ => {}
            }
        }
        match self.comps[comp].sort {
            Sort::Component => {
                let module = self.comps[comp].module;
                self.root_view(comp, module, &views, &semantics);
                self.empty_slots(comp);
            }
            Sort::Service(_) => self.same_values(comp),
            Sort::Gesture => self.phases(comp),
            Sort::Primitive => {
                let info = &self.comps[comp];
                let (specs, module) = (info.specs, info.module);
                for spec in specs {
                    self.spec(comp, module, spec, false);
                }
            }
            Sort::Made | Sort::Template(_) => {}
        }
    }

    fn first_word(&self, of: &Written<'a>) -> Span {
        let span = of.member.span;
        let text = self.text(span);
        let len = text.find(|c: char| !c.is_ascii_alphabetic());
        Span::new(span.file, span.start, span.start + len.unwrap_or(0) as u32)
    }

    /// A `View` that isn't given shows nothing.
    fn empty_slots(&mut self, comp: CompId) {
        for i in 0..self.program.comps[comp].props.len() {
            let of = &self.program.comps[comp];
            let prop = &of.props[i];
            let cell = &of.cells[prop.cell];
            if prop.default.is_some() || ViewKind::of(cell.ty).is_none() {
                continue;
            }
            let (ty, span) = (cell.ty, cell.span);
            let block = self.new_block(comp, Some(BlockId(0)));
            let value = Expr::new(ExprKind::ViewBlock(block), ty, span);
            self.program.comps[comp].props[i].default = Some(Code::constant(value));
        }
    }

    /// Reports a place that keeps a value with views in it.
    fn no_view_inside(&mut self, ty: TyId, at: Span, what: &str) {
        if !self.holds_view(ty) {
            return;
        }
        let diagnostic = Diagnostic::error(
            "state.view",
            at,
            format!("{what} can't hold a view, which belongs to the place where it is made"),
        );
        self.report(
            diagnostic
                .note("keep what the view shows, and make the view from it where it is shown"),
        );
    }

    /// Whether a `View` is a part of the values of a type. Functions only make one.
    pub fn holds_view(&self, ty: TyId) -> bool {
        self.finds_view(ty, &mut Set::default())
    }

    fn finds_view(&self, ty: TyId, seen: &mut Set<TyId>) -> bool {
        if !seen.insert(ty) {
            return false;
        }
        match self.kind(ty) {
            Ty::View | Ty::ScenePart => return true,
            Ty::Func { .. } => return false,
            Ty::Struct(id, _) => {
                let fields = &self.program.structs[*id].fields;
                if fields.iter().any(|f| self.finds_view(f.ty, seen)) {
                    return true;
                }
            }
            Ty::Enum(id, _) => {
                let cases = &self.program.enums[*id].cases;
                let mut parts = cases.iter().flat_map(|c| &c.payload);
                if parts.any(|(_, ty)| self.finds_view(*ty, seen)) {
                    return true;
                }
            }
            _ => {}
        }
        let mut found = false;
        each_part(self.kind(ty), &mut |part| {
            found = found || self.finds_view(part, seen)
        });
        found
    }
}
