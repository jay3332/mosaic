//! What to say when a value has the wrong type.

use mosaic_base::diagnostic::Edit;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{BinaryOp, Dim, Expr, ExprKind, IntTy, Ty, TyId, TypeTable, UnaryOp};
use mosaic_syntax::ast::{self, NumberValue, Unit};

use super::Body;
use super::call::unit_word;
use super::infer::Arg;
use super::keys::FITS;
use super::meant::WEIGHT;
use crate::checker::each_part;
use crate::decl::{MemberKind, Sig};
use crate::members::Candidate;
use crate::suggest::font_weight;
use crate::text::{char_as_text, has_word, in_text, is_inside, text_as_char};

/// What to say when only the program can know what happens without a value. A fix that writes `?? 0` would hide the question.
pub(super) const ASK_FIRST: &str =
    "`if let n = …` or `let n = … else { … }` says what happens without one";

/// The fix for a division that has lost its rest.
const DIVIDE: &str = "divide with a fraction";

/// Whether an expression is `a ?? b`, and not only something with one inside of parentheses or a text.
fn has_other_value(text: &str) -> bool {
    let (mut depth, mut is_text, mut before) = (0, false, ' ');
    for c in text.chars() {
        match c {
            '"' if before != '\\' => is_text = !is_text,
            _ if is_text => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '?' if before == '?' && depth == 0 => return true,
            _ => {}
        }
        before = c;
    }
    false
}

