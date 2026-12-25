//! Places: what can be assigned to, and what mutating functions can be called on.

use mosaic_base::diagnostic::{Edit, Fix};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    CellId, CellKind, Conversion, Dim, Expr, ExprKind, Place, PlaceRoot, PlaceStep, Stmt, StmtKind,
    Ty, TyId, TypeTable,
};
use mosaic_syntax::ast::{self, PatternKind};

use super::members::Object;
use super::names::Root;
use super::{Body, ItemOf, VarId, VarKind};
use crate::checker::Checker;
use crate::comps::{Change, InstanceKind, Sort};
use crate::effects::EffectKind;
use crate::kept::PendingStale;

const OF_SERVICE: &str = "a value of a service, which only the service changes";

/// What a place is needed for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Use {
    /// `place = e`
    Assign,
    /// `place += e`
    Change,
    /// `place.name(…)`, for a mutating function with this name.
    Mutate(Symbol),
}

/// `place = value`, or `place += e` if the value is `place + e`.
pub(super) fn assigning(place: Place, value: Expr, is_change: bool) -> StmtKind {
    match value.kind {
        ExprKind::Binary(op, _, right) if is_change => StmtKind::AssignOp(op, place, *right),
        _ => StmtKind::Assign(place, value),
    }
}

/// How a value that is a copy can be changed.
fn copy_in_var(name: Symbol) -> String {
    format!(
        "a `var` can start with its value, and keeps changes to itself until it is returned or stored: `var new = {name}`"
    )
}

