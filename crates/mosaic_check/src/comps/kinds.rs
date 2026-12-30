//! Which kind of views each component is: a flat view, or a thing in space.
//!
//! A component is what its root view is. Every call depends on that, for the arguments that it takes and for the places where it can
//! stand, so it has to be known before any code is checked. This goes through the root statements by their form alone, and asks only what
//! the names in them were declared as. A view that comes out of anything else, such as an item of a list, says nothing here.

use std::collections::VecDeque;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, CompId, Ty, TyId, ViewKind};
use mosaic_syntax::ast::{
    self, BinaryOp, ConditionPart, ExprKind, Ident, ItemKind, MemberKind, StmtKind,
};
use mosaic_syntax::ast::{Pattern, PatternKind};

use super::{InstanceKind, ViewTarget};
use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId};
use crate::hash::{Map, Set};
use crate::names::is_view_elsewhere;
use crate::shared::added;
use crate::types::Wanted;

/// What can be seen at one place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shown {
    Kind(ViewKind),
    /// What this component is.
    Like(CompId),
}

/// What the root statements of a component can show, with the places.
struct Root {
    id: OtherId,
    comp: CompId,
    shown: Vec<(Shown, Span)>,
    /// How many statements show something. More than one are reported when they are checked.
    statements: usize,
    /// There is a name that means nothing, which is reported when it is checked.
    is_unclear: bool,
}

impl<'a> Checker<'a> {
    /// Finds out which components are things in space, and gives their calls the type of things.
    pub fn kinds_of_components(&mut self) {
        let mut roots = Vec::new();
        for id in added!(self.others) {
            let ItemKind::Component(ast) = &self.others[id].item.kind else {
                continue;
            };
            if let Some(ViewTarget::Comp(comp)) = self.view_sig(id).map(|sig| sig.target)
                && !self.is_router(comp)
            {
                roots.push(self.root_of(id, comp, ast));
            }
        }
        // What a component is, those that show it are too. So this goes from each one to them, and looks at each only once.
        let mut shown_by: Map<CompId, Vec<CompId>> = Map::default();
        for root in &roots {
            for (one, _) in &root.shown {
                if let Shown::Like(comp) = one {
                    shown_by.entry(*comp).or_default().push(root.comp);
                }
            }
        }
        let those_with = |comp: CompId| shown_by.get(&comp).into_iter().flatten().copied();
        // Those that only show each other stay unknown, and are flat.
        let mut kinds = std::mem::take(&mut self.view_kinds);
        let first = |root: &Root, is_like: bool| {
            let shown = root.shown.iter().map(|one| one.0);
            let mut shown = shown.filter(|one| matches!(one, Shown::Like(_)) == is_like);
            Some((root.comp, shown.find_map(|one| kind_of(&kinds, one))?))
        };
        // What is shown itself counts before what the components of the library are, which is known by now.
        let itself = roots.iter().filter_map(|root| first(root, false));
        let like = roots.iter().filter_map(|root| first(root, true));
        let mut open: VecDeque<(CompId, ViewKind)> = itself.chain(like).collect();
        while let Some((comp, kind)) = open.pop_front() {
            if let Entry::Vacant(place) = kinds.entry(comp) {
                place.insert(kind);
                open.extend(those_with(comp).map(|comp| (comp, kind)));
            }
        }
        // What only shows something unknown is unknown itself.
        let unclear = roots.iter().filter(|root| root.is_unclear);
        let mut open: Vec<CompId> = unclear.map(|root| root.comp).collect();
        while let Some(comp) = open.pop() {
            let info = &mut self.comps[comp];
            if !info.is_unclear && !kinds.contains_key(&comp) {
                info.is_unclear = true;
                open.extend(those_with(comp));
            }
        }
        // One that shows such a component is wrong only there.
        let mixed: Set<CompId> = roots
            .iter()
            .filter(|root| {
                let mut found = root.shown.iter().filter_map(|one| kind_of(&kinds, one.0));
                let first = found.next();
                found.any(|kind| Some(kind) != first)
            })
            .map(|root| root.comp)
            .collect();
        for root in &roots {
            let kind = kinds.get(&root.comp).copied().unwrap_or_default();
            self.both_kinds(root, kind, &kinds, &mixed);
            if kind != ViewKind::Flat {
                self.program.comps[root.comp].shows = kind;
                self.is_kind(root.id, kind);
            }
        }
        self.view_kinds = kinds;
    }

