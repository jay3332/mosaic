//! What a name that nothing has most likely means at its place, for people who write what they know from elsewhere.

use mosaic_abi::Interaction;
use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident};

use super::Body;
use super::names::Root;
use crate::checker::Checker;
use crate::comps::{Change, InstanceKind};
use crate::decl::{MemberKind, Owner};
use crate::members::{Candidate, TypeOrName, Written};
use crate::suggest::look_value;
use crate::text::similar;

/// Where colors come from.
pub(crate) const COLORS: &str = "colors come from the theme, as in `color.accent` and `color.danger`, or are written out: `#cc2827`";

/// For the weight of a font.
pub(super) const WEIGHT: &str = "how strong letters are is a number from 100 to 900";

/// What the value of a refinement type is called by those who don't know that it is `self`.
const VALUES: &[&str] = &[
    "value", "val", "v", "it", "this", "x", "n", "i", "s", "number", "text", "item",
];

impl<'a> Body<'_, 'a> {
    /// Reports a wrong name if its place says what is meant.
    pub(super) fn report_meant(&mut self, name: Ident) -> bool {
        let word = name.name.as_str();
        let error = || {
            let message = format!("there is no name `{}` here", name.name);
            Diagnostic::error("name.unknown", name.span, message)
        };
        let better = if self.in_rule
            && let Some(better) = interaction_like(word)
        {
            better.to_owned()
        } else if word == "dark" && self.theme.is_some() {
            "look.dark".to_owned()
        } else if let Some(better) = self.meant_in_route(name.name) {
            better
        } else if matches!(word, "width" | "height") && self.has_facts() {
            // Whether the size is known without the content is another question.
            let title = format!("use `self.{word}`, the {word} of the component");
            self.report(error().fix(FixStatus::Likely, title, name.span, format!("self.{word}")));
            return true;
        } else if matches!(word, "screen" | "viewport" | "display")
            && self.has_facts()
            && [".width", ".height"]
                .iter()
                .any(|part| self.after(name.span).starts_with(part))
        {
            "window".to_owned()
        } else if self.is_condition() && VALUES.contains(&word) {
            "self".to_owned()
        } else if word == "speedup" && self.is_keep() {
            "self.speedup".to_owned()
        } else if let Some(unneeded) = self.before_group(name) {
            let title = format!("leave out `{word}.`");
            self.report(error().fix(FixStatus::Certain, title, unneeded, ""));
            return true;
        } else if let Some(ty) = self.implied
            && let Some(better) = self.constant_of(ty, word)
        {
            better
        } else if let Some(ty) = self.implied
            && let Some((token, status)) = self.token_for(ty, word)
        {
            self.report(error().fix(status, format!("use `{token}`"), name.span, token));
            return true;
        } else if let Some(ty) = self.implied
            && self.is_color(ty)
            && is_color_name(word)
        {
            self.report(error().note(COLORS));
            return true;
        } else {
            return false;
        };
        let title = format!("use `{better}`");
        self.report(error().fix(FixStatus::Certain, title, name.span, better));
        true
    }

    /// `setCount(count + 1)` for a `state` called `count`, as in React.
    pub(super) fn report_setter(&mut self, name: Ident) -> bool {
        let Some(state) = name.name.as_str().strip_prefix("set") else {
            return false;
        };
        let mut snake = String::new();
        for c in state.trim_start_matches('_').chars() {
            if c.is_ascii_uppercase() && !snake.is_empty() {
                snake.push('_');
            }
            snake.push(c.to_ascii_lowercase());
        }
        let Root::Instance(member) = self.root(Symbol::new(&snake)) else {
            return false;
        };
        if !matches!(member.kind, InstanceKind::Cell(_, Change::Assigned)) {
            return false;
        }
        let message = format!("there is no name `{}` here", name.name);
        let mut diagnostic = Diagnostic::error("name.unknown", name.span, message).note(format!(
            "a `state` is assigned like a variable: `{snake} = …`"
        ));
        // The whole statement, with one argument that isn't a function of the old value.
        let text = &self.c.project.sources.file(name.span.file).text;
        let before = text[..name.span.start as usize].trim_end_matches(' ');
        if let Some(rest) = self.after(name.span).strip_prefix('(')
            && let Some(len) = closing(rest)
            && !rest[..len].contains("=>")
            && !rest[..len].trim().is_empty()
            && before.ends_with(['>', '{', ';', '\n'])
        {
            let end = name.span.end + len as u32 + 2;
            let whole = Span::new(name.span.file, name.span.start, end);
            let new = format!("{snake} = {}", rest[..len].trim());
            diagnostic = diagnostic.fix(FixStatus::Likely, format!("assign `{snake}`"), whole, new);
        }
        self.report(diagnostic);
        true
    }

    /// `count.value` and `count.set(1)` for a `state` that is a value itself, and not a box with one.
    pub(super) fn report_box(&mut self, object: &ast::Expr, ty: TyId, name: Ident) -> bool {
        let is_read = matches!(name.name.as_str(), "value" | "current" | "wrappedValue");
        if !is_read && !matches!(name.name.as_str(), "get" | "set" | "update") {
            return false;
        }
        let ast::ExprKind::Name(state) = object.kind else {
            return false;
        };
        let Root::Instance(member) = self.root(state) else {
            return false;
        };
        if !matches!(member.kind, InstanceKind::Cell(_, Change::Assigned)) {
            return false;
        }
        let message = format!("`{}` has no member `{}`", self.show(ty), name.name);
        let note = format!("a `state` is read as `{state}`, and assigned with `{state} = …`");
        let mut diagnostic =
            Diagnostic::error("type.unknown_member", name.span, message).note(note);
        if is_read {
            let end = Span::new(name.span.file, object.span.end, name.span.end);
            let title = format!("leave out `.{}`", name.name);
            diagnostic = diagnostic.fix(FixStatus::Certain, title, end, "");
        }
        self.report(diagnostic);
        true
    }

    /// Whether this is the condition of a refinement type.
    fn is_condition(&self) -> bool {
        let owner = self.func.map(|func| self.c.funcs[func].owner);
        matches!(owner, Some(Owner::Condition(_)))
    }

    /// Reports `hovered` and the like where a rule can't ask for it. `before` is the place of `self.` in `self.hovered`.
    pub(super) fn report_interaction(&mut self, name: Ident, before: Option<Span>) -> bool {
        let found = Interaction::from_name(name.name.as_str());
        let Some(found) = found.filter(|_| self.has_facts()) else {
            return false;
        };
        let word = found.name();
        let error = |message: String| Diagnostic::error("style.condition", name.span, message);
        let diagnostic = match (self.in_rule, before) {
            (true, Some(before)) => error(format!(
                "`{word}` is about the view with this rule, and not about `self`"
            ))
            .fix(FixStatus::Certain, "leave out `self.`", before, ""),
            (true, None) => error(format!(
                "`{word}` can only be combined with other conditions here, by `&&`, `||` and `!`"
            )),
            (false, _) => error(format!(
                "`{word}` is only known in the condition of a `when`"
            ))
            .note(if self.is_template() || !is_of_self(found) {
                format!(
                    "`when {word} {{ set … }}` changes how a view looks, and `on` handles what happens"
                )
            } else {
                format!(
                    "`when {word} {{ set … }}` changes how a view looks, and `self.{word}` is about the whole component"
                )
            }),
        };
        self.report(diagnostic);
        true
    }

    /// `theme.` in `theme.color.accent`: a group of tokens is known by its own name.
    fn before_group(&mut self, name: Ident) -> Option<Span> {
        if !matches!(name.name.as_str(), "theme" | "tokens" | "Theme") {
            return None;
        }
        let file = name.span.file;
        let after = self.after(name.span).strip_prefix('.')?;
        let end = after.find(|c: char| !c.is_alphanumeric() && c != '_');
        let group = Symbol::new(&after[..end.unwrap_or(after.len())]);
        let is_group = self.c.knows_group(self.env.module, group);
        is_group.then(|| Span::new(file, name.span.start, name.span.end + 1))
    }

    /// The text of the file from the end of a name.
    fn after(&self, name: Span) -> &'a str {
        &self.c.project.sources.file(name.file).text[name.end as usize..]
    }

    /// `.fill` for the word `fill`, if the expected type has it as a case or constant.
    pub(super) fn constant_of(&mut self, ty: TyId, word: &str) -> Option<String> {
        let ty = self.c.below_optionals(ty);
        if self.c.has_error(ty) || self.c.is_open(ty) {
            return None;
        }
        let found = self
            .c
            .type_members(TypeOrName::Type(ty), Symbol::new(word), &self.env);
        let is_constant = found.iter().any(|candidate| match candidate {
            Candidate::Member { id, .. } => matches!(
                self.c.members[*id].kind,
                MemberKind::Case(_) | MemberKind::Const(_) | MemberKind::GenericConst(_)
            ),
            _ => false,
        });
        is_constant.then(|| format!(".{word}"))
    }

    /// `.off` for the word `none`, if the expected type has that and calls it so.
    pub(super) fn constant_like(&mut self, ty: TyId, word: &str) -> Option<String> {
        let below = self.c.below_optionals(ty);
        let names = self
            .c
            .member_names(below, false, Written::Dotted, &self.env);
        let better = look_value(word, |meant| names.iter().any(|name| name == meant))?;
        self.constant_of(below, better)
    }

    /// The same for a text that is compared with such a value, or given in place of it: `"fill"`.
    pub(super) fn constant_in_quotes(&mut self, ty: TyId, text: &str) -> Option<String> {
        let word = text.strip_prefix('"')?.strip_suffix('"')?;
        let is_name = word
            .chars()
            .all(|c| c.is_alphanumeric() || "_-".contains(c));
        if word.is_empty() || !is_name {
            return None;
        }
        // Texts elsewhere have a `-`, or are in upper case.
        let word = word.replace('-', "_");
        self.constant_of(ty, &word)
            .or_else(|| self.constant_of(ty, &word.to_lowercase()))
            .or_else(|| self.constant_like(ty, &word))
    }

    pub(super) fn is_color(&mut self, ty: TyId) -> bool {
        let ty = self.c.below_optionals(ty);
        ty == TypeTable::COLOR || self.show(ty) == "Paint"
    }

    /// What belongs in the place of a text where a color or a theme is expected.
    pub(super) fn instead_of_text(&mut self, ty: TyId, text: &str) -> Option<&'static str> {
        let below = self.c.below_optionals(ty);
        if self.is_color(below) {
            return is_color_name(text.trim_matches('"')).then_some(COLORS);
        }
        (Some(below) == self.c.theme_ty())
            .then_some("a theme is given by its name, as in `Base` or `Base.dark`")
    }

    /// `==` between a case and a text with its name.
    pub(super) fn compares_case_with_text(
        &mut self,
        left: (&Expr, &ast::Expr),
        right: (&Expr, &ast::Expr),
    ) -> Option<(Span, String)> {
        [(left, right), (right, left)]
            .into_iter()
            .find_map(|((value, _), (other, text))| {
                if *self.c.kind(other.ty) != Ty::Str {
                    return None;
                }
                let written = self.c.text(text.span).to_owned();
                let new = self.constant_in_quotes(value.ty, &written)?;
                Some((text.span, new))
            })
    }

    fn is_lanes(&mut self, ty: TyId) -> bool {
        matches!(self.c.kind(ty), Ty::Opaque(_)) && self.show(ty).starts_with("Lanes<")
    }

    /// `.all(2)` for `2`, where the same value is needed in all lanes.
    pub(super) fn in_all_lanes(&mut self, lanes: TyId, value: &str) -> Option<String> {
        self.is_lanes(lanes).then(|| format!(".all({value})"))
    }

    /// Says what lanes have in place of an operator: `a.wrapping_mul(.all(2))` for `a * 2`.
    pub(super) fn with_lanes(
        &mut self,
        diagnostic: Diagnostic,
        op: ast::BinaryOp,
        (left, a): (&Expr, Span),
        (right, b): (&Expr, Span),
        span: Span,
    ) -> Option<Diagnostic> {
        if !self.is_lanes(left.ty) && !self.is_lanes(right.ty) {
            return None;
        }
        let names = match op {
            ast::BinaryOp::Add => ["add", "wrapping_add"],
            ast::BinaryOp::Sub => ["sub", "wrapping_sub"],
            ast::BinaryOp::Mul => ["mul", "wrapping_mul"],
            ast::BinaryOp::Div => ["div", ""],
            _ => return Some(diagnostic.note("lanes have functions, and no operators")),
        };
        let name = names.into_iter().find(|name| {
            let name = Symbol::new(name);
            !self.c.value_members(left.ty, name, &self.env).is_empty()
        });
        let diagnostic = match name {
            Some(name) => diagnostic.note(format!(
                "lanes have functions, and no operators, because each says what happens at the end of a type: `a.{name}(b)`"
            )),
            None => diagnostic.note("lanes have functions, and no operators"),
        };
        let Some(name) = name else {
            return Some(diagnostic);
        };
        let other = self.c.text(b).to_owned();
        let other = match self.is_lanes(right.ty) {
            true => other,
            false => format!(".all({other})"),
        };
        let new = format!("{}.{name}({other})", self.as_object(a));
        Some(diagnostic.fix(FixStatus::Likely, format!("use `{name}`"), span, new))
    }

    /// What was meant by a wrong name isn't unused.
    pub(super) fn uses_similar(&mut self, name: Symbol) {
        let own = self.needs.iter_mut().map(|n| (n.name.name, &mut n.used));
        let consumed = match self.inside {
            Some((comp, _)) => &mut self.c.comps[comp].consumed[..],
            None => &mut [],
        };
        let consumed = consumed.iter_mut().map(|c| (c.name.name, &mut c.used));
        let needs: Vec<(Symbol, &mut bool)> = own.chain(consumed).collect();
        let meant = similar(name.as_str(), needs.iter().map(|n| n.0.as_str()));
        for (_, used) in needs.into_iter().filter(|n| Some(n.0.as_str()) == meant) {
            *used = true;
        }
    }
}

