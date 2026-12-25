//! Mistakes that everybody makes in the same way, where one message can say what is meant.

use mosaic_base::{Diagnostic, Edit, Fix, FixStatus, Span, Symbol};
use mosaic_ir::{Dim, Expr, ExprKind, IntTy, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, BinaryOp as Op, ExprKind as Kind, Ident, ItemKind, TypeMember};

use super::infer::{Arg, Given};
use super::ops::is_test;
use super::{Body, Part, Want};
use crate::decl::{Def, Entry, MemberKind, OtherId, Sig, TypeDef};
use crate::text::is_inside;

/// The type of the icons.
pub(super) const ICON: &str = "IconData";

impl<'a> Body<'_, 'a> {
    /// `a ?? b`. In `c < a ?? b`, the comparison is worked out first, and `c < (a ?? b)` is meant.
    pub(super) fn coalesce(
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

    /// `[a, b, c].min()` for `min(a, b, c)`.
    pub(super) fn of_several(
        &self,
        sig: &Sig,
        given: Given<'a>,
        args: &[Arg<'a>],
    ) -> Option<String> {
        let of_two = matches!(sig.name.as_str(), "min" | "max") && sig.this.is_none();
        let is_std = |p: &crate::decl::ParamSig| self.c.project.is_std(p.span.file);
        if !of_two || !sig.params.iter().all(is_std) || args.iter().any(|arg| arg.name.is_some()) {
            return None;
        }
        let values: Vec<&str> = args.iter().map(|arg| self.c.text(arg.value.span)).collect();
        let values = values.join(", ");
        (!values.contains('\n') && given.type_args.is_empty())
            .then(|| format!("[{values}].{}()", sig.name))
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
        // The import will cure every other place too.
        if self.c.reported.insert((from, name)) {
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
        if matches!(self.c.kind(ty), Ty::View | Ty::Str)
            || !self.c.prelude.get(&name).is_some_and(is_component)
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
                let every = self.c.every_view();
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