    fn root_of(&mut self, id: OtherId, comp: CompId, ast: &'a ast::Component) -> Root {
        let mut finder = Finder {
            module: self.others[id].module,
            c: self,
            comp,
            names: Vec::new(),
            open: Vec::new(),
            shown: Vec::new(),
            is_unclear: false,
        };
        let mut statements = 0;
        for member in &ast.members {
            if let MemberKind::View(stmt) = &member.kind {
                statements += usize::from(!matches!(stmt.kind, StmtKind::Let { .. }));
                finder.statement(stmt);
            }
        }
        Root {
            id,
            comp,
            statements,
            is_unclear: finder.is_unclear,
            shown: finder.shown,
        }
    }

    /// Reports a component whose root statement can show a thing and a flat view.
    fn both_kinds(
        &mut self,
        root: &Root,
        kind: ViewKind,
        kinds: &Map<CompId, ViewKind>,
        mixed: &Set<CompId>,
    ) {
        let is_other = |shown: &Shown| match shown {
            Shown::Like(comp) if mixed.contains(comp) => false,
            _ => kind_of(kinds, *shown).is_some_and(|found| found != kind),
        };
        let others = root.shown.iter().filter(|(shown, _)| is_other(shown));
        let others: Vec<Span> = others.map(|(_, span)| *span).collect();
        let Some(other) = others.first().copied() else {
            return;
        };
        let same = root.shown.iter();
        let mut same = same.filter(|(shown, _)| kind_of(kinds, *shown) == Some(kind));
        let first = same.clone().next().map_or(other, |(_, span)| *span);
        let things: Vec<Span> = match kind {
            ViewKind::Flat => others.clone(),
            ViewKind::Thing => same.by_ref().map(|(_, span)| *span).collect(),
        };
        let info = &mut self.comps[root.comp];
        info.both_kinds = others;
        if root.statements > 1 {
            info.things = things;
            return;
        }
        let word = |kind| match kind {
            ViewKind::Flat => "a flat view",
            ViewKind::Thing => "a thing in space",
        };
        let other_kind = match kind {
            ViewKind::Flat => ViewKind::Thing,
            ViewKind::Thing => ViewKind::Flat,
        };
        let name = self.program.comps[root.comp].name;
        let diagnostic = Diagnostic::error(
            "space.mixed",
            other,
            format!(
                "this is {}, and in another case `{name}` shows {}",
                word(other_kind),
                word(kind)
            ),
        )
        .label(first, format!("{} here", word(kind)))
        .note("a component is one or the other, whatever it shows, so that everybody knows where it can stand");
        let module = self.comps[root.comp].module;
        let diagnostic = self.in_scene(diagnostic, &things, module);
        self.report(diagnostic);
    }

    /// Offers to show things in a scene of their own.
    pub fn in_scene(
        &self,
        diagnostic: Diagnostic,
        things: &[Span],
        module: ModuleId,
    ) -> Diagnostic {
        const SCENE: &str = "Scene3D";
        let scene = format!("{SCENE}(label: \"…\")");
        // Those next to each other are in the same one.
        let mut together: Vec<Span> = Vec::new();
        for thing in things {
            match together.last_mut() {
                Some(last) if self.are_beside(*last, *thing) => *last = last.to(*thing),
                _ => together.push(*thing),
            }
        }
        let wrapped = together.iter().map(|things| Edit {
            span: *things,
            text: self.inside_of(&scene, *things),
        });
        let edits = wrapped.chain(self.import_for_space(module, SCENE));
        diagnostic.fix_edits(FixStatus::Likely, "show it in a `Scene3D`", edits.collect())
    }

    /// The edit that makes a name of `scene3d` known in a module, if it isn't yet.
    pub fn import_for_space(&self, module: ModuleId, name: &str) -> Option<Edit> {
        let names = &self.modules[module].names;
        let is_known = names.contains_key(&Symbol::new(name));
        (!is_known).then(|| self.add_import(module, "scene3d", name))
    }

    /// Whether there is nothing but space from the end of one part of the source to the next.
    pub fn are_beside(&self, first: Span, second: Span) -> bool {
        let between = Span::new(first.file, first.end, second.start);
        first.file == second.file
            && first.end <= second.start
            && self.text(between).trim().is_empty()
    }

    /// Whether nobody knows what kind of view this is, because it shows something unknown or is both kinds.
    pub fn has_unclear_kind(&self, id: OtherId) -> bool {
        let comp = self.view_sig(id).and_then(|sig| sig.comp());
        let comp = comp.map(|comp| &self.comps[comp]);
        comp.is_some_and(|comp| comp.is_unclear || !comp.both_kinds.is_empty())
    }