impl<'a> Body<'_, 'a> {
    /// Whether two types only differ because a name in them was reported to be there twice, so that they are the same for
    /// whoever wrote it.
    pub(super) fn is_there_twice(&self, ty: &str, other: &str) -> bool {
        if ty != other {
            return false;
        }
        let twice = self
            .c
            .diagnostics
            .iter()
            .filter(|d| d.code == "name.duplicate");
        twice.into_iter().any(|d| has_word(ty, self.c.text(d.span)))
    }

    /// Where two types are from that have the same name, if there are such in two that look the same.
    fn two_homes(&self, one: TyId, other: TyId) -> Option<String> {
        let home = |ty: TyId| match *self.c.kind(ty) {
            Ty::Struct(id, _) => Some(self.c.structs[id].module),
            Ty::Enum(id, _) => Some(self.c.enums[id].module),
            Ty::Refined(id) => Some(self.c.refined[id].module),
            _ => None,
        };
        if let (Some(a), Some(b)) = (home(one), home(other))
            && a != b
        {
            let place = |module| match &self.c.modules[module] {
                module if module.is_std => "the library".to_owned(),
                module => format!("the module `{}`", module.path),
            };
            // A generic one is `Pair` here, and not `Pair<int>`.
            let shown = self.show(one);
            let name = shown.split('<').next().unwrap_or(&shown);
            return Some(format!(
                "there are two types with the name `{name}`: this one is from {}, and the other from {}",
                place(a),
                place(b)
            ));
        }
        let parts = |ty| {
            let mut parts = Vec::new();
            each_part(self.c.kind(ty), &mut |part| parts.push(part));
            parts
        };
        let mut pairs = parts(one).into_iter().zip(parts(other));
        pairs.find_map(|(one, other)| self.two_homes(one, other))
    }

    /// Reports that a value doesn't fit its place, with the call that converts it if there is one.
    pub(super) fn mismatch(&mut self, value: &Expr, to: TyId, span: Span) {
        if self.c.has_error(value.ty) || self.c.has_error(to) {
            return;
        }
        if self.is_wrong_kind(value, to) {
            return;
        }
        let (from, wanted) = (self.show(value.ty), self.show(to));
        if self.is_there_twice(&from, &wanted) {
            return;
        }
        if let Ty::Optional(inner) = *self.c.kind(value.ty)
            && self.fits(inner, to)
        {
            let mut diagnostic = self.optional_mismatch(span, &from, &wanted);
            if let Some(leaving) = self.leaving_instead(span) {
                let of = match self.frames.len() {
                    1 => "function",
                    _ => "lambda",
                };
                let note = format!("`{leaving}` leaves the {of} with `none` in that case");
                diagnostic = diagnostic.note(note);
            }
            self.report(diagnostic);
            return;
        }
        if value.ty == TypeTable::VOID {
            self.report(Diagnostic::error(
                "type.void",
                span,
                format!("this has no value, and a `{wanted}` is expected"),
            ));
            return;
        }
        if self.c.layer() == Some(value.ty) {
            self.report(self.c.is_only_behind(self.func, span, to));
            return;
        }
        let diagnostic = Diagnostic::error(
            "type.mismatch",
            span,
            format!("this is a `{from}`, and a `{wanted}` is expected"),
        );
        if from == wanted
            && let Some(homes) = self.two_homes(value.ty, to)
        {
            self.report(diagnostic.note(homes));
            return;
        }
        if let Some(name) = self.type_name_called(span) {
            let diagnostic = self.with_member_of_type_name(diagnostic, name);
            self.report(diagnostic);
            return;
        }
        if value.ty == TypeTable::STR && self.c.is_app_window(to) {
            self.report(diagnostic.note(
                "a window of the `app` is written like `.settings`; `window.open_url` opens an address in the browser",
            ));
            return;
        }
        let is_share = self.c.below_optionals(to) == TypeTable::RATIO;
        let diagnostic = match self.whole_division(value) {
            Some([a, _, _]) if is_share && self.is_percent(a) => {
                let new = format!("{} * 1%", self.c.text(span));
                diagnostic.fix(FixStatus::Likely, "say that it counts percent", span, new)
            }
            Some([a, b, division]) if is_share => {
                let new = self.share_of(a, b);
                self.no_fraction(division)
                    .fix(FixStatus::Likely, DIVIDE, span, new)
            }
            _ => self.with_conversion(diagnostic, value.ty, to, span),
        };
        self.report(diagnostic);
    }

    /// Says once that a call is meant for something else if none of its values fits, as in `canvas.arc(10, 10, 5, 0, 6.28)`.
    /// `reported` is how much was reported before the arguments were looked at.
    pub(super) fn nothing_fits(
        &mut self,
        sig: &Sig,
        args: &[Arg<'a>],
        name: Span,
        reported: usize,
    ) {
        let new = &self.c.diagnostics[reported..];
        let is_wrong = |arg: &Arg<'a>| {
            let at = arg.value.span;
            new.iter().any(|d| match d.code {
                "type.mismatch" => d.span == at,
                "type.unknown_implied" => is_inside(d.span, at),
                _ => false,
            })
        };
        // That there are too many was already said, with what it takes.
        let mut meant = args.iter().filter(|arg| arg.param.is_some()).peekable();
        let is_too_long = args.iter().any(|arg| arg.param.is_none()) && meant.peek().is_some();
        if is_too_long && meant.all(is_wrong) && new.iter().all(|d| d.fixes.is_empty()) {
            self.c.diagnostics.truncate(reported);
            return;
        }
        if args.len() < 3
            || new.len() != args.len()
            || !args.iter().all(is_wrong)
            // Only the units are missing.
            || new.iter().all(|d| !d.fixes.is_empty())
        {
            return;
        }
        self.c.diagnostics.truncate(reported);
        let params = sig.params.iter().take(args.len());
        let params = params.map(|p| format!("`{}: {}`", p.name, self.c.show(p.ty)));
        let params: Vec<String> = params.collect();
        let (last, first) = params.split_last().expect("there are at least three");
        self.report(
            Diagnostic::error(
                "call.arguments",
                name,
                format!("none of these values fits what `{}` takes", sig.name),
            )
            .note(format!("it takes {} and {last}", first.join(", "))),
        );
    }

    /// The sides of a division of whole numbers, also if its result was converted, and the division itself.
    fn whole_division<'e>(&self, mut value: &'e Expr) -> Option<[&'e Expr; 3]> {
        while let ExprKind::Convert(_, inner) = &value.kind {
            value = inner;
        }
        match &value.kind {
            ExprKind::Binary(BinaryOp::Div, a, b)
                if matches!(self.c.kind(self.c.underlying(a.ty)), Ty::Int(_)) =>
            {
                Some([a, b, value])
            }
            _ => None,
        }
    }

    /// The division in which a whole number has lost a rest: the number itself, or one in a sum, a product or a negative.
    fn lost_rest<'e>(&self, value: &'e Expr) -> Option<&'e Expr> {
        if let Some([_, _, division]) = self.whole_division(value) {
            return Some(division);
        }
        match &value.kind {
            ExprKind::Convert(_, inner) | ExprKind::Unary(UnaryOp::Neg, inner) => {
                self.lost_rest(inner)
            }
            ExprKind::Binary(BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul, a, b) => {
                self.lost_rest(a).or_else(|| self.lost_rest(b))
            }
            _ => None,
        }
    }

    /// What makes the numbers of such a sum `float`s before they are divided. A literal becomes what it stands beside.
    fn as_floats(&self, value: &Expr, edits: &mut Vec<Edit>) {
        if let Some([a, b, division]) = self.whole_division(value) {
            edits.push(Edit {
                span: division.span,
                text: self.with_fraction(a, b),
            });
            return;
        }
        match &value.kind {
            ExprKind::Convert(_, inner) | ExprKind::Unary(UnaryOp::Neg, inner) => {
                self.as_floats(inner, edits);
            }
            ExprKind::Binary(BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul, a, b) => {
                self.as_floats(a, edits);
                self.as_floats(b, edits);
            }
            _ if self.is_whole_literal(value) => {}
            _ => {
                let span = value.span;
                let float = self.as_float(value.ty, TypeTable::FLOAT, span);
                edits.extend(float.map(|text| Edit { span, text }));
            }
        }
    }

    fn is_whole_literal(&self, e: &Expr) -> bool {
        let text = self.c.text(e.span);
        text.chars().all(|c| c.is_ascii_digit() || c == '_')
    }

    /// Whether this is `done * 100`, as in `done * 100 / count`.
    fn is_percent(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Binary(BinaryOp::Mul, x, y)
            if [x, y].iter().any(|side| self.c.text(side.span) == "100"))
    }

    /// Says that a division has lost its rest.
    fn no_fraction(&self, division: &Expr) -> Diagnostic {
        let text = self.c.text(division.span);
        let shown = match text.contains('\n') {
            true => "this".to_owned(),
            false => format!("`{text}`"),
        };
        let ty = self.show(division.ty);
        Diagnostic::error(
            "type.whole_division",
            division.span,
            format!("{shown} has no fraction: between `{ty}`s, 2 / 3 is 0"),
        )
    }

    /// For `a / b` and `1 + a / b` where a `float` is expected or stands beside it. `other` is the type of that.
    pub(super) fn lost_fraction(&self, value: &Expr, other: TyId) -> Option<Diagnostic> {
        if !matches!(self.c.kind(self.c.underlying(value.ty)), Ty::Int(_)) {
            return None;
        }
        let other = self.c.underlying(other);
        if !matches!(self.c.kind(other), Ty::Float | Ty::Float32) {
            return None;
        }
        let division = self.lost_rest(value)?;
        let mut diagnostic = self.no_fraction(division);
        if let Some(whole) = self.as_float(value.ty, other, value.span) {
            let note = format!("if the whole number is meant, write `{whole}`");
            diagnostic = diagnostic.note(note);
        }
        let mut edits = Vec::new();
        self.as_floats(value, &mut edits);
        if other == TypeTable::FLOAT {
            return Some(diagnostic.fix_edits(FixStatus::Likely, DIVIDE, edits));
        }
        Some(match &edits[..] {
            [Edit { span, text }] => {
                let new = format!("({text}).to_float32()");
                diagnostic.fix(FixStatus::Likely, DIVIDE, *span, new)
            }
            _ => diagnostic.note(
                "make its numbers `float`s first, and the result a `float32` with `.to_float32()`",
            ),
        })
    }

    /// The conversion of a number to `float` or `float32`, which is the nearest one if it doesn't fit exactly.
    pub(super) fn as_float(&self, from: TyId, to: TyId, span: Span) -> Option<String> {
        let from = self.c.kind(self.c.underlying(from));
        let object = self.as_object(span);
        let mut text = self.c.text(span);
        if text.starts_with('(') && text.ends_with(')') && !text[1..].contains(['(', '"']) {
            text = &text[1..text.len() - 1];
        }
        let float = match from {
            Ty::Int(IntTy::I64) => format!("{object}.to_float()"),
            // It has no such function.
            Ty::Int(IntTy::U64) => return None,
            Ty::Int(_) => format!("float({text})"),
            Ty::Float => object,
            _ => return None,
        };
        match (self.c.kind(to), from) {
            (Ty::Float, _) => Some(float),
            (Ty::Float32, Ty::Int(int)) if int.bits() < 32 => Some(format!("float32({text})")),
            (Ty::Float32, _) => Some(format!("{float}.to_float32()")),
            _ => None,
        }
    }

    /// `float(a) / float(b)`, for `a / b` with whole numbers.
    fn with_fraction(&self, a: &Expr, b: &Expr) -> String {
        let side = |e: &Expr, beside: &Expr| {
            if let Some([x, y, _]) = self.whole_division(e) {
                let text = self.with_fraction(x, y);
                return match std::ptr::eq(e, b) {
                    true => format!("({text})"),
                    false => text,
                };
            }
            let text = self.c.text(e.span);
            if self.is_whole_literal(e) && !self.is_whole_literal(beside) {
                return text.to_owned();
            }
            let float = self.as_float(e.ty, TypeTable::FLOAT, e.span);
            float.unwrap_or_else(|| text.to_owned())
        };
        format!("{} / {}", side(a, b), side(b, a))
    }

    /// `Ratio.of(a, b)`, or a division if that function doesn't take both.
    fn share_of(&self, a: &Expr, b: &Expr) -> String {
        let is_taken = |e: &Expr| {
            !matches!(e.kind, ExprKind::Convert(..))
                && !matches!(self.c.kind(self.c.underlying(e.ty)), Ty::Int(IntTy::U64))
                && self.lost_rest(e).is_none()
        };
        if !is_taken(a) || !is_taken(b) {
            return format!("{} * 1x", self.with_fraction(a, b));
        }
        let text = |e: &Expr| {
            let text = self.c.text(e.span);
            let inner = text.strip_prefix('(').and_then(|t| t.strip_suffix(')'));
            let inner = inner.filter(|t| !t.contains(['(', ')', '"']));
            inner.unwrap_or(text).to_owned()
        };
        format!("Ratio.of({}, {})", text(a), text(b))
    }

    /// Warns about `done / count * 1x`, which is a multiple of 100%.
    pub(super) fn check_share(&mut self, value: &Expr, times: &ast::Expr) {
        let mut times = times;
        while let ast::ExprKind::Paren(inner) = &times.kind {
            times = inner;
        }
        let ast::ExprKind::Number(number) = &times.kind else {
            return;
        };
        let count = match number.value {
            NumberValue::Int(n) => n as f64,
            NumberValue::Float(n) => n,
        };
        if !matches!(
            (number.unit, count),
            (Some(Unit::Times), 1.0) | (Some(Unit::Percent), 100.0)
        ) {
            return;
        }
        let Some([a, b, division]) = self.whole_division(value) else {
            return;
        };
        let new = self.with_fraction(a, b);
        let shown = self.c.text(division.span);
        let diagnostic = Diagnostic::warning(
            "number.whole_share",
            division.span,
            format!("`{shown}` has no fraction, so this is 0% until it is 100%"),
        );
        self.report(
            diagnostic
                .note("both are whole numbers, and so is what their division gives")
                .fix(FixStatus::Likely, DIVIDE, value.span, new),
        );
    }

    fn optional_mismatch(&self, span: Span, from: &str, wanted: &str) -> Diagnostic {
        Diagnostic::error(
            "type.optional",
            span,
            format!("this is a `{from}`, which can be `none`, and a `{wanted}` is expected"),
        )
        .note(match has_other_value(self.c.text(span)) {
            // `list.get(i) ?? 0`, where the list has values that can be `none` themselves.
            true => format!(
                "what this `??` gives can be `none`, too, and a second one replaces that: `({}) ?? …`",
                self.shorten(span)
            ),
            false => "`??` gives another value in that case, and `if let x = …` runs code only if there is one".into(),
        })
    }

    /// How a number becomes one of an integer type that may not hold it, as an expression whose value can be `none`.
    pub(super) fn fallible(&self, from: TyId, to: TyId, span: Span) -> Option<String> {
        let Ty::Int(to) = *self.c.kind(to) else {
            return None;
        };
        let text = self.c.text(span);
        let object = self.as_object(span);
        let name = to.name();
        match self.c.kind(from) {
            // `from` alone is `none` for each number with a fraction.
            Ty::Float if to == IntTy::I64 => Some(format!("{name}.from({object}.rounded(to: 0))")),
            Ty::Float | Ty::Float32 if matches!(to, IntTy::I32 | IntTy::I64) => {
                Some(format!("{name}.from({text})"))
            }
            Ty::Float | Ty::Float32 => Some(format!("{name}.from({object}.round())")),
            Ty::Int(IntTy::U64) => (to == IntTy::I64).then(|| format!("{object}.to_int64()")),
            Ty::Int(IntTy::I64) if to == IntTy::I32 => Some(format!("{object}.to_int()")),
            Ty::Int(_) if to == IntTy::I32 => Some(format!("int64({text}).to_int()")),
            Ty::Int(_) => Some(format!("{name}.from({text})")),
            _ => None,
        }
    }

    /// The source of an expression, in a form that a `.` can follow.
    pub(super) fn object_of(&self, e: &ast::Expr) -> String {
        match e.kind {
            ast::ExprKind::Name(_)
            | ast::ExprKind::Member { .. }
            | ast::ExprKind::Call(_)
            | ast::ExprKind::Index(..)
            | ast::ExprKind::List(_)
            | ast::ExprKind::Paren(_) => self.c.text(e.span).to_owned(),
            _ => self.as_object(e.span),
        }
    }

    /// The same for code of which only the place is known.
    pub(super) fn as_object(&self, span: Span) -> String {
        let text = self.c.text(span);
        let simple = text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
            && !text.starts_with(|c: char| c.is_ascii_digit())
            || text.starts_with('(') && text.ends_with(')') && text.matches('(').count() == 1;
        // Calls and indexes bind as tightly as the `.` that follows.
        let postfix = !text.contains([' ', '\n', '"', '-', '!']) && text.ends_with([')', ']']);
        let literal =
            text.starts_with('"') && text.ends_with('"') && text.matches('"').count() == 2;
        if simple || postfix || literal {
            text.to_string()
        } else {
            format!("({text})")
        }
    }

    /// Adds how to convert between two types, if there is a usual way.
    fn with_conversion(
        &mut self,
        diagnostic: Diagnostic,
        from: TyId,
        to: TyId,
        span: Span,
    ) -> Diagnostic {
        let base = self.c.underlying(from);
        let target = self.c.below_optionals(to);
        let text = self.c.text(span).to_string();
        let object = self.as_object(span);
        let name = self.show(target);
        let replace = |diagnostic: Diagnostic, status, title: String, new: String| {
            diagnostic.fix(status, title, span, new)
        };
        if let Some(instead) = self.sent_instead(from, to, span) {
            return instead.say(diagnostic);
        }
        let digits = text.trim_start_matches('-').replace('_', "");
        let is_literal =
            digits.starts_with(|c: char| c.is_ascii_digit()) && digits.parse::<f64>().is_ok();
        if *self.c.kind(base) == Ty::Str
            && let Some(word) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'))
        {
            if let Some(new) = self.constant_in_quotes(target, &text) {
                return replace(diagnostic, FixStatus::Certain, format!("use `{new}`"), new);
            }
            if let Some((token, status)) = self.token_for(target, word) {
                return replace(diagnostic, status, format!("use `{token}`"), token);
            }
            if matches!(self.c.kind(target), Ty::Int(_))
                && let Some(weight) = font_weight(word)
            {
                let title = format!("write `{weight}`");
                return replace(
                    diagnostic.note(WEIGHT),
                    FixStatus::Likely,
                    title,
                    weight.into(),
                );
            }
        }
        // `radius: full`, where a function is called `full`, too.
        if matches!(self.c.kind(base), Ty::Func { .. })
            && let Some((token, status)) = self.token_for(target, &text)
        {
            return replace(diagnostic, status, format!("use `{token}`"), token);
        }
        if self.is_color(target)
            && let Some((status, new)) = color_of_number(&text)
        {
            // As a color, it isn't too large.
            let is_about_it = |d: &Diagnostic| d.code == "number.range" && d.span == span;
            self.c.diagnostics.retain(|d| !is_about_it(d));
            return replace(diagnostic, status, format!("write `{new}`"), new);
        }
        if base == TypeTable::STR && self.is_shortcut(target) {
            return self.with_shortcut(diagnostic, span);
        }
        if target == TypeTable::STR && self.is_shortcut(base) {
            return diagnostic.note(FITS);
        }
        if let Some(inner) = self.value_inside(base)
            && self.fits(inner, to)
        {
            let title = "use its `value`".to_owned();
            return replace(
                diagnostic,
                FixStatus::Likely,
                title,
                format!("{object}.value"),
            );
        }
        if base == TypeTable::STR
            && let Some(css) = self.css_at(target, span)
        {
            return css.say(diagnostic, &text, span);
        }
        if let Some(look) = self.look_of(base, target, span) {
            return look.say(diagnostic, span);
        }
        if target == TypeTable::FLOAT
            && let Some(found) = self.instead_of_from(base, span)
        {
            let diagnostic = diagnostic.note("`from` takes a number with a fraction");
            return match found {
                Ok((call, new)) => {
                    diagnostic.fix(FixStatus::Certain, format!("use `{new}`"), call, new)
                }
                Err(why) => diagnostic.note(why),
            };
        }
        match (self.c.kind(base).clone(), self.c.kind(target).clone()) {
            (Ty::Float | Ty::Float32, Ty::Int(_)) if is_literal => {
                let whole = text.split('.').next().unwrap_or_default().to_string();
                let is_whole = text
                    .split_once('.')
                    .is_some_and(|(_, rest)| rest.chars().all(|c| c == '0'));
                if is_whole {
                    let title = "write it without a fraction".into();
                    replace(diagnostic, FixStatus::Certain, title, whole)
                } else {
                    diagnostic.note(format!("a `{name}` has no fraction"))
                }
            }
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Str) if is_literal => replace(
                diagnostic,
                self.status_of_text(target, span),
                "write it as a text".into(),
                format!("\"{text}\""),
            ),
            (Ty::Float | Ty::Float32, Ty::Int(IntTy::I32)) => replace(
                diagnostic.note(
                    "`round()`, `floor()`, `ceil()` and `truncate()` say how the fraction goes",
                ),
                FixStatus::Likely,
                "round to the nearest whole number".into(),
                format!("{object}.round()"),
            ),
            (Ty::Int(IntTy::U32), Ty::Float) => replace(
                diagnostic,
                FixStatus::Likely,
                "convert it".into(),
                format!("float({text})"),
            ),
            (Ty::Int(_), Ty::Float) => replace(
                diagnostic.note("a `float` holds whole numbers up to 2^53 exactly"),
                FixStatus::Likely,
                "take the nearest `float`".into(),
                format!("{object}.to_float()"),
            ),
            (Ty::Int(_) | Ty::Float, Ty::Float32) => {
                let diagnostic = match self.c.kind(base) {
                    Ty::Int(_) => {
                        diagnostic.note("a `float32` holds whole numbers up to 2^24 exactly")
                    }
                    _ => diagnostic,
                };
                match self.as_float(base, target, span) {
                    Some(new) => {
                        let title = "take the nearest `float32`".into();
                        replace(diagnostic, FixStatus::Likely, title, new)
                    }
                    None => diagnostic,
                }
            }
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Int(_)) => {
                match self.fallible(base, target, span) {
                    Some(new) => {
                        let diagnostic = diagnostic.note(format!(
                        "`{new}` gives a `{name}?`, which is `none` for a number that doesn't fit"
                    ));
                        if target == to {
                            diagnostic.note(ASK_FIRST)
                        } else {
                            let title = "use `none` for a number that doesn't fit".into();
                            replace(diagnostic, FixStatus::Likely, title, new)
                        }
                    }
                    None => diagnostic,
                }
            }
            // A whole number is rarely a share itself.
            (Ty::Int(_), Ty::Dim(Dim::Ratio)) if !text.starts_with(|c: char| c.is_ascii_digit()) => {
                diagnostic.note(format!(
                    "if it counts percent, write `{object} * 1%`, and a share is `Ratio.of(part, all)`"
                ))
            }
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Dim(dim)) => {
                self.number_to_dimension(diagnostic, dim, target, &text, &object, span)
            }
            (Ty::Int(_) | Ty::Float | Ty::Float32, Ty::Enum(..) | Ty::Struct(..))
                if self.fits(TypeTable::PX, target) =>
            {
                let px = TypeTable::PX;
                self.number_to_dimension(diagnostic, Dim::Px, px, &text, &object, span)
            }
            (Ty::Str, Ty::Char) if let Some(new) = text_as_char(&text) => replace(
                diagnostic,
                FixStatus::Certain,
                "a `char` has single quotes".into(),
                new,
            ),
            (Ty::Str, _) if let Some(bare) = self.without_quotes(&text, target) => replace(
                diagnostic,
                FixStatus::Certain,
                "write it without quotes".into(),
                bare,
            ),
            (Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Bool, Ty::Opaque(_))
                if let Some(new) = self.in_all_lanes(target, &text) =>
            {
                let title = "put it into all lanes".to_owned();
                replace(diagnostic, FixStatus::Likely, title, new)
            }
            (Ty::Tuple(_) | Ty::List(_), Ty::Struct(..))
                if let Some(new) = lanes_in(&name, &text) =>
            {
                replace(diagnostic, FixStatus::Likely, format!("write `{new}`"), new)
            }
            (_, Ty::Struct(..)) if self.is_color(base) && name == "Material" => {
                let mut edits = vec![Edit {
                    span,
                    text: format!("Material({text})"),
                }];
                edits.extend(self.c.import_for_space(self.env.module, "Material"));
                let title = "make a material of it";
                diagnostic.fix_edits(FixStatus::Likely, title, edits)
            }
            (Ty::Str, _) if let Some(note) = self.instead_of_text(target, &text) => {
                diagnostic.note(note)
            }
            // `hue = 90deg` in a theme, where a `Hue` is a number.
            (Ty::Dim(_), Ty::Refined(_)) => {
                let plain = self.c.underlying(target);
                self.with_conversion(diagnostic, from, plain, span)
            }
            (Ty::Dim(Dim::Px | Dim::Deg), Ty::Float | Ty::Int(IntTy::I32))
                if let Some(number) = text.strip_suffix(unit_word(base).trim_start_matches('1'))
                    && !number.is_empty()
                    && number.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                    && (target == TypeTable::FLOAT || !number.contains('.')) =>
            {
                let is_whole = target != TypeTable::FLOAT || number.contains('.');
                let fraction = if is_whole { "" } else { ".0" };
                let diagnostic = with_radians(diagnostic, base);
                let new = format!("{number}{fraction}");
                replace(diagnostic, FixStatus::Likely, format!("write `{new}`"), new)
            }
            (Ty::Dim(Dim::Deg), Ty::Float) => as_number(diagnostic, &object, span),
            (Ty::Dim(_), Ty::Float | Ty::Int(IntTy::I32)) => {
                let unit = unit_word(base);
                let number = format!("{object} / {unit}");
                let diagnostic = with_radians(diagnostic, base);
                let (title, new) = if target == TypeTable::FLOAT {
                    (format!("divide by `{unit}`"), number)
                } else {
                    (
                        format!("divide by `{unit}`, and round"),
                        format!("({number}).round()"),
                    )
                };
                replace(diagnostic, FixStatus::Likely, title, new)
            }
            (_, Ty::Str | Ty::View) if self.c.is_describable(base, &self.env) => {
                let new = match base {
                    TypeTable::CHAR => char_as_text(&text),
                    _ => in_text(&text),
                };
                if text.contains(['"', '\n']) {
                    return diagnostic.note("a value becomes a text inside of one: `\"${…}\"`");
                }
                let status = self.status_of_text(target, span);
                replace(diagnostic, status, "put it into a text".into(), new)
            }
            (Ty::View, _) if self.show(to) == "Paint" => diagnostic.note(
                "a `draw` is a view and paints its own place; the first view in a `Box` is behind the others: `Box { Waves(); Text(title) }`",
            ),
            (Ty::Enum(..), _)
                if self.loaded_type(base).is_some() && self.loaded_type(target).is_none() =>
            {
                diagnostic.note(self.how_to_read(base, span))
            }
            // `TestClock(at: Date(2026, 5, 13))`
            (Ty::Struct(..), _) if self.is_moment(target) && self.is_date(base) => replace(
                diagnostic,
                FixStatus::Likely,
                "take the midnight at its start, in UTC".into(),
                format!("{object}.start()"),
            ),
            (Ty::Str, Ty::List(item)) if item == TypeTable::UINT8 => replace(
                diagnostic,
                FixStatus::Likely,
                "take its bytes".into(),
                format!("{object}.to_bytes()"),
            ),
            (Ty::Str, Ty::Int(_) | Ty::Float) => {
                let before = &self.c.project.sources.file(span.file).text[..span.start as usize];
                // `from` converts numbers.
                let of = before.strip_suffix(".from(").and_then(|before| {
                    let word = before.rsplit(|c: char| !c.is_alphanumeric() && c != '_');
                    word.into_iter().next()
                });
                let of = of.filter(|of| ["int", "int64", "float"].contains(of));
                let diagnostic = diagnostic.note(format!(
                    "`{}.parse({text})` reads a number, and gives `none` for other texts",
                    of.unwrap_or(&name)
                ));
                if of.is_none() {
                    return diagnostic;
                }
                let end = span.start - 1;
                let word = Span::new(span.file, end - "from".len() as u32, end);
                diagnostic.fix(FixStatus::Certain, "read it with `parse`", word, "parse")
            }
            (_, Ty::List(item)) if self.fits(from, item) => {
                let before = &self.c.project.sources.file(span.file).text[..span.start as usize];
                if let Some(before) = before.strip_suffix("append(")
                    && before.ends_with('.')
                {
                    let word = Span::new(span.file, before.len() as u32, span.start - 1);
                    return diagnostic
                        .note("`append` adds all items of another list")
                        .fix(FixStatus::Certain, "add one item with `push`", word, "push");
                }
                replace(
                    diagnostic,
                    FixStatus::Likely,
                    "make a list with this one item".into(),
                    format!("[{text}]"),
                )
            }
            (Ty::List(a), Ty::List(b)) if self.fits(a, b) => {
                let item = match (self.c.kind(a), self.c.kind(b)) {
                    (Ty::Int(_), Ty::Float) => "float(x)",
                    _ => "x",
                };
                replace(
                    diagnostic.note("only a value itself is converted, not what is inside of it"),
                    FixStatus::Likely,
                    "convert each item".into(),
                    format!("{object}.map(x => {item})"),
                )
            }
            (Ty::List(a), Ty::Set(b)) if a == b => replace(
                diagnostic,
                FixStatus::Certain,
                "make a set of it".into(),
                format!("Set.from({text})"),
            ),
            (Ty::Bool | Ty::Int(_) | Ty::Float, Ty::Enum(..)) if self.is_lang_enum(Some(target), "Order") => {
                diagnostic.note("`a.compare(b)` gives an `Order`, and `b.compare(a)` the opposite one")
            }
            // `assert accessible`
            (Ty::Func { ret, params, .. }, _)
                if self.knows_views() && params == [TypeTable::VIEW_REF] && self.fits(ret, to) =>
            {
                let title = "ask it about this component";
                diagnostic.fix(FixStatus::Likely, title, span.at_end(), "(self)")
            }
            (Ty::Func { ret, params, .. }, _) if params.is_empty() && self.fits(ret, to) => {
                diagnostic.fix(FixStatus::Likely, "call it", span.at_end(), "()")
            }
            (Ty::Func { ret, params, .. }, _)
                if self.fits(ret, to) && !text.contains(char::is_whitespace) =>
            {
                let types: Vec<String> = params.iter().map(|ty| self.show(*ty)).collect();
                let types = types.join(", ");
                diagnostic.note(format!("`{text}(…)` calls it, with values for `({types})`"))
            }
            (
                Ty::Func {
                    is_async: a,
                    params: p,
                    ret: r,
                },
                Ty::Func {
                    is_async: b,
                    params: q,
                    ret: s,
                },
            ) if p == q && r == s && a != b => diagnostic.note(if b {
                "an `async` lambda waits: `async x => …`"
            } else {
                "whoever calls it doesn't wait for a result"
            }),
            _ => diagnostic,
        }
    }

    /// What is in a struct around one value, such as `History<string>`.
    pub(super) fn value_inside(&mut self, ty: TyId) -> Option<TyId> {
        let Ty::Struct(id, args) = self.c.kind(ty).clone() else {
            return None;
        };
        // One that is private elsewhere isn't found.
        let found = self.c.value_members(ty, Symbol::new("value"), &self.env);
        let [Candidate::Member { id: member, .. }] = found[..] else {
            return None;
        };
        let MemberKind::Field(at) = self.c.members[member].kind else {
            return None;
        };
        let inner = self.c.program.structs[id].fields[at as usize].ty;
        Some(self.c.subst(inner, &args, None))
    }

    /// Which side of an operator is a struct around a value that fits the other side.
    pub(super) fn value_beside(&mut self, sides: [(TyId, Span, TyId); 2]) -> Option<Span> {
        sides.into_iter().find_map(|(ty, side, other)| {
            let inside = self.value_inside(ty)?;
            self.join_two(inside, other).map(|_| side)
        })
    }

    /// How sure it is that a value of another type at `span` is meant as a text: where a text is only shown, it is.
    fn status_of_text(&self, target: TyId, span: Span) -> FixStatus {
        let before = &self.c.project.sources.file(span.file).text[..span.start as usize];
        let is_shown = ["print(", "Text("].iter().any(|call| {
            let before = before.strip_suffix(call);
            before.is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        });
        // `'a'` is a text in other languages.
        if is_shown || target == TypeTable::VIEW || self.c.text(span).starts_with('\'') {
            FixStatus::Certain
        } else {
            FixStatus::Likely
        }
    }

    /// The literal in a text such as `"10px"` or `"#ff0000"`, if one of its type fits.
    fn without_quotes(&mut self, text: &str, to: TyId) -> Option<String> {
        let bare = text.strip_prefix('"')?.strip_suffix('"')?;
        let at = bare.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        bare[..at].parse::<f64>().ok()?;
        let ty = match &bare[at..] {
            "px" => TypeTable::PX,
            "fr" => TypeTable::FR,
            "deg" => TypeTable::DEG,
            "ms" | "s" | "min" | "h" => TypeTable::DURATION,
            "%" | "x" => TypeTable::RATIO,
            _ => return None,
        };
        self.fits(ty, to).then(|| bare.to_string())
    }

    fn number_to_dimension(
        &mut self,
        diagnostic: Diagnostic,
        dim: Dim,
        target: TyId,
        text: &str,
        object: &str,
        span: Span,
    ) -> Diagnostic {
        let is_literal = text.starts_with(|c: char| c.is_ascii_digit())
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '.' | '_'));
        let unit = unit_word(target).trim_start_matches('1');
        if is_literal {
            return diagnostic.fix(
                FixStatus::Likely,
                format!("give it the unit `{unit}`"),
                span.at_end(),
                unit,
            );
        }
        match dim {
            Dim::Deg => as_angle(diagnostic, span, text),
            Dim::Px | Dim::Fr => {
                let name = self.show(target);
                diagnostic.fix(
                    FixStatus::Likely,
                    format!("make it a `{name}`"),
                    span,
                    format!("{name}({text})"),
                )
            }
            _ => diagnostic.note(format!(
                "a unit says what the number means: `{object} * 1{unit}`"
            )),
        }
    }
}