impl Checker<'_> {
    /// A wrong name is reported once in its code. The fix of that report then changes all places where it stands.
    pub(super) fn fix_again(&mut self, name: Ident) {
        let is_first = |d: &&mut Diagnostic| {
            d.code == "name.unknown"
                && d.span.file == name.span.file
                && self.project.sources.slice(d.span) == name.name.as_str()
        };
        let Some(first) = self.diagnostics.iter_mut().rev().find(is_first) else {
            return;
        };
        for fix in &mut first.fixes {
            let is_it = |edit: &&Edit| edit.span == first.span;
            if let Some(edit) = fix.edits.iter().find(is_it)
                && fix.edits.iter().all(|edit| edit.span != name.span)
            {
                let text = edit.text.clone();
                let span = name.span;
                fix.edits.push(Edit { span, text });
            }
        }
    }
}

/// What a rule can ask about a view, for a word that CSS or another library has for it.
fn interaction_like(word: &str) -> Option<&'static str> {
    let word = word.trim_start_matches("is_").trim_start_matches("is");
    let found = match word.to_ascii_lowercase().as_str() {
        "hover" | "hovering" => Interaction::Hovered,
        "press" | "pressing" | "active" | "down" => Interaction::Pressed,
        "focus" | "focus_within" | "has_focus" => Interaction::Focused,
        "focusvisible" => Interaction::FocusVisible,
        "disable" => Interaction::Disabled,
        "check" => Interaction::Checked,
        "select" => Interaction::Selected,
        _ => return None,
    };
    Some(found.name())
}

/// The names of colors that people know from CSS and from other libraries.
pub(crate) fn is_color_name(word: &str) -> bool {
    const NAMES: [&str; 25] = [
        "red",
        "green",
        "blue",
        "white",
        "black",
        "gray",
        "grey",
        "yellow",
        "orange",
        "purple",
        "pink",
        "brown",
        "cyan",
        "magenta",
        "teal",
        "indigo",
        "violet",
        "lime",
        "navy",
        "gold",
        "silver",
        "maroon",
        "olive",
        "beige",
        "transparent",
    ];
    NAMES.contains(&word.to_ascii_lowercase().as_str())
}

/// Where the parenthesis ends that stands open before this text, if there is nothing in it that could hide another.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(at),
            ')' => depth -= 1,
            '"' | '\'' | '\n' => return None,
            _ => {}
        }
    }
    None
}

/// Whether `self.` in front of it asks the same about the whole component.
fn is_of_self(what: Interaction) -> bool {
    matches!(
        what,
        Interaction::Hovered | Interaction::Pressed | Interaction::Focused
    )
}
