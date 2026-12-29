//! What is most likely meant: by a name that nothing has at its place, which people know from elsewhere, and by the mistakes
//! that everybody makes in the same way.

use mosaic_abi::Interaction;
use mosaic_base::{Diagnostic, Edit, Fix, FixStatus, Span, Symbol};
use mosaic_ir::{Dim, Expr, ExprKind, IntTy, Ty, TyId, TypeTable, ViewKind};
use mosaic_syntax::ast::{self, BinaryOp as Op, ExprKind as Kind, Ident, ItemKind, TypeMember};

use super::infer::Given;
use super::names::Root;
use super::ops::is_test;
use super::{Body, Part, Want};
use crate::checker::Checker;
use crate::comps::{Change, InstanceKind};
use crate::decl::{Def, Entry, MemberKind, OtherId, Owner, TypeDef};
use crate::members::{Candidate, TypeOrName, Written};
use crate::suggest::look_value;
use crate::text::{is_inside, similar};

/// Where colors come from.
pub(crate) const COLORS: &str = "colors come from the theme, as in `color.accent` and `color.danger`, or are written out: `#cc2827`";

/// For the weight of a font.
pub(super) const WEIGHT: &str = "how strong letters are is a number from 100 to 900";

/// The type of the icons.
pub(super) const ICON: &str = "IconData";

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

    /// `let total = …` between the members of a component, and another member that reads `total`.
    pub(super) fn report_let_of_view(&mut self, name: Ident) -> bool {
        let Some(comp) = self.comp() else {
            return false;
        };
        let mut members = self.c.comps[comp].written.iter().map(|w| w.member);
        let found = members.find_map(|member| match &member.kind {
            ast::MemberKind::View(stmt) => match &stmt.kind {
                ast::StmtKind::Let {
                    pattern, or_else, ..
                } => {
                    let is_simple = matches!(pattern.kind, ast::PatternKind::Name(_));
                    place_in(pattern, name.name)
                        .map(|at| (stmt.span, at, is_simple && or_else.is_none()))
                }
                _ => None,
            },
            _ => None,
        });
        let Some((whole, declared, is_simple)) = found else {
            return false;
        };
        let message = format!("there is no name `{}` here", name.name);
        let mut diagnostic = Diagnostic::error("name.unknown", name.span, message)
            .label(declared, "this is only known in the views after it")
            .note("a `computed` is known in the whole component, and always up to date");
        let keyword = Span::new(whole.file, whole.start, declared.start);
        if is_simple && self.c.text(keyword).trim_end() == "let" {
            let title = "make it a `computed`";
            diagnostic = diagnostic.fix(FixStatus::Likely, title, keyword, "computed ");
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
    pub(super) fn after(&self, name: Span) -> &'a str {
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
        let found = self
            .constant_of(ty, &word)
            .or_else(|| self.constant_of(ty, &word.to_lowercase()))
            .or_else(|| self.constant_like(ty, &word))?;
        // A case with something in it needs more than its name.
        let below = self.c.below_optionals(ty);
        let has_payload = match self.c.kind(below) {
            Ty::Enum(id, _) => self.c.program.enums[*id].cases.iter().any(|case| {
                Some(case.name.as_str()) == found.strip_prefix('.') && !case.payload.is_empty()
            }),
            _ => false,
        };
        (!has_payload).then_some(found)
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

    /// `a ?? b`. In `c < a ?? b`, the comparison is worked out first, and `c < (a ?? b)` is meant.
    pub(super) fn coalesce_after_test(
        &mut self,
        a: &'a ast::Expr,
        b: &'a ast::Expr,
        span: Span,
        want: Want,
    ) -> Expr {
        let marks = self.c.diagnostics.len();
        let found = self.or_else(a, b, span, want);
        let mut test = a;
        while let Kind::Binary(Op::And | Op::Or, _, last) = &test.kind {
            test = last;
        }
        let Kind::Binary(op, _, last) = &test.kind else {
            return found;
        };
        let new = &self.c.diagnostics[marks..];
        let has = |code: &str, at: Span| new.iter().any(|d| d.code == code && d.span == at);
        if !is_test(*op) || !has("type.not_optional", a.span) {
            return found;
        }
        let is_certain = has("type.not_comparable", test.span);
        let mut others = self.c.diagnostics.split_off(marks);
        others.retain(|d| {
            (d.code != "type.not_optional" || d.span != a.span)
                && (d.code != "type.not_comparable" || d.span != test.span)
        });
        self.c.diagnostics.append(&mut others);
        let edits = vec![
            Edit {
                span: last.span.at_start(),
                text: "(".into(),
            },
            Edit {
                span: b.span.at_end(),
                text: ")".into(),
            },
        ];
        let status = match is_certain {
            true => FixStatus::Certain,
            false => FixStatus::Likely,
        };
        self.report(
            Diagnostic::error(
                "type.not_optional",
                a.span,
                "`??` takes all of this as the value that may be `none`, and it is a `bool`",
            )
            .fix_edits(status, "replace `none` first", edits),
        );
        Expr::new(ExprKind::Error, TypeTable::BOOL, span)
    }

    /// `text.chars.all(…)` for `text.chars().all(…)`. Says whether that is what is wrong with a member.
    pub(super) fn lacks_call(&mut self, ty: TyId, object: Span, name: Ident) -> bool {
        let Ty::Func { params, ret, .. } = self.c.kind(ty) else {
            return false;
        };
        let ret = *ret;
        if !params.is_empty() || self.c.value_members(ret, name.name, &self.env).is_empty() {
            return false;
        }
        let text = self.c.text(object);
        let own = text.rsplit(['.', '\n', ' ']).next().unwrap_or(text);
        let shown = self.show(ret);
        self.report(
            Diagnostic::error(
                "type.unknown_member",
                name.span,
                format!(
                    "`{own}` is a function, and only what it gives has a member `{}`",
                    name.name
                ),
            )
            .label(object, format!("this gives a `{shown}` when it is called"))
            .fix(
                FixStatus::Certain,
                format!("call it: `{own}()`"),
                object.at_end(),
                "()",
            ),
        );
        true
    }

    /// For a whole number `ms` at `span` in `int.from(ms)`: the place of that call and what stands there instead, such as
    /// `ms.to_int()`, or else why nothing has to.
    pub(super) fn instead_of_from(
        &mut self,
        base: TyId,
        span: Span,
    ) -> Option<Result<(Span, String), String>> {
        let &Ty::Int(from) = self.c.kind(base) else {
            return None;
        };
        let text = &self.c.project.sources.file(span.file).text;
        let (before, after) = (&text[..span.start as usize], &text[span.end as usize..]);
        let head = before
            .strip_suffix(".from(")
            .filter(|_| after.starts_with(')'))?;
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let mut names = [("int64", IntTy::I64), ("int", IntTy::I32)].into_iter();
        let (name, to) = names.find(|(name, _)| {
            let rest = head.strip_suffix(name);
            rest.is_some_and(|rest| !rest.ends_with(is_name))
        })?;
        let value = self.shorten(span);
        if from == to {
            return Some(Err(format!("`{value}` is an `{name}` already")));
        }
        if to == IntTy::I64 && from != IntTy::U64 {
            let from = from.name();
            return Some(Err(format!(
                "each `{from}` fits, so `{name}({value})` is always a number"
            )));
        }
        let to = self.c.ty(Ty::Int(to));
        let new = self.fallible(base, to, span)?;
        let start = head.len() - name.len();
        let call = Span::new(span.file, start as u32, span.end + 1);
        Some(Ok((call, new)))
    }

    /// `90%, max_width: 560px` for `min(560px, 90%)`, which CSS has for sizes, and the place of the call.
    pub(super) fn limit_of_size(&self, parts: &[Part]) -> Option<(Span, &'static str, String)> {
        let [a, b] = parts else {
            return None;
        };
        let is_share =
            |part: &Part| part.ty == TypeTable::RATIO && self.c.text(part.span).ends_with('%');
        let (length, share) = match (is_share(a), is_share(b)) {
            (false, true) => (a, b),
            (true, false) => (b, a),
            _ => return None,
        };
        if *self.c.kind(self.c.underlying(length.ty)) != Ty::Dim(Dim::Px) {
            return None;
        }
        let text = &self.c.project.sources.file(a.span.file).text;
        let before = text[..a.span.start as usize].strip_suffix('(')?;
        let (before, limit) = match before.strip_suffix("min") {
            Some(before) => (before, "max"),
            None => (before.strip_suffix("max")?, "min"),
        };
        let property = before.trim_end().strip_suffix(':')?;
        let side = ["width", "height"].into_iter().find(|side| {
            let rest = property.strip_suffix(side);
            rest.is_some_and(|rest| rest.ends_with(['(', ' ', '\n']))
        })?;
        let (length, share) = (self.c.text(length.span), self.c.text(share.span));
        let new = format!("{share}, {limit}_{side}: {length}");
        let call = Span::new(a.span.file, before.len() as u32, b.span.end + 1);
        self.c
            .text(call)
            .ends_with(')')
            .then_some((call, side, new))
    }

    /// `[0].concat(bytes)`: a list that is written out in front of a dot is a list of `int`, whatever is expected around it.
    /// `marks` is where the messages about the call begin.
    pub(super) fn list_before_dot(&mut self, call: &'a ast::Call, marks: usize) -> bool {
        let Kind::Member { object, .. } = &call.callee.kind else {
            return false;
        };
        let Kind::List(items) = &object.kind else {
            return false;
        };
        let is_number = |item: &ast::Expr| matches!(item.kind, Kind::Number(_));
        let Some(first) = items.first().filter(|_| items.iter().all(is_number)) else {
            return false;
        };
        for arg in call.args.iter().flatten() {
            let ast::ArgKind::Value { value, .. } = &arg.kind else {
                continue;
            };
            let is_wrong = |d: &Diagnostic| d.code == "type.mismatch" && d.span == value.span;
            if !self.c.diagnostics[marks..].iter().any(is_wrong) {
                continue;
            }
            let ty = self.quietly_expr(value).ty;
            let Ty::List(wanted) = *self.c.kind(self.c.underlying(ty)) else {
                continue;
            };
            let is_number = matches!(self.c.kind(wanted), Ty::Int(_) | Ty::Float32);
            if !is_number || wanted == TypeTable::INT {
                continue;
            }
            let is_one = |d: &Diagnostic| d.span == value.span;
            let kept = self.c.diagnostics.split_off(marks);
            let kept = kept.into_iter().filter(|d| !is_one(d));
            self.c.diagnostics.extend(kept);
            let (list, item) = (self.show(ty), self.show(wanted));
            let (shown, one) = (self.c.text(object.span), self.c.text(first.span));
            self.report(
                Diagnostic::error(
                    "type.mismatch",
                    object.span,
                    format!("this is a list of `int`, and `{}` is a `{list}`", self.shorten(value.span)),
                )
                .note(format!(
                    "what stands before a `.` gets no type from what is around it; `let start: {list} = {shown}` gives it one"
                ))
                .fix(
                    FixStatus::Likely,
                    format!("begin with `{item}({one})`"),
                    first.span,
                    format!("{item}({one})"),
                ),
            );
            return true;
        }
        false
    }

    /// Says which types have something of their own with a name, for `.wifi` where nothing says the type.
    pub(super) fn with_type_before(&mut self, diagnostic: Diagnostic, name: Ident) -> Diagnostic {
        let same = (self.c.by_name.iter()).filter(|((_, other), _)| *other == name.name);
        let members: Vec<_> = same.flat_map(|(_, ids)| ids.iter().copied()).collect();
        let mut types = Vec::new();
        for id in members {
            let member = self.c.members[id];
            let ty = self.c.extends[member.of].ty;
            let is_one = match member.kind {
                MemberKind::Case(_) => true,
                MemberKind::Const(global) => self.global(global, member.span).ty == ty,
                _ => false,
            };
            if is_one {
                let shown = self.show(ty);
                let shown = shown.split('<').next().unwrap_or(&shown).to_owned();
                types.push((self.c.project.is_std(member.span.file), shown));
            }
        }
        // Those of the program first.
        types.sort_unstable();
        types.dedup();
        let shown = types.iter().take(4);
        let shown = shown.map(|(_, ty)| format!("`{ty}.{}`", name.name));
        match &types[..] {
            [] => diagnostic.note(format!("no type here has a `.{}`", name.name)),
            [(_, one)] => {
                let dot = Span::new(name.span.file, name.span.start - 1, name.span.start - 1);
                let title = format!("write `{one}.{}`", name.name);
                diagnostic.fix(FixStatus::Likely, title, dot, one.clone())
            }
            _ => {
                let shown = shown.collect::<Vec<_>>().join(", ");
                diagnostic.note(format!("write the type before it, as in {shown}"))
            }
        }
    }

    /// Whether a call that doesn't fit a component of the library is meant for what another module of the package exports under
    /// the same name. Then one message says so in place of those since `marks`.
    pub(super) fn is_for_package(&mut self, id: OtherId, given: Given<'a>, marks: usize) -> bool {
        let is_about_it = |d: &Diagnostic| {
            let mut args = given.args.iter();
            let is_argument = args.any(|arg| {
                d.span.file == arg.span.file && d.span.start == arg.span.start
                    || matches!(&arg.kind, ast::ArgKind::Value { value, .. } if value.span == d.span)
            });
            d.is_error() && (is_argument || d.span == given.name)
        };
        let from = self.env.module;
        let mut new = self.c.diagnostics.iter().skip(marks);
        let Some(code) = new.find(|d| is_about_it(d)).map(|d| d.code) else {
            return false;
        };
        let name = Symbol::new(self.c.text(given.name));
        if !self.c.modules[self.c.others[id].module].is_std
            || self.c.modules[from].names.contains_key(&name)
        {
            return false;
        }
        let found = self.c.same_name_in_package(name, from);
        let Some((_, path)) = found
            .into_iter()
            .find(|(def, _)| self.has_places(*def, given))
        else {
            return false;
        };
        // What follows from it goes with it, but not what is wrong in the values themselves.
        let new = self.c.diagnostics.split_off(marks);
        let kept = new.into_iter().filter(|d| {
            matches!(
                d.code,
                "name.unknown" | "context.not_consumed" | "name.self"
            ) || !is_inside(d.span, given.span)
        });
        self.c.diagnostics.extend(kept);
        let span = given.name;
        if self.c.reports_import(from, Ident { name, span }) {
            let import = self.c.add_import(from, &path, name.as_str());
            self.report(
                Diagnostic::error(
                    code,
                    given.name,
                    format!("this call doesn't fit the `{name}` of the library"),
                )
                .note(format!(
                    "the module `{path}` exports a `{name}`, too, which has to be imported"
                ))
                .fix_edits(
                    FixStatus::Likely,
                    format!("import it from `{path}`"),
                    vec![import],
                ),
            );
        }
        true
    }

    /// `RadioGroup<Light?>(options: [none, .low], …)`, where another argument has said that it is a `Light`.
    pub(super) fn type_arg_with_none(&mut self, ty: TyId, given: Given<'a>, marks: usize) {
        let c = &*self.c;
        let is_none = |d: &Diagnostic| {
            d.code == "type.mismatch" && d.fixes.is_empty() && c.text(d.span) == "none"
        };
        let Some(at) = c.diagnostics[marks..].iter().position(is_none) else {
            return;
        };
        let shown = self.show(ty);
        let name = self.shorten(given.name);
        let found = &mut self.c.diagnostics[marks + at];
        found.fixes.push(Fix {
            title: format!("write the type: `{name}<{shown}?>(…)`"),
            edits: vec![Edit {
                span: given.name.at_end(),
                text: format!("<{shown}?>"),
            }],
            status: FixStatus::Likely,
        });
    }

    /// Whether a call that should show something makes a value of a type of the program, whose name a component of the
    /// library has too. That is all there is to say then, and not what `marks` and later messages say.
    pub(super) fn hides_component(&mut self, call: &ast::Call, ty: TyId, marks: usize) -> bool {
        let Kind::Name(name) = call.callee.kind else {
            return false;
        };
        let is_component = |entry: &Entry| match entry.def {
            Def::Other(id) => self.c.others[id].is_view(),
            _ => false,
        };
        if ViewKind::of(ty).is_some()
            || ty == TypeTable::STR
            || !self.c.library.get(&name).is_some_and(is_component)
        {
            return false;
        }
        let own = self.c.modules[self.env.module].names.get(&name);
        let Some(own) = own.filter(|entry| matches!(entry.def, Def::Type(_))) else {
            return false;
        };
        let at = own.span;
        self.c.diagnostics.truncate(marks);
        self.report(
            Diagnostic::error(
                "view.type",
                call.callee.span,
                format!(
                    "this is the type `{name}` of the program, and not the component of the library"
                ),
            )
            .label(
                at,
                format!("this hides the component `{name}` of the library"),
            )
            .note("give the type another name to use both"),
        );
        true
    }

    /// Whether what a name stands for has a place for each argument, and gets all that it needs.
    fn has_places(&mut self, def: Def, given: Given<'a>) -> bool {
        let mut names = Vec::new();
        let mut unnamed = 0;
        let mut events = Vec::new();
        for arg in given.args {
            match &arg.kind {
                ast::ArgKind::Value { name, .. } => match name {
                    Some(name) => names.push(name.name),
                    None => unnamed += 1,
                },
                ast::ArgKind::On(handler) => events.push(handler.event.name),
                _ => return false,
            }
        }
        let (sig, every) = match def {
            Def::Type(TypeDef::Struct(id)) if given.children.is_none() => {
                (self.c.struct_sig(id), None)
            }
            Def::Other(id) if self.c.others[id].is_view() && unnamed <= 1 => {
                let Some(sig) = self.c.view_sig(id) else {
                    return false;
                };
                let every = self.c.every(sig.shows());
                let has =
                    |event: &Symbol| sig.event(*event).is_some() || every.event(*event).is_some();
                if !events.iter().all(has) {
                    return false;
                }
                events.clear();
                if given.children.is_some() {
                    names.push(Symbol::new("children"));
                }
                (sig.sig.clone(), Some(every))
            }
            _ => return false,
        };
        let has_place = |name: &Symbol| {
            sig.params.iter().skip(unnamed).any(|p| p.name == *name)
                || every
                    .as_ref()
                    .is_some_and(|every| every.prop(*name).is_some())
        };
        let mut rest = sig.params.iter().skip(unnamed);
        events.is_empty()
            && unnamed <= sig.params.len()
            && names.iter().all(has_place)
            && rest.all(|p| p.has_default || names.contains(&p.name))
    }

    /// The icon that had another name once, and a note about that.
    pub(super) fn icon_with_old_name(&self, of: &str, name: &str) -> Option<(&'a str, String)> {
        if of != ICON {
            return None;
        }
        let old = format!("formerly {name}");
        let (icon, _) = self
            .icons()
            .into_iter()
            .find(|(_, words)| words.split([',', ';']).any(|word| word.trim() == old))?;
        Some((icon, format!("`.{icon}` was called `{name}` before")))
    }

    /// Icons that show or mean something, as `mosaic icons` finds them, those that fit best first.
    pub(super) fn icons_for(&self, name: &str) -> Vec<&'a str> {
        let wanted = name.replace('_', " ");
        // Those that are described by it earlier fit better, and `file` fits better than `file_minus`.
        let mut found: Vec<(usize, &str)> = self
            .icons()
            .iter()
            .filter_map(|(icon, words)| {
                let mut words = words.split([',', ';']).map(str::trim);
                let at = words.position(|word| word == wanted)?;
                Some((at + 4 * icon.split('_').count(), *icon))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, icon)| icon).collect()
    }

    /// All icons of the library with the words for them.
    fn icons(&self) -> Vec<(&'a str, &'a str)> {
        let project = self.c.project;
        let files = project.files().filter(|file| {
            project.is_std(*file) && project.sources.file(*file).path.starts_with("std/icons/")
        });
        let items = files.flat_map(|file| &project.parsed(file).module.items);
        let sets = items.filter_map(|item| match &item.kind {
            ItemKind::Extend(set) => Some(&set.members),
            _ => None,
        });
        let icons = sets.flatten().filter_map(|member| match member {
            TypeMember::Const {
                docs, decl: icon, ..
            } => Some((
                icon.name.name.as_str(),
                docs.as_deref().unwrap_or_default().trim(),
            )),
            _ => None,
        });
        icons.collect()
    }
}

impl Checker<'_> {
    /// A wrong name is reported once in its code. The fix of that report then changes all places where it stands.
    pub(super) fn fix_again(&mut self, name: Ident) {
        let is_first = |d: &&mut Diagnostic| {
            matches!(d.code, "name.unknown" | "context.not_consumed")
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

/// Where a pattern binds a name.
fn place_in(pattern: &ast::Pattern, name: Symbol) -> Option<Span> {
    match &pattern.kind {
        ast::PatternKind::Name(of) => (*of == name).then_some(pattern.span),
        ast::PatternKind::Tuple(parts) => parts.iter().find_map(|part| place_in(part, name)),
        _ => None,
    }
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