/// A number at `span` where an angle is wanted: it counts radians or degrees, and with `pi` in it nobody means degrees.
pub(super) fn as_angle(diagnostic: Diagnostic, span: Span, text: &str) -> Diagnostic {
    let radians = format!("deg.radians({text})");
    if text.contains(".pi") {
        return diagnostic.fix(
            FixStatus::Likely,
            "make an angle of the radians",
            span,
            radians,
        );
    }
    diagnostic
        .fix(
            FixStatus::Likely,
            "make an angle of the degrees",
            span,
            format!("deg({text})"),
        )
        .fix(
            FixStatus::Likely,
            "make an angle of the radians",
            span,
            radians,
        )
}

/// The number of an angle, which can be that of its degrees or of its radians. Whoever calls `asin` as in other languages means the second.
pub(super) fn as_number(diagnostic: Diagnostic, object: &str, span: Span) -> Diagnostic {
    let mut ways = [
        ("take the number of degrees", format!("{object} / 1deg")),
        ("take the number of radians", format!("{object}.radians()")),
    ];
    if [".asin()", ".acos()", ".atan()", ".atan2("]
        .iter()
        .any(|name| object.contains(name))
    {
        ways.reverse();
    }
    let [first, second] = ways;
    diagnostic
        .fix(FixStatus::Likely, first.0, span, first.1)
        .fix(FixStatus::Likely, second.0, span, second.1)
}