impl<'a> Body<'_, 'a> {
    /// `target = value`, `target += value`
    pub(super) fn assign(
        &mut self,
        target: &'a ast::Expr,
        op: Option<ast::BinaryOp>,
        value: &'a ast::Expr,
        span: Span,
    ) -> Vec<Stmt> {
        let how = if op.is_some() {
            Use::Change
        } else {
            Use::Assign
        };
        if let Some(link) = self.first_optional(target) {
            return self.assign_optional(link, target, op, value, span);
        }
        let outer = self.assigning.replace(target.span);
        let mut read = self.expr(target, None);
        self.assigning = outer;
        if read.ty == TypeTable::ERROR {
            self.expr(value, Some(TypeTable::ERROR));
            return Vec::new();
        }
        if let Some(op) = op
            && self.is_entry(&read)
        {
            self.expr(value, None);
            self.change_entry(target, op, value, read.ty, span);
            return Vec::new();
        }
        let mut before = Vec::new();
        let is_number = matches!(
            self.c.kind(read.ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_)
        );
        if op.is_some() && (!is_number || !self.chain.is_empty()) {
            // The place is read by the value, which is then assigned, so its positions must be evaluated first.
            self.name_positions(&mut read, &mut before);
        }
        let place = self.place(read.clone(), Object::Written(target), how);
        let mut place = place.and_then(|p| Some((self.behind(&p, target.span, how)?, p)));
        let mut looks = Vec::new();
        if op.is_some()
            && let Some((Some(behind), place)) = &mut place
        {
            looks = self.after_positions(&mut read, place, behind, span);
        }
        let growing = match read.kind {
            ExprKind::Local(local) => Some(local),
            _ => None,
        };
        let outer = std::mem::replace(&mut self.growing, growing);
        let ast_value = value;
        let value = match op {
            None => {
                let Some(ty) = place.as_ref().map(|(_, p)| p.ty) else {
                    self.expr(value, Some(TypeTable::ERROR));
                    self.growing = outer;
                    return Vec::new();
                };
                if self.is_entry(&read)
                    && matches!(value.kind, ast::ExprKind::None)
                    && !self.has_optional_entries(&read)
                {
                    self.remove_entry(target, value.span, span);
                    return Vec::new();
                }
                let reported = self.c.diagnostics.len();
                let found = self.check(value, ty);
                if let Some(diagnostic) = self.c.diagnostics.get(reported)
                    && (diagnostic.code, diagnostic.span) == ("type.mismatch", value.span)
                    && let Some(fix) = self.start_as(&read, found.ty)
                {
                    self.c.diagnostics[reported].fixes = vec![fix];
                } else {
                    self.is_for_value_inside(target, value, ty, reported);
                }
                found
            }
            Some(op) => {
                let whole = self.binary_with(op, read.clone(), target, value, span);
                self.convert(whole, read.ty, span)
            }
        };
        self.growing = outer;
        let Some((behind, place)) = place else {
            return Vec::new();
        };
        let is_change = how == Use::Change && is_number;
        if let Some(behind) = behind {
            if behind.is_in_state() {
                self.held_over_wait(&place, target, op, ast_value, &value, span);
            }
            let stmts = self.assign_behind(place, &behind, value, is_change, span);
            before.extend(self.if_still_there(looks, stmts, span));
            return before;
        }
        self.wrote(&place, target.span);
        self.assigned_part(&place, &read, &value);
        if matches!(place.root, PlaceRoot::Cell(_)) {
            self.held_over_wait(&place, target, op, ast_value, &value, span);
        }
        let kind = assigning(place, value, is_change);
        before.push(Stmt { kind, span });
        before
    }

    /// `text = "b"` for a `History<string>`, after which `reported` was said about the value.
    fn is_for_value_inside(
        &mut self,
        target: &ast::Expr,
        value: &'a ast::Expr,
        ty: TyId,
        reported: usize,
    ) {
        let Some(diagnostic) = self.c.diagnostics.get(reported) else {
            return;
        };
        if (diagnostic.code, diagnostic.span) != ("type.mismatch", value.span) {
            return;
        }
        let Some(inside) = self.value_inside(ty) else {
            return;
        };
        let before = self.c.before();
        let start = self.c.diagnostics.len();
        self.check(value, inside);
        let fits = self.c.diagnostics.len() == start;
        self.c.take_back(before, value.span);
        if fits {
            let title = "change its `value`";
            let diagnostic = self.c.diagnostics[reported].clone();
            self.c.diagnostics[reported] =
                diagnostic.fix(FixStatus::Likely, title, target.span.at_end(), ".value");
        }
    }

    /// For a variable that is an `int` only because it starts with a whole number such as `0`: the start that makes it
    /// another type. Nothing more is said about the variable then.
    pub(super) fn start_as(&mut self, variable: &Expr, ty: TyId) -> Option<Fix> {
        let ExprKind::Local(local) = variable.kind else {
            return None;
        };
        let var = self.frames.last()?.vars[local.0 as usize]?;
        let start = self.vars[var].start?;
        let number = self.c.text(start);
        if !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let new = match self.c.kind(ty) {
            Ty::Float => format!("{number}.0"),
            Ty::Dim(Dim::Px | Dim::Fr | Dim::Deg | Dim::Bytes) => {
                format!(
                    "{number}{}",
                    super::call::unit_word(ty).trim_start_matches('1')
                )
            }
            Ty::Dim(Dim::Duration) if number == "0" => "0s".into(),
            _ => return None,
        };
        let status = match self.c.kind(ty) {
            Ty::Float => FixStatus::Certain,
            _ => FixStatus::Likely,
        };
        self.vars[var].ty = TypeTable::ERROR;
        Some(Fix {
            title: format!("start with `{new}`, which makes it a `{}`", self.c.show(ty)),
            status,
            edits: vec![Edit {
                span: start,
                text: new,
            }],
        })
    }

    /// Whether a value is read from a place that can change: a `state`, a `var`, or a part of one.
    pub(super) fn is_changeable(&self, value: &Expr) -> bool {
        match &value.kind {
            ExprKind::Cell(_) | ExprKind::ServiceCell(..) => true,
            ExprKind::Local(local) => {
                let vars = &self.frames[self.frames.len() - 1].vars;
                vars[local.0 as usize].is_some_and(|var| self.vars[var].kind.is_mutable())
            }
            ExprKind::Field(of, _) | ExprKind::Convert(_, of) => self.is_changeable(of),
            ExprKind::Call(func, _, args) => {
                let is_part = [self.c.lang.list_at, self.c.lang.map_get].contains(&Some(*func));
                is_part && self.is_changeable(&args[0])
            }
            _ => false,
        }
    }

    /// Whether a value is `map[key]`.
    pub(super) fn is_entry(&self, value: &Expr) -> bool {
        matches!(&value.kind, ExprKind::Call(func, ..) if Some(*func) == self.c.lang.map_get)
    }

    /// Whether the values of the map in `map[key]` are optionals themselves.
    fn has_optional_entries(&self, entry: &Expr) -> bool {
        match *self.c.kind(entry.ty) {
            Ty::Optional(value) => matches!(self.c.kind(self.c.underlying(value)), Ty::Optional(_)),
            _ => false,
        }
    }

    /// Reports `map[key] = none`.
    fn remove_entry(&mut self, target: &'a ast::Expr, value: Span, span: Span) {
        let mut diagnostic = Diagnostic::error(
            "type.mismatch",
            value,
            "an entry of a map is always a value, so it can't be `none`",
        );
        if let ast::ExprKind::Index(map, key) = &target.kind {
            let (map, key) = (self.c.text(map.span), self.c.text(key.span));
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                "remove the entry",
                span,
                format!("{map}.remove({key})"),
            );
        }
        self.report(diagnostic);
    }

    /// Reports `map[key].push(value)` and `map[key].field = value`.
    pub(super) fn change_in_entry(&mut self, entry: Span, step: Span) {
        let place = self.c.text(entry);
        let mut diagnostic = Diagnostic::error(
            "assign.map_entry",
            entry,
            "an entry of a map can't be changed in its place, because it may be missing",
        )
        .label(step, "this would change it")
        .note(format!(
            "to have an entry in any case, take it out, change it and put it back: `var entry = {place} ?? …`, and `{place} = entry` in the end"
        ));
        let between = Span::new(entry.file, entry.end, step.start);
        if self.c.text(between).trim() == "." {
            let title = "change the entry only if there is one";
            diagnostic = diagnostic.fix(FixStatus::Likely, title, between, "?.");
        }
        self.report(diagnostic);
    }

    /// Reports `map[key] += value`.
    fn change_entry(
        &mut self,
        target: &'a ast::Expr,
        op: ast::BinaryOp,
        value: &'a ast::Expr,
        found: TyId,
        span: Span,
    ) {
        let mut diagnostic = Diagnostic::error(
            "assign.map_entry",
            target.span,
            "an entry of a map can't be changed with an operator, because it may be missing",
        );
        let first = match *self.c.kind(found) {
            Ty::Optional(item) => match self.c.kind(item) {
                Ty::Int(_) => Some("0"),
                Ty::Float | Ty::Float32 => Some("0.0"),
                Ty::Str => Some("\"\""),
                Ty::Dim(mosaic_ir::Dim::Px) => Some("0px"),
                _ => None,
            },
            _ => None,
        };
        let place = self.c.text(target.span);
        match first {
            Some(first) => {
                let value = match &value.kind {
                    ast::ExprKind::Binary(..) | ast::ExprKind::If(_) | ast::ExprKind::Match(_) => {
                        format!("({})", self.c.text(value.span))
                    }
                    _ => self.c.text(value.span).to_string(),
                };
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("start with `{first}` when there is no entry"),
                    span,
                    format!("{place} = ({place} ?? {first}) {} {value}", op.text()),
                );
            }
            None => {
                diagnostic = diagnostic.note(format!(
                    "say what counts then: `{place} = ({place} ?? …) {} …`",
                    op.text()
                ));
            }
        }
        self.report(diagnostic);
    }

    /// Evaluates the positions in the path of a place now.
    pub(super) fn name_positions(&mut self, read: &mut Expr, before: &mut Vec<Stmt>) {
        match &mut read.kind {
            ExprKind::Field(of, _) | ExprKind::Convert(_, of) => self.name_positions(of, before),
            ExprKind::Call(func, _, values)
                if [self.c.lang.list_at, self.c.lang.map_get].contains(&Some(*func)) =>
            {
                if let [list, index] = &mut values[..] {
                    self.name_positions(list, before);
                    let value =
                        std::mem::replace(index, Expr::new(ExprKind::Error, index.ty, index.span));
                    *index = self.name_value(value, before);
                }
            }
            _ => {}
        }
    }

    /// Notes that a place gets another value.
    pub(super) fn wrote(&mut self, place: &Place, span: Span) {
        match place.root {
            PlaceRoot::Local(local) => {
                let var = self.frame().vars[local.0 as usize];
                self.frame().effects.push(crate::effects::Effect {
                    kind: EffectKind::Local,
                    span,
                });
                if let Some(var) = var {
                    self.stale(var, span);
                }
            }
            PlaceRoot::Cell(cell) => {
                let name = self.cell_name(cell);
                self.effect(EffectKind::Write(name), span);
            }
        }
    }

    fn cell_name(&self, cell: mosaic_ir::CellId) -> Symbol {
        let comp = self.comp().expect("cells belong to a component");
        self.c.program.comps[comp].cells[cell].name
    }

    /// Warns about lambdas before this assignment that keep the old value.
    fn stale(&mut self, var: VarId, span: Span) {
        let variable = &mut self.vars[var];
        let name = variable.name;
        for (mention, lambdas) in std::mem::take(&mut variable.mentions) {
            let message = format!("this lambda keeps the value that `{name}` has now");
            let change = format!("`{name}` gets another value here, which the lambda doesn't see");
            let diagnostic = Diagnostic::warning("lambda.stale", mention, message);
            self.c.pending_stale.push(PendingStale {
                lambdas,
                diagnostic: diagnostic.label(span, change),
            });
        }
    }

    /// After a mutating call.
    pub(super) fn changed(&mut self, place: &Place, span: Span) {
        self.wrote(place, span);
        self.assigned(place, None);
    }

    /// Finds the place that an expression reads, or reports why it isn't one.
    pub(super) fn place(&mut self, read: Expr, at: Object<'a>, how: Use) -> Option<Place> {
        let span = match at {
            Object::Written(e) => e.span,
            Object::SelfValue => read.span,
        };
        self.place_with(read, span, how, how == Use::Assign)
    }

    /// Finds the place of an optional from which `?.` takes the value that is changed. It can be an entry of a map.
    pub(super) fn place_of_optional(&mut self, read: Expr, whole: Span, how: Use) -> Option<Place> {
        let is_named = |c: &Checker<'_>, mut e: &Expr| loop {
            e = match &e.kind {
                ExprKind::Local(_) | ExprKind::Cell(_) => return true,
                ExprKind::Field(of, _) | ExprKind::Convert(_, of) => of,
                ExprKind::Call(func, _, values)
                    if [c.lang.list_at, c.lang.map_get].contains(&Some(*func)) =>
                {
                    &values[0]
                }
                _ => return false,
            };
        };
        let span = if is_named(self.c, &read) {
            whole
        } else {
            read.span
        };
        self.place_with(read, span, how, true)
    }

    /// `entry` says whether it can be an entry of a map.
    fn place_with(&mut self, read: Expr, span: Span, how: Use, entry: bool) -> Option<Place> {
        let ty = read.ty;
        if self.c.has_error(ty) {
            return None;
        }
        let mut path = Vec::new();
        let mut of_entry = ty;
        let root = self.steps_to(read, span, how, entry, &mut path, &mut of_entry)?;
        path.reverse();
        Some(Place {
            root,
            path,
            ty: of_entry,
        })
    }

    /// Adds the steps of a place from the last to the first, and gives the variable.
    fn steps_to(
        &mut self,
        read: Expr,
        whole: Span,
        how: Use,
        entry: bool,
        path: &mut Vec<PlaceStep>,
        ty: &mut TyId,
    ) -> Option<PlaceRoot> {
        let span = read.span;
        match read.kind {
            ExprKind::Local(local) => {
                let Some(var) = self.frame().vars[local.0 as usize] else {
                    if self.link_with(local).is_some() {
                        return Some(PlaceRoot::Local(local));
                    }
                    self.not_a_place(whole, how, "the result of an expression");
                    return None;
                };
                self.writable(var, whole, how)
                    .then_some(PlaceRoot::Local(local))
            }
            ExprKind::Cell(cell) => {
                if self.is_state(cell, whole, how) {
                    return Some(PlaceRoot::Cell(cell));
                }
                None
            }
            ExprKind::Field(of, _)
                if matches!(self.c.program.types.get(of.ty), Ty::Service(..)) =>
            {
                self.not_a_place(whole, how, OF_SERVICE);
                None
            }
            ExprKind::Field(of, i) => {
                path.push(PlaceStep::Field(i));
                self.steps_to(*of, whole, how, false, path, ty)
            }
            ExprKind::Call(func, args, mut values) if Some(func) == self.c.lang.list_at => {
                let index = values.pop()?;
                let list = values.pop()?;
                let _ = args;
                path.push(PlaceStep::Index(index));
                self.steps_to(list, whole, how, false, path, ty)
            }
            ExprKind::Call(func, args, mut values) if Some(func) == self.c.lang.map_get => {
                if !entry {
                    self.map_entry(span, whole, how);
                    return None;
                }
                let key = values.pop()?;
                let map = values.pop()?;
                path.push(PlaceStep::Key(key));
                *ty = args[1];
                self.steps_to(map, whole, how, false, path, ty)
            }
            ExprKind::Convert(Conversion::Refine, of) => {
                let shown = self.show(of.ty);
                self.report(
                    Diagnostic::error(
                        "assign.refined",
                        whole,
                        format!("a part of a `{shown}` can't change alone, because its condition is about the whole value"),
                    )
                    .note("give the whole a new value, as in `range = range.with(end: 5)`"),
                );
                None
            }
            ExprKind::Convert(Conversion::Retag, _) => {
                self.not_a_place(whole, how, "a part of a number");
                None
            }
            ExprKind::Global(_) => {
                self.not_a_place(whole, how, "a constant");
                None
            }
            ExprKind::ServiceCell(..) => {
                self.not_a_place(whole, how, OF_SERVICE);
                None
            }
            ExprKind::Error => None,
            ExprKind::Call(func, ..) => {
                let is_computed = matches!(
                    self.c.funcs[func].source,
                    crate::decl::Source::Value(_) | crate::decl::Source::Intrinsic
                );
                let what = if self.c.is_foreign_const(func) {
                    "a constant"
                } else if is_computed {
                    "a computed value"
                } else {
                    "the result of a call"
                };
                self.not_a_place(whole, how, what);
                None
            }
            ExprKind::Match(..) => {
                self.not_a_place(whole, how, "something behind `?.`");
                None
            }
            ExprKind::Closure(..) => {
                self.not_a_place(whole, how, "a function");
                None
            }
            ExprKind::Tuple(_) if how == Use::Assign && self.c.text(span).starts_with('(') => {
                self.several_places(span);
                None
            }
            ExprKind::Token(token) => {
                let name = self.c.program.tokens[token].name.as_str();
                let (group, name) = name.split_once('.').unwrap_or(("color", name));
                self.report(
                    Diagnostic::error(
                        "assign.target",
                        whole,
                        format!("`{group}.{name}` gets its value from the theme, and nothing else can change it"),
                    )
                    .note(format!(
                        "another theme can have another value, `theme Mine {{ {group} {{ {name} = … }} }}`, and `theme: Mine` shows a view with it"
                    )),
                );
                None
            }
            _ => {
                self.not_a_place(whole, how, "the result of an expression");
                None
            }
        }
    }

    /// `(x, y) = (y, x)`
    fn several_places(&mut self, span: Span) {
        let text = self.c.text(span);
        let inner = text.trim_start_matches('(').trim_end_matches(')');
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        let is_simple = |part: &&str| !part.is_empty() && !part.contains(['(', '\n', '"']);
        let (x, y) = match parts[..] {
            [x, y] if [x, y].iter().all(is_simple) => (x, y),
            _ => ("x", "y"),
        };
        self.report(
            Diagnostic::error(
                "assign.target",
                span,
                "only one place can be assigned at a time, so assign one after the other",
            )
            .note(format!(
                "to exchange two values, keep one of them: `let old = {x}; {x} = {y}; {y} = old`"
            ))
            .note("`let (a, b) = …` gives the parts of a tuple names, which can be assigned one by one then"),
        );
    }

    fn not_a_place(&mut self, span: Span, how: Use, what: &str) {
        let diagnostic = match how {
            Use::Assign | Use::Change => Diagnostic::error(
                "assign.target",
                span,
                format!("this is {what}, so nothing can be assigned to it"),
            ),
            Use::Mutate(name) => Diagnostic::error(
                "assign.mutating",
                span,
                format!("`{name}` changes the value it is called on, and this is {what}"),
            )
            .note("only a `var`, a `state` or a part of one can change"),
        };
        self.report(diagnostic);
    }

    /// Whether code can give a cell another value, which is reported if it can't.
    fn is_state(&mut self, cell: CellId, whole: Span, how: Use) -> bool {
        let Some(comp) = self.comp() else {
            return false;
        };
        let of = &self.c.program.comps[comp].cells[cell];
        let (name, ty) = (of.name, of.ty);
        match self.cell_change(cell) {
            Some((_, Change::Assigned)) => return true,
            Some((_, Change::Property)) => {
                let shown = self.show(ty);
                let note = match self.c.comps[comp].sort {
                    Sort::Primitive => {
                        format!("let a variable begin with it, as in `var next = {name}`")
                    }
                    _ => format!(
                        "tell the parent with an event, such as `event change({name}: {shown})`, or keep a value of your own in a `state`"
                    ),
                };
                self.report(
                    Diagnostic::error(
                        "component.assign_property",
                        whole,
                        format!("`{name}` is a property, which only the parent changes"),
                    )
                    .note(note),
                );
                return false;
            }
            _ => {}
        }
        let what = match self.c.program.comps[comp].cells[cell].kind {
            CellKind::Service(service, _) => {
                let service = self.c.program.services[service].name;
                self.report(
                    Diagnostic::error(
                        "state.not_owner",
                        whole,
                        format!("only the service `{service}` changes its values"),
                    )
                    .note(format!(
                        "add a function to `{service}` that does it, and call that"
                    )),
                );
                return false;
            }
            CellKind::Computed(_) => "a computed value",
            CellKind::Async { .. } | CellKind::LastValue(_) => {
                "the result of an `async computed`, which only a new run changes"
            }
            CellKind::Context(_) => {
                "a context, which only a `provide` around the component changes"
            }
            CellKind::Item => {
                let mut vars = self.vars.iter_enumerated();
                let var = vars.find(|(_, v)| v.cell == Some(cell)).map(|(var, _)| var);
                drop(vars);
                if let Some(var) = var {
                    let diagnostic = self.copy_of_item(var, whole, how);
                    self.report(diagnostic);
                    return false;
                }
                "a copy of the item"
            }
            CellKind::Bound | CellKind::SlotParam => "a name for a value",
            CellKind::Let(_) => "a `let`, which keeps its value",
            _ => "a fact, which the program can't change",
        };
        self.not_a_place(whole, how, what);
        false
    }

    fn map_entry(&mut self, span: Span, whole: Span, how: Use) {
        let text = self.shorten(span);
        let diagnostic = match how {
            Use::Mutate(name) => Diagnostic::error(
                "assign.mutating",
                whole,
                format!("`{name}` can't change an entry of a map in place, because the entry may be missing"),
            )
            .note(format!(
                "take it out, change it and put it back: `var item = {text} ?? …`, then `{text} = item`"
            )),
            Use::Change | Use::Assign => Diagnostic::error(
                "assign.map_entry",
                whole,
                "a part of an entry of a map can't be assigned to, because the entry may be missing",
            )
            .note(format!(
                "take it out, change it and put it back: `var item = {text} ?? …`, then `{text} = item`"
            )),
        };
        self.report(diagnostic);
    }

    /// Whether a variable can change here.
    fn writable(&mut self, var: VarId, span: Span, how: Use) -> bool {
        let frame = self.frames.len() - 1;
        let variable = &self.vars[var];
        let (name, declared) = (variable.name, variable.span);
        if variable.kind.is_mutable() {
            if variable.frame == frame {
                return true;
            }
            self.report(
                Diagnostic::error(
                    "lambda.captured",
                    span,
                    format!("a lambda has its own copy of `{name}`, so it can't change it"),
                )
                .label(declared, "the variable is outside of the lambda")
                .note("a `state` can be changed from a lambda, or the lambda can give back the new value"),
            );
            // The lambda is meant to be another one, so nothing more is said about its use.
            self.frame().is_wrong = true;
            return false;
        }
        let code = match how {
            Use::Assign | Use::Change => "assign.target",
            Use::Mutate(_) => "assign.mutating",
        };
        let what = match how {
            Use::Assign | Use::Change => "can't be assigned to".to_string(),
            Use::Mutate(func) => format!("can't be changed by `{func}`"),
        };
        let mut diagnostic = match variable.kind {
            VarKind::SelfValue => Diagnostic::error(
                code,
                span,
                "this changes `self`, and only a `mutating func` can do that",
            ),
            VarKind::Let => {
                Diagnostic::error(code, span, format!("`{name}` is a `let`, so it {what}"))
            }
            VarKind::Pattern if variable.item_of.is_some() => {
                let diagnostic = self.copy_of_item(var, span, how);
                self.report(diagnostic);
                return false;
            }
            VarKind::Pattern => Diagnostic::error(
                code,
                span,
                format!("`{name}` is bound by a pattern, so it {what}"),
            ),
            _ => Diagnostic::error(code, span, format!("`{name}` is a parameter, so it {what}")),
        };
        match variable.kind {
            VarKind::Let => {
                // What it was copied from may be meant, which stays as it is.
                let copy_of = match how {
                    Use::Mutate(_) => variable.copy_of,
                    _ if self.c.text(span) == name.as_str() => None,
                    _ => variable.copy_of,
                };
                if let Some(place) = copy_of {
                    let place = self.shorten(place);
                    diagnostic = diagnostic.note(format!(
                        "it is a copy, so `{place}` stays as it is if it changes"
                    ));
                }
                if let Some(word) = self.let_before(declared) {
                    let status = match copy_of {
                        Some(_) => FixStatus::Likely,
                        None => FixStatus::Certain,
                    };
                    let title = format!("make `{name}` a `var`");
                    diagnostic = diagnostic.fix(status, title, word, "var");
                }
            }
            VarKind::SelfValue => {
                if let Some(func) = self.func
                    && self.default_of.is_none()
                    && let Some(ast) = self.c.funcs[func].source.func()
                    && !ast.is_static
                    && !ast.is_async
                    && let Some(word) = self.func_word(ast)
                {
                    diagnostic = diagnostic.fix(
                        FixStatus::Likely,
                        format!("make `{}` mutating", ast.name.name),
                        word,
                        "mutating ",
                    );
                }
            }
            _ if self.hides_state(name) && self.c.text(span).starts_with(name.as_str()) => {
                diagnostic = diagnostic
                    .note(format!(
                        "the component has a state with this name, which is `self.{name}` where something else has it"
                    ))
                    .fix(
                        FixStatus::Likely,
                        format!("change the state `{name}`"),
                        span.at_start(),
                        "self.",
                    );
            }
            _ => {
                diagnostic = diagnostic.note(copy_in_var(name));
            }
        }
        self.report(diagnostic);
        false
    }

    /// Whether the component around has a state with the name of a variable.
    fn hides_state(&self, name: Symbol) -> bool {
        let member = self
            .comp()
            .and_then(|comp| self.c.comps[comp].members.get(&name));
        matches!(
            member.map(|m| &m.kind),
            Some(InstanceKind::Cell(_, Change::Assigned))
        )
    }

    /// Notes what the names of a loop are copies of.
    pub(super) fn name_item(&mut self, pattern: &ast::Pattern, iter: &ast::Expr) {
        let text = self.c.text(iter.span);
        let (list, index, item) = match (&pattern.kind, text.strip_suffix(".enumerated()")) {
            (PatternKind::Name(name), None) => (text, None, *name),
            (PatternKind::Tuple(parts), Some(list)) => match &parts[..] {
                [index, item] => match (&index.kind, &item.kind) {
                    (PatternKind::Name(index), PatternKind::Name(item)) => {
                        (list, Some(*index), *item)
                    }
                    (_, PatternKind::Name(item)) => (list, None, *item),
                    _ => return,
                },
                _ => return,
            },
            _ => return,
        };
        let is_path = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.');
        let place = Span::new(
            iter.span.file,
            iter.span.start,
            iter.span.start + list.len() as u32,
        );
        let is_list = self
            .type_at(place)
            .is_some_and(|ty| matches!(self.c.kind(self.c.underlying(ty)), Ty::List(_)));
        if !is_list || !list.chars().all(is_path) {
            return;
        }
        let path = list.strip_prefix("self.").unwrap_or(list);
        let root = Symbol::new(path.split('.').next().unwrap_or(path));
        let list = list.to_owned();
        let can_change = match self.root(root) {
            Root::Instance(member) => {
                matches!(member.kind, InstanceKind::Cell(_, Change::Assigned))
            }
            Root::Var(_) => {
                let mut vars = self.vars.iter().rev();
                vars.find(|v| v.name == root)
                    .is_some_and(|v| v.kind.is_mutable())
            }
            _ => false,
        };
        let mut vars = self.vars.iter_mut().rev();
        if let Some(variable) = vars.find(|v| v.name == item) {
            variable.item_of = Some(ItemOf {
                list,
                index,
                can_change,
            });
        }
    }

    /// The type that was found for an expression.
    pub(super) fn type_at(&self, at: Span) -> Option<TyId> {
        let mut types = self.c.index.types.iter().rev();
        types.find(|(span, _)| *span == at).map(|(_, ty)| *ty)
    }

    /// Says that an item of a list would only change in its copy, and how it changes in the list.
    fn copy_of_item(&mut self, var: VarId, span: Span, how: Use) -> Diagnostic {
        let name = self.vars[var].name;
        let code = match how {
            Use::Assign | Use::Change => "assign.target",
            Use::Mutate(_) => "assign.mutating",
        };
        let in_view = self.vars[var].cell.is_some();
        let of = self.vars[var].item_of.clone();
        let Some(ItemOf {
            list,
            index,
            can_change: true,
        }) = of
        else {
            let message = format!("`{name}` is a copy of the item, so changing it would be lost");
            return Diagnostic::error(code, span, message).note(copy_in_var(name));
        };
        let diagnostic = Diagnostic::error(
            code,
            span,
            format!("`{name}` is a copy of the item, so changing it would leave `{list}` as it is"),
        );
        if let Some(index) = index {
            if let Some(variable) = self.vars.iter_mut().rev().find(|v| v.name == index) {
                variable.used = true;
            }
            let word = Span::new(
                span.file,
                span.start,
                span.start + name.as_str().len() as u32,
            );
            let item = format!("{list}[{index}]");
            let title = format!("change `{item}`");
            return diagnostic.fix(FixStatus::Likely, title, word, item);
        }
        let part = self.c.text(span).strip_prefix(name.as_str()).unwrap_or("");
        let change = match how {
            Use::Assign | Use::Change => " = …".to_string(),
            Use::Mutate(func) => format!(".{func}(…)"),
        };
        diagnostic.note(if in_view {
            format!("name the position as well, `for (i, {name}) in {list}.enumerated()`, and write `{list}[i]{part}{change}`")
        } else {
            format!("go through the positions instead: `for i in 0..<{list}.count {{ {list}[i]{part}{change} }}`")
        })
    }

    /// The word `let` before a name that is declared by itself.
    fn let_before(&self, name: Span) -> Option<Span> {
        let text = &self.c.project.sources.file(name.file).text;
        let before = &text[..name.start as usize];
        let trimmed = before.trim_end();
        if !trimmed.ends_with("let") {
            return None;
        }
        let end = trimmed.len() as u32;
        // `if let x` isn't a declaration that could be a `var`.
        let line = trimmed.rsplit('\n').next().unwrap_or("").trim_start();
        (line == "let" || line.ends_with("{ let") || line.ends_with("; let"))
            .then(|| Span::new(name.file, end - 3, end))
    }

    /// The place before `func` in the head of a function.
    pub(super) fn func_word(&self, ast: &ast::Func) -> Option<Span> {
        let text = &self.c.project.sources.file(ast.name.span.file).text;
        let at = text[..ast.name.span.start as usize].rfind("func")? as u32;
        Some(Span::new(ast.name.span.file, at, at))
    }

    /// The type of an item, for places and `for`.
    pub(super) fn item_type(&mut self, ty: TyId) -> Option<TyId> {
        match *self.c.kind(self.c.underlying(ty)) {
            Ty::List(item) | Ty::Set(item) => Some(item),
            Ty::Map(k, v) => Some(self.c.ty(Ty::Tuple(vec![k, v]))),
            Ty::Str => Some(TypeTable::CHAR),
            _ => None,
        }
    }
}
