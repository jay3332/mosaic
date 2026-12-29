//! `"$price.text()"`: in a string, `$name` ends with the name. What follows is plain text, and mostly was meant for the value.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Expr, ExprKind, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::Body;
use crate::decl::MemberKind;
use crate::members::Candidate;

/// Plain text after a `$name` that is also a member of its value.
pub(super) struct After {
    /// `names.count`, as it stands in `${…}`.
    code: String,
    /// The name and the text.
    whole: Span,
    text: Span,
    /// What `code` gives.
    gives: TyId,
    /// It is only made of fields and computed values, so nothing more can be wrong with it.
    is_simple: bool,
}

/// A member as it is written after a `.`, or an index.
struct Step {
    len: usize,
    code: String,
    gives: TyId,
    is_simple: bool,
}

impl<'a> Body<'_, 'a> {
    /// What follows the value `e` of a type in the string `whole`, if it could be meant for the value.
    pub(super) fn after_name(&mut self, ty: TyId, e: &ast::Expr, whole: Span) -> Option<After> {
        let is_name = matches!(e.kind, ast::ExprKind::Name(_) | ast::ExprKind::SelfValue);
        let file = e.span.file;
        let dollar = Span::new(file, e.span.start.checked_sub(1)?, e.span.start);
        if !is_name || self.c.text(dollar) != "$" || self.c.has_error(ty) {
            return None;
        }
        let string = self.c.text(whole);
        let is_long = string.starts_with("\"\"\"");
        let rest = self.c.text(Span::new(file, e.span.end, whole.end));
        let rest = rest.trim_end_matches('"');
        let below = self.c.below_optionals(ty);
        let mut after = After {
            code: self.c.text(e.span).to_owned(),
            whole: e.span,
            text: e.span.at_end(),
            gives: below,
            is_simple: true,
        };
        let mut len = 0;
        while let Some(step) = self.member_in_text(after.gives, &rest[len..], is_long) {
            if len == 0 && below != ty {
                after.code.push('?');
            }
            len += step.len;
            after.code += &step.code;
            after.gives = step.gives;
            after.is_simple &= step.is_simple;
        }
        if len == 0 {
            return None;
        }
        // `"$file.count"` can be the name of a file or a key, where a text goes on with more text.
        if after.is_simple && self.c.underlying(ty) == TypeTable::STR {
            let mut next = rest[len..].chars();
            let goes_on = match next.next() {
                Some('.') => next.next().is_some_and(char::is_alphanumeric),
                Some(c) => matches!(c, '/' | '-' | ':' | '@'),
                None => false,
            };
            if goes_on || !string.contains(char::is_whitespace) {
                return None;
            }
        }
        if below != ty {
            after.gives = self.c.optional(after.gives);
        }
        let end = e.span.end + len as u32;
        after.whole = Span::new(file, e.span.start, end);
        after.text = Span::new(file, e.span.end, end);
        Some(after)
    }

    /// The member or index that a text begins with, for a value of a type.
    fn member_in_text(&mut self, ty: TyId, text: &str, is_long: bool) -> Option<Step> {
        if self.c.has_error(ty) {
            return None;
        }
        if text.starts_with('[') {
            let gives = match *self.c.kind(self.c.underlying(ty)) {
                Ty::List(item) => item,
                Ty::Map(_, value) => self.c.optional(value),
                _ => return None,
            };
            let (len, code) = in_brackets(text, is_long)?;
            return Some(Step {
                len,
                code,
                gives,
                is_simple: false,
            });
        }
        let name = text.strip_prefix('.')?;
        let end = name.find(|c: char| !c.is_alphanumeric() && c != '_');
        let name = &name[..end.unwrap_or(name.len())];
        let len = 1 + name.len();
        if name.is_empty() {
            return None;
        }
        if let Ty::Tuple(parts) = self.c.kind(ty) {
            let gives = *parts.get(name.parse::<usize>().ok()?)?;
            return Some(Step {
                len,
                code: text[..len].to_owned(),
                gives,
                is_simple: true,
            });
        }
        let found = self.c.value_members(ty, Symbol::new(name), &self.env);
        let (gives, is_func) = self.type_given_by(found.first()?)?;
        let mut step = Step {
            len,
            code: text[..len].to_owned(),
            gives,
            is_simple: !is_func,
        };
        // `"$file.text"` names no function that is called.
        if is_func != text[len..].starts_with('(') {
            return None;
        }
        if is_func {
            let (more, args) = in_brackets(&text[len..], is_long)?;
            step.len += more;
            step.code += &args;
        }
        Some(step)
    }

    /// The type of a member that changes nothing, and whether it is called.
    fn type_given_by(&mut self, member: &Candidate) -> Option<(TyId, bool)> {
        let (func, args, on, is_func) = match member {
            Candidate::CaseName(..) => return Some((TypeTable::STR, false)),
            Candidate::Member { id, args, on } => {
                let args = args.iter().map(|arg| arg.unwrap_or(TypeTable::ERROR));
                match self.c.members[*id].kind {
                    MemberKind::Field(at) => {
                        return Some((*self.c.parts_of(*on).get(at as usize)?, false));
                    }
                    MemberKind::Computed(func) => (func, args.collect(), *on, false),
                    MemberKind::Func(func) => (func, args.collect::<Vec<_>>(), *on, true),
                    _ => return None,
                }
            }
            Candidate::Trait {
                of,
                args,
                method,
                on,
            } if !self.c.changes_value(member) => {
                let func = self.c.program.traits[*of].methods[*method as usize];
                (func, args.clone(), *on, true)
            }
            _ => return None,
        };
        let sig = self.c.sig(func);
        if sig.is_async || sig.ret == TypeTable::VOID {
            return None;
        }
        // What the arguments of a call say about its result isn't known here.
        if sig.generics.len() > args.len() {
            return Some((TypeTable::ERROR, is_func));
        }
        Some((self.c.subst(sig.ret, &args, Some(on)), is_func))
    }

    /// Says that a `$name` in a string is only the name, and gives its text if it has one.
    pub(super) fn only_the_name(&mut self, value: Expr, e: &ast::Expr, after: &After) -> Expr {
        let ty = value.ty;
        let base = self.c.underlying(ty);
        let has_text = [ty, base]
            .into_iter()
            .any(|ty| self.c.is_describable(ty, &self.env));
        let shown = self.c.text(after.text);
        let name = self.c.text(e.span);
        let diagnostic = if has_text {
            Diagnostic::warning(
                "syntax.interpolation",
                after.text,
                format!("`{shown}` is plain text here, because `${name}` ends with the name"),
            )
        } else {
            let shown_type = self.show(ty);
            let message = match self.c.kind(ty) {
                Ty::Optional(_) => {
                    format!("a `{shown_type}` can be `none`, which has no text")
                }
                _ => format!("a `{shown_type}` has no text"),
            };
            Diagnostic::error("type.not_describable", e.span, message).note(format!(
                "`${name}` ends with the name, so `{shown}` is plain text"
            ))
        };
        let code = &after.code;
        let gives = self.c.underlying(after.gives);
        let diagnostic = if matches!(self.c.kind(gives), Ty::Optional(_)) {
            diagnostic.note(format!(
                "`${{{code} ?? …}}` takes both, and says what is shown for `none`"
            ))
        } else if self.c.has_error(gives) {
            diagnostic.note(format!("`${{{code}}}` takes both"))
        } else if !self.c.is_describable(gives, &self.env) {
            let given = self.show(gives);
            diagnostic.note(format!(
                "`${{{code}}}` takes both, but a `{given}` has no text either"
            ))
        } else {
            let status = match !has_text && after.is_simple {
                true => FixStatus::Certain,
                false => FixStatus::Likely,
            };
            let title = format!("write `${{{code}}}`");
            diagnostic.fix(status, title, after.whole, format!("{{{code}}}"))
        };
        self.report(diagnostic);
        match has_text {
            true => self.text_of(value, e.span),
            false => Expr::new(ExprKind::Error, TypeTable::STR, value.span),
        }
    }
}

