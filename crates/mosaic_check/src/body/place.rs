//! Places: what can be assigned to, and what mutating functions can be called on.

use mosaic_base::diagnostic::{Edit, Fix};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Conversion, Dim, Expr, ExprKind, Place, PlaceRoot, PlaceStep, Stmt, StmtKind, Ty, TyId,
    TypeTable,
};
use mosaic_syntax::ast::{self};

use super::members::Object;
use super::{Body, VarId};
use crate::checker::Checker;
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
    Mutate {
        name: Symbol,
        /// Whether it is one of the library after which a list has as many items as before.
        keeps_count: bool,
    },
    /// `&place`, for the parameter with this name.
    Lend(Symbol),
}

/// `place = value`, or `place += e` if the value is `place + e`.
pub(super) fn assigning(place: Place, value: Expr, is_change: bool) -> StmtKind {
    match value.kind {
        ExprKind::Binary(op, _, right) if is_change => StmtKind::AssignOp(op, place, *right),
        _ => StmtKind::Assign(place, value),
    }
}

/// How a value that is a copy can be changed.
pub(super) fn copy_in_var(name: Symbol) -> String {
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
        if self.is_in_part(&read) {
            return match op {
                None => self.assign_part(read, target, value, span),
                Some(op) => self.change_in_part(read, target, op, value, span),
            };
        }
        let mut before = Vec::new();
        let is_number = matches!(
            self.c.kind(read.ty),
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_)
        );
        // `flags |= 2` is `flags = flags | 2` for what runs it. Nobody would gain from more.
        let of_bits = |op| {
            use ast::BinaryOp as O;
            matches!(op, O::BitAnd | O::BitOr | O::BitXor | O::Shl | O::Shr)
        };
        let is_number = is_number && !op.is_some_and(of_bits);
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
    pub(super) fn place_with(
        &mut self,
        read: Expr,
        span: Span,
        how: Use,
        entry: bool,
    ) -> Option<Place> {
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

    /// Whether a type is `T[4]`: a list with no other condition than how many items it has.
    fn only_counts(&self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Refined(id) if self.c.program.refined[*id].count.is_some())
    }

    /// What to do instead of changing a part of a value whose type has a condition.
    pub(super) fn how_to_change(&self, ty: TyId) -> String {
        let count = self.c.fixed_count(ty).filter(|_| self.only_counts(ty));
        let Some(count) = count else {
            return "give the whole a new value, as in `range = range.with(end: 5)`".to_owned();
        };
        let (shown, list) = (self.show(ty), self.show(self.c.underlying(ty)));
        format!(
            "the count of a `{shown}` is always {count}: change its items one by one, as in `items[0] = …`, or use a `{list}`"
        )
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
        let is_part = self.is_part(&read);
        match read.kind {
            ExprKind::Local(local) => {
                let Some(var) = self.frame().vars[local.0 as usize] else {
                    // Without a name, only what is changed as a copy and goes back can change: `xs[a..<b].sort()`.
                    if self.link_with(local).is_some() || self.frame().locals[local].mutable {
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
            // One item, or the order of them, says nothing about how many there are.
            ExprKind::Convert(Conversion::Refine, of)
                if self.only_counts(of.ty)
                    && match path.last() {
                        Some(step) => matches!(step, PlaceStep::Index(_)),
                        None => matches!(
                            how,
                            Use::Mutate {
                                keeps_count: true,
                                ..
                            }
                        ),
                    } =>
            {
                self.steps_to(*of, whole, how, false, path, ty)
            }
            ExprKind::Convert(Conversion::Refine, of) => {
                let shown = self.show(of.ty);
                let note = self.how_to_change(of.ty);
                self.report(
                    Diagnostic::error(
                        "assign.refined",
                        whole,
                        format!("a part of a `{shown}` can't change alone, because its condition is about the whole value"),
                    )
                    .note(note),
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
                let what = if is_part {
                    "a part of a list"
                } else if self.c.is_foreign_const(func) {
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