    /// Calls of this have the type of another kind from now on.
    fn is_kind(&mut self, id: OtherId, kind: ViewKind) {
        let Some(sig) = self.views.get(&id) else {
            return;
        };
        let changed = sig.with_kind(kind);
        self.views.insert(id, Arc::new(changed));
    }
}

fn kind_of(kinds: &Map<CompId, ViewKind>, shown: Shown) -> Option<ViewKind> {
    match shown {
        Shown::Kind(kind) => Some(kind),
        Shown::Like(comp) => kinds.get(&comp).copied(),
    }
}

/// Goes through the root statements of a component.
struct Finder<'c, 'a> {
    c: &'c mut Checker<'a>,
    comp: CompId,
    module: ModuleId,
    /// Names from the statements around, the innermost last, with what their values show.
    names: Vec<(Symbol, Vec<Shown>)>,
    /// Computed values without a written type that are being looked at.
    open: Vec<CellId>,
    shown: Vec<(Shown, Span)>,
    is_unclear: bool,
}

impl<'a> Finder<'_, 'a> {
    fn statement(&mut self, stmt: &'a ast::Stmt) {
        match &stmt.kind {
            StmtKind::Let { pattern, value, .. } => self.bind(pattern, value),
            StmtKind::Expr(e) | StmtKind::Return(Some(e)) => self.expr(e),
            StmtKind::For { pattern, body, .. } => self.scoped(|f| {
                f.hide(pattern);
                f.block(body);
            }),
            StmtKind::Provide { body, .. } => self.block(body),
            _ => {}
        }
    }

    fn block(&mut self, block: &'a ast::Block) {
        self.scoped(|f| {
            for stmt in &block.stmts {
                f.statement(stmt);
            }
        });
    }

    /// Runs something whose names end with it.
    fn scoped(&mut self, run: impl FnOnce(&mut Self)) {
        let names = self.names.len();
        run(self);
        self.names.truncate(names);
    }

    fn expr(&mut self, e: &'a ast::Expr) {
        match &e.kind {
            ExprKind::Paren(inner) => self.expr(inner),
            ExprKind::Block(block) => self.block(block),
            ExprKind::If(i) => {
                self.scoped(|f| {
                    for part in &i.cond.parts {
                        if let ConditionPart::Let(pattern, value) = part {
                            f.bind(pattern, value);
                        }
                    }
                    f.block(&i.then);
                });
                if let Some(or_else) = &i.or_else {
                    self.block(or_else);
                }
            }
            ExprKind::Match(m) => {
                for arm in &m.arms {
                    self.scoped(|f| {
                        f.bind(&arm.pattern, &m.value);
                        f.block(&arm.body);
                    });
                }
            }
            // `is_open && Panel()`, which is reported, but shows what is meant.
            ExprKind::Binary(BinaryOp::And | BinaryOp::Or, _, shown) => self.expr(shown),
            ExprKind::Str(_) | ExprKind::Raw(_) => self.add(Shown::Kind(ViewKind::Flat), e.span),
            ExprKind::Call(call) => self.value(&call.callee, call.children.as_ref(), e.span),
            _ => self.value(e, None, e.span),
        }
    }

    fn add(&mut self, shown: Shown, span: Span) {
        self.shown.push((shown, span));
    }

    /// What a value shows, by the name that it has or that is called for it, there with what is in the braces.
    fn value(&mut self, e: &'a ast::Expr, inside: Option<&'a ast::Block>, span: Span) {
        match &e.kind {
            ExprKind::Paren(inner) => self.value(inner, inside, span),
            ExprKind::Name(name) => {
                if let Some((_, shown)) = self.names.iter().rev().find(|(known, _)| known == name) {
                    self.shown.extend(shown.iter().map(|one| (*one, span)));
                } else if !self.member(*name, span) {
                    match self.c.lookup(self.module, *name) {
                        Some(entry) => {
                            self.is_unclear |= entry.def == Def::Error;
                            self.def(Some(entry.def), span);
                        }
                        None => {
                            let name = Ident {
                                name: *name,
                                span: e.span,
                            };
                            self.unknown(name, inside, span);
                        }
                    }
                }
            }
            ExprKind::Member { object, name, .. } => match &object.kind {
                ExprKind::SelfValue => {
                    self.member(name.name, span);
                }
                _ => {
                    let inside = self.module_in(object);
                    let def =
                        inside.and_then(|m| Some(self.c.modules[m].names.get(&name.name)?.def));
                    self.def(def, span);
                }
            },
            _ => {}
        }
    }

    /// A name that means nothing here. Who forgot an import means what it would bring.
    fn unknown(&mut self, name: Ident, inside: Option<&'a ast::Block>, span: Span) {
        let missing = self.c.not_imported(name, self.module, Wanted::Value, None);
        let from = self.shown.len();
        match missing {
            // Elsewhere, a `Group` holds flat views, so what is in it says which one is meant.
            Some(_) if let Some(inside) = inside.filter(|_| is_view_elsewhere(name.name)) => {
                self.block(inside);
                self.shown.truncate(from + 1);
                self.shown[from..].iter_mut().for_each(|one| one.1 = span);
            }
            Some((_, def, _)) => self.def(Some(def), span),
            None => {}
        }
        self.is_unclear |= self.shown.len() == from;
    }

    /// The module that an expression names.
    fn module_in(&mut self, e: &'a ast::Expr) -> Option<ModuleId> {
        let def = match &e.kind {
            ExprKind::Name(name) => self.c.lookup(self.module, *name)?.def,
            ExprKind::Member { object, name, .. } => {
                let inside = self.module_in(object)?;
                self.c.modules[inside].names.get(&name.name)?.def
            }
            _ => return None,
        };
        match def {
            Def::Module(id) => Some(id),
            _ => None,
        }
    }

    fn def(&mut self, def: Option<Def>, span: Span) {
        match def {
            Some(Def::Func(func)) => {
                let ret = self.c.funcs[func].sig.as_ref().map(|sig| sig.ret);
                self.of_type(ret, span);
            }
            Some(Def::Other(id)) => match self.c.view_sig(id).map(|sig| sig.target) {
                Some(ViewTarget::Node(node)) => {
                    self.add(Shown::Kind(ViewKind::of_node(node)), span);
                }
                Some(ViewTarget::Comp(comp)) if !self.c.is_router(comp) => {
                    self.add(Shown::Like(comp), span);
                }
                Some(ViewTarget::Comp(_) | ViewTarget::Canvas(..)) => {
                    self.add(Shown::Kind(ViewKind::Flat), span);
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Whether the component has a member with this name, whose value or result is shown then.
    fn member(&mut self, name: Symbol, span: Span) -> bool {
        let Some(member) = self.c.comps[self.comp].members.get(&name) else {
            return false;
        };
        match member.kind {
            InstanceKind::Func(func) => self.def(Some(Def::Func(func)), span),
            InstanceKind::Cell(cell, _) => {
                let info = &self.c.comps[self.comp].cells[cell];
                match (info.typed, info.value) {
                    (false, Some(value)) if !self.open.contains(&cell) => {
                        // Its code knows nothing of the names around the place where it is shown.
                        let names = std::mem::take(&mut self.names);
                        let from = self.shown.len();
                        self.open.push(cell);
                        self.expr(value);
                        self.open.pop();
                        self.names = names;
                        self.shown[from..].iter_mut().for_each(|one| one.1 = span);
                    }
                    (false, _) => {}
                    (true, _) => {
                        let ty = self.c.program.comps[self.comp].cells[cell].ty;
                        self.of_type(Some(ty), span);
                    }
                }
            }
            InstanceKind::Event(..) => {}
        }
        true
    }

    /// A value of this type, or the result of a function that has it.
    fn of_type(&mut self, ty: Option<TyId>, span: Span) {
        let Some(ty) = ty.map(|ty| self.c.below_optionals(ty)) else {
            return;
        };
        match *self.c.kind(ty) {
            Ty::Str => self.add(Shown::Kind(ViewKind::Flat), span),
            Ty::Func { ret, .. } => self.of_type(Some(ret), span),
            _ => {
                if let Some(kind) = ViewKind::of(ty) {
                    self.add(Shown::Kind(kind), span);
                }
            }
        }
    }

    /// Gives the names of a pattern to a value. Only a name alone stands for all of it.
    fn bind(&mut self, pattern: &'a Pattern, value: &'a ast::Expr) {
        if let PatternKind::Name(name) = pattern.kind {
            let from = self.shown.len();
            self.expr(value);
            let shown = self.shown.drain(from..).map(|(shown, _)| shown).collect();
            self.names.push((name, shown));
        } else {
            self.hide(pattern);
        }
    }

    /// The names of a pattern mean parts of a value, which show nothing that is known.
    fn hide(&mut self, pattern: &'a Pattern) {
        match &pattern.kind {
            PatternKind::Name(name) => self.names.push((*name, Vec::new())),
            PatternKind::Case {
                args: Some(parts), ..
            }
            | PatternKind::Tuple(parts)
            | PatternKind::Or(parts) => {
                for part in parts {
                    self.hide(part);
                }
            }
            _ => {}
        }
    }
}