/// The length of what stands between a bracket at the start of a text and its partner, and the same as code: in a string, `"` is
/// written `\"`, and a name has a `$`.
fn in_brackets(text: &str, is_long: bool) -> Option<(usize, String)> {
    let mut code = String::new();
    let mut depth = 0;
    let mut in_quotes = false;
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' if chars.next()?.1 == '"' => {
                in_quotes = !in_quotes;
                code.push('"');
                continue;
            }
            '"' if is_long => in_quotes = !in_quotes,
            '\\' | '"' | '\'' | '{' | '\n' => return None,
            '$' if !in_quotes => continue,
            '(' | '[' if !in_quotes => depth += 1,
            ')' | ']' if !in_quotes => {
                depth -= 1;
                if depth == 0 {
                    code.push(c);
                    return Some((at + 1, code));
                }
            }
            _ => {}
        }
        code.push(c);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::in_brackets;

    #[test]
    fn code_in_a_string() {
        let read = |text| in_brackets(text, false).map(|(len, code)| (&text[len..], code));
        let code = |code: &str| code.to_owned();
        assert_eq!(read("() of"), Some((" of", code("()"))));
        assert_eq!(read("(a(1))) b"), Some((") b", code("(a(1))"))));
        assert_eq!(read(r#"(\"a)\", $n)."#), Some((".", code(r#"("a)", n)"#))));
        assert_eq!(read(r"(\n)"), None);
        assert_eq!(read("(a"), None);
        assert_eq!(in_brackets(r#"("$a")"#, true), Some((6, code(r#"("$a")"#))));
    }
}
