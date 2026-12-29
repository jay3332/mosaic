//! What can be changed at a place, and what to say where nothing can.

use super::names::Root;
use super::place::{Use, copy_in_var};
use super::{Body, ItemOf, VarId, VarKind};
use crate::comps::{Change, InstanceKind, Sort};
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, CellKind, Ty, TyId};
use mosaic_syntax::ast::{self, PatternKind};

impl<'a> Body<'_, 'a> {
    /// `(x, y) = (y, x)`
    pub(super) fn several_places(&mut self, span: Span) {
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

    pub(super) fn not_a_place(&mut self, span: Span, how: Use, what: &str) {
        let diagnostic = match how {
            Use::Assign | Use::Change => Diagnostic::error(
                "assign.target",
                span,
                format!("this is {what}, so nothing can be assigned to it"),
            ),
            Use::Mutate { name, .. } => Diagnostic::error(
                "assign.mutating",
                span,
                format!("`{name}` changes the value it is called on, and this is {what}"),
            )
            .note("only a `var`, a `state` or a part of one can change"),
            Use::Lend(name) => Diagnostic::error(
                "lend.place",
                span,
                format!("`{name}` changes a place of the caller, and this is {what}"),
            )
            .note("only a `var`, a `state` or a part of one can change"),
        };
        self.report(diagnostic);
    }

    /// Whether code can give a cell another value, which is reported if it can't.
    pub(super) fn is_state(&mut self, cell: CellId, whole: Span, how: Use) -> bool {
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

    pub(super) fn map_entry(&mut self, span: Span, whole: Span, how: Use) {
        let text = self.shorten(span);
        let diagnostic = match how {
            Use::Mutate { name, .. } => Diagnostic::error(
                "assign.mutating",
                whole,
                format!("`{name}` can't change an entry of a map in place, because the entry may be missing"),
            )
            .note(format!(
                "take it out, change it and put it back: `var item = {text} ?? …`, then `{text} = item`"
            )),
            Use::Lend(name) => Diagnostic::error(
                "lend.place",
                whole,
                format!("`{name}` can't change an entry of a map in place, because the entry may be missing"),
            )
            .note(format!(
                "take it out, lend it and put it back: `var item = {text} ?? …`, then `{text} = item`"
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
    pub(super) fn writable(&mut self, var: VarId, span: Span, how: Use) -> bool {
        let frame = self.frames.len() - 1;
        let variable = &self.vars[var];
        let (name, declared) = (variable.name, variable.span);
        if variable.kind.is_mutable() {
            if variable.frame == frame && var >= self.quantified_from {
                return true;
            }
            if variable.frame == frame {
                self.report(
                    Diagnostic::error(
                        "effect.not_pure",
                        span,
                        format!("this changes `{name}`, which pure code can't do"),
                    )
                    .label(declared, "the variable is outside of the `forall` or `exists`")
                    .note(
                        "`forall` and `exists` end as soon as the answer is known, so nobody could tell how often this happens",
                    ),
                );
                return false;
            }
            let outer = variable.frame + 1;
            let note = match (self.comp(), name.as_str()) {
                (Some(_), _) => {
                    "a `state` can be changed from a lambda, or the lambda can give back the new value".to_owned()
                }
                (None, "self") => {
                    "the lambda can give back the new value, or a `mutating func` beside this one can change it".to_owned()
                }
                (None, _) => format!(
                    "the lambda can give back the new value, or a function outside can change it, with a parameter `mutating {name}: …` and `&{name}` in the call"
                ),
            };
            let mut diagnostic = Diagnostic::error(
                "lambda.captured",
                span,
                format!("a lambda has its own copy of `{name}`, so it can't change it"),
            )
            .label(declared, "the variable is outside of the lambda")
            .note(note);
            let mut around = self.frames[outer..].iter().filter_map(|f| f.lambda);
            if let Some(func) = around.find(|at| is_local_function(self.c.text(*at))) {
                // `finish.rs` takes it from here.
                diagnostic = diagnostic.label(func, name.as_str());
            }
            self.report(diagnostic);
            // The lambda is meant to be another one, so nothing more is said about its use.
            self.frame().is_wrong = true;
            return false;
        }
        let code = match how {
            Use::Assign | Use::Change => "assign.target",
            Use::Mutate { .. } => "assign.mutating",
            Use::Lend(_) => "lend.place",
        };
        let what = match how {
            Use::Assign | Use::Change => "can't be assigned to".to_string(),
            Use::Mutate { name: func, .. } => format!("can't be changed by `{func}`"),
            Use::Lend(_) => "can't be lent for changing".to_string(),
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
                    Use::Mutate { .. } | Use::Lend(_) => variable.copy_of,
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
            Use::Mutate { .. } => "assign.mutating",
            Use::Lend(_) => "lend.place",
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
            Use::Mutate { name: func, .. } => format!(".{func}(…)"),
            Use::Lend(_) => String::new(),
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
}

/// Whether the source of a lambda is a function inside of a function, which the parser has reported.
fn is_local_function(text: &str) -> bool {
    let text = text.strip_prefix("async").map_or(text, str::trim_start);
    text.strip_prefix("func")
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}
