//! Names that nothing has, or that stand for something that isn't a value.

use mosaic_abi::Interaction;
use mosaic_base::{Diagnostic, Fix, FixStatus, Span, Symbol};
use mosaic_ir::{ServiceId, ViewKind};
use mosaic_syntax::ast::{self, Ident};

use super::Body;
use super::instance::FACTS;
use crate::comps::{CodeRole, Sort};
use crate::decl::{Def, DefaultOf, Entry, Needed, OtherId};
use crate::members::{Candidate, TypeOrName, Written};
use crate::types::Wanted;

impl<'a> Body<'_, 'a> {
    /// Reports the name of a service in the code of this service, where `self` is meant. `object` is what stands in front of a member.
    pub(super) fn names_itself(
        &mut self,
        id: ServiceId,
        name: Ident,
        object: Option<Span>,
    ) -> bool {
        let is_own = self.of_service == Some(id)
            || (self.comp()).is_some_and(|comp| self.c.is_made_of(comp, id));
        if !is_own || self.role == Some(CodeRole::Default) {
            return false;
        }
        if self.is_first_unknown(name.name) {
            let mut diagnostic = Diagnostic::error(
                "context.not_consumed",
                name.span,
                format!(
                    "this is the code of `{}` itself, which uses its members by their names",
                    name.name
                ),
            );
            if let Some(object) = object {
                // Right too where a parameter has the name of the member.
                let title = "write `self`".to_string();
                diagnostic = diagnostic.fix(FixStatus::Certain, title, object, "self".to_string());
            }
            self.report(diagnostic);
        } else if object == Some(name.span) {
            self.c.fix_again(name);
        }
        true
    }

    /// A service or context that is used without saying so.
    pub(super) fn not_consumed(&mut self, name: Ident, what: &str) {
        if !self.is_first_unknown(name.name) {
            return;
        }
        if self.role == Some(CodeRole::Default) && what == "service" {
            self.not_in_default(name.name, "the service", name.span);
            return;
        }
        if self.is_constant {
            let (of, all) = match self.theme {
                Some(_) => ("a token", "values of tokens"),
                None => ("a constant", "constants"),
            };
            self.report(
                Diagnostic::error(
                    "const.not_pure",
                    name.span,
                    format!("{of} can't use the {what} `{}`", name.name),
                )
                .note(format!("{all} are evaluated while compiling; a function with `needs`, a component or a service can use it")),
            );
            return;
        }
        // A name in `needs` or `consume` that doesn't exist was meant to be this one.
        let in_needs = self.needs.iter().any(|n| n.what == Needed::Error);
        let in_comp = self.comp().is_some_and(|comp| {
            let mut consumed = self.c.comps[comp].consumed.iter();
            consumed.any(|c| c.what == Needed::Error)
        });
        if in_needs || in_comp {
            self.needs_wrong = true;
            return;
        }
        let mut diagnostic = Diagnostic::error(
            "context.not_consumed",
            name.span,
            format!(
                "the {what} `{}` is used, but nothing here says that it is needed",
                name.name
            ),
        );
        // Not once more for each function that is called.
        self.needs_wrong = true;
        if let Some(comp) = self.comp() {
            let undeclared = &mut self.c.comps[comp].undeclared;
            undeclared.push((name.name, name.span));
        }
        if let Some(func) = self.func
            && let Some(ast) = self.c.funcs[func].source.func()
            && ast::is_sign(ast.name.name.as_str())
        {
            self.report(diagnostic.note(format!(
                "`{}` can't have `needs`, because nobody would see them where it is used; a function with a name can",
                ast.name.name
            )));
            return;
        }
        if let Some(func) = self.func
            && let Some(ast) = self.c.funcs[func].source.func()
            && ast.is_mutating
        {
            let why = "a `mutating` function only changes its value, so it can't have `needs`";
            self.report(diagnostic.note(why).note(format!(
                "ask `{}` where `{}` is called, and give it what comes out as a parameter",
                name.name, ast.name.name
            )));
            return;
        }
        if let Some(func) = self.func
            && self.default_of.is_none()
            && !self.c.is_in_drawing(func)
            && let Some(edit) = self.c.needs_edit(func, &[name.name])
        {
            diagnostic = diagnostic
                .note("`needs` tells callers and tests what a function depends on")
                .fix_edits(
                    FixStatus::Certain,
                    format!("add `{}` to `needs`", name.name),
                    vec![edit],
                );
        } else if let Some(comp) = self.comp()
            && self.c.comps[comp].sort != Sort::Made
        {
            diagnostic = self.c.with_consume(comp, diagnostic, &[name.name]);
            self.c.comps[comp].missing.insert(name.name);
        } else {
            diagnostic =
                diagnostic.note("only functions with `needs`, components and services can use it");
        }
        self.report(diagnostic);
    }

    // Reports

    /// A default that uses something which only exists in the function or struct itself.
    pub(super) fn default_uses(&mut self, name: Ident) {
        if !self.is_first_unknown(name.name) {
            return;
        }
        let what = match self.default_of {
            _ if name.name == "self" => "`self`".to_string(),
            Some(DefaultOf::Field(..)) => format!("the field `{}`", name.name),
            Some(DefaultOf::Part(..)) => format!("the part `{}`", name.name),
            _ => format!("the parameter `{}`", name.name),
        };
        self.report(
            Diagnostic::error(
                "call.default",
                name.span,
                format!(
                    "a default can't use {what}, because it is evaluated before that has a value"
                ),
            )
            .note("make it an optional with the default `none`, and choose the value inside"),
        );
    }

    /// Whether a name is one of those that a default can't use.
    fn is_beside_default(&mut self, name: Symbol) -> bool {
        match self.default_of {
            Some(DefaultOf::Param(func, _)) => {
                let sig = self.c.sig(func);
                if sig.params.iter().any(|p| p.name == name) {
                    return true;
                }
                match sig.this {
                    Some(this) => !self.c.members_alone(this, name, &self.env).is_empty(),
                    None => false,
                }
            }
            Some(DefaultOf::Field(id, _)) => {
                let fields = &self.c.program.structs[id].fields;
                fields.iter().any(|f| f.name == name)
            }
            Some(DefaultOf::Part(id, case, _)) => {
                let parts = &self.c.program.enums[id].cases[case as usize].payload;
                parts.iter().any(|(part, _)| *part == Some(name))
            }
            None => match self.comp().map(|comp| self.c.comps[comp].sort) {
                Some(Sort::Template(id)) if self.role == Some(CodeRole::Default) => {
                    self.c.template_param(id, name).is_some()
                }
                _ => false,
            },
        }
    }

    pub(super) fn unknown(&mut self, name: Ident) {
        if self.is_beside_default(name.name) {
            self.default_uses(name);
            return;
        }
        if !self.is_first_unknown(name.name) {
            self.c.fix_again(name);
            return;
        }
        if self.report_go(name)
            || self.report_route(name)
            || self.report_theme_func(name)
            || self.report_meant(name)
            || self.report_setter(name)
            || self.report_let_of_view(name)
        {
            return;
        }
        if FACTS.iter().any(|f| name.name == **f) {
            self.fact_elsewhere(name.span);
            return;
        }
        if self.report_interaction(name, None) {
            return;
        }
        if let Some(this) = self.scope.this {
            let shown = self.show(this);
            let of_type = self
                .c
                .type_members(TypeOrName::Type(this), name.name, &self.env);
            if let Some(first) = of_type.first() {
                let what = match first {
                    Candidate::Member { id, .. } => self.c.members[*id].kind.what(),
                    _ => "a member",
                };
                let written = if self.c.has_params(this) {
                    "Self".to_string()
                } else {
                    shown
                };
                self.report(
                    Diagnostic::error(
                        "name.unknown",
                        name.span,
                        format!(
                            "`{}` is {what} of the type, so it needs the type before it",
                            name.name
                        ),
                    )
                    .fix(
                        FixStatus::Certain,
                        format!("use `{written}.{}`", name.name),
                        name.span.at_start(),
                        format!("{written}."),
                    ),
                );
                return;
            }
            if self.self_var.is_none() {
                let of_values = self.c.value_members(this, name.name, &self.env);
                if let Some(first) = of_values.first() {
                    let what = match first {
                        Candidate::Member { id, .. } => self.c.members[*id].kind.what(),
                        _ => "a member",
                    };
                    self.report(Diagnostic::error(
                        "name.unknown",
                        name.span,
                        format!(
                            "`{}` is {what} of a value, and static functions and constants have no `self`",
                            name.name
                        ),
                    ));
                    return;
                }
            }
        }
        // The pattern that should have given it a value was reported.
        if self.not_bound.contains(&name.name) {
            return;
        }
        if self.needs_self(name) {
            return;
        }
        let mut known: Vec<Symbol> = self.names.iter().map(|(n, _)| *n).collect();
        if let Some(var) = self.self_var {
            let ty = self.vars[var].ty;
            known.extend(self.c.member_names(ty, true, Written::Alone, &self.env));
        }
        if let Some(comp) = self.comp() {
            let info = &self.c.comps[comp];
            let names = info.members.keys().copied();
            let names = names.chain(info.consumed.iter().map(|c| c.name.name));
            known.extend(names.filter(|name| self.is_in_sight(*name)));
            known.extend(self.c.known_groups(self.env.module));
        }
        if self.in_rule {
            known.extend(Interaction::ALL.iter().map(|i| Symbol::new(i.name())));
        }
        self.uses_similar(name.name);
        let (module, wanted) = (self.env.module, self.wanted_of(name.span));
        let holds = Some(self.holds.kind);
        let missing = self.c.not_imported(name, module, wanted, holds);
        let missing = missing.map(|def| Entry {
            def,
            exported: true,
            span: name.span,
            import: None,
        });
        self.unknown.insert(name.name, missing);
        self.c.unknown_name(name, module, wanted, &known, holds);
        self.has_ended(name);
    }

    /// Reports `neutral(0.5, 0.1)` in a theme that doesn't extend `Base`, whose function that is.
    fn report_theme_func(&mut self, name: Ident) -> bool {
        let (Some(theme), Some(base)) = (self.theme, self.c.base_theme()) else {
            return false;
        };
        if !self.c.themes.infos[base].funcs.contains_key(&name.name) {
            return false;
        }
        let (word, of) = (name.name, self.c.program.themes[theme].name);
        let message =
            format!("`{word}` is a function of the theme `Base`, and `{of}` doesn't extend it");
        let diagnostic = Diagnostic::error("name.unknown", name.span, message);
        self.c.needs_base(theme, diagnostic);
        true
    }

    /// What the name of something unknown stands for by its place.
    fn wanted_of(&mut self, name: Span) -> Wanted {
        let is_view =
            self.view_called == Some(name) || self.implied.and_then(ViewKind::of).is_some();
        if is_view {
            return Wanted::View;
        }
        match self.implied.is_some() && self.implied == self.c.theme_ty() {
            true => Wanted::Theme,
            false => Wanted::Value,
        }
    }

    /// Whether a name wasn't reported as unknown in this code. From now on it was.
    pub(super) fn is_first_unknown(&mut self, name: Symbol) -> bool {
        let is_first = !self.unknown.contains_key(&name);
        if is_first {
            self.unknown.insert(name, None);
        }
        is_first
    }

    /// Reports a name that is a member of `self` from an `extend` that the module doesn't see.
    fn needs_self(&mut self, name: Ident) -> bool {
        let Some(var) = self.self_var.filter(|_| self.default_of.is_none()) else {
            return false;
        };
        let ty = self.vars[var].ty;
        let found = self.c.value_members(ty, name.name, &self.env);
        let place = match found.first() {
            Some(Candidate::Member { id, .. }) => Some(self.c.members[*id].span),
            Some(Candidate::Trait { .. }) => None,
            _ => return false,
        };
        let word = name.name;
        let mut diagnostic = Diagnostic::error(
            "name.unknown",
            name.span,
            format!("`{word}` comes from an `extend` of another module, so it needs `self.`"),
        );
        if let Some(place) = place {
            diagnostic = diagnostic.label(place, "it is here");
        }
        self.report(diagnostic.fix(
            FixStatus::Certain,
            format!("write `self.{word}`"),
            name.span.at_start(),
            "self.",
        ));
        true
    }

    /// Says where a name was known that is used after its block.
    fn has_ended(&mut self, name: Ident) {
        let before = self.vars.iter().rev().find(|var| {
            var.span.file == name.span.file
                && var.span.start < name.span.start
                && var.name == name.name
        });
        let Some(place) = before.map(|var| var.span) else {
            return;
        };
        let about_it = |d: &&mut Diagnostic| d.code == "name.unknown" && d.span == name.span;
        if let Some(diagnostic) = self.c.diagnostics.last_mut().filter(about_it) {
            // Neither a similar name is meant nor one of another module.
            let imports = |fix: &Fix| fix.edits.iter().any(|edit| edit.text.contains("import "));
            if diagnostic.fixes.iter().any(imports) {
                diagnostic.notes.clear();
            }
            let fixes = &mut diagnostic.fixes;
            fixes.retain(|fix| fix.status == FixStatus::Certain && !imports(fix));
            let message = format!("this `{}` is only known in its block", name.name);
            *diagnostic = diagnostic.clone().label(place, message);
        }
    }

    /// Whether `()` is enough to call a component.
    pub(super) fn needs_no_arguments(&mut self, view: OtherId) -> bool {
        let sig = self.c.view_sig(view);
        sig.is_some_and(|sig| {
            sig.sig.params.iter().all(|p| p.has_default) && sig.events.iter().all(|e| e.optional)
        })
    }

    /// Something with a name that isn't a value.
    pub(super) fn not_a_value(&mut self, def: Def, span: Span) {
        let what = self.c.what(def);
        let text = self.c.text(span);
        let mut diagnostic = Diagnostic::error(
            "name.not_a_value",
            span,
            format!("`{text}` is {what}, not a value"),
        );
        match def {
            Def::Module(_) | Def::Public(_) => {
                diagnostic = diagnostic.note(format!("its items are used as `{text}.name`"));
            }
            Def::Service(_) => {
                diagnostic =
                    diagnostic.note(format!("its functions are called as `{text}.name(…)`"));
            }
            Def::Other(id) if self.c.others[id].is_gesture() => {
                diagnostic = diagnostic.note(attaches(text));
            }
            Def::Other(id) if self.c.others[id].is_service() && self.is_of_program() => {
                let sig = self.c.view_sig(id);
                if let Some(note) = sig.and_then(|sig| self.how_to_provide(&sig, text)) {
                    diagnostic = diagnostic.note(note);
                }
            }
            Def::Other(id)
                if (self.c.others[id].is_view() || self.c.others[id].is_service())
                    && !self.is_constant =>
            {
                diagnostic = match self.needs_no_arguments(id) {
                    true => diagnostic.fix(FixStatus::Likely, "make one", span.at_end(), "()"),
                    false => diagnostic.note(format!("`{text}(…)` makes one")),
                };
            }
            Def::Other(id) => match self.c.others[id].item.kind {
                ast::ItemKind::Gesture(_) => {
                    diagnostic = diagnostic.note(format!(
                        "`use {text}(…)` in the arguments of a view attaches it"
                    ));
                }
                ast::ItemKind::Template(_) => {
                    diagnostic = diagnostic.note(format!(
                        "`use {text}(…)` in the arguments of a view gives it this look"
                    ));
                }
                ast::ItemKind::Service(_) if !self.is_constant => {
                    diagnostic = diagnostic.note(format!("`{text}(…)` makes one"));
                }
                _ => {}
            },
            _ => {}
        }
        self.report(diagnostic);
    }
}

/// How a gesture is used, for messages.
pub(super) fn attaches(gesture: &str) -> String {
    format!("`use {gesture}` among the arguments of a view attaches it")
}