/// Says how to get the radians of an angle where a number is wanted.
pub(super) fn with_radians(diagnostic: Diagnostic, found: TyId) -> Diagnostic {
    if found == TypeTable::DEG {
        diagnostic.note("`radians()` gives the number of radians")
    } else {
        diagnostic
    }
}

/// `#ff8000` for `0xff8000`, and `#ff800080` for `0x80ff8000`, where how much is seen stands first.
fn color_of_number(text: &str) -> Option<(FixStatus, String)> {
    let digits = text.strip_prefix("0x")?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let digits = digits.to_ascii_lowercase();
    match digits.len() {
        6 => Some((FixStatus::Certain, format!("#{digits}"))),
        8 => {
            let (seen, color) = digits.split_at(2);
            let seen = if seen == "ff" { "" } else { seen };
            Some((FixStatus::Likely, format!("#{color}{seen}")))
        }
        _ => None,
    }
}

/// `(1, 0, 0)` or `[1, 0, 0]` as a value of a type such as `float3`, if there are as many.
fn lanes_in(name: &str, text: &str) -> Option<String> {
    let inside = text.get(1..text.len().checked_sub(1)?)?;
    let lanes = name.strip_prefix("float")?.parse::<usize>().ok()?;
    let is_plain = !inside.contains(['(', '[', '{', '"', '#', '\n']);
    let count = inside.split(',').filter(|one| !one.trim().is_empty());
    (is_plain && count.count() == lanes).then(|| format!("{name}({inside})"))
}
